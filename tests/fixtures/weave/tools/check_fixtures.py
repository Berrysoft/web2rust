#!/usr/bin/env python3
"""Replay the WEAVE reference fixtures against a candidate binary.

The fixtures were captured from the TeX Live 2026 Windows weave.exe.  Every
golden run happens in a fresh scratch directory staged from the manifest, so
nothing is written into the repository.

Usage (from anywhere; Python 3.9+):

    python tests/fixtures/weave/tools/check_fixtures.py \\
        --weave C:\\path\\to\\weave.exe

    # also report the informational (`match=info`) observations, treating
    # mismatches there as failures too (only meaningful for the reference exe)
    python .../check_fixtures.py --weave C:\\texlive\\2026\\bin\\windows\\weave.exe \\
        --include-info --strict-info

    # regenerate fixtures/captures in place from the reference binary
    python .../check_fixtures.py --capture \\
        --weave C:\\texlive\\2026\\bin\\windows\\weave.exe

Manifest semantics are documented in ../README.md.  In short:

  * `cwd` is relative to tests/fixtures/weave.  For `fixture` and
    `observation` rows the whole cwd directory is copied into the scratch
    working directory.  `cli` rows start in an empty directory.  `real` rows
    copy the repository-relative `inputs` files into the scratch directory
    under their basenames.
  * `argv` is the argument vector after the program name.
  * `outputs` maps "file relative to the scratch cwd" -> "expected bytes file
    relative to tests/fixtures/weave".  Every mapped file must exist after
    the run and match byte for byte.  No other file may be created or
    modified.
  * `stdout` / `stderr` / `exit` are compared as raw bytes; `.exit` is the
    decimal exit status without a trailing newline.
  * `match=exact` rows are strict.  `match=info` rows document reference
    build/OS/path-specific behaviour and are reported but not enforced unless
    --strict-info is given.

The 12 `cli` exact rows pin the reference build's help/version text.  A port
with its own banner/help wording will differ there; select rows with `--id`
or treat those diffs as expected.  The other 36 exact rows are candidate
goldens independent of argv[0].
"""

from __future__ import annotations

import argparse
import json
import shutil
import subprocess
import sys
import tempfile
from pathlib import Path

TOOLS = Path(__file__).resolve().parent
FIXTURES = TOOLS.parent
REPO = FIXTURES.parents[2]
MANIFEST = FIXTURES / "manifest.tsv"
COLUMNS = ["id", "kind", "match", "cwd", "argv", "inputs", "outputs",
           "stdout", "stderr", "exit", "description"]


def load_rows() -> list[dict]:
    # Plain TSV with raw JSON columns: split on tabs, then json.loads the three
    # JSON fields.  (descriptions must not contain tabs or newlines)
    lines = MANIFEST.read_text(encoding="utf-8").splitlines()
    if not lines or lines[0].split("\t") != COLUMNS:
        raise SystemExit("manifest.tsv: header must be: %s" % "\t".join(COLUMNS))
    rows = []
    for lineno, line in enumerate(lines[1:], start=2):
        if not line.strip():
            continue
        raw = dict(zip(COLUMNS, line.split("\t")))
        if len(line.split("\t")) != len(COLUMNS):
            raise SystemExit("manifest.tsv:%d: expected %d tab-separated columns" % (lineno, len(COLUMNS)))
        rows.append({
            "id": raw["id"],
            "kind": raw["kind"],
            "match": raw["match"],
            "cwd": raw["cwd"],
            "argv": json.loads(raw["argv"]),
            "inputs": json.loads(raw["inputs"]),
            "outputs": json.loads(raw["outputs"]),
            "stdout": raw["stdout"],
            "stderr": raw["stderr"],
            "exit": raw["exit"],
            "description": raw["description"],
        })
    return rows


def snapshot(root: Path) -> dict[str, bytes]:
    result = {}
    for path in sorted(root.rglob("*")):
        if path.is_file():
            result[path.relative_to(root).as_posix()] = path.read_bytes()
    return result


def stage(row: dict, scratch: Path) -> None:
    """Populate an empty scratch directory with the row's starting files."""
    kind = row["kind"]
    if kind == "real":
        for rel in row["inputs"]:
            src = REPO / rel
            if not src.is_file():
                raise SystemExit("missing real input %s (run from the web2rust checkout)" % src)
            shutil.copyfile(src, scratch / Path(rel).name)
    elif kind in ("fixture", "observation"):
        src_dir = FIXTURES / row["cwd"]
        if not src_dir.is_dir():
            # Empty work directories may not survive some git checkouts; a
            # missing cwd means "no starting files" for these kinds.
            return
        for path in sorted(src_dir.rglob("*")):
            if path.is_file():
                target = scratch / path.relative_to(src_dir)
                target.parent.mkdir(parents=True, exist_ok=True)
                shutil.copyfile(path, target)
    elif kind == "cli":
        pass
    else:
        raise SystemExit("unknown kind %r in row %s" % (kind, row["id"]))


def run_weave(exe: str, argv: list[str], cwd: Path) -> subprocess.CompletedProcess:
    return subprocess.run(
        [exe, *argv],
        cwd=str(cwd),
        stdin=subprocess.DEVNULL,
        stdout=subprocess.PIPE,
        stderr=subprocess.PIPE,
        timeout=300,
    )


def capture(rows: list[dict], exe: str) -> int:
    problems = 0
    for row in rows:
        with tempfile.TemporaryDirectory(prefix="weave-fixture-") as td:
            scratch = Path(td)
            stage(row, scratch)
            before = snapshot(scratch)
            proc = run_weave(exe, row["argv"], scratch)
            after = snapshot(scratch)

            for key, data in (("stdout", proc.stdout), ("stderr", proc.stderr)):
                target = FIXTURES / row[key]
                target.parent.mkdir(parents=True, exist_ok=True)
                target.write_bytes(data)
            exit_target = FIXTURES / row["exit"]
            exit_target.parent.mkdir(parents=True, exist_ok=True)
            exit_target.write_bytes(str(proc.returncode).encode("ascii"))

            for name, expected_rel in row["outputs"].items():
                if name not in after:
                    print("CAPTURE PROBLEM %s: expected output %r was not produced" % (row["id"], name))
                    problems += 1
                    continue
                target = FIXTURES / expected_rel
                target.parent.mkdir(parents=True, exist_ok=True)
                target.write_bytes(after[name])

            changed = {name for name in after if before.get(name) != after[name]}
            unexpected = sorted(changed - set(row["outputs"]))
            if unexpected:
                print("CAPTURE PROBLEM %s: unexpected created/modified files: %s" % (row["id"], unexpected))
                problems += 1

            print("captured %-34s rc=%s stdout=%-5d stderr=%-4d outputs=%s"
                  % (row["id"], proc.returncode, len(proc.stdout), len(proc.stderr),
                     ",".join(sorted(row["outputs"])) or "-"))
    return 1 if problems else 0


def check(rows: list[dict], exe: str, include_info: bool, strict_info: bool) -> int:
    exact_fail = 0
    exact_pass = 0
    info_pass = 0
    info_diff = 0
    for row in rows:
        if row["match"] == "info" and not include_info:
            continue
        with tempfile.TemporaryDirectory(prefix="weave-fixture-") as td:
            scratch = Path(td)
            stage(row, scratch)
            before = snapshot(scratch)
            proc = run_weave(exe, row["argv"], scratch)
            after = snapshot(scratch)

        diffs: list[str] = []

        exp_stdout = (FIXTURES / row["stdout"]).read_bytes()
        if proc.stdout != exp_stdout:
            diffs.append("stdout differs (got %d bytes, expected %d)" % (len(proc.stdout), len(exp_stdout)))
        exp_stderr = (FIXTURES / row["stderr"]).read_bytes()
        if proc.stderr != exp_stderr:
            diffs.append("stderr differs (got %d bytes, expected %d)" % (len(proc.stderr), len(exp_stderr)))
        exp_exit = (FIXTURES / row["exit"]).read_bytes().decode("ascii").strip()
        if str(proc.returncode) != exp_exit:
            diffs.append("exit differs (got %r, expected %r)" % (proc.returncode, exp_exit))

        for name, expected_rel in row["outputs"].items():
            expected = (FIXTURES / expected_rel).read_bytes()
            got = after.get(name)
            if got is None:
                diffs.append("output %r was not produced (expected %d bytes)" % (name, len(expected)))
            elif got != expected:
                diffs.append("output %r differs (got %d bytes, expected %d)" % (name, len(got), len(expected)))

        changed = {name for name in after if before.get(name) != after[name]}
        unexpected = sorted(changed - set(row["outputs"]))
        if unexpected:
            diffs.append("unexpected created/modified files: %s" % unexpected)

        if row["match"] == "exact":
            if diffs:
                exact_fail += 1
                print("FAIL  %-34s %s" % (row["id"], "; ".join(diffs)))
                print("      argv=%r cwd=%s" % (row["argv"], row["cwd"]))
            else:
                exact_pass += 1
                print("ok    %-34s rc=%s" % (row["id"], proc.returncode))
        else:
            if diffs:
                info_diff += 1
                if strict_info:
                    print("INFO-FAIL %-30s %s" % (row["id"], "; ".join(diffs)))
                else:
                    print("info-diff %-31s %s" % (row["id"], "; ".join(diffs)))
            else:
                info_pass += 1
                print("info-ok   %-31s rc=%s" % (row["id"], proc.returncode))

    print()
    print("exact: %d passed, %d failed; info: %d matched, %d differ%s"
          % (exact_pass, exact_fail, info_pass, info_diff,
             " (ignored; --strict-info to enforce)" if info_diff and not strict_info else ""))
    if exact_fail or (strict_info and info_diff):
        return 1
    return 0


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("--weave", required=True,
                        help="candidate weave executable (pass the reference path to verify fixtures)")
    parser.add_argument("--capture", action="store_true",
                        help="run the executable and overwrite captures/expected files in the fixture tree")
    parser.add_argument("--include-info", action="store_true",
                        help="also check match=info observation rows (default: exact rows only)")
    parser.add_argument("--strict-info", action="store_true",
                        help="count info-row differences as failures (implies --include-info)")
    parser.add_argument("--skip-info", action="store_true",
                        help="do not run info rows even with --include-info (no effect on exact rows)")
    parser.add_argument("--id", action="append", default=[],
                        help="only process this row id (repeatable)")
    args = parser.parse_args(argv)

    # Pass the literal string as argv[0]: the info captures embed argv[0] in
    # getopt diagnostics, so re-running the reference with the same path string
    # reproduces them byte for byte.
    exe = args.weave
    if not Path(exe).exists() and shutil.which(exe) is None:
        print("warning: --weave executable not found: %s" % exe, file=sys.stderr)

    rows = load_rows()
    if args.id:
        wanted = set(args.id)
        rows = [r for r in rows if r["id"] in wanted]
        missing = wanted - {r["id"] for r in rows}
        if missing:
            raise SystemExit("unknown row id(s): %s" % ", ".join(sorted(missing)))

    if args.capture:
        return capture(rows, exe)

    include_info = args.include_info or args.strict_info
    if args.skip_info:
        include_info = False
    return check(rows, exe, include_info, args.strict_info)


if __name__ == "__main__":
    sys.exit(main())
