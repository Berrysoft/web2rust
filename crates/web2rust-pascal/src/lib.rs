//! The Pascal front end used by web2rust.
//!
//! `web2rust-pascal` contains the hand-written lexer, a small
//! recursive-descent parser, and the AST for the Pascal subset produced by
//! Knuth's Tangle.  It has no knowledge of WEB macros, files, or TeX: Tangle
//! has already performed WEB expansion, so compiling a `.web` program begins
//! with a `.p` file and the grammar defined here.

pub mod ast;
pub mod dump;
pub mod lexer;
pub mod parser;
pub mod source;

pub use ast::*;
pub use dump::dump_program;
pub use parser::{ParseError, parse, parse_str};
pub use source::{Diagnostic, SourceMap, Span};
