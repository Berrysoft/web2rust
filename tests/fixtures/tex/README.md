# TeX reference fixtures

Golden captures from the TeX Live 2026 Windows reference binary:

```
C:\texlive\2026\bin\windows\tex.exe
TeX 3.141592653 (TeX Live 2026), kpathsea version 6.4.2
```

Captured 2026-12-16 on Windows (NT 10.0.26340) with plain Python
`subprocess.run(argv, cwd=scratch, input=STDIN, stdout=PIPE, stderr=PIPE,
env=clean_env)` and `Path.write_bytes`; nothing is decoded, re-encoded, or
line-ending-normalized. Every capture is reproducible with
[`tools/check_fixtures.py --capture`](#replaying-and-recapturing). See
[`notes/tex-reference.md`](../../../notes/tex-reference.md) for the full
investigation (CLI/startup, format search/loading, TRIP discovery, and the
reference's odd corners).

**Byte-exactness warning.** The reference writes its terminal streams
(`stdout`/`stderr`) in C text mode, so `.stdout`/`.stderr` captures contain
CRLF. TeX `.log` files and `tripos.tex` contain **only LF**, even on Windows;
DVI is binary; `trip.typ` is `dvitype`'s stdout captured through a pipe, so it
has CRLF. A nested [`.gitattributes`](.gitattributes) marks everything below
this directory `-text` so git never normalizes any of these bytes. (The root
[`.gitattributes`](../../../.gitattributes) does not cover this tree.)

## Summary

**34 manifest rows, 10 cases**, all verified against the reference:
| case | rows | mode | what it pins down |
| --- | ---: | --- | --- |
| `cli` | 8 | exact | `--help`/`-help`, `--version`/`-version`, `--help extra`, no args, unknown long/short option; stdout/stderr bytes and exit codes |
| `mini` | 5 | normalized | self-contained `-ini` format dump/load: `-fmt=mini`, `&mini`, `--progname=mini`, backslash-line `\hello\bye`; needs no TL format/TFM files |
| `plain` | 11 | normalized | builds a plain format from local `plain.tex` + `hyphen.tex` (`tex.ini` with `\input plain \dump \endinput`), then hello/message docs, batch interaction, `-jobname`/`-output-directory`, five error paths |
| `plain-installed` | 2 | normalized | default `tex hello` / `tex msg` against the installed `tex.fmt`; shares the `plain` expected files (only the format-build date differs, and it is normalized) |
| `trip` | 3 | normalized | full TRIP: `initex` dump of `trip.fmt`, `&trip` run producing `trip.log`/`trip.dvi`/`tripos.tex`, then `dvitype` disassembly to `trip.typ` |
| `obs-*` (5 cases) | 5 | info | diagnostics: unknown `-interaction`, missing format with mktexfmt disabled (`-fmt` and `&fmt`), empty `TEXFORMATS`, missing file under default interaction |

**29 enforced rows + 5 informational observations**, all passing:

```
$ python tests/fixtures/tex/tools/check_fixtures.py --tex C:/texlive/2026/bin/windows/tex.exe --include-info --strict-info
...
29 rows passed, 0 failed, 5 info passed, 0 info differed (skipped info rows: 0)
```

`hashes.tsv` records size + SHA-256 of every shipped input/expected/capture
file (and, with `role=format-hash-only (not shipped)`, the three generated
reference format binaries). Largest shipped file is `trip.log` (184,074 B);
total size of this directory is about **415 KB** (405 KiB). Reference `trip.fmt`
(135,300 B), `tex.fmt` (303,162 B) and `mini.fmt` (120,737 B) are **not**
committed: they are web2c `W2TX` format dumps and change on every dump, so the
manifest pins their existence/size and records volatile hashes.

## Layout

```
manifest.tsv                  machine-readable row index (schema below)
hashes.tsv                    SHA-256 / size inventory of all data files
README.md                     this file
.gitattributes, .gitignore
cli/                          shared exact CLI captures (help/version + case `cli` rows)
cases/mini/work/              mini.tex, doc.tex
cases/mini/expected/          mini.log, doc logs, texput.log
cases/mini/*.stdout|stderr|exit
cases/plain/work/             plain.tex, hyphen.tex, tex.ini, hello.tex, msg.tex, bad.tex, out/.keep
cases/plain/expected/         plain-build.tex.log, hello.dvi, hello.log, msg.log, jn.*, error logs
cases/plain/*.stdout|stderr|exit
cases/plain-installed/work/   hello.tex, msg.tex (shares captures/expected with case `plain`)
cases/trip/work/              trip.tex, trip.tfm, trip1.in, trip2.in, texmf.cnf
cases/trip/expected/          tripin.log, trip.log, trip.dvi, trip.typ, tripos.tex, 8terminal.tex
cases/trip/*.stdout|stderr|exit
observations/<id>/            work dir (if any) + stdout/stderr/exit captures
tools/check_fixtures.py       replay / reference check / capture tool
```

`hashes.tsv` columns: `path size sha256 role volatile`. `role` is `input`,
`expected`, `capture`, or `format-hash-only (not shipped)`; `volatile=yes`
marks the format bytes whose hash changes between dumps. Paths are relative to
this directory and use `/`.

## Manifest schema

`manifest.tsv` is tab-separated plain text; the four JSON columns (`argv`,
`env`, `outputs`, `hashes`) are written verbatim (a single line each — tabs
and newlines are forbidden inside descriptions), so `line.split("\t")` +
`json.loads` reads it.

| column | meaning |
| --- | --- |
| `id` | unique row id |
| `case` | case/scratch-group key; rows of one case run sequentially in one fresh scratch directory |
| `step` | integer order within the case |
| `kind` | `cli` (no staged cwd), `fixture` (enforced), `observation` (reported only unless `--include-info`; fails with `--strict-info`) |
| `match` | `exact` = raw bytes; `normalized` = mask timestamps only (below); `info` = observation, raw compare when included |
| `stage` | suggested implementation milestone: `cli`, `init-format`, `plain-build`, `plain`, `plain-installed`, `trip`, `diagnostic` |
| `cwd` | fixture-relative directory copied into the scratch dir before the case's first step, or `-` for an empty scratch |
| `argv` | JSON array after program name; tokens `{tex}`, `{dvitype}`, `{pltotf}` are replaced by executable paths |
| `stdin` | fixture-relative file fed on stdin, or `-` = `subprocess.DEVNULL` (immediate EOF) |
| `env` | JSON object added on top of the cleaned environment; `{scratch}` and `{fixtures}` expand to absolute paths |
| `outputs` | JSON object: file path relative to scratch -> expected-bytes path relative to this directory. Each listed file must exist and compare equal; no **other** file may be created or have changed content during the row |
| `hashes` | JSON object: scratch-relative file -> `{"size": N, "sha256": "...", "volatile": true?}`. Checked after the row: existence and size are always enforced; SHA-256 is enforced unless `volatile` is true (volatile still prints no failure and is refreshed by `--capture`) |
| `stdout`, `stderr`, `exit` | capture files for raw stdout, raw stderr, and decimal exit status without newline (`0`/`1`); shared by some rows |
| `description` | what the row pins down |

Staging and environment rules used by `tools/check_fixtures.py`:

* Each case gets one new temporary directory. Before the first step, the
  whole `cwd` directory is copied into it (files only, preserving subpaths;
  `out/.keep` keeps the `out/` dir, `empty-fmt-dir/.keep` keeps that dir).
  Rows run in `step` order; generated files from earlier steps (`mini.fmt`,
  `tex.fmt`, `trip.fmt`, `trip.dvi`) are therefore available to later steps.
* `--tex` selects the binary; `--dvitype`/`--pltotf` default to the sibling
  of `--tex` (`.exe`/no extension), then `PATH`. No row currently invokes
  `pltotf`; `trip.tfm` is committed.
* Inherited environment variables whose names start with `TEX`, `TFM`,
  `KPATHSEA`, `MKTEX`, `MKTFM`, `SOURCE_DATE`, `FORCE_SOURCE` or
  `WEB2RUST_TERMINAL_WIDTH` are removed,
  then `LC_ALL=C` and `LANGUAGE=C` are set, then the row's `env` is applied.
  This keeps a developer's `TEXINPUTS`/`TEXMFVAR`/etc. out of the fixtures.
* `match=exact` rows are compared byte-for-byte (stdout, stderr, every
  output). `match=normalized` rows apply the same timestamp masking below to
  stdout, stderr and every output before comparing. `.exit` files are always
  raw.
* `match=info` observations are skipped by default. With `--include-info`
  they are run and reported (`INFO`/`INFO-DIFF`); `--strict-info` makes any
  difference fail. Observation rows define `outputs={}` and `hashes={}`, so
  files they create in scratch (e.g. `texput.log`) are not checked.
* `--only SUBSTRING` limits rows by id; `--timeout` is per process (default
  180 s; the reference TRIP run needs only a few seconds).

## Normalization (`match=normalized`)

Only three fields are dynamic; everything else in a normalized row is still
compared byte-for-byte. `normalize(data: bytes)` in
[`tools/check_fixtures.py`](tools/check_fixtures.py) applies exactly:

| # | regex (bytes, Python `re`) | replacement | where it appears |
| ---: | --- | --- | --- |
| 1 | `TeX output \d{4}\.\d{2}\.\d{2}:\d{4}` | `TeX output XXXX.XX.XX:XXXX` (same length, binary-safe) | DVI preamble comment (e.g. `trip.dvi`), and `dvitype`'s `' TeX output ...'` line in `trip.typ` |
| 2 | `(\(preloaded format=[A-Za-z0-9_.-]+) \d{4}\.\d{1,2}\.\d{1,2}\)` | `\1 <FMTDATE>)` | log/stdout banner and `\dump` header, e.g. `(preloaded format=trip 2026.12.16)` -> `(preloaded format=trip <FMTDATE>)` |
| 3 | multiline `^(This is TeX(?:k)?, Version 3\.141592653[^\r\n]*?)  \d{1,2} [A-Z]{3} \d{4} \d{2}:\d{2}(?=\r?$)` | `\1  <DATE> <TIME>` | first line of `.log` files (` 16 DEC 2026 17:38` -> `  <DATE> <TIME>`) |

Row 1 is substituted before rows 2 and 3. Format **names** are not masked, so
a candidate should use the same format name (`tex`, `mini`, `trip`) to match.
Stdout/stderr in these fixtures contain no wall-clock date except
`(preloaded format=... <date>)` in dump/`-fmt` runs, which row 2 masks.
`SOURCE_DATE_EPOCH`/`FORCE_SOURCE_DATE` had no effect on the reference's
banner/comment (see notes), so masking is the reproducible approach.

## What each case pins down

### `cli` — exact CLI bytes (8 rows)

All in an empty scratch dir with stdin `DEVNULL`; captured under `cli/`:

| id | argv | stdout | stderr | exit |
| --- | --- | ---: | ---: | ---: |
| `cli-help` | `--help` | 2,966 | 0 | 0 |
| `cli-help-single` | `-help` | 2,966 (shared `cli/help.stdout`) | 0 | 0 |
| `cli-help-extra` | `--help extra` | 2,966 (shared) | 0 | 0 |
| `cli-version` | `--version` | 363 | 0 | 0 |
| `cli-version-single` | `-version` | 363 (shared `cli/version.stdout`) | 0 | 0 |
| `cli-noargs` | (none) | 116 | 0 | 1 |
| `cli-unknown-long` | `--bogus` | 116 | 36 | 1 |
| `cli-unknown-short` | `-bogus` | 116 | 35 | 1 |

`cli/help.stdout` has 52 CRLF lines, SHA-256 `31561868…`; `cli/version.stdout`
has 9 CRLF lines, SHA-256 `7b4e45fa…` (full hashes in `hashes.tsv`). Unknown
options make getopt print to stderr and TeX still starts, prompts `**`, sees
EOF on the terminal, and exits 1. See notes for the full help text and option
list.

**Candidate identity caveat:** these captures pin TeX Live 2026's own
kpathsea help/version text. The web2rust port deliberately prints its own
`web2rust` banner, help, and version (and no TeXk/`restricted \write18`
notices); use `--web2rust-identity` when replaying the reference fixtures
against that candidate. The flag normalizes TeX Live/TeXk banners to the
web2rust wording, strips the TeX Live-only notice lines, and skips the
byte-for-byte help/version text comparison (exit status and stderr are still
checked; the candidate's own identity is covered by `cargo test -p tex`).

### `mini` — self-contained format build/load (5 rows, stage `init-format`)

`mini.tex` sets the basic plain catcodes, defines `\hello` (a `\message`) and
`\bye` (`\par\end`), and ends with `\dump`. No `plain.fmt`, no TFM files, no
kpathsea configuration needed.

1. `mini-build`: `tex -ini -interaction=nonstopmode mini.tex` -> `mini.fmt`
   (120,737 B, `W2TX` header; existence+size checked, hash recorded volatile)
   and `mini.log` (459 B), stdout 474 B, exit 0. Banner is
   `(INITEX)` and stdout has the dump statistics + `(preloaded format=mini
   <FMTDATE>)` (normalized).
2. `mini-load-fmt`: `tex -interaction=nonstopmode -fmt=mini doc` with
   `TEXFORMATS=.` loads the just-built format. stdout 197 B, `doc.log` 223 B,
   exit 0. Note the web2c banner here: `This is TeXk, ... (preloaded
   format=mini ...)`, ` restricted \write18 enabled.` (stdout), and in the log
   ` %&-line parsing enabled.` and TeXk's `(preloaded format=mini <date>)`.
3. `mini-load-amp`: `tex -interaction=nonstopmode &mini doc` with
   `TEXFORMATS=.` -> stdout 164 B, `doc.log` 172 B, exit 0. Terminal banner
   says `(preloaded format=tex)` (default dump name printed **before** the
   format is loaded), while `doc.log` correctly records
   `(preloaded format=mini <date>)`. Same macros/output as `-fmt=mini`.
4. `mini-load-progname`: `tex --progname=mini -interaction=nonstopmode doc`
   with `TEXFORMATS=.` behaves like `-fmt=mini` (TeXk banner; stdout 197 B,
   `doc.log` 223 B, exit 0).
5. `mini-inline`: `tex -interaction=nonstopmode -fmt=mini '\hello\bye'` ->
   first non-option argument starts with backslash so it is TeX input, not a
   filename; writes `texput.log` (194 B), stdout 187 B, exit 0.

These rows need no TeX Live installation at all (only the reference/candidate
binary), so they are the recommended first end-to-end format test.

### `plain` — self-built plain format, documents, errors (11 rows)

`cases/plain/work/` holds byte-identical copies of TeX Live 2026's
`plain.tex` (44,615 B, SHA-256 `7c1223b8…`) and `hyphen.tex` (27,860 B,
SHA-256 `2c18acdc…`), plus `tex.ini` (`\input plain`, `\dump`, `\endinput`),
`hello.tex`, `msg.tex`, `bad.tex` (`\badmacro\bye`) and `out/.keep`. Every row
sets `TEXFORMATS=.`; local inputs are found because the default `TEXINPUTS`
starts with `.`. Fonts come from the installed TeX Live TFM tree
(`TFMFONTS`), so these rows need TeX Live's fonts (not the installed format).

| id | argv (after `tex`) | outputs | exit |
| --- | --- | --- | ---: |
| `plain-build` | `-ini -interaction=nonstopmode tex.ini` | `tex.log` (2,356 B), `tex.fmt` 303,162 B hash-only volatile | 0 |
| `plain-hello` | `-output-comment=FIXTURE-COMMENT hello` | `hello.dvi` 216 B, `hello.log` 178 B | 0 |
| `plain-message` | `msg` | `msg.log` 147 B | 0 |
| `plain-message-batch` | `-interaction=batchmode msg` | `msg.log` (same expected file as `plain-message`) | 0 |
| `plain-hello-job-outdir` | `-output-directory=out -jobname=jn -output-comment=FIXTURE-COMMENT hello` | `out/jn.dvi`, `out/jn.log` | 0 |
| `plain-error-undef-nonstop` | `-interaction=nonstopmode bad` | `bad.log` | 1 |
| `plain-error-undef-halt` | `-interaction=nonstopmode -halt-on-error bad` | `bad.log` | 1 |
| `plain-error-undef-batch` | `-interaction=batchmode bad` | `bad.log`; stdout only the 73 B banner | 1 |
| `plain-error-undef-errorstop` | `-interaction=errorstopmode bad` | `bad.log` | 1 |
| `plain-error-missing-file` | `-interaction=nonstopmode nosuchfile` | `texput.log` | 1 |
| `plain-error-bad-outdir` | `-interaction=nonstopmode -output-directory=nodir hello` | none (no file created) | 1 |

`plain-hello`'s DVI is deterministic because `-output-comment=FIXTURE-COMMENT`
replaces TeX's timestamped `TeX output YYYY.MM.DD:HHMM` preamble comment; it
is byte-identical to the no-option DVI except for the comment (216 B vs 228 B
with the default 27-byte preamble comment ` TeX output YYYY.MM.DD:HHMM`, which
starts with a space). With the local build its SHA-256 is
`08d78ea1…`. `plain-message`/`plain-message-batch` produce no DVI.
`plain-build`'s stdout is exact apart from `(preloaded format=tex <FMTDATE>)`;
its log includes the `\dump` transcript and plain's preloaded font list.
`bad.tex` is `\badmacro\bye\n`. The nonstop and batchmode runs write
byte-identical 460-byte `bad.log` files (SHA-256 `d8e00e96…`); batchmode
still writes the full log while stdout only gets the 73-byte banner. The
`-halt-on-error` log is 457 B: it omits the trailing ` )` line just before
`No pages of output.` The errorstopmode log is 262 B and records the `? `
prompt and `! Emergency stop.` path.

### `plain-installed` — default installed plain format (2 rows)

No `env` override: `tex hello` and `tex msg` load the installed
`tex.fmt` (`C:\texlive\2026\texmf-var\web2c\tex\tex.fmt`, 303,570 B, SHA-256
`fdb80f23…`, `W2TX` header). Outputs, stdout, stderr and exit are shared with
`plain-hello`/`plain-message`; only the format date in `.log` differs
(`2026.4.14` vs the local build's date), which normalization masks. Use these
rows once the candidate can find/load a default plain format; use `plain` if
it builds its own.

### `trip` — Knuth's TRIP torture test (3 rows, stage `trip`)

`cases/trip/work/` holds the upstream TeX Live `triptrap` inputs:
`trip.tex` (22,677 B, SHA-256 `15f15c2c…`), `trip1.in` (13 B), `trip2.in`
(14 B), `texmf.cnf` (2,210 B, SHA-256 `603fd677…`) and `trip.tfm` (3,116 B,
SHA-256 `2c94bdba…`). `trip.tfm` is committed; it was built once with
`pltotf.exe trip.pl trip.tfm` from upstream `trip.pl` (16,990 B, SHA-256
`93b38cc7…`, not shipped). Every TRIP row sets `env={"TEXMFCNF":
"{scratch}"}` so kpathsea reads the bundled `texmf.cnf` (search paths all
`.`, small memory constants) and leaves the installed configuration alone.
Terminal stdin is a file; stdout/stderr are pipes (CRLF on Windows).

1. **`trip-initex`** — `argv`: `tex --progname=initex --ini`; `stdin`:
   `cases/trip/work/trip1.in` (`\n\input trip\n`); env `TEXMFCNF={scratch}`.
   Writes `trip.fmt` (135,300 B, `W2TX`; hash-only and volatile) and
   `trip.log` = expected `cases/trip/expected/tripin.log` (12,923 B vs
   upstream master 12,900 B; differences: TL banner/date, `./trip.tex` path,
   format date, and TL's different string/memory/hyphenation constants:
   1374 vs 1326 strings, 24706 vs 23633 total length, trie `9 ops out of
   35111` vs `500`). stdout 2,930 B (`trip-initex.stdout`), stderr empty,
   **exit 1** (TRIP intentionally triggers errors; INITEX still dumps).
2. **`trip-run`** — same scratch, now with `trip.fmt`; `argv`: `tex
   --progname=tex`; `stdin`: `trip2.in` (` &trip  trip \n`); env
   `TEXMFCNF={scratch}`. Writes `trip.log` (184,074 B vs master 184,018 B;
   allowed differences: banner/date, `./` path, glue-set rounding
   `16341.99998fil` vs master's `16342.0fil` and three `down4`/`y4`/`y0`
   values, memory/string stats), `trip.dvi` (2,920 B, timestamp comment bytes
   normalized), `tripos.tex` (59 B, LF, byte-identical to upstream master),
   and `8terminal.tex` (0 B, written by trip's `\openout` tests). stdout
   2,545 B (`trip-run.stdout`), stderr empty, **exit 1**. stdout banner is
   the `&trip` quirk: `(preloaded format=tex)` on the terminal while the log
   says `(preloaded format=trip <date>)`.
3. **`trip-dvitype`** — `argv`: `dvitype -output-level=2 -dpi=72.27
   -page-start='*.*.*.*.*.*.*.*.*.*' trip.dvi` (no shell quoting needed: the
   single argv token is `-page-start=*.*.*.*.*.*.*.*.*.*`). stdout is saved
   directly as `cases/trip/expected/trip.typ` (19,290 B, CRLF, 16 pages);
   stderr empty; **exit 0**. vs upstream master `trip.typ` (18,060 B): banner
   `(TeX Live 2026)`, timestamp line, and three rounding values changed by
   the compiler/platform; everything else identical.

Reproduce TRIP by hand in a scratch copy of `cases/trip/work`:

```powershell
$env:TEXMFCNF = (Get-Location).Path
& C:\texlive\2026\bin\windows\tex.exe --progname=initex --ini < trip1.in > tripin.fot   # rc 1
Move-Item trip.log tripin.log
& C:\texlive\2026\bin\windows\tex.exe --progname=tex < trip2.in > trip.fot               # rc 1
& C:\texlive\2026\bin\windows\dvitype.exe -output-level=2 -dpi=72.27 '-page-start=*.*.*.*.*.*.*.*.*.*' trip.dvi > trip.typ   # rc 0
Remove-Item Env:TEXMFCNF
```

### `observations` — info-only diagnostics (5 rows)

| id | invocation | observed |
| --- | --- | --- |
| `obs-bad-interaction` | `tex -interaction=bogus hello` | stderr `warning: Ignoring unknown argument \`bogus' to --interaction.` (62 B CRLF), runs with default interaction, exit 0 |
| `obs-missing-fmt` | `tex -no-mktex=fmt -interaction=nonstopmode -fmt=nosuchfmt '\end'`, env `MKTEXFMT=0` | TeXk banner + ` restricted \write18 enabled.`, `I can't find the format file \`nosuchfmt.fmt'!`, exit 1, no fmtutil |
| `obs-amp-missing-fmt` | `tex -no-mktex=fmt -interaction=nonstopmode &nosuchfmt '\end'`, env `MKTEXFMT=0` | `Sorry, I can't find the format \`nosuchfmt.fmt'; will try \`tex.fmt'.`, falls back to installed `tex.fmt`, runs `\end`, exit 0 |
| `obs-texformats-missing` | `TEXFORMATS=empty-fmt-dir MKTEXFMT=0 tex -interaction=nonstopmode hello` | `I can't find the format file \`tex.fmt'!`, exit 1 |
| `obs-missing-file-default` | `tex nosuchfile` (default errorstop, stdin DEVNULL) | file-not-found + retry prompt with trailing `:`/space differences from nonstopmode, emergency stop, `texput.log` in scratch, exit 1 |

`obs-missing-fmt` and `obs-texformats-missing` are deterministic on the
reference; `obs-amp-missing-fmt` needs the installed `tex.fmt` to fall back
to. They are observations because they depend on TeX Live's kpathsea/fmtutil
behavior and on web2c's TeXk banner.

## Replaying and recapturing

From the repository root (Python 3.9+; reference machine has TeX Live 2026):

```powershell
# check the candidate binary (dvitype defaults to the sibling of --tex)
python tests/fixtures/tex/tools/check_fixtures.py --tex C:\texlive\2026\bin\windows\tex.exe

# include and strictly enforce the five info observations
python tests/fixtures/tex/tools/check_fixtures.py --tex C:\texlive\2026\bin\windows\tex.exe --include-info --strict-info

# replay the reference fixtures against the web2rust port (own identity text)
python tests/fixtures/tex/tools/check_fixtures.py --tex target\debug\tex.exe --include-info --web2rust-identity

# run only one case/row family
python tests/fixtures/tex/tools/check_fixtures.py --tex ...\tex.exe --only trip

# regenerate captures/expected files and refresh manifest hashes from the reference
python tests/fixtures/tex/tools/check_fixtures.py --tex C:\texlive\2026\bin\windows\tex.exe --capture
```

`--capture` runs every row (including observations) in fresh scratch dirs,
writes each row's `stdout`/`stderr`/`exit` and `outputs` expected files at the
manifest-listed paths, refreshes the `hashes` column (keeping `volatile`
flags), and rewrites `manifest.tsv` with `\n`. It reports `CAPTURE PROBLEM`
for missing expected outputs, unexpected created/modified files, or missing
hashed files, and exits nonzero if any occurred. Because dates are embedded
in logs/DVI, raw captures differ between capture runs while normalized
comparisons stay green; `hashes.tsv` is a static snapshot (regenerate it from
the files if recapturing; it is not touched by the tool).

## Reference checks and known gotchas

* Reference validation on 2026-12-16: `29 rows passed, 0 failed, 5 info
  passed, 0 info differed` with `--include-info --strict-info`.
* `trip.fmt`, `tex.fmt`, `mini.fmt` are **volatile**: rebuilding changes the
  SHA-256 even within the same minute (they are web2c `W2TX` dumps; the
  recorded hashes are capture-time only). Manifest `hashes` therefore sets
  `"volatile": true` for formats: existence and exact size are enforced, hash
  is recorded but not enforced. `trip.tfm` is stable and its SHA-256 is
  enforced.
* No TTY capture: the checker always uses piped stdout/stderr and
  file/DEVNULL stdin; it never opens a console, so prompt text at
  errorstopmode is the stdin-EOF variant, not a real interactive session.
* `cases/plain/work/plain.tex` and `hyphen.tex` are unmodified TeX Live 2026
  files (plain.tex's own notice permits unlimited copying/redistribution of
  unmodified copies). The TRIP files are public domain (upstream
  `texk/web2c/triptrap/README`).
* Do not run missing-format probes without `-no-mktex=fmt`/`MKTEXFMT=0`:
  kpathsea invokes `fmtutil-user` and may spawn parallel format builds and
  write under the user's `~/.texlive2026/texmf-var`. None of the fixtures do.
* `TEXFORMATS=.` is used in `mini` and `plain` so format files are read/written
  in the scratch cwd; `plain-installed` deliberately uses no override to test
  the installed default `tex.fmt` lookup.

For exact CLI text, timestamps, TRIP comparisons, option behavior and
unprobed areas, see [`notes/tex-reference.md`](../../../notes/tex-reference.md).
