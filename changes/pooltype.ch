% pooltype.ch for the Rust target (web2rust).
%
% This file is intentionally small.  It contains only the source-level
% adaptations that the Rust port makes to Knuth's POOLtype WEB source.
% Command-line handling, file binding, and the Pascal I/O primitives are
% provided by web2rust-runtime instead of being patched into the WEB source.
%
% Changes:
%
%   [10] Treat every input byte as an eight-bit character.  TeX Live's
%        POOLtype does the same; Knuth's default maps bytes 0..31 and
%        127..255 to spaces.
%
%   [15] Report malformed pool-file errors on stderr and exit with status 1.
%        The Rust runtime's `fail` host primitive prints the message and
%        terminates.  This also removes the only goto in the program.

@x [10] Let all eight-bit input bytes retain their value.
for i:=0 to @'37 do xchr[i]:=' ';
for i:=@'177 to @'377 do xchr[i]:=' ';
@y
for i:=0 to @'37 do xchr[i]:=chr(i);
for i:=@'177 to @'377 do xchr[i]:=chr(i);
@z

@x [15] Report errors on stderr and exit with a non-zero status.
@d abort(#)==begin write_ln(#); goto 9999;
  end
@y
@d abort(#)==fail(#)
@z
