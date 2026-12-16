//! Abstract syntax tree for the Tangle-generated Pascal subset.
//!
//! The tree deliberately preserves the surface shape of the generated
//! program.  Name resolution, constant evaluation, type checking, and
//! lowering happen in `web2rust-codegen`; keeping those decisions out of the
//! parser makes it possible to report semantic errors at useful spans and
//! keeps the accepted grammar small.

use crate::source::Span;

/// An identifier.  Pascal identifiers are case-insensitive; `name` is the
/// lowercased lookup key while `spelling` retains the source text for
/// diagnostics and readable AST dumps.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Ident {
    pub name: String,
    pub spelling: String,
    pub span: Span,
}

impl Ident {
    pub fn new(spelling: impl Into<String>, span: Span) -> Self {
        let spelling = spelling.into();
        let name = spelling.to_ascii_lowercase();
        Self {
            name,
            spelling,
            span,
        }
    }
}

impl std::fmt::Display for Ident {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.spelling)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Label {
    pub value: u32,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Program {
    pub name: Ident,
    /// Names in the `program Name(a, b);` header.  They are file parameters
    /// in Wirth Pascal; `input` and `output` are the standard ones.
    pub file_params: Vec<Ident>,
    pub block: Block,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Block {
    pub labels: Vec<Label>,
    pub const_decls: Vec<ConstDecl>,
    pub type_decls: Vec<TypeDecl>,
    pub var_decls: Vec<VarDecl>,
    pub routines: Vec<RoutineDecl>,
    /// The statements between the main `begin` and `end`.  The compound
    /// statement itself is represented by this vector, not by a wrapper.
    pub body: Vec<Stmt>,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ConstDecl {
    pub name: Ident,
    /// Tangle's generated constant expressions are integers and simple
    /// arithmetic; the semantic layer evaluates them.
    pub value: Expr,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq)]
pub struct TypeDecl {
    pub name: Ident,
    pub ty: TypeSpec,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq)]
pub struct VarDecl {
    pub names: Vec<Ident>,
    pub ty: TypeSpec,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq)]
pub struct FieldDecl {
    pub names: Vec<Ident>,
    pub ty: TypeSpec,
    pub span: Span,
}

/// One alternative of a Pascal record's variant part.
#[derive(Debug, Clone, PartialEq)]
pub struct VariantArm {
    pub labels: Vec<CaseLabel>,
    pub fields: Vec<FieldDecl>,
    pub span: Span,
}

/// The `case [tag:] tag_type of ...` tail of a Pascal variant record.
/// The variant fields overlay each other; fixed fields precede them.
#[derive(Debug, Clone, PartialEq)]
pub struct VariantPart {
    pub tag_name: Option<Ident>,
    pub tag_type: Ident,
    pub arms: Vec<VariantArm>,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq)]
pub struct TypeSpec {
    /// Whether `packed` preceded `array`/`file`/`record`.  Packing is
    /// semantically irrelevant for the current Rust layout, but it is part
    /// of the source and useful for diagnostics.
    pub packed: bool,
    pub kind: TypeKind,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq)]
pub enum TypeKind {
    Named(Ident),
    Subrange {
        low: Expr,
        high: Expr,
    },
    Array {
        index: Box<TypeSpec>,
        element: Box<TypeSpec>,
    },
    File(Box<TypeSpec>),
    Record(Vec<FieldDecl>),
    /// A record with fixed fields followed by a `case` variant part.
    /// Used by TeX's `two_halves` and `memory_word`.
    VariantRecord {
        fixed: Vec<FieldDecl>,
        variant: VariantPart,
    },
}

/// One formal parameter, after expanding `a, b: T` groups into individual
/// names.  `by_ref` is Pascal's `var` parameter mode.
#[derive(Debug, Clone, PartialEq)]
pub struct Param {
    pub name: Ident,
    pub by_ref: bool,
    pub ty: TypeSpec,
    pub span: Span,
}

/// A procedure or function declaration.
#[derive(Debug, Clone, PartialEq)]
pub struct RoutineDecl {
    pub name: Ident,
    pub params: Vec<Param>,
    /// Present for functions; `None` for procedures.
    pub return_type: Option<TypeSpec>,
    pub block: Block,
    /// A `forward;` declaration introduces the signature; the body follows
    /// in a later declaration of the same name.
    pub is_forward: bool,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Stmt {
    pub kind: StmtKind,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq)]
pub enum StmtKind {
    /// An empty statement, including the body of a label immediately before
    /// `end` (Tangle emits `9999:end.`).
    Empty,
    Compound(Vec<Stmt>),
    Assign {
        target: Expr,
        value: Expr,
    },
    /// A procedure call, including built-ins such as `write`, `read`,
    /// `reset`, and `fail`.
    Call(Call),
    If {
        condition: Expr,
        then_branch: Box<Stmt>,
        else_branch: Option<Box<Stmt>>,
    },
    For {
        variable: Ident,
        start: Expr,
        end: Expr,
        downto: bool,
        body: Box<Stmt>,
    },
    While {
        condition: Expr,
        body: Box<Stmt>,
    },
    Repeat {
        body: Vec<Stmt>,
        condition: Expr,
    },
    Case {
        selector: Expr,
        arms: Vec<CaseArm>,
        /// Tangle emits `others:` for the default arm.  It is kept separate
        /// so the semantic layer can check for duplicates and evaluate the
        /// selector exactly once.
        otherwise: Option<Box<Stmt>>,
    },
    Goto(Label),
    Labeled {
        label: Label,
        statement: Box<Stmt>,
    },
}

#[derive(Debug, Clone, PartialEq)]
pub struct CaseArm {
    pub labels: Vec<CaseLabel>,
    pub body: Stmt,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq)]
pub enum CaseLabel {
    Value(Expr),
    Range { low: Expr, high: Expr },
}

#[derive(Debug, Clone, PartialEq)]
pub struct Call {
    pub name: Ident,
    /// Arguments as written.  `write`/`writeln` may attach `:width` and
    /// `:precision` to an argument; the semantic layer decides whether that
    /// is legal for the callee.
    pub args: Vec<CallArg>,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq)]
pub struct CallArg {
    pub value: Expr,
    pub width: Option<Expr>,
    pub precision: Option<Expr>,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Expr {
    pub kind: ExprKind,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq)]
pub enum ExprKind {
    Integer(i64),
    Real(f64),
    Char(u8),
    String(Vec<u8>),
    Boolean(bool),
    Designator(Designator),
    Call {
        name: Ident,
        args: Vec<CallArg>,
    },
    Unary {
        op: UnaryOp,
        operand: Box<Expr>,
    },
    Binary {
        op: BinaryOp,
        left: Box<Expr>,
        right: Box<Expr>,
    },
}

#[derive(Debug, Clone, PartialEq)]
pub struct Designator {
    pub name: Ident,
    pub selectors: Vec<Selector>,
    pub span: Span,
}

/// A postfix selector applied to a designator.  Tangle uses array indexing,
/// record-field selection (`curstate.replfield`), and the Pascal file buffer
/// dereference (`f^`).
#[derive(Debug, Clone, PartialEq)]
pub enum Selector {
    Index(Expr),
    Field(Ident),
    /// `f^`: the current file buffer character.
    Deref,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UnaryOp {
    Plus,
    Minus,
    Not,
}

impl UnaryOp {
    pub fn as_str(self) -> &'static str {
        match self {
            UnaryOp::Plus => "+",
            UnaryOp::Minus => "-",
            UnaryOp::Not => "not",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BinaryOp {
    Add,
    Sub,
    Mul,
    RealDiv,
    Div,
    Mod,
    And,
    Or,
    Equal,
    NotEqual,
    Less,
    LessEqual,
    Greater,
    GreaterEqual,
}

impl BinaryOp {
    pub fn as_str(self) -> &'static str {
        match self {
            BinaryOp::Add => "+",
            BinaryOp::Sub => "-",
            BinaryOp::Mul => "*",
            BinaryOp::RealDiv => "/",
            BinaryOp::Div => "div",
            BinaryOp::Mod => "mod",
            BinaryOp::And => "and",
            BinaryOp::Or => "or",
            BinaryOp::Equal => "=",
            BinaryOp::NotEqual => "<>",
            BinaryOp::Less => "<",
            BinaryOp::LessEqual => "<=",
            BinaryOp::Greater => ">",
            BinaryOp::GreaterEqual => ">=",
        }
    }
}
