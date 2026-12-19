#!/usr/bin/env python3
"""Stress-validate Rust e-TeX on the full woven TeX82 document (536 pages).

Runs the release e-TeX target and the release TeX target on the same
sources/tex.web -> tex.tex document, each with its own extended-mode / plain
format, and compares DVI bytes, transcripts, warnings and memory statistics.
The 3-page e-TRIP test is fast and broad; this test is large and exercises
the memory, font-info, string-pool and trie capacities with real content.
"""

from __future__ import annotations

import argparse
import json
import os
import re
import shutil
import subprocess
import sys
import tempfile
import time
from pathlib import Path

REPO = Path(__file__).resolve().parent.parent
FIXTURES = REPO / "tests" / "fixtures" / "tex" / "cases" / "plain" / "work"


def default_binary(name: str) -> Path:
    suffix = ".exe" if os.name == "nt" else ""
    for profile in ("release", "debug"):
        candidate = REPO / "target" / profile / f"{name}{suffix}"
        if candidate.is_file():
            return candidate
    return REPO / "target" / "release" / f"{name}{suffix}"


def default_webmac() -> Path:
    candidates = [
        Path(r"C:\texlive\2026\texmf-dist\tex\plain\knuth-lib\webmac.tex"),
        Path("/usr/share/texlive/texmf-dist/tex/plain/knuth-lib/webmac.tex"),
        Path("/usr/share/texmf-dist/tex/plain/knuth-lib/webmac.tex"),
        Path("/usr/share/texmf/tex/plain/knuth-lib/webmac.tex"),
    ]
    for candidate in candidates:
        if candidate.is_file():
            return candidate
    found = shutil.which("kpsewhich")
    if found:
        result = subprocess.run([found, "webmac.tex"], capture_output=True, text=True, check=False)
        if result.returncode == 0 and result.stdout.strip():
            return Path(result.stdout.strip())
    raise SystemExit("webmac.tex not found; pass --webmac PATH")


def run(command: list[str], cwd: Path, env: dict[str, str] | None = None) -> tuple[int, float, str, str]:
    started = time.perf_counter()
    result = subprocess.run(
        command,
        cwd=str(cwd),
        env=env,
        stdin=subprocess.DEVNULL,
        stdout=subprocess.PIPE,
        stderr=subprocess.PIPE,
        check=False,
    )
    elapsed = time.perf_counter() - started
    return (
        result.returncode,
        elapsed,
        result.stdout.decode("utf-8", errors="replace"),
        result.stderr.decode("utf-8", errors="replace"),
    )


def prepare_dir(path: Path, tex_tex: Path, webmac: Path, tex_ini: bool) -> None:
    path.mkdir(parents=True, exist_ok=True)
    for name in ("plain.tex", "hyphen.tex"):
        shutil.copyfile(FIXTURES / name, path / name)
    shutil.copyfile(webmac, path / "webmac.tex")
    shutil.copyfile(tex_tex, path / "tex.tex")
    if tex_ini:
        shutil.copyfile(FIXTURES / "tex.ini", path / "tex.ini")


def strip_identity_and_extended(lines: str) -> list[str]:
    kept = lines.splitlines()[1:]
    if kept and kept[0] == "entering extended mode":
        kept = kept[1:]
    return kept


def parse_output(stdout: str) -> tuple[int, int]:
    match = re.search(r"Output written on .*?\((\d+) pages?, (\d+) bytes\)\.", stdout)
    if not match:
        raise SystemExit("could not find output summary in stdout")
    return int(match.group(1)), int(match.group(2))


def parse_memory_stats(log: str) -> list[str]:
    lines = log.splitlines()
    try:
        start = lines.index("Here is how much of TeX's memory you used:") + 1
    except ValueError:
        raise SystemExit("no memory statistics found in tracingstats transcript")
    stats: list[str] = []
    for line in lines[start:]:
        if not line.strip() or line.startswith("Output written"):
            break
        stats.append(line)
    return stats


def mask_dvi_comment_timestamp(dvi: bytes) -> bytes:
    """Replace ASCII digits in the DVI preamble comment (normally the date)."""
    if len(dvi) < 15:
        return dvi
    masked = bytearray(dvi)
    comment_length = int.from_bytes(masked[13:15], "big")
    for index in range(15, min(15 + comment_length, len(masked))):
        if 48 <= masked[index] <= 57:
            masked[index] = 48
    return bytes(masked)


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--etex", default=str(default_binary("etex")))
    parser.add_argument("--tex", default=str(default_binary("tex")))
    parser.add_argument("--weave", default=str(default_binary("weave")))
    parser.add_argument("--webmac", default=None)
    parser.add_argument(
        "--tl-tex-dvi",
        default=None,
        help="optional TeX Live TeX DVI reference; compares ignoring the DVI comment timestamp",
    )
    parser.add_argument("--work-dir", default=None, help="keep working tree at this path")
    parser.add_argument("--json", default=None, help="optional JSON summary output")
    args = parser.parse_args()

    etex = Path(args.etex).resolve()
    tex = Path(args.tex).resolve()
    weave = Path(args.weave).resolve()
    webmac = Path(args.webmac).resolve() if args.webmac else default_webmac().resolve()
    for path, hint in ((etex, "cargo build --release -p etex"), (tex, "cargo build --release -p tex"), (weave, "cargo build --release -p weave"), (webmac, "pass --webmac PATH")):
        if not path.is_file():
            raise SystemExit(f"missing {path}; {hint}")

    temporary = args.work_dir is None
    root = Path(tempfile.mkdtemp(prefix="web2rust-etex-stress-")) if temporary else Path(args.work_dir).resolve()
    if not temporary:
        shutil.rmtree(root, ignore_errors=True)
        root.mkdir(parents=True)
    try:
        source_dir = root / "stage"
        source_dir.mkdir()
        rc, _, stdout, stderr = run([str(weave), str(REPO / "sources" / "tex.web")], source_dir)
        if rc != 0 or not (source_dir / "tex.tex").is_file():
            raise SystemExit(f"WEAVE failed ({rc}):\n{stdout}\n{stderr}")
        tex_tex = source_dir / "tex.tex"

        env = os.environ.copy()
        env["TEXFORMATS"] = "."
        env.pop("WEB2RUST_TERMINAL_WIDTH", None)
        etex_dir = root / "etex"
        tex_dir = root / "tex"
        prepare_dir(etex_dir, tex_tex, webmac, tex_ini=False)
        prepare_dir(tex_dir, tex_tex, webmac, tex_ini=True)

        rc, build_etex_time, out, err = run(
            [str(etex), "-ini", "-interaction=nonstopmode", "*\\input plain \\dump \\endinput"],
            etex_dir,
            env,
        )
        if rc != 0 or not (etex_dir / "plain.fmt").is_file():
            raise SystemExit(f"e-TeX plain format build failed ({rc}):\n{out}\n{err}")
        rc, build_tex_time, out, err = run(
            [str(tex), "-ini", "-interaction=nonstopmode", "tex.ini"],
            tex_dir,
            env,
        )
        if rc != 0 or not (tex_dir / "tex.fmt").is_file():
            raise SystemExit(f"TeX plain format build failed ({rc}):\n{out}\n{err}")

        etex_rc, etex_time, etex_stdout, etex_stderr = run(
            [str(etex), "-interaction=nonstopmode", "-fmt=plain", "tex"], etex_dir, env
        )
        tex_rc, tex_time, tex_stdout, tex_stderr = run(
            [str(tex), "-interaction=nonstopmode", "tex"], tex_dir, env
        )
        if etex_rc != 0 or tex_rc != 0:
            raise SystemExit(f"document run failed: etex={etex_rc}, tex={tex_rc}\n{etex_stdout}\n{tex_stdout}")

        etex_dvi = (etex_dir / "tex.dvi").read_bytes()
        tex_dvi = (tex_dir / "tex.dvi").read_bytes()
        etex_log = (etex_dir / "tex.log").read_text(encoding="utf-8", errors="replace")
        tex_log = (tex_dir / "tex.log").read_text(encoding="utf-8", errors="replace")
        etex_pages, etex_bytes = parse_output(etex_stdout)
        tex_pages, tex_bytes = parse_output(tex_stdout)
        if etex_pages != 536 or etex_bytes != len(etex_dvi):
            raise SystemExit(f"unexpected e-TeX page/byte count: {etex_pages}/{etex_bytes}")
        if etex_dvi != tex_dvi:
            raise SystemExit("e-TeX and TeX produced different DVI bytes")
        if strip_identity_and_extended(etex_log) != strip_identity_and_extended(tex_log):
            raise SystemExit("e-TeX and TeX transcripts differ after banner/extended-mode lines")
        if strip_identity_and_extended(etex_stdout) != strip_identity_and_extended(tex_stdout):
            raise SystemExit("e-TeX and TeX stdout differ after banner/extended-mode lines")
        errors = etex_log.count("\n! ") + int(etex_log.startswith("! "))
        overfull = sum(line.startswith("Overfull") for line in etex_stdout.splitlines())
        if errors:
            raise SystemExit(f"e-TeX full-document run reported {errors} error(s)")
        if etex_stderr or tex_stderr:
            raise SystemExit(f"unexpected stderr: etex={etex_stderr!r}, tex={tex_stderr!r}")

        # Second e-TeX run with \tracingstats=1 prints final capacity usage.
        rc, stats_time, stats_stdout, stats_stderr = run(
            [str(etex), "-interaction=nonstopmode", "-fmt=plain", "\\tracingstats=1\\input tex"],
            etex_dir,
            env,
        )
        if rc != 0:
            raise SystemExit(f"e-TeX tracingstats run failed ({rc}):\n{stats_stdout}\n{stats_stderr}")
        stats = parse_memory_stats((etex_dir / "tex.log").read_text(encoding="utf-8", errors="replace"))

        summary = {
            "source_tex_sha256": __import__("hashlib").sha256(tex_tex.read_bytes()).hexdigest(),
            "pages": etex_pages,
            "dvi_bytes": etex_bytes,
            "dvi_sha256": __import__("hashlib").sha256(etex_dvi).hexdigest(),
            "dvi_identical_to_tex_port": True,
            "transcript_identical_after_banner": True,
            "overfull_hboxes": overfull,
            "errors": 0,
            "etex_build_seconds": build_etex_time,
            "tex_build_seconds": build_tex_time,
            "etex_run_seconds": etex_time,
            "tex_run_seconds": tex_time,
            "etex_stats_seconds": stats_time,
            "memory_stats": stats,
        }
        if args.tl_tex_dvi:
            tl_dvi_path = Path(args.tl_tex_dvi).resolve()
            tl_dvi = tl_dvi_path.read_bytes()
            identical = mask_dvi_comment_timestamp(etex_dvi) == mask_dvi_comment_timestamp(tl_dvi)
            summary["tl_tex_dvi"] = str(tl_dvi_path)
            summary["tl_tex_dvi_bytes"] = len(tl_dvi)
            summary["tl_dvi_identical_except_comment_timestamp"] = identical
            if not identical:
                raise SystemExit(
                    "DVI differs from the TeX Live reference beyond the preamble timestamp comment"
                )
        print(f"source tex.tex: {summary['source_tex_sha256']}")
        print(f"e-TeX: {etex_pages} pages, {etex_bytes} bytes, {etex_time:.3f} s (build plain.fmt {build_etex_time:.3f} s)")
        print(f"TeX:   {tex_pages} pages, {tex_bytes} bytes, {tex_time:.3f} s (build tex.fmt {build_tex_time:.3f} s)")
        print("DVI byte-identical to Rust TeX: yes")
        if args.tl_tex_dvi:
            print(
                f"TeX Live DVI: {len(tl_dvi)} bytes, identical except the preamble timestamp comment: yes"
            )
        print("transcripts/stdout identical after e-TeX banner + 'entering extended mode': yes")
        print(f"errors: 0, Overfull \\hbox warnings: {overfull}")
        print("e-TeX capacity usage:")
        for line in stats:
            print(f"  {line}")
        if args.json:
            Path(args.json).write_text(json.dumps(summary, indent=2) + "\n", encoding="utf-8")
        print(f"work dir: {root}" if not temporary else "temporary work dir removed")
        return 0
    finally:
        if temporary:
            shutil.rmtree(root, ignore_errors=True)


if __name__ == "__main__":
    sys.exit(main())
