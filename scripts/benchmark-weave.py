#!/usr/bin/env python3
"""Benchmark the Rust WEAVE target against TeX Live 2026 weave.exe.

Each case runs both engines on the same WEB source (no change file), checks
that the generated `.tex` is byte-identical, and reports medians over
alternating runs with one unrecorded warm-up per engine.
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
    candidate = Path(r"C:\texlive\2026\bin\windows\weave.exe")
    if candidate.is_file():
        return str(candidate)
    return shutil.which("weave") or "weave"


def default_rust_weave() -> str:
    suffix = ".exe" if os.name == "nt" else ""
    return str(REPO / "target" / "release" / f"weave{suffix}")


CASES = [
    ("tangle", "sources/tangle.web"),
    ("weave", "sources/weave.web"),
    ("tex", "sources/tex.web"),
]


def run_once(exe: str, web: str, out_name: str, cwd: Path) -> tuple[float, int]:
    try:
        (cwd / out_name).unlink()
    except FileNotFoundError:
        pass
    started = time.perf_counter()
    result = subprocess.run(
        [exe, web, "-", out_name],
        cwd=str(cwd),
        stdin=subprocess.DEVNULL,
        stdout=subprocess.DEVNULL,
        stderr=subprocess.DEVNULL,
        check=False,
    )
    return time.perf_counter() - started, result.returncode


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--rust-weave", default=default_rust_weave())
    parser.add_argument("--tl-weave", default=default_tl())
    parser.add_argument("--runs", type=int, default=7)
    parser.add_argument("--json", default=None)
    parser.add_argument("--work-dir", default=None)
    args = parser.parse_args()

    rust = Path(args.rust_weave).resolve()
    tl = Path(args.tl_weave).resolve()
    for label, path in (("Rust weave", rust), ("TeX Live weave", tl)):
        if not path.is_file():
            raise SystemExit(f"missing {label}: {path}")
    if args.work_dir:
        work = Path(args.work_dir).resolve()
        if work.exists():
            shutil.rmtree(work)
        work.mkdir(parents=True)
    else:
        work = Path(tempfile.mkdtemp(prefix="web2rust-weave-bench-"))
    for name, web in CASES:
        source = REPO / web
        if not source.is_file():
            raise SystemExit(f"missing input: {source}")
        dst = work / Path(web).name
        shutil.copyfile(source, dst)

    results: dict[str, object] = {"runs": args.runs, "cases": []}
    for name, web in CASES:
        descriptor = {"name": name, "web": web, "web_bytes": (REPO / web).stat().st_size}
        for label, exe, out in (("rust", str(rust), "warm-rs.tex"), ("tl", str(tl), "warm-tl.tex")):
            _, rc = run_once(exe, Path(web).name, out, work)
            if rc != 0:
                raise SystemExit(f"{label} warm-up failed for {name}: exit {rc}")
        rust_tex = (work / "warm-rs.tex").read_bytes()
        tl_tex = (work / "warm-tl.tex").read_bytes()
        if rust_tex != tl_tex:
            raise SystemExit(f"output mismatch for {name}: .tex differs")
        descriptor["tex_bytes"] = len(rust_tex)

        timings: dict[str, list[float]] = {"rust": [], "tl": []}
        for index in range(args.runs):
            order = ("rust", "tl") if index % 2 == 0 else ("tl", "rust")
            for label in order:
                exe = str(rust if label == "rust" else tl)
                elapsed, rc = run_once(exe, Path(web).name, f"m-{label}.tex", work)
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
            f"tex={descriptor['tex_bytes']/1e6:6.3f}MB "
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
