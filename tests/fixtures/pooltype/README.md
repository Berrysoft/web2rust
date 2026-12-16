# POOLtype reference fixtures

Golden fixtures captured from the TeX Live 2026 Windows reference binary:

```
C:\texlive\2026\bin\windows\pooltype.exe
POOLtype 3.0 (TeX Live 2026), kpathsea version 6.4.2
```

Captured 2026-12-16 on Windows (NT 10.0.26340) with a .NET
`System.Diagnostics.Process` that reads `StandardOutput.BaseStream` and
`StandardError.BaseStream` into byte buffers (stdin redirected and closed) and
writes those bytes with `File.WriteAllBytes`. Nothing is decoded, re-encoded, or
normalized. A sample of captures was cross-checked against Python
`subprocess` raw bytes and matched.

**Byte-exactness warning:** on this platform the reference's stdout and stderr
are in C text mode, so every `\n` it emits becomes `\r\n` (`0d 0a`). All
`.stdout`/`.stderr` files here therefore use **CRLF** line endings. There are no
bare CR or bare LF bytes anywhere in the captured outputs (checked). Input files
are deliberately mixed: mostly LF, with separate CRLF and CR-only fixtures.

## Layout

```
manifest.tsv                 machine-readable list of all 57 captured cases
README.md                    this file
tangle-tiny.web              provenance for tangle-tiny.pool
<name>.pool                  input (34 fixtures at this level)
<name>.stdout                exact stdout bytes
<name>.stderr                exact stderr bytes
<name>.exit                  exit status text: "0" or "1", no trailing newline
cli/help.{stdout,stderr,exit}     exact --help capture
cli/version.{stdout,stderr,exit}  exact --version capture
observations/                invocation/OS-diagnostic captures (documentation)
observations/dir.with.dot/tiny.pool   input used only by path-with-dot
```

`manifest.tsv` columns (tab-separated):

| column | meaning |
| --- | --- |
| `id` | case name |
| `kind` | `golden` (root pool fixture), `cli` (help/version), `observation` |
| `match` | `exact` = valid for byte-exact comparison; `info` = reference observation only |
| `cwd` | working directory relative to this fixture directory (`.` = here) |
| `argv` | JSON array of arguments passed after the program name |
| `stdout`, `stderr`, `exit` | capture files, relative to this directory |
| `description` | what the case tests |

The root-level pairs are the primary goldens: run from this directory with
`argv = ["<name>.pool"]` and compare `stdout`, `stderr`, and `exit` as raw bytes.
`cli/` and `observations/` need the `cwd`/`argv` columns because their command
line differs from the default. In particular
`observations/dir.with.dot/tiny.pool` is an *input for an observation*, not a
standalone `<name>.stdout` fixture.

`.exit` is the decimal exit code written with no newline (`0` or `1`).

## Valid fixtures (34–57: exact goldens)

Every valid run prints the synthesized 256-string header first (2901 bytes),
then one line per input string, then `(<count> characters in all.)` and exits 0
with empty stderr.

| fixture | input | expected |
| --- | --- | --- |
| `tangle-tiny` | Genuine TANGLE 4.6 output from `tangle-tiny.web`: 5 preprocessed strings, checksum `*029682059` | success; strings 256–260; `(757 characters in all.)` |
| `tex-trimmed` | First 20 string lines of TL2026 `tex.pool` + original `*504454778` checksum line | success; strings 256–275; `(1122 characters in all.)` |
| `manual-valid` | Handcrafted: empty string, quotes, backslash, `*ab`, literal `^^41x`, trailing space, TAB, digits; a line with extra text after its declared length; `*123` | success; strings 256–265; `(753 characters in all.)` |
| `lf-valid` | `00`, `05hello`, `03a"b` with LF endings | success; `(714 characters in all.)` |
| `crlf-valid` | Same strings with CRLF endings | stdout/stderr/exit identical to `lf-valid` |
| `cr-only-valid` | Same strings with lone-CR endings | stdout/stderr/exit identical to `lf-valid` |
| `byte-map` | All bytes 0x00–0xFF except CR/LF as string content (lengths 98, 99, 57; 3 strings) | success; `(960 characters in all.)`; identity mapping, only `"` doubled |
| `high-bytes` | Strings `7f 80 ff`, `61 00 62`, `61 1a 62` | success; `(715 characters in all.)`; no `invalid_code` substitution |
| `declared-length-shorter-than-line` | `03abcIGNORED\n*123\n` | success; string 256 is `abc`; suffix ignored by `read_ln` |
| `checksum-no-final-newline` | `03abc\n*123` (no newline after checksum) | success; `(709 characters in all.)` |
| `checksum-bare-star-eof` | Single byte `*` at EOF | success; `(706 characters in all.)` |
| `checksum-same-line-junk` | `*123 trailing text ignored\n` | success; 706; digits and trailing text after `*` are ignored |
| `star-bare-lf-absorbs-next-line` | `*\nX\n` | success; 706; `read_ln` swallows the following line (quirk, see notes) |
| `dotted.name` | `00\n*1\n`; filename basename contains a dot | success; 706; run as `dotted.name.pool` (see observations) |

## Malformed fixtures (exact goldens)

All of these exit 1, write one `! ...` message to stderr, and leave the stdout
header (2901 bytes) plus whatever partial string output had already been
produced. The header is printed before any pool parsing.

| fixture | input | stderr (without CRLF) |
| --- | --- | --- |
| `empty` | 0-byte file | `! I can't read the POOL file.` |
| `newline-only` | `\n` | `! POOL line doesn't begin with two digits` |
| `no-checksum-eof` | `03abc\n` | `! POOL file contained no check sum` (stdout has string 256) |
| `no-checksum-no-final-newline` | `03abc` | `! POOL file contained no check sum` (stdout has string 256) |
| `bad-prefix-alpha` | `xxabc\n` | `! POOL line doesn't begin with two digits` |
| `bad-prefix-second-char` | `1aabc\n` | `! POOL line doesn't begin with two digits` |
| `bad-prefix-single-byte` | `0` (EOF before second char) | `! POOL line doesn't begin with two digits` |
| `bad-prefix-single-digit-line` | `0\n` | `! POOL line doesn't begin with two digits` |
| `bad-prefix-blank-line` | `03abc\n\n*123\n` | `! POOL line doesn't begin with two digits` (stdout has string 256) |
| `bad-prefix-high-byte` | `\x8003abc\n` | `! POOL line doesn't begin with two digits` |
| `bad-prefix-utf8-bom` | `\xef\xbb\xbf03abc\n` | `! POOL line doesn't begin with two digits` (no BOM handling) |
| `line-too-short-lf` | `05ab\n*123\n` | `! That POOL line was too short`; stdout has partial `256: "ab"` + CRLF |
| `line-too-short-crlf` | `05ab\r\n*123\r\n` | same as `line-too-short-lf` (CR is an EOL) |
| `line-too-short-eof` | `05ab` (EOF) | `! That POOL line was too short`; partial `256: "ab"` |
| `line-too-short-digit-only` | `03` (EOF right after length) | `! That POOL line was too short`; partial `256: ""` |
| `junk-after-checksum-line` | `03abc\n*123\nZ\n` | `! There's junk after the check sum` (stdout has string 256) |
| `junk-after-checksum-extra-newline` | `*123\n\n` | `! There's junk after the check sum` |
| `star-bare-lf-two-following-lines` | `*\nX\nY` | `! There's junk after the check sum` (`X\n` was absorbed, `Y` remains) |
| `star-bare-crlf-does-not-absorb` | `*\r\nX\n` | `! There's junk after the check sum` (CRLF does not absorb) |
| `star-not-at-line-start` | `03abc*123\n` | `! POOL file contained no check sum` (stdout has string 256) |

## CLI goldens

| case | argv | result |
| --- | --- | --- |
| `help` (`cli/help.*`) | `--help` | stdout 262 bytes, stderr empty, exit 0 |
| `version` (`cli/version.*`) | `--version` | stdout 347 bytes, stderr empty, exit 0 |

Both texts mention the TL2026/kpathsea versions (and the help text says
`-help`/`-version`), so they are reference-build-specific; see notes for what a
port should and should not promise.

## Observations (`observations/`, `match=info`)

These are documentation captures. Diagnostic text contains the program name,
absolute argv[0] path, or Windows/kpathsea wording and is **not** suitable for
strict byte comparison against another implementation. The successes are
deterministic and duplicate other goldens as noted.

| id | argv (cwd = fixture dir unless noted) | observation |
| --- | --- | --- |
| `no-args` | *(none)* | stdout empty; stderr `pooltype: Need exactly one file argument.` + `Try \`pooltype --help' ...`; exit 1 |
| `two-args` | `tangle-tiny.pool tangle-tiny.pool` | same "Need exactly one file argument." diagnostic; exit 1 |
| `unknown-option` | `--bogus` | stderr includes full argv[0] path `C:\texlive\2026\bin\windows\pooltype.exe: unrecognized option \`--bogus'` + Try line; exit 1 |
| `unknown-single-dash-option` | `-bogus` | same shape with `-bogus`; exit 1 |
| `missing-file` | `no-such-file` | tries `no-such-file.pool`; stderr `no-such-file.pool: No such file or directory\r\npooltype.exe: ` (ends with space, no newline); stdout empty; exit 1 |
| `missing-file-explicit` | `no-such-file.pool` | same diagnostic for the explicit name |
| `empty-arg` | `""` | tries `.pool`; OS diagnostic; exit 1 |
| `dash-arg` | `-` | `-` is a filename, not stdin: tries `-.pool`; OS diagnostic; exit 1 |
| `no-extension` | `tangle-tiny` | `.pool` appended; stdout identical to `tangle-tiny.stdout`; exit 0 |
| `path-with-dot` | `observations/dir.with.dot/tiny` | dot in *directory* does not stop extension handling: `.../tiny.pool` is opened; success, stdout = `tangle-tiny.stdout` |
| `path-with-dot-explicit` | `observations/dir.with.dot/tiny.pool` | success; stdout = `tangle-tiny.stdout` |
| `dotted-basename-no-append` | `dotted.name` | basename has a dot, so `.pool` is **not** appended; opens `dotted.name` (missing) even though `dotted.name.pool` exists; stderr `dotted.name: No such file or directory\r\npooltype.exe: `; exit 1 |
| `dotted-basename-explicit` | `dotted.name.pool` | success; stdout = `dotted.name.stdout` |
| `single-dash-help` | `-help` | identical to `cli/help.stdout`; exit 0 |
| `single-dash-version` | `-version` | identical to `cli/version.stdout`; exit 0 |
| `abbrev-version` | `--vers` | unambiguous abbreviation accepted: same as `--version`; exit 0 |
| `help-extra-arg` | `--help tangle-tiny.pool` | help printed, exit 0 (extra argument ignored) |
| `help-after-file` | `tangle-tiny.pool --help` | GNU permutation: help printed, exit 0 |
| `version-before-help` | `--version --help` | first action wins: version, exit 0 |
| `help-before-version` | `--help --version` | first action wins: help, exit 0 |
| `double-dash-separator` | `-- tangle-tiny.pool` | file processed normally; stdout = `tangle-tiny.stdout`; exit 0 |

Other observed behaviour (documented in `notes/pooltype-reference.md`, no
fixture files): absolute paths and `./name` work; `TEXINPUTS` is **not**
searched; `dotted.` is opened as-is; `noextfile` existing without an extension
is ignored in favour of `noextfile.pool`; `--bogus=1` is reported as an unknown
option; `--help`/`--version` after other options act in order encountered.

## Provenance of the real inputs

* `tangle-tiny.web` is the complete source. In a scratch directory run
  `tangle tangle-tiny.web` with TANGLE 4.6 (TeX Live 2026). It prints
  `5 strings written to string pool file.` and writes `tangle-tiny.pool`
  (77 bytes total, ending in TANGLE's checksum line `*029682059`) plus a `.p`
  file. Only the `.web` and `.pool` are kept here. The five strings are
  `hello, pool` (11),
  `a"b` (3), `quote " inside` (14), `@literal` (8), `trailing space ` (15);
  the `@@` in the WEB source becomes one `@`; a single-character preprocessed
  string (`"x"`) produces no pool entry.
* `tex-trimmed.pool` is `head -n 20` of
  `C:\Users\Straw\AppData\Local\Temp\tex-research\tangletest\tex.pool`
  (the TANGLE output for TeX), byte-for-byte, followed by its original final
  line `*504454778` (the checksum digits are not verified by POOLtype).
  `tex.pool` is not copied in full.

## Notes for comparing a Rust port

* Compare raw bytes. On Windows the reference emits CRLF; a Rust program using
  `println!`/`writeln!` writes LF only. Either make the runtime translate output
  newlines to CRLF on Windows or compare after a deliberate, documented
  normalization — the goldens themselves are unnormalized.
* Do not compare `observations/*.stderr` byte-for-byte across implementations
  (program name/path, kpathsea and OS wording). The `match` column is `info`
  for all observations for this reason.
* Error cases still have meaningful stdout goldens (header and partial string
  output). Compare stdout, stderr and exit for them.
* The most surprising rule is that the reference reads two bytes, then calls
  `read_ln`, so a checksum line that is just `*\n` swallows the next line, and
  text after a string's declared length is silently discarded. See the `star-*`
  and `declared-length-shorter-than-line` fixtures and the notes.
