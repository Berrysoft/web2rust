//! Reference-capture tests for the Rust BibTeX port.
//!
//! Expected outputs in `tests/fixtures/bibtex/` were captured from TeX Live
//! 2026's `bibtex.exe`.  The only tolerated output difference is the banner
//! identity (`TeX Live 2026` vs `web2rust`).  Fixtures are stored with LF
//! newlines and CRLF is normalized on both sides so the suite behaves the
//! same on Windows and WSL/Linux.
//!
//! Our port uses fixed capacities set to TeX Live's defaults for the normal
//! tables (strings, hash table, buffers).  The bigauth fixture needs larger
//! buffer/pool capacities; TeX Live's dynamic-array implementation also logs
//! `Field filled up ...`/`Reallocated ...` growth notices in its `.blg`.
//! Those implementation-specific growth lines are filtered before comparing
//! logs; generated `.bbl` and terminal output still match byte-for-byte.

use std::fs;
use std::path::PathBuf;
use std::process::{Command, Output};
use std::sync::atomic::{AtomicU32, Ordering};

fn fixture_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures/bibtex")
}

fn binary() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_bibtex"))
}

static SCRATCH_COUNTER: AtomicU32 = AtomicU32::new(0);

struct Scratch {
    path: PathBuf,
}

impl Scratch {
    fn from_case(case_name: &str) -> Self {
        let n = SCRATCH_COUNTER.fetch_add(1, Ordering::Relaxed);
        let path = std::env::temp_dir().join(format!(
            "web2rust-bibtex-test-{}-{}-{}",
            std::process::id(),
            n,
            case_name
        ));
        let _ = fs::remove_dir_all(&path);
        fs::create_dir_all(&path).unwrap();
        let case = fixture_root().join(case_name);
        for entry in fs::read_dir(&case).expect("read fixture case") {
            let entry = entry.unwrap();
            let name = entry.file_name();
            if name.to_string_lossy().starts_with("expected.") {
                continue;
            }
            fs::copy(entry.path(), path.join(name)).unwrap();
        }
        Self { path }
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.path);
    }
}

fn run(scratch: &Scratch, args: &[&str]) -> Output {
    Command::new(binary())
        .args(args)
        .current_dir(&scratch.path)
        .env("BIBINPUTS", ".")
        .env("BSTINPUTS", ".")
        .env_remove("TEXINPUTS")
        .env_remove("TEXMFCNF")
        .output()
        .expect("run bibtex")
}

fn normalize_text(bytes: &[u8]) -> String {
    let text = String::from_utf8_lossy(bytes).replace("\r\n", "\n");
    text.replace(
        "This is BibTeX, Version 0.99e (TeX Live 2026)",
        "This is BibTeX, Version 0.99e (web2rust)",
    )
}

fn filter_growth_lines(text: &str) -> String {
    text.lines()
        .filter(|line| {
            !line.starts_with("Field filled up at ") && !line.starts_with("Reallocated ")
        })
        .collect::<Vec<_>>()
        .join("\n")
}

fn expected_text(case: &str, name: &str) -> String {
    let bytes = fs::read(fixture_root().join(case).join(name)).expect("read expected fixture");
    normalize_text(&bytes)
}

fn expected_bytes(case: &str, name: &str) -> Vec<u8> {
    fs::read(fixture_root().join(case).join(name)).expect("read expected fixture")
}

fn assert_capture(case: &str, arg: &str) {
    let scratch = Scratch::from_case(case);
    let output = run(&scratch, &[arg]);
    let expected_exit: i32 = expected_text(case, "expected.exit").trim().parse().unwrap();
    assert_eq!(
        output.status.code(),
        Some(expected_exit),
        "exit mismatch for {case}: stderr={}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert_eq!(
        normalize_text(&output.stdout),
        expected_text(case, "expected.stdout"),
        "stdout mismatch for {case}"
    );
    assert_eq!(
        normalize_text(&output.stderr),
        expected_text(case, "expected.stderr"),
        "stderr mismatch for {case}"
    );
    for extension in ["bbl", "blg"] {
        let actual = fs::read(scratch.path.join(format!("{arg}.{extension}")))
            .unwrap_or_else(|_| panic!("missing {arg}.{extension} for {case}"));
        let expected = expected_bytes(case, &format!("expected.{arg}.{extension}"));
        if extension == "blg" {
            assert_eq!(
                filter_growth_lines(&normalize_text(&actual)),
                filter_growth_lines(&normalize_text(&expected)),
                "log mismatch for {case}"
            );
        } else {
            assert_eq!(
                normalize_text(&actual),
                normalize_text(&expected),
                "bibliography mismatch for {case}"
            );
        }
    }
}

#[test]
fn matches_reference_captures() {
    assert_capture("exampl", "exampl");
    assert_capture("auxinclude", "auxinclude");
    assert_capture("longline", "longline");
    // Large author list: exercises the larger buffer/pool capacities and the
    // statistics report; dynamic-growth log lines are filtered in the test.
    assert_capture("bigauth", "bigauth");
    // Missing database file: error diagnostics, empty bibliography, exit 2.
    assert_capture("badbib", "badbib");
}

#[test]
fn terse_and_min_crossrefs_options() {
    let scratch = Scratch::from_case("exampl");
    let terse = run(&scratch, &["-terse", "exampl"]);
    assert!(terse.status.success());
    assert_eq!(
        normalize_text(&terse.stdout),
        expected_text("exampl", "expected.terse.stdout")
    );
    assert_eq!(
        normalize_text(&fs::read(scratch.path.join("exampl.bbl")).unwrap()),
        expected_text("exampl", "expected.exampl.bbl")
    );
    assert_eq!(
        normalize_text(&fs::read(scratch.path.join("exampl.blg")).unwrap()),
        expected_text("exampl", "expected.exampl.blg")
    );

    let scratch = Scratch::from_case("exampl");
    let min_crossrefs = run(&scratch, &["-min-crossrefs=1", "exampl"]);
    assert!(min_crossrefs.status.success());
    assert_eq!(
        normalize_text(&min_crossrefs.stdout),
        expected_text("exampl", "expected.stdout")
    );
    assert_eq!(
        normalize_text(&fs::read(scratch.path.join("exampl.bbl")).unwrap()),
        expected_text("exampl", "expected.exampl.bbl")
    );
}

#[test]
fn missing_aux_file_is_quiet_and_exits_one() {
    let scratch = Scratch::from_case("exampl");
    let output = run(&scratch, &["missing"]);
    assert_eq!(output.status.code(), Some(1));
    assert_eq!(
        normalize_text(&output.stdout),
        "I couldn't open file name `missing.aux'\n"
    );
    assert!(output.stderr.is_empty());
    assert!(!scratch.path.join("missing.bbl").exists());
    assert!(!scratch.path.join("missing.blg").exists());
}

#[test]
fn help_and_cli_diagnostics_are_semantic() {
    let help = run(&Scratch::from_case("exampl"), &["--help"]);
    assert!(help.status.success());
    let text = normalize_text(&help.stdout);
    assert!(text.contains("Usage: bibtex [OPTION]... AUXFILE[.aux]"), "{text}");
    for option in ["-min-crossrefs=NUMBER", "-terse", "-help", "-version"] {
        assert!(text.contains(option), "help missing {option}: {text}");
    }

    let version = run(&Scratch::from_case("exampl"), &["-version"]);
    assert!(version.status.success());
    assert!(normalize_text(&version.stdout).contains("BibTeX 0.99e (web2rust)"));

    let no_args = run(&Scratch::from_case("exampl"), &[]);
    assert_eq!(no_args.status.code(), Some(1));
    assert!(no_args.stdout.is_empty());
    assert!(normalize_text(&no_args.stderr).contains("Need exactly one file argument"));

    let unknown = run(&Scratch::from_case("exampl"), &["-not-an-option", "exampl"]);
    assert_eq!(unknown.status.code(), Some(1));
    assert!(normalize_text(&unknown.stderr).contains("unrecognized option"));
}
