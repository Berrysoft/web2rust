# Knuth TANGLE: active Pascal subset, semantics, and implementation brief

This note is a source-level audit of the Pascal program TANGLE emits for
`tangle.web`.  It is written for the `web2rust` front end/code generator/runtime
and is deliberately independent of the Web2c C change file.

**Inputs and line-number convention.**  All line references are to
`C:\Users\Straw\AppData\Local\Temp\tangle-raw-aba679\tangle.p` (801 lines,
45,685 bytes).  `...\tex-research\tangle-clean.p` is the same file with every
comment replaced by spaces; its line numbers and columns are identical.  The
module markers `{8:}`, `{:8}`, `[75:]`, `[:75]` are comments.  Two large
commented-out debugging procedures are *not* part of the active source:
`printrepl` (lines 215-230, with the `[75:]` markers) and `debughelp`
(lines 741-753).  All counts below were taken from the active token stream.

The raw file was generated with TeX Live 2026's `tangle.exe` at its default
(mixed-case) settings.  It is therefore the original Knuth TANGLE 4.6 program
text, with identifiers such as `Pascalfile`/`ASCIIcode`/`TANGLE` in mixed case.
Pascal itself is case-insensitive.

> **Status note (after the lead's wrap-up message).**  The pipeline now
> compiles TANGLE and matches TeX Live's `.p`/`.pool` byte-for-byte on
> `pooltype.web`, `tangle.web`, and `tex.web`.  The census below is still the
> audit of the *raw* `tangle.p` (before our change file); it is the checklist
> of language constructs and semantics the compiler had to cover.  The
> sections on codegen are retained as rationale/invariants; the highest-value
> part now is the semantic-risk register immediately below.

## 0. Semantic-risk register (read this first)

These are the places where a correct-looking implementation can still diverge
from the reference, especially as TeX grows beyond TANGLE.  The first eight
were exercised by `tangle.web`; the rest are the next likely traps.

1. **Value parameters are mutable.**  A Pascal value parameter is an ordinary
   local variable, not a constant.  In TANGLE only `appval(v:integer)` assigns
   its parameter (`v:=v div 10`, line 322), but the generic rule must hold for
   every routine and type (including records/arrays if they become value
   parameters).  Verify generated signatures use `mut`/a mutable copy and that
   the assignment never leaks back to the caller.
2. **`var` parameters: copy-in/copy-out is not true aliasing.**  TANGLE has
   exactly one `var` parameter, `inputln(var f:textfile)`, so clone/copy-back
   is observationally equivalent there (TANGLE never reads the file through
   another alias during the call).  For TeX's scalar/record/array `var`
   parameters this shortcut can diverge: reads through a global or a second
   alias inside the callee see the stale copy; passing the same actual to two
   `var` parameters becomes two independent copies; a callee that calls
   another routine which modifies the actual will not see the change; a
   non-local exit/`halt` skips copy-back.  Either pass true `&mut` references
   for non-file var parameters, or prove/restrict to non-aliased calls.  A
   `TextFile` clone is also O(file size) for inputs on every `inputln`
   (currently acceptable), and output-file `Rc` handles must not be cloned in
   ways that break `rewrite`/`reset` identity.
3. **`for` bounds and control-variable lifetime.**  Both bounds are evaluated
   once before the loop; a start>end (or start<end for `downto`) executes zero
   times; bounds can be expressions (`bytestart[p+2]-1`, `limit-1`).  The
   value of the control variable *after* a normal for-loop is undefined in
   Pascal and differs between Web2c's non-strict lowering and a literal
   `while` lowering.  TANGLE never depends on it (I checked every
   for-variable); if TeX does, this becomes observable.  Do not let `goto`
   out of a `for` body corrupt the loop; use wrapping +/-1 for the step.
4. **Integer model: our `i32` is wider than Web2c's subrange storage.**  We
   store every subrange in `i32`.  Web2c chooses the smallest C type for
   known subranges (`unsigned char`, `short`, etc.) and a subrange assignment
   to such a variable truncates; an out-of-range assignment that Web2c wraps
   would keep its full value in our `i32`.  TANGLE's explicit capacity checks
   keep valid runs in range and the matched files prove those paths, but
   malformed/edge inputs and TeX's packed/unsigned state could expose this.
   Conversely, our wrapping `i32` arithmetic is deliberate: C `int` overflow
   is UB but wraps in the reference build; we must not panic in debug builds.
   `div`/`mod` truncate toward zero with remainder sign of the dividend
   (Rust `/` and `%`), which is what Web2c's C emits; TANGLE's operands are
   non-negative, so negative cases are only guarded by incoming tests.
   `abs(i32::MIN)` is not exercised, but don't make it panic silently.
5. **Case.**  Evaluate the selector exactly once; no fallthrough; `others` is
   the default; with no `others` and no match, do nothing.  TANGLE has no
   label ranges (the source's `a..b` ranges are expanded to comma lists), but
   the parser should keep range support for TeX.  TANGLE's selectors are
   non-negative small integers; in TeX watch selector/label values at the
   boundary of a subrange/`char` (Web2c may make the selector unsigned while
   we use signed `i32`).  Empty arms and `others:end` are real; a `goto` from
   an arm is common.
6. **Short-circuit booleans are required.**  Web2c's translator emits C
   `&&`/`||`/`!`; TANGLE's guards depend on it (e.g. `while(i<idloc)and
   (buffer[i]=bytemem[w,k])`, line 124; line 178).  Keep Rust `&&`/`||`;
   never fold/reorder/bitwise them.  TANGLE has no side-effecting calls on
   the right of `and`/`or`, but TeX may; preserve evaluation order and
   evaluate a condition once (important in `while`/`until`/`if`).
7. **File/text semantics.**  `inputln` is the contract: `f^` is the current
   unread byte after `reset`, `get(f)` advances, `eof` is "no byte remains",
   `eoln` is CR/LF/EOF, `readln` consumes CRLF as one terminator, trailing
   spaces only affect `limit` (not stored bytes), an over-long line drains,
   decrements `limit`, reports and continues.  `buffer` needs `[limit]` and
   `[limit+1]` sentinel slots (keep 0..bufsize).  TANGLE output files use LF
   (binary mode); stdout uses host CRLF; `break(file)` is a flush, not a loop
   break; all TANGLE widths are `:1` and the reference ignores/normalizes
   widths.  Watch the 8-bit `xord` mapping: raw TANGLE folds bytes
   0..31/127..255 to space, while TL's `[2.17]` enables identity; our change
   file enables 8-bit, matching TL.  The matched inputs are ASCII; high-byte
   inputs are a separate test.
8. **Error/fatal/exit paths.**  `tangle.ch` replaces the only non-local goto
   (`jumpout -> halt(1)`) and adds exit-status handling.  That matches
   Web2c's immediate `uexit(1)` (no `9999` finalization/pool checksum on
   fatal), not raw Knuth TANGLE (which finalizes and exits 0).  Byte-matching
   valid files does not exercise: fatal capacity errors, error-history exit
   1, warning-history exit 0, `halt` flushing stdout and any buffered output,
   or the banner/new-line differences.  Test malformed inputs and fatal
   limits explicitly.  If you add `halt`, every buffered stream must be
   flushed before `process::exit`.
9. **Labels and goto.**  All TANGLE gotos except `jumpout` are intra-routine;
   labels are per-routine and numbers are heavily reused (`10` in 7
   routines, `30` in 7, ...), so never use a file-global label table.  No
   goto enters a loop/case/block in TANGLE, but there are backward jumps to
   case heads/function tops and a forward jump from inside a `case` to a
   label after it; label `2` in `sendtheoutput` also collides with a case
   label `2`.  The CFG already handles these; for TeX, expect far more
   `exit`/`done` labels and labels at routine ends, but the same per-routine
   CFG rule applies.  If the `jumpout` hunk ever comes out, the `9999` edge
   needs the `Result`/unwind design in section 3.4.
10. **Aggregate copy/aliasing.**  TANGLE uses whole-record assignment
    (`stack[stackptr]:=curstate`, `curstate:=stack[stackptr]`) but no whole
    array assignment or array value parameters.  If TeX passes/assigns
    records or arrays by value, ensure deep/value semantics and make var
    aggregate aliasing explicit (point 2).  Struct-with-array defaults must
    not be copied only shallowly.
11. **`host_option_*`/TL parity hunks.**  The current change file feeds
    `force_uppercase`, `force_lowercase`, `allow_underlines`, `strict_mode`,
    `unambig_length` from the runtime and uses 32-bit/base-2^30 numeric
    encoding plus larger table limits.  These are host-visible semantics:
    defaults must be mixed-case/loose/no-underlines/length 32 per TL;
    `-underline`/`-underlines` are aliases; `-length` is clamped to
    `1..max_id_length`.  Do not also apply `[2.12] text_char == ASCII_code`
    unless files of integer-subrange elements are supported; our `char` text
    file works with the rest of the ch.  The banner currently still says
    `TANGLE 4.6` unless separately patched; TL says `... (TeX Live 2026)` and
    has a trailing newline before exit.
12. **What the successful byte matches do not prove.**  They prove the valid
    happy paths on those three sources.  Still to exercise: error/fatal
    history and exit status; no-output warning; empty/null change file;
    long input lines and `bufsize` limits; numeric-macro overflow guards;
    negative `div`/`mod`; start>end `for`; value-parameter mutation beyond
    `appval`; aliased `var` parameters; high-byte input; widths/precision
    (no real numbers in TANGLE); and `halt` flushing.  The small cases in
    section 5 target these.

---

## 1. Construct census

### 1.1 Program, sections, and top-level shape

* `program TANGLE(webfile,changefile,Pascalfile,pool);label 9999;` (line 2).
  Four **file parameters**, no `input`/`output` in the header.
* One main label, `9999`.
* Sections in the normal order: `label`, `const`, `type`, `var`, then routines,
  then the main `begin ... end.`.
* **31 routines, all top-level** (22 procedures, 9 functions).  There are **no
  nested routines, no forward declarations, and no recursion**.  The only
  `forward` in the file is inside the commented-out `debughelp`
  (`procedure debughelp;forward;`, line 49).
* **No** sets, pointers, reals, enums, variant records, `with`, `in`, `nil`,
  `new`/`dispose`, `case` ranges, `else` in `case`, `break`/`continue` loop
  statements, or exception-like constructs.

### 1.2 Constants (12; lines 3-5)

All are plain positive decimal integer constants; no typed constants, no
expressions on the right-hand side.

| name | value | name | value | name | value |
|---|---:|---|---:|---|---:|
| `bufsize` | 100 | `maxbytes` | 45000 | `maxtoks` | 65000 |
| `maxnames` | 4000 | `maxtexts` | 2000 | `hashsize` | 353 |
| `longestname` | 400 | `linelength` | 72 | `outbufsize` | 144 |
| `stacksize` | 50 | `maxidlength` | 12 | `unambiglength` | 7 |

The names are used both as type bounds and as ordinary integer expressions
(e.g. `if k+l>maxbytes`, `for h:=0 to hashsize-1`, `nameptr+2`), so constants
must be usable in `eval_const`, in expressions, and in subrange/array bounds.
No local constants occur.

### 1.3 Types (7 named types; lines 6-10)

| type | definition | notes |
|---|---|---|
| `ASCIIcode` | `0..255` | subrange |
| `textfile` | `packed file of char` | only file type; `packed` is semantically irrelevant here |
| `eightbits` | `0..255` | subrange |
| `sixteenbits` | `0..65535` | subrange |
| `namepointer` | `0..maxnames` | `0..4000` |
| `textpointer` | `0..maxtexts` | `0..2000` |
| `outputstate` | `record endfield:sixteenbits; bytefield:sixteenbits; namefield:namepointer; replfield:textpointer; modfield:0..12287; end` | the only record (lines 9-10) |

Inline types also occur: many scalar variables use inline subranges `0..1`,
`0..2`, `0..3`, `0..4`, `-1..+1`, `0..bufsize`, `0..maxbytes`, `0..outbufsize`,
`0..linelength`, `0..longestname`, `0..unambiglength`, `0..hashsize`, etc.;
array elements include inline ranges `0..maxbytes`/`0..maxtoks`; array index
types are inline ranges or the named ordinal types `char`/`ASCIIcode`.
`integer`, `char`, and `boolean` are used directly.

### 1.4 Global variables (64 names; lines 11-47) and file variables

All variables in TANGLE are **global**; every routine's `var` section (when
present) declares only scalar locals.  There are no local arrays, records, or
files.  The 64 globals occupy lines 11-47 (line 48 only has commented-out
variables).

File variables (5):

| variable | line | role |
|---|---|---|
| `termout` | 12 | terminal output; **not** a program parameter |
| `webfile`, `changefile` | 13 | program parameters 1 and 2; inputs |
| `Pascalfile`, `pool` | 14 | program parameters 3 and 4; outputs |

`termin` exists only in comments.  `openinput` does `reset(webfile); reset(changefile);`
(line 102).  `initialize` does `rewrite(termout,'TTY:')`, `rewrite(Pascalfile)`,
`rewrite(pool)` (lines 91-92).

Record variables (2): `curstate: outputstate` (line 33), and
`stack: array[1..stacksize] of outputstate` (line 34).  The only whole-record
assignments are `stack[stackptr]:=curstate` (line 234) and
`curstate:=stack[stackptr]` (line 249).  There are 51 qualified field reads or
writes in total: `endfield` 5, `bytefield` 23, `namefield` 3, `replfield` 16,
`modfield` 4.  They are all prefixed by `curstate.` (even inside expressions
such as `curstate.replfield mod 3` or `tokstart[curstate.replfield+3]`).

**Arrays.**  There are 20 `array` type occurrences declaring 21 array
variables (`hash,chophash` share one declaration).  Two are multi-dimensional,
one has `char` as its index type, one has `char` as its element type, one is
an array of records, and two have lower bound 1.

| variable | declaration | entries | line |
|---|---|---:|---:|
| `xord` | `array[char] of ASCIIcode` | 256 | 11 |
| `xchr` | `array[ASCIIcode] of char` | 256 | 12 |
| `buffer` | `array[0..bufsize] of ASCIIcode` | 101 | 15 |
| `bytemem` | `packed array[0..1,0..maxbytes] of ASCIIcode` | 2 x 45001 | 17 |
| `tokmem` | `packed array[0..2,0..maxtoks] of eightbits` | 3 x 65001 | 18 |
| `bytestart` | `array[0..maxnames] of sixteenbits` | 4001 | 19 |
| `tokstart` | `array[0..maxtexts] of sixteenbits` | 2001 | 20 |
| `link`, `ilk`, `equiv` | `array[0..maxnames] of sixteenbits` | 4001 each | 21-23 |
| `textlink` | `array[0..maxtexts] of sixteenbits` | 2001 | 24 |
| `byteptr` | `array[0..1] of 0..maxbytes` | 2 | 25 |
| `tokptr` | `array[0..2] of 0..maxtoks` | 3 | 27 |
| `hash`, `chophash` | `array[0..hashsize] of sixteenbits` | 354 each | 30 |
| `choppedid` | `array[0..unambiglength] of ASCIIcode` | 8 | 31 |
| `modtext` | `array[0..longestname] of ASCIIcode` | 401 | 32 |
| `stack` | `array[1..stacksize] of outputstate` | 50, low 1 | 34 |
| `outbuf` | `array[0..outbufsize] of ASCIIcode` | 145 | 37 |
| `outcontrib` | `array[1..linelength] of ASCIIcode` | 72, low 1 | 40 |
| `changebuffer` | `array[0..bufsize] of ASCIIcode` | 101 | 43 |

No array parameters and no whole-array assignments occur.  Array indices are
ordinary integer expressions; `xord` is indexed with `char` at
`xord[chr(i)]` (89), `xord[xchr[i]]` (90), `xord[' ']` (90),
`xord[f^]` (106), while `xchr` is indexed with integers (`xchr[48+l div 10]`,
`xchr[buffer[k-1]]`, ...).  `buffer[limit]` and `buffer[limit+1]` are used as
sentinels (lines 514-515, 527, 675): keep the full 0..100 range and do not
shrink the array to `limit` entries.  `stack`/`outcontrib` use 1-based
indexing; every other array is 0-based.  Valid runs never rely on range
checks; the source has explicit capacity tests.  `outbuf[outptr]` is written
before `if outptr>linelength then flushbuffer`, but `outptr` can only reach
`outbufsize` (144) before the flush, so the declared bound is sufficient.

Remaining scalar globals, grouped for completeness:

* `history:0..3` (11); `phaseone:boolean` (16); `nameptr,stringptr:namepointer`
  (24-25); `poolchecksum:integer` (26); `textptr:textpointer` (27); `z:0..2`
  (27); `idfirst,idloc,doublechars:0..bufsize` (28-29);
  `lastunnamed:textpointer` (33); `stackptr:0..stacksize` (34); `zo:0..2` (35);
  `bracelevel:eightbits` (35); `curval:integer` (36); `outptr,breakptr,semiptr:0..outbufsize`
  (37-38); `outstate:eightbits` (39); `outval,outapp:integer` (39);
  `outsign:ASCIIcode` (39); `lastsign:-1..+1` (40); `ii,line,otherline,templine:integer`
  (41); `limit,loc:0..bufsize` (42); `inputhasended,changing:boolean` (42);
  `changelimit:0..bufsize` (44); `curmodule:namepointer` (45);
  `scanninghex:boolean` (45); `nextcontrol:eightbits` (46);
  `currepltext:textpointer` (46); `modulecount:0..12287` (47).

### 1.5 Routines

31 routines: **22 procedures, 9 functions**.  15 have parameters, 16 are
parameterless.  There are 16 parameters total: **15 value parameters and one
`var` parameter**.  Parameter type counts (value): `namepointer` 3,
`eightbits` 4, `sixteenbits` 4, `integer` 3, `ASCIIcode` 1.  The sole `var`
parameter is `inputln(var f:textfile)`.  No procedure/function value or
result is a string/array/record; the only file parameter is that one `var`.

Function result types: `boolean` 2, `namepointer` 3, `sixteenbits` 1,
`eightbits` 3.  Every function assigns its result to its own name; no function
reads its result variable.  There is no `return`/`exit` statement.

`Labels (def line)` column: only labels declared in that routine, with their
definition lines.  `Goto` is the count of `goto` statements in the routine.
`JO` is the number of calls to `jumpout` in the routine.

| routine | kind | header | parameters | result | labels (def line) | goto | JO |
|---|---|---|---|---|---|---:|---:|
| `error` | proc | 50 | -- | -- | -- | 0 | 0 |
| `jumpout` | proc | 63 | -- | -- | -- | 1 | 0 |
| `initialize` | proc | 64 | -- | -- | -- | 0 | 0 |
| `openinput` | proc | 101 | -- | -- | -- | 0 | 0 |
| `inputln` | func | 103 | `var f:textfile` | boolean | -- | 0 | 0 |
| `printid` | proc | 112 | `p:namepointer` | -- | -- | 0 | 0 |
| `idlookup` | func | 116 | `t:eightbits` | namepointer | `31@126, 32@151` | 3 | 2 |
| `modlookup` | func | 174 | `l:sixteenbits` | namepointer | `31@193` | 1 | 2 |
| `prefixlookup` | func | 196 | `l:sixteenbits` | namepointer | -- | 0 | 0 |
| `storetwobytes` | proc | 210 | `x:sixteenbits` | -- | -- | 0 | 1 |
| `pushlevel` | proc | 231 | `p:namepointer` | -- | -- | 0 | 1 |
| `poplevel` | proc | 239 | -- | -- | `10@250` | 1 | 0 |
| `getoutput` | func | 251 | -- | sixteenbits | `20@253, 30@288, 31@306` | 11 | 6 |
| `flushbuffer` | proc | 307 | -- | -- | -- | 0 | 0 |
| `appval` | proc | 320 | `v:integer` | -- | -- | 0 | 0 |
| `sendout` | proc | 324 | `t:eightbits; v:sixteenbits` | -- | `20@326` | 2 | 0 |
| `sendsign` | proc | 351 | `v:integer` | -- | -- | 0 | 0 |
| `sendval` | proc | 355 | `v:integer` | -- | `666@372, 10@378` | 4 | 0 |
| `sendtheoutput` | proc | 379 | -- | -- | `21@382, 2@451, 22@459` | 9 | 0 |
| `linesdontmatch` | func | 459 | -- | boolean | `10@463` | 2 | 0 |
| `primethechangebuffer` | proc | 464 | -- | -- | `22@473, 30@473, 10@478` | 5 | 0 |
| `checkchange` | proc | 478 | -- | -- | `10@500` | 4 | 0 |
| `getline` | proc | 500 | -- | -- | `20@501` | 1 | 0 |
| `controlcode` | func | 516 | `c:ASCIIcode` | eightbits | -- | 0 | 0 |
| `skipahead` | func | 524 | -- | eightbits | `30@530` | 2 | 0 |
| `skipcomment` | proc | 530 | -- | -- | `10@541` | 3 | 0 |
| `getnext` | func | 541 | -- | eightbits | `20@543, 30@578, 31@612` | 11 | 0 |
| `scannumeric` | proc | 613 | `p:namepointer` | -- | `21@617, 30@640` | 6 | 0 |
| `scanrepl` | proc | 644 | `t:eightbits` | -- | `22@646, 31@661, 21@676, 30@696` | 7 | 10 |
| `definemacro` | proc | 708 | `t:eightbits` | -- | -- | 0 | 0 |
| `scanmodule` | proc | 710 | -- | -- | `22@713, 30@729, 10@740` | 7 | 0 |

`jumpout` is called from exactly six routines: `idlookup` (2 calls: 155, 158),
`modlookup` (2: 186, 189), `storetwobytes` (1: 213), `pushlevel` (1: 234),
`getoutput` (6: 275, 282, 287, 295, 298, 302), and `scanrepl` (10: 651, 660,
665, 670, 674, 679, 683, 695, 702, 706).  Because most of the parser pipeline
can reach one of those, the non-local jump is observable from many call
depths.  `error` has 76 call sites (e.g. 110, 136, 151, 154, 207, 394, 473,
642, 764); it only prints, sets `history:=2`, and returns.

Function-name assignments: `inputln` 2 (105, 111), `idlookup` 1 (173),
`modlookup` 1 (195), `prefixlookup` 1 (209), `getoutput` 1 (307),
`linesdontmatch` 2 (460, 463), `controlcode` 17 (one per case arm, 517-524),
`skipahead` 1 (530), `getnext` 1 (612).  The name also appears as the
function's own declaration/call sites; none of those is a read of the result.

### 1.6 Statements and control flow

Token counts in the active source: `begin` 376, `end` 389, `if` 275, `else`
87, `for` 24, `to` 23, `downto` 1, `while` 37, `repeat` 21, `until` 21,
`case` 12, `of` 33, `others` 11, `goto` 80, `label` sections 18, `:=` 825.
`end` counts include the record and `case` terminators.  There is no
`else if` token sequence (all `else` attach to a single `if`; nesting handles
the logic).

* **For loops: 24** (23 `to`, one `downto`, line 784).  They occur at lines
  55, 57, 58, 61, 87, 88, 89, 90, 92, 94, 97, 115, 150, 191, 310, 316, 346,
  462, 477, 494, 580, 761, 782, 784.  Start/end are arbitrary integer
  expressions, including `bytestart[p]..bytestart[p+2]-1` (115, 150),
  `breakptr..outptr-1` (316), `l+1..limit` (58), and `0..limit-1` (462, 477,
  494).  Some loops execute zero times when start>end.  Control variables are
  scalar globals/locals; no loop variable or bound is modified inside its body
  or read after the loop in a way that depends on the post-loop value (the
  later loops reinitialize their variables).  One loop body contains a `goto`
  out (`linesdontmatch`, line 463 inside the `for` at 462).
* **While loops: 37.**  Mostly the TANGLE idiom `while true do begin ... end`
  exited by `goto` (e.g. 466, 480, 493, 526, 532, 568, 616, 646, 649, 700,
  713, 759) plus condition loops (e.g. 105, 108, 122, 124, 130, 177, 178,
  264, 270, 388, 438, 448).  Conditions can include function calls
  (`while not eoln(f) do`, etc.).
* **Repeat loops: 21** (e.g. 280, 321, 393, 398, 402, 423, 443, 451, 473,
  552, 557, 586, 618, 622, 626, 638, 730, 733, 759).  `repeat ... until
  condition`; no `break` statement.  Several contain `goto` exits.
* **Case statements: 12**, 113 arms total including 11 `others` arms (line
  794, the main `case history`, is the only one with no `others`; it is
  exhaustive for `history:0..3`).

| case line | selector | arms | `others` | explicit labels |
|---:|---|---:|:---:|---|
| 261 | `ilk[a]` | 5 | yes | `0,1,2,3` |
| 278 | `b` | 4 | yes | `40,41,39` |
| 326 | `outstate` | 6 | yes | `1,2,3,4,5,0` |
| 352 | `outstate` | 4 | yes | `2,4,3,5` |
| 357 | `outstate` | 7 | yes | `1,0,2,3,4,5` |
| 382 | `curchar` | 30 | yes | 30 explicit arms; comma lists spell out `65..90`, `97..122`, `48..57`, and long operator lists |
| 517 | `c` | 17 | yes | e.g. `32,9`, `68,100`, `70,102`, `80,112`, `84,116,94,46,58` |
| 548 | `c` | 14 | yes | same letter/digit lists, `32,9`, ... |
| 617 | `nextcontrol` | 9 | yes | `48..57` spelled `48,49,...,57`, `12,13,130,43,45,132,133,135,134,136,59` |
| 646 | `a` | 10 | yes | `133,132,134` etc. |
| 729 | `nextcontrol` | 3 | yes | `134,135` |
| 794 | `history` | 4 | **no** | `0,1,2,3` |

**There are no `a..b` ranges in case labels.**  Every range-like case in the
WEB source is expanded by TANGLE into comma-separated single integer labels
(the only `..` tokens in the active file are subrange declarations and the
`'...'` string literals).  Case labels are integer literals only (never char
literals).  Arms may be empty (`0:;` at 382, `43:;` at 633, `others:end` at
284/345/354/692), may be a `begin ... end`, or may contain `goto`/`case`.
There is no fallthrough; a selector matching no arm and with no `others` does
nothing.  The selector is evaluated once (they are simple array reads/variables,
but still bind it to a temp).

* **Assignments:** 825 `:=`.  Left sides include scalar variables, array
  elements, record fields (`curstate.endfield:=...`), whole records
  (`stack[stackptr]:=curstate`), and function result names.  No pointer
  dereference assignments and no array assignment.  A record field can appear
  on the right of an assignment or inside an index (`tokstart[curstate.replfield+3]`).
* **Procedure calls as statements:** parameterless calls are bare identifiers
  (`initialize;`, `error;`, `jumpout;`, `poplevel;`, `flushbuffer;`, ...).
  Calls with arguments use parentheses.  Builtin calls are covered in 1.7.
* **Empty statements:** `;` after labels (`31: ;`, `10:end;`), empty case arms,
  and `others:end`.  The main body ends `end.` (no label directly before the
  final end; `9999:` labels the finalization `if` at 779).

### 1.7 Expressions, operators, literals, builtins

Operator tokens: `+` 199, `-` 97, `*` 15, `div` 8, `mod` 27, `/` **0**,
`=` 204, `<>` 53, `<` 44, `<=` 23, `>` 63, `>=` 26, `and` 54, `or` 39,
`not` 15.  Unary plus is real: `lastsign:=+1` (361, 363), `nextsign:=+1`
(615), and subrange bounds `-1..+1` (40, 614).  Unary minus is common
(`-curstate.modfield`, `-v`, `-1`).  No `xor`, `shl`/`shr`, `in`, real
division, or sets.  `div`/`mod` operands in TANGLE are non-negative in
practice (see 2.4); all divisions are by positive small constants or powers
of two.

Literals: 1,622 integer-literal tokens (154 distinct values, all decimal; no
`$`/`#`/octal syntax in generated Pascal, no reals, no suffixes), 251
string/char literal tokens (110 single-character literals including `''''`
for apostrophe at line 68; 141 longer strings; no empty strings).  `true`
occurs 18 times and `false` 6 times.  Strings use Pascal's doubled apostrophe
inside the literal: lines 301, 450, 563, 574, 655, 686, 699.  Strings may
contain `@`, `<`, `>`, parentheses, etc.  No literal spans a line.  A lexer
must handle `''''` as a one-character literal and `'! ...can''t...'` as one
string.

Unusual/large constants worth testing in the codegen: `536870839` (the pool
checksum prime; 168, 171), `214748364` (393), `268435456` (398),
`134217728` (403), `53248` (734), `32768` (162, 163, 643), `32767` (272),
`10240`/`20480` (261-302), `12287` (10, 47), and the subrange endpoints
`-1`/`+1`.

Builtins actually called (counts are call tokens followed by `(`; no
parameterless builtins are used):

| builtin | calls | lines / notes |
|---|---:|---|
| `write` | 108 | first arg `termout` 103, `pool` 4, `Pascalfile` 1; all have explicit file |
| `writeln` | 92 | first arg `termout` 89, `pool` 2, `Pascalfile` 1 |
| `break` | 4 | `break(termout)` at 62, 313, 519, 769; legacy Pascal "flush file", **not** loop break |
| `reset` | 2 | `reset(webfile); reset(changefile)` at 102 |
| `rewrite` | 3 | `rewrite(termout,'TTY:')`, `rewrite(Pascalfile)`, `rewrite(pool)` at 91-92 |
| `eof`, `eoln` | 1, 2 | only `eof(f)`/`eoln(f)` in `inputln` (105, 108) |
| `get` | 2 | `get(f)` at 106, 108, only in `inputln` |
| `readln` | 1 | `readln(f)` at 111; no `read` |
| `abs` | 3 | 333, 342 (`abs(outval)`), 641 (`abs(accumulator)`) |
| `chr` | 1 | `xord[chr(i)]` at 89 |

Not used: `ord`, `read`, `halt` (raw source), `fail`, `new`/`dispose`, string
functions, `succ`/`pred`, `odd`, `min`/`max`.  `read(termin,ddt)` and
`reset(termin,...)` exist only inside commented debug code.

Widths: **10** arguments carry `:1` (lines 53, 60, 313, 450, 492, 519, 642,
699, 777, 780); no precision (`:p:q`) and no width other than 1.  Therefore
ignoring widths or treating them as a minimum (never truncating) both match.
Integer values at these sites are >=0.

File-buffer dereference `f^`: exactly once, line 106 (`xord[f^]`), inside
`inputln`.  `get` appears only at 106 and 108.  `eof` only at 105; `eoln`
only at 105 and 108; `readln` only at 111.  This is the only `^` token in the
active source; there are no pointer types.

Actual `write`/`writeln` outputs are byte-oriented: strings are copied as
bytes, chars are bytes, integers are decimal.  Booleans are never written.

---

## 2. Semantics that must be right

### 2.1 Program/file startup and shutdown

The raw program's only setup is `initialize; openinput;` at the start of the
main begin (line 754).  `initialize` sets every array/xord entry it needs,
`rewrite(termout,'TTY:')`, `rewrite(Pascalfile)`, `rewrite(pool)` (91-92).
`openinput` resets `webfile` and `changefile` (102).  There is no explicit
`close`; output must be flushed at normal end.

The raw TANGLE creates an empty `pool` file even when no string is written.
TeX Live's TANGLE creates the pool lazily and does not leave an empty pool
file; the current `changes/tangle.ch` removes `rewrite(pool)` and relies on
the runtime's deferred output file.  Either behavior is fine for the
language subset, but choose one explicitly and test it.

File-program parameters: `webfile` and `changefile` are read, `Pascalfile` and
`pool` are written.  A host can bind these by parameter name/position without
changing the Pascal (recommended; see 4.3).  `'TTY:'` names the terminal; with
the change file `termout` becomes the standard `output` file and no TTY name
reaches the compiler.  If the compiler keeps raw TANGLE unchanged, implement
`rewrite(f,'TTY:')`/`write(f,...)` generically or map local `termout` to
stdout in the runtime.

### 2.2 Function result

Pascal functions behave as if a local result variable has the function's
name.  `f := expr` assigns it; falling off the end returns its current value.
TANGLE never reads the result variable and never uses `exit`/`return`.

Audit of all exits: `inputln` assigns on both branches; `idlookup` assigns at
173 after the labels; `modlookup` assigns at 195; `prefixlookup` at 209;
`getoutput` has label 31 immediately before its assignment at 307 (all
`goto 31` land there; `goto 20` restarts the function); `linesdontmatch`
initializes true at 460 and assigns false at 463 before label 10;
`controlcode` assigns in every arm of its 17-arm case (517-524); `skipahead`
assigns after label 30 at 530; `getnext` assigns after label 31 at 612.
Thus every normal return has a defined result, although a zero/default
initialization is harmless and convenient in generated Rust.

Codegen: allocate `let mut __ret: T = default;`; map assignments to the
function name onto `__ret`; on every function-exit edge emit
`return __ret;`.  Do not treat the function name as a constant or a callable
variable elsewhere.  `getoutput`'s `goto 20` is a restart, so a structural
`loop` or a CFG state machine must not mistake it for an error.

### 2.3 Parameters and `var`

* All value parameters are by value.  They are **ordinary mutable locals** in
  Pascal; TANGLE actually assigns one: `appval(v:integer)` at line 322
  (`v:=v div 10`).  The generated Rust must declare value parameters `mut`
  (or copy them into a `mut` local).  This is the only parameter assignment
  in the active file (verified by scanning `param :=` inside each routine).
* The only `var` parameter is `inputln(var f:textfile)`.  It must alias the
  caller's file: `f^`, `get(f)`, and `readln(f)` advance the caller's cursor,
  and `eof/eoln` observe that same cursor.  A copy-in/copy-out implementation
  (`let mut tmp = file.clone(); call(&mut tmp); file = tmp;`) is semantically
  correct.  The current emitter does exactly that.  Note that `TextFile`'s
  input variant holding `Vec<u8>` makes that clone O(file size) on every
  line; self-hosting still ran quickly on `tangle.web`, but an
  `Rc<RefCell<...>>` or a dedicated `&mut` path is the performance fix if
  needed.  Do not accidentally copy-in only and lose the updated cursor.
* There are no array/record/file value parameters and no `var` arrays.
  `inputln` is the only routine whose caller's state is changed through a
  parameter; everything else is global state through `self`.

### 2.4 Integers, subranges, overflow, division

`integer` is 32-bit signed (the Web2c `integer`/C `int` model; TANGLE's
literals and checks are written for 32-bit: 536870839, 214748364, 268435456,
134217728).  Subranges (including `0..65535` and `-1..+1`) are **storage
constraints only**: the WEB source was compiled with range checks off
(`tangle.web` lines 112-122), and valid TANGLE runs never trip them.  Store
everything integer-like as `i32`, chars as `u8`.  Do not insert subrange
range checks; do not use `u16` for `sixteenbits` (arithmetic, comparisons with
negative/`integer` values, and assignments mix freely).  `eightbits` is also
used as a byte value and as a case selector; `i32` is safest and matches the
current codegen.

Use **wrapping** 32-bit arithmetic (`wrapping_add/sub/mul/neg`) or compile
with overflow checks off.  The raw source has one place where a large input
can overflow before a check: `scannumeric`'s digit loops (`val:=10*val+...`
617-629) and `sendtheoutput`'s numeric accumulation is guarded by
`n>=...` checks.  Web2c's C build wraps in practice; Rust debug builds panic
on overflow unless wrapping ops are used.  The current emitter already uses
`.wrapping_*` for arithmetic and `wrapping_neg`; keep that policy.  TANGLE's
own pooled checksum (`poolchecksum:=poolchecksum+poolchecksum+l`, bounded by
`while poolchecksum>536870839` at 167-171) fits i32.

Pascal `div` truncates toward zero and `mod` has the sign of the dividend;
Rust `/` and `%` on `i32` have exactly these semantics.  TANGLE's `div`/`mod`
uses are non-negative, so negative cases are not exercised by `tangle.p`, but
implement the general rule rather than floor-division.  `abs` appears only
on values that are not `i32::MIN`.

`chr(i)` converts an integer 0..255 to a character; `xord[chr(i)]` then indexes
an array of 256.  Character literals compare/assign only with chars; integer
expressions freely index `xchr` (`array[ASCIIcode]`) and char values index
`xord`.  Index lowering must cast to `usize` after subtracting the base and
must support both `char` and integer index expressions.

### 2.5 Booleans and short-circuit evaluation

Web2c's Pascal-to-C parser translates `and` to C `&&`, `or` to `||`, and `not`
to `!` (see `web2c-parser.y`, `EXPRESS` rules).  Thus the reference TANGLE
**short-circuits**.  TANGLE's guards depend on that order for correct reads,
even when the out-of-range case would still fall inside a larger array.  The
clearest examples are:

* `while(i<idloc)and(buffer[i]=bytemem[w,k])do` (124);
* `while(k<bytestart[p+2])and(j<=l)and(modtext[j]=bytemem[w,k])do` (178);
* `if(stackptr=0)or(tokmem[zo,curstate.bytefield]<>40)then` (266);
* `while(i<idloc)and(s<unambiglength)do` (130), `if(k=bytestart[q+2])and(choppedid[s]<>0)` (148).

I found no function call with side effects on the right-hand side of an
`and`/`or` in the active TANGLE, so the user-visible difference for valid
inputs comes from these guard reads.  Emit Rust `&&`/`||` and parenthesize
according to Pascal precedence; do **not** translate to bitwise `&`/`|`.
`not` is `!`.  Conditions are `boolean`.

### 2.6 `if`, `for`, `while`, `repeat`

* Dangling `else` binds to the nearest unmatched `if` (the parser already
  handles this; TANGLE has nested ifs).
* **For:** evaluate the start and end expressions once, before the first
  iteration.  If `start > end` (for `to`) / `start < end` (for `downto`),
  execute zero iterations.  The control variable is a normal integer variable
  and is advanced by one after each body execution; no TANGLE loop modifies
  its control variable or relies on its post-loop value.  Bounds can be
  expressions (`bytestart[p+2]-1`, `outptr-1`, `limit-1`), so use temporaries
  for both.  The one `downto` loop is line 784 (`for ii:=9 downto 1`).
  Because a `for` body can `goto` out (linesdontmatch line 463), the loop must
  be lowered as blocks (CFG) or its break edge routed to the target, not
  strictly as a Rust `for` range.
* **While:** condition first; body may exit via `goto`; `while true do` is
  TANGLE's "loop" macro idiom.
* **Repeat:** body first, then test `until`; exits via `goto` are used; no
  loop `break`.

### 2.7 Case

Evaluate the selector once (bind to a temp, even though selectors are simple).
Compare it to each comma-separated integer label; the first matching arm runs;
`others` is the default; no fallthrough.  A selector with no match and no
`others` does nothing (main history case is exhaustive).  There are no label
ranges, no char labels, no duplicate labels, and `others` is last in all 11
cases that have it.  An empty arm must compile to a no-op (e.g. `43:;`,
`others:end`).  Arms contain arbitrary statements including nested `case`,
`begin...end`, and `goto`; compile each arm as a block/CFG entry, not by
inlining text after a `case` label.

### 2.8 Labels and `goto`

**Scoping.**  Labels are declared per routine: `label 31,32;` inside
`idlookup`, etc.  Labels are local to their routine even though the same
number is used in several routines (`10` occurs in 7 routines, `20` in 4,
`30` in 7, `31` in 5, `21` in 3, `22` in 4, etc.).  `9999` is the only label
declared in the main block.  Never use a file-global label map.  The values
declared are `{2,10,20,21,22,30,31,32,666,9999}`; total declared values 34
(33 local + `9999`).  `666` is just an ordinary label number in `sendval`.

There are **80 `goto` statements**:

* 79 are intra-routine and target a label declared in the same routine;
* one is `goto 9999` at line 64 inside `jumpout`, a **non-local goto** to the
  main block's label at line 779.

No other routine jumps to `9999`, and there are no gotos from one non-main
routine to another routine's label.  The only `9999` reference is line 64.

**Targets.**  "line -> target" below; a bracketed `x2` means two `goto`s on
that line.  Definitions are at the target lines.

| routine | target definitions and goto sources |
|---|---|
| `jumpout` | `9999@779 <- 64` (**non-local**) |
| `idlookup` | `31@126 <- 125`; `32@151 <- 147,148` |
| `modlookup` | `31@193 <- 182` |
| `poplevel` | `10@250 <- 248` |
| `getoutput` | `20@253 <- 255,258,262,268,299,305`; `30@288 <- 279`; `31@306 <- 253,255,259,302` |
| `sendout` | `20@326 <- 335,344` |
| `sendval` | `666@372 <- 360,363,371`; `10@378 <- 371` |
| `sendtheoutput` | `21@382 <- 396,400,407,411,427,459`; `2@451 <- 396,410`; `22@459 <- 451` |
| `linesdontmatch` | `10@463 <- 461,463` |
| `primethechangebuffer` | `22@473 <- 467,468`; `30@473 <- 470`; `10@478 <- 467,475` |
| `checkchange` | `10@500 <- 479,485,493,499` |
| `getline` | `20@501 <- 514` |
| `skipahead` | `30@530 <- 527,529` |
| `skipcomment` | `10@541 <- 534,538,540` |
| `getnext` | `31@612 <- 544,547`; `20@543 <- 566,588,609 x2,611 x2`; `30@578 <- 570,572,574` |
| `scannumeric` | `21@617 <- 620,624,630,631`; `30@640 <- 633,640` |
| `scanrepl` | `31@661 <- 657`; `30@696 <- 667,690,692`; `22@646 <- 692`; `21@676 <- 680,684` |
| `scanmodule` | `30@729 <- 715`; `22@713 <- 718,719,720,726`; `10@740 <- 733,734` |

**No jump enters a loop or case from outside.**  I checked this mechanically:
for every goto, the structured-statement stack at its target (begin/case/
record/repeat nesting) is a prefix of the stack at the goto; i.e. every jump
stays at the same level or leaves one or more constructs.  No goto enters a
`for`/`while`/`repeat`/`case`/`begin` that does not contain the goto.  Patterns
that look unusual but are legal and must be handled:

* **Reswitch / restart at a case or function head.**  `goto 20` in `sendout`
  goes to the label immediately before the `case` (326) from inside its arms;
  `goto 21` in `sendtheoutput` goes to the label before its 30-arm `case`
  (382) from arms and from the post-case numeric scanner; `goto 20` in
  `getoutput` and `getnext` goes to the function's first statement (253, 543),
  i.e. a restart of the whole function body, not a structured loop.
* **`goto 2` in `sendtheoutput`** (396, 410) jumps from inside the `case`
  *forward* over the rest of the `case` and over the `goto 22` to a label at
  the `while` body level (451).  Label `2` at 451 collides with the case label
  `2:` at 443; the target is the one at 451.  Label 22 is at 459 after the
  loop, so `goto 22` exits; `goto 21` at 459 is another reswitch.
* **Labels inside case branches.**  `getnext`'s `30@578` is inside the
  `64:` branch's section-name `while true` loop; `scanrepl`'s `31@661` is in
  the `39:` branch's inner `while`, and `21@676` is inside the `2:` branch's
  verbatim loop.  These labels are targeted only from within their branch;
  they are loop exits/continues and must not be confused with same-numbered
  case labels elsewhere.
* **`goto 666` in `sendval`** (360,363,371) jumps out of the case to the
  post-case block at 372, bypassing `goto 10` (378).  `goto 10` from the
  `others` arm (371) goes to the function end, so 666 and 10 are distinct
  forward exits.
* **`goto 10` from inside a `for`** (`linesdontmatch`, 463) and from inside
  `repeat`/`while` (`primethechangebuffer` 475, `checkchange` 499, etc.) must
  leave the construct.
* **Label at end of routine** (`10:end;` at 250, 378, 463, 478, 500, 541,
  740): a label may be immediately followed by `end`/`;` with no statement;
  make the label block simply fall through to the routine exit.
* **`goto 20` in `getline`** (514) is a backward jump from inside an `if` block
  to the first statement (501); it forms the change-file retry loop.  Do not
  assume backward labels are loop headers only when preceded by `while`.
* **`goto 30` in `scanrepl`** (667,690,692) targets line 696 *after* the
  `while true` loop (the trailing `end;end;` before `30:` closes the case and
  loop); it is an exit.  `goto 22` in the same routine targets the top of the
  loop at 646 from inside the case arm at 690/692 and restarts it.
* **`goto 30` in `scanmodule`** (715) exits the `while true` loop to 729;
  `goto 22` (718-726) restarts at 713; `goto 10` (733,734) exits from inside
  the post-loop case to the routine end at 740.

The mechanical nesting check is strong evidence for a CFG lowering, but do
not rely on it to justify a naive `loop`/`break` rewrite: the mixture of
backward jumps to case heads and forward jumps from inside a case to a label
after it (sendtheoutput) is exactly where pattern-matching gets fragile.

**`9999` in main.**  Label declared in the program header (line 2), defined
at 779: `9999:if stringptr>256 then begin ... end;` followed by the history
check and `end.`.  Normal execution falls through into this finalization;
`goto 9999` from `jumpout` also enters it in the raw program.  It finalizes
the pool file (writes `*` + 9-digit checksum), prints the string-count line,
prints the history message, and then ends.  With the change-file replacement
`jumpout -> halt(1)` there are zero gotos to `9999`; the label can be parsed
and ignored, and normal flow still executes the finalization.  If you instead
keep `goto 9999`, see 3.3 for a generic non-local-goto design.

### 2.9 Runtime text/file semantics

`inputln` (103-111) is the exact contract the runtime must provide:

```pascal
function inputln(var f:textfile):boolean;
var finallimit:0..bufsize;
begin limit:=0; finallimit:=0;
  if eof(f) then inputln:=false
  else begin
    while not eoln(f) do begin
      buffer[limit]:=xord[f^]; get(f); limit:=limit+1;
      if buffer[limit-1]<>32 then finallimit:=limit;
      if limit=bufsize then begin
        while not eoln(f) do get(f);
        limit:=limit-1;
        if finallimit>limit then finallimit:=limit;
        writeln(termout); write(termout,'! Input line too long'); loc:=0; error;
      end;
    end;
    readln(f); limit:=finallimit; inputln:=true;
  end;
end;
```

Consequences:

* `f^` must return the **current unread byte after `reset`** (no initial
  `get` is done by TANGLE).  `get(f)` advances one byte.  `eof` is true only
  when no byte remains; `eoln` is true at CR, LF, or EOF (peek semantics).
* `readln(f)` consumes from the current cursor through the next CR/LF/EOF,
  treating CRLF as one terminator.  It is called after the content loop even
  when the line ended at EOF.
* All bytes up to a line terminator are stored in `buffer`; trailing blanks
  are excluded only by setting `limit:=finallimit`.  `limit` can reach
  `bufsize` transiently (100 in raw; 1000 after TL-style change file) and is
  then decremented; `buffer[limit]` and `buffer[limit+1]` are later used as
  sentinels, so the array must retain indices through `bufsize`.
* On a too-long line, TANGLE prints the message, calls `error` (history=2),
  drains the rest of the line, drops the last stored character, and continues
  with `limit` decremented.
* `xord` maps input bytes to `buffer` values.  In raw TANGLE (lines 87-90),
  `xchr[1..31]`, `xchr[128..255]`, `xchr[0]`, and `xchr[127]` are spaces, so
  `xord` folds 0..31 and 127..255 to 32; only 32..126 map identically.  The
  TL-parity change hunk `[2.17]` enables 8-bit characters.  If you test
  high-byte WEB inputs, know which behavior you intend; ordinary ASCII
  `.web` files never expose the difference.
* `write`/`writeln` to `Pascalfile`/`pool` emit raw bytes and LF line endings
  (TANGLE opens them in binary mode on Windows).  Terminal output (`termout`,
  or `output` after our change file) uses the host text newline (CRLF on
  Windows); the reference writes its banner, progress, errors, and `Done.`
  all to **stdout**, with stderr empty for TANGLE's own diagnostics.
* `break(f)` is a legacy "flush file's output buffer" operation.  After the
  change file maps `termout` to `output`, the four calls become
  `break(output)`, which must flush stdout.  With a File-backed output, a
  flush is a no-op.  `break` is **not** Pascal's loop-break statement.
* Width formatting: all 10 uses are `:1`; implementation may ignore widths
  (as the existing runtime does) or honor them as a minimum.  There are no
  real numbers and no precision fields.  `write` booleans never occurs.
* Output files in the current runtime are unbuffered (`File` writes), so no
  explicit close is needed; stdout is buffered and must be flushed at normal
  exit, at `break(output)`, and before `halt`.

`error` (50-62): prints a phase-one or phase-two location using `termout`,
then `break(termout); history:=2;`.  It never exits.  `jumpout` is called only
after `history:=3` (every call site sets 3 immediately before it).  The main
history messages are at 794-800; `history` is 0 (spotless), 1 (warning),
2 (error), 3 (fatal).

### 2.10 TANGLE's exit status and the reference differences

Raw TANGLE has no `halt`: it always falls off `end.` and exits 0, even after
`history:=2/3` (after printing the appropriate history line).  TeX Live's
Web2c build: (a) `jump_out` is `uexit(1)` (immediate exit, skipping the
`9999` finalization), and (b) after printing history it exits 1 unless
history is 0 or 1.  `changes/tangle.ch` mirrors this with:
`jumpout -> halt(1)` and, after the history print, `new_line; if history>1
then halt(1);`.  Keep the two cases straight when comparing goldens.

Other raw-vs-TeXLive differences worth recording in tests:

* raw banner: `This is TANGLE, Version 4.6`; TeX Live: `... Version 4.6
  (TeX Live 2026)` (and a trailing blank line with the `new_line` before
  exit).  A tiny banner change or test normalization is needed for byte-exact
  TL output.
* raw constants are the 4.6 limits (`bufsize=100`, `maxbytes=45000`, ...);
  TeX Live's change file raises them (`bufsize=1000`, `maxbytes=65535`,
  `maxtoks=65535`, `maxnames=10239`, `maxtexts=10239`, `hashsize=8501`,
  `stacksize=100`, `maxidlength=50`, default unambig length 32) and changes
  numeric encoding to 32-bit / base 2^30.  This changes which inputs are
  accepted and how numeric macros are encoded; test with TeX Live's limits
  only if you apply the corresponding hunks.
* raw output casing uppercases identifiers and removes underscores (original
  TANGLE).  TeX Live's default is mixed-case (keeps case, removes
  underscores); options `-lowercase`, `-uppercase`, `-underline`,
  `-mixedcase` change it.  `changes/tangle.ch` implements these options via
  `host_option_bool`/`host_option_int`.
* raw TANGLE maps non-ASCII bytes to spaces; TeX Live enables 8-bit input
  with hunk `[2.17]`.

---

## 3. Code-generation design

The existing architecture (state struct + methods of `ProgramState`, generated
once per program) is a good fit.  What follows is concrete guidance; the
current tree has already grown most of this for TANGLE (CFG, record structs,
`Selector::Deref`, params, etc.), so treat this as the checklist/invariants
rather than a green-field proposal.

### 3.1 Types and values

* Keep `Type::{Integer, IntegerRange, Char, Boolean, Array, File}` and add
  `Record { name, fields: Vec<(String, Type)> }`.  Record fields are all
  scalars in `outputstate`; emit:

  ```rust
  #[derive(Clone, Copy)]
  struct Rec_outputstate { f_endfield: i32, f_bytefield: i32, f_namefield: i32,
                           f_replfield: i32, f_modfield: i32 }
  ```

  The `f_` prefix avoids Rust keywords/name clashes.  Derive `Copy`/`Clone`
  so arrays of records (`[Rec_outputstate; 50]`) can use `[default; 50]` and
  whole-record assignment is a plain copy.  If a future record is not `Copy`
  use `std::array::from_fn`/`clone_from_slice` for defaults and assignment.
* `Type::Array` keeps `{ base, len, element }`; parse `array[a,b] of T` as
  nested arrays (`array[a] of array[b] of T`), with the first index outermost.
  Then `bytemem[w,k]` indexes `Vec<Vec<i32>>` in source order and
  `bytemem` has `2` outer rows, each `45001` long.  `char` index = base 0,
  len 256.  `stack`/`outcontrib` use base 1; lower every index by `base` then
  cast to `usize`.  Using `Vec` for all arrays (as the current emitter does)
  avoids putting a ~330 KB `ProgramState` on the stack; if fixed Rust arrays
  are used instead, box the state or expect a stack-size risk in debug builds.
* `File(Char)` maps to `runtime::TextFile`.  Do not apply the Web2c
  `text_char == ASCII_code` hunk unless the compiler supports files of
  integer-subrange elements; it is unnecessary for our compiler (a plain
  `char` file is fine).  If you do apply it, `f^` becomes `ASCIIcode` and
  `xord[f^]` must accept an integer index.
* Defaults: integers/chars 0, booleans false, records all-field defaults,
  arrays `[default; len]` (or Vec equivalent).  TANGLE initializes all data
  before use, so default values are not observable, but deterministic
  defaults make generated Rust safe.

### 3.2 Designators, fields, arrays, file buffer

Replace `Designator { name, indices }` with an ordered selector list
`Vec<Selector>` where `Selector::{Index(Expr), Field(Ident), Deref}`.  Then
walk the type: `Index` requires `Array` (or `char`, for a file buffer only
via `Deref`), emits `[((idx as i64) - base) as usize]`, and yields the element
type; `Field` looks up a `Record` field and emits `.f_name`; `Deref` requires
`File(Char)` and emits `.peek()` (a value; reject as an assignment target).
This covers `curstate.replfield`, `tokstart[curstate.replfield+3]`,
`bytemem[w,k]`, `buffer[limit+1]`, and `f^` uniformly.  `emit_lvalue` must
allow record fields, whole records and function result names; reject
whole-array assignment and `f^`.

`Outputstate`'s simple field reads/writes are the only record operations, but
whole-record copy is required (`stack[stackptr]:=curstate` and the reverse).
The type equality for records must be structural (or keyed by the named type)
so assignment passes.

### 3.3 Control flow and goto: use a CFG

The robust design is a per-routine control-flow graph lowered to a state
machine.  The current emitter's shape is suitable:

```
fn fn_getnext(&mut self, host: &mut Session) -> i32 {
    let mut __pc: usize = <entry>;
    let mut __ret: i32 = 0;      // functions only
    loop {
        match __pc {
            <block> => { <statements>; __pc = <next>; }
            ...
            _ => break,
        }
    }
    __ret
}
```

Build the CFG by compiling each statement with its continuation block:
`if`/`while`/`repeat`/`case` create condition/dispatch blocks; `for`
pre-evaluates start/end into function-local temps (because labels/gotos may
cross blocks), assigns the control variable, and branches; a `Labeled`
statement allocates/resolves the target block (preallocate all declared
labels first); `Goto(label)` emits a block ending in `__pc = target`, and
`goto` targets must be looked up in the current routine only.  Every
non-linear control construct should set `__pc` explicitly; no implicit
fallthrough in the match arms.  The existing `active_labels` map + trampolines
is one valid implementation.  For `case` emit a chain of `if sel == ...`
checks or a Rust `match` that only sets `__pc`; evaluate the selector once
into a temp (its arms must not re-evaluate it), and default to the next block
when there is no `others`.

Alternative "structured" lowerings are possible (`'label: loop { ... }` for
label at loop head, `break 'label` for exits), but `sendtheoutput`'s
`goto 2`/`goto 21` and `getnext`'s function-top restarts make ad-hoc pattern
matching fragile.  A CFG is the reliable answer and is already in the tree.

`for` details in a CFG: evaluate both bounds **once** into temps; use
`<=`/`>=`; use `wrapping_add`/`wrapping_sub(1)` for the step; branch past the
body when start>end; the body's continuation is the increment block.  Do not
emit `for x in start..=end` because `goto` can exit the body.

### 3.4 Non-local `goto 9999`

Preferred with the change file: replace `jumpout` by `halt(1)` (as
`changes/tangle.ch` does).  Then no non-local edge remains; `9999` is only a
normal fall-through label; exit status is handled by `halt`/the end-of-main
check.  This matches Web2c's behavior and saves the compiler from a hard
feature.  `halt(code)` is a tiny runtime builtin (`flush stdout; process::exit
(code)`); note `halt` must flush stdout and any buffered Pascal outputs.

If you want to compile **unmodified** `tangle.p` (and preserve raw TANGLE's
finalization-on-fatal behavior), implement the non-local goto generically:

1. Define a zero-sized `runtime::JumpOut` error type.
2. Make every user routine that can transitively reach `jumpout` return
   `Result<T, JumpOut>` (uniformly for all routines is simplest; TANGLE has
   no recursion).  `jumpout` becomes `return Err(JumpOut)`.
3. At every call to a user routine, propagate with `?`.  For procedure calls
   this is easy; for function calls used in an expression, emit
   `self.fn_x(host, args)?`.  Evaluate arguments into locals first (also
   required for Rust borrow reasons, see 3.6).  A copy-in/copy-out var arg
   must write back only on success, or write back before `?`; note
   `inputln` cannot jump out, so either policy is fine for TANGLE.
4. Main: compile the statements before label `9999` inside a closure returning
   `Result<(), JumpOut>`, call it and discard the result, then emit the
   finalization at/after `9999` and the history handling.  A `goto 9999`
   reached from `Err` skips the rest of the pre-finalization body exactly as
   the label jump does.  Normal `Ok` also falls into finalization.  If there
   were code after `9999` that could itself jump, wrap that too; in TANGLE the
   finalization only calls builtins and writes, so it is plain.
5. Exit status: without the change file, raw TANGLE ends with status 0; if you
   want TL status, use a post-history `halt(1)` (or inspect `history` in main).
   This is independent of how non-local goto is implemented.

Do not use `panic!`/`catch_unwind` for `jumpout`: it interacts badly with
`&mut self`/`host` unwinding and obscures real panics; the explicit `Result`
is small and deterministic.  The current change-file route avoids all of
this and is recommended for the primary target.

### 3.5 Function results, parameters, and calls

* Emit `let mut __ret: T = default;` at the start of functions; map
  `fnname := expr` to `__ret = expr`; every normal exit emits `return __ret`.
  For CFG routines, the "exit" block returns `__ret` (and the state-machine
  loop's `break` falls through to the return).  Do not emit a result local
  for procedures.
* Value parameters must be `mut`; `appval` mutates `v`.  Copying by value is
  otherwise correct; records/arrays would need `.clone()` if ever passed, but
  TANGLE only passes scalars and one var file.
* `var` params: the only one is `inputln(var f:textfile)`.  The emitter's
  copy-in/copy-out lowering (clone to a temp, pass `&mut temp`, then assign
  back) is correct and avoids borrowing `self.v_webfile` while `self` is
  mutably borrowed.  Indirect `&mut` into a field would be nicer but fights
  `&mut self`; the clone is fine.  Keep copy-back even on all paths; for a
  var parameter that could `halt`, no copy-back is needed.
* Hoist **all user-call arguments** into locals before invoking a user
  routine.  Two reasons: (a) nested user calls in an argument list otherwise
  try to borrow `self`/`host` twice (`scannumeric(idlookup(1))` at 719 is the
  concrete TANGLE case); (b) it makes `Result` propagation/order explicit.
  The current emitter binds each argument in a prelude; that is the right
  fix.  A temp name must be unique (the current emitter has a counter).
* Parameterless user calls are bare identifiers when used as statements
  (`initialize;`, `error;`, `jumpout;`); the parser currently turns a bare
  designator into a call, but watch the distinction from a constant
  identifier (constants are not calls).

Two concrete Rust traps hit while compiling a TANGLE snapshot at ~11:33:
(i) `appval`'s value parameter needed `mut`; (ii) `self.fn_scannumeric(host,
self.fn_idlookup(host,1))` failed with E0499/E0499.  Both are fixed in the
current tree (`mut` in the routine signature; prelude argument binding), and
the generated TANGLE then built and ran.  Keep dedicated regression tests for
both, because they are easy to reintroduce when touching signatures/calls.

### 3.6 Expressions, operators, and file calls

* Emit `&&`/`||` for `and`/`or`; `!` for `not`; comparisons `== != < <= > >=`;
  `div`/`mod` as `/`/`%` on `i32`; arithmetic with `wrapping_*`.  Parenthesize
  every binary expression (the current emitter does), so Pascal precedence
  cannot be lost in Rust.
* `abs(x)` = wrapping/checked abs (no i32::MIN in TANGLE); `chr(x)` = cast to
  `u8`; `ord` unused; `eof/eoln` are `TextFile::eof/eoln`.
* `f^` -> `file.peek()`; `get(f)` -> `file.get()`; `readln(f)` ->
  `file.read_ln()`; `read(f,var)` would be `read_char` (TANGLE has none).
  `inputln` works if `peek` is the current unread byte and `get` advances.
* `write`/`writeln`: all TANGLE calls pass the file as the first argument.
  `output` (after our change file) is a virtual target: emit `host.write_*`.
  For a real file variable, call methods on the file (`write_bytes`,
  `write_char`, `write_int`, `write_newline`) or generate a small helper.
  Keep support for the POOLtype form (no explicit file -> stdout) so the
  existing target does not regress.  Width: accept and ignore, or pad to
  minimum; TANGLE's only width is 1.  `writeln` with just a file writes one
  newline; `writeln` with no arguments is not used in TANGLE.
* `reset(f)`: rewind input; `rewrite(f)` / `rewrite(f,'TTY:')`: create/truncate
  output or bind terminal.  With the change file, only `reset(webfile)`,
  `reset(changefile)`, `rewrite(Pascalfile)` remain; pool is lazy.
* `break(f)`: flush that file (stdout for `output`); do not confuse with a
  loop `break`.  The lexer currently lexes `break` as an identifier, which
  is fine for the builtin call form.
* `halt(code)`: flush stdout then exit; `fail(msg)` is the POOLtype host
  primitive and is not called by TANGLE.

### 3.7 Runtime file/CLI shape

The runtime needs `TextFile` with both input and output modes (already
present): Input = bytes + cursor, Output = path + lazily opened `File`, with
`peek/get/read_char/read_ln/eof/eoln`, output `write_*`, `reset`/`rewrite`,
`break` (flush), and lazy creation for `pool`.  `TextFile` cloning for the
`inputln` var parameter is O(n) for input; acceptable now, or use an
`Rc<RefCell<Input>>` handle so clones share the cursor (copy-in/out still
needs the shared cursor).  Don't share output `Rc` across independent reader
and writer semantics in a way that makes `rewrite`/`reset` wrong.

Output files should write raw bytes and LF (`.p`/`.pool`); stdout uses CRLF on
Windows.  `write_newline` differs by target; `Pascalfile`/`pool` must not go
through the stdout path.  Flush stdout before `halt`, at normal end, and on
`break(output)`.  A normal `process::exit` inside `halt` skips destructors, so
flush explicitly.

### 3.8 What to watch in the existing tests

The tangle fixture suite under `tests/fixtures/tangle` is already very broad
(CLI, identifier options, changes, real pooltype/tangle jobs).  For the
Pascal subset specifically, add small `.p` or regenerated-in-memory tests
for the items in section 5.  In particular, a full self-host run should:

1. compile `tangle.web + changes/tangle.ch` to `tangle.p` with the reference
   tangle;
2. compile that `tangle.p` with `web2rust --target tangle`;
3. run the result on `tangle.web + tangle.ch` and compare the generated
   `tangle.p`/`tangle.pool` and stdout against the reference.

At ~11:35 the generated TANGLE (from the then-current change file) built
after the two temp fixes and ran on `tangle.web`; with the older, unchanged
change file it produced the expected original-style uppercase output and
exit 0.  That is the strongest end-to-end smoke test; keep it in the loop as
the change file grows.

---

## 4. What to change in `tangle.web` vs support generically

The current `changes/tangle.ch` is already a good example of the intended
split: it contains only host/library semantics, no CLI parsing or kpathsea.
When regenerating `tangle.p` from `tangle.web` + this change file, the
construct census in section 1 changes slightly (e.g. `term_out`,
`rewrite(termout,'TTY:')`, `rewrite(pool)`, `goto 9999` disappear;
`host_option_*`/`halt` appear), but the language features and local goto
structure remain the same.  The following is the minimal policy.

### 4.1 Supported generically (no change-hunk needed)

| feature | generic implementation |
|---|---|
| `const`, subranges, named types, `packed`, record, multi-dim arrays, file types | type system/codegen (section 3.1) |
| functions/value params/`var` file params, result assignment | methods with `__ret`, `mut` value params, copy-in/copy-out var params |
| `case` + `others` + comma label lists (no ranges) | parser/AST + CFG |
| local labels and `goto` (all 79 intra-routine jumps) | per-routine CFG state machine |
| `for`/`while`/`repeat`/`if`/nested blocks | CFG or structured lowering |
| short-circuit `and`/`or`, `div`/`mod`, 32-bit wrapping integers | Rust operators / wrapping ops |
| `write/writeln` to a file, `writeln(file)`, widths (`:1`) | file-targeted write, ignore width |
| `f^`, `get(f)`, `eof`, `eoln`, `readln(f)` | TextFile peek/get/eof/eoln/read_ln |
| `break(file)` | flush that file/stdout |
| `rewrite(f)` / `reset(f)` with no filename | bind program file parameters by host |
| `rewrite(f,'TTY:')` if you do not take the ch shortcut | runtime TTY alias to stdout |
| `halt(code)` (host extension), `host_option_*` if using TL-parity hunks | tiny runtime/host builtins |
| program file parameters, paths, extensions, default change file, exit code | host CLI/runtime, not WEB source |

`f^`/`get` are easy enough that I would implement them generically rather than
patch `inputln`; they are also used by TeX's `input_ln`.  Similarly `break`
is a two-line runtime builtin and avoids touching four call sites and the
`update_terminal` macro.

### 4.2 Minimal change-file hunks for a Rust-target TANGLE

If starting from unmodified `tangle.web`, the smallest useful `.ch` is
roughly (current file already does the non-parity parts):

1. **Terminal file** (`@<Set init...@>`, tangle.web 524-525; globals 516-517):
   map terminal to standard `output` or delete `term_out` and route prints to
   `output`.  The current approach `@d term_out==output`, remove
   `@!term_out:text_file`, remove `rewrite(term_out,'TTY:')` is clean and
   avoids needing a TTY filename in the compiler.  Keep `@d update_terminal
   == break(term_out)`; after substitution it becomes `break(output)`, which
   the compiler/runtime supports (or change it to a no-op / host flush).
2. **Pool lazy open** (tangle.web 564-565): `rewrite(Pascal_file); rewrite(pool);`
   → `rewrite(Pascal_file);` and let the runtime open the pool on first write.
   Without this, an empty `.pool` appears for programs with no strings
   (raw TANGLE behavior) whereas TL leaves no pool file.
3. **`jumpout`** (tangle.web 680-697): `procedure jump_out; begin goto
   end_of_TANGLE; end;` → `begin halt(1); end;`.  This removes the only
   non-local goto and matches Web2c's immediate fatal exit.  The `label
   end_of_TANGLE`/`9999:` label can remain (unreferenced) or be removed by
   hunks; if removing it, also remove `@d end_of_TANGLE`/the program label
   and adjust the finalization label.  Leaving a harmless unused label is
   less risky for line/module numbering.
4. **Exit status** (tangle.web 3246-3257, 3299-3305): after printing history,
   `new_line; if history>1 then halt(1);`.  The `new_line` matches TL's
   trailing blank line; without the halt, raw TANGLE exits 0 on errors.
   `halt` needs a host primitive.  Alternatively, inspect `history` in the
   generated `main` and call `finish_with_status`, avoiding a WEB-visible
   extension.  `jumpout`/`halt` still needs an exit primitive.
5. **Banner** (tangle.web 70 / raw line 758): if comparing byte-for-byte with
   TeX Live, change the banner string to include `(TeX Live 2026)`; otherwise
   accept the original `TANGLE 4.6` banner.  This is a test-fixture decision,
   not a language feature.  The current `changes/tangle.ch` does not patch
   the banner; the reference probe showed `This is TANGLE, Version 4.6 (TeX
   Live 2026)`.
6. **Optional TL parity (larger, not needed to compile the language):**
   identifier options and case smashing, 8-bit `xchr`, larger table limits,
   32-bit numeric encoding, extra numeric-overflow guards, letters `div/mod`.
   `changes/tangle.ch` now contains these.  The needed hunk list and WEB
   references are:
   * `[1.8]` constants `buf_size/max_bytes/max_toks/max_names/max_texts/hash_size`
     and `stack_size/max_id_length/unambig_length` (tangle.web 182-198);
   * `[2.17]` 8-bit `xchr` (tangle.web 482-484) — optional; **do not** also
     apply `[2.12] text_char==ASCII_code` unless files of `ASCIIcode` are
     supported; our plain `char` file works without it;
   * `[5.38] ww/zz` and `equiv` widened to `integer` (tangle.web ~742-753,
     873-880, 945, 971); `[5.47]` options globals;
   * `[6.50]/[6.53]` `chopped_id`/`s` bounds to `max_id_length`; `[6.58]/[6.63]`
     case-smashing options; `[6.64]` numeric offset `@'10000000000` and lazy
     pool opening;
   * `[9.89]` numeric offset; `[10.105]/[10.110]` lowercase `div/mod`;
     `[11.114]/[11.116]` lowercase operator/identifier output; `[11.119]`
     INT_MAX/10 guard;
   * `[14.157]/[14.158]` larger numeric range/coding; `[14.160]-[14.162]`
     overflow guards in `scannumeric`; `[16.173]` reject strings as macro
     names; `[18.182]` newline/exit status.
   * Runtime-fed options: `force_uppercase`, `force_lowercase`,
     `allow_underlines`, `strict_mode` booleans, `unambig_length` integer,
     read in `initialize` after `name_ptr:=1; string_ptr:=256;
     pool_check_sum:=271828;` via `host_option_bool('uppercase')` etc.
     Defaults (TL): mixed-case (both false), loose comparisons, underlines
     off, unambig length 32; `-length=N` clamps to 1..max_id_length (50),
     non-numeric/0/negative -> max_id_length.  `-underline`/`-underlines`
     are aliases.  The current ch uses these four builtins; the codegen
     builtin table must include them (string literal arguments!) before the
     generated TL-parity TANGLE compiles.

Do **not** copy Web2c's `tangle.ch` wholesale: it contains kpathsea/getopt
Pascal emulation, C stdio (`getc`, `fflush`, `uexit`), `const_c_string`
globals, `parse_arguments`, and parametric2 macro changes (the last are not
used by `tangle.web`).  Our runtime owns CLI/files; our own change file only
needs the handful of host-facing hunks above.

### 4.3 CLI and file naming (runtime, TANGLE target)

Reference behavior to emulate (from `tangle.exe --help` and the fixture
suite; unless the target is deliberately original TANGLE):

* `tangle [OPTION] WEBFILE[.web] [{CHANGEFILE[.ch]|-} [OUTFILE[.p]]]`.
* One to three positional arguments.  If the change-file argument is omitted
  it is an empty (NUL) file; `-` also means empty.  Default Pascal output is
  the WEBFILE basename with `.web` replaced by `.p`; default pool has `.pool`.
  An explicit OUTFILE is extended with `.p` if its basename has no dot;
  pool is the OUTFILE stem/suffix with `.pool` (e.g. `out.xyz` → `out.xyz`
  and `out.pool`; `out` → `out.p` and `out.pool`).
* `.web`/`.ch` extensions are appended when the basename has no dot (kpathsea
  rule; see the existing `add_default_extension` helper/tests).
* Bind the four Pascal program file parameters in order:
  `webfile` ← WEBFILE (input), `changefile` ← CHANGEFILE (input; empty if
  omitted/`-`), `Pascalfile` ← OUTFILE default (output), `pool` ← pool path
  (output, lazily created per ch).  `reset(webfile)`/`reset(changefile)`
  rewind the loaded input; `rewrite(Pascalfile)` creates/truncates the output;
  `rewrite(pool)` is removed by the change file, otherwise opens the pool.
* Options (TL parity): `-help`/`--help`, `-version`, `-lowercase`,
  `-uppercase`, `-mixedcase`, `-underline`/`-underlines`, `-strict`,
  `-loose`, `-length=N`; unknown option diagnostics to stderr, exit 1.  The
  current runtime already implements a TANGLE mode and host options; keep
  its tests as the source of truth for the exact help/usage wording.
* Streams: TANGLE's own banner/progress/errors/`Done.`/history go to
  **stdout** (stderr empty); CLI/open failures use stderr.  Exit 0 on
  history 0/1, 1 on history >=2 (or fatal).  Raw TANGLE always exits 0;
  `changes/tangle.ch` supplies the TL-compatible status.
* `-` as the WEBFILE is a filename in TL?  The fixture suite has
  `dash-as-web-file` observation; don't special-case `-` for WEBFILE, only
  for CHANGEFILE.

---

## 5. Small validation cases to add, in order

These are deliberately small `.p` snippets (or tiny `.web` inputs) that each
exercise one new feature.  Compile each with `web2rust` and run the binary;
where a file/CLI is involved, use the TANGLE target or a temporary target
fixture.  Keep the full `tangle.web` self-host as the final test.

1. **Consts/subranges/arrays/for**:
   `program P; const n=3; type t=0..n; var a:array[0..n]of integer;i:t; s:integer;
   begin s:=0; for i:=1 to n do begin a[i]:=i*i; s:=s+a[i]; end; writeln(s:1); end.`
   Expect `14` (or check width handling).  Exercises named const in type
   bound, `for`, array base 0, width.
2. **Lower-bound and multi-dim arrays**:
   `var a:array[1..3]of integer; b:packed array[0..1,0..2]of integer;`
   assign `a[1]..a[3]`, `b[1,2]`; print.  Exercises base-1 offset and row/
   column layout; also a char-indexed array `c:array[char]of integer;
   c['A']:=65;` and integer index into `array[0..255] of char`.
3. **Record/array of records**:
   `type r=record x:0..9; y:0..9; end; var p,q:r; a:array[1..2]of r; begin
   p.x:=1;p.y:=2; a[1]:=p; q:=a[1]; writeln(q.x+q.y); end.`  Expect `3`.
   Covers field lvalues, whole-record copy, array-of-record default/copy.
4. **Function result/value params**:
   `function f(x:integer):integer; begin x:=x+1; f:=x*2; end; begin writeln(f(4)); end.`
   Expect `10`; covers mutable value parameter and result variable.  Add
   `if` with early result assignment and a local label/goto exit.
5. **Recursion-free nested calls**:
   `function g(x:integer):integer; begin g:=x+1; end; function h(y:integer):integer; begin h:=y*2; end; begin writeln(h(g(1))); end.`
   Expect `4`.  This is the borrow-checker trap (inner call as argument).
6. **`f^`/`get`/`eoln`/`eof`/`readln` + var file**:
   A program with `var f:textfile; c:integer; n:integer; begin reset(f);
   n:=0; while not eof(f) do begin while not eoln(f) do begin c:=f^; get(f);
   n:=n+1; end; readln(f); end; writeln(n); end.`  Use inputs with LF,
   CRLF, CR-only, no final newline, blank lines, trailing spaces.  Verify
   exact count and that a helper `function inputln(var f:textfile):boolean`
   updates the caller's cursor (copy-in/out for var file).  Then run the real
   `inputln` logic on `tangle.web` lines.
7. **`write`/`writeln` to files + `break`**:
   `rewrite(f); write(f,'ab'); writeln(f); break(f);` then close; check the
   file contains `ab\n` and stdout separately.  With TANGLE target, check
   `.p`/`.pool` are LF on Windows while stdout is CRLF.
8. **Short-circuit**:
   `var a:array[0..2]of integer; i:integer; function boom:boolean; begin
   writeln('boom'); boom:=true; end; begin i:=3; if (i<2) and boom then
   writeln('bad'); if (i=3) or boom then writeln('ok'); end.`
   Expected `ok` only (a true non-short-circuit implementation prints
   `boom` once).  Also test an index guard like
   `while (i<3) and (a[i]=0) do i:=i+1;`.
9. **`case` with lists, empty arm, `others`, no fallthrough**:
   `case x of 1,2: writeln('a'); 3:; others: writeln('d') end;` for x=1,
   2, 3, 4 and a case with no `others`.  Exercise selector evaluated once
   using a function with a side effect.
10. **Goto patterns** (most important):
    * forward out of a nested `for`/`while` to a label after it (linesdontmatch
      pattern);
    * backward `goto` to a label at the top of a `while` body (continue
      pattern), including label in a `case` arm (scanrepl `21` pattern);
    * `goto` from inside a `case` to a label after the `case` and then a
      second `goto` back to the case head (sendtheoutput `2`/`21` pattern);
    * label inside a case branch whose enclosing inner loop contains the goto
      (getnext `30` pattern);
    * label at `end`/empty statement; number `666` or another non-contiguous
      value; same number in two different routines (scope isolation);
    * a `case` label equal to a declared goto label (`sendtheoutput`'s `2` vs
      case arm `2`);
    * a function with a restart label at its first statement (`getoutput`/
      `getnext` `20` pattern).
    A reduced hand-written `sendtheoutput` skeleton or generated-Pascal
    excerpts with these labels are ideal unit tests.
11. **Non-local `goto 9999`** (only if compiling raw `tangle.p` without the
    `jumpout -> halt` hunk):
    a small Pascal program with `label 9999;` in the main block, a nested
    function/procedure that calls a helper doing `goto 9999`, a `for`/`case`
    active below it, code after the call that must not run, finalization
    after `9999:` that must run, and an outer procedure chain at least 3
    levels deep.  Verify the finalization runs and the skipped code does not.
12. **Integer/div/mod edge checks**:
    `(-7) div 2 = -3`, `(-7) mod 2 = -1`, `7 div (-2) = -3`, `7 mod (-2) = 1`
    (Pascal truncation/sign rules; TANGLE itself only uses non-negative
    operands); constants 536870839, 214748364, 268435456, 134217728; a
    `for` whose start>end is skipped; `downto` 3..1.
13. **8-bit/string/char lexing**:
    char literal `''''`, string `'can''t'` with doubled apostrophe, `' '`,
    `xord[chr(0)]`, `xord[' ']`; high-byte input only if you apply the 8-bit
    hunk (otherwise expect mapping to spaces).
14. **End-to-end TANGLE**:
    regenerate `tangle.p` from `tangle.web` + current `tangle.ch`; compile
    with `--target tangle`; run on `tangle.web` + `tangle.ch`; compare
    generated `.p`/`.pool` and stdout/exit with the reference (per fixture
    suite).  Also run with `-` change, no change, `-uppercase`, `-lowercase`,
    `-underline`, `-length=N`; check no empty pool when no strings; check
    the fatal path (`jumpout`/`halt(1)`) and history exit codes.

---

## 6. Quick checklist against the current tree (snapshot ~11:40)

* Lexer: `others` needs to be a keyword/token; `break`/`halt`/`host_option_*`
  can stay identifiers and be resolved as builtins.  `^` already lexes as
  `Caret`; `..`, strings with doubled quotes, and comments are handled.
* Parser/AST: const, functions/parameters, records, multi-dim arrays, case
  with `others`, designator fields and `f^`, CFG labels/gotos are now
  present; `changes/tangle.ch`'s newest hunks additionally use
  `host_option_bool('uppercase')`, `host_option_int('length')` (string
  literal arguments to user builtins) and `halt(1)`.  Make sure the builtin
  table and argument typing include those before compiling the newest
  `tangle.p`; host options must be parsed in the runtime's Tangle mode.
* Codegen: `routine_signature` now emits `mut` for value parameters and
  binds value arguments in a prelude; keep those.  `Type::Record` fields,
  `Vec`-backed arrays with base offsets, CFG state machine, wrapping
  arithmetic, short-circuit `&&`/`||`, file-targeted writes, `peek/get`,
  `break`, `halt`, and `output` handling are present.
* Runtime/CLI: TANGLE mode, three-argument shape, `.web/.ch/.p/.pool`
  naming, lazy pool output, LF for `.p`/`.pool`, CRLF stdout, and
  `halt`/exit-code handling are present.  Check the target's default options
  (`-mixedcase`, `-loose`, unambig length 32, `-underline` alias) and the
  banner/TL-exit hunks against the fixture goldens.
* Beyond the current change file, keep an eye on: `inputln`'s copy-in/out
  file clone cost; the `sendtheoutput` label `2`/case-arm `2` collision;
  `jumpout` remaining a non-local goto if the ch hunk is removed; and
  `text_char == ASCII_code` (not needed with our char files).
