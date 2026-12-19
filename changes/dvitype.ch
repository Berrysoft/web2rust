% dvitype.ch for the web2rust target.
%
% Our own minimal change file for Knuth's DVItype WEB source.  The DVI
% algorithm stays in dvitype.web; this file only adapts host-dependent
% pieces: the identity banner, non-local abort, CLI options handled by the
% Rust runtime, and a few wording/setup details.  It intentionally avoids
% the Web2C C/kpathsea/getopt changes.

@x [banner] web2rust identity.
@d banner=='This is DVItype, Version 3.6' {printed when the program starts}
@y
@d banner=='This is DVItype, Version 3.6 (web2rust)' {printed when the program starts}
@z

@x [abort] stderr diagnostics and exit instead of a non-local goto.
@d abort(#)==begin print(' ',#); jump_out;
    end
@d bad_dvi(#)==abort('Bad DVI file: ',#,'!')
@.Bad DVI file@>

@p procedure jump_out;
begin goto final_end;
end;
@y
@d abort(#)==begin write_ln(stderr,#); jump_out;
    end
@d bad_dvi(#)==abort('Bad DVI file: ',#,'!')
@.Bad DVI file@>

@p procedure jump_out;
begin halt(1);
end;
@z

@x [globals] remember -show-opcodes.
@!out_mode:errors_only..the_works; {controls the amount of output}
@!max_pages:integer; {at most this many |bop..eop| pages will be printed}
@!resolution:real; {pixels per inch}
@!new_mag:integer; {if positive, overrides the postamble's magnification}
@y
@!out_mode:errors_only..the_works; {controls the amount of output}
@!max_pages:integer; {at most this many |bop..eop| pages will be printed}
@!resolution:real; {pixels per inch}
@!new_mag:integer; {if positive, overrides the postamble's magnification}
@!show_opcodes:boolean; {show numeric opcodes in decimal}
@z

@x [show] optionally display numeric opcodes.
@d show(#)==begin flush_text; showing:=true; print(a:1,': ',#);
  end
@d major(#)==if out_mode>errors_only then show(#)
@d minor(#)==if out_mode>terse then
  begin showing:=true; print(a:1,': ',#);
  end
@y
@d show(#)==begin flush_text; showing:=true; print(a:1,': ',#);
  if show_opcodes and (o>=128) then print(' {',o:1,'}');
  end
@d major(#)==if out_mode>errors_only then show(#)
@d minor(#)==if out_mode>terse then
  begin showing:=true; print(a:1,': ',#);
  if show_opcodes and (o>=128) then print(' {',o:1,'}');
  end
@z

@x [main] initialize options from the host and print the option summary.
@p begin initialize; {get all variables initialized}
dialog; {set up all the options}
@<Process the preamble@>;
@y
@p procedure host_options; {runtime-parsed CLI options and their summary}
var i:integer;
begin
out_mode:=host_option_int('dvitype_output_level');
max_pages:=host_option_int('dvitype_max_pages');
resolution:=host_option_real('dvitype_resolution');
new_mag:=host_option_int('dvitype_magnification');
show_opcodes:=host_option_bool('dvitype_show_opcodes');
start_vals:=host_page_start_count();
if start_vals<0 then start_vals:=0;
if start_vals>9 then start_vals:=9;
for i:=0 to 9 do
  begin start_there[i]:=host_page_start_present(i);
  start_count[i]:=host_page_start_value(i);
  end;
print_ln('Options selected:');
print('  Starting page = ');
for i:=0 to start_vals do
  begin if start_there[i] then print(start_count[i]:1)
  else print('*');
  if i<start_vals then print('.')
  else print_ln(' ');
  end;
print_ln('  Maximum number of pages = ',max_pages:1);
print('  Output level = ',out_mode:1);
case out_mode of
errors_only: print_ln(' (showing bops, fonts, and error messages only)');
terse: print_ln(' (terse)');
mnemonics_only: print_ln(' (mnemonics)');
verbose: print_ln(' (verbose)');
the_works: print_ln(' (the works)');
end;
print_ln('  Resolution = ',resolution:12:8,' pixels per inch');
if new_mag>0 then print_ln('  New magnification factor = ',new_mag/1000.0:8:3);
end;
begin initialize; {get all variables initialized}
host_options; {set up all the options}
@<Process the preamble@>;
@z
