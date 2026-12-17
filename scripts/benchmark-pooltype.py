#!/usr/bin/env python3
"""Benchmark the Rust POOLtype target against TeX Live 2026 pooltype.exe.

The benchmark feeds both programs the same generated pool file: N copies of
the body of `build/tex.pool` followed by a dummy checksum line (`*0`).  It
measures complete process runs with stdout redirected to a real file (the
program's normal output mode), checks that both programs produce identical
stdout and exit status, and reports medians for several input sizes.

Format bytes and process startup are deliberately included in the timing,
just as they are for a real invocation.  Use `--copies 1` to inspect startup
dominated runs and larger copies to see steady-state throughput.
"""

from __future__ import annotations

import argparse
import json
import os
import shutil
import statistics
import subprocess
import sys
import tempfile
import time
from pathlib import Path

REPO = Path(__file__).resolve().parent.parent


def default_tl() -> str:
    candidate = Path(r"C:\texlive\2026\bin\windows\pooltype.exe")
    if candidate.is_file():
        return str(candidate)
    return shutil.which("pooltype") or "pooltype"


def default_rust_pooltype() -> str:
    suffix = ".exe" if os.name == "nt" else ""
    return str(REPO / "target" / "release" / f"pooltype{suffix}")


def make_pool(base: bytes, copies: int) -> bytes:
    """Repeat the string body of a valid pool; checksum digits are ignored."""
    lines = base.splitlines(keepends=True)
    body = b"".join(line for line in lines if not line.startswith(b"*"))
    return body * copies + b"*0\n"


def one_run(executable: str, pool: Path, stdout_path: Path, cwd: Path) -> tuple[float, int]:
    with open(stdout_path, "wb") as out:
        started = time.perf_counter()
        result = subprocess.run(
            [executable, pool.name],
            cwd=str(cwd),
            stdin=subprocess.DEVNULL,
            stdout=out,
            stderr=subprocess.DEVNULL,
            check=False,
        )
        elapsed = time.perf_counter() - started
    return elapsed, result.returncode


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument(
        "--rust-pooltype",
        default=default_rust_pooltype(),
    )
    parser.add_argument("--tl-pooltype", default=default_tl())
    parser.add_argument("--base-pool", default=str(REPO / "build" / "tex.pool"))
    parser.add_argument("--copies", default="1,10,100,400,1000")
    parser.add_argument("--runs", type=int, default=5)
    parser.add_argument("--json", default=None)
    parser.add_argument("--work-dir", default=None)
    args = parser.parse_args()

    rust = Path(args.rust_pooltype).resolve()
    tl = Path(args.tl_pooltype).resolve()
    base_path = Path(args.base_pool).resolve()
    for label, path in (("Rust pooltype", rust), ("TeX Live pooltype", tl), ("base pool", base_path)):
        if not path.is_file():
            raise SystemExit(f"missing {label}: {path}")
    copies_list = [int(value) for value in args.copies.split(",") if value.strip()]
    if not copies_list or any(value <= 0 for value in copies_list):
        raise SystemExit("--copies must be positive integers")

    if args.work_dir:
        work = Path(args.work_dir).resolve()
        if work.exists():
            shutil.rmtree(work)
        work.mkdir(parents=True)
    else:
        work = Path(tempfile.mkdtemp(prefix="web2rust-pooltype-bench-"))

    base = base_path.read_bytes()
    results: dict[str, object] = {
        "base_pool": str(base_path),
        "base_bytes": len(base),
        "runs": args.runs,
        "sizes": [],
    }

    for copies in copies_list:
        pool_data = make_pool(base, copies)
        pool = work / f"bench-{copies}.pool"
        pool.write_bytes(pool_data)
        rust_out = work / f"rust-{copies}.out"
        tl_out = work / f"tl-{copies}.out"

        # Correctness gate: byte-identical stdout and same exit status.
        rust_elapsed, rust_rc = one_run(str(rust), pool, rust_out, work)
        tl_elapsed, tl_rc = one_run(str(tl), pool, tl_out, work)
        if rust_rc != tl_rc or rust_out.read_bytes() != tl_out.read_bytes():
            raise SystemExit(f"output mismatch at copies={copies} (rc {rust_rc} vs {tl_rc})")
        out_bytes = rust_out.stat().st_size
        rust_out.unlink()
        tl_out.unlink()

        # Warm up both programs once (not recorded).
        _, rc = one_run(str(rust), pool, rust_out, work)
        if rc != 0:
            raise SystemExit(f"Rust warm-up failed at copies={copies}")
        _, rc = one_run(str(tl), pool, tl_out, work)
        if rc != 0:
            raise SystemExit(f"TeX Live warm-up failed at copies={copies}")
        rust_out.unlink()
        tl_out.unlink()

        timings: dict[str, list[float]] = {"rust": [], "tl": []}
        for index in range(args.runs):
            order = ("rust", "tl") if index % 2 == 0 else ("tl", "rust")
            for label in order:
                executable = str(rust if label == "rust" else tl)
                target = rust_out if label == "rust" else tl_out
                elapsed, rc = one_run(executable, pool, target, work)
                if rc != 0:
                    raise SystemExit(f"{label} failed at copies={copies}")
                target.unlink()
                timings[label].append(elapsed)

        row = {
            "copies": copies,
            "input_bytes": len(pool_data),
            "output_bytes": out_bytes,
            "rust_median": statistics.median(timings["rust"]),
            "tl_median": statistics.median(timings["tl"]),
            "rust_runs": timings["rust"],
            "tl_runs": timings["tl"],
        }
        row["ratio_rust_over_tl"] = row["rust_median"] / row["tl_median"]
        results["sizes"].append(row)
        print(
            f"copies={copies:4d} in={len(pool_data)/1e6:7.2f}MB out={out_bytes/1e6:7.2f}MB "
            f"rust={row['rust_median']*1000:8.1f}ms tl={row['tl_median']*1000:8.1f}ms "
            f"ratio={row['ratio_rust_over_tl']:.2f}x"
        )

    results["work_dir"] = str(work)
    if args.json:
        target = Path(args.json)
        target.parent.mkdir(parents=True, exist_ok=True)
        target.write_text(json.dumps(results, indent=2) + "\n", encoding="utf-8")
        print(f"wrote {target}")
    print(f"work dir kept at {work}")
    return 0


if __name__ == "__main__":
    sys.exit(main())
