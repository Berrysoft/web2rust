# WEAVE reference fixtures

Golden captures from the TeX Live 2026 Windows reference binary:

```
C:\texlive\2026\bin\windows\weave.exe
WEAVE 4.5 (TeX Live 2026), kpathsea version 6.4.2
```

Captured 2026-12-16 on Windows (NT 10.0.26340) with plain Python
`subprocess.run([exe, *argv], cwd=scratch, stdin=DEVNULL, stdout=PIPE,
stderr=PIPE)` and `Path.write_bytes`; nothing is decoded, re-encoded, or
line-ending-normalized. Every capture is reproducible with
[`tools/check_fixtures.py --capture`](#replaying-and-recapturing).

**WEAVE writes no `.idx` file and no `.pool` file.** WEAVE 4.5 produces a
single output, the `.tex` document; the cross-reference index, module-name
list and table of contents are all embedded in that file. There is no
`.idx` string in the binary and no `.idx` file in any run below (default,
`-x`, `-p`, changes, errors, or the real sources). Any expected `.idx` output
would be wrong. `-x` removes the index block and its `Writing the index...`
progress line from stdout, and ends the `.tex` with `\vfill\end`.

**Byte-exactness warning:** the reference's stdout and stderr are C text-mode
streams, so every `\n` it writes there becomes `\r\n`. All `.stdout`/`.stderr`
captures in this tree therefore contain **only CRLF** line endings (checked:
no bare LF and no bare CR anywhere in them). In contrast, the `.tex` outputs
and the `.web`, `.ch`, `.txt` inputs contain **only LF** (no CR bytes at all;
`weave.tex` uses the raw 0x0A newline writer). The `.exit` files are the
decimal status without a trailing newline (`0` or `1`).

A nested [`.gitattributes`](.gitattributes) marks everything below this
directory `-text` so git cannot normalize any of those bytes. The root
[`.gitattributes`](../../../.gitattributes) now also covers
`tests/fixtures/weave/**`; the nested file is kept as a local reminder and
makes the tree self-contained if the root entry is ever moved.

There are **61 manifest rows**: 48 exact rows (33 hand-written fixture runs,
12 CLI runs, 3 real-world runs) and 13 `match=info` observations.

## Layout

```
manifest.tsv                  machine-readable index (see below)
README.md                     this file
.gitattributes                * -text (raw bytes)
inputs/                       canonical hand-written sources (15 .web/.ch files)
                              plus inputs/weave.ch (TeX Live weave.ch, for the real row)
cases/<id>/                   one hand-written fixture run:
  work/                       starting files for the run
  stdout, stderr, exit        raw reference captures
  expected/<name>             exact bytes expected for each output file
cli/                          exact --help and --version captures (shared by 12 rows)
real/<id>/                    real-world goldens from workspace sources:
  stdout, stderr, exit
  expected/<name>
observations/<id>/            info-only diagnostic captures:
  work/                       starting files (a .keep marker when otherwise empty)
  stdout, stderr, exit
  expected/<name>             outputs to verify where deterministic
tools/check_fixtures.py       manifest replay / live reference comparison / capture tool
```

The canonical `.web` programs are in [`inputs/`](inputs/); `cases/*/work/`
holds a byte-identical copy (or a renamed copy such as `dotted.name` or
`sub/basic.web`) of just the starting files for that invocation. The inputs are
deliberately small (a handful of lines each) so failures point at one rule.

## Manifest

`manifest.tsv` is plain tab-separated text; the JSON columns are written
verbatim (no CSV quoting), so `line.split("\t")` + `json.loads` works exactly
like in `tests/fixtures/tangle/manifest.tsv`.

| column | meaning |
| --- | --- |
| `id` | unique case id |
| `kind` | `fixture` (hand-written WEB run), `real` (workspace sources), `cli` (help/version), `observation` (info capture) |
| `match` | `exact` = strict golden; `info` = reference observation, build/OS/path wording is not a portability requirement |
| `cwd` | working directory relative to this fixture directory |
| `argv` | JSON array of arguments after the program name |
| `inputs` | JSON array of repository-relative files staged into the scratch cwd (only for `real` rows; otherwise `[]`) |
| `outputs` | JSON object: generated file (relative to cwd) -> expected-bytes path (relative to this directory) |
| `stdout`, `stderr`, `exit` | capture files (relative to this directory) |
| `description` | what the row pins down |

Staging rules used by `tools/check_fixtures.py` (and the easiest way to read
`cwd`):

* `fixture` / `observation`: copy the contents of `cwd` into a fresh scratch
  directory and run there. No captures are written into the repository.
  (A `.keep` file marks otherwise-empty work dirs; a missing `cwd` directory
  is treated as empty, for checkouts that drop empty dirs.)
* `cli`: run in an empty scratch directory.
* `real`: copy each `inputs` entry (relative to the repository root, e.g.
  `sources/weave.web`) into a fresh scratch directory under its basename, then
  run there. Nothing in `sources/` or `inputs/` is modified.
* `outputs` lists every file the run is expected to create or modify. After the
  run each mapped file must exist and equal its expected bytes, and **no other
  file** may be created or modified. A file listed in `outputs` may also be
  expected to stay unchanged; the only such rows here are stale outputs that
  are truncated (`basic-stale-output`, `missing-web-file`, `missing-change-file`).
* stdout, stderr, and the `.exit` text are compared as raw bytes.

## Hand-written `.web`/`.ch` inputs

| input | purpose |
| --- | --- |
| [`inputs/basic.web`](inputs/basic.web) | Small valid program: two `@*` modules, one `@d` string macro, `@p` Pascal text. Default `.tex` is 410 bytes: `\input webmac`, `\N1.`/`\N2.`, `\D`, `\inx...\fin\con`. |
| [`inputs/basic.ch`](inputs/basic.ch) | Valid change file: header comment, one `@x`/`@y`/`@z` hunk replacing `writeln(greeting)` with a new string. |
| [`inputs/rich.web`](inputs/rich.web) | Named Pascal modules introduced as `@<Main program@>=` etc. after a module delimiter, `@<...@>` references inside Pascal text, `@^`/`@.`/`@:` index terms in prose, `@d` parametric macros, unnamed `@ ` modules. Two named modules are never referenced, giving the harmless `! Never used: <...>` warnings. |
| [`inputs/rich.ch`](inputs/rich.ch) | Valid change to `rich.web`; marks modules 5 and 6 changed. |
| [`inputs/index.web`](inputs/index.web) | `@^Roman entry@>`, `@.Typewriter entry@>`, `@:wildcard entry@>` index controls and `@!var` definition flag; shows the three index-entry forms in `\inx...\fin`. |
| [`inputs/verbatim.web`](inputs/verbatim.web) | `@=...@>` verbatim and `@t...@>` TeX strings inside Pascal text; output uses `\=...` and `\hbox{...}`. |
| [`inputs/prose.web`](inputs/prose.web) | Prose only, no Pascal text: no warning, an extra empty unnamed module, empty index. |
| [`inputs/empty.web`](inputs/empty.web) | Zero-byte input (0 bytes): banner, a blank line, empty index skeleton; no stars. |
| [`inputs/include.web`](inputs/include.web) | `@i other.web`: **not** an include directive in WEAVE; `! Unknown control code.`, exit 1. |
| [`inputs/atparen.web`](inputs/atparen.web) | `@(Some module name@)`: not module-name syntax; two `! Unknown control code.` errors, text survives as prose. |
| [`inputs/bad.web`](inputs/bad.web) | WEB-level errors: malformed `@d bad_macro 3` and unterminated string. `.tex` is still written, exit 1. |
| [`inputs/bad-change.ch`](inputs/bad-change.ch) | Change-file old text never matches: `! Change file entry did not match.` |
| [`inputs/truncated.ch`](inputs/truncated.ch) | Change file ends after `@x` and old text without `@y`: `! Change file ended before @y.` |
| [`inputs/orphan.ch`](inputs/orphan.ch) | Change file starts with `@y`/`@z`: two `! Where is the matching @x?` errors before the output phase. |
| [`inputs/comment-only.ch`](inputs/comment-only.ch) | Change file with only a non-`@` header comment: no change, output identical to default, exit 0. |
| [`inputs/weave.ch`](inputs/weave.ch) | Verbatim copy of TeX Live 2026's `texk/web2c/weave.ch` (25519 bytes), staged for the `weave-with-change` real row. |

## Exact fixture runs (33)

Run from `cases/<id>/work/`; expected outputs are under
`cases/<id>/expected/`. Files listed are created/modified by the run; any
other file in `work/` stays unchanged. `argv` is shown without JSON quoting.

| id | argv | files created/modified | exit | stdout bytes |
| --- | --- | --- | --- | ---: |
| `basic-default` | `basic.web` | `basic.tex` | 0 | 134 |
| `basic-dash-nochange` | `basic.web -` | `basic.tex` | 0 | 134 |
| `basic-explicit-out` | `basic.web - out` | `out.tex` | 0 | 134 |
| `basic-explicit-out-tex` | `basic.web - out.tex` | `out.tex` | 0 | 134 |
| `basic-explicit-out-custom-ext` | `basic.web - out.xyz` | `out.xyz` | 0 | 134 |
| `basic-subdir-out` | `basic.web - out/custom.tex` | `out/custom.tex` | 0 | 134 |
| `basic-noext` | `basic` | `basic.tex` | 0 | 134 |
| `basic-dotted-name` | `dotted.name` | `dotted.name.tex` | 0 | 134 |
| `basic-subdir-input` | `sub/basic.web` | `basic.tex` | 0 | 134 |
| `basic-double-dash` | `-- basic.web` | `basic.tex` | 0 | 134 |
| `basic-stale-output` | `basic.web` | `basic.tex` | 0 | 134 |
| `basic-p` | `-p basic.web` | `basic.tex` | 0 | 134 |
| `basic-x` | `-x basic.web` | `basic.tex` | 0 | 112 |
| `basic-p-x` | `-p -x basic.web` | `basic.tex` | 0 | 112 |
| `basic-x-p` | `-x -p basic.web` | `basic.tex` | 0 | 112 |
| `basic-option-after-file` | `basic.web -x` | `basic.tex` | 0 | 112 |
| `rich-default` | `rich.web` | `rich.tex` | 0 | 206 |
| `rich-with-change` | `rich.web rich.ch` | `rich.tex` | 0 | 206 |
| `index-forms` | `index.web` | `index.tex` | 0 | 134 |
| `verbatim-tex-strings` | `verbatim.web` | `verbatim.tex` | 0 | 134 |
| `prose-only` | `prose.web` | `prose.tex` | 0 | 130 |
| `empty-web` | `empty.web` | `empty.tex` | 0 | 126 |
| `unknown-control-at-i` | `include.web` | `include.tex` | 1 | 207 |
| `unknown-control-at-paren` | `atparen.web` | `atparen.tex` | 1 | 294 |
| `bad-syntax` | `bad.web` | `bad.tex` | 1 | 250 |
| `change-with-change` | `basic.web basic.ch` | `basic.tex` | 0 | 134 |
| `change-noext` | `basic.web basic` | `basic.tex` | 0 | 134 |
| `change-three-args` | `basic.web basic.ch result` | `result.tex` | 0 | 134 |
| `change-mismatch` | `basic.web bad-change.ch` | `basic.tex` | 1 | 313 |
| `change-truncated` | `basic.web truncated.ch` | `basic.tex` | 1 | 217 |
| `change-orphan` | `basic.web orphan.ch` | `basic.tex` | 1 | 276 |
| `change-comment-only` | `basic.web comment-only.ch` | `basic.tex` | 0 | 134 |
| `x-with-change` | `-x basic.web basic.ch` | `basic.tex` | 0 | 112 |

Highlights of what the bytes show:

* Success stdout is CRLF text: banner
  `This is WEAVE, Version 4.5 (TeX Live 2026)`, then `*N` markers for `@*`
  modules, then `Writing the output file...` followed by the same `*N`
  markers (WEAVE prints stars in **both** Phase I and Phase II), then
  `Writing the index...Done.`, then `(No errors were found.)`. There are no
  progress dots and no string-pool message. See `basic-default`:
  ```
  This is WEAVE, Version 4.5 (TeX Live 2026)<CRLF>
  *1*2<CRLF>
  Writing the output file...*1*2<CRLF>
  Writing the index...Done.<CRLF>
  (No errors were found.)<CRLF>
  ```
  A single `@*` module yields only one star each time (`prose-only` gives
  `*1`); unnamed `@ ` modules produce no star. A zero-byte input produces an
  extra blank line between the banner and `Writing the output file...`.
* **`-x` omits the whole index phase.** `basic-x` stdout is 112 bytes:
  banner, `*1*2`, `Writing the output file...*1*2Done.`, history. There is no
  newline before `Done.` because no `Writing the index...` phase ran. Its
  `.tex` is 327 bytes and ends `\vfill\end` instead of `\inx...\fin\con`.
  `-p` only changes the 12-byte preamble from `\input webmac` to
  `\input pwebmac` (`basic-p` is 411 bytes). `-p -x` combines both: 328 bytes,
  else identical to `-x`.
* **`-x` does not erase change markers.** With `-x basic.web basic.ch`,
  module 2 is still `\N2\*` and identifiers still carry `\*`, but the index
  and the `\ch 2\*.` changed-module list are omitted (354 bytes).
* `basic-explicit-out-custom-ext`: an explicit OUTFILE with any suffix
  (`out.xyz`) is used as-is; `extend_filename` only appends `.tex` when the
  argument has no suffix. `basic-dotted-name`: kpathsea tries
  `dotted.name.web` first and, that being absent, finds `dotted.name`
  (no `.web`) as-is; the default output is `dotted.name.tex` - the suffix is
  appended, not replaced. `basic-subdir-input` writes `basic.tex` into the
  current directory, not the input's directory.
* Existing `.tex` is silently truncated and overwritten (`basic-stale-output`).
* **WEAVE errors go to stdout, not stderr.** `bad-syntax`,
  `unknown-control-*`, and all change-file errors have empty stderr.
  `bad-syntax` still writes a complete `.tex` and exits 1. `change-mismatch`
  prints its error **after** `Writing the index...Done.`; `change-truncated`
  prints after the output stars and still writes a changed module; `orphan`
  prints before `Writing the output file...`. Valid changes add `*` markers,
  a `\ch 5\*, 6\*.` list (`rich-with-change`) and star-marked index refs.
* `rich-default` exits **0** despite `! Never used: <Helpers>` and
  `! Never used: <Main program>` warnings and ends with
  `(Did you see the warning message above?)`. Harmless warnings do not fail
  the run.
* `@^`, `@.`, `@:` index terms disappear from the prose text but appear in
  `\inx` as `\:{...}`, `\:\.{...}`, `\:\9{...}` (`index-forms`). The `@!`
  definition flag produces `\[4]` in the index.
* `@i` is **not** an include directive, and `@(...@)` is not module-name
  syntax: both are `! Unknown control code.` (`unknown-control-at-i` and
  `unknown-control-at-paren`). Named modules are written as
  `@<Name@>=` in a module's Pascal part and referenced as `@<Name@>` inside
  Pascal text, as in `rich.web`; a `@<Name@>` inside prose was not accepted as
  a prose reference in probing.
* `verbatim-tex-strings` shows `@=#include "x.h"@>` -> `\={\#include\ "x.h"}`
  and `@t$2+2$@>` -> `\hbox{$2+2$}` in the Pascal output.
* `prose-only` and `empty-web` do not warn about "no output"; there is no
  TANGLE-style "No output was specified." message.

## CLI captures (12 exact rows)

`--help` (576 bytes) and `--version` (335 bytes) are stored once in
[`cli/help.stdout`](cli/help.stdout), [`cli/help.stderr`](cli/help.stderr),
[`cli/help.exit`](cli/help.exit) and [`cli/version.stdout`](cli/version.stdout),
[`cli/version.stderr`](cli/version.stderr), [`cli/version.exit`](cli/version.exit);
the 12 rows share those files. Both are CRLF text on stdout, stderr empty, exit 0.

**Candidate caveat:** these exact captures embed the TeX Live 2026/kpathsea
wording and are reference-build-specific. A Rust port with its own banner,
help or version text (e.g. `This is WEAVE, Version 4.5 (web2rust)`) will
differ on these 12 rows only; the other 36 exact rows are independent of
argv[0] and the reference's own banner. Run with `--id` to select rows or
treat these 12 rows as expected diffs. The reference `--help` is:

```
Usage: weave [OPTION] WEBFILE[.web] [{CHANGEFILE[.ch]|-} [OUTFILE[.tex]]]
  Weave WEBFILE with CHANGEFILE into a TeX document.
  Default CHANGEFILE is NUL;
  TeX output goes to the basename of WEBFILE extended with `.tex',
  unless otherwise specified by OUTFILE;
  in this case, '-' specifies a null CHANGEFILE.

-p          use alternative macros for PDF output
-x          omit cross-reference information
-help       display this help and exit
-version    output version information and exit

Email bug reports to tex-k@tug.org (https://lists.tug.org/tex-k).
```

`--version` is:

```
WEAVE 4.5 (TeX Live 2026)
kpathsea version 6.4.2
There is NO warranty.  Redistribution of this software is
covered by the terms of both the WEAVE copyright and
the Lesser GNU General Public License.
For more information about these matters, see the file
named COPYING and the WEAVE source.
Primary author of WEAVE: D.E. Knuth.
```

| id | argv | exit | stdout bytes |
| --- | --- | --- | ---: |
| `help` | `--help` | 0 | 576 |
| `help-single-dash` | `-help` | 0 | 576 |
| `help-abbrev` | `--h` | 0 | 576 |
| `help-single-abbrev` | `-h` | 0 | 576 |
| `help-before-version` | `--help --version` | 0 | 576 |
| `help-ignores-extra-args` | `--help no-such.web` | 0 | 576 |
| `help-after-file` | `no-such.web --help` | 0 | 576 |
| `version` | `--version` | 0 | 335 |
| `version-single-dash` | `-version` | 0 | 335 |
| `version-abbrev` | `-v` | 0 | 335 |
| `version-before-help` | `--version --help` | 0 | 335 |
| `version-after-file` | `no-such.web --version` | 0 | 335 |

The first action option encountered wins and exits 0 immediately; `--help`
or `--version` after a nonexistent file still prints its text without opening
the file. See `notes/weave-reference.md` for the getopt details
(`getopt_long_only`, single/double dash, permutation, no short-option
clusters, `-c`/`-o` unrecognized).

## Real-world goldens (3 exact rows)

The `.web` inputs are not duplicated here. `real` rows stage the workspace
files under their basenames in a scratch cwd; outputs, stdout, stderr, and exit
are compared byte for byte.

| id | inputs (repository-relative) | argv | output | output bytes | output SHA-256 | stdout bytes | exit |
| --- | --- | --- | --- | ---: | --- | ---: | --- |
| `weave-raw` | `sources/weave.web` | `weave.web` | `weave.tex` | 289330 | `6fb5cbaffd26971bfa832cfa9b0cfa87fcef8eaec7b45433f46180c65e9e9699` | 288 | 0 |
| `weave-with-change` | `sources/weave.web`, `tests/fixtures/weave/inputs/weave.ch` | `weave.web weave.ch` | `weave.tex` | 298834 | `e0354f1f6864a19179d3cd9f2e5778472d2855c861b73853889015e227926fec` | 288 | 0 |
| `tangle-raw` | `sources/tangle.web` | `tangle.web` | `tangle.tex` | 198097 | `b804caa0408538b0c9b32caea8984a489ac82437ab52750d237cc3e0eefc5635` | 264 | 0 |

Notes:

* **`weave-with-change` is the reference build's own input** (weave.web plus
  TeX Live's `weave.ch`). It produces 272 modules (`*...*272`) and 298834
  bytes. Raw `weave.web` without the change file is 289330 bytes and 265
  modules (`*...*265`); the change file adds the TL `parse_arguments`/`-p`/
  `-x`/kpathsea machinery and extra sections, so the two outputs differ.
  Both produce only weave.tex, no .idx.
* `weave-raw` and `weave-with-change` stdout are 288 bytes each and differ
  only in the last star (`*265` vs `*272`); both end:
  `Writing the index...Done.` / `(No errors were found.)`. `tangle-raw`
  stdout is 264 bytes, with stars for `tangle.web`'s `@*` modules.
* Provenance hashes: `sources/weave.web` = 187257 bytes SHA-256
  `cfc60754a531e242407e184860ea3063f27f37f4e804e2ae0b27b50e29a8d352`;
  `tests/fixtures/weave/inputs/weave.ch` = 25519 bytes SHA-256
  `2f6104eeb932a179f8999501d9bb59249d934a7309766e78f09778c3286b81b1`;
  `sources/tangle.web` = 130406 bytes SHA-256
  `60bb22ffeec81e10682ca903c2ccc5ba5c94eb9fe42387a01afc3173e681bf57`.
  All three are LF-only. `sources/weave.web` is 4903 lines (4904 split
  segments), max line 80. The golden `.tex` files each have LF-only endings
  and max line length 80.
* `tangle.web` was woven **without** any change file (`tangle.tex`, 198097
  bytes). `sources/tangle.web` is the raw Knuth source, not the TL-change
  input.
* Ad-hoc (not stored as a fixture): weaving the temporary raw `tex.web`
  (1031999 bytes, SHA-256
  `c62ab513ef167e93f71a23bd34f311e243210afd7c7a0f9b779614b71e398324`)
  produced `tex.tex` 1621316 bytes, SHA-256
  `5022ea7013becc6fe8e5cbaf91c58be07044c80fcaf4e80f3fb94b5e631a5bd7`,
  stdout 570 bytes, exit 0. No expected file is stored for this 1.6 MB output.

## Observations (`match=info`, 13 rows)

These document diagnostics and edge cases. They are not suitable as strict
cross-implementation goldens: messages may include the full argv[0] path
(`C:\texlive\2026\bin\windows\weave.exe`), `weave.exe:`, kpathsea, or OS
wording. The captured stdout/stderr/exit are still the exact reference bytes
from the recorded invocation; `--strict-info` with the reference binary at the
same path reproduces all 13 exactly. `work/` holds the starting files.

| id | argv | exit | stdout / stderr bytes | observation |
| --- | --- | --- | --- | --- |
| `no-args` | *(none)* | 1 | 0 / 84 | stderr `weave: Need one to three file arguments.` + ``Try `weave --help' for more information.``; no outputs |
| `too-many-args` | `basic.web - out extra` | 1 | 0 / 84 | same usage diagnostic; no files created |
| `unknown-option` | `--bogus` | 1 | 0 / 112 | getopt error to stderr with full argv[0] path + Try line |
| `unknown-option-single-dash` | `-bogus` | 1 | 0 / 111 | same with `-bogus` |
| `unknown-option-short-c` | `-c basic.web` | 1 | 0 / 107 | historical `-c` (changes-only, mentioned in weave.ch comments) is NOT a TL 2026 option; only `-p` and `-x` exist |
| `help-with-argument` | `--help=1` | 1 | 0 / 124 | ``option `--help' doesn't allow an argument`` |
| `p-option-with-argument` | `--p=1 basic.web` | 1 | 0 / 121 | ``option `--p' doesn't allow an argument`` |
| `double-dash-only` | `--` | 1 | 0 / 84 | ends options; no positionals -> the same Need-one-to-three diagnostic |
| `missing-web-file` | `missing.web` | 1 | 44 / 53 | banner still on stdout; pre-existing `missing.tex` truncated to 12 bytes `\input webma`; kpathsea fatal ``weave.exe: fatal: web file `missing.web' not found.`` on stderr |
| `missing-change-file` | `basic.web no-such.ch` | 1 | 44 / 52 | banner on stdout; pre-existing `basic.tex` truncated to 12 bytes; fatal says ``web file `no-such.ch' not found.`` |
| `output-open-failure` | `basic.web - no/such/out` | 1 | 0 / 55 | stderr `no/such/out.tex: No such file or directory` + `weave.exe: ` (no newline); stdout empty (banner not printed); no files |
| `dash-as-web-file` | `-` | 1 | 44 / 47 | `-` is a filename (`-.web`), not stdin; 12-byte `-.tex` created; fatal stderr |
| `trailing-dot-outfile` | `basic.web - out.` | 0 | 134 / 0 | Windows trims the trailing dot: `.tex` lands in `out`; platform quirk |

The missing-input rows show the lifecycle order: the `.tex` output is
created/truncated and receives the 12-byte preamble `\input webma` *before*
the banner is printed; then input lookup fails. Existing `.tex` is truncated
in both rows. `output-open-failure` fails before the banner is printed.
See `notes/weave-reference.md` for the exact byte-level errno wording and the
`-p` variant (source-derived: the 12-byte prefix would be `\input pwebma`).

## Replaying and recapturing

`tools/check_fixtures.py` needs Python 3.9+ and (for the three `real` rows) a
checkout of this repository. It never writes into `sources/`, `inputs/`, or
the fixture tree unless `--capture` is given.

```powershell
# Exact rows only (48): the right mode for a Rust weave candidate.
python tests/fixtures/weave/tools/check_fixtures.py --weave path\to\web2rust-weave.exe

# Also check info observations. With a Rust candidate these will usually differ
# (argv[0] path, kpathsea-style wording); they are reported but ignored unless
# --strict-info is given.
python tests/fixtures/weave/tools/check_fixtures.py --weave path\to\web2rust-weave.exe --include-info

# Verify the fixtures themselves against the live reference binary.
python tests/fixtures/weave/tools/check_fixtures.py `
  --weave C:\texlive\2026\bin\windows\weave.exe --include-info --strict-info

# Recapture every stdout/stderr/exit/expected file from the reference.
# Use the same literal --weave path as above: info captures embed argv[0].
python tests/fixtures/weave/tools/check_fixtures.py --capture `
  --weave C:\texlive\2026\bin\windows\weave.exe

# A single row, or several:
python tests/fixtures/weave/tools/check_fixtures.py --weave ... --id weave-with-change --id basic-x
```

At capture time, all 61 rows (48 exact + 13 info) passed against the reference
binary, including the `--strict-info` run. On a non-Windows host the reference
cannot run, but the exact rows are still usable as byte goldens. `--strict-info`
is only meaningful with the reference binary at the same literal path, since
getopt/fatal messages embed argv[0].

If a candidate fails an exact row, the tool prints the differing stream/output
names and lengths; use `--id` to isolate it. `outputs` mismatches also catch a
missing required `.tex`, an unexpected file (including any stray `.idx`), or
an output that did not match the expected bytes.

`--capture` rewrites the capture and expected files named by the manifest in
place and reports any row where the produced output set differs from
`outputs`; it does not regenerate `manifest.tsv`, `inputs/`, or `cases/*/work/`.
The fixture tree was built once with a separate throwaway authoring script
(manifest rows and inputs are hand-written); from then on the captures above
are the source of truth.

## Known limits of these fixtures

* The `.web` sources are synthetic and tiny; they do not exercise large
  table limits, `@f` format definitions, `@t`/`@=` outside the one
  `verbatim-tex-strings` case, multi-line module names, macro expansion
  arithmetic, or TeX Live's increased memory limits. The real `weave.web`,
  `tangle.web` and ad-hoc `tex.web` runs cover a large real input for default
  options; `weave-with-change` covers TL's own change file.
* No test here covers stdin: WEAVE never reads stdin (`-` is only an empty
  CHANGEFILE shortcut; a bare `-` WEBFILE is the literal filename `-.web`).
  Stdin was closed/DEVNULL in every capture.
* No test covers non-ASCII bytes, CRLF `.web` inputs, `WEBINPUTS`/kpathsea
  path search, or input lines longer than `buf_size` (1000 in the TL build).
  All inputs and `.web`/`.ch` files here are LF-only ASCII and found directly.
* `-p` with missing inputs is source-derived only (`\input pwebma` prefix),
  and `-p` + change files is not fixtured separately.
* The 12 CLI exact rows pin reference-build help/version text; a port with its
  own wording should not expect to match them. Info observations embed the
  full argv[0] path and kpathsea/errno wording.
* Windows-only name normalization matters for a few naming rows
  (`basic-subdir-out`, `trailing-dot-outfile`, `basic-explicit-out`); paths in
  `argv` use `/` where a subdirectory is needed, which Windows accepts.
