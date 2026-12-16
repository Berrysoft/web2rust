# TeX (tex.web): raw-Pascal subset, change-file needs, and runtime/codegen plan

> **实现状态（后记）**：这份文档是实现前的分析与分阶段建议，文中“current
> compiler”“plan”“suggested order”等说法描述的是当时状态。相关扩展后来已经
> 落地，`build/tex.p` 可以编译为 Rust，并通过 mini/plain/TRIP 验证；当前实现、
> `changes/tex.ch` 实际内容、测试结果和剩余差异见
> [`tex-implementation.md`](tex-implementation.md)。

This note audits what it takes to compile Knuth `tex.web` (TeX 3.141592653) to the
Rust target.  It is about the **raw Tangle output**, the TeX Live change file, the
language/runtime gaps, and a staged path to TRIP.  It does not modify source,
targets, fixtures, or the compiler; all probes were done with generated copies in
temp.

**Inputs / snapshots used**

| what | path | size / evidence |
|---|---|---|
| raw WEB | `...\Temp\tex-research\tex.web` | 1,031,999 B |
| raw Pascal + pool (our Tangle) | `...\Temp\tex-rawgen-21682\tex.p`, `tex.pool` | 356,839 B / 6,122 lines; pool 25,916 B |
| TL change file | `...\Temp\tex-research\tex.ch` | 180,559 B, 326 `@x..@z` hunks |
| TL-adapted Pascal + pool | `...\Temp\tex-tlgen-326a7\tex.p`, `tex.pool` | 401,288 B / pool 26,763 B |
| compiler snapshot | `target\debug\web2rust.exe` 17:25, sources edited 17:18–17:25 | parser **accepts raw tex.p**; analysis stops at variant records |
| reference | `C:\texlive\2026\bin\windows\tex.exe` | TeX Live 2026, `tex.fmt` 303,570 B (W2TX dump) |
| reference plain build log | `...\Temp\tex-ref-probe\plain-local\tex.log` | final format stats, see §7 |

Line references to `tex.p` are raw-Tangle output.  Hunk numbers `Hnnn` are
1-based order of `@x` blocks in `tex.ch` (H001 at line 57).

---

## 0. Bottom line (decisions first)

1. **Start from raw `tex.p`; never from TL `tex.p`.**  TL's file is not Pascal.
   It fails our parser at line 24 (`#include "texmfmem.h"`) and is full of
   `ifdef('INITEX')`, `xmallocarray`, `cinttype`, `constcstring`, C stdio
   (`fopen`/`fgetc`/`getc`/`putc`/`scanf`/`printf`/`fflush`), `system`, `uexit`,
   `strlen`/`strcpy`, and C-API routines.  TL's change file must be treated as a
   *specification of host seams and behaviors*, not as a compile base.
2. **Raw `tex.p` needs no pointers, `new`/`dispose`, `nil`, `with`, sets, nested
   routines, or recursion-through-file code.**  The real language gaps are:
   **variant-record overlay**, **`real` + `round`**, **`odd`**, and—much larger—
   **the file subsystem** (typed files, arrays of files, non-parameter file
   variables, filename/mode arguments, `get`/`put`, `erstat`, `close`, file
   designators as `write` targets).
3. **The single biggest architectural call is `memory_word` overlay.**  Raw TeX
   has two variant records (`twohalves`, `memoryword`); the whole program reads
   and writes `mem[i]` through `.int`, `.gr`, `.hh.rh/.hh.lh/.hh.b0/.hh.b1`,
   `.qqqq.b0..b3` and copies whole `memoryword`s.  A flatten-records shortcut is
   semantically wrong (TeX even reads `.int=0` after writing `.gr`, lines
   3441/3451; format dump/load copies whole words and reads them under other
   views).  Implement an **overlay representation with field accessors** (or
   special-case these three types) rather than rewriting ~6,300 field accesses
   in the change file.
4. **All TeX files are runtime-opened locals/arrays, not program parameters.**
   `program TEX;` has no file parameters.  Current analysis allows a file
   variable only when it is bound to a program parameter; that rule must be
   replaced by a runtime file table.  Model Pascal files as **handles**
   (`u32` index) with typed slots (alpha/byte/word); then arrays of files, var
   file params, whole-record assignment, and `write(writefile[selector],...)`
   all become tractable.
5. **Raw limits are probably sufficient for the TL 2026 plain format.**  TL's
   own plain build reports 2,026 strings / 28,976 string chars, 4,991 memory
   locations dumped, 14,787 font-info words, trie length 6,075 with 181 ops,
   14 hyphenation exceptions (see §7).  Raw constants are 3,000 strings /
   32,000 pool / 30,000 mem / 20,000 font mem / 8,000 trie / 500 trie ops /
   307 hyph exceptions.  With the raw 1,045-entry pool (22,770 chars; 256
   single-char strings added) plain still fits.  **Do not port TL's dynamic
   allocation / 28-bit halfword / bigtrie changes first.**  Keep fixed raw
   arrays, measure, and raise only what proves short.
6. **Own the format format.**  Raw `storefmtfile`/`loadfmtfile` use a simple
   word stream (header ints `504454778, 0, 30000, 6106, 1777, 307, ...`, trailer
   `69069`).  TL's `tex.fmt` is a Web2C `W2TX` dump with a different header/body
   and a 303,570-byte payload; it is **not** raw-format-compatible.  Build
   `plain.fmt` with our own `-ini`/INITEX path and load that.  Do not try to read
   TL's `tex.fmt` in stage 1.
7. **Raw Tangle output is INITEX-only.**  `tex.web` defines `init`/`tini` empty,
   so raw `initialize` runs the INITEX tail and sets `format_ident` to the
   `" (INITEX)"` string (pool string 1257); the main block therefore prints
   `(INITEX)` and skips loading the default format unless the input starts with
   `&fmt`.  TL's H009/H010/H251/H258/H305/H309/H310/H313 convert this into a
   runtime `ini_version` switch, and its format is loaded by default.  First
   validation can use raw INITEX behavior with explicit `&plain`; TL CLI parity
   needs the runtime dual-mode conversion (or a host shim that supplies `&fmt`).
8. **Do not port the feature hunks** (MLTeX, source specials, IPC, `\write18`
   shell escape, recorder, editor switch, `file:line:error`, bigtrie/dynamic
   arrays, Web2C fmt dump).  Port only the algorithmic/formatting hunks needed
   for behavior, and implement the seams (clock, files, TTY, argv, limits,
   banner) in Rust.
9. **Exit status and finalization must be explicit.**  Raw TeX falls off `end.`
   (always exit 0); TL exits 1 when `history>1` and on `jump_out`, and prints
   different banners.  TRIP stage 1/2 both exit 1.  The change file/runtime must
   add TL's `do_final_end` history check (H047/H306) and error-line widths
   (79/50; H039), or TRIP logs/statuses will differ.

---

## 1. Raw vs TeX Live inputs

### 1.1 Why TL `tex.p` is unusable as a Pascal base

Our parser's TL failure: `error: unexpected character 0x23` at
`24:1: #include "texmfmem.h";wordfile=file of memoryword;`.

Even without that line, TL's program is a Web2C C translation product:

* macro conditionals left in the text: `ifdef('TEXMF_DEBUG')`,
  `ifdef('INITEX')`, `endif(...)` (from TL's change file);
* C types/allocators: `cinttype`, `constcstring`, `cstring`, `xmalloc`,
  `xmallocarray`, `xreallocarray`, `free`, `addressof`, `uexit`, `fflush`;
* C library calls: `getc`, `putc`, `scanf`, `printf`, `fprintf`, `stderr`,
  `stdout`, `stdin`, `feof`, `strcpy`, `strlen`, `strcmp`, `time`, `system`;
* C I/O and file logic: `nameoffile: ^ASCIIcode`, `buffer: ^ASCIIcode`,
  `strpool: ^packedASCIIcode`, `inputfile: ^alpha_file`, `mem` as `^memory_word`
  (`yzmem`/`zmem`), `zeqtb: ^memory_word`, handles through C startup;
* C dump/undump macros: `dump_wd`, `dump_int`, `undump(...)`, `undump_size`,
  `dump_things`; plus `format_debug` (H263/H265, H271–H303);
* MLTeX/source-specials hooks (`effective_char`, `char_sub_code_base`,
  `src_specials_p`, `frozen_special`, `translate_filename`, `read_tcx_file`);
* command-line/config globals (`ini_version`, `dump_option`, `dump_name`,
  `bound_default`, `main_memory`, `extra_mem_bot/top`, `expand_depth`,
  `output_comment`, `edit_name_start`, `shell_enabled_p`, ...).

TL's `.pool` (26,763 B, checksum `203612403`) is likewise C-build-specific; raw
pool is 25,916 B with checksum `504454778`.

### 1.2 What TL's 326 hunks are

Hunk distribution by source area (section numbers in `tex.ch` comments):

| area | H range | count | nature |
|---|---|---:|---|
| 0–4 program/constants/types/pool | H001–H038 | 38 | mostly build/host; 8-bit mapping at H014–H017; filenames H018/H019 |
| 5–9 errors, memory constants | H039–H061 | 23 | error-line config H039; banner H040/H041; error/exit/interaction H042–H053; `real`/`remainder` H054/H055; 28-bit halfword/memory H056–H061 |
| 10–12 misc | H062–H067 | 6 | font >255 H062; debug free arrays H063/H064; unsigned/fp guards H065–H067 |
| 15–19 MLTeX/hash/font arrays | H068–H094 | 27 | MLTeX, `texarray` (`zeqtb`/etc.), `hash_extra` |
| 20–24 scanner/i18n/source names | H095–H104 | 10 | hash/texarray, source filename stacks, i18n |
| 25–29 scanner/expansion/input/file names | H105–H154 | 50 | algorithmic H105–H108; fatal limit H109; `\eof18` H110; filename/path rules H111–H154 |
| 30–34 TFM/fonts/DVI | H155–H189 | 35 | TFM checks/scaling H162–H166; DVI output C H174–H178; output_comment H179/H180; MLTeX H160/H161/H167/H168/H170/H171/H181–H184; IPC/DVI-size H185–H187 |
| 35–39 MLTeX math | H190–H193 | 4 | disable/omit |
| 42–43 hyphenation trie | H194–H238 | 45 | bigtrie/dynamic tries/hyph_size; capacity-only at raw limits |
| 46–49 source specials/MLTeX/hash/INI | H239–H257 | 19 | mostly features; INI runtime H251, string recycling/mktex H253–H257 |
| 50–54 fmt dump/load, main, extensions | H258–H325 | 68 | C dump/load + `hash_extra`/trie dump; main dual-mode H304–H313; source specials/MLTeX; `\write18`/security H318–H324; editor H325 |
| 55 extra routines | H326 | 1 | C-side helper declarations |

**Behavioral/algorithmic hunks worth porting (in rough priority):**

* `H014–H017` — 8-bit characters: identity `xchr`, `xord` reinit, `xprn`
  printable table and `translate_filename` hook.  ASCII/TRIP does not expose it,
  but TL parity and high-byte input do.  Our `char` files are bytes; keep
  `alphafile=file of char` and port the mapping behavior (H014's
  `text_char=ASCII_code` is not needed if files stay `char`).
* `H039` — error-line width defaults 79 / half 50 (raw 72 / 42); `trick_buf`
  bound.  TRIP error contexts depend on this.
* `H040/H041/H146` — banner/version string `(TeX Live 2026)` and the
  `(preloaded format=...)`/`(INITEX)` logic.  (The `write18`/source-special
  lines in H041 are feature toggles; default off.)
* `H047` — `jump_out` = `close_files_and_terminate; do_final_end`, no non-local
  goto; `H048`/`H049`/`H050` — only if `--halt-on-error`/editor implemented
  (default off); `H109` — set `limit:=0` before fatal error in terminal read.
* `H054` — rename `remainder` (`tex_remainder`) not needed for Rust; semantic
  need is `arith_error` save/restore (see H166).
* `H084` — do `fix_date_and_time` in host/runtime (clock seam).
* `H105/H106` — expansion-depth guard (`expand_depth`, default TL 10000 vs raw
  no counter); `H107` — disallow `\noexpand\endwrite`; `H108` — `\mkern` bad
  dimension recovery.  Small code changes; decide after TRIP diff.
* `H110` — `\eof18` conditional on shell enabled; omit unless shell feature.
* `H162–H166`, `H169` — TFM name-length checks, "scaled to 2048pt or higher"
  guard, `feof`; H166 changes error behavior for extreme font scaling.
* `H172/H178/H184` — fonts >255 / DVI font numbering; raw `fontmax=75` and
  plain preloads 50 fonts, so only relevant if raising `font_max`.
* `H179/H180` — DVI `output_comment` / `-output-comment` (needed for
  deterministic DVI comparison; could alternatively be a runtime hook).
* `H194–H238` — bigtrie/dynamic trie/hyph size; **not needed while raw limits
  hold** (TL plain's trie is 6,075 nodes / 181 ops / 14 exceptions).
* `H302/H311` — command-line override of dumped `interaction`, `%&format`
  handling; needed for TL-style options/`--ini`; later.
* `H251/H258/H305/H309/H310/H312/H313` (+ H009/H010/H011/H304/H306) — runtime
  `ini_version` dual mode, dynamic bounds setup, main-as-procedure, `eqtb`
  swap (`zeqtb`), TRIE/font allocation.  Only the dual-mode/initialization
  semantics need porting if we want TL `tex` default behavior; the dynamic
  memory mechanics are C-only and can be replaced by keeping fixed arrays.

**System / C / dynamic-memory hunks to implement in change file or runtime
instead of porting literally:**

* H018–H028: C-file opening, `name_of_file`, `input_ln` in C, terminal files,
  `init_terminal`/command line, `tty` I/O; H029–H038: dynamic pool arrays,
  pool-name lowercasing/reading.
* H051–H053/H060/H061/H063/H064: noreturn declarations, memory representation
  (`yzmem`/`zmem`, `zeqtb`), debug `freearr`; H056–H059 28-bit halfwords.
* H070/H071/H093/H096/H097/H099/H155–H159/H173/H266/H268/H269/H291 etc.:
  `texarray` pointer conversions for dynamically allocated arrays.
* H018/H019/H033–H038/H111–H154/H249 etc.: Web2C filename parsing, quoting,
  kpathsea lookup, `.tex` default extension, `plain.fmt` default, recorder,
  `prompt_file_name`, `start_input`, string recycling.  Our runtime can do a
  simpler lookup (cwd + explicit search path + area stripping) at first and
  later add TL's filename rules; the *file-name buffer* type
  (`nameoffile: packed array[1..40] of char`, lengths 40) is raw and stays.
* H263/H265/H271–H303: Web2C `dump`/`undump` format in C, debug format,
  "more efficient" layout, `hash_extra`, `eqtb`/TFM/trie dump restrictions.
  Keep raw `storefmtfile`/`loadfmtfile` instead.
* H318–H324: `\write18`/restricted shell, `\openout` filename restrictions and
  logging; H325/H049/H050/H307: editor switching; H185–H187 IPC; H239–H245,
  H280, H316: source specials; H314/H315: debug TFM/core dump.

**Feature hunks to leave out (keep flags false / variables absent):**

* MLTeX: H068, H073, H077/H078, H083, H144, H160/H161, H167/H168, H170/H171,
  H181–H183, H190–H193, H240/H241, H247–H250, plus MLTeX globals/hooks.
* source specials: H074, H243–H245, H280, H316 (and banner line).
* IPC: H185–H187.  Editor: H049/H050/H307/H325.  Recorder: H143.
* e-TeX is a separate `etex.ch` (not in `tex.ch`); TL's `tex.exe` is plain TeX
  (`This is TeX, Version 3.141592653`), so nothing e-TeX or PDF is required.
* `file:line:error` style: H043/H044/H045/H046/H097/H302/H311; default in the
  reference TRIP log is classic `! ...` / `l.N ...` format.  Keep it off until
  CLI parity work.

---

## 2. Census of raw `tex.p` (6,122 lines, 120,642 tokens)

Counts are from the active token stream (comments/strings excluded).
Top-level shape: `program TEX; label 1,9998,9999;` — **no file parameters**.
`const` (memmax=30000, memmin=0, bufsize=500, errorline=72, halferrorline=42,
maxprintline=79, stacksize=200, maxinopen=6, fontmax=75, fontmemsize=20000,
paramsize=60, nestsize=40, maxstrings=3000, stringvacancies=8000, poolsize=32000,
savesize=600, triesize=8000, trieopsize=500, dvibufsize=800, filenamesize=40,
`poolname='TeXformats:TEX.POOL                     '`).
Then `type`, `var` (globals 29–186), 329 routine definitions, then the main
`begin ... end.` (lines 6074–6122).

### 2.1 Routines and parameters

* **329 definitions: 253 procedures, 76 functions**; no nested routines, no
  recursion requirement beyond mutual calls visible through 27 `forward`
  declarations (a forward and its later definition share a name; raw Tangle
  emits them because WEB order sometimes needs it — e.g. `normalizeselector`,
  `gettoken`, `openlogfile`, `buildpage`; the 27 names are listed in the
  parser's `forward` list).
* **175 routines have parameters; 262 parameter names; 13 `var` parameter
  groups.**  Parameter types (names): halfword 66, integer 53, scaled 30,
  smallnumber 26, strnumber 21, quarterword 13, boolean 12, eightbits 7,
  internalfontnumber 6, alphafile 5, triepointer 5, bytefile 4, wordfile 4,
  asciicode 3, groupcode 3, dviindex 2, memoryword 1, poolpointer 1.
  All 13 `var` groups are file parameters (`var f:alphafile/bytefile/wordfile`):
  `aopenin/aopenout/bopenin/bopenout/wopenin/wopenout/aclose/bclose/wclose/`
  `amakenamestring/bmakenamestring/wmakenamestring` (plus `inputln(var f:alphafile;...)`).
* Scalar value parameters dominate.  One record **value** parameter:
  `procedure eqdestroy(w:memoryword)` (line 1231).  No array parameters.
  Function results are scalar only (halfword/triepointer/boolean/strnumber/
  integer/smallnumber/scaled).
* Labels: 85 routines declare labels; 195 label declarations.  Label `6666`
  is the common failure exit of `loadfmtfile` (51 of that routine's gotos);
  label `10`/`30` are reused in many routines.  **491 `goto` tokens total:
  485 in routines + 6 in main.**  All are to labels declared in the same
  routine **except two non-local gotos** and main's own labels:
  * `jumpout`: `goto 9998` (target in main; `close_files_and_terminate`).
  * `inputln`: `goto 9999` (target in main; only the line-453 branch taken
    when `formatident=0`, i.e. not the `" (INITEX)"` case, on input-buffer
    overflow; the other branch calls `overflow`).  It is still a syntactic
    non-local goto in the raw text and must be removed or supported.
  * Main-local labels `1`, `9998`, `9999`; `goto 1` at top of main when
    `readyalready=314159`; `goto 9999` at lines 6092/6107/6110/6111; `goto 1`
    at line 2443 is **local** to `movement` (its label line declares
    `10,40,45,2,1`).
  No goto enters a loop/case from outside by inspection of the raw structure
  is not claimed here, but the existing per-routine CFG lowering is the right
  mechanism: routine state machines, one main state machine.  The two
  non-local gotos should be removed in the change file (H047 analog;
  `inputln` branch rewritten) rather than teaching the emitter unwinding.
* Statements: `if` 2,346, `else` 887, `for` 118 (3 `downto`), `while` 196,
  `repeat` 80, `case` 104 in routines (+2 variant-record cases), `goto` 491,
  `:=` 6,330.  No `with`/`set`/`in`/`new`/`dispose`/`nil`/pointer `^T`.
* `case`: labels are integer literals only (no ranges, no char literals);
  comma lists and `others` are common (`others` 80).  Case arms contain
  `goto`, nested cases, empty arms (`...:;`), `others:end`.  Selectors are
  integer/subrange variables or expressions.  So current case support is
  sufficient; ranges need not be exercised.
* `for`: bounds are arbitrary scalar expressions (`bytestart[p+2]-1`, etc.);
  no loop depends on the control variable's post-loop value; gotos leave
  some loops.  Existing `for` lowering must keep evaluating bounds once and
  allow goto targets outside; remember `for ... downto` in main and routines.
* Booleans rely on short-circuit `and`/`or` (e.g. `if(x<0)or(x>poolptr)`)
  and side-effect ordering; current emitter preserves `&&`/`||`.
* Operators: `/` is real division (see §2.3); `div`/`mod` on possibly negative
  scaled values (Rust truncation matches Pascal/Web2C).  `abs` on scaled can
  be large; wrapping `i32` arithmetic is required (`xnoverd`, `xovern`,
  `arith_error` handling; literals up to 2,000,000,000).

### 2.2 Types, records, arrays

* 5 record types: `twohalves` (packed, variant), `fourquarters` (packed),
  `memoryword` (variant), `liststaterecord` (modefield:-203..203,
  head/tail:halfword, pg/ml:integer, auxfield:memoryword),
  `instaterecord` (state/index:quarterword, start/loc/limit/name:halfword).
* **2 variant records**:
  * `twohalves = packed record rh:halfword; case twochoices of 1:(lh:halfword);
    2:(b0:quarterword;b1:quarterword); end;`
  * `memoryword = record case fourchoices of 1:(int:integer); 2:(gr:glueratio);
    3:(hh:twohalves); 4:(qqqq:fourquarters); end;`
  Variant tag types are ordinary named subranges (`twochoices=1..2`,
  `fourchoices=1..4`), and the arms carry field lists.  Record fields can
  be records (`auxfield:memoryword`, `hh:twohalves`), arrays of records occur
  (`nest:array[0..nestsize] of liststaterecord`, `inputstack`, `fontinfo`,
  `trie:array[triepointer] of twohalves`, `hash:array[514..2880] of twohalves`).
* 83 `array` occurrences (declarations + local types); one 2-D? No—TeX's
  arrays here are one-dimensional with subrange/char indices; flat lowering
  works.  Arrays include large ones: `mem` (30,001 `memoryword`),
  `eqtb` [1..6106], `savestack` [0..600], `fontinfo` [0..20000],
  `strpool` [0..32000], `hash` [514..2880], `trie` [0..8000], several trie
  arrays, plus **negative lower bound** `trieophash:array[-500..500] of
  0..500` (raw data structure relies on it; our parser/emitter accepted a
  minimal `array[-5..5]` probe, but check index arithmetic and default
  lowering).
* Arrays of files: `inputfile:array[1..maxinopen] of alphafile` (6),
  `readfile:array[0..15] of alphafile`, `writefile:array[0..15] of alphafile`.
  Also `dvifile/tfmfile:bytefile`, `fmtfile:wordfile`, `termin/termout/
  poolfile/logfile:alphafile`.
* Array/record value semantics: whole-record assignments occur
  (`mem[k]:=fmtfile^`, `stack[i]:=curinput`, `curlist:=...`,
  `curstate:=stack[..]`, `eqtb` savings), passed `w:memoryword` by value;
  char arrays are assigned from string literals
  (`TEXformatdefault:='TeXformats:plain.fmt'`, `months:='JANFEB...'`);
  whole-record equality is not used.  Current compiler accepted probes for
  nested record fields, record value parameters, local records, and
  char-array string assignment.

### 2.3 `real` and glue ratios

`glueratio=real` (line 13).  `real` tokens: 7 total = the type declaration +
6 local declarations (in `shownodelist`, `hlistout` ×2, `vlistout` ×2,
`makeaccent`).  No real parameters or function results.

`.gr` accesses: **34**, in 7 routines: `newnullbox` 1, `shownodelist` 1,
`hlistout` 2, `vlistout` 2, `hpack` 6, `vpackage` 6, `finalign` 16.  Values
come from `0.0`, `1.0`, `x/totalstretch[o]`, `(-x)/totalshrink[o]`,
`mem[p+6].gr*mem[v+2].int`, `mem[p+6].gr*curglue`, `mem[p+6].gr*mem[v+3].int`,
and are converted with `round(...)` (8 calls: shownodelist 1, hlistout 2,
vlistout 2, finalign 2, makeaccent 1).  Mixed int/real promotion is needed
(`x/totalstretch[o]` is integer/integer with `/` producing real; real*int;
real+int in `curglue:=curglue+mem[g+2].int`).  `abs` calls are integer-only;
no `trunc`/`sqrt`/real formatting in writes.  `odd` uses 16 calls in 9
routines; `chr` 1; `abs` 50.

**Precision risk.**  TL H055 deletes the Pascal `glue_ratio=real` declaration
and defines `glue_ratio` in `texmfmem.h`; TL's own TRIP differs from the
upstream log in glue-set float rounding (per tex-ref).  That suggests TL's
stored glue ratio is a narrower C float than raw Pascal `real`.  Decide by
experiment: implement `real` as `f64` first (safe, matches classic semantics),
store `.gr` in the overlay as `f32` bits or `f64` (probe both); run a glue-set
box test or TRIP and compare `% ...` glue lines to TL.  `round` must be
Pascal/Web2C semantics (nearest, ties away from zero; Rust `f64::round` /
`f32::round` for non-negative values; check negative too).

### 2.4 Files, formats, terminal (the large surface)

All file variables:

| variable | type | role |
|---|---|---|
| `termin`, `termout` | `alphafile` | stdin/stdout via `reset(termin,'TTY:','/O/I')`, `rewrite(termout,'TTY:','/O')` |
| `poolfile` | `alphafile` | reads `TEX.POOL` (`aopenin`) and verifies checksum |
| `logfile` | `alphafile` | transcript (`aopenout`, `write/writeln`) |
| `dvifile` | `bytefile` | DVI output via `get`/`put`? actually `dvifile:bytefile`, writes via `write(dvifile, byte)` and `dvibuf` |
| `tfmfile` | `bytefile` | TFM input via `get`, `^`, `eof`, `erstat` |
| `fmtfile` | `wordfile` | format dump/load (`get`/`put`, `fmtfile^`, whole `memoryword`) |
| `inputfile[1..6]` | array of `alphafile` | open inputs (`aopenin` by index) |
| `readfile[0..15]` | array of `alphafile` | `\read` streams |
| `writefile[0..15]` | array of `alphafile` | `\write` streams (`writefile[selector]`) |

File-related builtins and call sites (raw tokens):

* `reset` 4: `aopenin`, `bopenin`, `wopenin`, `initterminal` — all with **3
  arguments**: `(f, nameoffile, '/O')` or `(termin,'TTY:','/O/I')`.
* `rewrite` 3: `aopenout`, `bopenout`, `wopenout` — `(f,nameoffile,'/O')`.
* `erstat` 6: every open wrapper (`erstat(f)=0` → open-slot status).
* `close` 3: `aclose/bclose/wclose`.
* `get` 135: `inputln` 2, `readfontinfo` 63, `loadfmtfile` 70; `put` 74:
  `storefmtfile` 74.
* `f^` dereferences: 206 = `inputln` 1, `readfontinfo` 60, `storefmtfile` 74,
  `loadfmtfile` 71.  (Whole file: 206 `^` tokens, no pointer types.)
* `eof` 5, `eoln` 2; `read` 3 + `readln` 1 only in `getstringsstarted`
  (pool parsing, alpha chars); `write` 10 + `writeln` 26 across print routines,
  `inputln`, `initterminal`, `getstringsstarted`, `openfmtfile`,
  `loadfmtfile`, `closefilesandterminate`, `writedvi`.
* `aopenin`/`aclose` are called with array elements:
  `aopenin(inputfile[curinput.indexfield])`, `aclose(readfile[m])`,
  `aopenin(poolfile)`, etc.  `write`/`writeln` are called with file
  expressions: `writeln(writefile[selector])`, `write(writefile[selector], xchr[s])`,
  and `write(logfile,...)`/`write(termout,...)`.
* `break` 9 (flush terminal/log); `halt` not used in raw.
* Filename storage: `nameoffile: packed array[1..40] of char`, `namelength`,
  `packfilename`, `packbufferedname`, `makenamestring`, `beginname`/`morename`/
  `endname`, `packjobname`, `promptfilename`; raw default strings
  `TEXformatdefault='TeXformats:plain.fmt'` (20 chars), poolname 40 chars.
  Raw filename semantics and path lookup are Web2C/Unix-adapted; our runtime
  can first resolve cwd / explicit search dirs and strip `area:` prefixes.

Compiler wording observed: "only files of char are supported" (so `bytefile`/
`wordfile` blocked); "arrays of files or records containing files are not
supported"; "file variable `f` is not bound to a program file parameter;
output files must be declared in the program header"; `reset` arity 1;
`close`/`put`/`erstat` undefined.

### 2.5 Builtin/support gaps

| builtin | raw uses | current |
|---|---:|---|
| `write`, `writeln`, `read`, `readln`, `reset`, `rewrite`, `get`, `break`, `abs`, `chr`, `eof`, `eoln` | yes | present (but arity/typed/file-target limits) |
| `put` | 74 | **missing** |
| `close` | 3 | **missing** |
| `erstat` | 6 | **missing** |
| `odd` | 16 | **missing** |
| `round` | 8 | **missing** |
| `trunc` | 0 | not needed |
| `halt` | 0 | present, not used raw |

There are two string→char-array assignments (`TEXformatdefault`,
`months`), handled in probes.  No `read`/`write` of real values, no
cardinal/unsigned type, no `for` with char control, no typed constants
other than `poolname` string const, no `case` ranges.

---

## 3. Current compiler status and exact blockers

### 3.1 Snapshots

* **16:58 snapshot** (lead log `tex-parse-raw.log` at start): raw parse fails
  at `15:37: twohalves=packed record rh:halfword;case twochoices of 1:(lh:halfword);`
  with `error: expected a record field name, found case`.
* **17:25–17:35 snapshot**: the parser now accepts variant-record syntax and
  parses all of raw `tex.p` (`web2rust parse tex.p` succeeds; AST dump 21,597
  lines).  `compile tex.p` now fails in semantic analysis:
  ```
  error: variant records are not supported by this subset yet
  19:12: memoryword=record case fourchoices of 1:(int:integer);2:(gr:glueratio);
  ```
  (`analysis.rs` `TypeKind::VariantRecord` branch; parser/AST already carry
  `VariantRecord { fixed, variant }`.)

  (The lead's `tex-compile-raw3.log` at 17:25 instead reports `only files of
  char` at `9:40`, so that log came from a differently prepared input or
  binary; the unmodified raw `tex.p` compiled with the 17:25 tree gives the
  variant-record error above.)

I ran an ablation in temp (flatten the two variant records to plain records
with all fields; then substitute `glueratio` with integer; then make
byte/word files char files) to expose the next layers:

| ablation | next error / evidence |
|---|---|
| variant records flattened | `error: unknown type real` at `13:23: glueratio=real;` |
| `glueratio`→integer too | `error: only files of char are supported by this subset` at `18:88: wordfile=file of memoryword;` (also `bytefile=...eightbits` line 9) |
| files of char only | `error: arrays of files or records containing files are not supported` at `70:11: inputfile:array[1..maxinopen]of alphafile;` |
| then (by design/runtime) | non-parameter file variables, `reset` 3-arg, `erstat`/`close`/`put`, file-expression targets, typed file elements |

Order in the real file is use-driven: `mem` (line 48) is resolved before
`hash`/`trie`, so `memoryword`'s variant part is the first analysis error
even though `twohalves` is textually earlier.

### 3.2 Feature probes (current binary)

All snippets were compiled with `target\debug\web2rust.exe compile` in temp.

| snippet | result |
|---|---|
| variant record (named selector, packed or not) | `variant records are not supported by this subset yet` |
| `var x:real; x:=1.0` / `x:=10` / `round(x)` / `x<1.0` / `1.0e-3` | `unknown type real` (then decimal-literal parse errors once type is added) |
| `odd(i)` | `undefined procedure or function odd` |
| `round(x)` | `undefined procedure or function round` (after real exists) |
| `trunc(x)` | not used; would also need implementation |
| `file of integer` / `file of memoryword` | `only files of char are supported by this subset` |
| `array[0..3] of file of char` | `arrays of files or records containing files are not supported` |
| local file var not in header | `file variable f is not bound to a program file parameter; output files must be declared in the program header` |
| `reset(f,name,'/O')` | `` `reset` expects 1 argument(s), found 3 `` |
| `close(f)`, `put(f)`, `erstat(f)` | undefined procedure/function |
| `write(fs[1], c)`, `writeln(fs[2])` | blocked earlier by arrays of files; emitter's `expect_file_target` accepts only a simple file variable (no selectors), so it will reject `writefile[selector]` until generalized |
| non-char file read/write targets | `emit_read` requires `Type::Char`; `emit_write` has no typed-file path |
| negative array bound, case ranges, nested record fields, record value parameter, local records, char-array string assignment, string constants, forward decls, labels/gotos (with multiple main labels) | accepted by current compiler |
| pointers, `with`, sets | rejected; **not used by TeX** |

These probes match the source census: no hidden pointer/`with`/set work is
needed.

### 3.3 Emitter/runtime observations relevant to the design

* Current `Type::File` is emitted as a `TextFile` value; var parameters use
  copy-in/copy-out (`TextFile` clone).  That is acceptable for Tangle/Weave
  and even for TeX's single-file wrappers, but **not** for arrays of files,
  file handles in records, or aliasing through the same file passed as two
  arguments.  A TeX-specific handle table is cleaner and avoids O(file) clones.
* `analysis.rs` rejects file arrays in `Type::Array` via `element.is_storable()`;
  file vars not bound to program params are rejected in `build`.  Both checks
  are specific to the current Tangle/Weave subset and must be relaxed/parameterized
  for TeX.
* `emitter.rs` `expect_file_target` → `try_file_target` accepts `output`,
  `stderr`, or a **simple variable** of file type; `write`/`writeln`/`read`,
  `reset`, `rewrite`, `get`, `break` all go through it.  TeX needs designators
  (`writefile[selector]`, `inputfile[k]`, `readfile[m]`).
* `emit_write` rejects precision formatting; raw TeX has none.  Widths `:1`
  are supported for integers; verify char widths if any (`grep ':1'` sites are
  integer values).  `emit_read` only reads `Char`; TeX only `read`s alpha
  files (`read(poolfile,m,n)`), so that's fine.
* Current generated programs verify `rustc` only at the end; TeX's ~6k lines
  with state-machine CFGs and large array state will stress rustc time/memory
  more than Tangle.  Keep `ProgramState` boxed/Vec-backed as now (no large
  stack arrays).

---

## 4. Recommended architecture and change-file strategy

### 4.1 Repository/target shape

Analogous to Tangle/Weave:

* `sources/tex.web` (raw 1,031,999 B; lead owns copy) → our Tangle →
  `build/tex.p` + `build/tex.pool` (or a temp/generated location).
* `changes/tex.ch`: raw `tex.web` + our Rust-target change file.  It should be
  **minimal for compilation** (init/exit, names, optional error widths) plus
  selected TL behavioral hunks; no MLTeX/source-special/IPC/Web2C dump hunks.
* `targets/tex`: generated Rust binary target with a TeX-specific
  `CliMode`/`TargetKind::Tex`; runtime pool/fmt handling, TTY, exit status.
* Keep `tex.pool` tied to raw Tangle output (checksum 504454778).  If TL string
  changes are ported, regenerate pool via our Tangle and use that checksum.

### 4.2 Compiler/runtime additions (in dependency order)

1. **Variant-record overlay semantics** (see 4.3).
2. **`real`**: lexer decimal literals (at least `digits.digits`, sign handled
   by unary minus; support exponent optionally), `Type::Real`/`f64`, mixed
   integer/real arithmetic, `/` → real, comparisons, assignment int→real,
   `round(real): integer` (and cheap `trunc`), no real formatting needed.
   Add `round` to builtin function names; add `odd(integer): boolean` (call
   sites are integer expressions of all kinds, including `xord[...]`? check;
   implement generic integer argument).  `odd` is `n & 1 <> 0` on signed i32.
3. **Typed file subsystem** (see 4.4): alpha (char/u8), byte (u8), word
   (memoryword overlay bytes); builtins `get`/`put`/`eof`/`eoln`/`read`/
   `readln`/`write`/`writeln`/`reset`/`rewrite`/`close`/`erstat`/`break`;
   file designators as arguments; arrays of files; non-parameter file vars;
   var file params alias the slot.
4. **Runtime/CLI seams**: TTY mapping for `termin`/`termout`, argv/init
   terminal input, clock (`fixdateandtime`), path lookup, exit code, banner
   plumbing.  `session.rs` currently has Tangle/Weave `CliMode`s and
   `TextFile`; either extend them or add a TeX module that owns handles.

### 4.3 `memory_word` / variant record design

Facts that constrain the design:

* `twohalves` has fixed `rh:halfword` followed by variant part at offset 2:
  arm1 `lh:halfword`, arm2 `b0:quarterword;b1:quarterword`.
* `fourquarters` is plain 4 bytes `b0..b3`.
* `memoryword` has variant part only: `int:integer` | `gr:glueratio` |
  `hh:twohalves` | `qqqq:fourquarters`.
* Field usage counts: `.int` 1,296, `.hh` 2,316 (of which `.hh.rh` 1,340,
  `.hh.lh` 366, `.hh.b0` 421, `.hh.b1` 327, `.hh.b2` 54, `.hh.b3` 50),
  `.qqqq` 82, `.gr` 34.  Other record fields (`modefield`, `headfield`, ...)
  are ordinary and already supported.
* Cross-view reliance is real: `mem[r+6].gr` is written and then
  `mem[r+6].int=0` is tested; `fmtfile^` is copied as a whole word and read
  under another view after `get`; `fontinfo[k]` is written as `.qqqq` bytes
  and read as `.hh`/`.int` in places; `twohalves` arrays (`hash`, `trie`) mix
  `.rh`, `.lh`, `.b0`, `.b1`.
* Whole-word copy semantics (`mem[k]:=fmtfile^`, record value parameter
  `eqdestroy(w:memoryword)`) must preserve the same bit pattern.

**Recommended: lower variant records to a fixed-layout overlay with field
accessors.**  Two implementation levels:

* **Special-case the three packed memory types in codegen** (minimum churn,
  sufficient for TeX): define `Type::OverlayWord`/record layout `{ size: 4 }`
  with field paths compiled to bit/byte extractions and updates.  Choose a
  layout that makes the union coherent:
  * `rh` at bytes 0..2 (or high half—pick one and keep consistent with
    `.int`/`.qqqq` mapping; cross-check against TRIP and against TeX's use of
    `.int` vs `.hh`).  Little-endian C union convention: halfword at lower
    address = low bits; `qqqq.b0` = least-significant byte; `int` = 32-bit
    word; `gr` = f32 bits (if TL parity) or f64 stored separately with
    `.int` reading its low 32 bits (then `0.0` still gives 0).  The only
    cross-view *reads of gr* are `.int=0` tests, so either f32-bits or f64
    with low bits works for zero; but `.int` writes later read as `.gr` would
    need a decision (likely only 0/initial values).
  * For `twohalves`: `rh` low 16 bits, `lh` high 16 bits, `b0` low byte of
    high half, `b1` high byte of high half (or the opposite; test via TeX
    behavior).  For `fourquarters`: `b0..b3` bytes low→high.
  * Assigning a whole record copies the 4 bytes; reading a whole record
    yields the 4 bytes; passing by value copies.
* **Generic variant-record layout** is possible with the same machinery for
  fixed fields preceding the variant arm, but TeX only needs the above.
  If a general implementation is written, layout each arm's fields from the
  variant offset (max arm size), and emit getters/setters for every field
  path.  Do not expose raw Rust `union` accesses in user code unless you
  carefully generate unsafe wrappers; a `u32`/`[u8;4]` newtype with inline
  accessors is simpler and safe.

**Avoid** flattening `memoryword` to independent fields or rewriting field
accesses in the change file: flattening breaks overlay semantics and the
change-file rewrite would have to touch ~6,300 accesses (and nested paths
through `liststaterecord.auxfield`), which is larger and more fragile than the
codegen feature.  Also avoid implementing variant fields as Rust enum (tag is
not stored in Pascal; `.int` reads after `.gr` writes are legal here).

### 4.4 Typed file subsystem

Represent Pascal files as **handles** into a runtime table, not embedded
owners:

```
enum TexFileKind { Alpha, Byte, Word }        // element: u8, u8, memoryword bits
struct FileSlot {
    kind: TexFileKind,
    state: Closed | Input { bytes, pos } | Output { path, ... },
    status: i32,                               // erstat
    display_name: ...
}
Session.files: Vec<FileSlot>                   // or TeX-specific TeXSession
```

* `Type::File(element)` lowers to `u32` (or a small `Handle` newtype).  This
  makes files `Copy`, storable in arrays (`inputfile`, `readfile`, `writefile`),
  passable by value as var params (the handle aliases the same slot), and
  avoids cloning large inputs.  Keep `TextFile` for Tangle/Weave unless it is
  refactored; adding a TeX file module avoids destabilizing existing targets.
* Operations:
  * `rewrite(f)` / `rewrite(f, name, mode)`: allocate/open slot for write
    (create/truncate).  For `TTY:` map to stdout (no file created).
  * `reset(f)` / `reset(f, name, mode)`: open input slot at byte/word 0;
    `erstat(f)` returns 0 on success/nonzero on failure (do not abort).
    `TTY:` maps to stdin (and `/O/I` etc. are mode flags to accept/ignore).
  * `close(f)`: flush+close; mark closed.  For TTY no-op.
  * `eof(f)`: true when no element remains; for alpha CR/LF/EOF semantics as
    current `TextFile` (f^ peek, get advances, readln consumes CRLF).
  * `eoln(f)` on alpha: CR/LF/EOF as current runtime.
  * `get(f)` advances one element; `put(f)` writes current element and
    advances.  `f^` reads the current element (alpha char, byte u8, word
    32-bit).  Word files are little-endian 4-byte records; byte files are
    raw bytes (TFM endianness handled by TeX).
  * `read(alpha, c1,...)`: read chars; `readln` consumes through line end
    (only alpha used).  `write`/`writeln`: target may be a file designator
    expression (`writefile[selector]`, `logfile`, `termout`, `dvifile`);
    values as discussed (chars/ints/strings; widths).
  * `break(f)` on TTY flushes stdout; on file flushes.
* Filename/mode arguments: `reset(f, nameoffile, '/O')` passes a **char array**
  (`packed array[1..40] of char`) and a string literal; `reset(termin,'TTY:',
  '/O/I')` passes string literal names.  Emitter must evaluate/convert a
  char-array expression to bytes for the runtime (or runtime accepts array
  slot).  Mode strings can be ignored except recognizing `TTY:` by name;
  note `/O` and `/O/I` semantics are only "open file"/"terminal input"; raw
  `initterminal` explicitly calls `get(f)` via `inputln(termin,true)`.
* **Path lookup**: first make `reset`/`rewrite` resolve names in CWD (and
  optionally `TEXINPUTS`/`TEXFORMATS`/`TEXFONTS` env lists) after stripping an
  `area:` prefix up to `:` (raw `TeXformats:plain.fmt`, `TeXformats:TEX.POOL`,
  `TEX.POOL` case-insensitive on Windows).  For TRIP, put `trip.tex`,
  `trip.tfm`, `plain.tex`, `hyphen.tex`, `cmr10.tfm` etc. in cwd or a search
  dir.  Later implement TL's filename rules (area/extension/default `.tex`,
  quoting) if CLI/file-name parity matters; the TeX-side filename code
  (`packfilename`, `packbufferedname`, `makenamestring`) can stay raw.
* **Stdout/stderr**: raw TeX writes diagnostics to `termout` (a file) and
  log; TL uses `termout`=`stdout` text mode (CRLF on Windows), log and DVI
  binary.  `TTY:` target maps to host stdout; `break`/final flush needed.
  `initterminal` raw reads from `termin` (stdin) and prompts `**`; for
  command-line files and `--ini`, either rewrite `initterminal` like TL H027
  (host supplies initial line into `buffer`) or have the host preload stdin
  with an `&fmt`/input line.  For Stage 3, stdin redirection is sufficient
  (TRIP stage 1/2 are stdin-driven).  For `tex hello`, argv support is needed
  later.

### 4.5 Change-file contents (concrete first cut)

Keep raw `tex.p` text for everything not listed; add only:

1. **Finalization/exit** (H047/H306 analog): replace `jumpout`'s
   `goto 9998` with `begin closefilesandterminate; if history>1 then halt(1)
   else halt(0); end;` (or a host `exit` builtin with computed status; note
   `history` is global and `closefilesandterminate` prints stats).  Make main
   label `9998`/`9999` exit path check `(history<>0) and (history<>1)` →
    exit 1; normal end exits 0.  Remove the `inputln` `goto 9999` branch
    (`formatident=0` buffer overflow, line 453) by
   calling the same fatal path (in INITEX buffer overflow), e.g.
   `begin ...; closefilesandterminate; halt(1); end;` or rewrite the branch
   analogously to H022's C `input_ln` behavior.  After this, no non-local
   gotos remain; per-routine CFG + main CFG is valid.
2. **Names**: either implement runtime `area:` stripping and case-insensitive
   pool lookup, or change `poolname` to a plain 40-char path like
   `'tex.pool                               '`, and decide default format
   naming.  Raw `TEXformatdefault='TeXformats:plain.fmt'` (first 16 chars =
   area+name, last 4 = `.fmt`) means default format is `plain.fmt`; TL's is
   `tex.fmt`.  Minimal dev: build `plain.fmt` and run with `&plain`; for TL
   parity change `openfmtfile`/`TEXformatdefault` as H127/H128 or rename file.
   Keep `TEXformatdefault` string→char-array assignment working.
3. **Error width / banner** (H039/H040/H041/H146): set `errorline=79;
   halferrorline=50; maxprintline=79` (and `trickbuf:array[0..errorline]`),
   banner string `... (TeX Live 2026)`, and `(preloaded format=...)`/`(INITEX)`
   logic if comparing TL logs.  Raw banner currently prints only
   `This is TeX, Version 3.141592653` + init/format ident; it lacks
   `(TeX Live 2026)`.
4. **8-bit** (H014–H017): change `xchr` initialization to identity for
   `0..31` and `127..255`, remove/adjust `xord` reinit, add `xprn` and use it
   where TL does for printable context chars.  For ASCII TRIP this is inert;
   for high-byte tests parity requires it.  If skipped, document that bytes
   <32/≥127 fold to spaces as raw.
5. **Optional algorithmic TL changes** after baseline passes: H105/H106
   expansion depth, H107, H108, H162–H166 TFM checks, H169, H179/H180 output
   comment, H302/H311 command-line overrides.  Evaluate each against TRIP
   diffs; do not bulk-port.
6. **Dual-mode init** (H009/H010/H251/H258/H305/H309/H310/H313/H304/H306) if
   TL-like default format loading and `--ini` are required.  This includes
   changing `formatident:=0`/`" (INITEX)"` at runtime, `initprim`/pool init
   gating, `storefmtfile` only when ini, and `main` structure.  Alternative
   Stage-1/2 shortcut: keep raw INITEX-only and always supply `&fmt`/`\input`.
   Note that raw `\dump` runs `storefmtfile` then `goto 10` in the extension
   code; check how it terminates in the raw flow and whether process exits
   cleanly (TRIP stage 1 expects rc=1 after `\dump`? confirm with a small
   `-ini mini.tex` run once files work).
7. **No** changes for `real`/variants/files if handled by compiler/runtime as
   recommended; no MLTeX/source-special/shell/IPC/editor/bigtrie/dynamic
   memory/C-fmt hunks.

If a change file is preferred for files instead of compiler builtins, the
smallest safe seam is: keep `aopenin/aopenout/...` wrappers but rewrite their
bodies to new host builtins (e.g. `host_openin(f,nameoffile,mode)`), and rewrite
`printchar`/`println` I/O to host functions.  This is *more* change-file text
and still needs file arrays/handles + file-arg designators in the emitter, so
extending builtins/runtime as above is the cleaner path.

---

## 5. Staged plan (with checks)

**Stage 0 — compiler prerequisites (no TeX change file yet).**
Add/test variant overlay, `real`+`round`, `odd`, typed file handles/arrays,
non-parameter file vars, 3-arg `reset`/`rewrite`, `erstat`/`close`/`put`,
file-expression targets, typed `get`/`put`/`^`.  Acceptance: small temp
programs that open an alpha file, read chars/eoln, write log; a word file
with `get`/`put`/`^` round-trip; a minimal variant-record memory-word program
covering every `.int/.gr/.hh.*/.qqqq.*` view and whole-word copy.

**Stage 1 — raw `tex.p` compiles to Rust.**
Run our Tangle on raw `tex.web` (or use provided raw artifacts), apply minimal
change file item 1 (exit/non-local goto) and item 2 (names), compile with
`web2rust compile`; fix next analysis/emitter errors (expect `real`, variant,
files as above); `rustc` the generated Rust.  Acceptance: generated binary
startup reaches `initialize`, `getstringsstarted` with a raw `tex.pool`.

**Stage 2 — bootstrap / terminal.**
Run the binary with stdin EOF, `--version`-like host path, and a pool file;
verify `getstringsstarted` checksum (`504454778`), `initterminal` prompt `**`,
fatal "End of file on the terminal" path, exit codes, CRLF stdout.  Capture
`This is TeX, Version ... (INITEX)` style banner.  Acceptance: no-arg/EOF run
matches reference `tex.exe` shape (banner, `**`, message, exit 1) modulo
INITEX/version differences.

**Stage 3 — build/load own format (`plain.fmt`).**
Feed `\input plain \dump` (or a small `tex.ini`) in raw INITEX mode with
`plain.tex`, `hyphen.tex`, TFM files, and pool in cwd; ensure `openlogfile`
date/time, TFM reading (`tfmfile` bytefile, `readfontinfo` 50 fonts),
hyphenation trie loading, and `storefmtfile` work.  Compare final format log
statistics to TL's (`2026 strings`, `28976` chars, `4991 memory locations
dumped`, `14787 words of font info`, `6075` trie / `181 ops`, `14` exceptions).
If raw limits overflow, first raise constants within 16-bit halfword limit;
only then consider 28-bit halfword/overlay redesign.  Acceptance: format
dump/load round-trip; loading via `&plain` and running `hello.tex` produces
DVI/log.

**Stage 4 — simple docs and TRIP.**
Run `hello.tex`/`\message`/error cases; then TRIP:
stage 1 `tex --progname=initex --ini` (or our `&`/stdin equivalent), stage 2
`&trip`, stage 3 DVI compare.  Normalize date/time, banner, path `./`,
memory stats, known glue float differences; diff stdout/log/DVI.  Acceptance:
normalized TRIP logs match TL and DVI page count/bytes match with
`-output-comment`.

**Stage 5 — TL CLI/behavior parity.**
Dual-mode init (`--ini`, `-fmt`, `&`), default format naming (`tex.fmt`),
`--version`/`--help`, `-interaction`, `-output-comment`, `-output-directory`,
`-no-mktex`, error-line style/file:line if needed, 8-bit mapping, filename
rules/kpathsea-like search, shell/`\write18` disabled or restricted, editor
off, optional TL algorithmic hunks.  Acceptance: reference fixture suite from
tex-ref (`notes/tex-reference.md`, `tests/fixtures/tex/`) passes.

---

## 6. Semantic-risk register

1. **Overlay layout**: wrong half/byte order breaks ordinary TeX, not just
   `.gr`.  Validate with targeted memory-word tests and TRIP; be especially
   careful with `.hh.lh/.hh.rh` vs `.qqqq.b0..b3`, `twohalves.b0/b1` vs `lh`,
   and `.int` reads of `.gr`/other views.  Whole-record copy/param must copy
   all 4 bytes.
2. **`real` precision and `round`**: f32 vs f64 storage of `gr`, mixed
   int/real promotion, negative rounds.  Test glue-set boxes/TRIP `%` lines;
   TL's TRIP already shows glue rounding differences vs upstream.
3. **Integer width/overflow**: TeX scaled arithmetic intentionally overflows
   into `arith_error`/wrapping; `round(65536*w.gr)` etc.  Use wrapping i32
   everywhere; never panic in debug.  Literals near 2^31 (e.g. `2000000000`,
   `-2147483647`? check) must parse as i32/long; test.
4. **Short-circuit and side effects**: `and`/`or` guards read array elements
   conditionally; keep `&&`/`||` and evaluate conditions once.  `case`
   selectors once; no fallthrough; `others` default.
5. **Non-local goto removal**: `jumpout`/`inputln` rewrites must still perform
   TL's close/log/stats and exit code; `closefilesandterminate` may itself
   call error paths.  Check `inputln` overflow path and `halt` semantics.
   Also `history` transition to exit 1 (raw currently ignores history).
6. **File semantics**: raw `reset`/`rewrite` 3-argument forms, `erstat`
   without abort, TTY special names, `get`/`put` cursor positions (reset at
   first element, `^` before any `get`), `eof`/`eoln` at boundaries, CRLF vs
   LF in log/stdout, flush on `break`/exit.  Pool parsing (`read` two chars
   then `readln`, `eoln`) is sensitive.
7. **File handle aliasing**: var file parameters pass handles; closing via
   one alias must be visible to all; arrays `inputfile[k]` re-opened per file;
   don't clone `TextFile` contents or you lose shared cursor/status.
8. **Initialization/format flow**: raw INITEX-only behavior vs TL dual-mode;
   `formatident` nonzero, `readyalready`, `goto 1`, `\dump` restart, pool
   checksum.  Do not mix raw pool (`504454778`) with TL strings or TL fmt.
9. **8-bit**: raw folds high bytes/control chars to spaces in `xord`; TL
   identity + `xprn`.  TRIP ASCII won't catch; add high-byte fixtures.
10. **Banners, dates, paths, stats**: TL adds `(TeX Live 2026)`, format/date
    lines, `restricted \write18 enabled.`/parse-line lines in some modes,
    time in log/DVI, `./` prefixes, memory stats; normalize or port
    intentionally.  `--version`/`--help` are host-level.
11. **TL feature flags**: leave halt-on-error, file:line style, shell escape,
    source specials, MLTeX, IPC, editor off; if a hunk is ported partially,
    ensure its global is defined/false (avoid accidental behavior).
12. **Capacity assumptions**: 30,000 mem / 20,000 font mem / 8000 trie are
    sufficient for TL plain per §7, but user documents can overflow; raw
    `overflow`/`fatalerror` behavior must match TL's messages only later.
    If raising limits, raw `memoryword` overlay (32-bit words, 16-bit
    halfwords) constrains `memmax`/halfword ranges; changing halfword width
    forces a new overlay layout and format layout.

---

## 7. Capacity evidence (why raw limits first)

TL 2026 plain format build (`tex-ref-probe\plain-local\tex.log`):

* `2026 strings of total length 28976`
* `4991 memory locations dumped; current usage is 110&4878`
* `14787 words of font info for 50 preloaded fonts`
* `14 hyphenation exceptions`
* `Hyphenation trie of length 6075 has 181 ops out of 35111`
* `926 multiletter control sequences`
* `No pages of output.`

Raw capacities: `maxstrings=3000`, `poolsize=32000`, `stringvacancies=8000`,
`memmax+1=30001`, `fontmemsize=20000`, `triesize=8000`, `trieopsize=500`,
`hyphpointer=0..307`, `fontmax=75`, `maxinopen=6`.  Initial raw pool has 1,045
entries / 22,770 content chars (plus 256 one-char strings), so after plain's
additions (≈ +693 strings, ≈ +5,455 chars if TL's additions are similar) raw
total ≈ 1,994 strings and ≈ 28,225 chars; both under 3,000/32,000 with margin.
TL's much larger `texmf.cnf` defaults (`main_memory=5,000,000`,
`font_mem_size=8,000,000`, `trie_size=1,100,000`, `hyph_size=8191`,
`max_strings=500,000`, `pool_size=6,250,000`, etc.) are **not** needed merely
to build plain.  The raw pool checksum is `504454778`; TL pool is
`203612403`.  Verify actual headroom with our engine and log stats; bump only
on overflow.  The hash region (514..2880) and `eqtb` (1..6106) are also the
classic sizes; TL's `hash_extra` enlarges them, but plain's 926 multiletter
control sequences should fit — confirm at load (`cscount`/`hashused`/`eqtbtop`
are dumped and can be printed via the log or `\show` probes).

---

## 8. Validation ideas against reference `tex.exe`

Reference facts from tex-ref (see `notes/tex-reference.md` when written):
`tex.exe` is TeX 3.141592653 (TeX Live 2026), `--version` 363 B, `--help`
2,966 B, both stdout/exit 0.  `hello.tex` (`Hello, world.\bye`) → stdout
`This is TeX, Version 3.141592653 (TeX Live 2026) (preloaded format=tex)\r\n`
`(./hello.tex [1] )\r\nOutput written on hello.dvi (1 page, 228 bytes).\r\n`
`Transcript written on hello.log.\r\n`; `.dvi` 228 B and `.log` 177 B; log
contains date/time; `-output-comment=FIXTURE-COMMENT` makes DVI deterministic.
`\message{Hello}\end` → 146 B stdout, no DVI, log 146 B.  Batchmode prints only
banner to stdout but still writes log.  No args with stdin/devnull → banner +
`**` + `! End of file on the terminal... why?`, exit 1.  TL loads
`texmf-var\web2c\tex\tex.fmt` by default (W2TX, 303,570 B).  TRIP fixtures and
commands are in tex-ref's message: stage 1 `tex --progname=initex --ini <
trip1.in` (rc 1; `trip.fmt`, `tripin.log` 12,923 B), stage 2 `tex --progname=tex
< trip2.in` (rc 1; `trip.log` 184,074 B, `trip.dvi` 2,920 B, `tripos.tex` 59 B),
stage 3 `dvitype ... trip.dvi` → `trip.typ` 19,290 B; reference matches
upstream except banner/date, `./` prefixes, glue-set float rounding, memory
stats.

Concrete test matrix (compare bytes after explicit normalization):

1. **Startup/TOY**: no args + stdin EOF (banner, `**`, message, rc 1);
   `--version`, `--help` if implemented; `-interaction=batchmode`.
2. **Simple docs**: `Hello, world.\bye`; `\message`; `\bye` only; multi-page
   text; math/alignment/table; `\showbox` for glue; `\tracingall` sample.
   Compare stdout, log, DVI; use `-output-comment=...` for DVI; normalize
   date/time lines and absolute paths.
3. **Format build/load**: own `-ini` plain build; log statistics vs TL plain
   log; then default/`&plain` load and run hello.  Format bytes are volatile
   (hash/date) — compare size class/hash only if our format layout is stable.
4. **Errors**: undefined control sequence, bad number (`\openout-'78` TRIP
   case), too-long input line/buffer overflow, missing file/prompt, TFM
   errors, `\dump` errors; compare stdout/log context widths, help lines,
   exit codes.  TRIP logs contain many error contexts.
5. **TRIP**: stages 1–3 with TL minenv (`TEXMFCNF` fixture); compare
   `tripin.log`, `trip.log`, `trip.dvi`, `tripos.tex`, `trip.typ` against TL
   normalized for date/banner/path/glue/memory stats; then try unnormalized
   DVI with `-output-comment` and inspect first diffs (glue f32/f64).
6. **Hyphenation**: hyphen.tex patterns / `\hyphenation` exceptions; compare
   line breaks/trie use counts; test `\patterns` capacity near limits.
7. **TFM/fonts**: load cmr10/cmmi10/trip.tfm; compare `\font` log lines and
   TFM checksum; malformed TFM handling.
8. **8-bit and encodings**: high-byte input (identity `xord`/`xchr`), `^^`
   notation, `\message` output with bytes 0–255; compare stdout/DVI against
   TL; catches xprn/context differences.
9. **File behaviors**: `\input`/`\openin`/`\read`/`\write`/`\openout` in
   subdirectories, missing files, `TTY:` prompt, `\immediate\write`,
   `\openout` restrictions; compare files/cwd outcomes (later stage).
10. **Memory/capacity boundaries**: line length near `bufsize=500` (TL 200k),
    string table near maxstrings, memory near 30k, trie near 8000; expect
    divergence from TL until limits/dynamic arrays ported; test raw-specific
    messages separately.
11. **Exit status/history**: error → 1, warnings → 0, `\dump`, fatal
    `overflow`/`confusion`, `halt`/`\end`; verify log stats and close.
12. **Clock/date determinism**: inject fixed `SOURCE_DATE_EPOCH` or normalize
    the timestamp fields; verify `fixdateandtime` seam.  TL TRIP log's first
    line and DVI preamble include date/time.

---

## 9. Effort estimate and order

Rough relative effort (from census + probes; no code changed here):

* variant overlay (special-cased memory word + designator get/set/copy):
  **medium-high**; touches parser AST (already parsed), analysis types,
  emitter lvalues/rvalues, records/arrays/params; hardest correctness risk.
* `real` + decimal lexer + mixed arithmetic + `round` + `odd`: **medium**,
  self-contained; f32/f64 calibration small.
* typed file table + file arrays/handles + builtins + emitter file targets:
  **high**; largest runtime/compiler surface, but mechanical once handles are
  chosen.  TextFile can be reused for alpha semantics.
* exit/CLI/runtime seam: **medium**; TRIP stdin runs come almost free; TL CLI
  parity (`--version`, `-fmt`, dual-mode, `-output-comment`, search paths)
  **medium-high**.
* change file and TL behavioral hunks (8-bit, error widths, banner, TFM/Trie
  guards, optional algorithmic): **incremental**, driven by TRIP diffs.
* capacity/dynamic arrays/bigtrie: **low priority; likely zero** for TL plain
  per §7.

Suggested order: 0 probes/acceptance snippets → variant overlay + real/odd →
file table/builtins/targets → minimal change file (exit, names, error widths,
banner) → Stage 1 compile → Stage 2 startup/pool → Stage 3 plain.fmt build →
Stage 4 hello/TRIP → Stage 5 CLI/TL parity.  Early risks to retire first:
memory-word layout test, f32/f64 glue test, wordfile format round-trip, and
the TRIP stage-1 `\dump`/exit flow.
