//! Differential tests for the Rust TANGLE against the TeX Live 2026
//! reference captures in `tests/fixtures/tangle/`.
//!
//! Every `fixture` and `real` row of the manifest is replayed in a fresh
//! scratch directory: produced files, exit status, stderr and stdout are
//! compared byte-for-byte.  The only tolerated stdout difference is the
//! first banner line: our program identifies itself as `(web2rust)`, while
//! TeX Live prints its build suffix.  Help/version text is covered by
//! separate semantic checks because those strings are reference-build
//! specific (as they were for POOLtype).

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicU32, Ordering};

fn workspace_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn fixture_root() -> PathBuf {
    workspace_root().join("tests/fixtures/tangle")
}

fn binary() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_tangle"))
}

static SCRATCH_COUNTER: AtomicU32 = AtomicU32::new(0);

struct Scratch {
    path: PathBuf,
}

impl Scratch {
    fn new(label: &str) -> Self {
        let n = SCRATCH_COUNTER.fetch_add(1, Ordering::Relaxed);
        let path = std::env::temp_dir().join(format!(
            "web2rust-tangle-test-{}-{}-{}",
            std::process::id(),
            n,
            label
        ));
        let _ = fs::remove_dir_all(&path);
        fs::create_dir_all(&path).unwrap();
        Self { path }
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.path);
    }
}

// ----------------------------------------------------------------------
// Small JSON reader for the manifest's argv/outputs/inputs columns.
// ----------------------------------------------------------------------

#[allow(dead_code)]
#[derive(Debug, Clone)]
enum Json {
    Null,
    Bool(bool),
    Number(f64),
    Str(String),
    Array(Vec<Json>),
    Object(Vec<(String, Json)>),
}

impl Json {
    fn as_str(&self) -> &str {
        match self {
            Json::Str(value) => value,
            other => panic!("expected JSON string, got {other:?}"),
        }
    }

    fn as_array(&self) -> &[Json] {
        match self {
            Json::Array(values) => values,
            other => panic!("expected JSON array, got {other:?}"),
        }
    }

    fn as_object(&self) -> &[(String, Json)] {
        match self {
            Json::Object(entries) => entries,
            other => panic!("expected JSON object, got {other:?}"),
        }
    }
}

struct JsonReader<'a> {
    bytes: &'a [u8],
    pos: usize,
}

impl<'a> JsonReader<'a> {
    fn new(text: &'a str) -> Self {
        Self {
            bytes: text.as_bytes(),
            pos: 0,
        }
    }

    fn parse(mut self) -> Json {
        self.skip_ws();
        let value = self.value();
        self.skip_ws();
        assert_eq!(self.pos, self.bytes.len(), "trailing JSON data");
        value
    }

    fn skip_ws(&mut self) {
        while self.pos < self.bytes.len() && self.bytes[self.pos].is_ascii_whitespace() {
            self.pos += 1;
        }
    }

    fn peek(&self) -> u8 {
        *self.bytes.get(self.pos).unwrap_or(&0)
    }

    fn bump(&mut self) -> u8 {
        let byte = self.peek();
        self.pos += 1;
        byte
    }

    fn value(&mut self) -> Json {
        self.skip_ws();
        match self.peek() {
            b'"' => Json::Str(self.string()),
            b'[' => {
                self.bump();
                let mut values = Vec::new();
                self.skip_ws();
                if self.peek() != b']' {
                    loop {
                        values.push(self.value());
                        self.skip_ws();
                        match self.bump() {
                            b',' => continue,
                            b']' => break,
                            other => panic!("bad JSON array separator {other:?}"),
                        }
                    }
                } else {
                    self.bump();
                }
                Json::Array(values)
            }
            b'{' => {
                self.bump();
                let mut entries = Vec::new();
                self.skip_ws();
                if self.peek() != b'}' {
                    loop {
                        self.skip_ws();
                        let key = self.string();
                        self.skip_ws();
                        assert_eq!(self.bump(), b':');
                        let value = self.value();
                        entries.push((key, value));
                        self.skip_ws();
                        match self.bump() {
                            b',' => continue,
                            b'}' => break,
                            other => panic!("bad JSON object separator {other:?}"),
                        }
                    }
                } else {
                    self.bump();
                }
                Json::Object(entries)
            }
            b't' => {
                self.pos += 4;
                Json::Bool(true)
            }
            b'f' => {
                self.pos += 5;
                Json::Bool(false)
            }
            b'n' => {
                self.pos += 4;
                Json::Null
            }
            _ => {
                let start = self.pos;
                while self.pos < self.bytes.len()
                    && matches!(self.peek(), b'-' | b'+' | b'.' | b'e' | b'E' | b'0'..=b'9')
                {
                    self.pos += 1;
                }
                let text = std::str::from_utf8(&self.bytes[start..self.pos]).unwrap();
                Json::Number(text.parse().unwrap())
            }
        }
    }

    fn string(&mut self) -> String {
        assert_eq!(self.bump(), b'"');
        let mut out = String::new();
        loop {
            let byte = self.bump();
            match byte {
                b'"' => return out,
                b'\\' => match self.bump() {
                    b'"' => out.push('"'),
                    b'\\' => out.push('\\'),
                    b'/' => out.push('/'),
                    b'b' => out.push('\u{8}'),
                    b'f' => out.push('\u{c}'),
                    b'n' => out.push('\n'),
                    b'r' => out.push('\r'),
                    b't' => out.push('\t'),
                    b'u' => {
                        let mut code = 0u32;
                        for _ in 0..4 {
                            code =
                                code * 16 + (self.bump() as char).to_digit(16).expect("hex digit");
                        }
                        out.push(char::from_u32(code).expect("unicode scalar"));
                    }
                    other => panic!("bad JSON escape {other:?}"),
                },
                other => out.push(other as char),
            }
        }
    }
}

fn parse_json(text: &str) -> Json {
    JsonReader::new(text).parse()
}

// ----------------------------------------------------------------------
// Filesystem helpers
// ----------------------------------------------------------------------

fn copy_file(source: &Path, target: &Path) {
    if let Some(parent) = target.parent() {
        fs::create_dir_all(parent).unwrap();
    }
    fs::copy(source, target).unwrap_or_else(|error| {
        panic!("copy {} -> {}: {error}", source.display(), target.display())
    });
}

fn copy_tree(source: &Path, target: &Path) {
    fs::create_dir_all(target).unwrap();
    for entry in fs::read_dir(source).unwrap() {
        let entry = entry.unwrap();
        let path = entry.path();
        if path.is_dir() {
            copy_tree(&path, &target.join(entry.file_name()));
        } else {
            copy_file(&path, &target.join(entry.file_name()));
        }
    }
}

fn snapshot(root: &Path) -> BTreeMap<String, Vec<u8>> {
    fn walk(root: &Path, dir: &Path, out: &mut BTreeMap<String, Vec<u8>>) {
        for entry in fs::read_dir(dir).unwrap() {
            let entry = entry.unwrap();
            let path = entry.path();
            if path.is_dir() {
                walk(root, &path, out);
            } else {
                let relative = path
                    .strip_prefix(root)
                    .unwrap()
                    .to_string_lossy()
                    .replace('\\', "/");
                out.insert(relative, fs::read(&path).unwrap());
            }
        }
    }
    let mut out = BTreeMap::new();
    walk(root, root, &mut out);
    out
}

/// Normalize streams for comparison across Windows/Linux line-ending
/// conventions and replace the self-identifying banner line.
fn normalize_stream(bytes: &[u8]) -> Vec<u8> {
    let mut text = String::from_utf8_lossy(bytes).replace("\r\n", "\n");
    if text.starts_with("This is TANGLE, Version 4.6") {
        if let Some(newline) = text.find('\n') {
            text.replace_range(..newline, "This is TANGLE, Version 4.6 <banner-suffix>");
        } else {
            text = "This is TANGLE, Version 4.6 <banner-suffix>".to_owned();
        }
    }
    text.into_bytes()
}

fn first_difference(actual: &[u8], expected: &[u8]) -> String {
    let common = actual.len().min(expected.len());
    for index in 0..common {
        if actual[index] != expected[index] {
            let start = index.saturating_sub(48);
            return format!(
                "first difference at byte {index}:\n actual:   {:?}\n expected: {:?}",
                String::from_utf8_lossy(&actual[start..(index + 80).min(actual.len())]),
                String::from_utf8_lossy(&expected[start..(index + 80).min(expected.len())])
            );
        }
    }
    format!(
        "different lengths: actual {}, expected {}",
        actual.len(),
        expected.len()
    )
}

struct ManifestRow {
    id: String,
    kind: String,
    cwd: String,
    argv: Vec<String>,
    inputs: Vec<String>,
    outputs: Vec<(String, String)>,
    stdout: String,
    stderr: String,
    exit: String,
}

fn read_manifest() -> Vec<ManifestRow> {
    let text = fs::read_to_string(fixture_root().join("manifest.tsv")).unwrap();
    let mut rows = Vec::new();
    for (line_number, line) in text.lines().enumerate() {
        if line_number == 0 || line.trim().is_empty() {
            continue;
        }
        let columns: Vec<&str> = line.split('\t').collect();
        assert!(
            columns.len() >= 11,
            "manifest line {} has {} columns",
            line_number + 1,
            columns.len()
        );
        let argv = parse_json(columns[4])
            .as_array()
            .iter()
            .map(|value| value.as_str().to_owned())
            .collect();
        let inputs = parse_json(columns[5])
            .as_array()
            .iter()
            .map(|value| value.as_str().to_owned())
            .collect();
        let outputs = parse_json(columns[6])
            .as_object()
            .iter()
            .map(|(target, expected)| (target.clone(), expected.as_str().to_owned()))
            .collect();
        rows.push(ManifestRow {
            id: columns[0].to_owned(),
            kind: columns[1].to_owned(),
            cwd: columns[3].to_owned(),
            argv,
            inputs,
            outputs,
            stdout: columns[7].to_owned(),
            stderr: columns[8].to_owned(),
            exit: columns[9].to_owned(),
        });
    }
    rows
}

fn run_reference_row(row: &ManifestRow) {
    let fixtures = fixture_root();
    let scratch = Scratch::new(&row.id);
    if row.kind == "fixture" {
        copy_tree(&fixtures.join(&row.cwd), &scratch.path);
    } else if row.kind == "real" {
        for input in &row.inputs {
            let source = workspace_root().join(input);
            let basename = source.file_name().unwrap().to_os_string();
            copy_file(&source, &scratch.path.join(basename));
        }
    } else {
        panic!("unexpected manifest kind {} in reference replay", row.kind);
    }
    let initial: BTreeMap<String, Vec<u8>> = snapshot(&scratch.path);

    let output = Command::new(binary())
        .args(&row.argv)
        .current_dir(&scratch.path)
        .output()
        .unwrap_or_else(|error| panic!("{}: failed to run tangle: {error}", row.id));

    let expected_exit: i32 = fs::read_to_string(fixtures.join(&row.exit))
        .unwrap()
        .trim()
        .parse()
        .unwrap();
    assert_eq!(
        output.status.code(),
        Some(expected_exit),
        "{}: exit status differs; stderr={:?}",
        row.id,
        String::from_utf8_lossy(&output.stderr)
    );

    let expected_stdout = fs::read(fixtures.join(&row.stdout)).unwrap();
    assert_eq!(
        normalize_stream(&output.stdout),
        normalize_stream(&expected_stdout),
        "{}: stdout mismatch: {}",
        row.id,
        first_difference(
            &normalize_stream(&output.stdout),
            &normalize_stream(&expected_stdout)
        )
    );

    let expected_stderr = fs::read(fixtures.join(&row.stderr)).unwrap();
    assert_eq!(
        normalize_stream(&output.stderr),
        normalize_stream(&expected_stderr),
        "{}: stderr mismatch",
        row.id
    );

    let final_state = snapshot(&scratch.path);
    for (target, expected_path) in &row.outputs {
        let expected = fs::read(fixtures.join(expected_path)).unwrap();
        let actual = final_state
            .get(target)
            .unwrap_or_else(|| panic!("{}: expected output `{target}` was not created", row.id));
        assert_eq!(
            actual,
            &expected,
            "{}: output `{target}` differs: {}",
            row.id,
            first_difference(actual, &expected)
        );
    }
    for (path, bytes) in &initial {
        if row.outputs.iter().any(|(target, _)| target == path) {
            continue;
        }
        assert_eq!(
            final_state.get(path),
            Some(bytes),
            "{}: input file `{path}` was modified unexpectedly",
            row.id
        );
    }
    let allowed: std::collections::BTreeSet<&str> = initial
        .keys()
        .map(String::as_str)
        .chain(row.outputs.iter().map(|(target, _)| target.as_str()))
        .collect();
    for path in final_state.keys() {
        assert!(
            allowed.contains(path.as_str()),
            "{}: unexpected file `{path}` was created",
            row.id
        );
    }
}

#[test]
fn all_fixture_and_real_goldens_match() {
    let rows = read_manifest();
    let mut checked = 0usize;
    for row in &rows {
        if row.kind == "fixture" || row.kind == "real" {
            run_reference_row(row);
            checked += 1;
        }
    }
    assert_eq!(checked, 38, "expected 35 fixture + 3 real manifest rows");
}

#[test]
fn self_hosts_checked_in_tangle_pascal() {
    let scratch = Scratch::new("self-host");
    let root = workspace_root();
    copy_file(
        &root.join("sources/tangle.web"),
        &scratch.path.join("tangle.web"),
    );
    copy_file(
        &root.join("changes/tangle.ch"),
        &scratch.path.join("tangle.ch"),
    );

    let output = Command::new(binary())
        .args(["tangle.web", "tangle.ch"])
        .current_dir(&scratch.path)
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "self-host run failed: stderr={}",
        String::from_utf8_lossy(&output.stderr)
    );
    let generated = fs::read(scratch.path.join("tangle.p")).unwrap();
    let checked_in = fs::read(root.join("build/tangle.p"))
        .expect("build/tangle.p should exist; run `pwsh -File scripts/regenerate-tangle.ps1`");
    assert_eq!(
        generated, checked_in,
        "Rust TANGLE no longer reproduces build/tangle.p from tangle.web + changes/tangle.ch"
    );
    assert!(
        !scratch.path.join("tangle.pool").exists(),
        "self-hosted Tangle should not produce a pool file"
    );
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(
        stdout.starts_with("This is TANGLE, Version 4.6 (web2rust)\r\n")
            || stdout.starts_with("This is TANGLE, Version 4.6 (web2rust)\n"),
        "unexpected banner: {:?}",
        &stdout[..stdout.len().min(80)]
    );
}

#[test]
fn cli_usage_errors_and_help_version_are_sensible() {
    let scratch = Scratch::new("cli");
    let run = |args: &[&str]| {
        Command::new(binary())
            .args(args)
            .current_dir(&scratch.path)
            .output()
            .unwrap()
    };

    let output = run(&[]);
    assert_eq!(output.status.code(), Some(1));
    assert!(output.stdout.is_empty());
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        stderr.contains("Need one to three file arguments."),
        "{stderr}"
    );

    let output = run(&["-u"]);
    assert_eq!(output.status.code(), Some(1));
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stderr.contains("option `-u' is ambiguous"), "{stderr}");

    let output = run(&["-length"]);
    assert_eq!(output.status.code(), Some(1));
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stderr.contains("requires an argument"), "{stderr}");

    for args in [vec!["--help"], vec!["-h"], vec!["--version"], vec!["-v"]] {
        let output = run(&args);
        assert!(output.status.success(), "{args:?} should succeed");
        assert!(output.stderr.is_empty());
        let stdout = String::from_utf8_lossy(&output.stdout);
        assert!(!stdout.is_empty());
    }

    // Missing web file: still create/truncate the Pascal output, print the
    // reference-shaped fatal diagnostic to stderr, no stdout.
    let output = run(&["missing.web"]);
    assert_eq!(output.status.code(), Some(1));
    assert!(output.stdout.is_empty());
    assert!(scratch.path.join("missing.p").exists());
    assert_eq!(
        fs::metadata(scratch.path.join("missing.p")).unwrap().len(),
        0
    );
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        stderr.contains("fatal: web file `missing.web' not found."),
        "{stderr}"
    );
}

#[test]
fn raw_tex_web_matches_when_available() {
    // Optional heavy regression: raw tex.web is not checked into the fixture
    // tree (1 MB), but when it is present next to the workspace (or supplied
    // through WEB2RUST_TEX_WEB), run against the known reference outputs.
    let tex_web = std::env::var_os("WEB2RUST_TEX_WEB")
        .map(PathBuf::from)
        .unwrap_or_else(|| std::env::temp_dir().join("tex-research/tex.web"));
    if !tex_web.is_file() {
        eprintln!("skipping raw tex.web test: {} is absent", tex_web.display());
        return;
    }
    let scratch = Scratch::new("tex-web");
    copy_file(&tex_web, &scratch.path.join("tex.web"));
    let output = Command::new(binary())
        .args(["tex.web"])
        .current_dir(&scratch.path)
        .output()
        .unwrap();
    assert!(output.status.success());
    let p = fs::read(scratch.path.join("tex.p")).unwrap();
    let pool = fs::read(scratch.path.join("tex.pool")).unwrap();
    assert_eq!(p.len(), 356_839);
    assert_eq!(pool.len(), 25_916);
    // Compare against the expected outputs if a reference rollout is present
    // in the temporary research tree.
    let reference_dir = std::env::temp_dir().join("web2rust-reference-tex");
    let _ = reference_dir;
    // Hashes of the TeX Live 2026 reference run (see notes/tangle-reference.md).
    assert_eq!(
        hex_sha256(&p),
        "179172acbfb56a06b0b078d6637aefc405d40b1767427f9c9d4d1d20054821f2"
    );
    assert_eq!(
        hex_sha256(&pool),
        "28a9b5fd6cc9543222b91a1e97b93cadfee64d8dc0f1288f9fdedde4e3a36d2d"
    );
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(stdout.contains("1045 strings written to string pool file."));
}

fn hex_sha256(bytes: &[u8]) -> String {
    // Small self-contained SHA-256 so the test has no external dependencies.
    const K: [u32; 64] = [
        0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4,
        0xab1c5ed5, 0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe,
        0x9bdc06a7, 0xc19bf174, 0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f,
        0x4a7484aa, 0x5cb0a9dc, 0x76f988da, 0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7,
        0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967, 0x27b70a85, 0x2e1b2138, 0x4d2c6dfc,
        0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85, 0xa2bfe8a1, 0xa81a664b,
        0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070, 0x19a4c116,
        0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3,
        0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7,
        0xc67178f2,
    ];
    let mut h: [u32; 8] = [
        0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c, 0x1f83d9ab,
        0x5be0cd19,
    ];
    let mut data = bytes.to_vec();
    let bit_len = (data.len() as u64) * 8;
    data.push(0x80);
    while data.len() % 64 != 56 {
        data.push(0);
    }
    data.extend_from_slice(&bit_len.to_be_bytes());
    for chunk in data.chunks(64) {
        let mut w = [0u32; 64];
        for (i, word) in chunk.chunks(4).enumerate() {
            w[i] = u32::from_be_bytes([word[0], word[1], word[2], word[3]]);
        }
        for i in 16..64 {
            let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
            let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
            w[i] = w[i - 16]
                .wrapping_add(s0)
                .wrapping_add(w[i - 7])
                .wrapping_add(s1);
        }
        let mut v = h;
        for i in 0..64 {
            let s1 = v[4].rotate_right(6) ^ v[4].rotate_right(11) ^ v[4].rotate_right(25);
            let ch = (v[4] & v[5]) ^ (!v[4] & v[6]);
            let t1 = v[7]
                .wrapping_add(s1)
                .wrapping_add(ch)
                .wrapping_add(K[i])
                .wrapping_add(w[i]);
            let s0 = v[0].rotate_right(2) ^ v[0].rotate_right(13) ^ v[0].rotate_right(22);
            let maj = (v[0] & v[1]) ^ (v[0] & v[2]) ^ (v[1] & v[2]);
            let t2 = s0.wrapping_add(maj);
            v[7] = v[6];
            v[6] = v[5];
            v[5] = v[4];
            v[4] = v[3].wrapping_add(t1);
            v[3] = v[2];
            v[2] = v[1];
            v[1] = v[0];
            v[0] = t1.wrapping_add(t2);
        }
        for i in 0..8 {
            h[i] = h[i].wrapping_add(v[i]);
        }
    }
    let mut out = String::new();
    for value in h {
        out.push_str(&format!("{value:08x}"));
    }
    out
}
