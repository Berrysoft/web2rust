#!/usr/bin/env python3
"""Benchmark the Rust Tangle target against TeX Live 2026 tangle.exe.

Each case runs both engines on the same WEB source + change file, checks that
the generated `.p` and `.pool` files are byte-identical, and reports medians
over alternating runs with one unrecorded warm-up per engine.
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
    candidate = Path(r"C:\texlive\2026\bin\windows\tangle.exe")
    if candidate.is_file():
        return str(candidate)
    return shutil.which("tangle") or "tangle"


def default_rust_tangle() -> str:
    suffix = ".exe" if os.name == "nt" else ""
    return str(REPO / "target" / "release" / f"tangle{suffix}")


CASES = [
    ("tangle", "sources/tangle.web", "changes/tangle.ch"),
    ("weave", "sources/weave.web", "changes/weave.ch"),
    ("tex", "sources/tex.web", "changes/tex.ch"),
]


def run_once(exe: str, web: str, change: str, out_base: str, cwd: Path) -> tuple[float, int]:
    for name in (out_base + ".p", out_base + ".pool"):
        try:
            (cwd / name).unlink()
        except FileNotFoundError:
            pass
    started = time.perf_counter()
    result = subprocess.run(
        [exe, web, change, out_base + ".p"],
        cwd=str(cwd),
        stdin=subprocess.DEVNULL,
        stdout=subprocess.DEVNULL,
        stderr=subprocess.DEVNULL,
        check=False,
    )
    return time.perf_counter() - started, result.returncode


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--rust-tangle", default=default_rust_tangle())
    parser.add_argument("--tl-tangle", default=default_tl())
    parser.add_argument("--runs", type=int, default=7)
    parser.add_argument("--json", default=None)
    parser.add_argument("--work-dir", default=None)
    args = parser.parse_args()

    rust = Path(args.rust_tangle).resolve()
    tl = Path(args.tl_tangle).resolve()
    for label, path in (("Rust tangle", rust), ("TeX Live tangle", tl)):
        if not path.is_file():
            raise SystemExit(f"missing {label}: {path}")
    if args.work_dir:
        work = Path(args.work_dir).resolve()
        if work.exists():
            shutil.rmtree(work)
        work.mkdir(parents=True)
    else:
        work = Path(tempfile.mkdtemp(prefix="web2rust-tangle-bench-"))
    for web, change in ((c[1], c[2]) for c in CASES):
        source = REPO / web
        change_path = REPO / change
        if not source.is_file() or not change_path.is_file():
            raise SystemExit(f"missing input: {source} or {change_path}")
        for rel, src in ((Path(web), source), (Path(change), change_path)):
            dst = work / rel
            dst.parent.mkdir(parents=True, exist_ok=True)
            shutil.copyfile(src, dst)

    results: dict[str, object] = {"runs": args.runs, "cases": []}
    for name, web, change in CASES:
        descriptor = {
            "name": name,
            "web": web,
            "change": change,
            "web_bytes": (REPO / web).stat().st_size,
        }
        # Warm up and verify output identity.
        for label, exe, out in (("rust", str(rust), "warm-rs"), ("tl", str(tl), "warm-tl")):
            _, rc = run_once(exe, web, change, out, work)
            if rc != 0:
                raise SystemExit(f"{label} warm-up failed for {name}: exit {rc}")
        p_rs = (work / "warm-rs.p").read_bytes()
        p_tl = (work / "warm-tl.p").read_bytes()
        pool_rs = (work / "warm-rs.pool").read_bytes() if (work / "warm-rs.pool").exists() else b""
        pool_tl = (work / "warm-tl.pool").read_bytes() if (work / "warm-tl.pool").exists() else b""
        if p_rs != p_tl or pool_rs != pool_tl:
            raise SystemExit(f"output mismatch for {name}: .p or .pool differs")
        descriptor["p_bytes"] = len(p_rs)
        descriptor["pool_bytes"] = len(pool_rs)

        timings: dict[str, list[float]] = {"rust": [], "tl": []}
        for index in range(args.runs):
            order = ("rust", "tl") if index % 2 == 0 else ("tl", "rust")
            for label in order:
                exe = str(rust if label == "rust" else tl)
                elapsed, rc = run_once(exe, web, change, f"m-{label}", work)
                if rc != 0:
                    raise SystemExit(f"{label} failed for {name}: exit {rc}")
                timings[label].append(elapsed)
        descriptor["rust_median"] = statistics.median(timings["rust"])
        descriptor["tl_median"] = statistics.median(timings["tl"])
        descriptor["rust_runs"] = timings["rust"]
        descriptor["tl_runs"] = timings["tl"]
        descriptor["ratio_rust_over_tl"] = descriptor["rust_median"] / descriptor["tl_median"]
        results["cases"].append(descriptor)
        print(
            f"{name:7s} web={descriptor['web_bytes']/1e6:6.3f}MB "
            f"p={descriptor['p_bytes']/1e3:7.1f}KB "
            f"rust={descriptor['rust_median']*1000:8.1f}ms "
            f"tl={descriptor['tl_median']*1000:8.1f}ms "
            f"ratio={descriptor['ratio_rust_over_tl']:.2f}x"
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
