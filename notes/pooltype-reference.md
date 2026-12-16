# POOLtype reference behaviour (TeX Live 2026, Windows)

Report for `web2rust` from probing the reference binary and reading its Web2c
sources. All statements below were checked against the binary unless marked as
source-derived. Golden captures live in
[`tests/fixtures/pooltype/`](../tests/fixtures/pooltype/README.md).

Reference: `C:\texlive\2026\bin\windows\pooltype.exe`
(`POOLtype 3.0 (TeX Live 2026)`, `kpathsea version 6.4.2`), captured
2026-12-16 on Windows NT 10.0.26340.

Sources consulted (not shipped with the binary):

* `pooltype.web` (Knuth, version 3.0): local copy at
  `C:\Users\Straw\AppData\Local\Temp\tex-research\pooltype\pooltype.web`.
* Web2c change file:
  <https://raw.githubusercontent.com/TeX-Live/texlive-source/trunk/texk/web2c/pooltype.ch>
  (opens the pool with `resetbin`, splits the two-char read, adds `parse_arguments`,
  writes errors to stderr and exits 1, permissive `xchr`).
* `cpascal.h`:
  <https://raw.githubusercontent.com/TeX-Live/texlive-source/trunk/texk/web2c/cpascal.h>
  (`resetbin` = `FOPEN_RBIN_MODE`; `read(f,b)` = `getc(f)`; `output` = `stdout`).
* `eofeoln.c`:
  <https://raw.githubusercontent.com/TeX-Live/texlive-source/trunk/texk/web2c/lib/eofeoln.c>
  (`eof`, `eoln`, `readln` implementations).

The repo's `changes/pooltype.ch` intents [10] (all eight bits retained) and [15]
(errors on stderr, exit 1) match what the reference does.

## 1. Command line

`getopt_long_only` options `help` and `version` (single- or double-dash), then
exactly one positional file.

* `--help`, `-help` → help to **stdout** (262 bytes), stderr empty, exit **0**.
  Also `--hel`, `--h`. `--help` works before/after a filename and ignores other
  arguments. Text (CRLF endings omitted here):

  ```
  Usage: pooltype [OPTION]... POOLFILE[.pool]
    Display the string number of each string in POOLFILE.

  -help       display this help and exit
  -version    output version information and exit

  Email bug reports to tex-k@tug.org (https://lists.tug.org/tex-k).
  ```
* `--version`, `-version`, `--vers` → version to **stdout** (347 bytes), stderr
  empty, exit **0**. It starts `POOLtype 3.0 (TeX Live 2026)` /
  `kpathsea version 6.4.2` and includes the copyright/licence/author block.
* The first of help/version encountered wins (`--version --help` prints
  version; `--help --version` prints help).
* `--` ends option parsing (`-- tangle-tiny.pool` works). `-` is a filename
  (`-.pool` is tried), not stdin. Unknown options (including `--bogus=1`):
  getopt writes `<argv[0]>: unrecognized option \`<arg>'` plus the `Try` line to
  **stderr**, exit 1, stdout empty.
* Zero or more than one positional argument: stderr
  `pooltype: Need exactly one file argument.` then
  ``Try `pooltype --help' for more information.``, exit 1, stdout empty.
* Both help/version and the usage diagnostics are reference-build-specific text
  (version numbers, email, program name). Do not require them byte-for-byte.

### Pool filename resolution

The positional argument goes through kpathsea `extend_filename(name, "pool")`
and is then opened directly (binary). Observed rules:

* If the **basename** (text after the last `/`, or `\`) contains no `.`, append
  `.pool`: `tangle-tiny` → `tangle-tiny.pool`; `dir.with.dot/tiny` →
  `dir.with.dot/tiny.pool`; `./plain` and absolute paths work.
* If the basename contains any `.`, it is used **as given**: `foo.bar` opens
  `foo.bar` (it does not look for `foo.bar.pool`); `dotted.` opens `dotted.`;
  `two.dots` fails when only `two.dots.pool` exists; `dotted.name` fails even
  though `dotted.name.pool` exists. `foo.bar` wins over `foo.bar.pool` when
  both exist.
* Existing files without `.pool` are never tried when the name has no dot
  (`noextfile` → looks for `noextfile.pool`).
* `""` tries `.pool`; `-` tries `-.pool`.
* `TEXINPUTS` is **not** searched for the pool file (tested with `TEXINPUTS`
  pointing at another directory containing `some.pool`; `some` failed). Only
  cwd-relative/absolute filename access is used. There is no stdin handling.

A failed open prints (stderr) the extended name, `: No such file or directory`,
CRLF, then `pooltype.exe: ` and stops — the latter ends with a space and **no
newline**. It is an OS/kpathsea diagnostic and must not be byte-compared across
environments. stdout is empty (the open happens before the 256-string header).
Exit 1.

## 2. Streams, exit codes, newline translation

* Normal success: everything on **stdout**; stderr empty; exit **0**.
* Pool errors: one `! ...` line on **stderr**, exit **1**; stdout still contains
  the 256-string header and any strings printed before the error (stdout is
  flushed at exit; compares exact in the goldens). The `!` messages carry no
  program-name prefix.
* Help/version: stdout; exit 0. Usage/unknown option: stderr; exit 1.
* On Windows both stdout and stderr are C text-mode streams: every `\n` the
  program emits becomes `\r\n`. Confirmed for stdout, stderr, help and version;
  no bare CR or LF occurs in any captured output. Input is **binary**
  (`resetbin`), so input line endings are not translated by the C runtime.
* Bytes 0x80–0xFF written to stdout are passed through unchanged; the CRT does
  not recode them (verified by `byte-map` and `high-bytes`). The only newline
  conversion is `\n` → `\r\n`.
* Field widths in `write` are ignored: the reference prints `0: "^^@"`,
  `...`, `99: ...`, `100: ...`, `1000: ...` and `(706 characters in all.)`
  without padding. `write(k:3)`, `write(s:3)`, `write(count:1)` all behave as
  plain decimal output. (Web2c/fixwrites does not honour Pascal widths here.)

## 3. Output of a successful run

For every input, including ones that later fail, stdout begins with the
synthesized strings 0–255, one per line:

```
<k>: "<rendering>"
```

`k` is unpadded decimal. Rendering for the first 256 strings (`xchr` is the
identity here):

| k | rendering |
| --- | --- |
| 0–31 | `^^` + chr(k+64), i.e. `^^@` … `^^_` (k=10 → `^^J`, 13 → `^^M`, 28 → `^^\`, 31 → `^^_`) |
| 32–126 | chr(k); `"` (34) is printed twice (`34: """"`) |
| 127 | `^^?` (the k<128 branch maps it to chr(127−64) = `?`) |
| 128–255 | `^^` + two **lowercase** hex digits: `^^80` … `^^9f`, `^^a0` … `^^ff` |

The 256 lines occupy 2901 bytes including CRLF. Their count contribution is
706 (32×3 + 95×1 + 3 + 128×4).

Then each pool string, in order, starting at number 256:

```
<number>: "<content with " doubled>"
```

Then `(<count> characters in all.)` and exit 0. `count` starts at 706 and adds
the **declared** length of each input string (quotes doubled on display and
control bytes do not change `count`; a failed short line has already added its
declared length, but no summary is printed on failure). Verified totals include
`tangle-tiny` 757, `manual-valid` 753, `byte-map` 960 and `high-bytes` 715; a
full TL `tex.pool` run ends at `1300: "output file name"` /
`(23476 characters in all.)` (1045 strings; not in the fixture set).

## 4. Text-file primitives (the important part)

Input is opened with `resetbin` (C `"rb"`), so it is a raw byte stream. The
algorithm uses only these primitives (`eof`, `eoln`, `read`, `read_ln`); there
is no line splitting. Source: `eofeoln.c` + `read(f,b) = (b)=getc(f)`.

* `eof(f)` — peeks one byte (getc then ungetc). True **only** when no byte
  remains (or the stream's EOF flag is set). It is false when the next byte is
  CR or LF. In particular, after reading a line's content and before `read_ln`,
  `eof` is false at the line terminator.
* `eoln(f)` — true iff the next byte is **CR (0x0D)**, **LF (0x0A)**, or EOF.
  Both CR and LF are line ends; CRLF yields true at the CR and the LF is then
  handled by `read_ln`. There is no "peek is undefined at EOF": EOF counts as
  end-of-line.
* `read(f,c)` — reads exactly one byte (`getc`), value 0..255; no EOL skipping
  or newline translation. Two reads in a row (`read(m); read(n)` in the C
  version) simply take the next two bytes, possibly crossing a line boundary
  or hitting EOF. At EOF `getc` returns −1, which lands in the `0..255`
  `text_char` as 255 (non-digit); e.g. the one-byte file `0` produces the
  two-digit prefix error, not a crash.
* `read_ln(f)` — consumes bytes until the first CR, LF, or EOF inclusive of
  that terminator. If the terminator was CR and the next byte is LF, the LF is
  consumed too (CRLF is one EOL). If the byte after CR is anything else, it is
  pushed back (`ungetc`) for the next line. A lone CR is a complete EOL. At
  EOF it consumes nothing. Importantly, `read_ln` starts wherever the previous
  reads left the pointer — it does not know about "lines" already consumed.
* `eof` after `read_ln` is true iff `read_ln` ended at EOF; if it ended at an
  EOL and more bytes follow, `eof` is false (it peeks the next byte).

Consequences, all observed:

* LF, CRLF and lone CR line endings all parse identically; they can be mixed
  in one file. `lf-valid`, `crlf-valid`, `cr-only-valid` have byte-identical
  stdout.
* No final newline:
  * A checksum line at EOF with no newline is fine: `03abc\n*123` accepted;
    bare `*` accepted.
  * A complete string line followed by EOF and no checksum: the string is
    printed, then `! POOL file contained no check sum`.
  * A too-short string line at EOF: EOF satisfies `eoln`, so
    `! That POOL line was too short`; e.g. `05ab` prints partial `256: "ab"`,
    `03` prints partial `256: ""`.
  * A string line with no EOL followed by more data: `read_ln` consumes all
    remaining bytes, so the following "line" is silently swallowed.
* Extra text after a string's declared length on the same line is ignored by
  `read_ln` (`03abcIGNORED` → `abc`). Only *short* lines are errors.
* `*` is a checksum only when it is the first byte read for a new line; a `*`
  later on a line is ordinary skipped text (`03abc*123` → no checksum found).
  A normal line whose content begins with `*` (`03*ab`) is fine, since `m`
  was `0` and `*` is read as content.
* Everything after the first `*` on the checksum line up to EOL is ignored:
  digits are not validated at all; `*123 trailing text ignored` and bare `*`
  are accepted. A trimmed pool with a stale checksum is accepted.
* **Bare-star absorption quirk:** the checksum branch has already read `m='*'`
  and `n` = the next byte before calling `read_ln`. If the line is exactly `*`
  + LF, `n` is that LF, so `read_ln` then consumes the *following* line as
  well. Hence `*\nX\n` is accepted (X is swallowed), `*\nX\nY` fails as junk
  (Y remains), and `*\n` alone is accepted. With `*\r\n`, `n` is CR and
  `read_ln` starts at the LF and stops there, so nothing is absorbed and
  `*\r\nX\n` is junk. Same for a bare `*` at EOF.
* After the checksum line's `read_ln`, any remaining byte is junk:
  `! There's junk after the check sum`. One extra blank line after a proper
  checksum line is junk; extra text *on* the checksum line is not.
* The initial empty-file check happens after the header is printed:
  a 0-byte file gives the header, then `! I can't read the POOL file.` on
  stderr, exit 1. A file containing only LF is not "empty": it gives the
  two-digit prefix error.

## 5. Parse algorithm, order of checks, errors

Source-faithful outline (after printing the 256-string header; `s = 256`;
`count = 706`):

```
if eof: abort("! I can't read the POOL file.")
repeat
  if eof: abort("! POOL file contained no check sum")
  m = read_byte(); n = read_byte()          # always two raw bytes
  if m != '*':
    if m not in '0'..'9' or n not in '0'..'9':
      abort("! POOL line doesn't begin with two digits")
    l = (m-'0')*10 + (n-'0')                 # 0..99
    write(s, ': "'); count += l
    for k = 1..l:
      if eoln: write_ln('"'); abort("! That POOL line was too short")
      c = read_byte(); write(xchr[xord[c]])
      if c == '"': write('"')               # double embedded quote
    write_ln('"'); s += 1
  else:
    xsum = true                              # n unused; rest of line skipped below
  read_ln()
until xsum
if not eof: abort("! There's junk after the check sum")
write_ln('(', count, ' characters in all.)'); exit 0
```

`abort` prints the message with `write_ln` to **stderr** and exits 1. Errors
observed and their exact stderr text (one CRLF line):

| trigger | stderr |
| --- | --- |
| 0-byte file | `! I can't read the POOL file.` |
| EOF at start of a later loop iteration, before `*` | `! POOL file contained no check sum` |
| first two bytes not two ASCII digits (and first not `*`) | `! POOL line doesn't begin with two digits` |
| `eoln` reached before `l` content bytes were read | `! That POOL line was too short` |
| bytes remain after the checksum line's `read_ln` | `! There's junk after the check sum` |

Note that "too short" writes the closing `"` and a newline to stdout before
failing, so stdout ends with e.g. `256: "ab"\r\n`. Prefix and no-checksum errors
are detected before printing anything for the offending line. `bad-prefix-*`
fixtures cover non-digits in either position, one-byte `0`, single digit + LF,
a blank line, 0x80 and a UTF-8 BOM (no BOM handling). The two-digit prefix
error aborts immediately, before `read_ln`, so nothing after the bad two bytes
matters; the too-short error aborts mid-line.

## 6. Character mapping (bytes 0..255)

With the Web2c change [10], `xchr[i] = chr(i)` for **all** 0..255 (no blanking
of 0..31 or 127..255). Initialization is:

```
for i := 0..255: xord[chr(i)] := 127      # invalid_code default
for i := 128..255: xord[xchr[i]] := i
for i := 0..126:  xord[xchr[i]] := i
```

so `xord` is the identity on 0..126 and 128..255, and `xord[127]` remains 127,
which is also the identity. **`invalid_code = 127` never substitutes anything**
in POOLtype: every input byte maps to itself, including 0x00–0x1F, 0x7F,
0x80–0xFF. There is no space conversion, no `^^` decoding, no locale/codepage
translation.

Input string content is rendered as `xchr[xord[c]]`, i.e. the raw byte, with
one exception: byte 0x22 (`"`) is printed twice. No escaping/transformation is
applied to control or high bytes (NUL, 0x1A Ctrl-Z, 0x7F, 0x80, 0xFF are all
emitted literally; see `high-bytes` / `byte-map`). `^` has no special meaning
in content (`^^41x` stays `^^41x`). CR (0x0D) and LF (0x0A) can never be string
content: `eoln` is checked before each content byte and triggers the too-short
error, so they cannot appear in stdout from content.

The first-256 display consequently differs from content: control bytes are
shown as `^^`-escapes there as described in §3 (0x7F as `^^?`, 0x80–0xFF as
`^^80`–`^^ff`). `byte-map` exercises every byte except CR/LF as content and
matches this mapping exactly.

## 7. Environment-specific diagnostics (do not byte-match in a port)

* `--help`/`--version` text (version numbers, email, copyright) — captured in
  `cli/` for this build only.
* Usage errors: `pooltype: ...` / ``Try `pooltype --help' ...`` use the program
  name; unknown-option diagnostics include full `argv[0]`
  (`C:\texlive\2026\bin\windows\pooltype.exe: unrecognized option ...`).
* Missing-file diagnostic: `<name>: No such file or directory\r\npooltype.exe: `
  (trailing space, no final newline; name printed as given after extension
  logic; second part comes from the CRT/kpathsea and may vary).
* The reference prints error text only; no banner/log to stdout on normal runs.
  Our captures saw no kpathsea config warnings; other installations might.
* On a Unix build the same program would emit LF instead of CRLF, so the CRLF
  in these goldens is Windows-specific. (This report and the fixtures target
  the Windows reference.)

## 8. Suggestions for the Rust runtime and tests

1. **Do not use `BufRead::lines()` / pre-split input.** Implement a byte cursor
   with exactly these operations: peek/get byte, `eof()` (no byte remains),
   `eoln()` (next is CR, LF, or EOF), `readln()` (consume through CR/LF/EOF,
   CRLF as one, unget non-LF after CR). Then transcribe the loop in §5. The
   bare-star absorption and the "extra text after declared length is silently
   eaten" behaviour fall out of this; line-splitting helpers will get them
   wrong. If you do pre-split, reproduce those two quirks explicitly.
2. Read **two raw bytes unconditionally** (`m`, `n`), before deciding anything.
   EOF in `n` should behave as the non-digit 255, not as a special error path
   that skips the normal prefix check.
3. Check `eoln` before each content byte, not after. At EOF it is true; that
   is the "too short" trigger for a file without a final newline. Print the
   closing `"` + newline to stdout before writing the error, as the reference
   does. Flush/compare stdout even for failing runs: it includes the 2901-byte
   header and all completed/partial lines.
4. Print the header before checking the first `eof` (empty file still gets it),
   but open the file before the header (missing file gets no stdout).
5. `write`/`writeln` integer widths are ignored by the reference. Either drop
   `:3` field widths from the Pascal source or make the runtime's integer write
   ignore width. `count` starts at 706, not 0.
6. Character handling is the identity for all 256 bytes on input; only `"` is
   doubled on output. Do not map high bytes to 127/space and do not `^^`-escape
   user content. Handle I/O as bytes, not `String`/UTF-8.
7. Newlines: the Windows reference emits CRLF on stdout and stderr. If tests
   compare raw bytes on Windows, the port must emit `\r\n` for every line
   (including help/usage/error messages) or the harness must deliberately
   normalize line endings; the goldens here are unnormalized CRLF.
8. `--help`/`--version` and OS diagnostics are the reference's own text; a port
   should define its own and tests should only assert exit status/streams for
   `observations/` cases (manifest `match=info`). All root goldens and `cli/`
   are byte-exact for this TL2026 Windows build.
9. Filename handling to mirror if CLI parity matters: append `.pool` only when
   the basename has no `.`; no `TEXINPUTS` lookup; one positional arg; help and
   version act in encounter order and exit 0; usage errors exit 1 with empty
   stdout.

Fixture recap: 34 root content goldens (14 valid + 20 malformed), 2 CLI
goldens, 21 observations; `manifest.tsv` in `tests/fixtures/pooltype/` lists
argv/cwd/expected files for each. The highest-value differential cases are
`byte-map`, `manual-valid`, the `crlf-valid`/`cr-only-valid` trio, the
`star-bare-*` quirk cases, `line-too-short-*`, `junk-after-checksum-*`, and
`checksum-no-final-newline`.
