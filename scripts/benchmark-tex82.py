#!/usr/bin/env python3
"""Benchmark release Rust TeX against TeX Live tex.exe on the woven TeX82 document.

Both engines typeset the same `tex.tex` with a prebuilt plain format.  Format
construction, WEAVE, and DVI->PDF conversion are excluded from the timing.
Each measured run starts with no tex.dvi/tex.log/CONTENTS.tex outputs.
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
FIXTURES = REPO / "tests" / "fixtures" / "tex"
OUTPUT_NAMES = ("tex.dvi", "tex.log", "CONTENTS.tex")


def default_tl_tex() -> str:
    candidate = Path(r"C:\texlive\2026\bin\windows\tex.exe")
    if candidate.is_file():
        return str(candidate)
    return shutil.which("tex") or "tex"


def default_rust_tex() -> str:
    suffix = ".exe" if os.name == "nt" else ""
    return str(REPO / "target" / "release" / f"tex{suffix}")


def default_weave() -> Path:
    suffix = ".exe" if os.name == "nt" else ""
    release = REPO / "target" / "release" / f"weave{suffix}"
    debug = REPO / "target" / "debug" / f"weave{suffix}"
    return release if release.is_file() else debug


def default_webmac() -> str:
    candidates = [
        Path(r"C:\texlive\2026\texmf-dist\tex\plain\knuth-lib\webmac.tex"),
        Path("/usr/share/texlive/texmf-dist/tex/plain/knuth-lib/webmac.tex"),
        Path("/usr/share/texmf-dist/tex/plain/knuth-lib/webmac.tex"),
        Path("/usr/share/texmf/tex/plain/knuth-lib/webmac.tex"),
    ]
    for candidate in candidates:
        if candidate.is_file():
            return str(candidate)
    kpsewhich = shutil.which("kpsewhich")
    if kpsewhich:
        result = subprocess.run(
            [kpsewhich, "webmac.tex"], capture_output=True, text=True, check=False
        )
        if result.returncode == 0 and result.stdout.strip():
            return result.stdout.strip()
    raise SystemExit("webmac.tex not found; pass --webmac PATH")


def run_tex(exe: str, cwd: Path, env: dict[str, str]) -> tuple[float, int]:
    started = time.perf_counter()
    result = subprocess.run(
        [exe, "-interaction=nonstopmode", "tex"],
        cwd=str(cwd),
        env=env,
        stdin=subprocess.DEVNULL,
        stdout=subprocess.DEVNULL,
        stderr=subprocess.DEVNULL,
        check=False,
    )
    elapsed = time.perf_counter() - started
    return elapsed, result.returncode


def clean_outputs(directory: Path) -> None:
    for name in OUTPUT_NAMES:
        try:
            (directory / name).unlink()
        except FileNotFoundError:
            pass


def copy_files(source: Path, destination: Path, names: tuple[str, ...]) -> None:
    for name in names:
        shutil.copyfile(source / name, destination / name)


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument(
        "--rust-tex", default=default_rust_tex()
    )
    parser.add_argument(
        "--weave",
        default=None,
        help="WEAVE binary; default release weave then debug weave",
    )
    parser.add_argument("--tl-tex", default=default_tl_tex())
    parser.add_argument("--webmac", default=None)
    parser.add_argument("--runs", type=int, default=5)
    parser.add_argument("--work-dir", default=None, help="instance directory (default: temp)")
    parser.add_argument("--json", default=None, help="optional JSON output path")
    args = parser.parse_args()

    rust_tex = Path(args.rust_tex).resolve()
    if not rust_tex.is_file():
        raise SystemExit(f"missing {rust_tex}; run `cargo build --release -p tex` first")
    tl_tex = Path(args.tl_tex).resolve()
    if not tl_tex.is_file():
        raise SystemExit(f"missing TeX Live tex.exe: {tl_tex}")
    if args.weave:
        weave = Path(args.weave).resolve()
    else:
        weave = default_weave()
    if not weave.is_file():
        raise SystemExit(f"missing weave executable: {weave}")
    webmac = Path(args.webmac or default_webmac()).resolve()
    if not webmac.is_file():
        raise SystemExit(f"missing webmac.tex: {webmac}")

    if args.work_dir:
        instance = Path(args.work_dir).resolve()
        if instance.exists():
            shutil.rmtree(instance)
        instance.mkdir(parents=True)
    else:
        instance = Path(tempfile.mkdtemp(prefix="web2rust-tex82-bench-"))
    stage = instance / "stage"
    rust_dir = instance / "rust-run"
    tl_dir = instance / "tl-run"
    for directory in (stage, rust_dir, tl_dir):
        directory.mkdir()

    # Build a plain format for Rust TeX once (outside the timing).
    for entry in (FIXTURES / "cases" / "plain" / "work").iterdir():
        if entry.is_file():
            shutil.copyfile(entry, stage / entry.name)
    pool = REPO / "build" / "tex.pool"
    if not pool.is_file():
        raise SystemExit(
            f"missing {pool}; run `pwsh -File scripts/regenerate-tex.ps1` first"
        )
    shutil.copyfile(pool, stage / "TEX.POOL")
    shutil.copyfile(webmac, stage / "webmac.tex")
    env = dict(os.environ)
    for variable in (
        "TEXINPUTS",
        "TEXFONTS",
        "TEXFORMATS",
        "TEXMFCNF",
        "WEB2RUST_TEXMF",
        "WEB2RUST_TEXMF_TFM",
    ):
        env.pop(variable, None)

    format_run = subprocess.run(
        [str(rust_tex), "-ini", "-interaction=nonstopmode", "tex.ini"],
        cwd=str(stage),
        env=env,
        stdin=subprocess.DEVNULL,
        stdout=subprocess.DEVNULL,
        stderr=subprocess.DEVNULL,
        check=False,
    )
    if format_run.returncode != 0 or not (stage / "tex.fmt").is_file():
        raise SystemExit("failed to build plain tex.fmt with the Rust TeX binary")

    weave_run = subprocess.run(
        [str(weave), str(REPO / "sources" / "tex.web")],
        cwd=str(stage),
        env=env,
        stdin=subprocess.DEVNULL,
        stdout=subprocess.DEVNULL,
        stderr=subprocess.DEVNULL,
        check=False,
    )
    if weave_run.returncode != 0 or not (stage / "tex.tex").is_file():
        raise SystemExit("failed to weave sources/tex.web into tex.tex")
    tex_tex = stage / "tex.tex"
    tex_size = tex_tex.stat().st_size
    print(f"tex.tex: {tex_size} bytes ({instance})")

    # Rust TeX needs its own raw format and TEX.POOL; TeX Live uses its installed format.
    copy_files(stage, rust_dir, ("tex.tex", "webmac.tex", "tex.fmt", "TEX.POOL"))
    copy_files(stage, tl_dir, ("tex.tex", "webmac.tex"))

    # Warm up both binaries; warm-up outputs are not included in the numbers.
    for label, directory in (("rust", rust_dir), ("tl", tl_dir)):
        clean_outputs(directory)
        elapsed, code = run_tex(str(rust_tex if label == "rust" else tl_tex), directory, env)
        if code != 0 or not (directory / "tex.dvi").is_file():
            raise SystemExit(f"{label} warm-up failed (exit {code})")
        print(f"warm-up {label}: {elapsed:.3f}s")

    timings: dict[str, list[float]] = {"rust": [], "tl": []}
    dvi_sizes: dict[str, set[int]] = {"rust": set(), "tl": set()}
    engines = {
        "rust": (str(rust_tex), rust_dir),
        "tl": (str(tl_tex), tl_dir),
    }
    for round_index in range(args.runs):
        order = ["rust", "tl"] if round_index % 2 == 0 else ["tl", "rust"]
        for label in order:
            executable, directory = engines[label]
            clean_outputs(directory)
            elapsed, code = run_tex(executable, directory, env)
            if code != 0:
                raise SystemExit(f"{label} measured run {round_index + 1} failed (exit {code})")
            dvi_sizes[label].add((directory / "tex.dvi").stat().st_size)
            timings[label].append(elapsed)
            print(f"run {round_index + 1:2d} {label:4s}: {elapsed:.3f}s")

    table: dict[str, dict[str, float]] = {}
    for label in ("rust", "tl"):
        values = timings[label]
        table[label] = {
            "runs": values,
            "median": statistics.median(values),
            "mean": statistics.mean(values),
            "min": min(values),
            "max": max(values),
        }
    rust_median = table["rust"]["median"]
    tl_median = table["tl"]["median"]
    print()
    print(f"Rust release median: {rust_median:.3f}s  (mean {table['rust']['mean']:.3f}s)")
    print(f"TeX Live median:     {tl_median:.3f}s  (mean {table['tl']['mean']:.3f}s)")
    print(f"Rust / TeX Live:    {rust_median / tl_median:.2f}x")
    print(f"DVI sizes: Rust {sorted(dvi_sizes['rust'])}; TeX Live {sorted(dvi_sizes['tl'])}")

    summary = {
        "tex_bytes": tex_size,
        "runs": args.runs,
        "rust": table["rust"],
        "texlive": table["tl"],
        "ratio_rust_over_texlive": rust_median / tl_median,
        "dvi_bytes": {
            "rust": sorted(dvi_sizes["rust"]),
            "texlive": sorted(dvi_sizes["tl"]),
        },
    }
    if args.json:
        target = Path(args.json)
        target.parent.mkdir(parents=True, exist_ok=True)
        target.write_text(json.dumps(summary, indent=2) + "\n", encoding="utf-8")
        print(f"wrote {target}")
    print(f"instance directory kept at {instance}")
    return 0


if __name__ == "__main__":
    sys.exit(main())
