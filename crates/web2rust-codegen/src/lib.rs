//! Rust code generation for Pascal programs produced by Knuth's Tangle.
//!
//! The pipeline is:
//!
//! 1. resolve constants, type names, subranges, globals, procedures/functions,
//!    and program file parameters ([`analysis`]);
//! 2. check and lower each expression/statement into ordinary safe Rust,
//!    emitting one Rust source file with the program body and a small runtime
//!    dependency ([`emitter`]).
//!
//! This crate has no knowledge of WEB syntax.  Tangle has already expanded
//! the `.web` source and applied its change file; the input here is Pascal.

mod analysis;
mod emitter;

use web2rust_pascal::{Diagnostic, Program};

/// Which command-line and file-binding convention the generated program
/// should use.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum TargetKind {
    /// A Wirth-style program with one positional file per input and the
    /// standard `output` file (used by POOLtype).
    #[default]
    Simple,
    /// TeX Live's `tangle` command line and file naming.
    Tangle,
    /// TeX Live's `weave` command line and file naming: WEB and change
    /// inputs, a single TeX output file named `*.tex`.
    Weave,
    /// Knuth's TeX: no file parameters; files are opened dynamically by the
    /// generated program through the runtime.
    Tex,
    /// e-TeX: Knuth's TeX plus the e-TeX WEB change file (extended mode).
    Etex,
    /// Knuth's DVItype: one positional `.dvi` input plus DVItype options and
    /// program files opened dynamically by name (TFM files).
    Dvitype,
    /// Knuth's BibTeX: one positional `.aux` base name, all files opened
    /// dynamically by name (aux/bib/bst, log, bbl, terminal).
    Bibtex,
}

/// Options that are properties of the target environment rather than of the
/// Pascal source.  They become constants in the generated program.
#[derive(Debug, Clone, Default)]
pub struct CodegenOptions {
    /// Name used in command-line help and diagnostics.  Defaults to the
    /// lowercased Pascal `program` name.
    pub program_name: Option<String>,
    /// Default extension for positional input files (for POOLtype, `pool`).
    /// Passed to the generated runtime `CliSpec`.
    pub input_extension: Option<String>,
    /// Target command-line convention.
    pub target: TargetKind,
    /// Replace Pascal array bounds checks with audited `get_unchecked`
    /// helpers in generated code.  Debug builds retain `debug_assert!` bounds
    /// checks; this option applies uniformly to every generated program and
    /// target, and defaults to off so ordinary builds keep checked indexing.
    pub unchecked_array_index: bool,
}

/// Compile a parsed Tangle-Pascal program to a single generated Rust source
/// file (the root of a binary crate).
///
/// Diagnostics carry byte spans into the `.p` source; call
/// [`Diagnostic::render`] with the source bytes for a human-readable error.
pub fn compile(program: &Program, options: &CodegenOptions) -> Result<String, Diagnostic> {
    let analysis = analysis::ProgramAnalysis::build(program, options)?;
    emitter::emit(&analysis)
}
