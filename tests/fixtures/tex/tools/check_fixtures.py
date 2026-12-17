#!/usr/bin/env python3
"""Replay the TeX reference fixtures against a candidate `tex` binary.

The fixtures were captured from the TeX Live 2026 Windows reference:

    C:\\texlive\\2026\\bin\\windows\\tex.exe
    TeX 3.141592653 (TeX Live 2026), kpathsea version 6.4.2

Every case runs in a fresh scratch directory staged from the manifest, so
nothing is written into the repository.  See ../README.md for the manifest
schema and the normalization rules.

Usage (from anywhere; Python 3.9+):

    python tests/fixtures/tex/tools/check_fixtures.py \\
        --tex C:\\path\\to\\tex.exe

    # also check informational observations (and fail on any difference)
    python .../check_fixtures.py --tex ... --include-info --strict-info

    # regenerate captures/expected outputs in place from the reference
    python .../check_fixtures.py --capture \\
        --tex C:\\texlive\\2026\\bin\\windows\\tex.exe

    # optional: --dvitype/--pltotf override the tools looked up next to --tex
    # or on PATH; --only substring filters row ids; --timeout seconds.
"""

from __future__ import annotations

import argparse
import hashlib
import json
import os
import re
import shutil
import subprocess
import sys
import tempfile
from collections import OrderedDict
from pathlib import Path

TOOLS = Path(__file__).resolve().parent
FIXTURES = TOOLS.parent
MANIFEST = FIXTURES / "manifest.tsv"
COLUMNS = [
    "id", "case", "step", "kind", "match", "stage", "cwd", "argv", "stdin",
    "env", "outputs", "hashes", "stdout", "stderr", "exit", "description",
]
JSON_COLUMNS = {"argv", "env", "outputs", "hashes"}
EXE_KEYS = ("tex", "dvitype", "pltotf")


# --------------------------------------------------------------------------
# Manifest
# --------------------------------------------------------------------------

def load_manifest() -> list[dict]:
    raw_lines = MANIFEST.read_text(encoding="utf-8").splitlines()
    if not raw_lines or raw_lines[0].split("\t") != COLUMNS:
        raise SystemExit("manifest.tsv: header must be: %s" % "\t".join(COLUMNS))
    rows = []
    for lineno, line in enumerate(raw_lines[1:], start=2):
        if not line.strip():
            continue
        parts = line.split("\t")
        if len(parts) != len(COLUMNS):
            raise SystemExit(
                "manifest.tsv:%d: expected %d tab-separated columns, got %d"
                % (lineno, len(COLUMNS), len(parts))
            )
        raw = dict(zip(COLUMNS, parts))
        row = {
            "id": raw["id"],
            "case": raw["case"],
            "step": int(raw["step"]),
            "kind": raw["kind"],
            "match": raw["match"],
            "stage": raw["stage"],
            "cwd": raw["cwd"],
            "stdin": raw["stdin"],
            "stdout": raw["stdout"],
            "stderr": raw["stderr"],
            "exit": raw["exit"],
            "description": raw["description"],
        }
        for col in ("argv", "env", "outputs", "hashes"):
            try:
                row[col] = json.loads(raw[col])
            except json.JSONDecodeError as exc:
                raise SystemExit("manifest.tsv:%d: column %s: %s" % (lineno, col, exc))
        if row["kind"] not in ("cli", "fixture", "observation"):
            raise SystemExit("manifest.tsv:%d: bad kind %r" % (lineno, row["kind"]))
        if row["match"] not in ("exact", "normalized", "info"):
            raise SystemExit("manifest.tsv:%d: bad match %r" % (lineno, row["match"]))
        row["_lineno"] = lineno
        rows.append(row)
    seen = set()
    for row in rows:
        if row["id"] in seen:
            raise SystemExit("manifest.tsv: duplicate id %r" % row["id"])
        seen.add(row["id"])
    return rows


def write_manifest(rows: list[dict]) -> None:
    lines = ["\t".join(COLUMNS)]
    for row in rows:
        fields = []
        for col in COLUMNS:
            value = row[col]
            if col in JSON_COLUMNS:
                fields.append(json.dumps(value, ensure_ascii=True))
            else:
                fields.append(str(value))
        lines.append("\t".join(fields))
    with open(MANIFEST, "w", encoding="utf-8", newline="\n") as fh:
        fh.write("\n".join(lines) + "\n")


# --------------------------------------------------------------------------
# Timestamp normalization
# --------------------------------------------------------------------------

# TeX's log banner and \dump output embed the wall clock and the format's
# creation date; DVI output embeds its comment timestamp.  These three
# substitutions mask exactly those fields and nothing else.
_RE_DVI_COMMENT = re.compile(rb"TeX output \d{4}\.\d{2}\.\d{2}:\d{4}")
_RE_FMT_DATE = re.compile(
    rb"(\(preloaded format=[A-Za-z0-9_.-]+) \d{4}\.\d{1,2}\.\d{1,2}\)"
)
_RE_LOG_DATE = re.compile(
    rb"(?m)^(This is TeX(?:k)?, Version 3\.141592653[^\r\n]*?)"
    rb"  \d{1,2} [A-Z]{3} \d{4} \d{2}:\d{2}(?=\r?$)"
)


def normalize(data: bytes) -> bytes:
    """Mask only dynamic dates/times (documented byte-for-byte in README)."""
    data = _RE_DVI_COMMENT.sub(b"TeX output XXXX.XX.XX:XXXX", data)
    data = _RE_FMT_DATE.sub(rb"\1 <FMTDATE>)", data)
    data = _RE_LOG_DATE.sub(rb"\1  <DATE> <TIME>", data)
    return data


# The web2rust port deliberately prints its own identity instead of TeX Live's
# Web2C/TeXk banner and does not implement the TeXk-only notices.  With
# `--web2rust-identity`, map both identities to one canonical banner so the
# behavioral fixture comparisons stay meaningful; reference captures are not
# modified.
_RE_TEX_BANNER = re.compile(
    rb"(?m)^(This is TeX(?:k)?, Version 3\.141592653 )"
    rb"\((?:TeX Live 2026|web2rust)\)([^\r\n]*)"
)
_RE_TEX_LIVE_NOTICES = re.compile(
    rb"(?m)^[ \t]*(?:restricted \\write18 enabled\.|%&-line parsing enabled\.)"
    rb"[ \t]*\r?\n"
)


def normalize_identity(data: bytes) -> bytes:
    """Map TeX Live and web2rust identity banners to the web2rust wording."""
    data = _RE_TEX_BANNER.sub(
        lambda m: b"This is TeX, Version 3.141592653 (web2rust)" + m.group(2),
        data,
    )
    return _RE_TEX_LIVE_NOTICES.sub(b"", data)


# --------------------------------------------------------------------------
# Environment, tools, staging
# --------------------------------------------------------------------------

# These prefixes are removed from the inherited environment so a developer's
# TEXINPUTS/TEXMFVAR/etc. cannot perturb a fixture.  Row `env` is applied on
# top afterwards; placeholders `{scratch}` / `{fixtures}` are expanded.
ENV_STRIP_PREFIXES = (
    "TEX", "TFM", "KPATHSEA", "MKTEX", "MKTFM", "SOURCE_DATE", "FORCE_SOURCE",
    "WEB2RUST_TERMINAL_WIDTH",
)


def base_env() -> dict[str, str]:
    env = {
        k: v for k, v in os.environ.items()
        if not k.upper().startswith(ENV_STRIP_PREFIXES)
    }
    env["LC_ALL"] = "C"
    env["LANGUAGE"] = "C"
    return env


def default_tool(name: str, tex: str) -> str:
    tex_path = Path(tex)
    for cand in (name + ".exe", name):
        sibling = tex_path.with_name(cand)
        if sibling.is_file():
            return str(sibling)
    found = shutil.which(name)
    return found or name


def build_argv(row: dict, tools: dict[str, str], scratch: Path) -> list[str]:
    mapping = {("{%s}" % k): v for k, v in tools.items()}
    mapping["{scratch}"] = str(scratch)
    mapping["{fixtures}"] = str(FIXTURES)
    argv = []
    for token in row["argv"]:
        for key, value in mapping.items():
            token = token.replace(key, value)
        argv.append(token)
    return argv


def build_env(row: dict, scratch: Path) -> dict[str, str]:
    env = base_env()
    mapping = {"{scratch}": str(scratch), "{fixtures}": str(FIXTURES)}
    for key, value in row["env"].items():
        for token, replacement in mapping.items():
            value = value.replace(token, replacement)
        env[key] = value
    return env


def stage_cwd(cwd: str, scratch: Path) -> None:
    if cwd in ("", "-"):
        return
    src = FIXTURES / cwd
    if not src.is_dir():
        raise SystemExit("missing cwd directory %s" % src)
    for path in sorted(src.rglob("*")):
        if path.is_file():
            target = scratch / path.relative_to(src)
            target.parent.mkdir(parents=True, exist_ok=True)
            shutil.copyfile(path, target)


def snapshot(root: Path) -> dict[str, bytes]:
    result = {}
    for path in sorted(root.rglob("*")):
        if path.is_file():
            result[path.relative_to(root).as_posix()] = path.read_bytes()
    return result


def sha256_bytes(data: bytes) -> str:
    return hashlib.sha256(data).hexdigest()


# --------------------------------------------------------------------------
# Capture
# --------------------------------------------------------------------------

def write_fixture_file(rel: str, data: bytes) -> None:
    target = FIXTURES / rel
    target.parent.mkdir(parents=True, exist_ok=True)
    target.write_bytes(data)


def capture(rows: list[dict], tools: dict[str, str], timeout: float) -> int:
    problems = 0
    cases: "OrderedDict[str, list[dict]]" = OrderedDict()
    for row in rows:
        cases.setdefault(row["case"], []).append(row)
    for case, crows in cases.items():
        with tempfile.TemporaryDirectory(prefix="tex-fixture-") as td:
          scratch = Path(td).resolve()
          staged = False
          for row in sorted(crows, key=lambda r: r["step"]):
              if not staged:
                  stage_cwd(row["cwd"], scratch)
                  staged = True
              before = snapshot(scratch)
  
              stdin_bytes = (FIXTURES / row["stdin"]).read_bytes() if row["stdin"] != "-" else b""
              try:
                  proc = subprocess.run(
                      build_argv(row, tools, scratch),
                      cwd=str(scratch),
                      input=stdin_bytes,
                      stdout=subprocess.PIPE,
                      stderr=subprocess.PIPE,
                      env=build_env(row, scratch),
                      timeout=timeout,
                  )
              except subprocess.TimeoutExpired:
                  print("CAPTURE PROBLEM %s: timed out after %ss" % (row["id"], timeout))
                  problems += 1
                  continue
              after = snapshot(scratch)
  
              write_fixture_file(row["stdout"], proc.stdout)
              write_fixture_file(row["stderr"], proc.stderr)
              write_fixture_file(row["exit"], str(proc.returncode).encode("ascii"))
  
              if row["kind"] != "observation":
                  for name, expected_rel in row["outputs"].items():
                      if name not in after:
                          print("CAPTURE PROBLEM %s: expected output %r was not produced"
                                % (row["id"], name))
                          problems += 1
                          continue
                      write_fixture_file(expected_rel, after[name])
  
                  changed = {n for n in after if before.get(n) != after[n]}
                  allowed = set(row["outputs"]) | set(row["hashes"])
                  unexpected = sorted(changed - allowed)
                  if unexpected:
                      print("CAPTURE PROBLEM %s: unexpected created/modified files: %s"
                            % (row["id"], unexpected))
                      problems += 1
  
                  # Refresh recorded hashes from this run (keeping volatile flags).
                  new_hashes = {}
                  for name, spec in row["hashes"].items():
                      if name not in after:
                          print("CAPTURE PROBLEM %s: hashed file %r missing" % (row["id"], name))
                          problems += 1
                          continue
                      entry = {"size": len(after[name]), "sha256": sha256_bytes(after[name])}
                      if isinstance(spec, dict) and spec.get("volatile"):
                          entry["volatile"] = True
                      new_hashes[name] = entry
                  row["hashes"] = new_hashes
  
              print("captured %-32s rc=%-2s stdout=%-5d stderr=%-4d outputs=%s"
                    % (row["id"], proc.returncode, len(proc.stdout), len(proc.stderr),
                       ",".join(sorted(row["outputs"])) or "-"))
    write_manifest(rows)
    print("manifest.tsv updated (%d rows)" % len(rows))
    return 1 if problems else 0


# --------------------------------------------------------------------------
# Check
# --------------------------------------------------------------------------

def compare_bytes(match: str, actual: bytes, expected: bytes,
                  web2rust_identity: bool = False) -> bool:
    if web2rust_identity:
        actual = normalize_identity(actual)
        expected = normalize_identity(expected)
    if match == "normalized":
        return normalize(actual) == normalize(expected)
    return actual == expected


def first_difference(actual: bytes, expected: bytes, limit: int = 300) -> str:
    n = min(len(actual), len(expected))
    for i in range(n):
        if actual[i] != expected[i]:
            return "first diff at byte %d: actual %r expected %r" % (
                i, actual[max(0, i - 30):i + 60], expected[max(0, i - 30):i + 60])
    if len(actual) != len(expected):
        return "length differs: actual %d expected %d (common prefix %d bytes)" % (
            len(actual), len(expected), n)
    return ""


def check(rows: list[dict], tools: dict[str, str], timeout: float,
          include_info: bool, strict_info: bool, only: str | None,
          web2rust_identity: bool = False) -> int:
    if only:
        rows = [r for r in rows if only in r["id"]]
        if not rows:
            raise SystemExit("--only %r matched no rows" % only)

    cases: "OrderedDict[str, list[dict]]" = OrderedDict()
    for row in rows:
        if row["match"] == "info" and not include_info:
            continue
        cases.setdefault(row["case"], []).append(row)

    exact_fail = exact_pass = info_pass = info_diff = skipped = 0
    for case, crows in cases.items():
        crows = sorted(crows, key=lambda r: r["step"])
        with tempfile.TemporaryDirectory(prefix="tex-fixture-") as td:
            scratch = Path(td).resolve()
            staged = False
            for row in crows:
                if (row["match"] == "info" and not include_info):
                    continue
                if not staged:
                    stage_cwd(row["cwd"], scratch)
                    staged = True
                before = snapshot(scratch)
                stdin_bytes = (FIXTURES / row["stdin"]).read_bytes() if row["stdin"] != "-" else b""
                try:
                    proc = subprocess.run(
                        build_argv(row, tools, scratch),
                        cwd=str(scratch),
                        input=stdin_bytes,
                        stdout=subprocess.PIPE,
                        stderr=subprocess.PIPE,
                        env=build_env(row, scratch),
                        timeout=timeout,
                    )
                except subprocess.TimeoutExpired:
                    print("FAIL %-32s timed out after %ss" % (row["id"], timeout))
                    exact_fail += 1
                    continue
                after = snapshot(scratch)

                is_info = row["match"] == "info"
                errors: list[str] = []

                for key, actual in (("stdout", proc.stdout), ("stderr", proc.stderr)):
                    expected_path = FIXTURES / row[key]
                    if not expected_path.is_file():
                        errors.append("%s: missing expected capture %s" % (key, row[key]))
                        continue
                    expected = expected_path.read_bytes()
                    mode = "exact" if is_info else row["match"]
                    # --help/--version are implementation-owned text: a port
                    # with a different identity legitimately prints its own.
                    if (web2rust_identity and key == "stdout"
                            and row["stdout"] in ("cli/help.stdout", "cli/version.stdout")):
                        continue
                    if not compare_bytes(mode, actual, expected, web2rust_identity):
                        errors.append("%s differs (%s)" % (key, first_difference(actual, expected)))

                expected_exit = (FIXTURES / row["exit"]).read_bytes()
                actual_exit = str(proc.returncode).encode("ascii")
                if actual_exit != expected_exit:
                    errors.append("exit differs: actual %s expected %s"
                                  % (proc.returncode, expected_exit.decode("ascii", "replace")))

                if not is_info:
                    for name, expected_rel in row["outputs"].items():
                        if name not in after:
                            errors.append("expected output %r was not produced" % name)
                            continue
                        expected_path = FIXTURES / expected_rel
                        if not expected_path.is_file():
                            errors.append("missing expected file %s" % expected_rel)
                            continue
                        expected = expected_path.read_bytes()
                        if not compare_bytes(row["match"], after[name], expected, web2rust_identity):
                            errors.append("output %s differs (%s)"
                                          % (name, first_difference(after[name], expected)))

                    changed = {n for n in after if before.get(n) != after[n]}
                    allowed = set(row["outputs"]) | set(row["hashes"])
                    unexpected = sorted(changed - allowed)
                    if unexpected:
                        errors.append("unexpected created/modified files: %s" % unexpected)

                    for name, spec in row["hashes"].items():
                        if name not in after:
                            errors.append("hashed file %r missing" % name)
                            continue
                        data = after[name]
                        if isinstance(spec, dict):
                            if "size" in spec and len(data) != spec["size"]:
                                errors.append("hash file %s: size actual %d expected %s"
                                              % (name, len(data), spec["size"]))
                            volatile = bool(spec.get("volatile"))
                            if "sha256" in spec and spec["sha256"] and not volatile:
                                if sha256_bytes(data) != spec["sha256"]:
                                    errors.append("hash file %s: sha256 differs" % name)
                        elif isinstance(spec, str) and sha256_bytes(data) != spec:
                            errors.append("hash file %s: sha256 differs" % name)

                tag = "INFO" if is_info else "PASS"
                if errors:
                    if is_info:
                        info_diff += 1
                        tag = "INFO-DIFF"
                    else:
                        exact_fail += 1
                        tag = "FAIL"
                elif is_info:
                    info_pass += 1
                else:
                    exact_pass += 1
                line = "%-9s %-32s case=%-18s stage=%-12s rc=%-2s %s" % (
                    tag, row["id"], case, row["stage"], proc.returncode,
                    "outputs=" + (",".join(sorted(row["outputs"])) or "-"))
                print(line)
                for err in errors:
                    print("          " + err)

    print("\n%d rows passed, %d failed, %d info passed, %d info differed (skipped info rows: %d)"
          % (exact_pass, exact_fail, info_pass, info_diff, skipped))
    if info_diff and strict_info:
        return 1
    return 1 if exact_fail else 0


# --------------------------------------------------------------------------
# Main
# --------------------------------------------------------------------------

def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description=__doc__,
                                     formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("--tex", required=True, help="path to the TeX executable under test")
    parser.add_argument("--dvitype", default=None,
                        help="dvitype executable (default: beside --tex, then PATH)")
    parser.add_argument("--pltotf", default=None,
                        help="pltotf executable (default: beside --tex, then PATH)")
    parser.add_argument("--capture", action="store_true",
                        help="regenerate fixtures/captures from the reference binary")
    parser.add_argument("--include-info", action="store_true",
                        help="also evaluate match=info observation rows")
    parser.add_argument("--strict-info", action="store_true",
                        help="treat info-row differences as failures")
    parser.add_argument("--web2rust-identity", action="store_true",
                        help="normalize TeX Live banner/TeXk notices to the web2rust identity "
                             "and do not byte-compare cli help/version text")
    parser.add_argument("--only", default=None, help="only rows whose id contains this substring")
    parser.add_argument("--timeout", type=float, default=180.0,
                        help="per-process timeout in seconds (default 180)")
    args = parser.parse_args(argv)

    tools = {
        "tex": args.tex,
        "dvitype": args.dvitype or default_tool("dvitype", args.tex),
        "pltotf": args.pltotf or default_tool("pltotf", args.tex),
    }
    rows = load_manifest()
    if args.capture:
        return capture(rows, tools, args.timeout)
    return check(rows, tools, args.timeout, args.include_info, args.strict_info,
                 args.only, args.web2rust_identity)


if __name__ == "__main__":
    sys.exit(main())
