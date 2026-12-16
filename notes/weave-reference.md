# WEAVE reference behaviour (TeX Live 2026, Windows)

Report for `web2rust` from black-box probing of the reference binary and from
reading its Knuth WEB source and TeX Live change file. All statements below
were checked against the binary unless marked as *source-derived* or
*unverified*. Golden captures live in
[`tests/fixtures/weave/`](../tests/fixtures/weave/README.md).

Reference: `C:\texlive\2026\bin\windows\weave.exe`
(`WEAVE 4.5 (TeX Live 2026)`, `kpathsea version 6.4.2`), captured 2026-12-16
on Windows (NT 10.0.26340).

Sources consulted (not shipped with the binary):

* Raw Knuth [`sources/weave.web`](../sources/weave.web): 187,257 bytes, SHA-256
  `cfc60754a531e242407e184860ea3063f27f37f4e804e2ae0b27b50e29a8d352`,
  4,903 LF lines, max line 80. No copy of `tex.web` exists in the repository;
  a temporary raw `tex.web` was probed ad hoc (see §8).
* TeX Live 2026 `texk/web2c/weave.ch`: 25,519 bytes, 787 LF lines, SHA-256
  `2f6104eeb932a179f8999501d9bb59249d934a7309766e78f09778c3286b81b1`.
  A verbatim copy is [`tests/fixtures/weave/inputs/weave.ch`](../tests/fixtures/weave/inputs/weave.ch).
  Its section references (`[5.50]`, `[19.239]`, ...) are cited as "TL change".
* The fixture captures and the ad-hoc probes described below. No kpathsea
  source was read for this report; the lookup rules are taken from the
  TANGLE report (same `kpse_web_format` path) and are marked accordingly.

The report prioritises what a Rust WEAVE needs to match the reference on the
fixtures and real sources. Section 12 lists what was not probed.

**Headline finding:** WEAVE 4.5 has **one output file, `.tex`**. It does not
write `.idx`, `.pool`, or any other companion file. The index, module-name
list and table of contents are all inside the `.tex`. `-x` suppresses the
whole index phase and ends the `.tex` with `\vfill\end`.

---

## 1. Command line

### 1.1 Parser and option table

`parse_arguments` (TL change, `[1.2]` / `[1.8]` area, around weave.ch line 683)
uses `getopt_long_only (argc, argv, "", long_options, &option_index)`: there
is no short-option string, so every option is a long option and both `-name`
and `--name` work. GNU permutation is in effect: options may appear before,
between or after positional arguments, and `--` ends option parsing.
Abbreviations are accepted when unambiguous (`-h`, `-v`, `--h`, `-ver`, ...).
Names are case-sensitive; `-c` and `-o` are not options.

Option table in definition order (only four real entries plus the sentinel):

| long name | arg | effect |
| --- | --- | --- |
| `help` | none | print help to stdout, exit 0 immediately |
| `version` | none | print version/licence block to stdout, exit 0 immediately |
| `p` | none | `pdf_output := 1`: preamble becomes `\input pwebmac` instead of `\input webmac`; no other output change |
| `x` | none | `no_xref := 1`: do not record cross references, and omit the index/module-name/TOC phase |

Both `p` and `x` are boolean `c_int_type` flags set to 1. They are sticky
(there is no `-no-x`), order-independent, and both may be given. There is no
`-c` (the changes-only option described in historical comments in `weave.ch`
is not in this option table), no `-o`, no length/format/output-name options.

Observed consequences:

* `-p -x` and `-x -p` produce byte-identical output (`basic-p-x`,
  `basic-x-p`; 328-byte `.tex`), and `-x` after the positional
  (`basic.web -x`) works (`basic-option-after-file`).
* Option bundling is not supported: `-px` is reported as
  ``unrecognized option `-px'``.
* `--p=1` / `--help=1` give "doesn't allow an argument" (see §1.4).
* `--` ends options; `-- basic.web` is the normal run (`basic-double-dash`).
  `--` alone leaves no positionals and gives the Need-one-to-three diagnostic.
* A bare `-` is *not* an option and *not* stdin (see §1.3 and §2.2).

There is no ambiguity among the four options; no ambiguous-option diagnostic
was observed. (With only these names, no prefix is ambiguous except possibly
an empty name, which getopt does not treat as an option.)

### 1.2 Help and version

`--help` / `-help` (also `--h`, `-h`, and other unambiguous prefixes) print the
same **576-byte** help text to **stdout** with CRLF endings, empty stderr,
exit 0. Full bytes:
[`tests/fixtures/weave/cli/help.stdout`](../tests/fixtures/weave/cli/help.stdout)
(SHA-256 `5c69bfed2af20b451ca3793ac995ca07592b8f710ba4faedfcf92f458c1fc0b3`).
Text with line endings normalized for reading:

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

`--version` / `-version` (also `-v`, `--v`, `--ve`, `--ver`, `--vers`) print
**335 bytes** to stdout, empty stderr, exit 0
([`cli/version.stdout`](../tests/fixtures/weave/cli/version.stdout), SHA-256
`c43c4dea874f3ff7e88db23bf181c113a644e263b413e45a94b790694385d1c7`):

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

`help`/`version` are action options handled inside the getopt loop, so **the
first action option encountered wins and exits 0 immediately**:
`--help --version` prints help; `--version --help` prints version. Both
`--help no-such.web` and `no-such.web --help` print help and exit 0 without
opening the input. `--help=1` is a getopt error. A preceding unknown option
fails first because getopt returns `?` immediately (source-derived; the same
behaviour was observed for TANGLE). The 12 CLI rows share the two captures.

The `WEAVE 4.5 (TeX Live 2026)` version line is printed by the generic TL
`print_version_and_exit`; the **run banner** is built differently (see §4.1):
raw `banner` is `This is WEAVE, Version 4.5`, and TL's main prints it followed
by `version_string` (` (TeX Live 2026)`). A port with its own banner
(`This is WEAVE, Version 4.5 (web2rust)`, ...) necessarily differs from all
stdout captures; see §9.

### 1.3 Positional arguments

After getopt, the positionals are `argv[optind..]`. The checks in TL's
`parse_arguments` are:

```
if (optind + 1 > argc) or (optind + 3 < argc) then begin
  write_ln (stderr, my_name, ': Need one to three file arguments.');
  usage (my_name);
end;
```

So fewer than 1 or more than 3 positionals produce, on **stderr**:

```
weave: Need one to three file arguments.\r\n
Try `weave --help' for more information.\r\n
```

(84 bytes; stdout empty; exit 1; no files created). Observed in `no-args`,
`too-many-args`, `double-dash-only`; also `-p` alone and `-x` alone. The
`weave:` prefix is `my_name` (not argv[0]); the Try line is the TL usage
shortcut.

If valid:

* `argv[optind]` is WEBFILE. It is extended with `.web` if it has no suffix
  (`web_name := extend_filename(arg, 'web')`).
* If a second positional is present and is **not exactly `-`**, it is
  CHANGEFILE (`chg_name := extend_filename(arg, 'ch')`). If it is exactly
  `-`, `chg_name` stays null: no change file is opened, equivalent to an
  empty change file. If no second positional, there is no change file.
* If a third positional is present, it is OUTFILE (`tex_name :=
  extend_filename(arg, 'tex')`); otherwise the default output name is derived
  from WEBFILE (§2.3).

Consequences:

* `weave basic.web` opens `basic.web`, no change, `basic.tex`.
* `weave basic.web -` opens `basic.web`, no change, `basic.tex`; byte-identical
  to the previous form (`basic-dash-nochange`).
* `weave basic.web change.ch out` opens all three; output `out.tex`.
* `weave basic.web change` (no third arg) opens `change.ch` (appended) and
  writes default `basic.tex` (`change-noext`).
* More than three positionals: the diagnostic in §1.3, even if the extras
  would otherwise be ignorable.
* `weave -`: `-` is a positional if no option context claims it; it is never
  stdin. `extend_filename('-', 'web')` gives `-.web`, lookup fails
  (`dash-as-web-file`), and a 12-byte `-.tex` is left behind.
* An option-looking token after the positionals is still parsed as an option
  under GNU permutation, unless preceded by `--` (see `basic.web -x`). The
  third positional is the OUTFILE only when it remains a positional after
  option parsing.

### 1.4 Option errors and diagnostics

getopt diagnostics go to **stderr**, include the literal `argv[0]` path, and
are followed by ``Try `weave --help' for more information.``; exit 1, stdout
empty, no files created. Exact reference bytes (all CRLF):

| command | stderr (shown with `\r\n` as CRLF) | bytes |
| --- | --- | ---: |
| `weave --bogus` | ``C:\texlive\2026\bin\windows\weave.exe: unrecognized option `--bogus'\r\nTry `weave --help' for more information.\r\n`` | 112 |
| `weave -bogus` | same with `-bogus` | 111 |
| `weave -c basic.web` | same with `-c` (unrecognized option) | 107 |
| `weave --help=1` | ``...: option `--help' doesn't allow an argument\r\nTry ...\r\n`` | 124 |
| `weave --p=1 basic.web` | ``...: option `--p' doesn't allow an argument\r\nTry ...\r\n`` | 121 |

`-c`, `-o`, `-px` etc. are "unrecognized option". Because argv[0] is embedded,
these messages are only byte-reproducible when the reference is invoked by
the same literal path; they are `match=info` observations. `weave` with no or
too many files uses `my_name` and is also info (the `Need one to three`
prefix is stable, but the Try line is TL wording).

---

## 2. File names and lookup

### 2.1 kpathsea primitives

From kpathsea `find-suffix.c`, `extend-fname.c`, `basechsuffix.c` (same helpers
as TANGLE; see `notes/tangle-reference.md` §2.1):

* `find_suffix(name)` — if the last path component contains a dot, the suffix
  starts after its last dot; dots in directory components are ignored.
  `out.` has the empty suffix; `foo` has none.
* `extend_filename(name, ext)` — if `find_suffix(name)` is NULL, return
  `name + "." + ext`; otherwise return `name` unchanged. It does not check
  existence and does not strip existing suffixes.
* `basename_change_suffix(name, old, new)` — take the basename (drop directory
  components), remove a trailing `old` case-insensitively if present, then
  append `new`.

### 2.2 Input names and kpathsea `web` lookup

`web_name := extend_filename(argv[optind], "web")`;
`chg_name := extend_filename(argv[optind+1], "ch")` unless the argument is
exactly `-`. Both are then opened with `kpse_open_file(name, kpse_web_format)`.
That format is `web`, environment variable **`WEBINPUTS`** (not `TEXINPUTS`),
suffixes `.web` (standard) and `.ch` (alternate). With TeX Live's
`try_std_extension_first = t`, the lookup order for a name after
`extend_filename` is:

* if the name already ends (case-insensitively) in `.web` or `.ch`: try only
  the name itself through WEBINPUTS (cwd first);
* otherwise: try `<name>.web` first, then `<name>` itself, through WEBINPUTS.

This matches the TANGLE report; for WEAVE the lookup was only probed with
local files, but `kpse_open_file(..., kpse_web_format)` is the same call. The
change file uses the same `web` format, so a missing CHANGEFILE says "web
file", and a change argument without a suffix gets `.ch` appended by
`extend_filename` (unless its basename already has a dot).

| argument / files | opened | notes |
| --- | --- | --- |
| `basic` with `basic.web` | `basic.web` | extend appended `.web`; a plain `basic` is ignored |
| `basic.web` | `basic.web` | as-is; `basic.web.web` is not tried |
| `BASIC.WEB` | `BASIC.WEB` | `.web` matched case-insensitively for output naming; observed output `BASIC.tex` |
| `sub/basic.web` | `sub/basic.web` | found directly; outputs go to the cwd basename |
| `dotted.name` with only `dotted.name` | `dotted.name` | extend leaves it; kpathsea tries `dotted.name.web` first (absent), then `dotted.name` (`basic-dotted-name`) |
| `basic.web bad-change.ch` | both | exact names |
| `basic.web basic` with only `basic.ch` | `basic.ch` | `.ch` appended; searched as-is (ends in alternate suffix) |
| `basic.web no-such.ch` | change fails | fatal says ``web file `no-such.ch' not found.`` despite it being a change file |
| `basic.web -` | no change file | `-` is a special null-change shortcut, not a filename |
| `-` (as WEBFILE) | fails `-.web` | creates 12-byte `-.tex` first; `dash-as-web-file` |

Missing WEBFILE or CHANGEFILE produces a kpathsea fatal on **stderr**; exit 1.
Because the output is opened (and its 12-byte preamble written) and the banner
printed before input lookup, the full observable shape is:

```
stdout (44 bytes): This is WEAVE, Version 4.5 (TeX Live 2026)\r\n
stderr (53 bytes): weave.exe: fatal: web file `missing.web' not found.\r\n
exit: 1
```

and a pre-existing (or newly created) `missing.tex` is truncated to the
12 bytes `\input webma` (`missing-web-file`, `missing-change-file`,
`dash-as-web-file`). See §3.1. argv[0]'s **basename** (`weave.exe`) appears in
the kpathsea message; it is not the full path.

`WEBINPUTS`/kpathsea path search with WEAVE was not probed; `TEXINPUTS` has no
effect on the analogous TANGLE format. All fixtures use direct local files.

### 2.3 Default output names

When no OUTFILE is given:

```
tex_name := basename_change_suffix(web_name, ".web", ".tex")
```

The basename is taken from the **given** WEBFILE argument (not the resolved
path), directory components are discarded, a trailing `.web` is removed
case-insensitively, and `.tex` is appended. Outputs always go to the
**current working directory**. Unlike TANGLE there is no second (pool) file.

| WEBFILE argument | file opened | default output |
| --- | --- | --- |
| `basic` | `basic.web` | `basic.tex` |
| `basic.web` | `basic.web` | `basic.tex` |
| `BASIC.WEB` | `BASIC.WEB` | `BASIC.tex` |
| `sub/basic.web` or `sub\basic.web` | `sub/basic.web` | `basic.tex` in cwd (`basic-subdir-input`) |
| `dotted.name` | `dotted.name.web` if present, else `dotted.name` | `dotted.name.tex` (`basic-dotted-name`; suffix appended, not replaced) |
| absolute `...\basic.web` | that path | `basic.tex` in cwd |

### 2.4 Explicit OUTFILE

With an OUTFILE positional:

```
tex_name := extend_filename(OUTFILE, "tex")
```

`extend_filename` appends `.tex` only when the last path component has no dot.
Directory components are preserved and must already exist. No suffix is
stripped or replaced.

| OUTFILE | output | notes |
| --- | --- | --- |
| `out` | `out.tex` | default extension appended (`basic-explicit-out`) |
| `out.tex` | `out.tex` | used as-is (`basic-explicit-out-tex`) |
| `out.xyz` | `out.xyz` | any suffix is kept; no `.tex` (`basic-explicit-out-custom-ext`) |
| `out.foo.bar` | `out.foo.bar` | as-is |
| `out/custom.tex` (dir exists) | `out/custom.tex` | directory preserved (`basic-subdir-out`) |
| `out.` | `out` on disk | extend leaves `out.`; Win32 trims the trailing dot (`trailing-dot-outfile`, info) |
| `no/such/out` (dir missing) | open fails | `no/such/out.tex: No such file or directory` + `weave.exe: `; see §3.1 |
| `-` as OUTFILE | not probed | would yield `-.tex` by `extend_filename`; not fixtured |

There is no `.idx` name derivation: no other output is opened, regardless of
reflect mode.

---

## 3. Output files and lifecycle

### 3.1 Execution order and failure shapes

The order (source and observed):

1. `parse_arguments`: getopt, positional count check, compute `web_name`,
   `chg_name`, `tex_name`. Diagnostic failures here leave no files.
2. `initialize` → `@<Set init...@>` opens the `.tex` with
   `rewrite(tex_file, tex_name)` (create/truncate), sets `out_ptr:=1`,
   `out_line:=1`, `out_buf[1]:="c"`, and immediately
   `write(tex_file,'\input webma')` — or `'\input pwebma'` when `-p`
   (TL change `[12.124]`). This 12-byte prefix is written before anything is
   read. The buffered `"c"` is not yet on disk.
3. Main prints the run banner (`print(banner); print_ln(version_string)`), so
   the banner is on stdout even if opening the input later fails.
4. `Phase_I` → `reset_input` → `open_input`: `kpse_open_file(web_name, ...)`,
   then the change file if any. A kpathsea fatal here exits 1 directly (via
   the library); no history line is printed. The `.tex` is left at 12 bytes,
   `\input webma` with **no trailing newline**, existing output truncated.
5. Phase I scan, Phase II output, Phase III index (unless `-x`), then the job
   history is printed and exit status is 0 or 1.

Observed consequences:

* Missing WEBFILE or CHANGEFILE: stdout is exactly the 44-byte banner; stderr
  is the kpathsea fatal; exit 1; `.tex` exists with 12 bytes; existing `.tex`
  is truncated; no other files (`missing-web-file`, `missing-change-file`).
* Failure to open the OUTFILE happens in `rewrite` before step 3: **stdout is
  empty** (banner not printed), stderr is the C `perror` line plus
  `weave.exe: ` with **no newline**, exit 1, nothing created
  (`output-open-failure`; 55 stderr bytes for `no/such/out.tex`).
  Exact stderr: `no/such/out.tex: No such file or directory\r\nweave.exe: `.
* Existing `.tex` outputs are silently truncated/overwritten
  (`basic-stale-output`); no prompt, backup, or temp file. WEAVE creates no
  other files, so there is nothing like TANGLE's stale `.pool` to preserve.
  A stale `.idx` from elsewhere would simply be untouched.
* WEAVE never reads stdin. `stdin` was DEVNULL for every capture. `-` as the
  second positional is only the null-change shortcut; as WEBFILE it is a
  literal filename.
* WEAVE never deletes a file. In particular, a previous run's `.idx` (if a
  user has one) is not removed or rewritten; WEAVE never creates one.
* Self-overwrite (OUTFILE equal to WEBFILE) was not probed. By the order
  above, opening the output first would truncate the input before it is read;
  do not rely on it.

### 3.2 The `.tex` output

* One output, plain text, **LF-only** line endings even on Windows (TL writes
  through the binary/text file mode used by `rewrite`; all 33 fixture and 3
  real `.tex` goldens contain only LF, no CR). Lines wrap at at most
  **80** characters (`line_length=80`; all real goldens have max line 80).
  The preamble is `\input webmac\n` (or `\input pwebmac\n` for `-p`).
* The output starts with the 12-byte prefix `\input webma` + `c` buffered,
  flushed on the first `finish_line`; the first full line is
  `\input webmac` (14 bytes incl. LF). Empty input demonstrates the skeleton:
  32 bytes,
  `\input webmac\n\n\n\n\inx\n\fin\n\con\n` — i.e. preamble followed by three
  blank lines and an empty index.
* Module markers: `\N` for an `@*` starred module, `\M` for an `@ ` or other
  unnamed module (full forms `\N1.  `, `\M2.`); a changed module gets `*`
  after the number (`\N2\*.  `); `\fi` ends a module. Named module definitions
  emit `\X<module-number>:<name>\X` and references use `\X...\X`; changed
  ones carry `*` (`\X5\*:Say hello\X`). `\Y` separates non-empty parts of a
  module; definitions use `\D`/`\P`; the index is `\inx ... \fin` and the
  module-name list follows it, then `\con`.
* With `-x` the file ends `\vfill\end\n` instead of `\inx...\fin\con`; the
  rest of the body is unchanged. Size comparisons on `basic.web`:
  default 410 bytes, `-p` 411 (only `pwebmac`), `-x` 327, `-p -x` 328,
  `-x` + change 354, default + change 449.
* With a valid change file, `\ch 2\*.` (or a comma-separated list) is emitted
  just before `\inx`; changed identifiers carry `\*` after their module
  reference (`\[2\*]` etc.). With `-x` the `\ch` list and index are gone, but
  changed-module `*` markers in the body and `\X...\*...\X` remain.
* Real sizes: weave-raw 289,330; weave-with-change 298,834; tangle-raw 198,097;
  raw tex.web 1,621,316 (ad hoc). Full bytes are the goldens; this report does
  not re-derive the token-formatting algorithm (it is WEAVE's existing
  `output_Pascal` logic, exercised by the real goldens).

### 3.3 No `.idx`; what `-x` does

There is **no separate index file**. `strings weave.exe` has no "idx" string;
no `.idx` appears in any of 61 reference runs. The index is the `\inx...\fin`
block in the `.tex`.

`-x` (`no_xref`) is implemented in the TL change in three places:

* `new_xref` returns immediately: no cross-reference records are kept
  (saves memory), though identifier lookups still happen for formatting;
* Phase III is skipped: the TL code checks `if no_xref` and writes
  `finish_line; out("\")... out("v")("f")("i")("l")("l"); ... out("e")("n")("d");
  finish_line` instead of the index block, with no `Writing the index...`
  print and no `\ch` list;
* `Done.` is still printed once (after the if/else). Since the index phase
  normally begins with `print_nl('Writing the index...')`, with `-x` there is
  no newline before `Done.`: stdout ends `...*1*2Done.\r\n`. If a Phase-II
  error left the cursor in an error-context line, `Done.` follows those spaces
  on the same line.

Observed `basic-x` stdout (112 bytes):

```
This is WEAVE, Version 4.5 (TeX Live 2026)\r\n
*1*2\r\n
Writing the output file...*1*2Done.\r\n
(No errors were found.)\r\n
```

`-p` only changes the preamble. `-p -x` is 328 bytes: `\input pwebmac` +
`-x` body + `\vfill\end`.

---

## 4. stdout / stderr formatting and exit status

### 4.1 Streams and banner

* The terminal output (`term_out`) is **stdout** in this build (TL change
  `[3.20]`); WEAVE's own `! ...` errors, warnings and final history line go to
  **stdout**. stderr is empty for all normal runs, including erroneous ones
  (`bad-syntax`, unknown controls, all change-file errors, warnings).
* stdout and stderr are C text-mode streams → every `\n` becomes `\r\n`.
  All `.stdout`/`.stderr` captures are CRLF-only; `.tex` is LF-only.
* stderr is used only for: getopt option errors, the positional-count usage
  message (`weave: Need one to three file arguments.` + Try line), kpathsea
  fatal "web file ... not found", and the raw `fopen` failure (perror line +
  `weave.exe: `, no newline).
* Run banner bytes: `This is WEAVE, Version 4.5 (TeX Live 2026)\r\n` — 44
  bytes. Knuth's `@d banner=='This is WEAVE, Version 4.5'`; TL's main does
  `print(banner); print_ln(version_string)`, producing the parenthesized TL
  suffix. `--version`'s first line is different (`WEAVE 4.5 (TeX Live 2026)`).
  A port with its own banner/version string will differ in every stdout
  capture and in `--help`/`--version`; see §9.
* `update_terminal` is `fflush(stdout)` in TL; it is called after printing
  each `*N` progress star and at some other points. Output is deterministic
  when piped; no terminal-vs-pipe difference was probed.

### 4.2 Successful stdout skeleton

`basic-default` (134 bytes; `<CRLF>` shown explicitly):

```
This is WEAVE, Version 4.5 (TeX Live 2026)<CRLF>
*1*2<CRLF>
Writing the output file...*1*2<CRLF>
Writing the index...Done.<CRLF>
(No errors were found.)<CRLF>
```

* Banner once at the start of main, before Phase I.
* Phase I prints `*` + module number for each **starred** (`@*`) module, with
  no newline. `@ ` modules increment the module count but print nothing. So
  `basic.web` gives `*1*2`; a single starred module gives `*1`; an empty file
  gives no star and the next `print_nl` produces a blank line.
* `Writing the output file...` is printed with a leading newline by Phase II.
  **Stars appear a second time** here: `@<Output the code for the beginning of
  a new module@>` prints `*<number>` for starred modules during the output
  pass. So the same stars are printed in Phase I and Phase II. There are no
  progress dots and no per-cent progress in WEAVE.
* After Phase II the cursor is generally left right after the last star (no
  newline). `Writing the index...` begins with `print_nl`, so in the default
  run it starts a new line; it prints `Done.` immediately after (no newline).
  With `-x` there is no index phase, so `Done.` is appended directly
  (`...*1*2Done.`).
* Then the history line is printed with a leading newline:
  * spotless → `(No errors were found.)`, exit 0;
  * harmless warnings → `(Did you see the warning message above?)`, exit 0;
  * error → `(Pardon me, but I think I spotted something wrong.)`, exit 1;
  * fatal → `(That was a fatal error, my friend.)` (source string; kpathsea
    open failures bypass history, see §3.1).
* No `N strings written to string pool file.` line; no pool exists. No
  dots. stdout length varies with stars and warnings, not with output size
  (except no per-line progress at all).
* A warning example (`rich-default`, 206 bytes):

```
This is WEAVE, Version 4.5 (TeX Live 2026)<CRLF>
*1*2<CRLF>
! Never used: <Helpers><CRLF>
! Never used: <Main program><CRLF>
Writing the output file...*1*2<CRLF>
Writing the index...Done.<CRLF>
(Did you see the warning message above?)<CRLF>
```

  `Never used`/`Never defined` warnings are printed after Phase I and before
  `Writing the output file...`. A zero-byte input gives 126 bytes:
  banner, a blank line, `Writing the output file...`, `Writing the index...Done.`
  and the history line (no stars).

Real stdout sizes: weave-raw 288, weave-with-change 288 (only the final star
differs, `*265` vs `*272`), tangle-raw 264.

### 4.3 Error reporting placement and format

Diagnostics use `err_print`: a line `! Message.` followed by ` (l.N)` or
` (change file l.N)`, then one or more context lines echoing the source line
with spaces under the error position. Examples (CRLF normalized):

```
! Change file entry did not match. (change file l.2)
  writeln("this line is not in the web file");
                                               
```

```
! Change file ended before @y. (change file l.3)


 
```

```
! Unknown control code. (l.2)
@
 i other.web 
```

`! String constant didn't end. (l.6)` and `! You need an = sign after the
section name. (l.16)` are also in the fixtures. Errors do not stop output:
WEAVE normally finishes writing the `.tex` (including a partial index) and
then exits 1.

Placement is phase-dependent and differs from TANGLE:

* Change-file orphan errors (`@y`/`@z` without `@x`) are reported after the
  Phase-I stars and before `Writing the output file...`
  (`change-orphan`).
* `change-mismatch` is reported **after** `Writing the index...Done.` because
  errors detected during Phase I are suppressed and the mismatch is only
  reported in Phase II (`change-mismatch`, 313 stdout bytes; `.tex` unchanged
  from default).
* `change-truncated` is reported after the output stars, then writing
  continues with module 2 marked changed (`change-truncated`).
* Syntax errors in the WEB text appear during Phase II after the output
  stars (`bad-syntax`).
* Some Phase-II errors (including the mismatch) are printed after `Done.`
  because the error is noticed at the end of the second scan; the history
  line follows.

WEAVE keeps TANGLE's habit of reporting errors on **stdout**, but the
placement is not TANGLE's: TANGLE reports a change mismatch before
`Writing the output file`; WEAVE reports it after `Done.`.

Messages observed in fixtures/observations: `! Never used: <Helpers>`,
`! Where is the matching @x?`, `! Change file ended before @y.`,
`! Change file entry did not match.`, `! Unknown control code.`,
`! String constant didn't end.`, `! You need an = sign after the section name.`,
`! TeX string should be in Pascal text only.`, `! You can't do that in
Pascal text.`, `! You can't do that in TeX text`. The full wording for other
errors is in `sources/weave.web`'s `err_print` calls; the real weave.tex run
exercises the clean path.

### 4.4 Exit status

* `0`: spotless runs and harmless-warning runs (`rich-default` with Never
  used warnings; `prose-only`; `empty-web`), plus `--help`/`--version`.
* `1`: any `error_message` run (`bad-syntax`, unknown controls, change
  mismatch/truncated/orphan), all option/usage errors, kpathsea missing
  input/change, and OUTFILE open failures.
* No other statuses observed. TL's `jump_out` ends with
  `if (history <> spotless) and (history <> harmless_message) then uexit(1)
  else uexit(0)`; kpathsea fatal / rewrite failure paths exit 1 before that
  history is printed.
* Errors do not remove an already-written `.tex`; a failed run leaves the
  complete or partial `.tex` in place.

---

## 5. `-p` and `-x` in detail

| property | default | `-p` | `-x` | `-p -x` |
| --- | --- | --- | --- | --- |
| preamble | `\input webmac` | `\input pwebmac` | `\input webmac` | `\input pwebmac` |
| index block (`\inx...\con`) | yes | yes | no, ends `\vfill\end` | no, ends `\vfill\end` |
| stdout `Writing the index...` | yes | yes | no | no |
| `Done.` placement | new line from index phase | new line | directly after Phase-II stars | directly after stars |
| `\ch` changed-module list | if change exists | if change exists | omitted | omitted |
| changed `*` markers in body | yes | yes | yes | yes |
| cross references recorded | yes | yes | no (new_xref returns) | no |
| `basic.web` `.tex` size | 410 | 411 | 327 | 328 |
| `basic.web` stdout size | 134 | 134 | 112 | 112 |

`-p` has no other observed effect (body bytes after the preamble are
identical). `-x` has no effect on output naming. Both are independent
booleans; order does not matter. `-x` removes module-name list / TOC along
with the index because they are all part of the Phase-III `else` block
(TL change `[19.239]`).

---

## 6. Change files

WEAVE shares the WEB change-file format with TANGLE:

* A non-`@` header comment is allowed; lines until the first `@x` are ignored
  (`comment-only.ch` is a valid empty change set: byte-identical to default,
  exit 0).
* `@x` begins old text, `@y` begins new text, `@z` ends the entry. Old text
  must match the WEB input; `@x`/`@y`/`@z` may have text after them on the
  same line. Old/new text lines are ordinary WEB lines (leading/trailing
  blanks are not significant in the matching rules of the shared scanner).
* Valid changes are applied in both Phase I and Phase II so module numbering
  stays aligned; changed modules get `*` markers, the `\ch ...` list is
  emitted before `\inx`, changed index refs are starred, and the changed text
  replaces the old text in the output. `basic.ch` changes `basic.tex` from
  410 to 449 bytes; `rich.ch` from 771 to 829 (`rich-with-change`).
* The trailing module count can change when the change file inserts WEB
  control codes; TL's own `weave.ch` takes weave.web from 265 to 272 modules.
* A malformed change produces `!` errors on stdout and exit 1, but the `.tex`
  is still written: mismatch (`basic.tex` is the default, 410 bytes),
  truncated (`basic.tex` has module 2 marked changed and the changed region
  truncated, 373 bytes), orphan `@y`/`@z` (default output, errors before the
  output phase). See §4.3 for placement.
* Error strings observed: `! Where is the matching @x?`,
  `! Change file ended before @y.`, `! Change file entry did not match.`
  (Other change errors in the shared scanner: `! Change file ended after @x`,
  `! Change file ended without @z`, `! Where is the matching @y?`,
  `! Where is the matching @z?`, `! WEB file ended during a change`,
  `! Hmm... <n>...`; source-derived, not individually fixtured.)
* `-` as CHANGEFILE opens no change file; output is byte-identical to
  omitting it. `-x` with a change still applies the change and keeps body
  changed markers but omits index and `\ch` (`x-with-change`).
* The TL `weave.ch` is a normal (large) change file in this format and is
  used for the `weave-with-change` real golden. It changes the option parser,
  constants, terminal handling, preamble handling, error handling, etc. (see
  §7); the raw vs with-change outputs differ substantially (289,330 vs
  298,834 bytes).

---

## 7. TeX Live `weave.ch` extensions and reference-build constants

The reference `weave.exe` is raw Knuth WEAVE 4.5 woven with the TL change file
in `inputs/weave.ch`. User-visible effects observed/relevant:

* Long-option CLI and kpathsea: adds `parse_arguments`, `my_name`, `-help`,
  `-version`, `-p`, `-x`, TL help text, kpathsea `web` input lookup,
  `kpse_set_program_name`, version/licence output, and uexit-based exit
  status. Knuth's original has a simple command-line (`weave webfile
  changefile texfile`) with none of these options.
* `my_name` is `weave`, used in the positional usage message; kpathsea uses
  `argv[0]`'s basename for fatal messages and getopt uses full `argv[0]` for
  option errors.
* Terminal I/O is stdout; `update_terminal` = `fflush(stdout)`; errors and
  history are on stdout (raw Knuth's terminal is system-dependent). Banner is
  printed as `banner` + TL `version_string`.
* `-p`: preamble `pwebmac` (TL change `[12.124]`).
* `-x`: new_xref early return and Phase-III `\vfill\end` branch (TL change
  `[5.50]`, `[19.239]`).
* Verbatim control code (`@=...@>`) is accepted in Pascal text; in TeX text
  a verbatim string gives `! Verbatim string should be in Pascal text only.`
  (TL change `[18.222]`; source-derived, not fixtured).
* Guard against `get_line` while parsing a module name (TL change `[9.82]`);
  TeX line-break `%` fixes (TL change `[12.127]`); purify of `reduce`/`squash`
  (TL change around `[15.148]`/`[15.151]`).
* Larger tables than Knuth's defaults: `max_bytes=65535`, `max_names=10239`,
  `max_modules=4000`, `hash_size=8501`, `buf_size=1000`, `longest_name=10000`,
  `max_refs=65535`, `max_toks=65535`, `max_texts=10239`, `max_scraps=10000`,
  `stack_size=2000`, `ww=3`, `byte_mem` *3. These allow the real weave.ch
  change-file run and tex.web to fit; overflow messages are not fixtured.
* `-x` plus change: index omitted but changed markers retained (see §5).
* No `-c`/changes-only option remains despite historical comments in
  weave.ch; no `.idx`.

The TL change file is not applied to the **raw** weave.web run
(`weave-raw`); both raw and TL outputs are goldens.

---

## 8. Real-world goldens and ad-hoc probes

| run | inputs | argv | output | bytes | SHA-256 | stdout bytes |
| --- | --- | --- | --- | ---: | --- | ---: |
| `weave-raw` | `sources/weave.web` | `weave.web` | `weave.tex` | 289330 | `6fb5cbaffd26971bfa832cfa9b0cfa87fcef8eaec7b45433f46180c65e9e9699` | 288 |
| `weave-with-change` | `sources/weave.web`, `inputs/weave.ch` | `weave.web weave.ch` | `weave.tex` | 298834 | `e0354f1f6864a19179d3cd9f2e5778472d2855c861b73853889015e227926fec` | 288 |
| `tangle-raw` | `sources/tangle.web` | `tangle.web` | `tangle.tex` | 198097 | `b804caa0408538b0c9b32caea8984a489ac82437ab52750d237cc3e0eefc5635` | 264 |

* All three have stderr empty and exit 0; outputs are LF-only, max line 80.
  The `.web` inputs were staged under their basenames in a scratch cwd.
* `weave-with-change` is the **reference build's own input** (woven with TL
  weave.ch) and is therefore the most important real golden. `weave-raw`
  is raw Knuth weave.web without a change file; its output is 9,504 bytes
  smaller and has 7 fewer modules (265 vs 272). `tangle.web` is the raw
  Knuth TANGLE source, woven without tangle.ch.
* `weave-raw` stdout (288 bytes) is banner, `*1*11*...*264*265`, newline,
  `Writing the output file...` + the same stars, newline,
  `Writing the index...Done.`, history. `weave-with-change` differs only in
  the final star (`*272`). `tangle-raw` stdout is 264 bytes with stars for
  tangle.web's starred modules; all three end `(No errors were found.)`.
* Ad hoc, not stored: raw `tex.web` (1,031,999 bytes, SHA-256
  `c62ab513ef167e93f71a23bd34f311e243210afd7c7a0f9b779614b71e398324`) produced
  `tex.tex` 1,621,316 bytes, SHA-256
  `5022ea7013becc6fe8e5cbaf91c58be07044c80fcaf4e80f3fb94b5e631a5bd7`,
  stdout 570 bytes, exit 0. (The temporary copy is in
  `C:\Users\Straw\AppData\Local\Temp\tex-research\tex.web`; the workspace
  has no `sources/tex.web`, so it is not a manifest row.)
* `sources/tangle.web` hash is `60bb22ffee...` (130,406 bytes), matching the
  TANGLE report. `sources/weave.web` and `inputs/weave.ch` hashes are in the
  header.

---

## 9. Recommendations for a Rust WEAVE / fixtures

* Model the output as **one `.tex`**; do not create `.idx`/`.pool`. If a
  candidate creates any extra file, the checker's "unexpected created/modified
  files" check fails it.
* Match lifecycle: open/truncate output and write the 12-byte preamble before
  opening inputs and print the banner before input lookup. Missing
  input/change must leave a 12-byte `.tex`, print the 44-byte banner, and
  write the kpathsea-style fatal to stderr; missing OUTFILE directory must
  print nothing on stdout and fail before the banner.
* Match `-p` (preamble only) and `-x` (no index, `\vfill\end`, no
  `Writing the index...`, `Done.` glued to stars). Support option
  permutation, single/double dash, abbreviations, and `--`; do not silently
  accept `-c`.
* Exact stdout/tex captures are the oracle. The 48 exact rows are 33
  hand-written + 12 CLI + 3 real; 13 info observations document diagnostics.
  The reference `--help`/`--version` text and `argv[0]`-embedding diagnostics
  are build-specific. A port with its own banner/help/version will fail the
  banner on every stdout row and the 12 CLI rows; the intended way to compare
  is to change its banner to the reference or to compare `.tex`/exit/stderr
  and accept stdout-banner diffs. (The lead reports the Rust WEAVE matches
  the reference `.tex`/exit/stderr on the real sources while using its own
  `(web2rust)` banner.)
* If the port wants exact reference stdout too, the banner must be
  `This is WEAVE, Version 4.5 (TeX Live 2026)\r\n` and the error/history text
  as in the fixtures; otherwise treat stdout rows as informational. The
  README's `--id` selector can isolate rows.
* Do not infer an `.idx` feature from the task description: none exists in
  this WEAVE. `-x` is the only index-related option.
* Keep raw bytes: `.tex` LF, stdout/stderr CRLF, exit decimal without newline;
  nested `.gitattributes * -text`.

---

## 10. Quick reference: observed stdout/stderr shapes

| run | stdout | stderr | exit |
| --- | --- | --- | --- |
| `basic.web` | 134 B: banner, `*1*2`, `Writing the output file...*1*2`, `\nWriting the index...Done.`, history | empty | 0 |
| `-x basic.web` | 112 B: banner, `*1*2`, `Writing the output file...*1*2Done.`, history | empty | 0 |
| `rich.web` | 206 B: banner, `*1*2`, two `! Never used` lines, output line+stars, index line, warning history | empty | 0 |
| `prose.web` | 130 B: banner, `*1`, output line+`*1`, index line, history | empty | 0 |
| `empty.web` | 126 B: banner, blank line, output line, index line, history | empty | 0 |
| `bad.web` | 250 B: banner, `*1`, output line+`*1`, error + context, index line, error history | empty | 1 |
| `include.web` (`@i`) | 207 B: banner, `*1`, output line+`*1`, `! Unknown control code.` + context, index line, error history | empty | 1 |
| `basic.web basic.ch` | same 134 B stdout as default (no new warnings) | empty | 0 |
| `basic.web bad-change.ch` | 313 B: default stdout through `Done.`, then mismatch error+context, error history | empty | 1 |
| `basic.web truncated.ch` | 217 B: banner, stars, output line+stars, truncated error+context, index line, error history | empty | 1 |
| `basic.web orphan.ch` | 276 B: banner, stars, two `Where is matching @x` errors, output line+stars, index line, error history | empty | 1 |
| no args | empty | 84 B: usage + Try line | 1 |
| `--help` / `--version` | 576 / 335 B CRLF | empty | 0 |
| missing input | 44 B banner only | kpathsea fatal (e.g. 53 B) | 1 |
| missing OUTFILE dir | empty | perror line + `weave.exe: ` (e.g. 55 B) | 1 |

---

## 11. Limits / not probed

* No stdin use; all runs had stdin DEVNULL. `-` as WEBFILE is a literal name.
* No non-ASCII or CRLF inputs, no `WEBINPUTS`/kpathsea path search for WEAVE
  (lookup described from the shared `kpse_web_format` and TANGLE probes), no
  input lines longer than `buf_size` (1000 in TL), no table-overflow tests.
* No `@f` format-definition fixture beyond the real weave.web run; `@t`/`@=`
  only in `verbatim-tex-strings`; no multi-line module names;
  no macro-arithmetic tests; no tests of module-name errors beyond the
  "Never used" and `@paren` cases.
* `-p` with missing input is source-derived (`\input pwebma` prefix), not a
  capture. `-p` with a change file is not separately fixtured. `-x` with
  `-p` and a change is not fixtured. OUTFILE `-`, explicit OUTFILE `.hidden`,
  trailing dots in WEBFILE, absolute paths, and case variants other than
  `BASIC.WEB` are not fixtured (some name rules are source-derived).
* Self-overwrite (OUTFILE = WEBFILE) was not probed.
* Stdout buffering/terminal vs pipe was not tested beyond all captures being
  pipes with deterministic bytes; no timing/flushing claims beyond source
  `fflush` after stars.
* tex.web is 1.6 MB of output and is recorded only by size/SHA-256 in §8 and
  README; no expected file is stored.
* CLI exact rows and info observations embed TeX Live/kpathsea/argv[0]
  wording; they are reference-build-specific, as with TANGLE.
* Windows path quirks (trailing dot, `/` as separator) are pinned only where
  noted (`trailing-dot-outfile`, `basic-subdir-out`).

---

## 12. Post-probe cross-check against the Rust port

After the fixtures and this report were written, `tools/check_fixtures.py` was
run against the current Rust WEAVE (`target\debug\weave.exe`) as a
cross-check:

* All **48 exact rows** reported a `stdout differs` mismatch and **nothing
  else**: every `.tex` output, exit status, stderr and created-file set
  matched. The stdout sizes were consistently 5 bytes shorter than the
  reference, because the Rust banner is `This is WEAVE, Version 4.5
  (web2rust)` (`web2rust` is 5 bytes shorter than `TeX Live 2026`).
* Replacing only the reference banner
  `This is WEAVE, Version 4.5 (TeX Live 2026)` with
  `This is WEAVE, Version 4.5 (web2rust)` in the expected stdout made all
  **36 non-CLI exact rows** (33 fixtures + 3 real) match byte for byte,
  including stdout/stderr/exit and every output file. The remaining 12 rows
  are the reference-specific `--help`/`--version` captures (507 vs 576 bytes
  and 24 vs 335 bytes from the Rust port's own text).
* The lead reports the Rust port also matches the reference's fatal
  capacity-error shape - stderr `! Sorry, section number capacity exceeded`
  with no newline, a stdout history line, exit 1 and the 12-byte `.tex` -
  and the output-open perror shape. Those capacity cases were not probed by
  this report (no overflow fixture was authored).
