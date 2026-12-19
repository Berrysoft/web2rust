//! Runtime-configurable capacities for generated WEB/Pascal programs.
//!
//! TeX and e-TeX (like Web2C) can be built with larger pools, memory arrays,
//! font tables and stacks than the raw Knuth constants.  Generated programs
//! call `host.capacity("name", default)` while constructing their state and
//! when initializing the capacity globals used by the Pascal code.
//!
//! Resolution order (later entries win):
//!   1. `WEB2RUST_TEXMF_CNF`: path list of `texmf.cnf` files;
//!   2. `TEXMFCNF`: directory list; `texmf.cnf` in each directory;
//!   3. `WEB2RUST_CAP_<NAME>`: direct environment override (upper-case name,
//!      e.g. `WEB2RUST_CAP_MAIN_MEMORY=120000`).
//!
//! `texmf.cnf` may contain both unqualified keys (`main_memory = 3999`) and
//! program-qualified keys (`main_memory.tex = 3000`, `main_memory.initex =
//! 3000`, as in triptrap).  A qualified entry for the active program name
//! overrides the unqualified entry; direct environment overrides override
//! both.  Only integer assignments are collected; search paths and other
//! kpathsea settings are ignored.  The result is cached for the process.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

struct Config {
    /// Values read from texmf.cnf; keys may include a `.program` suffix.
    values: HashMap<String, i32>,
    /// Direct WEB2RUST_CAP_* environment overrides, without program suffix.
    overrides: HashMap<String, i32>,
}

static CAPACITIES: OnceLock<Config> = OnceLock::new();

/// Return the configured integer capacity `name`, or `default` when absent.
pub fn capacity(name: &str, default: i32) -> i32 {
    capacity_for(None, name, default)
}

/// Like [`capacity`], but prefers a `name.program` entry from texmf.cnf.
pub fn capacity_for(program: Option<&str>, name: &str, default: i32) -> i32 {
    let config = CAPACITIES.get_or_init(load_capacities);
    let name = name.to_ascii_lowercase();
    if let Some(value) = config.overrides.get(&name) {
        return *value;
    }
    if let Some(program) = program {
        let qualified = format!("{name}.{}", program.to_ascii_lowercase());
        if let Some(value) = config.values.get(&qualified) {
            return *value;
        }
    }
    config.values.get(&name).copied().unwrap_or(default)
}

fn load_capacities() -> Config {
    let mut values = HashMap::new();

    // `WEB2RUST_TEXMF_CNF` is an explicit list of config files.
    if let Some(paths) = std::env::var_os("WEB2RUST_TEXMF_CNF") {
        for path in std::env::split_paths(&paths) {
            load_cnf_file(&path, &mut values);
        }
    }

    // `TEXMFCNF` mirrors kpathsea's directory list; each directory may hold
    // a `texmf.cnf`.  This is enough for triptrap's small config files.
    if let Some(paths) = std::env::var_os("TEXMFCNF") {
        for dir in std::env::split_paths(&paths) {
            load_cnf_file(&dir.join("texmf.cnf"), &mut values);
        }
    }

    // Direct per-capacity overrides have the highest priority.
    let mut overrides = HashMap::new();
    for (key, value) in std::env::vars() {
        let Some(upper) = key.strip_prefix("WEB2RUST_CAP_") else {
            continue;
        };
        if let Ok(parsed) = value.trim().parse::<i32>() {
            overrides.insert(upper.to_ascii_lowercase(), parsed);
        }
    }
    Config { values, overrides }
}

fn load_cnf_file(path: &Path, values: &mut HashMap<String, i32>) {
    let Ok(text) = std::fs::read_to_string(path) else {
        return;
    };
    parse_cnf_text(&text, values);
}

fn parse_cnf_text(text: &str, values: &mut HashMap<String, i32>) {
    for line in text.lines() {
        let line = line.split('%').next().unwrap_or("").trim();
        if line.is_empty() {
            continue;
        }
        let Some((key, value)) = line.split_once('=') else {
            continue;
        };
        let key = key.trim();
        if key.is_empty()
            || !key
                .chars()
                .all(|ch| ch.is_ascii_alphanumeric() || ch == '_' || ch == '.')
        {
            continue;
        }
        let Some(first) = value.split_whitespace().next() else {
            continue;
        };
        if let Ok(parsed) = first.parse::<i32>() {
            values.insert(key.to_ascii_lowercase(), parsed);
        }
    }
}

/// Exposed for unit tests and callers that want a specific config file list.
pub fn load_from_paths(paths: &[PathBuf]) -> HashMap<String, i32> {
    let mut values = HashMap::new();
    for path in paths {
        load_cnf_file(path, &mut values);
    }
    values
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cnf_assignments_are_integer_only_and_comments_ignored() {
        let mut values = HashMap::new();
        parse_cnf_text(
            "% triptrap\nmain_memory = 3999\npool_size=34000 % trailing\n\
             main_memory.tex = 3000\nTEXINPUTS = .\nfoo = not-a-number\n\
             pool_size = 32000\n",
            &mut values,
        );
        assert_eq!(values.get("main_memory"), Some(&3999));
        assert_eq!(values.get("main_memory.tex"), Some(&3000));
        assert_eq!(values.get("pool_size"), Some(&32000));
        assert!(!values.contains_key("texinputs"));
        assert!(!values.contains_key("foo"));
    }
}
