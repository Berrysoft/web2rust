# TeX reference probe: TeX Live 2026 `tex.exe`

Probed 2026-12-16 on Windows (NT 10.0.26340) against:

```
C:\texlive\2026\bin\windows\tex.exe   (6,144-byte launcher; loads tex.dll)
TeX 3.141592653 (TeX Live 2026), kpathsea version 6.4.2
```

The executable is a thin launcher (`SHA-256 2184cebe…`); `tex.dll`
(332,288 B, `9e922215…`) holds the engine. Reference fixtures and the replay
tool live in [`tests/fixtures/tex/`](../tests/fixtures/tex/); see its
[README](../tests/fixtures/tex/README.md) for the manifest schema, row
listing, and normalization regexes. This note records what was discovered,
exact observed behavior, and what was not probed.

All runs used Python `subprocess` with piped stdout/stderr and either
`DEVNULL` or a file on stdin. No run used a real console/TTY. Streams are raw
bytes: stdout/stderr are CRLF (C text mode on Windows); **TeX `.log` files and
`tripos.tex` contain only LF**; DVI is binary; `dvitype` stdout (`trip.typ`)
is CRLF because it is a text-mode stream captured through a pipe.

---

## 1. CLI and startup

### 1.1 `--version` / `-version` (exact, exit 0, stdout only, 363 bytes)

Both spellings give the same 9 CRLF lines, SHA-256
`7b4e45fa060a33014dd1a1eb6fb6fc91470983af544de032940f759ad6dc982f`:

```
TeX 3.141592653 (TeX Live 2026)
kpathsea version 6.4.2
Copyright 2026 D.E. Knuth.
There is NO warranty.  Redistribution of this software is
covered by the terms of both the TeX copyright and
the Lesser GNU General Public License.
For more information about these matters, see the file
named COPYING and the TeX source.
Primary author of TeX: D.E. Knuth.
```

`--version extra` prints the same 363 bytes and exits 0 (extra argument
ignored). stderr is empty.

### 1.2 `--help` / `-help` (exact, exit 0, stdout only, 2,966 bytes)

52 CRLF lines, SHA-256
`315618688dfd3a6d0a8652d9641937e288a3ae8d1f4bb7c6bb95a6bfdb8c5c8a`.
`--help extra` prints the same bytes and exits 0. stderr empty. The bytes are
in [`cli/help.stdout`](../tests/fixtures/tex/cli/help.stdout); text:

```
Usage: tex [OPTION]... [TEXNAME[.tex]] [COMMANDS]
   or: tex [OPTION]... \FIRST-LINE
   or: tex [OPTION]... &FMT ARGS
  Run TeX on TEXNAME, usually creating TEXNAME.dvi.
  Any remaining COMMANDS are processed as TeX input, after TEXNAME is read.
  If the first line of TEXNAME is %&FMT, and FMT is an existing .fmt file,
  use it.  Else use `NAME.fmt', where NAME is the program invocation name,
  most commonly `tex'.

  Alternatively, if the first non-option argument begins with a backslash,
  interpret all non-option arguments as a line of TeX input.

  Alternatively, if the first non-option argument begins with a &, the
  next word is taken as the FMT to read, overriding all else.  Any
  remaining arguments are processed as above.

  If no arguments or options are specified, prompt for input.

-cnf-line=STRING        parse STRING as a configuration file line
-enc                    enable encTeX extensions such as \mubyte
[-no]-file-line-error   disable/enable file:line:error style messages
-fmt=FMTNAME            use FMTNAME instead of program name or a %& line
-halt-on-error          stop processing at the first error
-ini                    be initex, for dumping formats; this is implicitly
                          true if the program name is `initex'
-interaction=STRING     set interaction mode (STRING=batchmode/nonstopmode/
                          scrollmode/errorstopmode)
-ipc                    send DVI output to a socket as well as the usual
                          output file
-ipc-start              as -ipc, and also start the server at the other end
-jobname=STRING         set the job name to STRING
-kpathsea-debug=NUMBER  set path searching debugging flags according to
                          the bits of NUMBER
[-no]-mktex=FMT         disable/enable mktexFMT generation (FMT=tex/tfm)
-mltex                  enable MLTeX extensions such as \charsubdef
-output-comment=STRING  use STRING for DVI file comment instead of date
-output-directory=DIR   use existing DIR as the directory to write files in
[-no]-parse-first-line  disable/enable parsing of first line of input file
-progname=STRING        set program (and fmt) name to STRING
-recorder               enable filename recorder
[-no]-shell-escape      disable/enable \write18{SHELL COMMAND}
-shell-restricted       enable restricted \write18
-src-specials           insert source specials into the DVI file
-src-specials=WHERE     insert source specials in certain places of
                          the DVI file. WHERE is a comma-separated value
                          list: cr display hbox math par parend vbox
-translate-file=TCXNAME use the TCX file TCXNAME
-8bit                   make all characters printable by default
-help                   display this help and exit
-version                output version information and exit

Email bug reports to tex-k@tug.org (https://lists.tug.org/tex-k).
```

The above is the full help text up to the trailing blank line (52 CRLF
lines including blanks). This is the authoritative list of supported
options; only the subset below was behaviorally probed.

### 1.3 No arguments / unknown options / terminal EOF

With no arguments and stdin `DEVNULL`, stdout is 116 bytes and exit is 1:

```
This is TeX, Version 3.141592653 (TeX Live 2026) (preloaded format=tex)\r\n
**\r\n
! End of file on the terminal... why?\r\n
```

(CRLF as shown; the `**` is the filename prompt, followed by the error at
EOF.) stderr empty; no files written.

Unknown option with stdin `DEVNULL`:

| argv | stderr (CRLF, raw) | stdout | exit |
| --- | --- | ---: | ---: |
| `--bogus` | ``tex: unrecognized option `--bogus''\r\n`` (36 B) | same 116-byte no-args output as above | 1 |
| `-bogus` | ``tex: unrecognized option `-bogus''\r\n`` (35 B) | same 116 B | 1 |

So getopt writes its own diagnostic to stderr and TeX still starts normally,
then dies on terminal EOF. Exit code 1. No log file is created because no
input/job name exists.

**Not probed:** behavior with a real interactive console/TTY (banner and
prompt without `\r\n` pipe effects, Ctrl-Z/Ctrl-C, terminal line editing);
signals in general.

### 1.4 Observed options

| option | observed behavior |
| --- | --- |
| `-help`, `--help`, `-version`, `--version` | see above; exit 0 immediately, no TeX run, no files |
| `-ini` | initex mode: banner gets `(INITEX)` suffix, format is not preloaded, `\dump` allowed. With `--progname=initex` + `--ini` the banner is `This is TeX, Version 3.141592653 (TeX Live 2026) (INITEX)`. A clean dump exits 0. |
| `--progname=NAME` | changes program/format name; `--progname=mini` selects `mini.fmt` and uses the TeXk startup banner path (see format section). |
| `-fmt=NAME` | selects format `NAME.fmt` (searched on `TEXFORMATS`). Missing format is an error (see §3). |
| `-jobname=NAME` | output files become `NAME.log`, `NAME.dvi` (and `NAME.fmt` for dumps); observed with `-output-directory=out` → `out/jn.log`, `out/jn.dvi`. The input filename in messages stays `./hello.tex`. |
| `-output-directory=DIR` | outputs (log, dvi) written under existing `DIR`; stdout reports `out/hello.dvi`, `out/hello.log`. Non-existent `DIR` → cannot open `hello.log`, error loop, exit 1, no files. |
| `-interaction=mode` | `batchmode` suppresses terminal transcript except the startup banner; log still gets everything. `nonstopmode`, `scrollmode`, `errorstopmode` were all identical for clean runs and for the first undefined-control-sequence diagnostic when stdin is `DEVNULL` (errorstopmode then prints `? ` and hits EOF → `! Emergency stop.` with exit 1). Unknown mode value: warning on stderr `warning: Ignoring unknown argument \`bogus' to --interaction.` and continues with default interaction (exit 0 for a clean run). |
| `-halt-on-error` | stops after the first error (with nonstopmode: `bad.tex` ends right after the `l.1` context, no ` )`/`(see the transcript file...)` continuation, exit 1). |
| `-file-line-error` | switches to TeXk banner + `(preloaded format=...)` and errors as `./bad.tex:1: Undefined control sequence.`; stdout 273 B for the `bad` probe, exit 1. Observed only, not in fixtures. |
| `-output-comment=STRING` | replaces the DVI preamble comment. `FIXTURE-COMMENT` makes `hello.dvi` 216 B (instead of 228 B with the default 27-byte comment ` TeX output 2026.12.16:1709`, which starts with a space), deterministic across runs. |
| `-no-mktex=fmt` (plus env `MKTEXFMT=0`) | prevents kpathsea from calling `fmtutil` for a missing format; makes missing-format probes deterministic (see §3). |
| `-ini` + `-interaction=nonstopmode` + input `mini.tex` | builds `mini.fmt`, writes `mini.log`, exit 0. |
| `--progname=initex --ini` + stdin `trip1.in` | TRIP init stage; exit 1 due to intentional TeX errors even though the dump succeeds. |

Help-listed but **not probed**: `-cnf-line`, `-enc`, `-no-file-line-error`,
`-ipc`, `-ipc-start`, `-kpathsea-debug`, `-mltex`, `-no-parse-first-line`,
`-recorder`, `-shell-escape`, `-no-shell-escape`, `-shell-restricted`,
`-src-specials`, `-translate-file`, `-8bit`, explicit `-mktex=...`, and
positional forms beyond those in §1.5.

### 1.5 Positional arguments and stdin

* `tex hello` where `hello.tex` exists: input is `./hello.tex`; job name is
  `hello`; outputs `hello.log`, `hello.dvi` in cwd. `tex hello.tex` behaves
  the same (`.tex` not doubled).
* First non-option argument beginning with `\`: all non-option arguments are
  treated as a line of TeX input, not a filename. `tex '\message{Hi}\end'`
  and `tex '\message{Hi}' '\end'` both print `Hi`, write `texput.log` (141 and
  142 B respectively — the extra argument becomes a space in the input
  line), report `No pages of output.`, exit 0. With `-fmt=mini
  '\hello\bye'` this ran mini's macros and wrote `texput.log` (fixture
  `mini-inline`). The job name for inline input is `texput`.
* `&FMT ...`: the first non-option argument starting with `&` selects the
  format named by the next word; remaining arguments are processed as above.
  `tex '&mini' doc` loaded mini's macros from `mini.fmt` (with
  `TEXFORMATS=.`) though the terminal banner displayed
  `(preloaded format=tex)`; see §4.
* Stdin as a file: when no filename argument is given, TeX prompts `**` and
  reads the first line as the input filename/command line. TRIP uses this:
  `trip1.in` starts with an empty line and then `\input trip`, so the
  transcript shows `**Please type the name of your input file.` then
  `**(./trip.tex`; `trip2.in` is ` &trip  trip ` (leading space, so the first
  line is `** &trip  trip`).
* With `DEVNULL` stdin, any prompt for a filename/transcript name hits EOF.

### 1.6 Streams and exit-code shape

* **stdout**: startup banner, `(file ...` traces, error displays, `[1]` page
  markers, `Output written on ...`, `Transcript written on ...`, dump
  statistics, `\message` text when interaction allows it, and the `**`
  prompts. No wall-clock date on stdout except a `(preloaded format=NAME
  <date>)` token during dumps/init runs (normalized in fixtures); the plain
  run banner has no date.
* **stderr**: only option-parser/kpathsea/fmtutil diagnostics (`unrecognized
  option`, unknown `-interaction` warning, `fmtutil:` chatter). Normal TeX
  diagnostics/errors go to **stdout** when interaction permits; in batchmode
  they go only to the `.log`.
* **`.log`**: transcript, always starts with the banner line including
  format+date and local date/time (` 16 DEC 2026 17:38`) — normalized in
  fixtures. Log files use LF only on this Windows build.
* **exit**: 0 for help/version and successful runs; 1 for errors/emergency
  stops/no-args-EOF and for TRIP (which intentionally produces errors even
  though it finishes and dumps). Exit files in fixtures are decimal `0`/`1`
  without trailing newline.

---

## 2. Formats: search, dump, load

### 2.1 Default installed format

`C:\texlive\2026\texmf-var\web2c\tex\tex.fmt` is 303,570 B, SHA-256
`fdb80f2364fdd8739781d23850adcc73864b62a643e5f01f057cf4ad49c29aad`, starts
with `W2TX\x00\x00\x00\x04tex\x00`. It is a web2c binary format dump (not raw
Knuth `.fmt` layout). Default `tex hello`/`tex msg` load it via kpathsea's
`TEXFORMATS` search and report `(preloaded format=tex)` on stdout and
`(preloaded format=tex 2026.4.14)` in logs. Fixtures `plain-installed/*` pin
these default runs; a port does **not** need to read this binary to pass the
self-contained `mini`/`plain` cases.

Observed default search paths from `kpsewhich -var-value=...` on this machine:

* `TEXINPUTS = .;{{}...}/tex/{kpsewhich,generic,latex,}//` (starts with `.`)
* `TEXFORMATS = .;{{}...}/web2c{/unsetengine,}` (starts with `.`)
* `TFMFONTS = .;{{}...}/fonts,.../tfm//` (starts with `.`)
* `TEXMFVAR = C:/Users/Straw/.texlive2026/texmf-var` (user tree); the
  installed `tex.fmt` lives under `C:/texlive/2026/texmf-var` (the TL install
  tree, also on the configured search path).
* `plain.tex`, `hyphen.tex`, `cmr10.tfm`, `cmbx10.tfm`, `cmtt10.tfm` are all
  under `C:\texlive\2026\texmf-dist\...`.

Because the search paths begin with `.`, an initex run in a writable cwd
writes its format there by default; our builds additionally set
`TEXFORMATS=.` for determinism.

### 2.2 `-ini` dump behavior

* `tex -ini -interaction=nonstopmode mini.tex` (mini.tex ends with `\dump`)
  in a scratch cwd writes `mini.fmt` (120,737 B, `W2TX` header) and
  `mini.log` (459 B), exit 0. Job name is the input basename. stdout 474 B
  includes `Beginning to dump on file mini.fmt`, ` (preloaded format=mini
  2026.12.16)`, string/memory/trie statistics, `No pages of output.`,
  `Transcript written on mini.log.`.
* `tex -ini -interaction=nonstopmode tex.ini` with `tex.ini` =
  `\input plain\n\dump\n\endinput\n` and local copies of `plain.tex` +
  `hyphen.tex` (plus TL TFM tree for fonts) builds `tex.fmt` (303,162 B,
  `W2TX`) and `tex.log` (2,356 B), exit 0. stdout 1,826 B. Log's dump section
  lists 50 preloaded fonts ("14787 words of font info for 50 preloaded
  fonts"), 14 hyphenation exceptions, trie length 6075 with 181 ops out of
  35111. This format is **not byte-identical** to the installed 303,570-byte
  `tex.fmt` (installed build environment differs), but hello/message runs
  against either format produce identical DVI/stdout (format-build date in
  the log differs and is normalized).
* `--progname=initex --ini` (TRIP stage 1) also dumps `trip.fmt` in cwd; see
  §5.
* **Format binaries are volatile**: `mini.fmt`, `tex.fmt`, `trip.fmt` change
  SHA-256 on every dump (observed even for two runs of the same command
  minutes apart, and for the same command inside/outside the fixture
  harness). Manifest `hashes` records reference sizes/hashes with
  `"volatile": true`; only existence and exact byte size are enforced.
  Captured reference hashes (2026-12-16):
  `mini.fmt` 120,737 B `130e2fb7…`; `tex.fmt` 303,162 B `d4edb516…`;
  `trip.fmt` 135,300 B `5861842d…`.

### 2.3 Loading formats and banner quirks

All of these load the matching `NAME.fmt` from cwd with `TEXFORMATS=.`:

| invocation | banner on stdout | log first line / notes |
| --- | --- | --- |
| `tex -fmt=mini doc` | `This is TeXk, Version 3.141592653 (TeX Live 2026) (preloaded format=mini)` then ` restricted \write18 enabled.` | log starts `This is TeXk, ... (preloaded format=mini 2026.12.16)  <date>` and includes ` restricted \write18 enabled.` and ` %&-line parsing enabled.` before `**doc`. stdout 197 B, `doc.log` 223 B, exit 0. |
| `tex --progname=mini doc` | same TeXk behavior as `-fmt=mini` | same shape (stdout 197 B, log 223 B), exit 0. |
| `tex '&mini' doc` | `This is TeX, Version 3.141592653 (TeX Live 2026) (preloaded format=tex)` — **tex**, not mini | `(./doc.tex Hello from mini format! )` proves mini loaded; `doc.log` starts `This is TeX, ... (preloaded format=mini 2026.12.16)  <date>` and `**&mini doc`. stdout 164 B, `doc.log` 172 B, exit 0. |
| `tex -fmt=mini '\hello\bye'` | TeXk + restricted line | writes `texput.log` (194 B), stdout 187 B, exit 0. |

So web2c prints the terminal banner before applying `&FMT` (using default
dump name `tex`), while the log records the loaded format's real identity;
and it switches to the `TeXk` banner plus “restricted \write18 enabled”
notes when a non-default format is selected via `-fmt`/`--progname` (also
with `-file-line-error`). The fixture `mini-load-fmt`/`mini-load-amp` pin
these exact reference bytes; they are reference quirks rather than a
portability requirement (the lead may choose to normalize/relax them later).

`%&FMT` first-line selection was **not established**: `tex doc` with
`doc.tex` starting `%&mini` under `TEXFORMATS=.` tried to find default
`tex.fmt` and invoked `fmtutil`, so no `%&` fixture is included.

### 2.4 Missing formats and mktexfmt / fmtutil

By default a missing format triggers kpathsea's mktexfmt machinery:

* `tex '&nosuchfmt' '\end'` (or `-fmt=nosuchfmt`) without safeguards spawned
  `C:\texlive\2026\bin\windows\fmtutil-user.exe`; stderr showed `fmtutil`
  lines (`writing formats under c:/users/straw/.texlive2026/texmf-var/web2c`,
  `building up to 8 formats in parallel`, `exiting with status 0`, `Running
  the command ...fmtutil-user.exe`) and our 15 s probe timed out. It touches
  the user's TeX Live tree. Do not do this in fixtures.

With `-no-mktex=fmt` and env `MKTEXFMT=0`:

* `-fmt=nosuchfmt`: stdout 158 B, stderr empty, exit 1:
  ```
  This is TeXk, Version 3.141592653 (TeX Live 2026) (preloaded format=nosuchfmt)
   restricted \write18 enabled.
  I can't find the format file `nosuchfmt.fmt'!
  ```
* `&nosuchfmt`: stdout 198 B, exit 0:
  ```
  This is TeX, Version 3.141592653 (TeX Live 2026) (preloaded format=tex)
  Sorry, I can't find the format `nosuchfmt.fmt'; will try `tex.fmt'.
  No pages of output.
  Transcript written on texput.log.
  ```
  It falls back to the installed `tex.fmt` and runs `\end`.
* With `TEXFORMATS=empty-fmt-dir` (empty directory) and `MKTEXFMT=0`, default
  `tex hello` gives stdout 114 B, exit 1, no files:
  ```
  This is TeX, Version 3.141592653 (TeX Live 2026) (preloaded format=tex)
  I can't find the format file `tex.fmt'!
  ```

These missing-format cases are covered by the info-level `obs-*` rows
(`obs-missing-fmt`, `obs-amp-missing-fmt`, `obs-texformats-missing`), together
with `obs-bad-interaction` and `obs-missing-file-default`.

### 2.5 Reproducible dates?

`SOURCE_DATE_EPOCH=0 FORCE_SOURCE_DATE=1` did **not** change the banner date
or the DVI comment on this classic-TeX binary (tested with `tex hello`):
stdout stayed date-free, log banner still ` 16 DEC 2026 17:09`, DVI comment
still `TeX output 2026.12.16:1709`. No reproducible-build environment variable
was found to affect them. Fixtures therefore use `-output-comment` for exact
DVI and timestamp normalization for logs/DVI comments/format dates.

---

## 3. Small plain-format runs (observed behavior)

`hello.tex` = `Hello, world.\bye\n`; `msg.tex` = `\message{Hello}\end\n`;
`bad.tex` = `\badmacro\bye\n`.

### 3.1 Hello

`tex -output-comment=FIXTURE-COMMENT hello` (installed or locally built plain
format) → exit 0; stdout 177 B (exact, no dates):

```
This is TeX, Version 3.141592653 (TeX Live 2026) (preloaded format=tex)\r\n
(./hello.tex [1] )\r\n
Output written on hello.dvi (1 page, 216 bytes).\r\n
Transcript written on hello.log.\r\n
```

`hello.log` (178 B, LF): first line is
`This is TeX, Version 3.141592653 (TeX Live 2026) (preloaded format=tex 2026.12.16)  16 DEC 2026 17:38`
then `**hello`, `(./hello.tex [1] )`, `Output written on hello.dvi (1 page, 216
bytes).`. Without `-output-comment`, the DVI is 228 B and the stdout reports
`228 bytes`; its preamble comment is ` TeX output 2026.12.16:1709` (27 bytes,
including the leading space).

`hello.dvi` with `-output-comment=FIXTURE-COMMENT`: 216 B, SHA-256
`08d78ea1a51ea4f65643d5f89758ce4a0d673dc49701d430469bc4bdde4fb6cc`, header
`f7 02 01 83 92 c0 1c 3b ...` (TeX output format 2, 25400000/473628672,
magnification 1000), preamble comment `FIXTURE-COMMENT`, single page, one
font `cmr10`. Identical bytes whether the format is installed `tex.fmt` or
freshly built from local `plain.tex` (format date does not enter DVI).

`-output-directory=out -jobname=jn` produces `out/jn.dvi` (same DVI bytes) and
`out/jn.log` (179 B); stdout reports `Output written on out/jn.dvi (1 page,
216 bytes).` and `Transcript written on out/jn.log.` The log begins `**hello`
(the input file) while the job name controls output names.

### 3.2 Message-only

`tex msg` → stdout 146 B, exit 0, no DVI:

```
This is TeX, Version 3.141592653 (TeX Live 2026) (preloaded format=tex)\r\n
(./msg.tex Hello )\r\n
No pages of output.\r\n
Transcript written on msg.log.\r\n
```

Note `\message{Hello}` text appears inline immediately after the input-file
trace, before ` )`. `msg.log` (147 B) matches with the date-bearing first
line and ends after `No pages of output.`.

Interaction modes for clean `msg`: `nonstopmode`, `scrollmode`,
`errorstopmode` and default all give the same 146 B stdout and 147 B log;
`batchmode` gives stdout = only the 73 B banner and the same log bytes
(byte-identical `msg.log` across modes). Files: only `msg.log`; no DVI.

### 3.3 Undefined control sequence / errors

`bad.tex` under `-interaction=nonstopmode` → exit 1, stdout 261 B, `bad.log`
460 B, no DVI:

```
This is TeX, Version 3.141592653 (TeX Live 2026) (preloaded format=tex)\r\n
(./bad.tex\r\n
! Undefined control sequence.\r\n
l.1 \badmacro\r\n
             \bye\r\n
 )\r\n
(see the transcript file for additional information)\r\n
No pages of output.\r\n
Transcript written on bad.log.\r\n
```

Other interaction modes (same `bad.tex`, stdin DEVNULL):

| mode/options | stdout bytes | log bytes | exit | distinguishing output |
| --- | ---: | ---: | ---: | --- |
| `-interaction=nonstopmode` | 261 | 460 | 1 | as above; includes ` )` and `(see the transcript file for additional information)` |
| `-interaction=nonstopmode -halt-on-error` | 203 | 457 | 1 | stops after `l.1 ... \bye`; prints `No pages of output.` directly (no ` )`, no transcript note); log omits the trailing ` )` line |
| `-interaction=batchmode` | 73 (banner only) | 460 | 1 | log is byte-identical to the nonstopmode log (SHA-256 `d8e00e96…`); stdout only the banner |
| `-interaction=errorstopmode` | 238 | 262 | 1 | after error context prints `? `, reads EOF, then `! Emergency stop.`, `l.1`, blank context, `No pages of output.`, `Transcript written on bad.log.` |
| `-interaction=nonstopmode -file-line-error` | 273 | 512 | 1 | TeXk banner + restricted write18 line; `./bad.tex:1: Undefined control sequence.` (observed only) |

The error logs live in `cases/plain/expected/`: nonstop and batch are both
460 B (`d8e00e96…`), halt is 457 B (`3ec6a641…`), errorstop is 262 B
(`21c58e77…`), and the missing-file `texput.log` is 231 B (`dfb0c07f…`).

Missing input file:

* `tex -interaction=nonstopmode nosuchfile` → stdout 330 B, exit 1, writes
  `texput.log` (231 B): `! I can't find file \`nosuchfile'.`, `<*> nosuchfile`
  context, `(Press Enter to retry, or Control-Z to exit)`, `Please type
  another input file name`, `! Emergency stop.`, context again, `No pages of
  output.`, `Transcript written on texput.log.` (stdin DEVNULL means the retry
  prompt hits EOF).
* `tex nosuchfile` default errorstop → stdout 312 B, exit 1, writes
  `texput.log`; prompt has a trailing `:`/space, errors differ slightly. This
  is `obs-missing-file-default`.
* Non-existent `-output-directory=nodir` (nonstopmode) → stdout 272 B, exit 1,
  **no files created**: `! I can't write on file \`hello.log'.` with
  `(Press Enter to retry, or Control-Z to exit; default file extension is
  \`.log')`, `Please type another transcript file name`, `! Emergency stop`,
  `No pages of output.`.

### 3.4 Output naming/lifecycle summary

* Job name defaults to basename of input file (or `texput` for inline input /
  missing file before a name is accepted); `-jobname` overrides.
* `.log` is created in the output directory as soon as a job name is known,
  even on failure; exceptions: fatal option error/no input before job name
  (`cli-*` create nothing) and unwritable output dir (nothing). `.dvi` is
  created on the first shipout; absent when no pages (`msg`, errors before
  output). `\openout` in the document creates arbitrary files (TRIP writes
  `tripos.tex` and `8terminal.tex`).
* Output paths are `output-directory/jobname.{log,dvi}`; stdout reports those
  relative names. Existing files are overwritten/truncated.
* On errors, exit is 1 as soon as error count > 0, even if pages/DVI were
  produced.

---

## 4. TRIP: discovery, setup, reference run

### 4.1 Assets

TRIP is **not installed** in this TeX Live tree (`C:\texlive\2026` has no
`trip.tex`, `trip.tfm`, `trip.log`, `trip.typ`, `trip.pl`, or `texmf.cnf`
under triptrap; `triptrap_trip.tex` in the temp research tree is `trip.tex`,
22,677 B, SHA-256 `15f15c2c…`). The files were obtained from the public
TeX Live source mirror (public domain, upstream
`texk/web2c/triptrap/README`):

```
https://raw.githubusercontent.com/TeX-Live/texlive-source/trunk/texk/web2c/triptrap/
  trip.tex tripos.tex trip.pl trip1.in trip2.in texmf.cnf
  tripin.log trip.log trip.typ README trip.diffs tripman.tex trip.fot
```

| file | size | SHA-256 | shipped? |
| --- | ---: | --- | --- |
| `trip.tex` | 22,677 | `15f15c2ca1470085299056ec89dea5f51e9fe9303ef25581b2f2eaf7809ae97b` | yes (`cases/trip/work/`) |
| `trip.pl` (PL font source) | 16,990 | `93b38cc794f0c4a462667e25ef34a83552cbcdd62a42b10f739a431166525a79` | no (provenance only) |
| `trip.tfm` (built by `pltotf.exe trip.pl trip.tfm`) | 3,116 | `2c94bdba9c769e885f357823a183aaa5d2267731075f040f2a03cf6442a26181` | yes |
| `trip1.in` | 13 | `13c44147bc0c9aaf09c3a502a87d0262f4bd00071e68d31d98e681dea1caaffc` | yes |
| `trip2.in` | 14 | `0826e9c727df598af8385d4c68ac19ddde289564e75c17f76ae1ef1be08cb30d` | yes |
| `texmf.cnf` (triptrap/texmf.cnf) | 2,210 | `603fd677e63a18a3ea04149b696dbb37e5cb7d9709147d4de3aea199ff6b9d95` | yes |
| upstream `tripin.log` (master) | 12,900 | `ba01328756a8901d7c38162c9012014e9540322bf0963e105286f2a6ccb494cc` | no |
| upstream `trip.log` (master) | 184,018 | `61a653523bdccab9fd3f9aa61d170d0198c322c951938327b7daef9b70f26d8b` | no |
| upstream `trip.typ` (master) | 18,060 | `64efc62b962c592c2973f8c45a78e9e5d473f8b9da53ee53bc275a98041675cc` | no |

`tripos.tex` (59 B, SHA-256 `ea7447c7…`) is an **output** of `trip.tex`
(`\openout` writes it during the run); it matches upstream master
byte-for-byte. `trip.tfm` is a standard binary TFM: `pltotf` is quiet (0
stdout/stderr, exit 0); the upstream harness also runs `tftopl` round-trip,
not needed here. `trip.pl` is a PL (property-list) font description, not a
Perl script. `trip.diffs` fetched from trunk is a shell test script (the real
harness); it documents invocation/env/filter lines used below.

### 4.2 Environment and commands

The upstream harness runs in a cwd containing the assets, with env
`TEXMFCNF=<testdir>` (so kpathsea reads the bundled triptrap `texmf.cnf`:
`error_line=64`, `half_error_line=32`, `max_print_line=72`, `main_memory.tex=3000`,
`max_strings.tex=3000`, `pool_size=40000`, `font_mem_size=20000`, `font_max=75`,
`stack_size=200`, `nest_size=40`, `buf_size=500`, `save_size=600`,
`dvi_buf_size=800`, `TEXINPUTS=.`, `TFMFONTS=.`, `TEXFORMATS=.`, etc.),
`LC_ALL=C`, `LANGUAGE=C`, and a writable cwd. Our tests show `TEXMFCNF` is the
only required extra env var: with `TEXMFCNF=<scratch>` and normal system
vars, both stages wrote only into cwd and reproduced the results; `TEXMFVAR`
etc. were unnecessary (their default was not used because `TEXFORMATS=.`).
The fixture env is only `{"TEXMFCNF": "{scratch}"}` plus checker-forced
`LC_ALL=C`, `LANGUAGE=C`.

Exact three-stage command sequence (see
[`cases/trip/work/`](../tests/fixtures/tex/cases/trip/work/) and manifest
rows `trip-initex`, `trip-run`, `trip-dvitype`):

```powershell
$env:TEXMFCNF = '<scratch>'
# stage 1 — INITEX dump; stdin = trip1.in ("\n\input trip\n"); rc 1
tex.exe --progname=initex --ini < trip1.in > tripin.fot
# keep the initex transcript before the next run overwrites trip.log
Move-Item trip.log tripin.log
# stage 2 — load freshly dumped trip.fmt via first line " &trip  trip "; rc 1
tex.exe --progname=tex < trip2.in > trip.fot
# stage 3 — disassemble DVI; rc 0
dvitype.exe -output-level=2 -dpi=72.27 "-page-start=*.*.*.*.*.*.*.*.*.*" trip.dvi > trip.typ
```

(`dvitype` receives `-page-start=*.*.*.*.*.*.*.*.*.*` as one argv token; the
shell quoting above is only to stop glob expansion in other shells. In
PowerShell the whole `'-page-start=...'` is passed literally.)

Before stage 1, cwd contains only `trip.tex`, `trip.tfm`, `trip1.in`,
`trip2.in`, `texmf.cnf`. Files after each stage (reference, 2026-12-16):

| stage | rc | stdout | new/changed files |
| --- | ---: | ---: | --- |
| 1 `trip-initex` | 1 | 2,930 B `tripin.fot` | `trip.fmt` 135,300 B (`W2TX`), `trip.log` 12,923 B (= `tripin.log`; raw capture `7ee4faf6…`) |
| 2 `trip-run` | 1 | 2,545 B `trip.fot` | `trip.log` 184,074 B (raw capture `15cbb66f…`), `trip.dvi` 2,920 B (raw `747d8252…`), `tripos.tex` 59 B (`ea7447c7…`), `8terminal.tex` 0 B; `trip.fmt` unchanged |
| 3 `trip-dvitype` | 0 | 19,290 B `trip.typ` (raw capture `8340acbe…`) | none |

**Stage 1 transcript** (`tripin.log`, 12,923 B; 465 LF lines): banner
`This is TeX, Version 3.141592653 (TeX Live 2026) (INITEX)  <date>`; prompt
`**Please type the name of your input file.` then `**(./trip.tex`; the
deliberate errors start with `! Bad character code (256).`, `! Bad mathchar
(32768).`, `! Illegal magnification has been changed to 1000 (32769).`, etc.,
through `\patterns` errors, `! OK (see the transcript file).`, ... and end
with `Beginning to dump on file trip.fmt`, ` (preloaded format=trip
2026.12.16)`, `1374 strings of total length 24706`, `471 memory locations
dumped; current usage is 96&278`, font list (`\font\nullfont=nullfont`,
`\font\rip=trip`, `\font\smalltrip=trip at 5.0pt`, `\font\bigtrip=trip at
20.0pt`; `2279 words of font info for 3 preloaded fonts`), `1 hyphenation
exception`, `Hyphenation trie of length 273 has 9 ops out of 35111` (`2 for
language 255, 1 for language 98, 6 for language 0`), `No pages of output.`,
`Transcript written on trip.log.`. The 2,930-byte stdout capture
(`trip-initex.stdout`, SHA-256 `844cf37a…`) carries the same diagnostic and
dump-summary text; its startup banner has no wall-clock date, and the prompt
lines appear as `**Please type the name of your input file.` /
`**(./trip.tex`.

Compared to upstream master `tripin.log`, only these differ (upstream filter
tolerates them): line 1 banner `(TeX Live 2026)`/date vs
`(INITEX) 4 JUL 1776 12:00`; `(./trip.tex` vs `(trip.tex`; dump line
`(preloaded format=trip 2026.12.16)` vs `1776.7.4`; `1374 strings ... 24706`
vs `1326 ... 23633`; trie `out of 35111` vs `out of 500`. 16 unified-diff
lines total.

**Stage 2 transcript** (`trip.log`, 184,074 B; 7,306 LF lines): banner
`This is TeX, Version 3.141592653 (TeX Live 2026) (preloaded format=trip
2026.12.16)  <date>`; input line `** &trip  trip`; `(./trip.tex ##`; then
TRIP's shipouts, tracing, box dumps, 16 pages in DVI; stdout 2,545 B
(`trip-run.stdout`, SHA-256 `9bb53b63…`) begins with the `&trip` quirk:
`This is TeX, Version 3.141592653 (TeX Live 2026) (preloaded format=tex)`
then `**(./trip.tex ##`. The `.dvi` (2,920 B) has comment `TeX output
2026.12.16:1738`; `trip.typ` (dvitype) starts:

```
This is DVItype, Version 3.6 (TeX Live 2026)
Options selected:
  Starting page = *.*.*.*.*.*.*.*.*.* 
  Maximum number of pages = 1000000
  Output level = 2 (mnemonics)
  Resolution =  72.27000000 pixels per inch
numerator/denominator=25400000/473628672
magnification=2000;       0.00003052 pixels per DVI unit
' TeX output 2026.12.16:1738'
```

and disassembles the 16 pages; the last lines of `trip.typ` are the DVI
postpost region (see `cases/trip/expected/trip.typ`). `tripos.tex` bytes:
`b'\n\\uppercase {0{\\outputpenalty }}\n[\\uppercase {mmmmmmmmmm}[\n'`
(it is written by `\openout`/`\write` in trip.tex, lines 94-95).
`8terminal.tex` is an empty file created by trip.tex's `\openout` tests
(`\openout-'78terminal`); both are listed in `outputs` so the “no other files
changed” rule stays strict.

Against upstream master `trip.log` (184,018 B), 49 unified-diff lines are
acceptable and documented by upstream: banner/date and `./` path prefix
(3 lines), 9 glue-set values where the reference prints `16341.99998fil`
instead of master `16342.0fil` (and similarly 16238.99998, 16330.99998,
9737.58742, 16317.99997, 16343.99998, 16331.99998, 16343.99998, ...; master
rounds on a different historical platform), memory/string/hyphenation stats
at the end (`44 strings out of 1626`, `261 string characters out of 15294`,
`372 multiletter control sequences out of 15000+0`, `1 hyphenation exception
out of 659` vs master's `47 strings out of 1674`, `253 ... out of 8367`,
`2100`, `2 ... out of 307`). Everything else is byte-identical.

Against upstream master `trip.typ` (18,060 B), only 16 diff lines: banner
`(TeX Live 2026)`, comment timestamp, and three numeric values
(`down4 639342177` vs `639342208`; `y4`/`y0 203921756` vs `203921760`).
All box dimensions agree.

Raw reference captures are committed in `cases/trip/`: `expected/tripin.log`,
`expected/trip.log`, `expected/trip.dvi`, `expected/trip.typ`,
`expected/tripos.tex`, `expected/8terminal.tex`, and stdout/stderr/exit
captures; `hashes.tsv` lists sizes and SHA-256. `trip.fmt` is not committed
and its hash is volatile; the manifest records its reference size
(135,300 B) and capture-time SHA-256 (`5861842d…`).

### 4.3 TRIP gotchas

* Both TeX stages exit **1** because trip.tex intentionally triggers errors;
  a clean run is not expected. The dump still succeeds. Stage 2 prints
  `Output written on trip.dvi (16 pages, 2920 bytes).` and `Transcript
  written on trip.log.` at the end of stdout.
* Stage 1's log is `trip.log` until you move it to `tripin.log`; stage 2
  overwrites `trip.log`. Our checker maps stage 1's `trip.log` to
  `expected/tripin.log` and stage 2's to `expected/trip.log`.
* `trip.fmt` is written into cwd (because triptrap `texmf.cnf` sets
  `TEXFORMATS=.`); don't run without `TEXMFCNF` pointing at the bundled
  `texmf.cnf` or the default memory constants/paths change the transcript
  and format.
* `tripos.tex` must not be pre-staged; trip.tex writes it during stage 2.
* `pltotf` output `trip.tfm` is committed; if rebuilding, use TeX Live's
  `pltotf.exe trip.pl trip.tfm` (same 3,116 B / hash).

---

## 5. Fixture design and suggested staged validation

The manifest has a `stage` column and cases are ordered by dependency. The
recommended milestones for our Rust `tex`:

1. **`stage=cli`** (8 rows, `match=exact`): arg parsing, `--help`/`-help`,
   `--version`/`-version`, `--help extra`, unknown options, no-args EOF, exit
   codes and CRLF stdout/stderr. No TeX engine machinery needed.
2. **`stage=init-format`** (`case=mini`, 5 rows, `match=normalized`):
   self-contained. Implement `-ini` + `\dump` to our own format
   representation, then loading it via `-fmt=mini`, `&mini`, `--progname=mini`
   and inline `\hello\bye`. No TL format/TFM dependency; output is just
   messages/no pages and transcripts. Reference quirks (TeXk banner, `&`
   terminal banner) are documented; lead may relax via normalizer if our
   engine chooses cleaner banners. At minimum exercise build→load round-trip,
   `-ini`/format search in cwd (`TEXFORMATS=.`), `-fmt`, `&`, `--progname`.
3. **`stage=plain-build` / `stage=plain`** (`case=plain`, 11 rows): requires
   TFM parsing + plain macros + DVI writer. Start with `plain-build` (TFM
   loading, 50 fonts, hyphenation, `\dump`), then `plain-hello` (paragraph
   building, font selection, DVI with `-output-comment`), `plain-message`
   (no DVI), `plain-message-batch`, jobname/output-directory, then error
   paths (`-halt-on-error`, batchmode, errorstopmode EOF, missing input,
   unwritable output dir). TFM files and `plain.tex`/`hyphen.tex` come from
   TeX Live 2026 (`plain.tex`+`hyphen.tex` are copied into the fixture work
   dir; TFMs are read from the installed tree via `TFMFONTS`).
4. **`stage=plain-installed`** (2 rows): default `tex hello`/`tex msg` with
   the installed `tex.fmt`. Optional until we either read web2c `W2TX`
   formats or provide our own default plain format configured like `tex`.
   These rows share the `plain` expected outputs, so once our default format
   behaves like plain, they pass by pointing our engine at a built format.
5. **`stage=trip`** (`case=trip`, 3 rows): full TRIP — primitives, memory
   model, error recovery, `\dump`/`\openout`/`\write`, shipout/DVI, then
   `dvitype` readability. Compare `tripin.log`, `trip.log`, `trip.dvi`,
   `trip.typ`, `tripos.tex`, `8terminal.tex`, exit codes (1, 1, 0), streams.
   This is the ultimate engine test; don't gate earlier work on it.
6. **`stage=diagnostic`** (`obs-*`, 5 rows, `match=info`): missing format /
   mktexfmt disabled / unknown interaction / missing file. Reference-only
   observations; enable with `--include-info`, enforce with `--strict-info`
   when our CLI/error wording is stable.

The checker supports running only a subset (`--only mini`, `--only trip`,
etc.) and case rows can be split/annotated further later. `trip.tfm`,
`plain.tex`, `hyphen.tex` and the three TRIP logs are the only sizeable
assets (~415 KB total including the index, README, hashes and checker).

## 6. What was not probed / limitations

* Real console/TTY interaction: prompts (`**`, filename retry, `? `) were
  only seen through pipes/files/`DEVNULL`; interactive editing, terminal
  echo, interrupts, Ctrl-Z/Ctrl-C, scroll paging were not tested.
* Most help-listed options not listed in §1.4, especially `-recorder`,
  `-shell-escape`/`\write18` execution, `-translate-file`, `-enc`, `-mltex`,
  `-ipc`, `-src-specials`, `-kpathsea-debug`, `-cnf-line`, `-8bit`,
  `-no-parse-first-line`, explicit `-mktex`.
* `%&FMT` first-line format selection (see §2.3); `-fmt` with an explicit
  path/extension; format search order except the default `TEXFORMATS` prefix
  `.` and our `TEXFORMATS=.` cases.
* `SOURCE_DATE_EPOCH`/`FORCE_SOURCE_DATE` only tested on `tex hello` (no
  effect); `\year`/`\month`/`\day`/`\time` overrides as reproducibility
  tricks not explored.
* Other TeX Live 2026 engines (`etex`, `pdftex`, `luatex`, `xetex`), and
  other platforms/versions. Some tolerated diffs (glue rounding, memory
  stats) are platform/compiler-specific.
* Large documents, output routines beyond plain's defaults, error recovery
  beyond the few probes above, hyphenation edge cases (left to TRIP).
* No network dependency is required to run the fixtures after capture; the
  TRIP source files were fetched from the public TeX Live source mirror
  because they are absent from the installed tree.

## 7. Reference artifact hashes (capture-time, 2026-12-16)

| artifact | size | SHA-256 |
| --- | ---: | --- |
| `tex.exe` | 6,144 | `2184cebe4260080a9abf9c9e720438cc3f445728500475fb2319d4c2bf5b1515` |
| `tex.dll` | 332,288 | `9e922215a1d2264758b92eb74bbba2d8cfc96ffa31f6b6e855449d0de976fc00` |
| `dvitype.exe` | 39,936 | `254cb771c318ae250dceaff363e85ef5cbde776395f68df684e79997b0982604` |
| `pltotf.exe` | 52,736 | `9d66389651660a968ce38aea640b022f2e282c500554aa206a8b92259f4581ba` |
| installed `tex.fmt` | 303,570 | `fdb80f2364fdd8739781d23850adcc73864b62a643e5f01f057cf4ad49c29aad` |
| installed `plain.tex` | 44,615 | `7c1223b880fa513542a616b86c4fa02d5ee703839427951982d7e311fd9049b2` |
| installed `hyphen.tex` | 27,860 | `2c18acdc04c1a066aeb1759905e7ca449f0616c314b5ed6aebe55b9d4a89b8d4` |
| fixture `plain.tex` / `hyphen.tex` copies | same | same (byte-identical copies) |
| `trip.tex` / `trip.pl` / `trip.tfm` | 22,677 / 16,990 / 3,116 | `15f15c2c…` / `93b38cc7…` / `2c94bdba…` (see §4.1 for full) |
| `trip.fmt` (volatile, not shipped) | 135,300 | capture `5861842dae800731b4c5ded4f9c587a57e2c136e38402d5d0a5fd82516de15f6` |
| `tex.fmt` built from local plain (volatile, not shipped) | 303,162 | capture `d4edb516a28e597e480dfecc72b2bdb79b0b9bfdafc38ff20a263b0cb4dd324c` |
| `mini.fmt` (volatile, not shipped) | 120,737 | capture `130e2fb7f90555fdccee9c9b37574bf4b34d20900139c36dafc994517b306f46` |
| `hello.dvi` with `FIXTURE-COMMENT` | 216 | `08d78ea1a51ea4f65643d5f89758ce4a0d673dc49701d430469bc4bdde4fb6cc` |
| `tripin.log` (reference) | 12,923 | raw capture `7ee4faf6c3bf93076c230e9a6eca8052866a4e0219cff4ec61bf916fc9b2595b` |
| `trip.log` (reference) | 184,074 | raw capture `15cbb66f262316b70452357877f24000a0a041c9ae320f98185975b05a0ef90b` |
| `trip.dvi` (reference) | 2,920 | raw capture `747d825207789bca86682469f14c01e8764d74bb8bcec988483fefdb6c7ce6b5` |
| `trip.typ` (reference) | 19,290 | raw capture `8340acbe368659d8cb3a51c440865c3dceb7a5e662ae9da2dff9ae5bb196a6a6` |
| `tripos.tex` | 59 | `ea7447c7a8f2de278d2f84474f22c48c9d8a0059d7e16edd578d0bbe7077b47f` |

Raw captures of normalized rows change with the wall clock on recapture; see
[`tests/fixtures/tex/hashes.tsv`](../tests/fixtures/tex/hashes.tsv) for the
current snapshot of every shipped file, and `manifest.tsv` for the volatile
format hashes. `cli/help.stdout` = `315618688dfd3a6d0a8652d9641937e288a3ae8d1f4bb7c6bb95a6bfdb8c5c8a`;
`cli/version.stdout` =
`7b4e45fa060a33014dd1a1eb6fb6fc91470983af544de032940f759ad6dc982f`.

## 8. Reproduce fixtures

See [README §Replaying and recapturing](../tests/fixtures/tex/README.md#replaying-and-recapturing).
Quick commands:

```powershell
python tests/fixtures/tex/tools/check_fixtures.py --tex C:\texlive\2026\bin\windows\tex.exe
python tests/fixtures/tex/tools/check_fixtures.py --tex C:\texlive\2026\bin\windows\tex.exe --include-info --strict-info
python tests/fixtures/tex/tools/check_fixtures.py --tex C:\texlive\2026\bin\windows\tex.exe --capture
```
