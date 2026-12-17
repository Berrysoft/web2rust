# Knuth WEAVE: active Pascal subset, TeX Live changes, and Rust target brief

This note audits the Pascal program TANGLE emits for `weave.web` and what a
Rust WEAVE target needs.  It is written for the `web2rust` front end, code
generator and runtime, and is independent of the Web2c C adaptation.

> **后记（性能优化）**：文中的生成 Rust 大小/行数（如 `weave.rs` 455,541 B /
> 9,266 行）与“`write_newline` 每行刷新 stdout”记录的是优化前状态。随后 runtime
> 改为仅在交互终端逐行刷新、输入 `Rc<[u8]>` 共享、输出文件 64 KiB 缓冲，emitter
> 增加了 CFG 单前驱链合并；当前大小/哈希见 README，性能数据见
> [`performance.md`](performance.md)。WEAVE 行为与参考逐字节输出保持不变。

**Inputs and snapshot.**  Raw `weave.p` was generated in a temp directory with
our Tangle (`target\debug\tangle.exe weave.web - raw-weave.p`): 93,570 bytes,
1,586 lines.  The TeX Live-C-adapted program was generated the same way with
`web2cweb\weave.ch`: 97,528 bytes, 1,640 lines.  Both were generated **only
in temp** (`C:\Users\Straw\AppData\Local\Temp\weave-analysis\`).

While this audit was running, other agents added forward-declaration support
and the first Weave target pieces.  At the end of the audit the tree also
contains `changes/weave.ch` (11,705 bytes), `build/weave.p` (95,285 bytes),
`TargetKind::Weave` / `CliMode::Weave`, and `targets/weave`.  I verified that
`build/weave.p` is exactly `tangle.exe weave.web changes/weave.ch`, that it
compiles (452,421-byte Rust), and that the resulting `target\debug\weave.exe`
matches TeX Live on normal runs.  Those observations are marked "snapshot" below;
the source census is of raw `weave.p` and is independent of the in-flight
code.  The main remaining gap found in the snapshot is the fatal-error path
(section 3.5).

---

## 0. Bottom line

* **Start from raw `weave.p` (93,570), not the C-adapted TL `weave.p` (97,528).**
  Raw parses cleanly.  With a small Rust-target change file it compiles without
  any new Pascal language feature.  The TL-adapted file is not a self-contained
  Pascal program: it needs C headers/help glue and fails immediately at parse
  (`nil`).
* The current `changes/weave.ch` is the right shape: raw `weave.web` plus TeX
  Live's *algorithmic/behavioral* hunks and minimal host adaptations (no
  getopt, kpathsea, C stdio or C types).  It generates a 95,285-byte program
  that already matches TeX Live byte-for-byte on `pooltype.web` and `weave.web`.
* Remaining fixes in the snapshot: **fatal errors** (`fatal_error` writes the
  message to stderr and `jump_out` prints the job-history line before exiting;
  the current generated program writes the message to stdout and omits the
  history line), and the known port-specific **help/version** differences.
  Details in 3.5.
* Runtime shape: a third `CliMode`/`TargetKind` for WEAVE; inputs
  `webfile,changefile` and one output `texfile`; options `-x` and `-p`; default
  change file empty; `.tex` naming; stdout CRLF; `.tex` LF; no stdin, no `.idx`,
  no TeX library.

---

## 1. Census of raw `weave.p`

(All counts are over the active token stream with `{...}` comments and string
literals stripped.  Line references are raw `weave.p` in the temp directory.)

### 1.1 Program shape, constants, types

`program WEAVE(webfile,changefile,texfile); label 9999;`
Three file parameters, no `input`/`output`.  One main label, `9999`.
Sections are normal order: `const`, `type`, `var`, top-level routines, main
body.  There are **no nested routines**, no local arrays/records/files (all
locals are scalar), and no local constants/types.

**13 constants** (all plain decimal; no expressions):

| name | raw value | TL value |
|---|---:|---:|
| `maxbytes` | 45000 | 65535 |
| `maxnames` | 5000 | 10239 |
| `maxmodules` | 2000 | 4000 |
| `hashsize` | 353 | 8501 |
| `bufsize` | 100 | 1000 |
| `longestname` | 400 | 10000 |
| `longbufsize` | 500 | `bufsize+longestname` (11000) |
| `linelength` | 80 | 80 |
| `maxrefs` | 30000 | 65535 |
| `maxtoks` | 30000 | 65535 |
| `maxtexts` | 2000 | 10239 |
| `maxscraps` | 1000 | 10000 |
| `stacksize` | 200 | 2000 |

**9 named types** in raw:

```
ASCIIcode = 0..255                  textfile = packed file of char
eightbits = 0..255                  sixteenbits = 0..65535
namepointer = 0..maxnames           xrefnumber = 0..maxrefs
textpointer = 0..maxtexts           mode = 0..1
outputstate = record endfield: sixteenbits;
                      tokfield: sixteenbits; modefield: mode end
```

Two record shapes occur: named `outputstate` (3 scalar fields) and an
**anonymous record** used as the element of `xmem`
(`numfield, xlinkfield: sixteenbits`).  `stack` is an array of `outputstate`.
All fields are scalars; records are trivially copyable.

### 1.2 Globals (82 variable names, 77 declarations)

82 global names = **24 arrays + 4 file variables + 54 scalars/one record**.
No pointers, sets, reals, strings, or arrays of pointers.  All arrays are
fixed-size and all are globals; there are no local arrays.

**Files (4):**

| variable | role | accesses in raw source |
|---|---|---|
| `termout` | terminal output; **not** a program parameter | `write` 94 sites, `writeln` 79, `break` 3 (all flush); `rewrite(termout,'TTY:')`; never read |
| `webfile` | input parameter 1 | `reset` in `openinput`; read via `inputln`; reset again for pass 2 |
| `changefile` | input parameter 2 | same; reset in `openinput` (always; no conditional open) |
| `texfile` | output parameter 3 | `rewrite(texfile)` in `initialize`; `write` 3 sites + `writeln` 1 site; never read |

WEAVE reads its input **twice**: `PhaseI` and `PhaseII` both call
`resetinput -> openinput`, which does `reset(webfile); reset(changefile);`.
So the input `TextFile`s must be rewindable across two full passes.
`rewrite(termout,'TTY:')` and `rewrite(texfile)` occur in `initialize`, and
`initialize` runs before `PhaseI`/`openinput`: the `.tex` file is created and
truncated before the input is opened (a missing web file therefore leaves an
empty `.tex`; this matches the reference and the current runtime).

**Arrays (24 variables):**

| array | declaration / entries | notes |
|---|---|---|
| `xord` | `array[char] of ASCIIcode` (256) | indexed by char: `xord[chr(i)]`, `xord[f^]` |
| `xchr` | `array[ASCIIcode] of char` (256) | indexed by integer |
| `buffer` | `[0..longbufsize]` (501 raw / 11001 TL) | line buffer; sentinels `buffer[limit]`, `buffer[limit+1]`, `buffer[limit+2]` |
| `bytemem` | **2-D** `[0..1,0..maxbytes]` (2 x 45001 raw; 3 x 65536 TL) | packed byte storage, bank `p mod 2` (raw) / `mod 3` (TL) |
| `bytestart`, `link`, `ilk`, `xref` | `[0..maxnames]` (5001 each) | name table |
| `byteptr` | `[0..1]` (2 raw; 3 TL) of `0..maxbytes` | per-bank fill pointer |
| `changedmodule` | `[0..maxmodules]` of boolean (2001) | packed |
| `xmem` | `[xrefnumber]` of anonymous packed record (30001) | 2 fields; access `xmem[q].numfield`, `.xlinkfield` |
| `tokmem` | `[0..maxtoks]` (30001) of sixteenbits | packed token memory |
| `tokstart` | `[textpointer]` (2001) | token starts |
| `hash` | `[0..hashsize]` (354) | |
| `modtext` | `[0..longestname]` (401) | |
| `changebuffer` | `[0..bufsize]` (101) | |
| `outbuf` | `[0..linelength]` (81) | TeX output line buffer |
| `dig` | `[0..4]` of `0..9` | digit scratch |
| `cat`, `trans` | `[0..maxscraps]` (1001 each) | scrap classes / trans values |
| `stack` | **`[1..stacksize]`** (200) of `outputstate` | one-based, array of records |
| `bucket` | `array[ASCIIcode]` (256) of namepointer | char-indexed |
| `blink` | `[0..maxnames]` (5001) | |
| `collate` | `[0..229]` (230) | |

Only `stack` has lower bound 1; `bucket` has char index; the rest are 0-based
integer subranges.  There is one 2-D array in raw (`bytemem`, written as
`array[0..1,0..maxbytes]` and lowered to nested `array` in the AST).  Valid
runs do not rely on range checks.  `xord` has deliberate sentinel entries and
`buffer` uses up to `limit+2`; do not shrink declared bounds.

**54 scalar/record globals** (all simple integers/booleans/subranges; one
`curstate: outputstate`):

```
history:0..3; phaseone,phasethree:boolean; nameptr:namepointer;
modulecount:0..maxmodules; changeexists:boolean; xrefptr:xrefnumber;
xrefswitch,modxrefswitch:0..10240; textptr:textpointer; tokptr:0..maxtoks;
idfirst,idloc:0..longbufsize; curname:namepointer; ii,line,otherline,templine:integer;
limit,loc:0..longbufsize; inputhasended,changing,changepending:boolean;
changelimit:0..bufsize; curmodule:namepointer; scanninghex:boolean;
nextcontrol:eightbits; lhs,rhs:namepointer; curxref:xrefnumber;
outptr:0..linelength; outline:integer; pp,scrapbase,scrapptr,loptr,hiptr:0..maxscraps;
curstate:outputstate; stackptr:0..stacksize; saveline:integer; saveplace:sixteenbits;
thismodule:namepointer; nextxref,thisxref,firstxref,midxref:xrefnumber;
kmodule:0..maxmodules; nextname:namepointer; c:ASCIIcode; h:0..hashsize;
curdepth:eightbits; curbyte:0..maxbytes; curbank:0..1; curval:sixteenbits
```

TL adds `inmodulename:boolean`, `noxref,pdfoutput:cinttype`,
`webname,chgname,texname:constcstring` (system globals) and removes `termout`.

### 1.3 Routines, functions, parameters, returns

**55 distinct routines** (41 procedures, 14 functions).  There are 56
`procedure`/`function` headers because `procedure makeoutput; forward;` is
declared once and defined once.  That is the only active `forward`; the other
`forward` in the file is inside the commented-out `debughelp`.

* `outputPascal` calls `makeoutput` (defined later) and `makeoutput` calls
  `outputPascal`: the forward is needed for **mutual recursion**.  There are
  also direct recursive routines (`modcheck`, `modprint`).
* No nested routines; no routine parameters/returns of array, record, or file
  value (the one file parameter is `var`).
* **29 parameters total: 28 value + 1 `var`.**  The only `var` parameter is
  `function inputln(var f:textfile):boolean`.  Parameter type counts:
  `eightbits` 9, `namepointer` 7, `sixteenbits` 5, `integer` 3, `boolean` 2,
  `textfile` 1, `ASCIIcode` 1, `textpointer` 1.  Up to 4 parameters occur
  (`sq(j:sixteenbits; k,c:eightbits; d:integer)`).
* **14 functions' return types**:
  * `boolean`: `inputln`, `linesdontmatch`
  * `namepointer`: `idlookup(t:eightbits)`, `modlookup(l:sixteenbits)`,
    `prefixlookup(l:sixteenbits)`
  * `eightbits`: `controlcode(c:ASCIIcode)`,
    `skipTeX`, `skipcomment(bal:eightbits)`, `getnext`, `copyTeX`,
    `copycomment(bal:eightbits)`, `getoutput`
  * `textpointer`: `translate`, `Pascaltranslate`
  (`textpointer` results are the only function return types not seen in
  Tangle's active source; they are ordinary 0..maxtexts subranges.)
* **41 procedures** include `error`, `jumpout`, `initialize`, `openinput`,
  `PhaseI`, `PhaseII`, the parsing/output pipeline (`Pascalparse`,
  `outerparse`, `makeoutput`, `outputPascal`, `translate`, `reduce`/`sq`,
  `fivecases`, `alphacases`, `easycases`, `subcases`, `Pascalxref`,
  `outerxref`), and index/output helpers (`outmod`, `outname`, `finishline`,
  `breakout`, `flushbuffer`, `footnote`, `unbucket`, `modprint`, ...).
* All function results are assigned to the function's own name and every
  normal return defines the result; no `exit`/`return` statement and no
  reading of a result variable.  Same convention as Tangle.

**Compared with Tangle's active source:** Tangle had 31 top-level routines,
no active forward and no recursion.  WEAVE adds the active forward/mutual
recursion and self-recursion, 4-parameter routines, `textpointer` returns, and
an array of anonymous records.  2-D arrays, arrays of records, `var textfile`
parameters, char-indexed arrays, `goto` CFG, `case` with `others`, and function
result-name assignment were already present in Tangle.  **No** sets, pointers,
`nil`, `with`, `in`, reals, `new`/`dispose`, nested routines, local
array/record/file declarations, `forward` beyond `makeoutput`, or exception-like
constructs occur in raw `weave.p`.

### 1.4 Statements, control flow, labels, gotos

Token counts in the active stream:

| construct | count | notes |
|---|---:|---|
| `if` / `then` / `else` | 547 / 547 / 130 | `else` always single-statement, nesting by grammar |
| `for` | 37 | 36 `to`, 1 `downto`; bounds arbitrary expressions; zero-iteration cases exist |
| `while` | 57 | includes many `while true do ... goto` idioms |
| `repeat ... until` | 21 / 21 | body may exit via `goto` |
| `case` | 15 | 13 `others` arms, 2 cases exhaustive without `others`; arms may be empty, `begin...end`, contain `goto`/nested case |
| `goto` | **123** | 122 intra-routine + **1 non-local** (`jumpout`: `goto 9999`) |
| `label` declarations | 26 sections | 25 routines have labels + main `label 9999`; 35 local label values + `9999` |

Labels are routine-local and heavily reused across routines; label numbers are
not globally unique.  `9999` is declared in the main block and is the target of
the only non-local goto (`jumpout`, line 71).  Labels appear inside `case` arms,
loops and `if`s; `goto` is used for reswitching (including jumps to a label
before a `case` or function head), loop exits, and forward exits from `case`
and from a `for` body.  This is the same CFG-lowering situation Tangle already
supports, only with 123 jumps.  Raw WEAVE has no other global label target.

Operators: `and` 56, `or` 54, `not` 51 (short-circuit is required; guard
expressions read arrays conditionally), `div` 2, `mod` 14, no `/`, no `xor`,
no `in`, no real arithmetic.  All integer literals are at most 65535.

### 1.5 Builtins actually called

Counts of call tokens in raw `weave.p`:

| builtin | calls | sites / arguments |
|---|---:|---|
| `write` | 97 | first arg `termout` 94, `texfile` 3 |
| `writeln` | 80 | `termout` 79, `texfile` 1 |
| `break` | 3 | `break(termout)` only (legacy flush, not loop break) |
| `reset` | 2 | `reset(webfile); reset(changefile)` in `openinput` (executed in both passes) |
| `rewrite` | 2 | `rewrite(termout,'TTY:')`, `rewrite(texfile)` |
| `get` | 2 | only on `f` in `inputln` |
| `readln` | 1 | only `readln(f)` in `inputln` |
| `eof` / `eoln` | 1 / 2 | only `eof(f)` / `eoln(f)` in `inputln` |
| `chr` | 1 | `xord[chr(i)]` in `initialize` |
| `abs`, `ord`, `read`, `halt` | 0 | — |

`f^` occurs once (`xord[f^]` in `inputln`); there are no pointer types.
No `read` and no write to stderr in raw.  All widths are absent or `:1`
(non-negative integers); the subset can continue ignoring widths.  After the
change file maps `termout` to `output`, `break(output)` becomes a stdout flush
and `write(output,...)`/`writeln(output,...)` the terminal stream.

### 1.6 Terminal, stdin, files, TeX specifics

* **No stdin and no interactive terminal input:** WEAVE says "there is no input
  from the terminal"; `term_in`/`debug_help` exist only in commented debug
  code.  Do not add a stdin primitive for WEAVE.
* **Only one output file: `.tex`.** There is **no `.idx` file** in WEAVE 4.5 /
  TeX Live 2026.  The index, module-name list and table of contents are
  generated as TeX text inside the `.tex` file.  Reference `weave.exe` on both
  `pooltype.web` and `weave.web` creates only the `.tex`.  "Writing the
  index..." is a stdout progress line.
* The `.tex` output starts with the line `\input webmac` (the literal
  `write(texfile,'\input webma')` followed by the `c` already in `outbuf`;
  TL `-p` writes `\input pwebmac`).  The body goes through `outbuf` with
  80-character line wrapping; the index TOC/name list follows, and the file
  ends with the `\con` line.  This is all ordinary byte output.  No TeX engine
  or TeX library is needed.
* Terminal progress messages (`*1*4*12...`, `Writing the output file...`,
  `Writing the index...Done.`) go to `termout` -> stdout.  Error location
  messages go to stdout in raw; TL's `fatal_error` message goes to **stderr**
  (see 3.5).
* File newlines: `.tex` is written as bytes with LF; stdout uses host newline
  (CRLF on Windows).  Current `TextFile`/`Session` implement exactly that and
  matched the reference `.tex` byte-for-byte.
* `2-D` `bytemem` and `curbank`/`w` use `p mod 2` raw vs `p mod 3` TL; the
  index encoding constants (`10240`, `51200`, ...) are otherwise unchanged.

---

## 2. Raw `weave.p` vs TL-changed `weave.p` and the TL `weave.ch`

### 2.1 What the C-adapted TL program looks like

Applying the supplied `weave.ch` (`C:\Users\Straw\AppData\Local\Temp\tex-research\web2cweb\weave.ch`,
25,519 bytes, 64 `@x/@y/@z` hunks) with our Tangle gives 97,528 bytes / 1,640
lines.  It is not compilable by this subset and is not intended to be; it
depends on Web2c's C headers and helper layer:

* system/CLI: `parsearguments` with `getoptstruct`, `getoptlongonly`, `argc`,
  `argv`, `optind`, `cmdline`, `strcmp`, `chartostring`, `extendfilename`,
  `basenamechangesuffix`, `kpsesetprogramname`, `kpseopenfile`,
  `kpsewebformat`, `usage`, `usagehelp`, `WEAVEHELP`, `printversionandexit`,
  `uexit`, `exit`, `stderr`, `stdout`, `fflush`, `nil`, `addressof`,
  `cinttype`, `constcstring`, `versionstring`, plus undefined `WEAVEHELP` /
  help/version glue that is not in the supplied ch alone;
* C I/O aliases: `getc(f)` / `vgetc(f)` instead of `f^` / `get(f)`;
  `stdout`/`stderr` instead of `term_out`; `fflush(stdout)` instead of
  `break(term_out)`; files declared `textfile = packed file of ASCIIcode`
  (the `[2.12] text_char == ASCII_code` hunk; our codegen supports only
  `file of char`);
* system globals `webname,chgname,texname:constcstring`,
  `noxref,pdfoutput:cinttype`, `inmodulename:boolean`;
* actual TL behavior: capacities (`maxbytes=65535`, `maxnames=10239`,
  `maxmodules=4000`, `hashsize=8501`, `bufsize=1000`, `longestname=10000`,
  `maxrefs=maxtoks=65535`, `maxtexts=10239`, `maxscraps=10000`,
  `stacksize=2000`, `longbufsize=bufsize+longestname`), expected `ww=3`,
  8-bit `xchr` identity, `no_xref` early return / index omission,
  `pdf_output` `\input pwebma`, `in_module_name` get_line guard, `%` break
  fix, `reduce`/`squash` k=0 and k=1 fixes, `verbatim` rejection in TeX text,
  exit status/history/final newline.

Direct compile results: **raw `weave.p` parses and, after the termout fix,
reaches codegen; TL `weave.p` fails at the parser**:
`error: expected an expression, found 'nil'` at 85:21
(`usagehelp(WEAVEHELP,nil);`).  Even if `nil` were handled, the 54 TL-only
identifiers include `getoptstruct`, `addressof`, `kpse*`, `stdout`, `stderr`,
`getc`, `vgetc`, `fflush`, `uexit`, `cinttype`, `constcstring`, `nil`, and the
file-of-`ASCIIcode` declarations would be rejected.  Porting the TL C CLI
code into Pascal is not worth it.

### 2.2 Categorising the 64 TL hunks

**System / CLI / C-runtime only (do not port; replace with Rust runtime):**

| hunk(s) | content | Rust-target treatment |
|---|---|---|
| [0.0], [1.1] | title/my_name | not needed (banner may say `(web2rust)`) |
| [1.2] | remove `end_of_WEAVE`, insert `parse_arguments`, kpse set-program-name | runtime owns argv/options/file opening |
| [2.12] | `text_char == ASCII_code` | **do not apply**; keep `file of char` |
| [3.20], [3.21] | `term_out == stdout`, remove `term_out` global, remove `rewrite(term_out,'TTY:')` | adapt: alias `term_out == output`, remove its declaration and TTY rewrite |
| [3.22] | `update_terminal == fflush(term_out)` | unnecessary: raw `break(term_out)` becomes `break(output)` (flush) |
| [3.24] | kpse open/reset of web/change files | unnecessary: raw `reset(webfile); reset(changefile)` works with runtime bindings |
| [3.26] | `rewrite(tex_file, tex_name)` | unnecessary: runtime computes the `.tex` path and binds `texfile`; keep raw `rewrite(texfile)` |
| [3.28] | `getc(f)` / `vgetc(f)` instead of `f^` / `get(f)` | **do not apply**: raw `f^`/`get` is the tested `TextFile` contract |
| [4.33] first/second parts | `goto end_of_WEAVE` -> `uexit`; print stats, history, newline; fatal `write(stderr,#)` | partly behavior; see recommended adaptations below |
| [12.124] doc, [12.127] code | `pdf_output` and `%` break | behavior: apply the code hunk (pwebma and `%` fix); doc hunk optional |
| [20.258], [20.259] | `term_in == stdin`, remove `reset(term_in)` | debug-only; no live code in generated program (WEAVE never reads stdin) |
| [21.261] | banner/version/newline/exit | behavior + system: banner constant is port-specific (change-file edit); keep final newline and exit-on-history semantics |
| [22.264] | whole system-dependent module | replace entirely by `parse_arguments` host handling / runtime |

**Algorithmic / behavioral TeX Live parity hunks (apply; they are small and
make the reference match):**

* [1.8] (three hunks): the larger capacities listed in 1.1.  These are not only
  memory limits: raw `bufsize=100` rejects lines TL accepts at 1000, raw
  `maxnames=5000` etc. change which inputs are fatal, and `ww=3` changes the
  bank count.  If matching reference on valid normal inputs is all that
  matters these are not observable on `pooltype.web`/`weave.web` (raw limits
  fit), but they matter for large inputs and error behavior.
* [2.17]: 8-bit `xchr` identity (`xchr[i]:=chr(i)` for 1..31 and 128..255).
* [5.37]: `ww=3` (with the corresponding `[0..2]` banks / `p mod 3` edits).
* [5.50]: `newxref`: `if no_xref then return;` (no cross references).
* [9.82]: `get_line` guard for `in_module_name`.
* [12.124]: `\input pwebma` when `pdf_output`.
* [12.127]: backslash break fix: also treat preceding `%` as comment marker.
* [15.148], [15.151], [15.157], [15.161], [15.162], [15.166], [15.167],
  [15.169], [15.170], [15.172], [15.174]: `reduce`/`squash` purification and
  `k=0`/`k=1` special-case fixes, including the `squash(...,2,...)` call and
  the rewritten `sq` case.  These are the only substantive algorithm fixes in
  the ch; doc-only hunks in [15.172]/[15.173]/[15.174] can be skipped.
* [17.202], [17.203], [17.214]: `in_module_name` global init and set/reset
  around module-name `output_pascal`.
* [18.222]: reject `verbatim` in TeX text with its error message.
* [19.239]: when `no_xref`, finish the page and omit the index, module names,
  and table of contents.
* [21.261]: final newline and exit status: after printing history, `new_line;
  if history>1 then halt(1);` (normal path).  Also TL prints the banner then
  `version_string`; the version string is a build property, not behavior.
* [4.33] behavior part: non-local goto removed; `fatal_error` message goes to
  stderr; fatal path prints the job-history line and a final newline before
  exiting 1.  (See 3.5 for the snapshot gap.)

**Comment/doc-only hunks** ([15.173], [15.174] prose, [16.185]–[16.194],
[17.202] comment, [17.203] comment, [5.37] narrative, [12.124] narrative,
etc.) need not be copied; they do not change generated code.

### 2.3 The right Rust-target change file

There are two layers:

1. **Minimal host adaptation** (necessary even for "system-adaptation-only"):
   * banner `(web2rust)` (port convention; optional if tests normalize);
   * remove `term_out` declaration, `@d term_out==output`, keep
     `@d print(#)==write(term_out,#)` etc. (or leave macros—`term_out` macro
     expansion does the work), remove `rewrite(term_out,'TTY:')`;
   * replace `jumpout`'s `goto end_of_WEAVE` with a terminating primitive
     (`halt(1)` currently), and add the normal-exit final newline/exit code
     after the history case: `new_line; if history>1 then halt(1);`;
   * keep raw `reset`, `rewrite(texfile)`, `f^`, `get`, `readln`, `eof`,
     `eoln`, and `break(term_out)`; do not add `tex_name`, kpse, getc, stdout
     aliases, `cinttype`, etc.
   These replace the TL system hunks [1.2], [2.12], [3.20]–[3.28],
   [20.x], [22.264].

2. **Reference behavior** (recommended to match TL-built `weave.exe`): the
   behavioral hunks listed in 2.2, plus `no_xref`/`pdf_output` globals
   injected from the runtime and `fatal_error`'s stderr/history handling and
   `[4.33]`'s second hunk.  Under a strict "system-only" rule, a raw-program
   target without these hunks still produces byte-identical `.tex` on
   `pooltype.web` and `weave.web` (empirically verified), but ignores `-x/-p`,
   uses raw limits, and differs from TL on large inputs and edge cases.

The file currently in `changes/weave.ch` (snapshot) is almost exactly this
recommended hybrid: it includes [1.8], [2.17], [5.37], [5.50], [9.82],
[12.124] code, [12.127], [15.x] code, [17.x] guards, [18.222], [19.239],
`host_option_bool('x')`/`('p')` globals/initialization, term_out->output,
jumpout->halt(1), and [21.261] normal-exit status/newline.  It omits getopt,
kpse, C types, [2.12], [3.28], [3.26], etc.  It still needs the fatal-path work
in 3.5 (and any help/version decision).

### 2.4 CLI, naming, lifecycle, options (reference, verified with `weave.exe`)

Reference `weave.exe --help` says:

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
```

* **Options:** `--help`, `--version`, `-p` (`pdf_output`: first output line
  `\input pwebma`), `-x` (`no_xref`: omit index/module names/TOC).  There are
  no `-c`, `-o`, `-length` or other options in WEAVE 4.5.  `getopt_long_only`
  accepts `-p`/`--p`, `-x`/`--x` and unambiguous prefixes; `-xp` is ambiguous
  and exits 1 without creating `.tex` (reference and current runtime agree).
* **Arguments:** 1–3 positionals: WEBFILE (`.web` appended if basename has no
  dot), optional CHANGEFILE (`-` = empty; `.ch` appended if no dot), optional
  OUTFILE (`.tex` appended if no dot).  With only WEBFILE, change input is
  empty.  With OUTFILE omitted, the `.tex` name is the basename of WEBFILE
  with `.web` stripped and `.tex` added, **in the current directory** (not
  alongside the input if the input path contains a directory).
* **No `.idx`:** only the `.tex` file is written.  `.tex` is created/truncated
  before the web input is opened; a missing input still leaves an empty
  `.tex`.
* **Input search:** reference uses kpathsea (`WEBINPUTS` etc.).  Current runtime
  does direct local candidates (`.web` then name; `.ch`/name) and no
  `WEBINPUTS` search; local missing-file behavior matches.  [If full
  kpathsea lookup is in fixture scope, this is a runtime gap; not a Pascal
  issue.]
* **Stdio / buffering:** stdout is line-buffered in C, our `Session` uses a
  `BufWriter`; `break(output)` maps to `host.flush_stdout()`, and normal exit
  flushes.  Fatal errors should write to stderr directly (see 3.5).  There is
  no stdin read.
* **Newlines:** stdout `writeln` uses CRLF on Windows; `.tex` bytes use LF.
  Current runtime reproduces this.  Reference ends stdout with a newline;
  raw WEAVE's final history line has none — this is why the [21.261] change
  hunk adds `new_line`.
* **Banner/help/version:** reference first line is
  `This is WEAVE, Version 4.5 (TeX Live 2026)`; the port's `(web2rust)` is the
  intended Tangle-style substitution.  Reference `--help` is 576 bytes and
  includes an `Email bug reports to tex-k@tug.org ...` line; the snapshot
  runtime help is 507 bytes and omits it.  `--version` is a multi-line TL/
  kpathsea block vs the port's `weave 0.1.0 (web2rust)`.  Like Tangle, tests
  should treat banner/help/version as port-specific or add the missing email
  line if byte parity is wanted.

---

## 3. Concrete codegen/runtime gaps and observed behavior

### 3.1 Compile attempts (snapshot sequence)

1. **Raw `weave.p`, target tangle, at first audit:** parsed OK; compile failed
   with
   `error: forward declarations are not supported by this subset yet`
   at 1096:27 (`procedure makeoutput;forward;`).
2. **TL-C `weave.p`:** parser fails at 85:21:
   `error: expected an expression, found 'nil'` (`usagehelp(WEAVEHELP,nil);`).
   This is the first of many C/system constructs (section 2.1).
3. After the concurrent forward-support addition, raw (target weave) fails with
   the next real host blocker:
   `error: file variable 'termout' is not bound to a program file parameter; output files must be declared in the program header`
   at 13:11.  Raw's third file parameter `texfile` is now recognised as the
   output by `TargetKind::Weave`.
4. Temp raw copy with only `termout` aliased to `output` (declaration removed,
   `rewrite(termout,'TTY:')` dropped) now reaches:
   `error: 'goto 9999' targets a label that is not declared in this routine`
   at 71:39 (non-local `goto 9999` in `jumpout`).
5. Temp raw copy with those two changes (`termout` -> `output`; `jumpout` ->
   `halt(1)`) **compiles** with `--target weave`: 445,435-byte Rust, exit 0.
   No other language/codegen changes were needed.
6. `build/weave.p` (the 95,285-byte hybrid generated with
   `changes/weave.ch`) also compiles with `--target weave`: 452,421-byte Rust.

So for raw WEAVE, the current compiler already handles every syntax/semantic
construct; the only "new" language feature was the active `forward` (now
accepted and validated: a forward must get an implementation).  Remaining
issues are host mapping and error-path details.

### 3.2 Language/codegen risks (mostly already exercised by Tangle)

* **Non-local goto is still rejected.**  `jumpout` is the only non-local goto;
  per-routine CFG cannot target main's `9999`.  Replacing it (as both the TL
  change file and `changes/weave.ch` do) is mandatory.  All 122 other gotos
  are intra-routine and compile through the existing CFG; labels are reused
  across routines and appear in case arms/loops, so a global label map would
  be wrong.
* **Forward/mutual recursion:** the current forward handling must not emit a
  duplicate method for `makeoutput` and must resolve `outputPascal <-> makeoutput`
  correctly.  It compiled in the snapshot; add a regression test for mutual
  recursion and for a forward without a definition (must diagnose).
* **Value parameters are mutable locals, `var` parameters alias.**  WEAVE has
  28 value parameters and one `var f:textfile`.  `inputln` mutates the caller's
  file cursor through `get(f)`, `readln(f)`, `eof/eoln(f)`; a copy-in/copy-out
  implementation is presumably used by the emitter.  `TextFile` currently
  holds the input bytes, so each `inputln` call may clone the whole file
  (O(file size) per line).  This is semantically fine and ran `weave.web` in
  ~1.4 s vs reference ~1.0 s on the snapshot build, but `tex.web`-scale inputs
  would benefit from true `&mut`/shared input storage.  No other var parameter
  or aggregate value parameter occurs.
* **Records/arrays:** `xmem` is an array of an *anonymous* packed record;
  `stack` is 1-based array of named `outputstate`; whole-record assignments
  and fields must work (`xmem[q].numfield`, `curstate.tokfield`).  The current
  emitter handles this (hybrid compiled).  `bytemem` 2-D indexing and `mod 3`
  bank arithmetic are exercised; both compiled.
* **Function result name:** all 14 functions use result-name assignment; no
  early returns.  Snapshot supports this.  `textpointer` results exercise a
  non-enum return type.
* **Short-circuit `and`/`or`:** required and already supported; WEAVE has
  many guard reads (`if (i<... ) and (buffer[i]=...)`).  Keep Rust `&&`/`||`.
* **Integer model:** all literals ≤ 65535; `sixteenbits`/`eightbits` values
  are stored in `i32`, and token encodings reach 65535 (`51200+`, `40960+`,
  `10240+`).  No 32-bit overflow path was found (no huge checksum-like
  constants as in Tangle).  Wrapping i32 arithmetic is still the right
  policy; `div`/`mod` counts are small and operands valid.  Subrange checks
  stay off.
* **`case`:** 15 cases, 13 `others`, 2 exhaustive without `others`; some arms
  empty or contain nested `case`/`goto`; selectors are evaluated once.  Tangle
  already exercised these shapes, but include the no-`others` and empty-arm
  cases in regressions.
* **`for` with `goto` out / zero iterations:** 37 loops, 36 `to` + 1 `downto`,
  arbitrary bounds and `goto` exits exist.  The CFG loop lowering is
  exercised; do not rely on post-loop control-variable values.
* **TL-C-only constructs intentionally unsupported:** `nil`, `addressof`,
  pointer-ish C types, `file of ASCIIcode` (`textfile`), `stdout/stderr` as
  identifiers, `getc/vgetc`, `fflush`, `uexit`, getopt/kpse.  None should be
  reintroduced by the Rust change file.

### 3.3 File/host gaps that raw WEAVE exposes

* `termout` is a file global **not** in the program header.  The emitter
  correctly rejects unbound file globals.  The fix is the change file alias
  `term_out == output` plus deletion of the declaration, as Tangle does.  Do
  not add a special-case binding in the emitter for this WEAVE-only name.
* Target-specific output binding: `TargetKind::Tangle` hardcodes
  `pascalfile`/`pool`; WEAVE has `texfile` only and no pool.  `TargetKind::Weave`
  (snapshot) recognizes `texfile`/`tex_file` as the output; good.
* Raw `openinput` always resets both inputs; `resetinput` is called twice, so
  input `TextFile` must support rewind and an absent change file must behave as
  an empty input (verbatim `-` or omitted).  Snapshot's deferred input handles
  this.  Startup order matters: create/truncate `.tex` first, then open inputs.
* Raw `rewrite(termout,'TTY:')` and `rewrite(texfile)` have one argument;
  `TargetKind::Weave`'s runtime binds the actual `.tex` path, so no
  `rewrite(f, name)` support is needed.  Do not apply TL [3.26].
* `break(termout)` becomes `break(output)` after aliasing; the emitter maps
  that to `host.flush_stdout()`.  Keep it; it is the flush before error
  output and is not a loop-break.
* No stdout/stderr file targets in the emitter other than the `output`
  special case.  Fatal diagnostics are the one place raw needs stderr (in TL);
  see 3.5.

### 3.4 Snapshot byte-parity evidence

With the snapshot `target\debug\weave.exe` (built from `build/weave.p`):

| input/options | reference `.tex` | new `.tex` | result |
|---|---:|---:|---|
| `pooltype.web`, default | 21,779 bytes | 21,779 | byte-identical |
| `pooltype.web -x` | 20,224 | 20,224 | byte-identical |
| `pooltype.web -p` | 21,780 | 21,780 | byte-identical |
| `weave.web`, default | 289,330 | 289,330 | byte-identical |
| `-xp` | exits 1, no `.tex` | exits 1, no `.tex` | same failure class |

Stdout matched except for the intended banner text: reference length 152 vs
new 147 on `pooltype.web` and 288 vs 283 on `weave.web` (difference is exactly
`(TeX Live 2026)` vs `(web2rust)`, 5 bytes); both have CRLF and final newline.
The raw-behavior probe (raw `weave.p` + only `termout` alias and `jumpout`
-> `halt(1)`, no TL behavioral hunks) also produced byte-identical `.tex` on
both `pooltype.web` (21,779) and `weave.web` (289,330), confirming the
behavioral hunks are compatibility rather than needed for these valid inputs.

Missing web file: reference and snapshot both exit 1 and leave `missing.tex`
created (empty); both print `weave.exe: fatal: web file 'missing.web' not found.`
(the executable path differs).  No args and >3 args produce the same usage
text; unknown-option diagnostics differ only in the executable path.

### 3.5 Remaining snapshot gap: fatal-error path (found by a capacity test)

I generated a `fatal.web` with >4000 sections to hit
`overflow('section number')`.  Reference and snapshot both exit 1 and both
leave a 12-byte `.tex` (`\input webma`).  Their streams differ:

* **Reference:** stdout ends with
  `(That was a fatal error, my friend.)\r\n`; stderr is 43 bytes (CRLF):
  `! Sorry, section number capacity exceeded\r\n`.  The message goes to stderr
  (TL `fatal_error` uses `write(stderr,#)`), and TL's `jump_out` prints the
  job-history case and a newline before `uexit(1)`.
* **Snapshot:** stdout contains `! Sorry, section number capacity exceeded.`
  inside the error location (so the message is on stdout), ends after the
  source-location lines with no job-history line; stderr is empty; both exit 1.
  The change file's `jumpout` is a bare `halt(1)`, so the fatal path bypasses
  the history print entirely.

To match TL, the Rust target needs either:
1. a `stderr` output target in the emitter/runtime (`WriteTarget::Stderr`,
   `host.write_stderr*`, newline/int support) and the TL [4.33] `fatal_error`
   hunk `write(stderr,#)`, **plus** a `jumpout` body that prints the job-history
   case + `new_line` then halts 1; or
2. if stderr support is not added, accept a documented stdout/stderr
   difference; at minimum move the history print into `jumpout` so the
   fatal message and final newline are not lost.

The current normal path ([21.261] `new_line; if history>1 then halt(1);`) is
correct for non-fatal errors; only jumpout/fatal needs the fix.  This is the
one substantive TL behavior difference remaining after the snapshot build.

### 3.6 Other snapshot differences (expected/known)

* **Banner/help/version:** see 2.4.  Banner is deliberately `(web2rust)`;
  help omits the reference email line; version is the port's
  `weave 0.1.0 (web2rust)` rather than TL's kpathsea block.  Decide whether
  tests normalize these (Tangle precedent) or add the email line.
* **kpathsea:** no `WEBINPUTS`/`TEXINPUTS` search; direct local paths only.
  Not needed for local fixture probing; document if full lookup is expected.
* **`-p`/`-x` option names** are accepted only as options before positionals
  (getopt_long_only); snapshot matched reference on `-x`, `-p`, `-xp`, no-arg,
  missing-file and >3-arg cases.

---

## 4. Recommendation

**Use raw `weave.p` as the base and keep `changes/weave.ch` as the small
hybrid already started: minimal host adaptations + the TL behavioral hunks.**

* Do **not** start from the C-adapted TL `weave.p` (97,528).  It fails at parse
  (`nil`), needs C/help glue that is not even self-contained in the supplied
  `weave.ch`, and would require porting getopt, kpathsea, C stdio and C types
  into Pascal — the opposite of a minimal Rust target.
* Do **not** treat the raw program plus only `jumpout`/`termout` changes as the
  final target if `-x`, `-p` or TL-limit/error compatibility matters.  That
  version compiles and matches on `pooltype.web`/`weave.web`, but has no
  option globals, uses raw capacities (`bufsize=100`, ...), omits TL's
  input-guard/verbatim/reduce-squash compatibility hunks, and would diverge
  from the TL-built reference on larger/edge inputs.
* The hybrid `changes/weave.ch` captures the reference behavior while
  replacing every TL system/C hunk with either a 1–3 line host adaptation or
  the Rust runtime.  Keep these properties:
  1. raw file parameters (`webfile,changefile,texfile`) and raw `reset`/
     `rewrite(texfile)`/`f^`/`get`/`readln`/`eof`/`eoln`/`break(term_out)`;
  2. `term_out == output`, no `term_out` declaration, no TTY rewrite;
  3. `jumpout` -> host termination, and normal path `new_line; if history>1
     then halt(1);` (or the TL `jump_out` equivalent);
  4. `no_xref` and `pdf_output` globals fed by `host_option_bool('x'/'p')`
     (Tangle strips underscores, so names appear as e.g. `hostoptionbool` in
     the generated Pascal; the emitter accepts both spellings);
  5. TL behavioral hunks listed in 2.2, **including** the fatal_error stderr
     hunk and the jump-out history/newline part once stderr is available;
  6. no getopt/kpse/C stdio/C types/[2.12]/[3.28]/[3.26]/[3.24].
* Leave command-line parsing, file naming, option defaults, output opening and
  stdout/help/version in the Rust runtime (`CliMode::Weave`/`TargetKind::Weave`),
  not in the Pascal change file.  If a strict "system-only change file" rule
  is imposed, split the behavioral hunks into a second optional change file;
  the raw-only version is a valid fallback but does not implement `-x`/`-p` or
  TL limits.

---

## 5. Runtime primitives / integration checklist

Snapshot state: `CliMode::Weave`, `WeaveOptions { no_xref, pdf_output }`,
`TargetKind::Weave`, `weave_output_path`, `web_input_candidates`,
deferred input files and `host_option_bool('x'/'p')` already exist; the
following is the complete WEAVE need list and what remains.

**Already sufficient for normal runs**

* `TextFile`: rewindable input bytes (`reset`), `f^` peek, `get`, `eoln`,
  `eof`, `readln`, output files with `rewrite`/byte writes/LF newlines,
  `flush`; matches Tangle-tested contract and WEAVE `inputln`.
* `Session`: stdout buffering + `break(output)` flush, `halt(code)`/`exit`,
  host option lookup, stdout CRLF newline policy.  Three-file binding
  (`webfile,changefile` inputs; `texfile` output) and `.tex` naming.
* `TargetKind::Weave` output recognition for `texfile`/`tex_file`; only these
  names are outputs (no pool).
* Change file supplies empty `changefile` for omitted or `-`.
* Local missing-input diagnostic; output `.tex` created before input open.
* Options `-p`, `-x`, `--help`, `--version`; 1–3 positional args; `.web`/`.ch`/
  `.tex` extension rules; default `.tex` basename in CWD.

**Still needed / decisions**

1. **stderr writing** for TL `fatal_error` (`write(stderr,#)`).  The current
   emitter has only `WriteTarget::Stdout` and file targets; no `stderr` special
   name.  Add `WriteTarget::Stderr` + `Session::write_stderr_bytes/char/int/newline`
   (or a `host.fail`-style primitive) and accept `stderr` in `write`/`writeln`.
   This is required for exact fatal stdout/stderr separation.
2. **Fatal history/newline** in `jumpout` (change-file hunk; no new primitive
   beyond `halt`).  Normal-exit history is already handled by [21.261].
   Optionally replicate TL's `stat`/statistics? They are compiled out
   (`stat`/`tats` off); no stats are printed by reference.  `jumpout` only
   needs `@<Print the job history@>`, newline, then `halt(1)`.
3. **Help/version wording:** decide to normalize (Tangle precedent) or add
   the reference email line.  A port-specific `--version` is unavoidable.
   Banner is runtime-owned and intentionally `(web2rust)`.
4. **kpathsea:** no `WEBINPUTS`/`TEXINPUTS` search in `web_input_candidates`;
   add only if fixtures/user workflows require it.
5. **Performance:** true `&mut`/shared storage for `var f:textfile` removes
   copy/clone per line if needed; currently acceptable at `weave.web` (~1.4 s
   debug snapshot).  Array memory is small: raw ~184k array elements, TL
   ~500k+ mostly `i32` (order a few MB, plus `xmem` records) — no stack risk
   because runtime uses `Vec`s; no special memory primitive needed.
6. **No stdin, no `.idx`, no TeX library/process.**  WEAVE is a console program
   writing one `.tex`; do not add terminal input, index-file handling, TeX
   formatting helpers, or TeX-specific runtime types.  TeX is only text bytes.
7. **Newlines:** keep LF for `.tex` file bytes and host CRLF for stdout; final
   stdout newline comes from the change hunk ([21.261]); raw without it has no
   trailing newline.  `writeln(texfile)` emits `\n`, not CRLF.
8. **Integer ranges:** all literals ≤ 65535; encoded token values up to 65535;
   i32 is ample.  No `abs`/real arithmetic; `div`/`mod` small counts.  Keep
   wrapping i32 arithmetic (no overflow checks) and no subrange checks.

---

## 6. Small validation cases to add

### 6.1 Pascal front-end / codegen (post-`weave.p`)

1. **Forward + mutual recursion**: `procedure a; forward; procedure b; begin a end; procedure a; begin b end;` (the exact `makeoutput`/`outputPascal` shape), and forward with no definition -> diagnostic.  Also direct recursion.
2. **Labels/gotos**: label declared in a routine, used in a `case` arm, a `for` body exit, a backward reswitch before a `case`, and after a `while`; same label number reused in two routines (must remain routine-local); label at routine end (`10: end;`); non-local `goto` to main's label -> rejection (raw `jumpout` case).
3. **Record-array**: array indexed by a named subrange of an **anonymous** record, field reads/writes (`xmem[q].numfield := xmem[q].xlinkfield`), whole-record copy `stack[k] := curstate`, array-of-record defaults.  1-based array `stack[1..n]`, 2-D array `bytemem[0..1,0..m]` with `p mod 2` bank index, `char`-indexed array `bucket[c]` and `xord[chr(i)]`.
4. **Functions**: each return type (`boolean`, `namepointer`, `eightbits`, `textpointer`), result assignments in `case` arms and after labels, multiple/nested `case` returns; four-parameter procedure with boolean value parameters (`flushbuffer`/`sq` shapes); value parameter mutated locally (must not leak).
5. **`var textfile` across calls**: `inputln(var f:textfile)` calling `eof`, `eoln`, `f^`, `get`, `readln`; caller's cursor must advance and survive return; two `reset` passes and `rewind` after EOF; consider an alias test where the same file is passed through two `var` parameters (currently copy-in/copy-out would be wrong; ideally true `&mut`).
6. **Control flow**: `for` with `to` and `downto`, expressions as bounds, zero-iteration (start>end), `goto` out of the loop; `repeat` with `goto`; `while true` + `goto`; `case` with `others`, without `others` (exhaustive), empty arms, large comma-separated label lists, selector evaluated exactly once.
7. **Expressions**: short-circuit `and`/`or` guarding out-of-range array reads; `div`/`mod` on positive and negative values (truncate toward zero); wrapping additions/subtractions; `chr` -> char-index; 16-bit values (65535) in `i16bits`/arrays; no real `/`.
8. **File constants/sentinels**: `buffer[limit]`, `buffer[limit+1]`, `buffer[limit+2]` accesses; `xord` full 0..255 init; `collate`/`bucket` char indexes.

### 6.2 WEAVE host/CLI differential cases

1. `pooltype.web` and `weave.web` default runs (byte-compare `.tex`, exit, stdout with banner normalization, empty stderr) — already passing.
2. `-x` (no index/TOC), `-p` (`\input pwebma`), `-xp` ambiguity failure; options before/after positional rules.
3. Default naming from a subdirectory (`.tex` lands in CWD), explicit OUTFILE with/without `.tex`, explicit CHANGEFILE and `-`, change file with `.ch` default extension, 1/2/3 args, >3 args, unknown option, no args.
4. Missing WEAVE input: exit 1, empty `.tex` created, stderr message; missing change file; missing explicit output path.
5. Two-pass input: a change file that alters Phase II output; ensure `reset`/second pass works and change-file mismatch errors report correctly.
6. **Fatal capacity error** (e.g. >4000 modules / long line): reference stderr has the `! Sorry, ...` message, stdout ends with history line + CRLF, exit 1, 12-byte `.tex`; currently snapshot fails the stream/history comparison — make this a fixture.
7. Normal error (history=2) and warning (history=1) exit codes: 1 for history 2, 0 for 1; final stdout newline.
8. Long-line/bufsize boundary at TL 1000 vs raw 100, and `-x` output (`no_xref` suppression).
9. Newline policy: `.tex` must contain LF only; stdout CRLF; trailing newline at normal end.
10. Banner/help/version: explicit decision test (normalize the banner and version; compare help body optionally including email line).

---

### Quick source-regeneration commands (for reproducing this note)

```
cd <tempdir>
target\debug\tangle.exe sources\weave.web - raw-weave.p
target\debug\tangle.exe sources\weave.web web2cweb\weave.ch tl-weave.p
target\debug\tangle.exe sources\weave.web changes\weave.ch hybrid-weave.p
cargo run -q -p web2rust-cli -- compile raw-weave.p -o raw.rs --program-name weave --target weave
cargo run -q -p web2rust-cli -- compile tl-weave.p -o tl.rs --program-name weave --target weave
```

(Only `raw-weave.p` / `tl-weave.p` are generated in temp; no repo source is
changed by this note.)

---

## Post-report update: fatal path and final snapshot

This section records the state after the analysis snapshot above was written;
where it disagrees with earlier "snapshot" numbers or the "remaining gap"
statement, this section is authoritative.

* **Fatal errors are fixed.**  The code generator now has a `stderr` write
  target (`WriteTarget::Stderr`; runtime `Session::write_stderr_*`), and
  `changes/weave.ch` contains the adapted TL fatal-path hunks:
  `fatal_error` writes its message to `stderr` via `write(stderr, #)` and
  `jump_out` prints `@<Print the job |history|@>`, a newline, then `halt(1)`.
  A probe with 4,100 starred modules now matches the reference: stderr is
  `! Sorry, section number capacity exceeded` (no newline), stdout ends with
  `(That was a fatal error, my friend.)\r\n`, exit status 1, and `.tex` is the
  12-byte preamble.  Only the `(web2rust)` banner suffix differs.
* **Final artifacts.**  `changes/weave.ch` is 11,994 bytes / 350 lines / 36
  hunks; `build/weave.p` is 95,669 bytes / 1,608 lines;
  `targets/weave/src/weave.rs` is 455,541 bytes / 9,266 lines.  The generated
  Rust parses and self-processes its own WEB source with our change file,
  producing `weave.tex` 292,239 bytes, SHA-256
  `374ef675c7638e1234e71a03eb982a3a62e4f3aff6506137dbe05b5c4e186455`; the
  TeX Live reference produces the same bytes for the same inputs.  With `-x`
  and `-p` the matching outputs are 257,700 and 292,240 bytes respectively.
* **Other final pieces.**  `TextFile` gained `DeferredInput` so WEAVE's
  banner/`\input webma` can be emitted before the input files are opened on
  first `reset`; `Session::write_newline` flushes complete stdout lines so a
  missing-input fatal leaves the banner visible; `Session`/`TextFile` emit
  kpathsea/perror-shaped diagnostics for missing inputs and output-open
  failure.  `forward` declarations are accepted and checked for a matching
  implementation (already needed by `makeoutput`).
* **Tests.**  `targets/weave/tests/differential.rs` replays all 33 fixture +
  3 real manifest rows (only the banner identity is normalized), checks the
  own-change outputs, the fatal capacity probe, missing-file/output-open
  behavior, and raw `tex.web` (1,621,316-byte `.tex`, SHA-256
  `5022ea7013becc6fe8e5cbaf91c58be07044c80fcaf4e80f3fb94b5e631a5bd7`).
  `cargo test --workspace` has 66 passing tests.  The only known non-identity
  differences left are the deliberate help/version text, no `WEBINPUTS`
  path search, and build-specific argv[0] strings in option diagnostics.
