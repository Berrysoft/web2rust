% web2rust host change file for e-TeX (extended mode).
%
% The input to our TANGLE is sources/etex.web, which TeX Live's TIE produces
% from Knuth's raw tex.web plus TeX Live's etexdir/etex.ch (e-TeX changes
% only, before Web2C's tex.ch).  This file keeps the host adaptation from
% changes/tex.ch (applied to raw tex.web for the TeX target) and adds only
% the e-TeX-specific pieces.  The shared hunks are byte-identical to
% changes/tex.ch and checked by targets/etex/tests/differential.rs:
%
%   * TL/Web2C string-pool capacities, the expansion-depth declarations/
%     initialization/guard, and the goto-free input-buffer overflow module
%     (e-TeX's scan_expr and pseudo_input need them too; upstream etex.ch
%     expects these behaviors from TeX Live's tex.ch).
%   * e-TeX-specific: log-banner `entering extended mode` lines and the
%     e-TeX identity string; and dropping the redundant `f > infinity' half
%     of e-TeX's 32-bit integer range test (`f < -infinity' catches
%     min_integer; `f > i32::MAX' is impossible and only triggers a Rust
%     unused-comparison warning).
%
% The rest is our own host adaptation: unlike Web2C tex.ch, C stdio,
% kpathsea, C memory arrays and the C format dump are not patched into WEB;
% the generated Rust program uses web2rust-runtime for typed files,
% terminal/log output, format-file I/O, command-line handling and the
% embedded TEX.POOL bytes.  e-TeX's algorithms and extended primitives stay
% in sources/etex.web.  We do not implement pdfTeX: TeX Live's installed
% `etex' executable is pdfTeX in DVI mode, whereas this target is pure e-TeX.
%
% Change hunks must follow source order (Tangle scans WEB and the change
% file together).

% Enable TeX's usage statistics and tracing code.  Knuth's source wraps
% these sections in Pascal comments unless the `stat' macro is redefined;
% the reference TeX Live binary includes them (TRIP's tracingparagraphs
% output and the memory-usage summary depend on them).  `@/' is an empty
% Tangle text so the replacement emits no Pascal tokens.
@x [stats] Enable statistics and tracing sections.
@d stat==@{ {change this to `$\\{stat}\equiv\null$' when gathering
  usage statistics}
@d tats==@t@>@} {change this to `$\\{tats}\equiv\null$' when gathering
  usage statistics}
@y
@d stat==@/
@d tats==@/
@z

% Runtime-configurable capacities.  The Pascal code keeps using the same
% names, now integer globals initialized from the host in [capacity init].
% Each runtime-sized array names its capacity key and TL default.  Main
% memory remains bounded by TeX's node-link representation; [halfword]
% widens that representation to 29 bits so the TL main_memory default fits.
@x [mem capacity] Runtime main-memory capacity.
@!mem_max=30000; {greatest index in \TeX's internal |mem| array;
  must be strictly less than |max_halfword|;
  must be equal to |mem_top| in \.{INITEX}, otherwise |>=mem_top|}
@y
@z

@x [buffer capacity] Runtime input-buffer capacity.
@!buf_size=500; {maximum number of characters simultaneously present in
  current lines of open files and in control sequences between
  \.{\\csname} and \.{\\endcsname}; must not exceed |max_halfword|}
@y
@z

% TRIP's texmf.cnf uses the historical error/print widths (64/32/72).
% (The raw fixed arrays make these compile-time constants here.)
@x [error_line] Widen error context lines.
@!error_line=72; {width of context lines on terminal error messages}
@y
@!error_line=64; {width of context lines on terminal error messages}
@z

@x [half_error_line] Widen first error context lines.
@!half_error_line=42; {width of first lines of contexts in terminal
@y
@!half_error_line=32; {width of first lines of contexts in terminal
@z

@x [max_print_line] Longest printed line.
@!max_print_line=79; {width of longest text lines output; should be at least 60}
@y
@!max_print_line=72; {width of longest text lines output; should be at least 60}
@z

@x [stack capacity] Runtime input-stack capacity.
@!stack_size=200; {maximum number of simultaneous input sources}
@y
@z

@x [font max capacity] Runtime font-count capacity.
@!font_max=75; {maximum internal font number; must not exceed |max_quarterword|
  and must be at most |font_base+256|}
@y
@z

@x [font memory capacity] Runtime font-info capacity.
@!font_mem_size=20000; {number of words of |font_info| for all fonts}
@y
@z

@x [param capacity] Runtime macro-parameter capacity.
@!param_size=60; {maximum number of simultaneous macro parameters}
@y
@z

@x [nest capacity] Runtime semantic-nesting capacity.
@!nest_size=40; {maximum number of semantic levels simultaneously active}
@y
@z

% TL/Web2C default string-pool capacities.  TeX Live's tex.ch raises these
% from raw TeX's 3000/8000/32000 for user macros, font names and messages;
% here they and the pool are runtime variables with the same TL defaults.
@x [string capacities] Runtime string and pool capacities.
@!max_strings=3000; {maximum number of strings; must not exceed |max_halfword|}
@!string_vacancies=8000; {the minimum number of characters that should be
  available for the user's control sequences and font names,
  after \TeX's own error messages are stored}
@!pool_size=32000; {maximum number of characters in strings, including all
  error messages and help texts, and the names of all fonts and
  control sequences; must exceed |string_vacancies| by the total
  length of \TeX's own strings, which is currently about 23000}
@y
@z

@x [save capacity] Runtime save-stack capacity.
@!save_size=600; {space for saving values outside of current group; must be
  at most |max_halfword|}
@y
@z

@x [trie capacity] Runtime hyphenation-trie capacity.
@!trie_size=8000; {space for hyphenation patterns; should be larger for
  \.{INITEX} than it is in production versions of \TeX}
@y
@z

% TL H194 analog: the reference binary uses the larger trie op table;
% TRIP's hyphenation statistics print this capacity.
@x [trie_op_size] Use TL's trie op capacity.
@!trie_op_size=500; {space for ``opcodes'' in the hyphenation patterns}
@y
@!trie_op_size=35111; {space for ``opcodes'' in the hyphenation patterns}
@z

@x [dvi buffer capacity] Runtime DVI buffer capacity.
@!dvi_buf_size=800; {size of the output buffer; must be a multiple of 8}
@y
@z

@x [mem top] Runtime mem_top.
@d mem_top==30000 {largest index in the |mem| array dumped by \.{INITEX};
  must be substantially larger than |mem_bot|
  and not greater than |mem_max|}
@y
@z

% TL's defaults for the control-sequence hash and hyphenation exception
% tables.  Their sizes are baked into eqtb region offsets and format
% consistency checks, so they stay compile-time constants here; unlike
% font_max and all pool, stack and memory capacities, they are not runtime
% configurable without changing those static layouts.
@x [hash and hyph sizes] Use TL's hash and hyphenation-exception capacities.
@d hash_size=2100 {maximum number of control sequences; it should be at most
  about |(mem_max-mem_min)/10|}
@d hash_prime=1777 {a prime number equal to about 85\pct! of |hash_size|}
@d hyph_size=307 {another prime; the number of \.{\\hyphenation} exceptions}
@y
@d hash_size=15000 {maximum number of control sequences; it should be at most
  about |(mem_max-mem_min)/10|}
@d hash_prime=8501 {a prime number equal to about 85\pct! of |hash_size|}
@d hyph_size=659 {another prime; the number of \.{\\hyphenation} exceptions}
@z

@x [buffer array] Runtime-sized input buffer.
@!buffer:array[0..buf_size] of ASCII_code; {lines of characters being read}
@y
@!buffer:array[0..host_capacity('buf_size',3000)] of ASCII_code; {lines of characters being read}
@z

% H022 analog: the input-line buffer overflow path used goto final_end.
% (First hunk in source order: input_ln is at tex.web line 948.)
@x [input_ln] Buffer overflow without a non-local goto.
@p function input_ln(var f:alpha_file;@!bypass_eoln:boolean):boolean;
  {inputs the next line or returns |false|}
var last_nonblank:0..buf_size; {|last| with trailing blanks removed}
begin if bypass_eoln then if not eof(f) then get(f);
  {input the first character of the line into |f^|}
last:=first; {cf.\ Matthew 19\thinspace:\thinspace30}
if eof(f) then input_ln:=false
else  begin last_nonblank:=first;
  while not eoln(f) do
    begin if last>=max_buf_stack then
      begin max_buf_stack:=last+1;
      if max_buf_stack=buf_size then
        @<Report overflow of the input buffer, and abort@>;
      end;
    buffer[last]:=xord[f^]; get(f); incr(last);
    if buffer[last-1]<>" " then last_nonblank:=last;
    end;
  last:=last_nonblank; input_ln:=true;
  end;
end;
@y
@p function input_ln(var f:alpha_file;@!bypass_eoln:boolean):boolean;
  {inputs the next line or returns |false|}
var last_nonblank:0..buf_size; {|last| with trailing blanks removed}
begin if bypass_eoln then if not eof(f) then get(f);
  {input the first character of the line into |f^|}
last:=first; {cf.\ Matthew 19\thinspace:\thinspace30}
if eof(f) then input_ln:=false
else  begin last_nonblank:=first;
  while not eoln(f) do
    begin if last>=max_buf_stack then
      begin max_buf_stack:=last+1;
      if max_buf_stack=buf_size then
        if format_ident=0 then
          begin write_ln(term_out,'Buffer size exceeded!');
          close_files_and_terminate; halt(1);
          end
        else begin cur_input.loc_field:=first;
          cur_input.limit_field:=last-1;
          overflow("buffer size",buf_size);
          end;
      end;
    buffer[last]:=xord[f^]; get(f); incr(last);
    if buffer[last-1]<>" " then last_nonblank:=last;
    end;
  last:=last_nonblank; input_ln:=true;
  end;
end;
@z

% The shared overflow module must also be goto-free: e-TeX's pseudo_input
% expands this same module, while our input_ln replacement above inlines it.
@x [input overflow module] Buffer overflow without a non-local goto.
if format_ident=0 then
  begin write_ln(term_out,'Buffer size exceeded!'); goto final_end;
@.Buffer size exceeded@>
  end
else begin cur_input.loc_field:=first; cur_input.limit_field:=last-1;
  overflow("buffer size",buf_size);
@:TeX capacity exceeded buffer size}{\quad buffer size@>
  end
@y
if format_ident=0 then
  begin write_ln(term_out,'Buffer size exceeded!');
  close_files_and_terminate; halt(1);
  end
else begin cur_input.loc_field:=first; cur_input.limit_field:=last-1;
  overflow("buffer size",buf_size);
  end
@z

% TL [3.37]: terminate the EOF message with a newline.
@x [terminal EOF] Newline after the terminal EOF message.
    write(term_out,'! End of file on the terminal... why?');
@y
    write_ln(term_out,'! End of file on the terminal... why?');
@z

@x [string arrays] Runtime-sized string pool and string-start tables.
@!str_pool:packed array[pool_pointer] of packed_ASCII_code; {the characters}
@!str_start : array[str_number] of pool_pointer; {the starting pointers}
@y
@!str_pool:packed array[0..host_capacity('pool_size',200000)] of packed_ASCII_code; {the characters}
@!str_start : array[0..host_capacity('max_strings',15000)] of pool_pointer; {the starting pointers}
@z

% Runtime terminal width: TeX's compile-time max_print_line is only a
% fallback.  The host queries the visible console window (or an explicit
% WEB2RUST_TERMINAL_WIDTH override) and TeX uses that width for wrapping.
@x [print offsets] Allow terminal width to exceed the compile-time fallback.
@!term_offset : 0..max_print_line;
  {the number of characters on the current terminal line}
@!file_offset : 0..max_print_line;
  {the number of characters on the current file line}
@y
@!max_strings:integer; {runtime maximum number of strings}
@!string_vacancies:integer; {runtime reserved string-pool headroom}
@!pool_size:integer; {runtime maximum number of characters in strings}
@!font_max:integer; {runtime maximum internal font number}
@!mem_max:integer; {runtime greatest index in \TeX's internal |mem| array}
@!mem_top:integer; {runtime largest index in the |mem| array dumped by \.{INITEX}}
@!buf_size:integer; {runtime maximum number of characters in |buffer|}
@!stack_size:integer; {runtime maximum number of simultaneous input sources}
@!param_size:integer; {runtime maximum number of simultaneous macro parameters}
@!nest_size:integer; {runtime maximum number of semantic levels}
@!font_mem_size:integer; {runtime number of words of |font_info| for all fonts}
@!save_size:integer; {runtime space for saving values outside the current group}
@!trie_size:integer; {runtime space for hyphenation patterns}
@!dvi_buf_size:integer; {runtime size of the output buffer; a multiple of 8}
@!term_offset : integer;
  {the number of characters on the current terminal line}
@!file_offset : integer;
  {the number of characters on the current file line}
@!web2rust_term_width : integer; {columns available on the real terminal}
@!web2rust_error_line : integer; {runtime width for error context lines}
@!web2rust_half_error_line : integer; {runtime width for the first context line}
@!expand_depth : integer; {limits recursive calls to the |expand| procedure}
@!expand_depth_count : integer; {current recursion depth of |expand|}
@z

@x [trick buffer] Reserve up to 255 columns for runtime error context.
@!trick_buf:array[0..error_line] of ASCII_code; {circular buffer for
  pseudoprinting}
@y
@!trick_buf:array[0..255] of ASCII_code; {circular buffer for
  pseudoprinting}
@z

@x [print width init] Initialize the runtime print width from the host.
@ @<Initialize the output routines@>=
selector:=term_only; tally:=0; term_offset:=0; file_offset:=0;
@y
@ @<Initialize the output routines@>=
selector:=term_only; tally:=0; term_offset:=0; file_offset:=0;
web2rust_term_width:=host_terminal_width();
if web2rust_term_width=0 then
  begin
  web2rust_term_width:=max_print_line;
  web2rust_error_line:=error_line;
  web2rust_half_error_line:=half_error_line;
  end
else
  begin
  if web2rust_term_width<20 then web2rust_term_width:=20;
  if web2rust_term_width<=255 then web2rust_error_line:=web2rust_term_width
  else web2rust_error_line:=255;
  if web2rust_error_line<48 then web2rust_error_line:=48;
  web2rust_half_error_line:=web2rust_error_line*5 div 8;
  if web2rust_half_error_line<30 then web2rust_half_error_line:=30;
  if web2rust_half_error_line>web2rust_error_line-15 then
    web2rust_half_error_line:=web2rust_error_line-15;
  end;
@z

@x [print width] Wrap print_char at the runtime terminal width.
term_and_log: begin wterm(xchr[s]); wlog(xchr[s]);
  incr(term_offset); incr(file_offset);
  if term_offset=max_print_line then
    begin wterm_cr; term_offset:=0;
    end;
  if file_offset=max_print_line then
    begin wlog_cr; file_offset:=0;
    end;
  end;
log_only: begin wlog(xchr[s]); incr(file_offset);
  if file_offset=max_print_line then print_ln;
  end;
term_only: begin wterm(xchr[s]); incr(term_offset);
  if term_offset=max_print_line then print_ln;
  end;
@y
term_and_log: begin wterm(xchr[s]); wlog(xchr[s]);
  incr(term_offset); incr(file_offset);
  if term_offset=web2rust_term_width then
    begin wterm_cr; term_offset:=0;
    end;
  if file_offset=web2rust_term_width then
    begin wlog_cr; file_offset:=0;
    end;
  end;
log_only: begin wlog(xchr[s]); incr(file_offset);
  if file_offset=web2rust_term_width then print_ln;
  end;
term_only: begin wterm(xchr[s]); incr(term_offset);
  if term_offset=web2rust_term_width then print_ln;
  end;
@z

@x [print width pseudo] Size the pseudoprint ring at the runtime error width.
pseudo: if tally<trick_count then trick_buf[tally mod error_line]:=s;
@y
pseudo: if tally<trick_count then trick_buf[tally mod web2rust_error_line]:=s;
@z

% web2rust banner: the host runtime knows --ini, --progname and -fmt.
@x [banner] Emit the web2rust banner from the host.
@<Initialize the output...@>=
wterm(banner);
if format_ident=0 then wterm_ln(' (no format preloaded)')
else  begin slow_print(format_ident); print_ln;
  end;
update_terminal;
@y
@<Initialize the output...@>=
host_tex_banner(term_out);
update_terminal;
@z

% Apply -interaction from the command line (default errorstopmode = 3).
@x [interaction] Host-provided interaction mode.
@ @<Set init...@>=interaction:=error_stop_mode;
@y
@ @<Set init...@>=interaction:=host_option_int('tex_interaction');
expand_depth:=10000; expand_depth_count:=0;
@z

% H047/H306 analog: jump_out had the only non-local goto to end_of_TEX.
% Finalize files and terminate with TeX's history-based exit status.
% (Second hunk in source order: jump_out is at tex.web line 1871.)
@x [jump_out] Non-local goto replaced by finalization.
procedure jump_out;
begin goto end_of_TEX;
end;
@y
procedure jump_out;
begin close_files_and_terminate;
if history>1 then halt(1) else halt(0);
end;
@z

% TL H019 analog: -halt-on-error stops after printing the first error's help.
@x [halt on error] Honor -halt-on-error after the error help.
print_ln;
if interaction>batch_mode then incr(selector); {re-enable terminal output}
print_ln
@y
print_ln;
if interaction>batch_mode then incr(selector); {re-enable terminal output}
print_ln;
if host_option_bool('tex_halt_on_error') then begin
  history:=fatal_error_stop; jump_out;
  end
@z

% Widen TeX's halfword representation so node links can address the larger
% runtime main-memory array.  The storage width follows the range, so
% `two_halves` stays the same size as the `real` variant of `memory_word`.
@x [halfword width] Widen halfword/pointer ranges for runtime main memory.
@d max_halfword==65535 {largest allowable value in a |halfword|}
@y
@d max_halfword==268435455 {largest allowable value in a |halfword|}
@z

@x [mem array] Runtime-sized main memory.
@!mem : array[mem_min..mem_max] of memory_word; {the big dynamic storage area}
@y
@!mem : array[0..host_capacity('main_memory',250000)-1] of memory_word; {the big dynamic storage area}
@z

@x [print width hook] Keep box-dump token lines within the runtime width.
else show_token_list(link(p),null,max_print_line-10);
@y
else show_token_list(link(p),null,web2rust_term_width-10);
@z

% TL [12.186]: drop Knuth's overlay-int sanity test for glue-set reals.
% With IEEE doubles the low 32 bits of a small ratio are frequently tiny,
% which made valid glue ratios print as `?.?'.
@x [display glue set] Use the real value of the glue ratio directly.
  if abs(mem[p+glue_offset].int)<@'4000000 then print("?.?")
  else if abs(g)>float_constant(20000) then
@y
  if abs(g)>float_constant(20000) then
@z

@x [nest array] Runtime-sized semantic nest.
@!nest:array[0..nest_size] of list_state_record;
@y
@!nest:array[0..host_capacity('nest_size',50)] of list_state_record;
@z

@x [save array] Runtime-sized save stack.
@!save_stack : array[0..save_size] of memory_word;
@y
@!save_stack : array[0..host_capacity('save_size',4000)] of memory_word;
@z

@x [input stack array] Runtime-sized input stack.
@!input_stack : array[0..stack_size] of in_state_record;
@y
@!input_stack : array[0..host_capacity('stack_size',300)] of in_state_record;
@z

@x [error width token] Truncated token dumps use the runtime error width.
  print_char("?");print_ln; show_token_list(link(p),null,error_line-10);
@y
  print_char("?");print_ln; show_token_list(link(p),null,web2rust_error_line-10);
@z

@x [param stack array] Runtime-sized macro parameter stack.
@!param_stack:array [0..param_size] of pointer;
@y
@!param_stack:array [0..host_capacity('param_size',60)] of pointer;
@z

@x [error width types] Runtime error context widths can exceed the fallback.
@!l:0..half_error_line; {length of descriptive information on line 1}
@!m:integer; {context information gathered for line 2}
@!n:0..error_line; {length of line 1}
@y
@!l:integer; {length of descriptive information on line 1}
@!m:integer; {context information gathered for line 2}
@!n:integer; {length of line 1}
@z

@x [error width trick count] Size pseudoprint windows at runtime widths.
  trick_count:=tally+1+error_line-half_error_line;
  if trick_count<error_line then trick_count:=error_line;
@y
  trick_count:=tally+1+web2rust_error_line-web2rust_half_error_line;
  if trick_count<web2rust_error_line then trick_count:=web2rust_error_line;
@z

@x [error width context] Print error context lines at runtime widths.
if l+first_count<=half_error_line then
  begin p:=0; n:=l+first_count;
  end
else  begin print("..."); p:=l+first_count-half_error_line+3;
  n:=half_error_line;
  end;
for q:=p to first_count-1 do print_char(trick_buf[q mod error_line]);
print_ln;
for q:=1 to n do print_char(" "); {print |n| spaces to begin line~2}
if m+n<=error_line then p:=first_count+m else p:=first_count+(error_line-n-3);
for q:=first_count to p-1 do print_char(trick_buf[q mod error_line]);
if m+n>error_line then print("...")
@y
if l+first_count<=web2rust_half_error_line then
  begin p:=0; n:=l+first_count;
  end
else  begin print("..."); p:=l+first_count-web2rust_half_error_line+3;
  n:=web2rust_half_error_line;
  end;
for q:=p to first_count-1 do print_char(trick_buf[q mod web2rust_error_line]);
print_ln;
for q:=1 to n do print_char(" "); {print |n| spaces to begin line~2}
if m+n<=web2rust_error_line then p:=first_count+m
else p:=first_count+(web2rust_error_line-n-3);
for q:=first_count to p-1 do print_char(trick_buf[q mod web2rust_error_line]);
if m+n>web2rust_error_line then print("...")
@z

% TL expansion depth guard (from Web2C tex.ch [25.366]).  The globals are
% declared in [print offsets] and initialized in [interaction] above; e-TeX's
% scan_expr also counts against these same globals.
@x [expand depth enter] Limit recursive calls to expand.
begin cv_backup:=cur_val; cvl_backup:=cur_val_level; radix_backup:=radix;
@y
begin
incr(expand_depth_count);
if expand_depth_count>=expand_depth then overflow("expansion depth",expand_depth);
cv_backup:=cur_val; cvl_backup:=cur_val_level; radix_backup:=radix;
@z

@x [expand depth leave] Leave the expansion depth guard.
cur_order:=co_backup; link(backup_head):=backup_backup;
@y
cur_order:=co_backup; link(backup_head):=backup_backup;
decr(expand_depth_count);
@z

% TL filename display: input files in the current directory are shown as
% `./name' in the log (Web2C's make_name_string behavior).
@x [a_make_name_string] Prefix relative input names with `./' for display.
function a_make_name_string(var f:alpha_file):str_number;
begin a_make_name_string:=make_name_string;
end;
@y
function a_make_name_string(var f:alpha_file):str_number;
var k:integer;
begin
if (name_length>0) and (name_length<=file_name_size-2) and
  (name_of_file[1]<>'/') and (name_of_file[1]<>'\') and
  (name_of_file[1]<>'.') and (name_of_file[2]<>':') then
  begin
  for k:=file_name_size downto 3 do name_of_file[k]:=name_of_file[k-2];
  name_of_file[1]:='.'; name_of_file[2]:='/';
  name_length:=name_length+2;
  end;
a_make_name_string:=make_name_string;
end;
@z

% The log file is reported without the `./' display prefix used for inputs.
@x [log name] Keep transcript file names plain.
log_name:=a_make_name_string(log_file);
@y
log_name:=make_name_string;
@z

% Add the web2rust identity to the log banner.
@x [log banner] Identify the web2rust implementation in logs.
begin wlog(banner);
slow_print(format_ident); print("  ");
print_int(sys_day); print_char(" ");
months:='JANFEBMARAPRMAYJUNJULAUGSEPOCTNOVDEC';
for k:=3*sys_month-2 to 3*sys_month do wlog(months[k]);
print_char(" "); print_int(sys_year); print_char(" ");
print_two(sys_time div 60); print_char(":"); print_two(sys_time mod 60);
if eTeX_ex then
  begin; wlog_cr; wlog('entering extended mode');
  end;
end
@y
begin
wlog('This is e-TeX, Version 3.141592653-2.6 (web2rust)');
slow_print(format_ident); print("  ");
print_int(sys_day); print_char(" ");
months:='JANFEBMARAPRMAYJUNJULAUGSEPOCTNOVDEC';
for k:=3*sys_month-2 to 3*sys_month do wlog(months[k]);
print_char(" "); print_int(sys_year); print_char(" ");
print_two(sys_time div 60); print_char(":"); print_two(sys_time mod 60);
if eTeX_ex then
  begin; wlog_cr; wlog('entering extended mode');
  end;
end
@z

@x [print width filename] Wrap file-opening notices at the runtime width.
if term_offset+length(name)>max_print_line-2 then print_ln
else if (term_offset>0)or(file_offset>0) then print_char(" ");
print_char("("); incr(open_parens); slow_print(name); update_terminal;
@y
if term_offset+length(name)>web2rust_term_width-2 then print_ln
else if (term_offset>0)or(file_offset>0) then print_char(" ");
print_char("("); incr(open_parens); slow_print(name); update_terminal;
@z

@x [internal font number] Bound font numbers by the quarterword representation.
@!internal_font_number=font_base..font_max; {|font| in a |char_node|}
@y
@!internal_font_number=font_base..max_quarterword; {|font| in a |char_node|}
@z

@x [font info array] Runtime-sized font-info table.
@!font_info:array[font_index] of memory_word;
  {the big collection of font data}
@y
@!font_info:array[0..host_capacity('font_mem_size',100000)] of memory_word;
  {the big collection of font data}
@z

@x [dvi buffer array] Runtime-sized DVI output buffer.
@!dvi_buf:array[dvi_index] of eight_bits; {buffer for \.{DVI} output}
@y
@!dvi_buf:array[0..host_capacity('dvi_buf_size',16384)] of eight_bits; {buffer for \.{DVI} output}
@z

% TL [32.617] / H179-H180: honor -output-comment in the DVI preamble.
@x [dvi comment] Optional user output comment.
  old_setting:=selector; selector:=new_string;
  print(" TeX output "); print_int(year); print_char(".");
  print_two(month); print_char("."); print_two(day);
  print_char(":"); print_two(time div 60);
  print_two(time mod 60);
  selector:=old_setting; dvi_out(cur_length);
  for s:=str_start[str_ptr] to pool_ptr-1 do dvi_out(so(str_pool[s]));
  pool_ptr:=str_start[str_ptr]; {flush the current string}
@y
  if host_option_int('tex_output_comment_len')>0 then
    begin dvi_out(host_option_int('tex_output_comment_len'));
    for s:=0 to host_option_int('tex_output_comment_len')-1 do
      dvi_out(host_tex_output_comment_byte(s));
    end
  else begin
  old_setting:=selector; selector:=new_string;
  print(" TeX output "); print_int(year); print_char(".");
  print_two(month); print_char("."); print_two(day);
  print_char(":"); print_two(time div 60);
  print_two(time mod 60);
  selector:=old_setting; dvi_out(cur_length);
  for s:=str_start[str_ptr] to pool_ptr-1 do dvi_out(so(str_pool[s]));
  pool_ptr:=str_start[str_ptr]; {flush the current string}
  end
@z

@x [print width box] Wrap completed-box notices at the runtime width.
if term_offset>max_print_line-9 then print_ln
else if (term_offset>0)or(file_offset>0) then print_char(" ");
print_char("["); j:=9;
@y
if term_offset>web2rust_term_width-9 then print_ln
else if (term_offset>0)or(file_offset>0) then print_char(" ");
print_char("["); j:=9;
@z

@x [trie array] Runtime-sized hyphenation trie.
@!trie:array[trie_pointer] of two_halves; {|trie_link|, |trie_char|, |trie_op|}
@y
@!trie:array[0..host_capacity('trie_size',20000)] of two_halves; {|trie_link|, |trie_char|, |trie_op|}
@z

@x [trie links arrays] Runtime-sized arrays of trie links.
@!init @!trie_c:packed array[trie_pointer] of packed_ASCII_code;
  {characters to match}
@t\hskip10pt@>@!trie_o:packed array[trie_pointer] of quarterword;
  {operations to perform}
@t\hskip10pt@>@!trie_l:packed array[trie_pointer] of trie_pointer;
  {left subtrie links}
@t\hskip10pt@>@!trie_r:packed array[trie_pointer] of trie_pointer;
  {right subtrie links}
@t\hskip10pt@>@!trie_ptr:trie_pointer; {the number of nodes in the trie}
@t\hskip10pt@>@!trie_hash:packed array[trie_pointer] of trie_pointer;
  {used to identify equivalent subtries}
tini
@y
@!init @!trie_c:packed array[0..host_capacity('trie_size',20000)] of packed_ASCII_code;
  {characters to match}
@t\hskip10pt@>@!trie_o:packed array[0..host_capacity('trie_size',20000)] of quarterword;
  {operations to perform}
@t\hskip10pt@>@!trie_l:packed array[0..host_capacity('trie_size',20000)] of trie_pointer;
  {left subtrie links}
@t\hskip10pt@>@!trie_r:packed array[0..host_capacity('trie_size',20000)] of trie_pointer;
  {right subtrie links}
@t\hskip10pt@>@!trie_ptr:trie_pointer; {the number of nodes in the trie}
@t\hskip10pt@>@!trie_hash:packed array[0..host_capacity('trie_size',20000)] of trie_pointer;
  {used to identify equivalent subtries}
tini
@z

@x [trie taken array] Runtime-sized trie occupancy array.
@!init @!trie_taken:packed array[1..trie_size] of boolean;
@y
@!init @!trie_taken:packed array[1..host_capacity('trie_size',20000)] of boolean;
@z

@x [print width string] Wrap terminal message strings at the runtime width.
begin if term_offset+length(s)>max_print_line-2 then print_ln
else if (term_offset>0)or(file_offset>0) then print_char(" ");
slow_print(s); update_terminal;
@y
begin if term_offset+length(s)>web2rust_term_width-2 then print_ln
else if (term_offset>0)or(file_offset>0) then print_char(" ");
slow_print(s); update_terminal;
@z

% TL dual-mode initialize: only INITEX marks the format identity as INITEX.
@x [format_ident] Runtime INI/production switch for format identity.
format_ident:=" (INITEX)";
@y
if host_option_bool('tex_ini') then format_ident:=" (INITEX)"
else format_ident:=0;
@z

% Initialize all runtime-sized capacities before INITEX reads the pool,
% checks its constants, or loads a format.  The array constructors in
% ProgramState::new use the same host_capacity calls.  Changing main_memory
% changes mem_top and therefore requires rebuilding the format (as in TeX).
@x [capacity init] Initialize runtime capacities from host configuration.
history:=fatal_error_stop; {in case we quit during initialization}
t_open_out; {open the terminal for output}
if ready_already=314159 then goto start_of_TEX;
@y
history:=fatal_error_stop; {in case we quit during initialization}
t_open_out; {open the terminal for output}
max_strings:=host_capacity('max_strings',15000);
string_vacancies:=host_capacity('string_vacancies',75000);
pool_size:=host_capacity('pool_size',200000);
font_max:=host_capacity('font_max',255);
if font_max>max_quarterword then font_max:=max_quarterword;
if font_max<font_base then font_max:=font_base;
mem_max:=host_capacity('main_memory',250000)-1;
mem_top:=mem_max;
buf_size:=host_capacity('buf_size',3000);
stack_size:=host_capacity('stack_size',300);
param_size:=host_capacity('param_size',60);
nest_size:=host_capacity('nest_size',50);
font_mem_size:=host_capacity('font_mem_size',100000);
save_size:=host_capacity('save_size',4000);
trie_size:=host_capacity('trie_size',20000);
dvi_buf_size:=host_capacity('dvi_buf_size',16384);
if ready_already=314159 then goto start_of_TEX;
@z

% H306 analog: return a nonzero status when TeX ends with an error.
@x [final_end] Exit status from TeX's history.
final_end: ready_already:=0;
@y
final_end: ready_already:=0;
if history>1 then halt(1) else halt(0);
@z

% TL [51.1333]: end the terminal transcript with a newline.
@x [transcript newline] Newline after the transcript notice.
    slow_print(log_name); print_char(".");
    end;
  end;
end;
@y
    slow_print(log_name); print_char(".");
    end;
  end;
print_ln;
end;
@z

% TL H302: the command line overrides the interaction mode dumped in a format.
@x [main interaction] Command-line interaction survives format loading.
@<Compute the magic offset@>;
@<Initialize the print |selector|...@>;
@y
@<Compute the magic offset@>;
if host_option_int('tex_interaction_override')>=0 then
  interaction:=host_option_int('tex_interaction_override');
@<Initialize the print |selector|...@>;
@z

% e-TeX's integer range test compares a 32-bit Pascal integer against
% infinity=2^31-1.  Rust's range analysis rejects `f > i32::MAX` as a
% useless comparison; for a 32-bit integer only the lower bound can fail
% (at min_integer), so keep that half without changing behavior.
@x [numexpr integer range] Check only the reachable lower bound.
  begin if (f>infinity)or(f<-infinity) then num_error(f);
@y
  begin if f<-infinity then num_error(f);
@z
