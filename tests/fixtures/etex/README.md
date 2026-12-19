# e-TeX fixtures

`etex.ini` is a tiny, font-independent format source used by the e-TeX
integration tests.  It is not reference output captured from TeX Live:

- The format is built in an `INITEX` run with a leading `*` on the initial
  command line, which is how e-TeX enters extended mode (`etex.web` checks
  `buffer[loc]="*"` and generates its extra primitives).
- Loading the resulting `etex.fmt` prints `entering extended mode` and must
  expose e-TeX primitives.  The test runs `\hello\bye`, whose `\message`
  must print `version=2; numexpr=5; detokenize=\foo bar; unexpanded=\baz ;
  protected=macro:->\keep`.  (The space after `\baz` is TeX's control-word
  terminator in the message.)  Those values are e-TeX semantics:
  `\eTeXversion` is 2, `\numexpr 2+3` is 5, `\detokenize` emits its tokens
  as characters, `\unexpanded` inhibits expansion of `\baz`, and
  `\protected` keeps `\keep` from expanding inside `\edef`.

The plain-format test does not need a checked-in e-TeX fixture: it builds
`plain.fmt` from the TeX fixtures' `plain.tex`/`hyphen.tex`, uses the
installed Computer Modern TFMs, and checks the e-TeX-generated `hello.dvi`
against the TeX Live TeX reference `tests/fixtures/tex/cases/plain/expected/hello.dvi`.

## `etrip/`

The `etrip/` directory is copied from TeX Live 2026 source
`texk/web2c/etexdir/etrip/` and is the reference e-TRIP torture/validation
exercise for e-TeX 2.6:

- `etrip.tex`, `etrip.pl`: e-TRIP source and its PL font metric description.
  `etrip.tfm` was generated from `etrip.pl` with TeX Live 2026 `pltotf.exe`
  (3,116 B); it is checked in so tests do not need `pltotf` installed.
- `etrip2.in` (`*etrip`): stdin for the e-IniTeX build stage (leading `*`
  enables extended mode; the `! Not a letter.` error is intentional and the
  format is still dumped).
- `etrip3.in` (`&etrip etrip`): stdin for the production e-TeX run.
- `etripin.log`, `etrip.log`, `etrip.out`: TeX Live 2023 captures supplied
  in the TeX Live 2026 tree.  The test normalizes only implementation/date
  banner lines and memory/string statistics (the reference ran with triptrap's
  small static `texmf.cnf` capacities, while the Rust port uses its own static
  capacities).  Every other line of the 4,427-line e-TRIP transcript, plus
  `etrip.out` bytes and the 220-byte `etrip.dvi` size, is checked.
