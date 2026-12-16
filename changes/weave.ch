% weave.ch for the Rust target (web2rust).
%
% Our own change file for Knuth's WEAVE WEB source.  Compared to Web2c's
% weave.ch it deliberately omits command-line/getopt, kpathsea lookup,
% C stdio/TTY, and the C integer pointers.  Instead:
%
%   * terminal output is the standard Pascal output file (term_out is an
%     alias for output); the host runtime provides the banner options;
%   * jump_out (the only non-local goto) is the host halt(1) primitive,
%     and a run with error/fatal history exits with status 1;
%   * -p (pdf_output) and -x (no_xref) are parsed by the runtime and
%     injected through host_option_bool;
%   * larger capacities, xchr 8-bit mapping, comment-marker fix,
%     in_module_name guard, no_xref guards, squash/reduce fixes and
%     verbatim-in-TeX rejection match TeX Live WEAVE behavior;
%   * hostoptionbool names are written without underscores because Tangle
%     removes them from identifiers.

@x [1.1] Identify the Rust port on the terminal banner.
@d banner=='This is WEAVE, Version 4.5'
@y
@d banner=='This is WEAVE, Version 4.5 (web2rust)'
@z

@x [1.8] l.186 - Increase constants for tex2pdf, etc.
@!max_bytes=45000; {|1/ww| times the number of bytes in identifiers,
  index entries, and module names; must be less than 65536}
@!max_names=5000; {number of identifiers, index entries, and module names;
  must be less than 10240}
@y
@!max_bytes=65535; {|1/ww| times the number of bytes in identifiers,
  index entries, and module names; must be less than 65536}
@!max_names=10239; {number of identifiers, index entries, and module names;
  must be less than 10240}
@z

@x [1.8] l.190
@!max_modules=2000;{greater than the total number of modules}
@!hash_size=353; {should be prime}
@!buf_size=100; {maximum length of input line}
@!longest_name=400; {module names shouldn't be longer than this}
@!long_buf_size=500; {|buf_size+longest_name|}
@!line_length=80; {lines of \TeX\ output have at most this many characters,
@y
@!max_modules=4000; {greater than the total number of modules}
@!hash_size=8501; {should be prime}
@!buf_size=1000; {maximum length of input line}
@!longest_name=10000; {module names shouldn't be longer than this}
@!long_buf_size=buf_size+longest_name; {C arithmetic in \PASCAL\ constant}
@!line_length=80; {lines of \TeX\ output have at most this many characters,
@z

@x [1.8] l.197
@!max_refs=30000; {number of cross references; must be less than 65536}
@!max_toks=30000; {number of symbols in \PASCAL\ texts being parsed;
  must be less than 65536}
@!max_texts=2000; {number of phrases in \PASCAL\ texts being parsed;
  must be less than 10240}
@!max_scraps=1000; {number of tokens in \PASCAL\ texts being parsed}
@!stack_size=200; {number of simultaneous output levels}
@y
@!max_refs=65535; {number of cross references; must be less than 65536}
@!max_toks=65535; {number of symbols in \PASCAL\ texts being parsed;
  must be less than 65536}
@!max_texts=10239; {number of phrases in \PASCAL\ texts being parsed;
  must be less than 10240}
@!max_scraps=10000; {number of tokens in \PASCAL\ texts being parsed}
@!stack_size=2000; {number of simultaneous output levels}
@z

@x [6.64] Feed the WEAVE command-line options into the WEB globals.
@ @<Set init...@>=history:=spotless;
@y
@ @<Set init...@>=history:=spotless;
no_xref:=host_option_bool('x');
pdf_output:=host_option_bool('p');
@z

@x [2.17] l.488 - enable maximum character set
for i:=1 to @'37 do xchr[i]:=' ';
for i:=@'200 to @'377 do xchr[i]:=' ';
@y
for i:=1 to @'37 do xchr[i]:=chr(i);
for i:=@'200 to @'377 do xchr[i]:=chr(i);
@z

@x [3.20] Terminal output is the standard Pascal output file.
@d print(#)==write(term_out,#) {`|print|' means write on the terminal}
@y
@d term_out==output
@d print(#)==write(term_out,#) {`|print|' means write on the terminal}
@z

@x [3.20] l.521
@<Globals...@>=
@!term_out:text_file; {the terminal as an output file}
@y
@z

@x [3.21] l.524 - Don't initialize the terminal.
@ Different systems have different ways of specifying that the output on a
certain file will appear on the user's terminal. Here is one way to do this
on the \PASCAL\ system that was used in \.{TANGLE}'s initial development:
@^system dependencies@>

@<Set init...@>=
rewrite(term_out,'TTY:'); {send |term_out| output to the terminal}
@y
@ Different systems have different ways of specifying that the output on a
certain file will appear on the user's terminal.
@^system dependencies@>

@<Set init...@>=
{nothing need be done}
@z

@x [4.33] Fatal diagnostics go to standard error, like TeX Live's WEAVE.
@d fatal_error(#)==begin new_line; print(#); error; mark_fatal; jump_out;
  end
@y
@d fatal_error(#)==begin new_line; write(stderr, #); error; mark_fatal; jump_out;
  end
@z

@x [4.33] Replace the only non-local goto with the host exit primitive.
procedure jump_out;
begin goto end_of_WEAVE;
end;
@y
procedure jump_out;
begin
@<Print the job |history|@>;@+new_line;@+halt(1);
end;
@z

@x [5.37] l.734
@d ww=2 {we multiply the byte capacity by approximately this amount}
@y
@d ww=3 {we multiply the byte capacity by approximately this amount}
@z

@x [5.47] Globals for the WEAVE options supplied by the runtime.
@!change_exists: boolean; {has any module changed?}
@y
@!change_exists: boolean; {has any module changed?}
@!no_xref, @!pdf_output: boolean; {command-line flags supplied by the host}
@z

@x [5.50] l.910 - don't enter xrefs if no_xref set
@d append_xref(#)==if xref_ptr=max_refs then overflow('cross reference')
  else  begin incr(xref_ptr); num(xref_ptr):=#;
    end

@p procedure new_xref(@!p:name_pointer);
label exit;
var q:xref_number; {pointer to previous cross reference}
@!m,@!n: sixteen_bits; {new and previous cross-reference value}
begin if (reserved(p)or(byte_start[p]+1=byte_start[p+ww]))and
@y
If the user has sent the |no_xref| flag (the `\.{-x}' option on the
command line), then it is unnecessary to keep track of cross references
for identifiers.
If one were careful, one could probably make more changes around module
100 to avoid a lot of identifier looking up.

@d append_xref(#)==if xref_ptr=max_refs then overflow('cross reference')
  else  begin incr(xref_ptr); num(xref_ptr):=#;
    end

@p procedure new_xref(@!p:name_pointer);
label exit;
var q:xref_number; {pointer to previous cross-reference}
@!m,@!n: sixteen_bits; {new and previous cross-reference value}
begin if no_xref then return;
if (reserved(p)or(byte_start[p]+1=byte_start[p+ww]))and
@z

@x [9.82] l.1448 - Guard against get_line() when parsing a module name
@p procedure get_line; {inputs the next line}
label restart;
begin restart:if changing then
  @<Read from |change_file| and maybe turn off |changing|@>;
if not changing then
  begin @<Read from |web_file| and maybe turn on |changing|@>;
  if changing then goto restart;
  end;
loc:=0; buffer[limit]:=" ";
end;
@y
@p procedure get_line; {inputs the next line}
label restart;
begin
  if in_module_name then begin
    err_print('! Call to get_line when parsing a module name');
    loc:=limit; {Reset to the |'|'| at the end of the line}
  end else
begin restart:if changing then
  @<Read from |change_file| and maybe turn off |changing|@>;
if not changing then
  begin @<Read from |web_file| and maybe turn on |changing|@>;
  if changing then goto restart;
  end;
loc:=0; buffer[limit]:=" ";
end;
end;
@z

@x [12.124] l.2204
out_ptr:=1; out_line:=1; out_buf[1]:="c"; write(tex_file,'\input webma');
@y
out_ptr:=1; out_line:=1; out_buf[1]:="c";
if pdf_output then write(tex_file,'\input pwebma')
else write(tex_file,'\input webma');
@z

@x [12.127] l.2248 - deal with malign user input
  if (d="\")and(out_buf[k-1]<>"\") then {in this case |k>1|}
@y
  if (d="\")and(out_buf[k-1]<>"\")and(out_buf[k-1]<>"%") then
    {in this case |k>1|}
@z

@x [15.148] l.3007 - Purify 'reduce' and 'squash'.
@d production(#)==@!debug prod(#) gubed; goto found
@d reduce(#)==red(#); production
@d production_end(#)==@!debug prod(#) gubed; goto found;
  end
@d squash(#)==begin sq(#); production_end
@y
@d production(#)==@!debug prod(#) gubed; goto found; end
@d reduce(#)==begin red(#); production
@d squash(#)==begin sq(#); production
@z

@x [15.151] l.3100 - Special case 'k=0'.
else if cat[pp+1]=simp then squash(pp+1,1,math,0)(4)
@y
else if cat[pp+1]=simp then reduce(pp+1,0,math,0)(4)
@z

@x [15.157] l.3151 - Special case 'k=0'.
squash(pp,1,intro,-3)(14)
@y
reduce(pp,0,intro,-3)(14)
@z

@x [15.161] l.3193 - Special case 'k=0'.
else squash(pp,1,simp,-2)(25)
@y
else reduce(pp,0,simp,-2)(25)
@z

@x [15.162] l.3212 - Special case 'k=0'.
else if cat[pp+1]=simp then squash(pp+1,1,math,0)(35)
@y
else if cat[pp+1]=simp then reduce(pp+1,0,math,0)(35)
@z

@x [15.166] l.3272 - Special case 'k=0'.
squash(pp,1,terminator,-3)(42)
@y
reduce(pp,0,terminator,-3)(42)
@z

@x [15.167] l.3275 - Special case 'k=0'.
if cat[pp+1]=close then squash(pp,1,stmt,-2)(43)
@y
if cat[pp+1]=close then reduce(pp,0,stmt,-2)(43)
@z

@x [15.167] l.3277 - Apply 'squash(...,2,...)'.
  begin app(force); app(backup); app2(pp); reduce(pp,2,intro,-3)(44);
@y
  begin app(force); app(backup); squash(pp,2,intro,-3)(44);
@z

@x [15.169] l.3291 - Special case 'k=0'.
squash(pp,1,stmt,-2)(50)
@y
reduce(pp,0,stmt,-2)(50)
@z

@x [15.170] l.3294 - Special case 'k=0'.
if cat[pp+1]=beginning then squash(pp,1,stmt,-2)(51)
@y
if cat[pp+1]=beginning then reduce(pp,0,stmt,-2)(51)
@z

@x [15.172] l.3330
begin cat[j]:=c; trans[j]:=text_ptr; freeze_text;
@y
begin cat[j]:=c;
if k>0 then
  begin
    trans[j]:=text_ptr; freeze_text;
  end;
@z

@x [15.174] l.3349
var i:0..max_scraps; {index into scrap memory}
begin if k=1 then
  begin cat[j]:=c; @<Change |pp|...@>;
  end
else  begin for i:=j to j+k-1 do
    begin app1(i);
    end;
  red(j,k,c,d);
  end;
@y
begin
  case k of
  1: begin app1(j);@+ end;
  2: begin app2(j);@+ end;
  3: begin app3(j);@+ end;
  othercases confusion('squash')
  endcases;@/
  red(j,k,c,d);
@z

@x [17.202] l.3919 - Guard against get_line() while parsing module name
@!cur_state:output_state; {|cur_end|, |cur_tok|, |cur_mode|}
@y
@!in_module_name:boolean; {are we scanning a module name?}
@!cur_state:output_state; {|cur_end|, |cur_tok|, |cur_mode|}
@z

@x [17.203] l.3925 - Guard against get_line() while parsing module name
@ @<Set init...@>=stat max_stack_ptr:=0;@+tats
@y
@ @<Set init...@>=@!in_module_name:=false;
stat max_stack_ptr:=0;@+tats
@z

@x [17.214] l.4170 - Guard against get_line() while parsing module name
    buffer[limit]:="|"; output_Pascal;
@y
    buffer[limit]:="|";
    in_module_name:=true; output_Pascal; in_module_name:=false;
@z

@x [18.222] l.4285 - Reject verbatim in TeX part
TeX_string,xref_roman,xref_wildcard,xref_typewriter,module_name:
  begin loc:=loc-2; next_control:=get_next; {skip to \.{@@>}}
  if next_control=TeX_string then
    err_print('! TeX string should be in Pascal text only');
@.TeX string should be...@>
  end;
@y
TeX_string,xref_roman,xref_wildcard,xref_typewriter,module_name,verbatim:
  begin loc:=loc-2; next_control:=get_next; {skip to \.{@@>}}
  if next_control=TeX_string then
    err_print('! TeX string should be in Pascal text only')
@.TeX string should be...@>
  else if next_control=verbatim then
    err_print('! Verbatim string should be in Pascal text only');
@.Verbatim string should be...@>
  end;
@z

@x [19.239] l.4537 - omit index and module names if no_xref set
@<Phase III: Output the cross-reference index@>=
@y
If the user has set the |no_xref| flag (the `\.{-x} option on the
command line), just finish off the page, omitting the index, module
name list, and table of contents.

@<Phase III: Output the cross-reference index@>=
if no_xref then begin
        finish_line;
        out("\"); out5("v")("f")("i")("l")("l");
        out4("\")("e")("n")("d");
        finish_line;
        end
else begin
@z

@x [19.239] l.4551
print('Done.');
@y
end;
print('Done.');
@z

@x [21.261] Exit with error status and finish the terminal line.
@<Print the job |history|@>;
end.
@y
@<Print the job |history|@>;
new_line;
if history>1 then halt(1);
end.
@z
