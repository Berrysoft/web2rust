# TANGLE reference behaviour (TeX Live 2026, Windows)

Report for `web2rust` from probing the reference binary and reading its Web2c
sources. All statements below were checked against the binary unless marked as
source-derived or unverified. Golden captures live in
[`tests/fixtures/tangle/`](../tests/fixtures/tangle/README.md).

Reference: `C:\texlive\2026\bin\windows\tangle.exe`
(`TANGLE 4.6 (TeX Live 2026)`, `kpathsea version 6.4.2`), captured 2026-12-16
on Windows (NT 10.0.26340).

Sources consulted (not shipped with the binary):

* Raw Knuth `tangle.web` (130,406 bytes, SHA-256 `60bb22ff...`; same file as
  [`sources/tangle.web`](../sources/tangle.web)). The raw `tangle.p` generated
  from it is 45,685 bytes (`57f47199...`), identical to the golden in
  [`tests/fixtures/tangle/real/tangle-raw/expected/tangle.p`](../tests/fixtures/tangle/real/tangle-raw/expected/tangle.p).
* TeX Live Web2c change file
  [`texk/web2c/tangle.ch`](https://raw.githubusercontent.com/TeX-Live/texlive-source/trunk/texk/web2c/tangle.ch)
  (911 lines, SHA-256 `fe034904be06dfa683e5653b1a4f9527e427b615cf87877ccf6287803e756e91`,
  local copy in the temporary research tree). Its section references
  (`[17.179]`, `[18.182]`, ...) are cited as "TL change".
* `cpascal.h` and `kpathsea/c-fopen.h` for stream modes; kpathsea
  `extend-fname.c`, `rm-suffix.c`, `find-suffix.c`, `basechsuffix.c`,
  `tex-file.c` for filename rules and the `web` file format.
* The fixture runs in `tests/fixtures/tangle/` and the ad-hoc probes behind the
  claims below (raw bytes, scratch directories).

The report prioritises what a Rust Tangle needs to match default runs on
`pooltype.web` and `tangle.web` and the documented options. Section 11 lists
what was not probed.

---

## 1. Command line

### 1.1 Parser

`parse_arguments` (TL change, `[19.188]`) uses
`getopt_long_only (argc, argv, "", long_options, &option_index)`: there is no
short-option string, so every option is a long option and both `-name` and
`--name` work; GNU permutation means options may appear before, between, or
after positional arguments, and `--` ends option parsing. Options are
case-sensitive long names; `-V` is not accepted.

Option table in definition order:

| long name | arg | effect |
| --- | --- | --- |
| `help` | none | print help to stdout, exit 0 immediately |
| `version` | none | print version/licence block to stdout, exit 0 immediately |
| `mixedcase` | none | `force_uppercase := false; force_lowercase := false` (default state) |
| `uppercase` | none | `force_uppercase := true; force_lowercase := false` |
| `lowercase` | none | `force_uppercase := false; force_lowercase := true` |
| `underlines` | none | `allow_underlines := true` (sticky; no option turns it off) |
| `strict` | none | `strict_mode := true` |
| `loose` | none | `strict_mode := false` (default) |
| `length` | required | `len := atoi(optarg)`; if `len <= 0` or `len > 50` then `len := 50`; `unambig_length := len` |

Defaults: `force_uppercase=false`, `force_lowercase=false`,
`allow_underlines=false`, `strict_mode=false`, `unambig_length=32`
(`def_unambig_length`), `max_id_length=50` (TL change `[1.8]`). Last case flag
wins; last of `strict`/`loose` wins. `-underline` is not in the option table:
it is accepted because it is a unique prefix of `underlines` (the help text
uses the shorter spelling). Missing `underlines` cannot be undone.

`-length` accepts `-length=N`, `-length N`, `--length=N`, `--length N`
(getopt); `-length17` and `--length17` are unknown options. Values are
`atoi`-parsed: `0`, negative numbers, non-numeric strings (→ 0), `51`, `100`
all end up as **50**, *not* the default 32. Only the absence of `-length`
leaves 32. (Observed with `length.web`: default conflicts at 32; `-length=0`,
`-length=abc`, `-length=33`, `-length=50` all succeed.)

### 1.2 Help and version

`--help` and `-help` (also `--h`, `-h`, `--he`, `--hel`) print the same 1152-byte
help text to **stdout** with CRLF endings, empty stderr, exit 0. Full bytes:
[`tests/fixtures/tangle/cli/help.stdout`](../tests/fixtures/tangle/cli/help.stdout).
Text (line endings normalized for reading):

```
Usage: tangle [OPTION] WEBFILE[.web] [{CHANGEFILE[.ch]|-} [OUTFILE[.p]]]
  Tangle WEBFILE with CHANGEFILE into a Pascal program.
  Default CHANGEFILE is NUL;
  Pascal output goes to the basename of WEBFILE extended with `.p',
  unless otherwise specified by OUTFILE,
  and a string pool file, if necessary, to the same extended with `.pool';
  in this case, '-' specifies a null CHANGEFILE.

-length=NUMBER the first NUMBER characters of an identifier have to be
                unique (default 32)
-loose         honor the upper/lower/mixedcase and underline options when
                comparing identifiers (default)
-lowercase     make all identifiers lowercase
-mixedcase     retain the case of identifiers unchanged (default)
-strict        when comparing identifiers, remove underlines and
                convert all identifiers to uppercase first
-underline     do not remove underline characters from identifiers
-uppercase     make all identifiers uppercase
-help          display this help and exit
-version       output version information and exit

Email bug reports to tex-k@tug.org (https://lists.tug.org/tex-k).
```

Note the help text does not mention `--`, abbreviations, separate-argument
`-length`, or the canonical spelling `underlines`.

`--version` and `-version` (also `-v`, `--v`, `--ve`, `--ver`, `--vers`) print
339 bytes to stdout, empty stderr, exit 0
([`cli/version.stdout`](../tests/fixtures/tangle/cli/version.stdout)):

```
TANGLE 4.6 (TeX Live 2026)
kpathsea version 6.4.2
There is NO warranty.  Redistribution of this software is
covered by the terms of both the TANGLE copyright and
the Lesser GNU General Public License.
For more information about these matters, see the file
named COPYING and the TANGLE source.
Primary author of TANGLE: D.E. Knuth.
```

`help`/`version` are action options handled inside the getopt loop, so **the
first action option encountered wins and exits 0 immediately**:
`--version --help` prints version; `--help --version` prints help;
`--help --bogus` prints help (the bogus option is never reached);
`--bogus --help` fails on the unknown option. `--help no-such.web` and
`no-such.web --help` both print help and exit 0 without opening the file.
`--help=1` is a getopt error ("doesn't allow an argument"), exit 1.

### 1.3 Positional arguments

After getopt, positional arguments are `argv[optind..]`. `optind + 1 > argc`
(fewer than 1) or `optind + 3 < argc` (more than 3) produces, on **stderr**:

```
tangle: Need one to three file arguments.\r\n
Try `tangle --help' for more information.\r\n
```

stdout empty, exit 1, no files created or truncated. (`tangle` here is
`my_name`, not the full argv[0] path.) One to three positionals mean:

1. `WEBFILE[.web]` (required);
2. `CHANGEFILE[.ch]` or exactly `-` for a null change file (optional);
3. `OUTFILE[.p]` (optional).

`--` ends option processing. After `--`, options are positional. A bare `-` in
the **CHANGEFILE** position is the null-change shortcut; everywhere else it is
an ordinary filename (`tangle -` extends to `-.web` and fails: `web file
`-.web' not found.`). `tangle basic.web -- -` works (null change); `tangle --
-` does not. TANGLE never reads stdin in any case: stdin was closed/DEVNULL
in captures, and junk fed on stdin with `-` or with an ordinary change file was
ignored.

### 1.4 Option errors and diagnostics

getopt messages go to **stderr**, prefixed with the full `argv[0]` path as
invoked, followed by `Try `tangle --help' for more information.`; stdout
empty, exit 1, no files created. Observed shapes (with the reference invoked
as `C:\texlive\2026\bin\windows\tangle.exe`):

```
C:\texlive\2026\bin\windows\tangle.exe: unrecognized option `--bogus'
C:\texlive\2026\bin\windows\tangle.exe: unrecognized option `-bogus'
C:\texlive\2026\bin\windows\tangle.exe: unrecognized option `-V'
C:\texlive\2026\bin\windows\tangle.exe: unrecognized option `-length17'
C:\texlive\2026\bin\windows\tangle.exe: option `-u' is ambiguous
C:\texlive\2026\bin\windows\tangle.exe: option `--l' is ambiguous
C:\texlive\2026\bin\windows\tangle.exe: option `--lo' is ambiguous
C:\texlive\2026\bin\windows\tangle.exe: option `-length' requires an argument
C:\texlive\2026\bin\windows\tangle.exe: option `--help' doesn't allow an argument
```

(Each is followed by `\r\nTry `tangle --help' for more information.\r\n`.)
Observed abbreviations that work: `--h`/`-h`, `--hel`/`-hel` (help),
`--v`/`-v`, `--ver`/`--vers` (version), `--low`/`--lowe` (lowercase),
`--m`/`--mi` (mixedcase), `--s`/`--st` (strict), `--under`/`--underl`/
`--underline`/`--underlines` (underlines), `--upp`/`--uppercase` (uppercase).
Ambiguities: `-u` (underlines/uppercase), `--l`/`--lo` (loose/lowercase/length).
The exact abbreviation set follows GNU `getopt_long_only`; a Rust port need not
reproduce every abbreviation unless CLI byte-compatibility is a goal.

Ordering interactions verified:

* `--help --bogus` → help, exit 0; `--bogus --help` → getopt error, exit 1.
* Options after positionals are still parsed: `idents.web -underline` works;
  `basic.web - out --bogus` fails on `--bogus` and creates nothing;
  `basic.web - out -uppercase` works.
* `nofile.web --version` prints version, exit 0 (options are processed before
  any file is opened); likewise `--help` after a nonexistent file.

---

## 2. File names and lookup

### 2.1 Primitives (kpathsea)

From kpathsea `find-suffix.c`, `extend-fname.c`, `rm-suffix.c`,
`basechsuffix.c`:

* `find_suffix(name)` — if the last path component contains a dot, the suffix
  starts after its **last** dot; dots in directory components are ignored.
  `.hidden` has suffix `hidden`; `out.` has the empty suffix (so it "has a
  suffix"); `foo` has none; `/a.b/foo` has none.
* `extend_filename(name, ext)` — if `find_suffix(name)` is NULL return
  `name + "." + ext`; otherwise return `name` unchanged. It does **not** check
  whether the file exists and does not strip existing suffixes.
* `remove_suffix(name)` — remove from the last dot of the last component to the
  end (the dot itself is removed); return unchanged if there is no suffix.
* `basename_change_suffix(name, old, new)` — take the basename (drop directory
  components), remove trailing `old` **case-insensitively** if present, then
  append `new`.

### 2.2 Input names and kpathsea `web` lookup

`web_name := extend_filename(argv[optind], "web")`.
`chg_name := extend_filename(argv[optind+1], "ch")` unless the argument is
exactly `-` (then no change file is opened, equivalent to an empty change
file).

Both the WEB and the change file are then opened with
`kpse_open_file(name, kpse_web_format)`. That format is `web`, environment
variable **`WEBINPUTS`** (not `TEXINPUTS`), suffixes `.web` (standard) and
`.ch` (alternate). In this TeX Live installation `try_std_extension_first = t`,
so the kpathsea search order for a name after `extend_filename` is:

* if the name already ends (case-insensitively) in `.web` or `.ch`: try only
  the name itself (as-is) through the `WEBINPUTS` path (cwd `.` first);
* otherwise: try `<name>.web` first, then `<name>` itself, through the
  `WEBINPUTS` path.

Consequences verified with files in the cwd:

| arguments/files | opened | notes |
| --- | --- | --- |
| `tangle tiny` (`tiny.web` exists) | `tiny.web` | extend appended `.web`. A plain file named `tiny` is ignored. |
| `tangle tiny.web` | `tiny.web` | as-is; `tiny.web.web` is never tried. |
| `tangle Tiny.WEB` | `Tiny.WEB` | output names are `Tiny.p`/`Tiny.pool` (`.web` is matched case-insensitively for output naming). |
| `tangle dotted.name` with only `dotted.name` | `dotted.name` | extend leaves it; kpathsea tries `dotted.name.web` first (absent), then `dotted.name`. |
| `tangle dotted.name` with both files | `dotted.name.web` | suffix-first wins (try_std_extension_first). |
| `tangle foo.bar` with only `foo.bar.web` | `foo.bar.web` | same suffix-first rule. |
| CHANGEFILE `ch.name` with only `ch.name.ch` present | *fatal* `web file `ch.name' not found.` | change lookup uses the `web` format too: it tries `ch.name.web`, then `ch.name`; it never appends `.ch` after a dot. |
| CHANGEFILE `bar` with only `bar.ch` present (plus a decoy `bar.ch.web`) | `bar.ch` | extend appended `.ch`; ends in alternate suffix `.ch`, so searched as-is only. A `bar.ch.web` file is ignored. |
| `WEBINPUTS=C:\dir;` with only `C:\dir\searched.web` and `C:\dir\searched.ch` | both found | the `;` keeps the default path; outputs still `searched.p`/`searched.pool` in cwd. `TEXINPUTS` had no effect. |

Missing WEBFILE or CHANGEFILE produces a kpathsea fatal on **stderr**, stdout
empty, exit 1:

```
tangle.exe: fatal: web file `missing.web' not found.\r\n
tangle.exe: fatal: web file `no-such.ch' not found.\r\n
```

(The change file message also says "web file".) `argv[0]`'s basename here is
`tangle.exe`; a port must not treat this wording as portable. `WEBINPUTS`
searching is an optional nicety for a Rust port; direct local lookup matches
all fixture and real-source runs.

### 2.3 Default output names

When no OUTFILE is given:

```
pascal_name := basename_change_suffix(web_name, ".web", ".p")
pool_name   := basename_change_suffix(web_name, ".web", ".pool")
```

So outputs always go to the **current directory**, using the basename of the
given WEBFILE argument (not the kpathsea-resolved path). The `.web` suffix is
removed case-insensitively; if the basename does not end in `.web`, `.p` /
`.pool` is simply appended. Directory paths, absolute paths, and `..` are
discarded from the output names.

| WEBFILE argument | file opened | default `.p` | default `.pool` |
| --- | --- | --- | --- |
| `tiny` | `tiny.web` | `tiny.p` | `tiny.pool` |
| `tiny.web` | `tiny.web` | `tiny.p` | `tiny.pool` |
| `Tiny.WEB` | `Tiny.WEB` | `Tiny.p` | `Tiny.pool` |
| `sub/tiny.web` or `sub\tiny.web` | `sub/tiny.web` | `tiny.p` | `tiny.pool` |
| absolute `...\tangle-tiny.web` | that path | `tangle-tiny.p` | `tangle-tiny.pool` |
| `dotted.name` | `dotted.name.web` if present, else `dotted.name` | `dotted.name.p` | `dotted.name.pool` |
| `tiny.` | `tiny.` (as-is; empty suffix) | `tiny..p` | `tiny..pool` |
| `.hidden` | `.hidden` (as-is) | `.hidden.p` | `.hidden.pool` |
| `foo` with only a plain file `foo` | fails: `foo.web` not found | (empty `foo.p` created) | not created |

### 2.4 Explicit OUTFILE

With an OUTFILE argument (3rd positional):

```
pascal_name := extend_filename(OUTFILE, "p")
pool_name   := extend_filename(remove_suffix(pascal_name), "pool")
```

Directory components are allowed and must already exist. `extend_filename`
decides by the last component's last dot; `remove_suffix` removes the last
suffix; `extend_filename(..., "pool")` only adds `.pool` if what remains has no
dot in its last component. Observed results (all with an existing cwd):

| OUTFILE | Pascal file | pool file | notes |
| --- | --- | --- | --- |
| `out` | `out.p` | `out.pool` | |
| `out.p` | `out.p` | `out.pool` | |
| `out.P` | `out.P` | `out.pool` | suffix check in `extend_filename` is just "has any dot"; no case folding here |
| `out.xyz` | `out.xyz` | `out.pool` | `.p` suffix not appended; pool strips `.xyz` and adds `.pool` |
| `out.foo.bar` | `out.foo.bar` | `out.foo` | after removing `.bar`, `out.foo` still has a dot, so no `.pool` is appended |
| `out.p.pool` | `out.p.pool` | `out.p` | same reason |
| `sub/out` (dir exists) | `sub/out.p` | `sub/out.pool` | |
| `dir.with.dot/out` | `dir.with.dot/out.p` | `dir.with.dot/out.pool` | dot in directory ignored by `find_suffix` |
| `out.` | `out` on disk | `out.pool` | `extend` leaves `out.`; Win32 drops the trailing dot on open |
| `out..` | `out` on disk | `out` on disk | both names normalize to `out`; two handles to one file → interleaved/mixed 111-byte result |
| `out.pool` | `out.pool` | `out.pool` | same path for both streams → mixed result |
| `.hidden` | `.hidden` | `.pool` | `remove_suffix(".hidden") == ""`, then `extend_filename("", "pool") == ".pool"` |
| `""` (empty arg) | `.p` | `.pool` | |
| `.` | open fails | — | stderr `.: Permission denied\r\ntangle.exe: `, stdout empty, exit 1 |
| `sub/out` (dir missing) | open fails | — | stderr `sub/out.p: No such file or directory\r\ntangle.exe: ` (no final newline), stdout empty, exit 1, nothing created |
| `out` with existing `out.p`/`out.pool` | overwritten | overwritten | truncation, no prompt |

The pool-collision and trailing-dot cases are reference quirks (the first two
rely on Win32 path normalization). A Rust port should implement the name
computation; reproducing the accidental double-write of one file is optional
and probably undesirable. `tests/fixtures/tangle/cases/` pins the ordinary
cases (`out`, `out.p`, `out.xyz`, `out/custom.p`, directory handling).

---

## 3. Output files and lifecycle

Order observed (and matching the code): parse arguments and compute names →
`initialize` opens the Pascal output with `rewrite(Pascal_file, pascal_name)`
(create/truncate) **before** any input is opened → open WEB via kpathsea →
open change via kpathsea → pre-read the first change entry → print the banner →
scan → write Pascal output → write pool → print history → exit. Consequences:

* Missing WEBFILE / CHANGEFILE: a `.p` file is still created (empty), and an
  existing `.p` is truncated to 0 bytes; stdout is empty; fatal on stderr;
  existing `.pool` untouched; exit 1. Verified in `observations/missing-web-file`
  and `observations/missing-change-file`.
* Failure to open OUTFILE happens before the banner: stdout empty, only the
  stderr `perror` line(s), exit 1. Nothing is created.
* Existing `.p` and `.pool` are overwritten via truncation, no prompt/backup.
* The pool is opened lazily the first time a **multi-character** string is
  added (`if string_ptr = 256 then rewritebin(pool, pool_name)`), so if the
  program produces no pool entries the pool file is never created and any
  pre-existing pool file is left untouched. Verified: `idents-existing-pool`
  keeps a stale `idents.pool`; `prose-warning` and the no-change `pooltype`
  runs create no `.pool`.
* If a multi-character string is encountered, the pool is truncated and
  written even if the run later ends with errors (e.g. `bad-syntax` writes its
  pool); the checksum line is written only at the end, so a fatal error
  mid-run may leave a partial pool without checksum.
* Pascal output is still fully generated after Phase-I errors (conflicts,
  malformed definitions, change mismatches); `bad-syntax`, `idents-*`,
  `change-*` show `.p` files written with exit 1.
* Self-overwrite: `tangle x.web - x.web` opens/truncates `x.web` before reading
  it; TANGLE then sees an empty WEB file, prints `! No output was specified.`,
  exits 0, and the original input is gone. (No fixture; don't rely on it.)
* `-` as change file opens no change file, so it is equivalent to omitting the
  argument; stdout and outputs are byte-identical (verified for basic and for
  both real sources).

### 3.1 Pascal output (`.p`)

* Plain text with **LF-only** line endings, even on Windows. `rewrite` maps to
  `FOPEN_W_MODE`, which is `"wb"` in `kpathsea/c-fopen.h`, so the CRT does no
  newline translation for `.p`/`.pool`. (`stdout`/`stderr` are text streams and
  get CRLF; see §4.)
* Output is the expanded Pascal source with module markers `{N:}` at the start
  of a numbered module's text and `{:N}` at its end (e.g. `basic.p` starts
  `{2:}program basic(output);...{:2}` because the `@p` text is in module 2).
  Unnamed modules have no marker. Comment/`@` control text from WEB is not
  copied.
* Lines are wrapped to at most **72** characters (`line_length=72`,
  `out_buf_size=144`, unchanged from Knuth). `tangle.p` has max line length 72.
  TANGLE inserts/removes spaces according to its token-spacing rules (e.g.
  `(x+x)` becomes `writeln((x+x));`, keywords and operators may merge with
  punctuation: `end.{:2}`, `([987])`, `writeln(256);`). Replicating the
  generated text byte-for-byte therefore means replicating TANGLE's
  `send_the_output`/`flush_buffer` spacing and line-breaking algorithm, not
  pretty-printing Pascal.
* `pooltype-with-change` has 52 LF lines (3167 bytes) and no progress dots;
  `tangle-raw` has 801 LF lines (45,685 bytes).
* Output is deterministic for a given input, options, and change file. The
  output does not depend on cwd/path spelling or on stdout being a terminal
  (checked from scratch directories; captured stdout is piped).

### 3.2 String pool (`.pool`)

* LF-only text, no trailing CR. Every entry is two decimal digits of length
  (`00`–`99`), then the raw string bytes, then LF. The file ends with `*`, a
  9-digit zero-padded checksum, LF. Example `basic-default`'s pool (60 bytes):

  ```
  13Hello, world!\n
  03a"b\n
  08@literal\n
  13second string\n
  *233419694\n
  ```

* Strings are numbered from 256 in order of first appearance during scanning.
  A single-character string never gets a pool entry: it is inlined in `.p` as
  its byte value (`"x"` → `120`, `"a"` → `97`). Empty string `""` gets entry
  `00\n` and is referenced as 256. Repeated identical literals are deduplicated
  (one entry, one number; verified by a probe with three `"dup"` literals).
* Definitions count even if unused: a `@d greeting == "..."` macro adds its
  literal to the pool even when the macro is never expanded (visible in
  `macros-with-change`: the old greeting stays as 256, the inserted change
  string is 257, and `.p` uses 257). Inserted change-file text is scanned at
  the insertion point and its strings appear in numbering order.
* A string literal is a numeric macro internally: its value is its string
  number (or character code for a single-char string). Arithmetic in a
  parametric macro can therefore fold strings into numbers; e.g. with
  `@d twice(#)==(#+#)`, `twice("hi")` produced `(512)` and still added `"hi"`
  as string 256. (Probe; not in fixtures.)
* Checksum algorithm (source `@<Define and output a new string...@>`):
  `c = 271828`; for each multi-character string in pool order:
  `c = c + c + len; while c > P: c -= P`; for each content byte (the
  un-doubled bytes written to the pool): `c = c + c + byte; while c > P:
  c -= P`, where `P = 0o3777777667 = 536870839 = 2^29 - 73`. Finally print
  `c` as 9 decimal digits. Verified: for `basic-default` it yields 233419694;
  for `tangle-tiny`'s five strings 029682059. (The loop uses `> P`, not
  `>= P`; mathematically the same for a modulus prime except exact multiples.)
* `@d` preprocessed strings longer than 99 bytes trigger
  `! Preprocessed string is too long`; not probed/fixtured.
* **No `.pool` exists for `pooltype.web` or raw `tangle.web`** (neither uses
  multi-character literals): the reference creates only `.p` for both real
  runs. The `.pool` golden set therefore consists of `basic-*`, `macros-*`,
  and `bad-syntax` expected files; the real goldens intentionally have no pool
  file.

---

## 4. stdout / stderr formatting and exit status

### 4.1 Streams and line endings

* The terminal output (`term_out`) is **stdout** in this build (TL change
  `[3.20]`), and **TANGLE's own messages, including `! ...` errors and the
  final history line, are written to stdout**. stderr is empty for all normal
  runs, successful or erroneous (including the `idents-*` conflicts and the
  change-file errors).
* stdout and stderr are C text-mode streams → every `\n` becomes `\r\n` on
  Windows. All captures confirm CRLF-only output.
* `.p` and `.pool` are opened `"wb"` → LF-only (see §3). Inputs in the fixtures
  are LF-only ASCII.
* stderr is used only for: getopt option errors, the positional-count usage
  message (`tangle: Need one to three file arguments.` + Try line), kpathsea
  fatal "web file ... not found", and raw `fopen` failures (`perror` output
  followed by `tangle.exe: ` with no newline — the reference's uncaught open
  error path).

### 4.2 Successful run skeleton (stdout)

Example `basic-default` (148 bytes, CRLF shown as `<CRLF>`):

```
This is TANGLE, Version 4.6 (TeX Live 2026)<CRLF>
*1*2<CRLF>
Writing the output file<CRLF>
Done.<CRLF>
4 strings written to string pool file.<CRLF>
(No errors were found.)<CRLF>
```

* Banner: `This is TANGLE, Version 4.6 (TeX Live 2026)` — original banner plus
  TL `version_string`; printed once at start of main, after the input files
  were opened and change pre-read.
* `*N` markers: each `@*` (starred module) prints `*` followed by
  `module_count + 1`, without a newline, as soon as it is scanned in Phase I.
  `@ ` (unnamed module) increments the module counter but prints no star. In
  `basic.web` the two `@*` modules yield `*1*2`; `tangle.web` yields
  `*1*11*19*29*37*50*65*70*77*94*112*123*143*156*163*171*179*182*188*189`;
  `pooltype.web` yields `*1*4*12*21*22`. A newline is printed by the next
  `print_nl` (`Writing the output file`, an error, or the final history when
  there is no output).
* `Writing the output file` is printed (with leading newline) when the output
  pass starts. `flush_buffer` writes a line, increments the `line` counter
  (initialized to 1), and prints a `.` when that counter is a multiple of 100;
  when it is a multiple of 500, it prints the counter value immediately after
  the dot. So the first dot appears **after output line 99** (counter becomes
  100), and `500` appears after line 499 — not after line 500. Verified with a
  synthetic 98-line output (no dot), 99-line output (one dot), and 100-line
  output (one dot). `tangle-raw` has 801 lines, so its stdout contains
  `Writing the output file.....500...` (dots when the counter reaches
  100, 200, 300, 400, 500, 600, 700, 800: 5 dots, then `500`, then 3 dots; 8
  dots total). `pooltype` has 52/53 lines → no dots. Then `Done.` on its own
  line.
* If any strings were pooled: `N strings written to string pool file.` on its
  own line (e.g. `4 strings...`, `1 strings...` — no singular handling).
* History line: `(No errors were found.)` for history spotless. Harmless
  messages use `(Did you see the warning message above?)` and still exit **0**
  (e.g. `prose-warning`: `! No output was specified.` then that line, `.p` empty,
  no pool). Errors use `(Pardon me, but I think I spotted something wrong.)`
  and exit **1**; fatal use `(That was a fatal error, my friend.)`. Exit code is
  `0` iff history is spotless or harmless, `1` for error or fatal (TL change
  `[18.182]`; the fatal paths that exit directly via kpathsea/`exit(1)` never
  reach the history print).
* No `Done.`/`Memory usage statistics` appear on fatal pre-scan failures:
  missing files produce empty stdout.

### 4.3 Error reporting format

All TANGLE-level diagnostics are on stdout, interleaved with normal progress
output. Examples from fixtures:

**Phase I (input-buffer error)** — `! message. (l.N)` where `N` is the current
WEB line (or `(change file l.N)` for a line from the change file), followed by
two context lines: what has been read so far on the line, then spaces for that
prefix followed by the remaining characters and a trailing space. From
`bad-syntax`:

```
This is TANGLE, Version 4.6 (TeX Live 2026)<CRLF>
*1<CRLF>
! Definition flushed since it starts badly. (l.3)<CRLF>
@d bad_macro 3<CRLF>
               <CRLF>
! String constant didn't end. (l.7)<CRLF>
  writeln("unterminated);<CRLF>
                          <CRLF>
Writing the output file<CRLF>
Done.<CRLF>
1 strings written to string pool file.<CRLF>
(Pardon me, but I think I spotted something wrong.)<CRLF>
```

Context details from `error` (source): tabs are printed as spaces; the first
context line is the prefix already consumed; the second is spaces for the
prefix plus the rest of the buffer plus one separating blank; `print_nl` adds
CRLF. Multi-line errors each start with `print_nl`, so they appear at the start
of a line.

Other observed Phase-I messages:

* `! Identifier conflict with <raw stored identifier>. (l.N)` — emitted when a
  new identifier's normalized prefix collides with an earlier one; the name
  shown is the earlier identifier as stored (raw case/underscores). Two such
  errors per conflict in `idents-lowercase` (`my_var`, then `FOO`), line 6.
* `! This identifier was defined before. (l.N)` — macro redefinition.
* `! Definition flushed since it starts badly. (l.N)` /
  `! Definition flushed, must start with identifier of length > 1. (l.N)` —
  malformed `@d` (note: a one-character macro name such as `@d x==1` is
  rejected by this TANGLE; macro names must be longer than one character).
* `! String constant didn't end. (l.N)`.
* `! Change file ended before @y. (change file l.N)`,
  `! Change file ended after @x`, `! Change file ended without @z`,
  `! Change file entry did not match. (change file l.N)`,
  `! Where is the matching @x?` / `@y` / `@z`.
  Change-file mismatch is detected at end of input (the leftover old-text
  entry is shown with its change-file line number); the `.p`/`.pool` are
  produced from whatever changes did apply. `change-mismatch` shows
  `(change file l.2)`; `change-truncated` shows
  `(change file l.3)` and still writes output with the partially applied
  change.
* `! No output was specified.` — harmless (no `(l.N)`, no context), no output
  pass, exit 0.

**Phase II (output-buffer error)** — `error` prints `. (l.N)` where `N` is the
current output line number, then the partial output buffer and `... ` (no
two-line source context). Examples from probes: `! Not present:
<No such section>. (l.1)` (undefined `@<name@>`), `! No parameter given for
foo. (l.1)` (parametric macro called without the delimiter or with empty args),
`! Constant too big. (l.1)`. The `orphan-y-change` stdout even shows Phase-II
format errors **before the banner**, because the change pre-read happens before
`phase_one` is set: it begins with CRLF, two `! Where is the matching @x?.`
messages each followed by `... `, then the banner continues on the same line
(`... This is TANGLE...`). Do not over-fit this corner; it is captured as an
info observation only.

**Order:** errors are printed as encountered. Phase-I errors appear before
`Writing the output file`; Phase-II errors appear after it and before `Done.`.
Output is not aborted by ordinary errors: both a `.p` (possibly malformed) and
the pool (if strings were seen) are written, and the exit code is 1. Fatal
errors (missing input, output-open failure, capacity overflow) stop early.

### 4.4 Exit codes

| situation | exit |
| --- | --- |
| success, spotless | 0 |
| harmless message only (`No output was specified`; `Section name too long`; `...` trace) | 0 |
| any error_message (`! Identifier conflict`, syntax errors, change mismatch/truncation, illegal option values that call `error`) | 1 |
| fatal_message / kpathsea fatal / output open failure | 1 |
| getopt error, missing/too many positionals, help/version | 1 / 1 / 0 |

The `.exit` files in the fixtures hold `0` or `1` with no newline.

---

## 5. Identifier and option semantics

TANGLE has no Pascal parser: every alphabetic word—including `program`,
`begin`, `end`, `integer`, `and`, …—is an identifier processed by the same
hashing/conflict rules. Relevant state after argument parsing:

* `force_uppercase`, `force_lowercase` (both default false): applied when
  **emitting** identifiers, and to comparisons when not strict.
* `allow_underlines` (default false): if false, underlines are dropped from
  output and ignored for comparisons; if true, they are kept in output; in
  loose mode they are also part of the comparison.
* `strict_mode` (default false): when true, comparisons always drop underlines
  and uppercase letters, regardless of case flags/underline flag; output
  conversion still uses `force_uppercase`/`force_lowercase`/`allow_underlines`
  (so `-strict` alone leaves output in mixedcase like default; `-strict
  -underline` keeps underlines in output while comparing without them).
* `unambig_length` (default 32, runtime `-length`): number of normalized
  characters used for the prefix ("chop") collision check, and the key for
  output conflict detection.
* `max_id_length=50`: identifiers are chopped to at most 50 output characters
  in `.p` (after case conversion/underline removal).

Output transformation of an identifier in `.p` (source `@<Cases related to
identifiers@>` after TL changes): take stored name bytes; uppercase letters if
`force_uppercase`, lowercase if `force_lowercase`; drop `_` unless
`allow_underlines`; stop after 50 kept characters; send. Single-letter
identifiers are transformed the same way. `length.web` shows the 52-character
identifier becoming
`thisidentifierisfarlongerthanfiftycharacterstotalx` (50 characters) in `.p`
under all case settings.

Prefix conflict check: normalized characters are formed from the raw name:
remove `_` unless (`allow_underlines` and not strict); then uppercase if strict
or force_uppercase, else lowercase if not strict and force_lowercase, else
keep case. Two normal identifiers conflict if their normalized prefixes agree
for `unambig_length` characters, or one ends within that prefix and the other
continues. The first one seen is reported in `! Identifier conflict with
<raw>`. Conflicts are errors (exit 1) but output continues; both names are
still emitted with their own case transformations. Important consequence:
`-lowercase`/`-uppercase`/`-strict` can cause conflicts between words that
differ only in case or underscores in the source, including Pascal keywords
(e.g. a probe with `BEGIN`/`begin` produced `! Identifier conflict with
begin.` under `-lowercase`/`-uppercase`). The real sources are consistent
enough that `-lowercase`, `-uppercase`, `-strict`, `-underline`, and
`-length=50` all succeed on `pooltype.web + changes/pooltype.ch` and raw
`tangle.web`.

Observed fixture results (`idents.web` has `my_var`, `My_Var`, `FOO`, `foo`):

| flags | comparison | output | conflicts |
| --- | --- | --- | --- |
| none (or `-mixedcase -loose`) | case-sensitive, underscores ignored | mixed case, no `_` | none; exit 0 |
| `-lowercase` | lowercase, underscores ignored | lowercase, no `_` | `my_var` (`My_Var`), `FOO` (`foo`); exit 1 |
| `-uppercase` | uppercase, underscores ignored | uppercase, no `_` | same two; exit 1 |
| `-strict` | uppercase, underscores removed | mixed case, no `_` | same two; exit 1 |
| `-underline` (or `-underlines`) | case-sensitive, underscores kept | underscores kept | none; exit 0 |
| `-underline -lowercase` | lowercase, underscores kept | lowercase, `_` kept | `my_var`/`My_Var` collide as `my_var`; `FOO`/`foo` as `foo`; exit 1 |

`-loose` is just the default comparison mode; `-strict` does not uppercase
output. With `-underline`, output gets larger when source identifiers contain
underscores (`pooltype.p` 3167 → 3185 bytes; `tangle.p` 45,685 → 47,534 bytes).
For the real sources, `-lowercase`/`-uppercase` keep the same size and stdout
(117/184 bytes) but change the `.p` hash; `-strict` and `-length=50` produce the
same `.p` bytes as defaults, and all of these exit 0.

Operator/word quirks: `and`, `or`, `not`, `in` are recognized from lowercase
source (TL change `[11.114]` emits them lowercase unless force-uppercase);
`DIV`/`div`/`MOD`/`mod` are explicitly accepted; other keywords are ordinary
identifiers and follow the case flags. A probe with lowercase source produced
lowercase operators under default/`-lowercase` and uppercase under
`-uppercase`; output spacing around operators is part of TANGLE's formatter.

---

## 6. Changes files (observed)

TANGLE 4.6 uses the line-matching change-file format, not section-name
matching: `@x` begins a deletion/old-text block, `@y` switches to inserted
text, `@z` ends the entry. While looking for the next `@x`, lines not starting
with `@` are skipped as comments; lines starting with `@y`/`@z` there produce
`! Where is the matching @x?`. Old-text lines are matched against the merged
WEB lines (trailing blanks are not significant; blank lines in old text are
handled by the merge logic). `@x` may be followed by ignored text on the same
line (e.g. `@x @<section@>` does **not** select a section; it matched by the
following old-text line in the probe). The fixtures use `@x`/`@y`/`@z` with
old lines copied exactly from the WEB source; a leading non-`@` comment line in
`macros.ch` is accepted.

* Valid change: `macros-with-change` proves inserted strings get new pool
  numbers (257 for the inserted greeting; old 256 remains) and replaced
  numeric text folds (`big+2` → 1234567892). Multiple hunks in one file work.
* Unmatched/truncated changes: see `change-mismatch`, `change-truncated`,
  `orphan-y-change`, and the info observation `missing-change-file`.
* Empty or comment-only change files are accepted and equivalent to no change
  (verified with a comment-only file; `-` is the explicit shortcut).
* Change file with extension: `macros.web macros` finds `macros.ch`; a name
  containing a dot is not given `.ch` by `extend_filename` (see §2.2).

---

## 7. TeX Live–specific extensions and constants (relative to Knuth's 4.6)

From `tangle.ch` plus probes:

* **Parametric2 macros**: `@d name[#]==replacement` defines a parametric macro
  whose argument is delimited by `[` … `]` and invoked as `name[...]`.
  `macros.web` uses `@d bracket[#]==[#]` and `bracket[987]` → `[987]`.
  Calling it with parentheses (`bracket(5)`) or empty brackets gives a Phase-II
  `! No parameter given for name.` error; bracket nesting is balanced in the
  argument scanner. Standard parametric macros still use `name(...)` and `#`.
* **Larger numeric macros**: numeric values are offset by `10000000000`
  instead of `100000`; numeric macro definitions accept +/− of constants and
  already-defined numeric macros; 10-digit values such as `1234567890` work,
  and `big+1` folds to `1234567891`. Decimal literal scanning errors
  `! Constant too big` when the accumulated prefix is `>= 214748364` before
  consuming another digit: `2147483647` errors (leaving prefix `214748364` in
  output), while `1234567890` is accepted. Hex/octal limits were also raised.
* **Identifier/table limits**: `buf_size` 100→1000, `max_bytes` 45000→65535,
  `max_toks` 65000→65535, `max_names` 4000→10239, `max_texts` 2000→10239,
  `hash_size` 353→8501, `stack_size` 50→100, `max_id_length` 12→50,
  `unambig_length` 7→variable default 32 (`def_unambig_length`). Unchanged:
  `line_length=72`, `out_buf_size=144`, `longest_name=400`. `@d` names of
  length 1 are rejected.
* **Options**: `-length`, `-mixedcase`, `-uppercase`, `-lowercase`,
  `-underlines`/`-underline`, `-strict`, `-loose`, plus GNU `--help`/`--version`
  text, all mappable to Pascal names for C. The `-h`/`-v`/abbreviation behavior
  comes from `getopt_long_only`.
* **Delayed pool open**: pool file is opened only on the first multi-character
  string, avoiding empty `.pool` files; stale pool files are not removed.
* **`-` change shortcut**, GNU-style option permutation, `--` handling, and
  the `Try \`tangle --help'` diagnostics come from the TL change file.
* **Character set**: TL `[2.17]` makes `xchr` identity for bytes `1..31`
  (`@'37`) and `0200..0377` instead of mapping them to blanks. Not probed.
* **Case-independent operator emission**: `and/or/not/in` lowercase output
  when force-lowercase; `DIV/div/MOD/mod` acceptance.
* **Error text/streams/exit codes**: TL changes write the banner with
  `version_string`, route TANGLE messages to stdout, and make exit status
  depend on `history` (0 for spotless/harmless, 1 otherwise). kpathsea fatal
  wording and `tangle.exe:` prefixes are installation-specific.
* **Larger numerics** and **parametric2** are exercised (alongside standard
  macros) in `macros.web`; the rest of that file and all other hand-written
  webs are standard WEB 4.6 constructs.

---

## 8. Real-world goldens

| run | inputs | outputs | exit | stdout |
| --- | --- | --- | --- | --- |
| `pooltype-with-change` | `sources/pooltype.web` + `changes/pooltype.ch` | `pooltype.p`: 3167 bytes, sha256 `7300e65e248b4d8ed2235c923c418761d97f2aa55804cf0188ecd303497ff73b` (= `build/pooltype.p`), 52 LF lines; **no `.pool`** | 0 | 117 bytes, sha256 `8c67088ba118e75f27864943200f786f88336189786c60a0e68736f8476a3217` |
| `pooltype-nochange` | `sources/pooltype.web` only | `pooltype.p`: 3277 bytes, sha256 `9aa976c521225483f4deb91ac4e538ea3d46523ad4bc6477119750830d19b2d9`, 53 LF lines; **no `.pool`** | 0 | same 117 bytes as above |
| `tangle-raw` | `sources/tangle.web` only | `tangle.p`: 45685 bytes, sha256 `57f47199768e54edcdd545fb02c1a77b027b43932c066ec3dcf8959fd5c2aceb`, 801 LF lines; **no `.pool`** | 0 | 184 bytes, sha256 `708c9179a97fd29695932d4aaa35eda9ee54c80378a768974b4b260aa72426e2` |

Verified:

* `pooltype-with-change`'s `.p` is byte-for-byte equal to
  [`build/pooltype.p`](../build/pooltype.p) (same sha256 `7300e65e...`).
* `tangle-raw`'s `.p` is byte-for-byte equal to the raw `tangle.p` produced
  earlier in `C:\Users\Straw\AppData\Local\Temp\tangle-raw-aba679\tangle.p`
  (sha256 `57f47199...`), generated from raw `tangle.web` (sha256
  `60bb22ff...`, equal to `sources/tangle.web`). Confirm: **45,685 bytes**.
* Input hashes: `sources/pooltype.web` 16024 bytes sha256
  `8b4fb22c6c06e321548929c527f5892998bfe10a718f10527dadbd09ca280454`;
  `changes/pooltype.ch` 1106 bytes sha256
  `72a7fe511f46d4ba6c20d9219ed66f0c384fc0e45fdbf3aa5fd9fd8d5d6e9107`.
* Both pooltype runs print the same stdout (117 bytes):
  `This is TANGLE, Version 4.6 (TeX Live 2026)\r\n*1*4*12*21*22\r\nWriting the
  output file\r\nDone.\r\n(No errors were found.)\r\n`. The change file only
  alters the Pascal text (3277 → 3167 bytes; `fail(...)` instead of `goto
  9999` in the project change file).
* No real-world run creates a `.pool`; the only output file is the `.p`.
* `tangle-raw` stdout has the star list and 8 progress dots with the counter
  printed as `500` after output line 499 (`.....500...`), as shown in §4.2.
* Running either real web with `-` as the change argument is byte-identical to
  omitting it (stdout, `.p`, absence of `.pool`).
* With the real sources, `-lowercase`, `-uppercase`, `-strict`, `-underline`,
  and `-length=50` all exit 0 and keep stdout sizes (117/184); `.p` differs for
  `-lowercase` (3167 / 45685 bytes), `-uppercase` (same sizes), and `-underline`
  (3185 / 47534 bytes); `-strict` and `-length=50` equal the default bytes.
  These variants are not golden files here; only the default runs are.

---

## 9. Recommendations for a Rust Tangle / tests

1. **Byte-oriented end to end.** Read inputs as bytes, not UTF-8 text. Emit
   `.p`/`.pool` with LF only, regardless of host OS (the reference opens them
   `"wb"`). Emit stdout/stderr with CRLF on Windows or compare after an explicit
   documented newline policy; the fixture captures are raw CRLF. Keep `stdout`
   and `stderr` separate; all TANGLE diagnostics go to stdout.
2. **Get the default real runs exact first.** The highest-value tests are
   `pooltype-with-change` → `build/pooltype.p` (hash `7300e65e...`), then
   `tangle-raw` → `tangle.p` (45,685 bytes, hash `57f47199...`) plus the
   184-byte stdout with star markers and progress dots. These require the full
   output formatter (72-column breaks, spacing rules, module markers, `@*`
   stars, dot cadence) and both macro kinds used in `tangle.web`.
3. **Model the two phases and the string-pool numbering.** Phase I scans and
   compresses (macro definitions, module text, string interning, change-file
   interleaving); Phase II expands and formats. Strings are numbered at first
   scan, including unused macro definitions and change-inserted text; single
   characters are inlined; the checksum is part of the pool. `basic`/`macros`
   fixtures pin numbering, dedup, empty string, and checksum.
4. **Implement identifiers as TANGLE does, not as a Pascal lexer.** Every word
   is an identifier; conflict checking uses normalized prefixes of
   `unambig_length` (default 32) and `max_id_length=50` chops output. Case and
   underline flags affect comparisons and output in the non-obvious ways in §5.
   In particular: `-strict` does not change output case; `-underline` is sticky
   and keeps underscores in output; `-length=0/abc/51` clamp to 50; default
   `-length` is 32.
5. **CLI minimum and extras.** Required for common use: both single/double
   dashes, GNU permutation, `--`, positional count 1–3 with the exact usage
   diagnostic (stderr, exit 1), `-` only as CHANGEFILE, `-length` with `=` or
   separate arg, case/underline/strict flags, last-one-wins, help/version on
   stdout with exit 0 and first action wins. Abbreviations and ambiguity
   messages are getopt conveniences; matching them exactly is optional unless
   CLI parity is tested. `--help`/`--version` bytes are TL2026-specific.
6. **File lifecycle matters for failure tests.** Open/truncate `.p` before
   opening inputs; leave an empty `.p` on missing WEB/change; keep the pool
   lazy and never delete a stale `.pool`; overwrite existing outputs silently;
   error out before the banner on OUTFILE open failure. The three `missing-*`
   and `bad-syntax`/`change-*` rows pin these.
7. **Error semantics.** Continue after ordinary errors (write `.p`/pool, mark
   history error, exit 1); harmless warnings exit 0; the final history line is
   fixed text. Reproduce the `! message. (l.N)` / `(change file l.N)` and
   context-line shape for common WEB/change errors if tests compare stdout on
   malformed input; at minimum keep the phase distinction and stdout routing.
   kpathsea/OS diagnostics are not portable — leave those rows `info`.
8. **Optional / defer.** kpathsea `WEBINPUTS` search and dotted-name
   suffix-first precedence, Windows trailing-dot and same-file pool collisions,
   `TEXMF` trees, exact getopt abbreviation sets, and TL help/version wording.
   Implement the local direct-file naming rules and the documented extensions
   (parametric2, larger numerics, limits) that `macros.web` pins; if the target
   is strictly Knuth 4.6 behavior, `macros.web`'s `bracket` and 10-digit `big`
   would be the only TL-only constructs to gate.
9. **Test harness.** Use `tools/check_fixtures.py --tangle <candidate>` for the
   50 exact rows (raw stdout/stderr/exit, exact output files, and no unexpected
   created/modified files). Compare hashes for the three real goldens; also
   assert no `.pool` exists after them. Keep the fixture tree `-text` in git.
   Capture/refresh fixtures only with the reference binary and same argv[0]
   path for info rows.

---

## 10. Quick reference: observed messages and shapes

* `tangle: Need one to three file arguments.` + Try line → stderr, exit 1.
* `C:\...\tangle.exe: unrecognized option \`--bogus'` / `option \`-u' is
  ambiguous` / `option \`-length' requires an argument` / `option \`--help'
  doesn't allow an argument` + Try line → stderr, exit 1.
* `tangle.exe: fatal: web file \`NAME' not found.` → stderr, stdout empty,
  exit 1 (also used for missing change files; change messages say "web file").
* `<path>: No such file or directory\r\ntangle.exe: ` → stderr for output open
  failure, no final newline, stdout empty, exit 1.
* `! String constant didn't end.` / `! Definition flushed since it starts
  badly.` / `! Identifier conflict with NAME.` / `! This identifier was defined
  before.` / `! Change file entry did not match.` / `! Change file ended
  before @y.` / `! Change file ended without @z.` / `! No output was
  specified.` → stdout with `. (l.N)` / `. (change file l.N)` and context per
  §4.3.
* Final stdout lines: `(No errors were found.)` exit 0; `(Did you see the
  warning message above?)` exit 0; `(Pardon me, but I think I spotted something
  wrong.)` exit 1; `(That was a fatal error, my friend.)` exit 1 (fatal paths
  that exit directly may print no history line).
* Success stdout always starts `This is TANGLE, Version 4.6 (TeX Live 2026)`
  (after kpathsea opened inputs) and includes `Writing the output file` /
  `Done.` unless no Pascal text was produced.

---

## 11. Not probed / limits of this report

* WEB syntax beyond the fixtures: `@<module name@>` section lookup (TANGLE's
  `@<...@>` module-name feature), `@&`, `@/`, verbatim `@=` / `@'` / `@"`,
  octal/hex constants, `@d` with numeric expressions beyond `+`/`-`, long
  input lines (>1000), capacity overflows (`! Sorry, ... capacity exceeded`),
  and error recovery after a fatal overflow.
* Non-ASCII bytes, control characters, tabs, CRLF/CR-only `.web`/`.ch` inputs;
  the `xchr` identity change and scanning of high bytes.
* Windows-specific path forms beyond simple `/` and `\` subdirectories
  (`..`, drive-relative, UNC, reserved names), `TEXMF`/`WEBINPUTS` search
  beyond one directory, and tilde expansion.
* Exit behaviour on catastrophic OS errors other than those captured.
* Exact set of `getopt_long_only` abbreviations beyond the samples in §1.4.
* `@d` name length and other error text not exercised by fixtures.
* Multi-file change-file semantics (multiple change entries are covered only
  by two-hunk `macros.ch`).
