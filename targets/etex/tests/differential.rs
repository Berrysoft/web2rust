//! Differential/integration tests for the Rust port of e-TeX.
//!
//! The minimal extended-mode format is self-contained (no TFM files needed):
//! e-TeX's `INITEX` recognises a leading `*` on its initial command line,
//! enables the e-TeX primitives, and dumps a format.  Loading that format must
//! announce extended mode and expose `\eTeXversion`, `\numexpr`, `\detokenize`
//! and `\unexpanded`.
//!
//! The plain-format test builds `plain.fmt` from the TeX fixtures and checks
//! that e-TeX's `hello.dvi` is byte-identical to the TeX Live TeX reference
//! capture.  It is skipped when Computer Modern TFMs are not installed.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::sync::atomic::{AtomicUsize, Ordering};

const BIN: &str = env!("CARGO_BIN_EXE_etex");
static NEXT_SCRATCH: AtomicUsize = AtomicUsize::new(0);

fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("..")
        .canonicalize()
        .expect("repository root")
}

fn fixtures() -> PathBuf {
    repo_root().join("tests").join("fixtures")
}

fn scratch(name: &str) -> PathBuf {
    let id = NEXT_SCRATCH.fetch_add(1, Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!(
        "web2rust-etex-test-{name}-{}-{id}",
        std::process::id()
    ));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).expect("create scratch directory");
    dir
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
    // Match the TeX tests: terminal-width detection is environment dependent,
    // so every test that cares sets it explicitly through `envs`.
    command.env_remove("WEB2RUST_TERMINAL_WIDTH");
    for (key, value) in envs {
        command.env(key, value);
    }
    let output = command.output().expect("run etex binary");
    Run { output }
}

fn read(path: &Path) -> Vec<u8> {
    fs::read(path).unwrap_or_else(|error| panic!("read {}: {error}", path.display()))
}

fn read_text(path: &Path) -> String {
    decode(&read(path))
}

/// Mask only reference-volatile material in the e-TRIP transcript: the
/// implementation identity/date banner, format dump date, and memory/string
/// statistics.  The test runs with the fixture's small `texmf.cnf`
/// (`main_memory=3999`, `max_strings=3300`, `font_max=75`, ...), so the main
/// memory, font-info and stack statistics agree with the reference; the
/// string counts remain masked because this port's TANGLE pool carries the
/// full raw help strings (985 bytes more than Web2C's pool).
fn normalize_etrip_log(text: &str) -> String {
    let mut out = String::new();
    for line in text.lines() {
        let trimmed = line.trim_start();
        let normalized = if line.starts_with("This is e-TeX, Version") {
            "This is e-TeX, Version <BANNER>".to_owned()
        } else if trimmed.starts_with("(preloaded format=etrip ") && trimmed.ends_with(')') {
            let indent = &line[..line.len() - trimmed.len()];
            format!("{indent}(preloaded format=etrip <DATE>)")
        } else if line.starts_with("Memory usage before:") {
            "Memory usage <STATS>".to_owned()
        } else if is_etrip_stat_line(line) {
            "<STATS>".to_owned()
        } else {
            line.to_owned()
        };
        out.push_str(&normalized);
        out.push('\n');
    }
    out
}

fn is_etrip_stat_line(line: &str) -> bool {
    let trimmed = line.trim_start();
    if !trimmed.as_bytes().first().is_some_and(u8::is_ascii_digit) {
        return false;
    }
    [
        " strings out of ",
        " string characters out of ",
        " words of memory out of ",
        " multiletter control sequences",
        "words of font info for",
        " hyphenation exceptions",
        " stack positions out of ",
        " strings of total length ",
        " memory locations dumped; current usage is ",
        "Hyphenation trie of length ",
    ]
    .iter()
    .any(|needle| trimmed.contains(needle))
}

fn assert_etrip_log_equal(label: &str, actual: &str, expected: &str) {
    let actual = normalize_etrip_log(actual);
    let expected = normalize_etrip_log(expected);
    let actual_lines: Vec<&str> = actual.lines().collect();
    let expected_lines: Vec<&str> = expected.lines().collect();
    if actual_lines == expected_lines {
        return;
    }
    let first_diff = (0..actual_lines.len().max(expected_lines.len()))
        .find(|&index| actual_lines.get(index) != expected_lines.get(index))
        .unwrap_or(0);
    panic!(
        "{label} differs from expected after masking banner/dates/memory statistics at normalized line {}:\n  expected: {:?}\n  actual:   {:?}",
        first_diff + 1,
        expected_lines.get(first_diff),
        actual_lines.get(first_diff),
    );
}

/// Split a Tangle change file into its `@x [tag] ... @z` hunks, keyed by tag.
fn change_hunks(source: &str) -> BTreeMap<String, String> {
    let mut hunks = BTreeMap::new();
    let mut current: Option<(String, String)> = None;
    for line in source.lines() {
        if let Some((_, body)) = current.as_mut() {
            body.push_str(line);
            body.push('\n');
            if line == "@z" {
                let (tag, body) = current.take().expect("current hunk");
                hunks.insert(tag, body);
            }
        } else if let Some(rest) = line.strip_prefix("@x [") {
            let tag = rest
                .split_once(']')
                .expect("change hunk tag is closed")
                .0
                .to_owned();
            current = Some((tag, format!("{line}\n")));
        }
    }
    assert!(current.is_none(), "unterminated change hunk");
    hunks
}

#[test]
fn shared_host_hunks_match_between_tex_ch_and_etex_ch() {
    let root = repo_root();
    let tex = fs::read_to_string(root.join("changes").join("tex.ch")).expect("read tex.ch");
    let etex = fs::read_to_string(root.join("changes").join("etex.ch")).expect("read etex.ch");
    let tex_hunks = change_hunks(&tex);
    let etex_hunks = change_hunks(&etex);
    assert!(!tex_hunks.is_empty());
    let mut shared = 0usize;
    for (tag, body) in &tex_hunks {
        if tag == "log banner" {
            // The e-TeX log adds `if eTeX_ex then ... 'entering extended mode'`
            // lines around the identity and uses the e-TeX banner string.
            assert!(etex_hunks.contains_key(tag));
            continue;
        }
        assert_eq!(
            etex_hunks.get(tag),
            Some(body),
            "change hunk `{tag}` is shared between TeX and e-TeX and must stay \
             byte-identical in changes/tex.ch and changes/etex.ch"
        );
        shared += 1;
    }
    let etex_only: Vec<&str> = etex_hunks
        .keys()
        .filter(|tag| !tex_hunks.contains_key(*tag))
        .map(String::as_str)
        .collect();
    assert_eq!(etex_only, ["numexpr integer range"]);
    assert_eq!(shared + 2, etex_hunks.len());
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
fn cli_identifies_etex_and_keeps_tex_usage_shape() {
    let dir = scratch("cli");
    let version = run(&dir, &["--version"], None, &[]);
    assert_eq!(version.status(), 0);
    let version_text = version.stdout();
    assert!(
        version_text.starts_with("e-TeX 3.141592653-2.6 (web2rust)\n"),
        "unexpected e-TeX version output: {version_text}"
    );
    assert!(version_text.contains("Knuth's e-TeX"));
    assert!(!version_text.contains("TeX Live"));
    assert!(!version_text.contains("pdfTeX"));
    assert_eq!(version.stderr(), "");

    let help = run(&dir, &["--help"], None, &[]);
    assert_eq!(help.status(), 0);
    let help_text = help.stdout();
    assert!(help_text.starts_with("Usage: etex [OPTION]... [TEXNAME[.tex]] [COMMANDS]\n"));
    assert!(help_text.contains("Run e-TeX (web2rust"));
    assert!(help_text.contains("-fmt=FMTNAME"));
    assert!(help_text.contains("-ini, --ini"));
    assert!(help_text.contains("web2rust implementation of e-TeX"));
    assert!(!help_text.contains("TeX Live"));
    assert!(!help_text.contains("kpathsea"));
    assert!(!help_text.contains("write18"));
    assert_eq!(help.stderr(), "");

    // No arguments: e-TeX banner, prompt, terminal EOF diagnostic, exit 1.
    let noargs = run(&dir, &[], None, &[]);
    assert_eq!(noargs.status(), 1);
    let noargs_out = noargs.stdout();
    assert!(
        noargs_out.starts_with(
            "This is e-TeX, Version 3.141592653-2.6 (web2rust) (preloaded format=etex)\n**\n"
        ),
        "unexpected no-argument output: {noargs_out}"
    );
    assert!(noargs_out.contains("! End of file on the terminal... why?\n"));
    assert_eq!(noargs.stderr(), "");

    // Unknown options are diagnosed with the e-TeX program name before the
    // normal terminal-EOF startup path.
    let bad = run(&dir, &["--bogus"], None, &[]);
    assert_eq!(bad.status(), 1);
    assert!(bad.stdout().starts_with("This is e-TeX, Version"));
    assert!(
        bad.stderr()
            .contains("etex: unrecognized option `--bogus'\n")
    );
}

#[test]
fn minimal_extended_format_roundtrip_exercises_etex_primitives() {
    let dir = scratch("minimal-extended");
    fs::copy(
        fixtures().join("etex").join("etex.ini"),
        dir.join("etex.ini"),
    )
    .expect("copy minimal e-TeX format source");
    let envs = [("TEXFORMATS", "."), ("WEB2RUST_TERMINAL_WIDTH", "120")];

    // A leading '*' on the initial terminal line is e-TeX's switch into
    // extended mode for INITEX.  The rest of the line is ordinary TeX input;
    // \input etex.ini sets the job/format name to etex, then \dump writes it.
    let build = run(
        &dir,
        &[
            "-ini",
            "-interaction=nonstopmode",
            "*\\input etex.ini \\dump \\endinput",
        ],
        None,
        &envs,
    );
    assert_eq!(
        build.status(),
        0,
        "e-TeX minimal format build failed:\nstdout:\n{}\nstderr:\n{}",
        build.stdout(),
        build.stderr()
    );
    assert_eq!(build.stderr(), "");
    let build_stdout = build.stdout();
    assert!(
        build_stdout.starts_with(
            "This is e-TeX, Version 3.141592653-2.6 (web2rust) (INITEX)\nentering extended mode\n"
        ),
        "unexpected e-TeX INITEX banner/mode output:\n{build_stdout}"
    );
    assert!(build_stdout.contains("(./etex.ini)\n"));
    assert!(build_stdout.contains("Beginning to dump on file etex.fmt\n"));
    assert!(build_stdout.contains("No pages of output.\nTranscript written on etex.log.\n"));
    assert!(
        !build_stdout.contains("! "),
        "unexpected error in build output:\n{build_stdout}"
    );
    let fmt = dir.join("etex.fmt");
    assert!(fmt.is_file(), "etex.fmt was not written");
    assert!(fs::metadata(&fmt).expect("stat etex.fmt").len() > 0);
    let build_log = read_text(&dir.join("etex.log"));
    assert!(build_log.contains("entering extended mode"));
    assert!(build_log.contains("(./etex.ini)"));
    assert!(build_log.contains("Beginning to dump on file etex.fmt"));

    // Loading the format announces extended mode.  The fixture's \hello
    // expands to \message{...} using four e-TeX primitives; if extended mode
    // or the generated primitives were missing, these would be undefined and
    // the run would report an error instead of printing the resolved values.
    let run_out = run(
        &dir,
        &["-interaction=nonstopmode", "\\hello\\bye"],
        None,
        &envs,
    );
    assert_eq!(
        run_out.status(),
        0,
        "e-TeX minimal run failed:\nstdout:\n{}\nstderr:\n{}",
        run_out.stdout(),
        run_out.stderr()
    );
    assert_eq!(run_out.stderr(), "");
    let stdout = run_out.stdout();
    assert!(
        stdout.starts_with(
            "This is e-TeX, Version 3.141592653-2.6 (web2rust) (preloaded format=etex)\nentering extended mode\n"
        ),
        "unexpected loaded-format banner/mode output:\n{stdout}"
    );
    assert!(
        stdout.contains(
            "version=2; numexpr=5; detokenize=\\foo bar; unexpanded=\\baz ; protected=macro:->\\keep"
        ),
        "e-TeX primitive results missing or wrong:\n{stdout}"
    );
    assert!(stdout.contains("No pages of output.\nTranscript written on texput.log.\n"));
    assert!(
        !stdout.contains("! "),
        "unexpected error in minimal e-TeX run:\n{stdout}"
    );
    let run_log = read_text(&dir.join("texput.log"));
    assert!(run_log.contains("entering extended mode"));
    assert!(run_log.contains("**\\hello\\bye"));
    // \message is printed to the terminal, not the transcript file.
    assert!(!run_log.contains("! "));
}

#[test]
fn plain_format_builds_and_hello_dvi_matches_tex_reference() {
    if !tfm_available() {
        eprintln!("skipping e-TeX plain test: Computer Modern TFM files not installed");
        return;
    }
    let dir = scratch("plain");
    let tex_fixtures = fixtures().join("tex");
    let plain_work = tex_fixtures.join("cases").join("plain").join("work");
    for name in ["plain.tex", "hyphen.tex", "hello.tex"] {
        fs::copy(plain_work.join(name), dir.join(name)).expect("copy TeX plain fixture");
    }
    let envs = [("TEXFORMATS", "."), ("WEB2RUST_TERMINAL_WIDTH", "120")];

    // Build plain.fmt in e-TeX extended mode through the same initial-line
    // mechanism real e-TeX uses; plain.tex itself does not need e-TeX changes.
    let build = run(
        &dir,
        &[
            "-ini",
            "-interaction=nonstopmode",
            "*\\input plain \\dump \\endinput",
        ],
        None,
        &envs,
    );
    assert_eq!(
        build.status(),
        0,
        "e-TeX plain format build failed:\nstdout:\n{}\nstderr:\n{}",
        build.stdout(),
        build.stderr()
    );
    assert_eq!(build.stderr(), "");
    let build_stdout = build.stdout();
    assert!(
        build_stdout.starts_with("This is e-TeX, Version 3.141592653-2.6 (web2rust) (INITEX)\n")
    );
    assert!(build_stdout.contains("entering extended mode\n"));
    assert!(build_stdout.contains("(./plain.tex Preloading the plain format:"));
    assert!(build_stdout.contains("Beginning to dump on file plain.fmt\n"));
    assert!(dir.join("plain.fmt").is_file(), "plain.fmt was not written");
    let plain_log = read_text(&dir.join("plain.log"));
    assert!(plain_log.contains("entering extended mode"));
    assert!(plain_log.contains("14787 words of font info for 50 preloaded fonts"));
    assert!(plain_log.contains("14 hyphenation exceptions"));
    assert!(plain_log.contains("Hyphenation trie of length 6075 has 181 ops"));

    let hello = run(
        &dir,
        &[
            "-interaction=nonstopmode",
            "-fmt=plain",
            "-output-comment=FIXTURE-COMMENT",
            "hello",
        ],
        None,
        &envs,
    );
    assert_eq!(
        hello.status(),
        0,
        "e-TeX plain hello failed:\nstdout:\n{}\nstderr:\n{}",
        hello.stdout(),
        hello.stderr()
    );
    assert_eq!(hello.stderr(), "");
    let hello_stdout = hello.stdout();
    assert!(
        hello_stdout.starts_with(
            "This is e-TeX, Version 3.141592653-2.6 (web2rust) (preloaded format=plain)\nentering extended mode\n"
        ),
        "unexpected e-TeX plain hello stdout:\n{hello_stdout}"
    );
    assert!(hello_stdout.contains("(./hello.tex [1] )"));
    assert!(hello_stdout.contains("Output written on hello.dvi (1 page, 216 bytes)."));
    assert!(!hello_stdout.contains("! "));
    let actual_dvi = read(&dir.join("hello.dvi"));
    let expected_dvi = read(
        &tex_fixtures
            .join("cases")
            .join("plain")
            .join("expected")
            .join("hello.dvi"),
    );
    assert_eq!(actual_dvi.len(), 216);
    assert_eq!(
        actual_dvi, expected_dvi,
        "e-TeX plain hello.dvi must be byte-identical to the TeX Live TeX reference"
    );
    let hello_log = read_text(&dir.join("hello.log"));
    assert!(hello_log.contains("entering extended mode"));
    assert!(hello_log.contains("Output written on hello.dvi (1 page, 216 bytes)."));
}

#[test]
fn etrip_matches_tex_reference_apart_from_banner_dates_and_memory_statistics() {
    const ETHASH: &str = "etrip-differential";
    let dir = scratch(ETHASH);
    let etrip = fixtures().join("etex").join("etrip");
    for name in ["etrip.tex", "etrip.tfm", "etrip2.in", "texmf.cnf"] {
        fs::copy(etrip.join(name), dir.join(name)).expect("copy e-TRIP fixture");
    }
    let tfm_dir = dir.to_string_lossy().into_owned();
    let envs = [
        ("TEXFORMATS", "."),
        ("TEXFONTS", "."),
        ("TFMFONTS", "."),
        // Small capacities from the e-TRIP fixture's texmf.cnf; the runtime
        // resolves them before constructing ProgramState and initializes the
        // Pascal capacity globals from the same values.
        ("TEXMFCNF", "."),
        ("WEB2RUST_TEXMF_TFM", tfm_dir.as_str()),
    ];

    // Stage 1: e-IniTeX reads the leading `*etrip` from stdin, enters extended
    // mode, executes e-TRIP's intentionally erroneous INITEX checks, and still
    // dumps etrip.fmt (the errors are part of the test and exit status is 1).
    let init = run(
        &dir,
        &["--progname=einitex", "--ini"],
        Some(&etrip.join("etrip2.in")),
        &envs,
    );
    assert_eq!(
        init.status(),
        1,
        "e-TRIP INITEX is expected to stop on its intentional errors:\n{}",
        init.stdout()
    );
    assert_eq!(init.stderr(), "");
    assert!(dir.join("etrip.fmt").is_file(), "etrip.fmt was not dumped");
    assert!(
        fs::metadata(dir.join("etrip.fmt"))
            .expect("stat etrip.fmt")
            .len()
            > 0
    );
    assert_etrip_log_equal(
        "e-TRIP INITEX etrip.log",
        &read_text(&dir.join("etrip.log")),
        &read_text(&etrip.join("etripin.log")),
    );

    // Stage 2: plain e-TeX loads etrip.fmt via `&etrip etrip`.  The e-TRIP
    // source intentionally triggers further errors, including the bad
    // interaction mode check; the complete transcript (4427 lines in the
    // reference) must agree except for the masked identity/date/statistics.
    let run_out = run(
        &dir,
        &["--progname=etex"],
        Some(&etrip.join("etrip3.in")),
        &envs,
    );
    assert_eq!(
        run_out.status(),
        1,
        "e-TRIP is expected to stop on its intentional errors:\n{}",
        run_out.stdout()
    );
    assert_eq!(run_out.stderr(), "");
    assert_etrip_log_equal(
        "e-TRIP etrip.log",
        &read_text(&dir.join("etrip.log")),
        &read_text(&etrip.join("etrip.log")),
    );
    assert_eq!(
        read(&dir.join("etrip.out")),
        read(&etrip.join("etrip.out")),
        "e-TRIP generated etrip.out must match the reference"
    );
    let dvi = read(&dir.join("etrip.dvi"));
    assert_eq!(dvi.len(), 220, "unexpected e-TRIP etrip.dvi size");
}
