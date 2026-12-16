# TANGLE reference fixtures

Golden captures from the TeX Live 2026 Windows reference binary:

```
C:\texlive\2026\bin\windows\tangle.exe
TANGLE 4.6 (TeX Live 2026), kpathsea version 6.4.2
```

Captured 2026-12-16 on Windows (NT 10.0.26340) with plain Python
`subprocess.run([exe, *argv], cwd=scratch, stdin=DEVNULL, stdout=PIPE,
stderr=PIPE)` and `Path.write_bytes`; nothing is decoded, re-encoded, or
line-ending-normalized. Every capture is reproducible with
[`tools/check_fixtures.py --capture`](#replaying-and-recapturing).

**Byte-exactness warning:** the reference's stdout and stderr are C text-mode
streams, so every `\n` it writes there becomes `\r\n`. All `.stdout`/`.stderr`
captures in this tree therefore contain **only CRLF** line endings (checked:
no bare LF and no bare CR anywhere in them). In contrast, the `.p`, `.pool`,
`.web`, and `.ch` files contain **only LF** (no CR bytes at all). The `.exit`
files are the decimal status without a trailing newline (`0` or `1`).

A nested [`.gitattributes`](.gitattributes) marks everything below this
directory `-text` so git cannot normalize any of those bytes. (Adding
`tests/fixtures/tangle/** -text` to the root
[`.gitattributes`](../../../.gitattributes) as well would be equivalent; the
root file currently covers only the pooltype fixtures and generated snapshots,
so this tree carries its own attributes file.)

There are **64 manifest rows**: 50 exact rows (35 hand-written fixture runs,
12 CLI runs, 3 real-world runs) and 14 `match=info` observations.

## Layout

```
manifest.tsv                  machine-readable index (see below)
README.md                     this file
inputs/                       canonical hand-written sources (the 6 .web files + .ch files)
cases/<id>/                   one hand-written fixture run:
  work/                       starting files for the run (byte-identical copies of inputs/ where applicable)
  stdout, stderr, exit        raw reference captures
  expected/<name>             exact bytes expected for each file in outputs
cli/                          exact --help and --version captures (shared by 12 rows)
real/<id>/                    real-world goldens from workspace sources:
  stdout, stderr, exit
  expected/<name>
observations/<id>/            info-only diagnostic captures:
  work/                       starting files (possibly empty)
  stdout, stderr, exit
  expected/<name>             outputs to verify where deterministic
tools/check_fixtures.py       manifest replay / live reference comparison / capture tool
```

The six canonical `.web` programs are in [`inputs/`](inputs/); `cases/*/work/`
holds a byte-identical copy (or a renamed copy such as `dotted.name` or
`sub/basic.web`) of just the starting files for that invocation. The inputs are
deliberately small (a handful of lines each) so failures point at one rule.

## Manifest

`manifest.tsv` is plain tab-separated text; the JSON columns are written
verbatim (no CSV quoting), so `line.split("\t")` + `json.loads` works exactly
like in `tests/fixtures/pooltype/manifest.tsv`.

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
* `cli`: run in an empty scratch directory.
* `real`: copy each `inputs` entry (relative to the repository root, e.g.
  `sources/tangle.web`) into a fresh scratch directory under its basename, then
  run there. Nothing in `sources/` or `changes/` is modified.
* `outputs` lists every file the run is expected to create or modify. After the
  run each mapped file must exist and equal its expected bytes, and **no other
  file** may be created or modified. A file listed in `outputs` may also be
  expected to stay unchanged (for example the stale `idents.pool`), in which
  case it is checked for existence and exact bytes.
* stdout, stderr, and the `.exit` text are compared as raw bytes.

## Hand-written `.web` inputs

| input | purpose |
| --- | --- |
| [`inputs/basic.web`](inputs/basic.web) | Valid program, two `@*` modules (`*1*2` on stdout, `{2:}...{:2}` in `.p`), one simple string macro, four pool strings: a literal containing a doubled quote, `@@literal`, a second string, and single-char `"x"` (emitted inline as 120, not pooled). |
| [`inputs/macros.web`](inputs/macros.web) | Simple, parametric `@d twice(#)==(#+#)`, `@d addone(#)==#+1`, numeric `@d big==1234567890`, and TL-specific parametric2 `@d bracket[#]==[#]` macros. Shows numeric folding (`twice(21)` -> `42`, `big+1` -> `1234567891`) and a 10-digit numeric macro. |
| [`inputs/macros.ch`](inputs/macros.ch) | Valid change file: a non-`@` header comment, then two `@x`/`@y`/`@z` hunks (new string literal; `big+1` -> `big+2`). |
| [`inputs/idents.web`](inputs/idents.web) | `my_var`, `My_Var`, `FOO`, `foo`: all distinct under default loose/mixedcase, collide pairwise under `-lowercase`, `-uppercase`, and `-strict`, and stay distinct with `-underline`. |
| [`inputs/length.web`](inputs/length.web) | Two identifiers sharing their first 32 non-underscore characters (`-length` default 32 conflicts; 33+ succeeds) plus a 52-character identifier that is visibly chopped to 50 characters in `.p`. |
| [`inputs/bad-syntax.web`](inputs/bad-syntax.web) | WEB-level errors: malformed `@d bad_macro 3` ("Definition flushed since it starts badly.") and unterminated string. Output and pool are still written. |
| [`inputs/prose.web`](inputs/prose.web) | No Pascal text at all: harmless "No output was specified." warning, empty `.p`, no pool, exit 0. |
| [`inputs/bad-change.ch`](inputs/bad-change.ch) | Change-file old text never matches: `! Change file entry did not match.` |
| [`inputs/truncated.ch`](inputs/truncated.ch) | Change file ends after `@x` and old text without `@y`: `! Change file ended before @y.` |
| [`inputs/orphan-y.ch`](inputs/orphan-y.ch) | Change file starts with `@y`/`@z`: two `! Where is the matching @x?` errors before the banner (observation only). |

`basic.web` and `macros.web` also document the TL-vs-Knuth split: everything
except `bracket[#]` / `bracket[987]` and the 10-digit `big` works in Knuth's
original TANGLE 4.6; those two constructs are TeX Live extensions (see
[`notes/tangle-reference.md`](../../../notes/tangle-reference.md)).

## Exact fixture runs (35)

Run from `cases/<id>/work/`; expected outputs are under
`cases/<id>/expected/`. Files listed are created/modified by the run; any
other file in `work/` stays unchanged. `argv` is shown without JSON quoting.

| id | argv | files created/modified | exit | stdout bytes |
| --- | --- | --- | --- | ---: |
| `basic-default` | `basic.web` | `basic.p`, `basic.pool` | 0 | 148 |
| `basic-dash-nochange` | `basic.web -` | `basic.p`, `basic.pool` | 0 | 148 |
| `basic-explicit-out` | `basic.web - out` | `out.p`, `out.pool` | 0 | 148 |
| `basic-explicit-out-p` | `basic.web - out.p` | `out.p`, `out.pool` | 0 | 148 |
| `basic-explicit-out-custom-ext` | `basic.web - out.xyz` | `out.xyz`, `out.pool` | 0 | 148 |
| `basic-subdir-out` | `basic.web - out/custom.p` | `out/custom.p`, `out/custom.pool` | 0 | 148 |
| `basic-noext` | `basic` | `basic.p`, `basic.pool` | 0 | 148 |
| `basic-dotted-name` | `dotted.name` | `dotted.name.p`, `dotted.name.pool` | 0 | 148 |
| `basic-subdir-input` | `sub/basic.web` | `basic.p`, `basic.pool` | 0 | 148 |
| `basic-double-dash` | `-- basic.web` | `basic.p`, `basic.pool` | 0 | 148 |
| `basic-stale-outputs` | `basic.web` | `basic.p`, `basic.pool` | 0 | 148 |
| `macros-default` | `macros.web` | `macros.p`, `macros.pool` | 0 | 148 |
| `macros-with-change` | `macros.web macros.ch` | `macros.p`, `macros.pool` | 0 | 148 |
| `macros-change-noext` | `macros.web macros` | `macros.p`, `macros.pool` | 0 | 148 |
| `macros-three-args` | `macros.web macros.ch result` | `result.p`, `result.pool` | 0 | 148 |
| `idents-default` | `idents.web` | `idents.p` | 0 | 106 |
| `idents-explicit-defaults` | `-mixedcase -loose idents.web` | `idents.p` | 0 | 106 |
| `idents-lowercase` | `-lowercase idents.web` | `idents.p` | 1 | 347 |
| `idents-uppercase` | `--uppercase idents.web` | `idents.p` | 1 | 347 |
| `idents-strict` | `-strict idents.web` | `idents.p` | 1 | 347 |
| `idents-underline` | `-underline idents.web` | `idents.p` | 0 | 106 |
| `idents-underline-lowercase` | `-underline -lowercase idents.web` | `idents.p` | 1 | 347 |
| `idents-option-after-file` | `idents.web -underline` | `idents.p` | 0 | 106 |
| `idents-underlines-alias` | `-underlines idents.web` | `idents.p` | 0 | 106 |
| `idents-existing-pool` | `idents.web` | `idents.p`, `idents.pool` (stays stale) | 0 | 106 |
| `length-default` | `length.web` | `length.p` | 1 | 382 |
| `length-33` | `-length=33 length.web` | `length.p` | 0 | 106 |
| `length-50` | `-length=50 length.web` | `length.p` | 0 | 106 |
| `length-0` | `-length=0 length.web` | `length.p` | 0 | 106 |
| `length-abc` | `-length=abc length.web` | `length.p` | 0 | 106 |
| `length-space-33` | `-length 33 length.web` | `length.p` | 0 | 106 |
| `bad-syntax` | `bad-syntax.web` | `bad-syntax.p`, `bad-syntax.pool` | 1 | 350 |
| `prose-warning` | `prose.web` | `prose.p` (0 bytes) | 0 | 119 |
| `change-mismatch` | `basic.web bad-change.ch` | `basic.p`, `basic.pool` | 1 | 327 |
| `change-truncated` | `basic.web truncated.ch` | `basic.p`, `basic.pool` | 1 | 231 |

Highlights of what the bytes show:

* Success stdout is CRLF text: banner, `*N` markers for `@*` modules (run
  together on one line, e.g. `*1*2`), a newline, `Writing the output file`,
  optional `.` progress dots, newline, `Done.`, optional `N strings written to
  string pool file.`, newline, `(No errors were found.)`.
* **TANGLE's own errors go to stdout, not stderr.** On `idents-lowercase`,
  `idents-uppercase`, `idents-strict`, and `idents-underline-lowercase`, the
  final line is `(Pardon me, but I think I spotted something wrong.)`, stderr is
  empty, exit is 1, and the complete `.p` is still written.
* `idents-default` writes no `.pool` and no `idents.pool.pool`-like artifact:
  with no string literals the pool file is never created. `idents-existing-pool`
  shows it is also never deleted or truncated; a stale file survives.
* `length-0`, `length-abc`, and `length-33` all produce the same `.p` bytes as
  `length-default`; only the exit status/stdout differ. Default unambig length is
  32; out-of-range or non-numeric `-length` values clamp to **50**, not 32.
* `prose-warning` exits **0** and prints `(Did you see the warning message
  above?)`; harmless warnings do not fail the run.
* `bad-syntax` still writes a partial `.p` and a `.pool` containing the
  unterminated string; `change-truncated` still writes `.p`/`.pool`.
* `basic-explicit-out-custom-ext` shows the explicit-OUTFILE pool rule: the
  `.p` keeps the given suffix (`out.xyz`), while the pool strips the last
  suffix and becomes `out.pool`. See the reference notes for the full naming
  algorithm and Windows trailing-dot quirks.
* `basic-dotted-name`: because the argument's basename contains a dot,
  `extend_filename` does not append `.web`; kpathsea's `web` lookup then tries
  `dotted.name.web` **first** and `dotted.name` second (TeX Live sets
  `try_std_extension_first = t`). Only the plain file exists in that work
  directory, so it is the one opened. The output names still append
  `.p`/`.pool`, since `dotted.name` does not end in `.web`. See the notes for
  the full lookup rules (`WEBINPUTS`, `.ch` alternate suffix).

## CLI captures (12 exact rows)

`--help` (1152 bytes) and `--version` (339 bytes) are stored once in
[`cli/help.stdout`](cli/help.stdout), [`cli/help.stderr`](cli/help.stderr),
[`cli/help.exit`](cli/help.exit) and [`cli/version.stdout`](cli/version.stdout),
[`cli/version.stderr`](cli/version.stderr), [`cli/version.exit`](cli/version.exit);
the 12 rows share those files. Both are CRLF text on stdout, stderr empty, exit 0.
They embed the TeX Live 2026 / kpathsea version wording and are
reference-build-specific; a Rust port should keep `match=exact` only if it
wants to reproduce them verbatim.

| id | argv | exit | stdout bytes |
| --- | --- | --- | ---: |
| `help` | `--help` | 0 | 1152 |
| `help-single-dash` | `-help` | 0 | 1152 |
| `help-abbrev` | `--h` | 0 | 1152 |
| `help-single-abbrev` | `-h` | 0 | 1152 |
| `help-before-version` | `--help --version` | 0 | 1152 |
| `help-ignores-extra-args` | `--help no-such.web` | 0 | 1152 |
| `help-after-file` | `no-such.web --help` | 0 | 1152 |
| `version` | `--version` | 0 | 339 |
| `version-single-dash` | `-version` | 0 | 339 |
| `version-abbrev` | `-v` | 0 | 339 |
| `version-before-help` | `--version --help` | 0 | 339 |
| `version-after-file` | `no-such.web --version` | 0 | 339 |

The `help`/`version` stdout includes the trailing `Email bug reports ...`
line; see the captures for exact bytes. Option parsing and diagnostics are
described in `notes/tangle-reference.md`.

## Real-world goldens (3 exact rows)

The `.web` inputs are not duplicated here. `real` rows stage the workspace
files under their basenames in a scratch cwd; outputs, stdout, stderr, and exit
are compared byte for byte.

| id | inputs (repository-relative) | argv | output | output bytes | output SHA-256 | stdout bytes | exit |
| --- | --- | --- | --- | ---: | --- | ---: | --- |
| `pooltype-with-change` | `sources/pooltype.web`, `changes/pooltype.ch` | `pooltype.web pooltype.ch` | `pooltype.p` | 3167 | `7300e65e248b4d8ed2235c923c418761d97f2aa55804cf0188ecd303497ff73b` | 117 | 0 |
| `pooltype-nochange` | `sources/pooltype.web` | `pooltype.web` | `pooltype.p` | 3277 | `9aa976c521225483f4deb91ac4e538ea3d46523ad4bc6477119750830d19b2d9` | 117 | 0 |
| `tangle-raw` | `sources/tangle.web` | `tangle.web` | `tangle.p` | 45685 | `57f47199768e54edcdd545fb02c1a77b027b43932c066ec3dcf8959fd5c2aceb` | 184 | 0 |

Notes:

* **`pooltype-with-change/expected/pooltype.p` is byte-identical to
  [`sources/pooltype.p`](../../../sources/pooltype.p)** (same length and SHA-256,
  `7300e65e...`). `pooltype-with-change` and `pooltype-nochange` have exactly the
  same stdout (117 bytes, SHA-256
  `8c67088ba118e75f27864943200f786f88336189786c60a0e68736f8476a3217`), stderr
  empty, exit 0, and produce **no `.pool`**. Without the change file the `.p`
  is 110 bytes longer (3277 bytes) because raw `pooltype.web` still has
  `goto 9999` where `changes/pooltype.ch` substitutes `fail(...)`.
* **`tangle-raw/expected/tangle.p` is the raw, unmodified Knuth `tangle.web`
  output**: 45685 bytes, 801 LF lines, SHA-256 `57f47199...`. It is identical
  to the temporary raw `tangle.p` generated earlier
  (`C:\Users\Straw\AppData\Local\Temp\tangle-raw-aba679\tangle.p`) and matches
  `sources/tangle.web` (130406 bytes, SHA-256
  `60bb22ffeec81e10682ca903c2ccc5ba5c94eb9fe42387a01afc3173e681bf57`, equal to
  the raw `tangle.web` in the temporary research tree). **No `.pool` is
  produced** (TANGLE's own program text has no preprocessed multi-character
  strings), and no `.p` is empty.
* `tangle-raw` stdout (184 bytes, SHA-256
  `708c9179a97fd29695932d4aaa35eda9ee54c80378a768974b4b260aa72426e2`) is the
  banner, `*1*11*19*...*189` star markers, then
  `Writing the output file.....500...` (8 progress dots; the `line` counter is
  tested after each written line and reaches 500 after output line 499, for
  801 total lines), `Done.`, `(No errors were found.)`. It is exactly what a
  Rust Tangle must emit for the default run.
* Input provenance hashes: `sources/pooltype.web` = 16024 bytes SHA-256
  `8b4fb22c6c06e321548929c527f5892998bfe10a718f10527dadbd09ca280454`;
  `changes/pooltype.ch` = 1106 bytes SHA-256
  `72a7fe511f46d4ba6c20d9219ed66f0c384fc0e45fdbf3aa5fd9fd8d5d6e9107`;
  `sources/tangle.web` = 130406 bytes SHA-256 `60bb22ff...` as above.
* Running `tangle <web> -` (bare `-` as null change file) produced byte-identical
  stdout, `.p`, and pool for both real inputs; only the no-change argv is
  represented in the manifest.

## Observations (`match=info`, 14 rows)

These document diagnostics and edge cases. They are not suitable as strict
cross-implementation goldens: messages may include the full argv[0] path
(`C:\texlive\2026\bin\windows\tangle.exe`), `tangle.exe:`, kpathsea, or OS
wording. The captured stdout/stderr/exit are still the exact reference bytes
from the recorded invocation; `--strict-info` with the reference binary at the
same path reproduces all 14 exactly. `work/` holds the starting files.

| id | argv | exit | stdout / stderr bytes | observation |
| --- | --- | --- | --- | --- |
| `no-args` | *(none)* | 1 | 0 / 86 | stderr `tangle: Need one to three file arguments.` + ``Try `tangle --help' for more information.``; no outputs |
| `too-many-args` | `basic.web - out extra` | 1 | 0 / 86 | same usage diagnostic; no files created |
| `unknown-option` | `--bogus` | 1 | 0 / 114 | getopt error to stderr with full argv[0] path + Try line |
| `unknown-option-single-dash` | `-bogus` | 1 | 0 / 113 | same with `-bogus` |
| `unknown-option-before-help` | `--bogus --help` | 1 | 0 / 114 | getopt error wins over later `--help` |
| `ambiguous-option` | `-u` | 1 | 0 / 109 | `option \`-u' is ambiguous` (underlines/uppercase) |
| `missing-length-argument` | `-length` | 1 | 0 / 122 | `option \`-length' requires an argument` |
| `help-with-argument` | `--help=1` | 1 | 0 / 126 | `option \`--help' doesn't allow an argument` |
| `dash-as-web-file` | `-` | 1 | 0 / 48 | `-` is a filename (`-.web`), not stdin; creates empty `-.p` |
| `missing-web-file` | `missing.web` | 1 | 0 / 54 | kpathsea fatal on stderr, stdout empty; pre-existing `missing.p` is truncated to 0, `missing.pool` untouched |
| `missing-change-file` | `basic.web no-such.ch` | 1 | 0 / 53 | fatal says `web file \`no-such.ch' not found.`; pre-existing `basic.p` truncated to 0, `basic.pool` untouched |
| `output-open-failure` | `basic.web - no/such/out` | 1 | 0 / 54 | stderr `no/such/out.p: No such file or directory` + `tangle.exe: ` (no newline), stdout empty, no files |
| `orphan-y-change` | `basic.web orphan-y.ch` | 1 | 260 / 0 | two `! Where is the matching @x?` errors before the banner; then normal default output; exit 1 |
| `trailing-dot-outfile` | `basic.web - out.` | 0 | 148 / 0 | Windows trims the trailing dot: `.p` lands in `out`; pool `out.pool` |

## Replaying and recapturing

`tools/check_fixtures.py` needs Python 3.9+ and (for the three `real` rows) a
checkout of this repository. It never writes into `sources/`, `changes/`, or
the fixture tree unless `--capture` is given.

```powershell
# Exact rows only (50): the right mode for a Rust tangle candidate.
python tests/fixtures/tangle/tools/check_fixtures.py --tangle path\to\web2rust-tangle.exe

# Also check info observations. With a Rust candidate these will usually differ
# (argv[0] path, kpathsea-style wording); they are reported but ignored unless
# --strict-info is given.
python tests/fixtures/tangle/tools/check_fixtures.py --tangle path\to\web2rust-tangle.exe --include-info

# Verify the fixtures themselves against the live reference binary.
python tests/fixtures/tangle/tools/check_fixtures.py `
  --tangle C:\texlive\2026\bin\windows\tangle.exe --include-info --strict-info

# Recapture every stdout/stderr/exit/expected file from the reference.
# Use the same literal --tangle path as above: info captures embed argv[0].
python tests/fixtures/tangle/tools/check_fixtures.py --capture `
  --tangle C:\texlive\2026\bin\windows\tangle.exe

# A single row, or several:
python tests/fixtures/tangle/tools/check_fixtures.py --tangle ... --id tangle-raw --id pooltype-with-change
```

At capture time, all 64 rows (50 exact + 14 info) passed against the reference
binary, including the `--strict-info` run. On a non-Windows host the reference
cannot run, but the exact rows are still usable as byte goldens (most port
tests would compare `.p`/`.pool` strictly and normalize CRLF for stdout/stderr
as documented in the repository root README, or run only on Windows).

If a candidate fails an exact row, the tool prints the differing stream/output
names and lengths; use `--id` to isolate it. `outputs` mismatches also catch a
missing required file, an unexpected `.pool`, or an extra stray file.

`--capture` rewrites the capture and expected files named by the manifest in
place and reports any row where the produced output set differs from
`outputs`; it does not regenerate `manifest.tsv`, `inputs/`, or `cases/*/work/`.
The fixture tree was built once with a separate throwaway authoring script
(manifest rows and inputs are hand-written); from then on the captures above
are the source of truth.

## Known limits of these fixtures

* The `.web` sources are synthetic and tiny; they do not exercise large table
  limits, `@` comments/verbatim text, module-name lookups, `@<name@>` sections,
  multi-file module merging, or TeX Live's memory limits. The real
  `tangle.web`/`pooltype.web` runs cover a large real input for default options.
* No test here covers stdin: TANGLE never reads stdin (`-` is only an empty
  CHANGEFILE shortcut). Stdin was closed/DEVNULL in every capture.
* No test covers non-ASCII bytes, CRLF `.web` inputs, or `WEBINPUTS` search
  (all inputs and `.web`/`.ch` files here are LF-only ASCII and found directly).
  The reference behaviour for those is described in the notes from ad-hoc
  probes, not pinned by fixtures.
* Windows-only name normalization matters for a few naming rows
  (`basic-subdir-out`, `trailing-dot-outfile`, `basic-explicit-out`); paths in
  `argv` use `/` where a subdirectory is needed, which Windows accepts.
