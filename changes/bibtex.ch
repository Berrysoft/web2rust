% bibtex.ch for the web2rust target.
%
% Minimal host adaptation of Knuth's BibTeX WEB program.  The bibliography
% algorithm stays in bibtex.web; these hunks replace only terminal files,
% command-line acquisition, non-local fatal exits, and one local type alias
% that the current Pascal subset does not need.  Hunks are in source order.

@x [banner] web2rust identity.
@d banner=='This is BibTeX, Version 0.99e' {printed when the program starts}
@y
@d banner=='This is BibTeX, Version 0.99e (web2rust)' {printed when the program starts}
@z

@x [term files] Use declared file variables for terminal input and output.
@d term_out == tty
@d term_in == tty
@y
@d term_out == tty_out
@d term_in == tty_in
@z

@x [statistics] Enable BibTeX's built-in usage statistics (TL default).
@d stat == @{           { remove the `|@{|' when keeping statistics }
@d tats == @t@>@}       { remove the `|@}|' when keeping statistics }
@f stat == begin
@f tats == end
@y
@d stat ==
@d tats ==
@f stat == begin
@f tats == end
@z

@x [main setup] Open the terminal streams before initialization prints anything.
initialize;
@y
verbose_mode := not host_option_bool('bibtex_terse');
min_crossrefs := host_option_int('bibtex_min_crossrefs');
rewrite(tty_out,'TTY:');
reset(tty_in,'TTY:');
initialize;
@z

@x [banner] Suppress the terminal banner in -terse mode.
print_ln(banner);@/
@y
if verbose_mode then print_ln(banner) else write_ln(log_file,banner);@/
@z

@x [main exit] Propagate BibTeX's history exit status.
exit_program:
end.
@y
exit_program:
if (history>1) then halt(history);
end.
@z

@x [initialize exit] Bad runtime constants exit directly.
    goto exit_program;
@y
    halt(1);
@z

@x [buf_size] Match TeX Live's larger default input-line buffer.
@!buf_size=1000; {maximum number of characters in an input line (or string)}
@y
@!buf_size=100000; {maximum number of characters in an input line (or string)}
@z

@x [pool_size] Static capacity large enough for large author/year fields.
@!pool_size=65000; {maximum number of characters in strings}
@y
@!pool_size=200000; {maximum number of characters in strings}
@z

@x [max_strings] Match TeX Live's default string/hash capacity.
@!max_strings=4000; {maximum number of strings, including pre-defined;
                                                        must be |<=hash_size|}
@y
@!max_strings=200000; {maximum number of strings, including pre-defined;
                                                        must be |<=hash_size|}
@z

@x [min_crossrefs] Read min-crossrefs from the host option.
@!min_crossrefs=2; {minimum number of cross-refs required for automatic
                                                        |cite_list| inclusion}
@y
{min_crossrefs is initialized from the host option at run time}
@z

@x [glob_str_size] Support long global string variables (large author fields).
@!glob_str_size=1000; {maximum size of a |str_global_var|;
                                                        must be |<=buf_size|}
@y
@!glob_str_size=100000; {maximum size of a |str_global_var|;
                                                        must be |<=buf_size|}
@z

@x [hash_size] Match TeX Live's default hash table capacity.
@d hash_size=5000       {must be |>= max_strings| and |>= hash_prime|}
@d hash_prime=4253      {a prime number about 85\% of |hash_size| and |>= 128|
                                                and |< @t$2^{14}-2^6$@>|}
@y
@d hash_size=200000     {must be |>= max_strings| and |>= hash_prime|}
@d hash_prime=170003    {a prime number about 85\% of |hash_size| and |>= 128|}
@z

@x [hash prime check] Do not reject the larger TL hash prime.
if (hash_prime >= (16384-64)) then              bad:=10*bad+6;
@y
{the TL-default hash prime is larger than the original 14-bit limit}
@z

@x [erstat] The runtime supplies erstat directly.
function erstat(var f:file):integer; extern;    {in the runtime library}
@y
{erstat is provided by the web2rust host runtime}
@z

@x [overflow] Leave through the host-aware cleanup procedure.
@d overflow(#)==begin           {fatal error---close up shop}
                print_overflow;
                print_ln(#:0);
                goto close_up_shop;
                end
@y
@d overflow(#)==begin           {fatal error---close up shop}
                print_overflow;
                print_ln(#:0);
                fatal_cleanup;
                end
@z

@x [confusion] Leave through the host-aware cleanup procedure.
@d confusion(#)==begin          {fatal error---close up shop}
                 print (#);
                 print_confusion;
                 goto close_up_shop;
                 end
@y
@d confusion(#)==begin          {fatal error---close up shop}
                 print (#);
                 print_confusion;
                 fatal_cleanup;
                 end
@z

@x [fatal cleanup] Add a procedure for fatal exits from any routine.
procedure print_confusion;
begin
print_ln ('---this can''t happen');
print_ln ('*Please notify the BibTeX maintainer*');
mark_fatal;
end;
@y
procedure print_confusion;
begin
print_ln ('---this can''t happen');
print_ln ('*Please notify the BibTeX maintainer*');
mark_fatal;
end;
@#
procedure fatal_cleanup;
begin
case history of
warning_message: begin
  if (err_count = 1) then
      print_ln ('(There was 1 warning)')
  else
      print_ln ('(There were ',err_count:0,' warnings)');
  end;
error_message: begin
  if (err_count = 1) then
      print_ln ('(There was 1 error message)')
  else
      print_ln ('(There were ',err_count:0,' error messages)');
  end;
fatal_message: print_ln ('(That was a fatal error)');
othercases do_nothing;
endcases;
a_close (log_file);
if (history > 1) then halt(history) else halt(0);
end;
@z

@x [initialize] Runtime CLI supplies the aux name, so no interactive retry loop.
var @<Variables for possible command-line processing@>@/
begin
check_cmnd_line := false;                       {many systems will change this}
loop
    begin
    if (check_cmnd_line) then
        @<Process a \(o)possible command line@>
      else
        begin
        write (term_out,'Please type input file name (no extension)--');
        if (eoln(term_in)) then                 {so the first |read| works}
            read_ln (term_in);
        aux_name_length := 0;
        while (not eoln(term_in)) do
            begin
            if (aux_name_length = file_name_size) then
                begin
                while (not eoln(term_in)) do    {discard the rest of the line}
                    get(term_in);
                sam_you_made_the_file_name_too_long;
                end;
            incr(aux_name_length);
            name_of_file[aux_name_length] := term_in^;
            get(term_in);
            end;
        end;
    @<Handle this \.{.aux} name@>;
aux_not_found:
    check_cmnd_line := false;
    end;
aux_found:                      {now we're ready to read the \.{.aux} file}
end;
@y
var i:integer;
begin
aux_name_length := host_bibtex_aux_len();
if (aux_name_length>file_name_size) then aux_name_length:=file_name_size;
for i:=1 to aux_name_length do
    name_of_file[i] := chr(host_bibtex_aux_byte(i-1));
@<Handle this \.{.aux} name@>;
aux_not_found:
    halt(1);
aux_found:                      {now we're ready to read the \.{.aux} file}
end;
@z

@x [globals] Declare terminal file variables.
@!log_file : alpha_file;        {the |file| variable for the \.{.blg} file}
@!bbl_file : alpha_file;        {the |file| variable for the \.{.bbl} file}
@y
@!log_file : alpha_file;        {the |file| variable for the \.{.blg} file}
@!bbl_file : alpha_file;        {the |file| variable for the \.{.bbl} file}
@!tty_out : alpha_file;         {the terminal output stream}
@!tty_in : alpha_file;          {the terminal input stream}
@!aux_done_flag : boolean;      {host adaptation: aux reading has finished}
@!verbose_mode : boolean;       {print progress lines on the terminal}
@!min_crossrefs : integer;      {runtime -min-crossrefs option}
@z

@x [capacity log] Report static capacities in the log after the banner.
print ('The top-level auxiliary file: ');
print_aux_name;
@y
write_ln(log_file,'Capacity: max_strings=',max_strings:0,', hash_size=',hash_size:0,', hash_prime=',hash_prime:0);
if verbose_mode then begin
  print ('The top-level auxiliary file: ');
  print_aux_name;
end else begin
  write (log_file,'The top-level auxiliary file: ');
  out_pool_str (log_file, cur_aux_str);
  write_ln (log_file);
end;
@z

@x [aux loop] Stop the main aux loop when the top-level file ends.
loop
    begin                       {|pop_the_aux_stack| will exit the loop}
    incr(cur_aux_line);
    if (not input_ln(cur_aux_file)) then        {end of current \.{.aux} file}
        pop_the_aux_stack
      else
        get_aux_command_and_process;
    end;
@y
loop
    begin                       {|pop_the_aux_stack| will exit the loop}
    incr(cur_aux_line);
    if (not input_ln(cur_aux_file)) then        {end of current \.{.aux} file}
        begin pop_the_aux_stack;
        if aux_done_flag then goto aux_done;
        end
      else
        get_aux_command_and_process;
    end;
@z

@x [style progress] Be silent on the terminal unless verbose.
print ('The style file: ');
print_bst_name;
@y
if verbose_mode then begin
  print ('The style file: ');
  print_bst_name;
end else begin
  write (log_file,'The style file: ');
  out_pool_str (log_file, bst_str);
  out_pool_str (log_file, s_bst_extension);
  write_ln (log_file);
end;
@z

@x [aux progress] Report nested aux files in the log only (TL default output).
print ('A level-',aux_ptr:0,' auxiliary file: ');
print_aux_name;
@y
write (log_file,'A level-',aux_ptr:0,' auxiliary file: ');
out_pool_str (log_file, cur_aux_str);
write_ln (log_file);
@z

@x [pop aux] Avoid the non-local goto to aux_done.
procedure pop_the_aux_stack;
begin
a_close (cur_aux_file);
if (aux_ptr=0) then
    goto aux_done
  else
    decr(aux_ptr);
end;
@y
procedure pop_the_aux_stack;
begin
a_close (cur_aux_file);
if (aux_ptr=0) then
    aux_done_flag := true
  else
    decr(aux_ptr);
end;
@z

@x [bst error recovery] Avoid the non-local goto to bst_done.
while (last <> 0) do                    {look for a blank input line}
    if (not input_ln(bst_file)) then    {or the end of the file}
        goto bst_done
      else
        incr(bst_line_num);
@y
while (last <> 0) do                    {look for a blank input line}
    if (not input_ln(bst_file)) then    {or the end of the file}
        last := 0
      else
        incr(bst_line_num);
@z

@x [local type] Spell the single local subrange directly.
type @!fn_def_loc = 0..single_fn_space; {for a single |wiz_defined|-function}
var singl_function : packed array[fn_def_loc] of hash_ptr2;
    @!single_ptr : fn_def_loc;  {next storage location for this definition}
    @!copy_ptr : fn_def_loc;    {dummy variable}
@y
var singl_function : packed array[0..single_fn_space] of hash_ptr2;
    @!single_ptr : 0..single_fn_space;  {next storage location for this definition}
    @!copy_ptr : 0..single_fn_space;    {dummy variable}
@z

@x [database progress] Be silent on the terminal unless verbose.
    print ('Database file #',bib_ptr+1:0,': ');
    print_bib_name;@/
@y
    if verbose_mode then begin
      print ('Database file #',bib_ptr+1:0,': ');
      print_bib_name;
    end else begin
      write (log_file,'Database file #',bib_ptr+1:0,': ');
      out_pool_str (log_file, cur_bib_str);
      out_pool_str (log_file, s_bib_extension);
      write_ln (log_file);
    end;
@z
