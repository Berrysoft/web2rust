//! End-to-end behavior tests for the generated Rust POOLtype binary.
//!
//! The checked-in fixtures are exact reference outputs captured from
//! TeX Live 2026's C `pooltype.exe`.  On Windows the local tests compare
//! stdout/stderr byte-for-byte (including CRLF and high bytes).  On other
//! hosts the reference's Windows CRLF is normalized to the native LF that
//! the Rust runtime emits; everything else still has to match exactly.
//!
//! When a local reference binary is available, a second test reruns the
//! reference live and compares both programs on every fixture.  Set
//! `POOLTYPE_REFERENCE` to point at a different reference executable.

use std::collections::BTreeSet;
use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

fn pooltype_binary() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_pooltype"))
}

fn fixture_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures/pooltype")
}

/// All root-level `*.pool` files that have the golden `.stdout`, `.stderr`,
/// and `.exit` companions.  Subdirectories hold CLI observations and helper
/// files, not the pool-content goldens.
fn golden_pools() -> Vec<PathBuf> {
    let dir = fixture_dir();
    let mut pools = Vec::new();
    for entry in std::fs::read_dir(&dir).unwrap() {
        let path = entry.unwrap().path();
        if path.extension().and_then(|ext| ext.to_str()) != Some("pool") {
            continue;
        }
        if path.with_extension("stdout").is_file()
            && path.with_extension("stderr").is_file()
            && path.with_extension("exit").is_file()
        {
            pools.push(path);
        }
    }
    pools.sort();
    pools
}

fn run_program(program: &Path, args: &[OsString], cwd: &Path) -> Output {
    Command::new(program)
        .args(args)
        .current_dir(cwd)
        .output()
        .unwrap_or_else(|error| panic!("failed to run {}: {error}", program.display()))
}

fn normalize_reference_newlines(bytes: Vec<u8>) -> Vec<u8> {
    if cfg!(windows) {
        return bytes;
    }
    let mut out = Vec::with_capacity(bytes.len());
    let mut index = 0;
    while index < bytes.len() {
        if bytes[index] == b'\r' && bytes.get(index + 1) == Some(&b'\n') {
            index += 1;
            continue;
        }
        out.push(bytes[index]);
        index += 1;
    }
    out
}

fn expected_bytes(path: &Path) -> Vec<u8> {
    normalize_reference_newlines(
        std::fs::read(path).unwrap_or_else(|error| {
            panic!("cannot read expected fixture {}: {error}", path.display())
        }),
    )
}

fn expected_exit(path: &Path) -> i32 {
    std::fs::read_to_string(path)
        .unwrap_or_else(|error| panic!("cannot read {}: {error}", path.display()))
        .trim()
        .parse()
        .unwrap_or_else(|error| panic!("bad exit code in {}: {error}", path.display()))
}

fn first_difference(actual: &[u8], expected: &[u8]) -> String {
    let common = actual.len().min(expected.len());
    for index in 0..common {
        if actual[index] != expected[index] {
            let start = index.saturating_sub(32);
            return format!(
                "first difference at byte {index}:\n  actual:   {:?}\n  expected: {:?}",
                &actual[start..(index + 48).min(actual.len())],
                &expected[start..(index + 48).min(expected.len())]
            );
        }
    }
    format!(
        "lengths differ: actual {}, expected {}",
        actual.len(),
        expected.len()
    )
}

#[test]
fn all_golden_fixtures_match_byte_for_byte_on_windows() {
    let dir = fixture_dir();
    let pools = golden_pools();
    assert!(!pools.is_empty(), "no golden .pool fixtures found");
    let binary = pooltype_binary();

    for pool in &pools {
        let name = pool.file_name().unwrap();
        let output = run_program(&binary, &[name.to_os_string()], &dir);
        let expected_stdout = expected_bytes(&pool.with_extension("stdout"));
        let expected_stderr = expected_bytes(&pool.with_extension("stderr"));
        let expected_code = expected_exit(&pool.with_extension("exit"));

        assert_eq!(
            output.status.code(),
            Some(expected_code),
            "{}: wrong exit code; stderr={:?}",
            name.to_string_lossy(),
            output.stderr
        );
        assert_eq!(
            output.stdout,
            expected_stdout,
            "{}: stdout mismatch: {}",
            name.to_string_lossy(),
            first_difference(&output.stdout, &expected_stdout)
        );
        assert_eq!(
            output.stderr,
            expected_stderr,
            "{}: stderr mismatch: {}",
            name.to_string_lossy(),
            first_difference(&output.stderr, &expected_stderr)
        );
    }
}

fn reference_binary() -> Option<PathBuf> {
    if let Some(path) = std::env::var_os("POOLTYPE_REFERENCE") {
        let path = PathBuf::from(path);
        if path.is_file() {
            return Some(path);
        }
        panic!(
            "POOLTYPE_REFERENCE is set but {} is not a file",
            path.display()
        );
    }
    let default = PathBuf::from(r"C:\texlive\2026\bin\windows\pooltype.exe");
    default.is_file().then_some(default)
}

#[test]
fn matches_reference_pooltype_live_when_available() {
    let Some(reference) = reference_binary() else {
        eprintln!(
            "skipping live differential test: no reference POOLTYPE found \
             (set POOLTYPE_REFERENCE to enable it)"
        );
        return;
    };
    let dir = fixture_dir();
    let binary = pooltype_binary();
    let mut checked = BTreeSet::new();

    for pool in golden_pools() {
        let name = pool.file_name().unwrap().to_os_string();
        let args = [name];
        let reference_output = run_program(&reference, &args, &dir);
        let our_output = run_program(&binary, &args, &dir);
        let shown = args[0].to_string_lossy();

        assert_eq!(
            our_output.status.code(),
            reference_output.status.code(),
            "{shown}: exit code differs from reference"
        );
        assert_eq!(
            our_output.stdout,
            reference_output.stdout,
            "{shown}: stdout differs from live reference: {}",
            first_difference(&our_output.stdout, &reference_output.stdout)
        );
        assert_eq!(
            our_output.stderr,
            reference_output.stderr,
            "{shown}: stderr differs from live reference: {}",
            first_difference(&our_output.stderr, &reference_output.stderr)
        );
        checked.insert(shown.into_owned());
    }

    assert_eq!(checked.len(), golden_pools().len());
    eprintln!(
        "live differential test: {} fixtures matched {} exactly",
        checked.len(),
        reference.display()
    );
}

#[test]
fn no_args_two_args_and_missing_file_use_the_reference_diagnostic_contract() {
    let dir = fixture_dir();
    let binary = pooltype_binary();
    let newline = if cfg!(windows) { "\r\n" } else { "\n" };

    let expected_count_error = format!(
        "pooltype: Need exactly one file argument.{newline}\
         Try `pooltype --help' for more information.{newline}"
    );

    for args in [
        Vec::<&str>::new(),
        vec!["tangle-tiny.pool", "tangle-tiny.pool"],
    ] {
        let args: Vec<OsString> = args.into_iter().map(OsString::from).collect();
        let output = run_program(&binary, &args, &dir);
        assert_eq!(output.status.code(), Some(1));
        assert!(output.stdout.is_empty());
        assert_eq!(
            String::from_utf8_lossy(&output.stderr),
            expected_count_error
        );
    }

    let output = run_program(&binary, &[OsString::from("no-such-pooltype-file")], &dir);
    assert_eq!(output.status.code(), Some(1));
    assert!(output.stdout.is_empty());
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        stderr.starts_with("no-such-pooltype-file.pool: No such file or directory"),
        "unexpected missing-file diagnostic: {stderr:?}"
    );
    assert!(stderr.contains("pooltype"), "{stderr:?}");
}

#[test]
fn default_pool_extension_and_dotted_basenames_follow_the_reference_rules() {
    let dir = fixture_dir();
    let binary = pooltype_binary();

    let with_extension = run_program(&binary, &[OsString::from("tangle-tiny.pool")], &dir);
    let without_extension = run_program(&binary, &[OsString::from("tangle-tiny")], &dir);
    assert!(with_extension.status.success());
    assert!(without_extension.status.success());
    assert_eq!(with_extension.stdout, without_extension.stdout);
    assert_eq!(with_extension.stderr, without_extension.stderr);

    // Basename `dotted.name` already has an extension, so the reference
    // does not turn it into `dotted.name.pool`; opening `dotted.name` fails.
    let dotted = run_program(&binary, &[OsString::from("dotted.name")], &dir);
    assert_eq!(dotted.status.code(), Some(1));
    assert!(dotted.stdout.is_empty());
    let dotted_explicit = run_program(&binary, &[OsString::from("dotted.name.pool")], &dir);
    assert!(dotted_explicit.status.success());
    assert_eq!(
        dotted_explicit.stdout,
        expected_bytes(&dir.join("dotted.name.stdout"))
    );
}

#[test]
fn help_version_and_double_dash_work() {
    let dir = fixture_dir();
    let binary = pooltype_binary();

    for flag in ["--help", "-help", "-h"] {
        let output = run_program(&binary, &[OsString::from(flag)], &dir);
        assert!(output.status.success());
        let stdout = String::from_utf8(output.stdout).unwrap();
        assert!(stdout.contains("Usage: pooltype [OPTION]... POOLFILE[.pool]"));
        assert!(stdout.contains("-help"));
        assert!(stdout.contains("-version"));
        assert!(output.stderr.is_empty());
    }

    for flag in ["--version", "-version"] {
        let output = run_program(&binary, &[OsString::from(flag)], &dir);
        assert!(output.status.success());
        let stdout = String::from_utf8(output.stdout).unwrap();
        assert!(stdout.contains("pooltype"));
        assert!(stdout.contains("web2rust"));
    }

    // `--` ends option parsing; an option-looking positional after it is a
    // file name (and therefore fails to open, not "unknown option").
    let output = run_program(
        &binary,
        &[OsString::from("--"), OsString::from("--not-an-option")],
        &dir,
    );
    assert_eq!(output.status.code(), Some(1));
    assert!(output.stdout.is_empty());
    assert!(String::from_utf8_lossy(&output.stderr).contains("--not-an-option.pool"));
}
