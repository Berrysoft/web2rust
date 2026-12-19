//! Black-box tests for the `web2rust` command-line driver.

use std::path::PathBuf;
use std::process::Command;

fn workspace_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn web2rust() -> Command {
    Command::new(env!("CARGO_BIN_EXE_web2rust"))
}

fn temp_file(name: &str) -> PathBuf {
    std::env::temp_dir().join(format!("web2rust-cli-{}-{name}", std::process::id()))
}

#[test]
fn parse_pooltype_prints_an_ast() {
    let output = web2rust()
        .current_dir(workspace_root())
        .args(["parse", "build/pooltype.p", "--ast"])
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "parse failed: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    let stdout = String::from_utf8(output.stdout).unwrap();
    assert!(stdout.contains("program POOLtype(poolfile, output);"));
    assert!(stdout.contains("label 9999;"));
    assert!(stdout.contains("procedure initialize;"));
    assert!(stdout.contains("repeat"));
    assert!(stdout.contains("fail("));
    assert!(
        !stdout.contains("Span {"),
        "the compact AST dump should omit spans"
    );
}

#[test]
fn compile_pooltype_matches_the_checked_in_target() {
    let generated = temp_file("pooltype.rs");
    let status = web2rust()
        .current_dir(workspace_root())
        .args([
            "compile",
            "build/pooltype.p",
            "-o",
            generated.to_str().unwrap(),
            "--program-name",
            "pooltype",
            "--input-extension",
            "pool",
            "--unchecked-index",
        ])
        .status()
        .unwrap();
    assert!(status.success(), "compile command failed");
    let generated_bytes = std::fs::read(&generated).unwrap();
    let checked_in =
        std::fs::read(workspace_root().join("targets/pooltype/src/pooltype.rs")).unwrap();
    let _ = std::fs::remove_file(&generated);
    assert_eq!(generated_bytes, checked_in);
}

#[test]
fn syntax_errors_are_exit_nonzero_and_carry_a_span() {
    let input = temp_file("broken.p");
    let source = b"program P;\nbegin\n  x := ;\nend.";
    std::fs::write(&input, source).unwrap();
    let output = web2rust()
        .args(["parse", input.to_str().unwrap()])
        .output()
        .unwrap();
    let _ = std::fs::remove_file(&input);
    assert_eq!(output.status.code(), Some(1));
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stderr.contains("error:"), "stderr was: {stderr}");
    assert!(stderr.contains("3:8"), "stderr was: {stderr}");
    assert!(
        stderr.contains("expected an expression"),
        "stderr was: {stderr}"
    );
}

#[test]
fn usage_errors_are_exit_nonzero() {
    // clap owns usage diagnostics: a missing required argument or unknown
    // subcommand is a usage error (exit 2) with a hint on stderr.
    let output = web2rust().args(["compile"]).output().unwrap();
    assert_eq!(output.status.code(), Some(2));
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stderr.contains("<INPUT>"), "{stderr}");
    assert!(stderr.contains("required arguments"), "{stderr}");

    let output = web2rust().args(["frobnicate"]).output().unwrap();
    assert_eq!(output.status.code(), Some(2));
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stderr.contains("unrecognized subcommand"), "{stderr}");

    let output = web2rust().output().unwrap();
    assert_eq!(output.status.code(), Some(2));
}

#[test]
fn help_and_version_succeed() {
    for args in [
        vec!["--help"],
        vec!["--version"],
        vec!["parse", "--help"],
        vec!["compile", "--help"],
    ] {
        let output = web2rust().args(args).output().unwrap();
        assert!(output.status.success());
        assert!(!output.stdout.is_empty());
    }
}
