//! Reference-capture tests for the Rust DVItype port.
//!
//! The expected files in `tests/fixtures/dvitype/` were captured from TeX
//! Live 2026's `dvitype.exe`.  Our binary identifies itself as `(web2rust)`;
//! the capture banner is the only tolerated difference for normal runs.
//! Fixtures are stored with LF newlines; Windows CRLF is normalized on both
//! sides so the suite behaves the same on Windows and WSL/Linux.

use std::fs;
use std::path::PathBuf;
use std::process::{Command, Output};

fn fixture_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures/dvitype")
}

fn binary() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_dvitype"))
}

fn run_in_fixture(args: &[&str]) -> Output {
    let root = fixture_root();
    let fonts = root.join("fonts");
    Command::new(binary())
        .args(args)
        .current_dir(&root)
        // Self-contained TFM lookup: only the fixture fonts, no host TeX
        // installation is needed.
        .env("WEB2RUST_TEXMF_TFM", &fonts)
        .env("TFMFONTS", &fonts)
        .env("TEXFONTS", &fonts)
        .output()
        .expect("run dvitype")
}

fn normalized_stdout(bytes: &[u8]) -> String {
    let text = String::from_utf8_lossy(bytes).replace("\r\n", "\n");
    text.replace(
        "This is DVItype, Version 3.6 (TeX Live 2026)",
        "This is DVItype, Version 3.6 (web2rust)",
    )
}

fn expected(name: &str) -> String {
    let bytes = fs::read(fixture_root().join(name)).expect("read expected fixture");
    normalized_stdout(&bytes)
}

fn normalized_stderr(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).replace("\r\n", "\n")
}

fn assert_capture(args: &[&str], stdout_fixture: &str, stderr_fixture: Option<&str>, want_ok: bool) {
    let output = run_in_fixture(args);
    let actual_stdout = normalized_stdout(&output.stdout);
    let expected_stdout = expected(stdout_fixture);
    assert_eq!(
        actual_stdout, expected_stdout,
        "stdout mismatch for dvitype {args:?}"
    );
    match stderr_fixture {
        Some(name) => assert_eq!(
            normalized_stderr(&output.stderr),
            normalized_stderr(&fs::read(fixture_root().join(name)).unwrap()),
            "stderr mismatch for dvitype {args:?}"
        ),
        None => assert!(
            output.stderr.is_empty(),
            "unexpected stderr for dvitype {args:?}: {}",
            String::from_utf8_lossy(&output.stderr)
        ),
    }
    if want_ok {
        assert!(
            output.status.success(),
            "dvitype {args:?} failed: {}",
            String::from_utf8_lossy(&output.stderr)
        );
    } else {
        assert_eq!(
            output.status.code(),
            Some(1),
            "dvitype {args:?} should exit 1"
        );
    }
}

#[test]
fn matches_reference_captures() {
    // Basic DVI verification, with a real TFM lookup from the fixture dir.
    assert_capture(&["hello.dvi"], "hello.stdout", None, true);
    // Default `.dvi` extension is appended when the argument has none.
    assert_capture(&["hello"], "hello.stdout", None, true);
    // Missing TFM: DVItype continues and reports the font as not loaded.
    assert_capture(&["trip.dvi"], "trip.stdout", None, true);
    // -show-opcodes appends decimal annotations after numeric opcodes.
    assert_capture(
        &["-show-opcodes", "hello.dvi"],
        "hello-opcodes.stdout",
        None,
        true,
    );
    // Option summary, real formatting (width/precision), page-start syntax,
    // dpi, magnification override and -max-pages.
    assert_capture(
        &[
            "-output-level=2",
            "-max-pages=1",
            "-dpi=72.5",
            "-magnification=1200",
            "-page-start=*.*.1",
            "hello.dvi",
        ],
        "hello-options.stdout",
        None,
        true,
    );
    // Malformed input is diagnosed on stderr and exits with status 1.
    assert_capture(&["bad.dvi"], "bad.stdout", Some("bad.stderr"), false);
}

#[test]
fn help_and_version_are_semantic() {
    let help = run_in_fixture(&["--help"]);
    assert!(help.status.success());
    let text = normalized_stdout(&help.stdout);
    assert!(text.contains("Usage: dvitype [OPTION]... DVIFILE[.dvi]"), "{text}");
    for option in [
        "-dpi=REAL",
        "-magnification=NUMBER",
        "-max-pages=NUMBER",
        "-output-level=NUMBER",
        "-page-start=PAGE-SPEC",
        "-show-opcodes",
        "-help",
        "-version",
    ] {
        assert!(text.contains(option), "help missing {option}: {text}");
    }

    let version = run_in_fixture(&["-version"]);
    assert!(version.status.success());
    let text = normalized_stdout(&version.stdout);
    assert!(text.contains("DVItype 3.6 (web2rust)"), "{text}");
}

#[test]
fn cli_diagnostics() {
    let no_args = run_in_fixture(&[]);
    assert_eq!(no_args.status.code(), Some(1));
    assert!(no_args.stdout.is_empty());
    let err = normalized_stderr(&no_args.stderr);
    assert!(err.contains("Need exactly one file argument"), "{err}");

    let unknown = run_in_fixture(&["-not-an-option", "hello.dvi"]);
    assert_eq!(unknown.status.code(), Some(1));
    let err = normalized_stderr(&unknown.stderr);
    assert!(err.contains("unrecognized option"), "{err}");

    let missing = run_in_fixture(&["no-such-file.dvi"]);
    assert_eq!(missing.status.code(), Some(1));
    // TeX Live prints the banner and selected options before diagnosing the
    // missing input; the error then goes to stderr in `<path>: reason` /
    // `<program>: ` form.
    assert_eq!(
        normalized_stdout(&missing.stdout),
        expected("missing.stdout"),
        "missing-file stdout should contain the banner and options"
    );
    let err = normalized_stderr(&missing.stderr);
    let mut lines = err.lines();
    assert_eq!(
        lines.next(),
        Some("no-such-file.dvi: No such file or directory"),
        "{err}"
    );
    let program_line = lines.next().unwrap_or("");
    assert!(
        program_line.starts_with("dvitype") && program_line.ends_with(": "),
        "unexpected program prefix in missing-file diagnostic: {err}"
    );
    assert!(lines.next().is_none(), "unexpected trailing stderr: {err}");
}
