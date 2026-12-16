% tex.ch for the Rust target (web2rust).
%
% Our own change file for Knuth's TeX WEB source.  It starts minimal and
% only adapts host-dependent pieces; the TeX algorithms stay in tex.web.
% Unlike the Web2C tex.ch, C stdio, kpathsea, C memory arrays and the
% C format dump are not patched into the WEB source.  The generated Rust
% program uses web2rust-runtime for typed files, terminal/log output,
% format-file I/O and command-line handling.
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

% TL H194 analog: the reference binary uses the larger trie op table;
% TRIP's hyphenation statistics print this capacity.
@x [trie_op_size] Use TL's trie op capacity.
@!trie_op_size=500; {space for ``opcodes'' in the hyphenation patterns}
@y
@!trie_op_size=35111; {space for ``opcodes'' in the hyphenation patterns}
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

% TL [3.37]: terminate the EOF message with a newline.
@x [terminal EOF] Newline after the terminal EOF message.
    write(term_out,'! End of file on the terminal... why?');
@y
    write_ln(term_out,'! End of file on the terminal... why?');
@z

% TL-style banner: the host runtime knows --ini, --progname and -fmt.
@x [banner] Emit the TeX Live style banner from the host.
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

% TL [12.186]: drop Knuth's overlay-int sanity test for glue-set reals.
% With IEEE doubles the low 32 bits of a small ratio are frequently tiny,
% which made valid glue ratios print as `?.?'.
@x [display glue set] Use the real value of the glue ratio directly.
  if abs(mem[p+glue_offset].int)<@'4000000 then print("?.?")
  else if abs(g)>float_constant(20000) then
@y
  if abs(g)>float_constant(20000) then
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

% Add the TeX Live engine suffix to the log banner.
@x [log banner] Identify the TeX Live engine in logs.
begin wlog(banner);
slow_print(format_ident); print("  ");
print_int(sys_day); print_char(" ");
months:='JANFEBMARAPRMAYJUNJULAUGSEPOCTNOVDEC';
for k:=3*sys_month-2 to 3*sys_month do wlog(months[k]);
print_char(" "); print_int(sys_year); print_char(" ");
print_two(sys_time div 60); print_char(":"); print_two(sys_time mod 60);
end
@y
begin
if host_option_bool('tex_texk') then
  wlog('This is TeXk, Version 3.141592653 (TeX Live 2026)')
else wlog('This is TeX, Version 3.141592653 (TeX Live 2026)');
slow_print(format_ident); print("  ");
print_int(sys_day); print_char(" ");
months:='JANFEBMARAPRMAYJUNJULAUGSEPOCTNOVDEC';
for k:=3*sys_month-2 to 3*sys_month do wlog(months[k]);
print_char(" "); print_int(sys_year); print_char(" ");
print_two(sys_time div 60); print_char(":"); print_two(sys_time mod 60);
if host_option_bool('tex_texk') then begin
  print_ln;
  wlog_ln(' restricted \write18 enabled.');
  wlog_ln(' %&-line parsing enabled.');
  end;
end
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

% TL dual-mode initialize: only INITEX marks the format identity as INITEX.
@x [format_ident] Runtime INI/production switch for format identity.
format_ident:=" (INITEX)";
@y
if host_option_bool('tex_ini') then format_ident:=" (INITEX)"
else format_ident:=0;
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
