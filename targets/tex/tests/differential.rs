//! Differential tests for the Rust port of TeX.
//!
//! The tiny-format and TRIP tests are self-contained: TEX.POOL is the
//! generated Rust byte table embedded by `web2rust-runtime` (so the ignored
//! `build/` tree is not required), and the inputs/expected outputs are the
//! captures shipped in `tests/fixtures/tex`.  The plain-format test needs the
//! Computer Modern TFM metrics from an installed TeX Live; when none is found
//! it is skipped (the TFM lookup is the same fallback the runtime uses).

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant};

const BIN: &str = env!("CARGO_BIN_EXE_tex");
static NEXT_SCRATCH: AtomicUsize = AtomicUsize::new(0);

fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("..")
        .canonicalize()
        .expect("repository root")
}

fn fixtures() -> PathBuf {
    repo_root().join("tests").join("fixtures").join("tex")
}

fn scratch(name: &str) -> PathBuf {
    let id = NEXT_SCRATCH.fetch_add(1, Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!(
        "web2rust-tex-test-{name}-{}-{id}",
        std::process::id()
    ));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).expect("create scratch directory");
    dir
}

fn copy_tree(src: &Path, dst: &Path) {
    for entry in fs::read_dir(src).expect("read fixture directory") {
        let entry = entry.expect("fixture entry");
        let path = entry.path();
        let target = dst.join(entry.file_name());
        if path.is_dir() {
            fs::create_dir_all(&target).expect("create fixture subdirectory");
            copy_tree(&path, &target);
        } else {
            fs::copy(&path, &target).expect("copy fixture file");
        }
    }
}

struct Run {
    output: Output,
}

impl Run {
    fn status(&self) -> i32 {
        self.output.status.code().unwrap_or(-1)
    }
    fn stdout(&self) -> String {
        decode(&self.output.stdout)
    }
    fn stderr(&self) -> String {
        decode(&self.output.stderr)
    }
}

fn decode(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes)
        .replace("\r\n", "\n")
        .replace('\r', "\n")
}

fn run(cwd: &Path, args: &[&str], stdin: Option<&Path>, envs: &[(&str, &str)]) -> Run {
    let mut command = Command::new(BIN);
    command
        .current_dir(cwd)
        .args(args)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    if let Some(stdin) = stdin {
        command.stdin(Stdio::from(
            fs::File::open(stdin).expect("open stdin fixture"),
        ));
    } else {
        command.stdin(Stdio::null());
    }
    // Terminal-width detection is host-environment dependent; tests opt in
    // explicitly via the envs slice.
    command.env_remove("WEB2RUST_TERMINAL_WIDTH");
    for (key, value) in envs {
        command.env(key, value);
    }
    let output = command.output().expect("run tex binary");
    Run { output }
}

fn read(path: &Path) -> Vec<u8> {
    fs::read(path).unwrap_or_else(|error| panic!("read {}: {error}", path.display()))
}

fn read_text(path: &Path) -> String {
    decode(&read(path))
}

/// Mask TeX's dates, memory statistics, and dump-size lines.  Everything
/// else (messages, box dumps, error context, DVI bytes) is compared exactly.
fn normalize_tex_text(text: &str) -> String {
    let mut out = String::new();
    for line in text.lines() {
        let mut line = line.to_owned();
        // TeX Live's Web2C/TeXk banner and its kpathsea capability notices
        // are reference-only identity text; web2rust deliberately prints its
        // own banner and does not implement shell escape or %&-line parsing.
        if matches!(
            line.trim(),
            "restricted \\write18 enabled." | "%&-line parsing enabled."
        ) {
            continue;
        }
        if line.starts_with("This is TeX") {
            line = "This is TeX <BANNER>".to_owned();
        } else if line.trim_start().starts_with("(preloaded format=") && line.ends_with(')') {
            line = format!("{}(preloaded format=<FMT>)", leading_spaces(&line));
        } else if line.contains("strings of total length") {
            let indent = leading_spaces(&line);
            line = format!("{indent}<STRINGS OF TOTAL LENGTH>");
        } else if let Some(position) = line.find(" out of ") {
            let _ = position;
            let indent = leading_spaces(&line);
            line = format!("{indent}<STATS OUT OF CAPACITY>");
        } else if let Some(position) = line.find("still untouched:") {
            line = format!("{}still untouched: <MEM>", &line[..position]);
        }
        out.push_str(&line);
        out.push('\n');
    }
    out
}

fn leading_spaces(line: &str) -> &str {
    &line[..line.len() - line.trim_start().len()]
}

fn assert_text_equal(label: &str, actual: &str, expected: &str) {
    let actual = normalize_tex_text(actual);
    let expected = normalize_tex_text(expected);
    if actual != expected {
        let actual_lines: Vec<&str> = actual.lines().collect();
        let expected_lines: Vec<&str> = expected.lines().collect();
        for (index, (left, right)) in expected_lines.iter().zip(actual_lines.iter()).enumerate() {
            if left != right {
                panic!(
                    "{label}: first difference at line {}:\n  expected: {left:?}\n  actual:   {right:?}",
                    index + 1
                );
            }
        }
        panic!(
            "{label}: line counts differ: expected {}, actual {}",
            expected_lines.len(),
            actual_lines.len()
        );
    }
}

fn normalize_dvi(mut bytes: Vec<u8>) -> Vec<u8> {
    if bytes.len() >= 15 {
        let comment_len = bytes[14] as usize;
        let start = 15;
        let end = (start + comment_len).min(bytes.len());
        bytes[start..end].fill(0);
    }
    bytes
}

#[test]
fn mini_format_roundtrip_matches_reference_cli() {
    let dir = stage_fixture("mini");
    let reference = fixtures().join("cases").join("mini");

    // Build mini.fmt with INITEX (`tex -ini -interaction=nonstopmode mini.tex`).
    let build = run(&dir, &["-ini", "-interaction=nonstopmode", "mini.tex"], None, &[]);
    assert_eq!(build.status(), 0, "mini build failed: {}", build.stdout());
    assert!(dir.join("mini.fmt").is_file(), "mini.fmt was not written");
    assert!(dir.join("mini.log").is_file(), "mini.log was not written");
    assert_text_equal(
        "mini build stdout",
        &build.stdout(),
        &read_text(&reference.join("mini-build.stdout")),
    );
    let build_log = read_text(&dir.join("mini.log"));
    assert!(build_log.contains("Beginning to dump on file mini.fmt"));
    assert!(build_log.contains(" (preloaded format=mini "));

    assert!(
        build.stdout().starts_with("This is TeX, Version 3.141592653 (web2rust) (INITEX)"),
        "unexpected INITEX banner: {}",
        build.stdout()
    );
    assert!(!build.stdout().contains("TeX Live"));
    assert!(!build_log.contains("TeX Live"));
    assert!(!build_log.contains("TeXk"));

    // `-fmt=mini doc`: stdout matches the reference apart from the web2rust
    // identity banner (the reference uses its TeXk banner and TL notices).
    let load = run(&dir, &["-interaction=nonstopmode", "-fmt=mini", "doc"], None, &[]);
    assert_eq!(load.status(), 0, "mini load failed: {}", load.stdout());
    assert!(
        load.stdout()
            .starts_with("This is TeX, Version 3.141592653 (web2rust) (preloaded format=mini)"),
        "unexpected -fmt=mini banner: {}",
        load.stdout()
    );
    assert!(!load.stdout().contains("TeX Live"));
    assert!(!load.stdout().contains("TeXk"));
    assert!(!load.stdout().contains("write18"));
    assert_text_equal(
        "mini -fmt=mini stdout",
        &load.stdout(),
        &read_text(&reference.join("mini-load-fmt.stdout")),
    );
    let log = read_text(&dir.join("doc.log"));
    assert!(log.contains("(./doc.tex Hello from mini format! )"));
    assert!(log.contains("No pages of output."));
    assert!(log.contains("**doc"), "log should echo the command-line filename");
    assert!(!log.contains("TeX Live"));
    assert!(!log.contains("TeXk"));

    // `&mini doc`: same format via the first-line ampersand form.
    let amp = run(&dir, &["-interaction=nonstopmode", "&mini", "doc"], None, &[]);
    assert_eq!(amp.status(), 0, "mini &fmt load failed: {}", amp.stdout());
    assert_text_equal(
        "mini &fmt stdout",
        &amp.stdout(),
        &read_text(&reference.join("mini-load-amp.stdout")),
    );
    assert_text_equal(
        "mini &fmt doc.log",
        &read_text(&dir.join("doc.log")),
        &read_text(&reference.join("expected").join("mini-load-amp.doc.log")),
    );

    // A backslash-led argument is TeX input, not a filename.
    let inline = run(
        &dir,
        &["-interaction=nonstopmode", "-fmt=mini", "\\hello\\bye"],
        None,
        &[],
    );
    assert_eq!(inline.status(), 0, "mini inline run failed: {}", inline.stdout());
    assert_text_equal(
        "mini inline stdout",
        &inline.stdout(),
        &read_text(&reference.join("mini-inline.stdout")),
    );
    assert!(dir.join("texput.log").is_file());
}

#[test]
fn cli_identity_is_web2rust() {
    let dir = scratch("cli-identity");
    let version = run(&dir, &["--version"], None, &[]);
    assert_eq!(version.status(), 0);
    let version_text = version.stdout();
    assert!(
        version_text.starts_with("TeX 3.141592653 (web2rust)\n"),
        "unexpected version output: {version_text}"
    );
    assert!(version_text.contains("web2rust"));
    assert!(!version_text.contains("TeX Live"));
    assert!(!version_text.contains("kpathsea"));

    let help = run(&dir, &["--help"], None, &[]);
    assert_eq!(help.status(), 0);
    let help_text = help.stdout();
    assert!(help_text.contains("web2rust"));
    assert!(help_text.contains("-fmt=FMTNAME"));
    assert!(!help_text.contains("TeX Live"));
    assert!(!help_text.contains("kpathsea"));
    assert!(!help_text.contains("TeXk"));
    assert!(!help_text.contains("write18"));
}

#[test]
fn command_line_input_does_not_wait_for_open_stdin() {
    let dir = stage_fixture("mini");
    let mut child = Command::new(BIN)
        .args(["-ini", "-interaction=nonstopmode", "mini.tex"])
        .current_dir(&dir)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("spawn tex");
    // Keep the stdin pipe open (do not write or close it): a terminal user
    // has exactly this situation.  Command-line input must not depend on EOF.
    let deadline = Instant::now() + Duration::from_secs(20);
    let status = loop {
        match child.try_wait().expect("wait for tex") {
            Some(status) => break status,
            None if Instant::now() >= deadline => {
                let _ = child.kill();
                let output = child.wait_with_output().expect("collect timed-out tex");
                panic!(
                    "tex waited for terminal input despite command-line input file: stdout={} stderr={}",
                    String::from_utf8_lossy(&output.stdout),
                    String::from_utf8_lossy(&output.stderr)
                );
            }
            None => std::thread::sleep(Duration::from_millis(20)),
        }
    };
    assert!(status.success(), "mini build failed: {status:?}");
    assert!(dir.join("mini.fmt").is_file(), "mini.fmt was not written");
}

#[test]
fn terminal_width_override_controls_output_wrapping() {
    let dir = stage_fixture("mini");
    let build = run(&dir, &["-ini", "-interaction=nonstopmode", "mini.tex"], None, &[]);
    assert_eq!(build.status(), 0, "mini build failed: {}", build.stdout());

    let message = format!("\\message{{{}}}\\bye", "A".repeat(110));
    let args = ["-interaction=nonstopmode", "-fmt=mini", message.as_str()];
    let default = run(&dir, &args, None, &[]);
    assert_eq!(default.status(), 0, "default-width run failed: {}", default.stdout());
    let wide = run(
        &dir,
        &args,
        None,
        &[("WEB2RUST_TERMINAL_WIDTH", "120")],
    );
    assert_eq!(wide.status(), 0, "wide-width run failed: {}", wide.stdout());

    let default_text = default.stdout();
    let wide_text = wide.stdout();
    assert!(
        default_text.lines().all(|line| line.len() <= 72),
        "default fallback should wrap at 72 columns:\n{default_text}"
    );
    assert!(
        wide_text.contains(&"A".repeat(110)),
        "120-column override should keep the 110-character message on one line:\n{wide_text}"
    );
    assert!(
        !default_text.contains(&"A".repeat(100)),
        "72-column fallback must wrap the long message:\n{default_text}"
    );

    let bad_line = format!("{} \\undefinedcs\n", "A".repeat(110));
    fs::write(dir.join("bad.tex"), bad_line).expect("write width error input");
    let err_args = ["-interaction=nonstopmode", "-fmt=mini", "bad"];
    let default_error = run(&dir, &err_args, None, &[]);
    let wide_error = run(
        &dir,
        &err_args,
        None,
        &[("WEB2RUST_TERMINAL_WIDTH", "120")],
    );
    assert_eq!(default_error.status(), 1, "error run expected to fail");
    assert_eq!(wide_error.status(), 1, "wide error run expected to fail");
    let context_a_count = |text: &str| -> usize {
        text.lines()
            .find(|line| line.starts_with("l.1 ") && line.contains("\\undefinedcs"))
            .map(|line| line.matches('A').count())
            .unwrap_or(0)
    };
    let default_a = context_a_count(&default_error.stdout());
    let wide_a = context_a_count(&wide_error.stdout());
    assert!(
        wide_a > default_a + 10,
        "120-column console should show more error context than the 64-column fallback (default {default_a} A's, wide {wide_a} A's):\ndefault:\n{}\nwide:\n{}",
        default_error.stdout(),
        wide_error.stdout()
    );
}

fn tfm_available() -> bool {
    if std::env::var_os("WEB2RUST_TEXMF_TFM").is_some() {
        return true;
    }
    [
        "C:/texlive/2026/texmf-dist/fonts/tfm",
        "C:/texlive/2025/texmf-dist/fonts/tfm",
        "/usr/share/texlive/texmf-dist/fonts/tfm",
        "/usr/share/texmf-dist/fonts/tfm",
        "/usr/share/texmf/fonts/tfm",
    ]
    .iter()
    .any(|path| Path::new(path).is_dir())
}

#[test]
fn plain_build_and_hello_match_reference_dvi() {
    if !tfm_available() {
        eprintln!("skipping plain differential test: Computer Modern TFM files not installed");
        return;
    }
    let dir = stage_fixture("plain");
    let reference = fixtures().join("cases").join("plain");

    let build = run(&dir, &["-ini", "-interaction=nonstopmode", "tex.ini"], None, &[]);
    assert_eq!(build.status(), 0, "plain build failed: {}", build.stdout());
    assert!(dir.join("tex.fmt").is_file(), "tex.fmt was not written");
    let build_log = read_text(&dir.join("tex.log"));
    assert!(build_log.contains("14787 words of font info for 50 preloaded fonts"));
    assert!(build_log.contains("14 hyphenation exceptions"));
    assert!(build_log.contains("Hyphenation trie of length 6075 has 181 ops"));

    let hello = run(
        &dir,
        &["-output-comment=FIXTURE-COMMENT", "hello"],
        None,
        &[],
    );
    assert_eq!(hello.status(), 0, "plain hello failed: {}", hello.stdout());
    assert_text_equal(
        "plain hello stdout",
        &hello.stdout(),
        &read_text(&reference.join("plain-hello.stdout")),
    );
    assert_text_equal(
        "plain hello.log",
        &read_text(&dir.join("hello.log")),
        &read_text(&reference.join("expected").join("hello.log")),
    );
    let actual_dvi = read(&dir.join("hello.dvi"));
    let expected_dvi = read(&reference.join("expected").join("hello.dvi"));
    assert_eq!(actual_dvi.len(), 216);
    assert_eq!(
        actual_dvi, expected_dvi,
        "--output-comment DVI must be byte-identical to the TeX Live run"
    );

    // A message-only document produces the same stdout sequence apart from
    // the document name and log basename.
    let message = run(&dir, &["msg"], None, &[]);
    assert_eq!(message.status(), 0, "plain msg failed: {}", message.stdout());
    assert_text_equal(
        "plain message stdout",
        &message.stdout(),
        &read_text(&reference.join("plain-message.stdout")),
    );
    assert_text_equal(
        "plain msg.log",
        &read_text(&dir.join("msg.log")),
        &read_text(&reference.join("expected").join("msg.log")),
    );
}

#[test]
fn runtime_capacity_environment_overrides_are_reported() {
    if !tfm_available() {
        eprintln!("skipping capacity override test: Computer Modern TFM files not installed");
        return;
    }
    let dir = stage_fixture("plain");
    let capacity_env = [
        ("WEB2RUST_CAP_MAIN_MEMORY", "30000"),
        ("WEB2RUST_CAP_FONT_MEM_SIZE", "16000"),
        ("WEB2RUST_CAP_FONT_MAX", "60"),
    ];
    let build = run(
        &dir,
        &["-ini", "-interaction=nonstopmode", "tex.ini"],
        None,
        &capacity_env,
    );
    assert_eq!(
        build.status(),
        0,
        "plain build with tight runtime capacities failed: {}",
        build.stdout()
    );
    fs::write(
        dir.join("capacity.tex"),
        b"\\tracingstats=1\n\\bye\n",
    )
    .expect("write capacity test document");
    let stats = run(
        &dir,
        &["-interaction=nonstopmode", "-fmt=tex", "capacity"],
        None,
        &capacity_env,
    );
    assert_eq!(
        stats.status(),
        0,
        "capacity stats run failed: {}",
        stats.stdout()
    );
    let log = read_text(&dir.join("capacity.log"));
    assert!(
        log.contains("words of memory out of 30000"),
        "main_memory override was not reflected:\n{log}"
    );
    assert!(
        log.contains("words of font info for 50 fonts, out of 16000 for 60"),
        "font_mem_size/font_max overrides were not reflected:\n{log}"
    );
}

#[test]
fn trip_stage1_and_stage2_match_reference_behavior() {
    let dir = stage_fixture("trip");
    let reference = fixtures().join("cases").join("trip");
    let expected = reference.join("expected");

    // Stage 1: INITEX reads trip1.in (a blank line, then \input trip) from
    // stdin, executes TRIP's intentional errors, and dumps trip.fmt.
    let stage1 = run(
        &dir,
        &["--progname=initex", "--ini"],
        Some(&reference.join("work").join("trip1.in")),
        &[("TEXMFCNF", ".")],
    );
    assert_eq!(stage1.status(), 1, "TRIP stage 1 must exit with error status");
    assert_eq!(stage1.stderr(), "");
    assert!(dir.join("trip.fmt").is_file(), "trip.fmt was not dumped");
    assert_text_equal(
        "TRIP stage1 stdout",
        &stage1.stdout(),
        &read_text(&reference.join("trip-initex.stdout")),
    );
    assert_text_equal(
        "TRIP stage1 trip.log",
        &read_text(&dir.join("trip.log")),
        &read_text(&expected.join("tripin.log")),
    );
    assert!(read_text(&dir.join("trip.log"))
        .contains("Hyphenation trie of length 273 has 9 ops out of 35111"));

    // Stage 2: load the just-built raw format via `&trip`, run trip.tex.
    let stage2 = run(
        &dir,
        &["--progname=tex"],
        Some(&reference.join("work").join("trip2.in")),
        &[("TEXMFCNF", ".")],
    );
    assert_eq!(stage2.status(), 1, "TRIP stage 2 must exit with error status");
    assert_eq!(stage2.stderr(), "");
    assert_text_equal(
        "TRIP stage2 stdout",
        &stage2.stdout(),
        &read_text(&reference.join("trip-run.stdout")),
    );
    assert_text_equal(
        "TRIP stage2 trip.log",
        &read_text(&dir.join("trip.log")),
        &read_text(&expected.join("trip.log")),
    );
    assert_eq!(
        normalize_dvi(read(&dir.join("trip.dvi"))),
        normalize_dvi(read(&expected.join("trip.dvi"))),
        "trip.dvi differs outside the DVI preamble timestamp"
    );
    assert_eq!(read(&dir.join("tripos.tex")), read(&expected.join("tripos.tex")));
    assert_eq!(read(&dir.join("8terminal.tex")), read(&expected.join("8terminal.tex")));
}

fn stage_fixture(name: &str) -> PathBuf {
    let dir = scratch(name);
    copy_tree(&fixtures().join("cases").join(name).join("work"), &dir);
    // No TEX.POOL is copied: TeX reads it through the runtime fallback to the
    // pool bytes generated into `web2rust-runtime::tex_pool`.
    dir
}
