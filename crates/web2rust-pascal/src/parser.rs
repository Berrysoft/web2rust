//! Hand-written recursive-descent parser for the Tangle-generated Pascal
//! subset used by the first web2rust target.
//!
//! The parser intentionally accepts a small, explicit language:
//!
//! * a `program` header with file parameters, label/type/var sections and
//!   parameterless procedures;
//! * scalar types (`integer`, `char`, `boolean`), subranges, arrays,
//!   packed arrays, and files of characters, plus named type aliases;
//! * assignments, procedure calls, `begin`/`end`, `if`, `for`, `while`,
//!   `repeat`, labels and `goto`.
//!
//! Unsupported Pascal features (records, functions, parameters, sets, ...)
//! are rejected with a diagnostic instead of being silently misparsed.
//! The only non-standard statement syntax needed by our minimal
//! `pooltype.ch` is the `fail(...)` host call; calls are parsed uniformly
//! and validated by the semantic layer.

use crate::ast::*;
use crate::lexer::{Token, TokenKind, lex};
use crate::source::{Diagnostic, Span};

/// Kept as an alias for callers that want to name the error type.
pub type ParseError = Diagnostic;

/// Parse a complete Pascal source file.
pub fn parse(source: &[u8]) -> Result<Program, ParseError> {
    let tokens = lex(source)?;
    Parser { tokens, pos: 0 }.parse_program()
}

/// Convenience wrapper for tests and callers that already have a string.
pub fn parse_str(source: &str) -> Result<Program, ParseError> {
    parse(source.as_bytes())
}

struct Parser {
    tokens: Vec<Token>,
    pos: usize,
}

#[derive(Debug, Clone, Copy)]
enum Terminator {
    End,
    Until,
}

impl Terminator {
    fn matches(self, kind: &TokenKind) -> bool {
        matches!(
            (self, kind),
            (Terminator::End, TokenKind::End) | (Terminator::Until, TokenKind::Until)
        )
    }

    fn name(self) -> &'static str {
        match self {
            Terminator::End => "`end`",
            Terminator::Until => "`until`",
        }
    }
}

impl Parser {
    // ------------------------------------------------------------------
    // Token helpers
    // ------------------------------------------------------------------

    fn cur(&self) -> &Token {
        // The lexer always appends EOF, so this is safe for every parser
        // state reachable from the public entry point.
        &self.tokens[self.pos]
    }

    fn peek_kind(&self) -> &TokenKind {
        &self.cur().kind
    }

    fn peek_n(&self, offset: usize) -> Option<&Token> {
        self.tokens.get(self.pos + offset)
    }

    fn bump(&mut self) -> Token {
        let token = self.cur().clone();
        if !matches!(token.kind, TokenKind::Eof) {
            self.pos += 1;
        }
        token
    }

    fn at(&self, f: impl FnOnce(&TokenKind) -> bool) -> bool {
        f(self.peek_kind())
    }

    fn eat(&mut self, f: impl FnOnce(&TokenKind) -> bool) -> Option<Token> {
        if self.at(f) { Some(self.bump()) } else { None }
    }

    fn prev_end(&self) -> usize {
        if self.pos == 0 {
            self.cur().span.start
        } else {
            self.tokens[self.pos - 1].span.end
        }
    }

    fn span_from(&self, start: usize) -> Span {
        Span::new(start, self.prev_end().max(start))
    }

    fn expected(&self, what: &str) -> Diagnostic {
        Diagnostic::new(
            format!("expected {what}, found {}", self.peek_kind().describe()),
            self.cur().span,
        )
    }

    fn expect(
        &mut self,
        what: &str,
        f: impl FnOnce(&TokenKind) -> bool,
    ) -> Result<Token, Diagnostic> {
        if self.at(f) {
            Ok(self.bump())
        } else {
            Err(self.expected(what))
        }
    }

    fn expect_ident(&mut self, what: &str) -> Result<Ident, Diagnostic> {
        match self.peek_kind().clone() {
            TokenKind::Ident(text) => {
                let token = self.bump();
                Ok(Ident::new(text, token.span))
            }
            _ => Err(self.expected(what)),
        }
    }

    fn expect_semicolon(&mut self) -> Result<Token, Diagnostic> {
        self.expect("`;`", |k| matches!(k, TokenKind::Semicolon))
    }

    fn expect_integer(&mut self, what: &str) -> Result<(i64, Span), Diagnostic> {
        match self.peek_kind().clone() {
            TokenKind::Integer(value) => {
                let token = self.bump();
                Ok((value, token.span))
            }
            _ => Err(self.expected(what)),
        }
    }

    fn label_from_integer(&self, value: i64, span: Span) -> Result<Label, Diagnostic> {
        if !(0..=u32::MAX as i64).contains(&value) {
            return Err(Diagnostic::new(
                format!("label `{value}` is outside the supported range"),
                span,
            ));
        }
        Ok(Label {
            value: value as u32,
            span,
        })
    }

    fn expect_rparen(&mut self) -> Result<Token, Diagnostic> {
        self.expect("`)`", |k| matches!(k, TokenKind::RParen))
    }

    fn expect_rbracket(&mut self) -> Result<Token, Diagnostic> {
        self.expect("`]`", |k| matches!(k, TokenKind::RBracket))
    }

    fn expect_colon(&mut self) -> Result<Token, Diagnostic> {
        self.expect("`:`", |k| matches!(k, TokenKind::Colon))
    }

    fn expect_equal(&mut self) -> Result<Token, Diagnostic> {
        self.expect("`=`", |k| matches!(k, TokenKind::Equal))
    }

    fn expect_dotdot(&mut self) -> Result<Token, Diagnostic> {
        self.expect("`..`", |k| matches!(k, TokenKind::DotDot))
    }

    fn expect_of(&mut self) -> Result<Token, Diagnostic> {
        self.expect("`of`", |k| matches!(k, TokenKind::Of))
    }

    // ------------------------------------------------------------------
    // Program and declarations
    // ------------------------------------------------------------------

    fn parse_program(&mut self) -> Result<Program, Diagnostic> {
        let start = self.cur().span.start;
        self.expect("`program`", |k| matches!(k, TokenKind::Program))?;
        let name = self.expect_ident("a program name")?;

        let mut file_params = Vec::new();
        if self.eat(|k| matches!(k, TokenKind::LParen)).is_some() {
            if !self.at(|k| matches!(k, TokenKind::RParen)) {
                loop {
                    file_params.push(self.expect_ident("a file parameter name")?);
                    if self.eat(|k| matches!(k, TokenKind::Comma)).is_none() {
                        break;
                    }
                }
            }
            self.expect_rparen()?;
        }
        self.expect_semicolon()?;

        let block = self.parse_block()?;
        self.expect("`.` at the end of the program", |k| {
            matches!(k, TokenKind::Dot)
        })?;
        if !self.at(|k| matches!(k, TokenKind::Eof)) {
            return Err(self.expected("end of file"));
        }
        let span = self.span_from(start);
        Ok(Program {
            name,
            file_params,
            block,
            span,
        })
    }

    fn parse_block(&mut self) -> Result<Block, Diagnostic> {
        let start = self.cur().span.start;
        let mut labels = Vec::new();
        let mut const_decls = Vec::new();
        let mut type_decls = Vec::new();
        let mut var_decls = Vec::new();
        let mut routines = Vec::new();

        loop {
            match self.peek_kind() {
                TokenKind::LabelKw => {
                    labels.extend(self.parse_label_section()?);
                }
                TokenKind::Const => self.parse_const_section(&mut const_decls)?,
                TokenKind::Type => self.parse_type_section(&mut type_decls)?,
                TokenKind::Var => self.parse_var_section(&mut var_decls)?,
                TokenKind::Procedure | TokenKind::Function => {
                    routines.push(self.parse_routine()?);
                }
                TokenKind::Begin => break,
                _ => {
                    return Err(self.expected("a declaration section or `begin`"));
                }
            }
        }

        self.expect("`begin`", |k| matches!(k, TokenKind::Begin))?;
        let body = self.parse_stmt_list(Terminator::End)?;
        self.expect("`end`", |k| matches!(k, TokenKind::End))?;
        let span = self.span_from(start);
        Ok(Block {
            labels,
            const_decls,
            type_decls,
            var_decls,
            routines,
            body,
            span,
        })
    }

    fn parse_const_section(&mut self, out: &mut Vec<ConstDecl>) -> Result<(), Diagnostic> {
        self.expect("`const`", |k| matches!(k, TokenKind::Const))?;
        let before = out.len();
        while self.at(|k| matches!(k, TokenKind::Ident(_))) {
            let start = self.cur().span.start;
            let name = self.expect_ident("a constant name")?;
            self.expect_equal()?;
            let value = self.parse_expression()?;
            self.expect_semicolon()?;
            out.push(ConstDecl {
                name,
                value,
                span: self.span_from(start),
            });
        }
        if out.len() == before {
            return Err(self.expected("a constant declaration"));
        }
        Ok(())
    }

    fn parse_label_section(&mut self) -> Result<Vec<Label>, Diagnostic> {
        self.expect("`label`", |k| matches!(k, TokenKind::LabelKw))?;
        let mut labels = Vec::new();
        loop {
            let (value, span) = self.expect_integer("a numeric label")?;
            labels.push(self.label_from_integer(value, span)?);
            if self.eat(|k| matches!(k, TokenKind::Comma)).is_none() {
                break;
            }
        }
        self.expect_semicolon()?;
        Ok(labels)
    }

    fn parse_type_section(&mut self, out: &mut Vec<TypeDecl>) -> Result<(), Diagnostic> {
        self.expect("`type`", |k| matches!(k, TokenKind::Type))?;
        // A type declaration starts with an identifier.  The type section
        // ends at the next section keyword (`var`, `procedure`, `begin`, ...).
        while self.at(|k| matches!(k, TokenKind::Ident(_))) {
            let start = self.cur().span.start;
            let name = self.expect_ident("a type name")?;
            self.expect_equal()?;
            let ty = self.parse_type_spec()?;
            self.expect_semicolon()?;
            out.push(TypeDecl {
                name,
                ty,
                span: self.span_from(start),
            });
        }
        if out.is_empty() {
            return Err(self.expected("a type declaration"));
        }
        Ok(())
    }

    fn parse_var_section(&mut self, out: &mut Vec<VarDecl>) -> Result<(), Diagnostic> {
        self.expect("`var`", |k| matches!(k, TokenKind::Var))?;
        let before = out.len();
        while self.at(|k| matches!(k, TokenKind::Ident(_))) {
            let start = self.cur().span.start;
            let mut names = vec![self.expect_ident("a variable name")?];
            while self.eat(|k| matches!(k, TokenKind::Comma)).is_some() {
                names.push(self.expect_ident("a variable name")?);
            }
            self.expect_colon()?;
            let ty = self.parse_type_spec()?;
            self.expect_semicolon()?;
            out.push(VarDecl {
                names,
                ty,
                span: self.span_from(start),
            });
        }
        if out.len() == before {
            return Err(self.expected("a variable declaration"));
        }
        Ok(())
    }

    fn parse_routine(&mut self) -> Result<RoutineDecl, Diagnostic> {
        let start = self.cur().span.start;
        let is_function = self.at(|k| matches!(k, TokenKind::Function));
        if is_function {
            self.expect("`function`", |k| matches!(k, TokenKind::Function))?;
        } else {
            self.expect("`procedure`", |k| matches!(k, TokenKind::Procedure))?;
        }
        let name = self.expect_ident("a procedure or function name")?;
        let mut params = Vec::new();
        if self.eat(|k| matches!(k, TokenKind::LParen)).is_some() {
            if !self.at(|k| matches!(k, TokenKind::RParen)) {
                loop {
                    let param_start = self.cur().span.start;
                    let by_ref = self.eat(|k| matches!(k, TokenKind::Var)).is_some();
                    let mut names = vec![self.expect_ident("a parameter name")?];
                    while self.eat(|k| matches!(k, TokenKind::Comma)).is_some() {
                        names.push(self.expect_ident("a parameter name")?);
                    }
                    self.expect_colon()?;
                    let ty = self.parse_type_spec()?;
                    for param_name in names {
                        let span = Span::new(param_start, ty.span.end.max(param_name.span.end));
                        params.push(Param {
                            name: param_name,
                            by_ref,
                            ty: ty.clone(),
                            span,
                        });
                    }
                    if self.eat(|k| matches!(k, TokenKind::Semicolon)).is_none() {
                        break;
                    }
                }
            }
            self.expect_rparen()?;
        }
        let return_type = if is_function {
            self.expect_colon()?;
            Some(self.parse_type_spec()?)
        } else {
            None
        };
        self.expect_semicolon()?;
        if self.eat(|k| matches!(k, TokenKind::Forward)).is_some() {
            self.expect_semicolon()?;
            return Ok(RoutineDecl {
                name,
                params,
                return_type,
                block: Block {
                    labels: Vec::new(),
                    const_decls: Vec::new(),
                    type_decls: Vec::new(),
                    var_decls: Vec::new(),
                    routines: Vec::new(),
                    body: Vec::new(),
                    span: Span::new(start, start),
                },
                is_forward: true,
                span: self.span_from(start),
            });
        }
        let block = self.parse_block()?;
        self.expect_semicolon()?;
        Ok(RoutineDecl {
            name,
            params,
            return_type,
            block,
            is_forward: false,
            span: self.span_from(start),
        })
    }

    fn parse_type_spec(&mut self) -> Result<TypeSpec, Diagnostic> {
        let start = self.cur().span.start;
        let packed = self.eat(|k| matches!(k, TokenKind::Packed)).is_some();

        let kind = match self.peek_kind() {
            TokenKind::File => {
                self.bump();
                self.expect_of()?;
                let element = self.parse_type_spec()?;
                TypeKind::File(Box::new(element))
            }
            TokenKind::Array => {
                self.bump();
                self.expect("`[`", |k| matches!(k, TokenKind::LBracket))?;
                let mut indices = vec![self.parse_type_spec()?];
                while self.eat(|k| matches!(k, TokenKind::Comma)).is_some() {
                    indices.push(self.parse_type_spec()?);
                }
                self.expect_rbracket()?;
                self.expect_of()?;
                let mut element = self.parse_type_spec()?;
                // `array[a, b] of T` is Pascal shorthand for a two-dimensional
                // array; represent it as nested one-dimensional array types.
                for index in indices.into_iter().rev() {
                    let nested_span = Span::new(start, element.span.end);
                    element = TypeSpec {
                        packed: false,
                        kind: TypeKind::Array {
                            index: Box::new(index),
                            element: Box::new(element),
                        },
                        span: nested_span,
                    };
                }
                return Ok(TypeSpec {
                    packed,
                    kind: element.kind,
                    span: self.span_from(start),
                });
            }
            TokenKind::Record => {
                self.bump();
                let mut fixed = Vec::new();
                while !self.at(|k| matches!(k, TokenKind::End | TokenKind::Case)) {
                    fixed.push(self.parse_record_field()?);
                    self.expect_semicolon()?;
                    if fixed.len() > 1024 {
                        return Err(Diagnostic::new(
                            "record type has implausibly many fields",
                            self.cur().span,
                        ));
                    }
                }
                if self.at(|k| matches!(k, TokenKind::Case)) {
                    let variant = self.parse_variant_part()?;
                    self.expect("`end`", |k| matches!(k, TokenKind::End))?;
                    TypeKind::VariantRecord { fixed, variant }
                } else {
                    self.expect("`end`", |k| matches!(k, TokenKind::End))?;
                    TypeKind::Record(fixed)
                }
            }
            TokenKind::Ident(_) => {
                if matches!(self.peek_n(1).map(|t| &t.kind), Some(TokenKind::DotDot)) {
                    let low = self.parse_expression()?;
                    self.expect_dotdot()?;
                    let high = self.parse_expression()?;
                    TypeKind::Subrange { low, high }
                } else {
                    TypeKind::Named(self.expect_ident("a type name")?)
                }
            }
            _ => {
                let low = self.parse_expression()?;
                self.expect_dotdot()?;
                let high = self.parse_expression()?;
                TypeKind::Subrange { low, high }
            }
        };

        Ok(TypeSpec {
            packed,
            kind,
            span: self.span_from(start),
        })
    }

    fn parse_record_field(&mut self) -> Result<FieldDecl, Diagnostic> {
        let field_start = self.cur().span.start;
        let mut names = vec![self.expect_ident("a record field name")?];
        while self.eat(|k| matches!(k, TokenKind::Comma)).is_some() {
            names.push(self.expect_ident("a record field name")?);
        }
        self.expect_colon()?;
        let ty = self.parse_type_spec()?;
        Ok(FieldDecl {
            names,
            ty,
            span: self.span_from(field_start),
        })
    }

    fn parse_variant_part(&mut self) -> Result<VariantPart, Diagnostic> {
        let start = self.cur().span.start;
        self.expect("`case`", |k| matches!(k, TokenKind::Case))?;
        // `case [tag:] TypeName of ...`
        let mut tag_name = None;
        if matches!(self.peek_kind(), TokenKind::Ident(_))
            && matches!(self.peek_n(1).map(|t| &t.kind), Some(TokenKind::Colon))
        {
            tag_name = Some(self.expect_ident("a variant tag name")?);
            self.expect_colon()?;
        }
        let tag_type = self.expect_ident("a variant tag type name")?;
        self.expect("`of`", |k| matches!(k, TokenKind::Of))?;
        let mut arms = Vec::new();
        while !self.at(|k| matches!(k, TokenKind::End)) {
            let arm_start = self.cur().span.start;
            let mut labels = Vec::new();
            loop {
                let low = self.parse_expression()?;
                let label = if self.eat(|k| matches!(k, TokenKind::DotDot)).is_some() {
                    let high = self.parse_expression()?;
                    CaseLabel::Range { low, high }
                } else {
                    CaseLabel::Value(low)
                };
                labels.push(label);
                if self.eat(|k| matches!(k, TokenKind::Comma)).is_none() {
                    break;
                }
            }
            self.expect_colon()?;
            self.expect("`(`", |k| matches!(k, TokenKind::LParen))?;
            let mut fields = Vec::new();
            while !self.at(|k| matches!(k, TokenKind::RParen)) {
                fields.push(self.parse_record_field()?);
                if !self.at(|k| matches!(k, TokenKind::RParen)) {
                    self.expect_semicolon()?;
                } else {
                    let _ = self.eat(|k| matches!(k, TokenKind::Semicolon));
                }
                if fields.len() > 1024 {
                    return Err(Diagnostic::new(
                        "record variant has implausibly many fields",
                        self.cur().span,
                    ));
                }
            }
            self.expect("`)`", |k| matches!(k, TokenKind::RParen))?;
            // Arm separators are `;` (optional before `end`).
            let _ = self.eat(|k| matches!(k, TokenKind::Semicolon));
            arms.push(VariantArm {
                labels,
                fields,
                span: self.span_from(arm_start),
            });
            if arms.len() > 256 {
                return Err(Diagnostic::new(
                    "record variant has implausibly many arms",
                    self.cur().span,
                ));
            }
        }
        Ok(VariantPart {
            tag_name,
            tag_type,
            arms,
            span: self.span_from(start),
        })
    }

    // ------------------------------------------------------------------
    // Statements
    // ------------------------------------------------------------------

    fn parse_stmt_list(&mut self, terminator: Terminator) -> Result<Vec<Stmt>, Diagnostic> {
        let mut statements = Vec::new();
        loop {
            if terminator.matches(self.peek_kind()) {
                break;
            }
            if matches!(self.peek_kind(), TokenKind::Eof) {
                break;
            }
            // Allow redundant semicolons as empty statements.  This also
            // lets a label stand at the end of a block (Tangle emits
            // `9999:end.` in the unmodified source).
            if self.eat(|k| matches!(k, TokenKind::Semicolon)).is_some() {
                continue;
            }
            statements.push(self.parse_statement()?);
            if self.eat(|k| matches!(k, TokenKind::Semicolon)).is_some() {
                continue;
            }
            if terminator.matches(self.peek_kind()) {
                break;
            }
            return Err(self.expected(&format!("`;` or {}", terminator.name())));
        }
        Ok(statements)
    }

    fn parse_statement(&mut self) -> Result<Stmt, Diagnostic> {
        match self.peek_kind() {
            TokenKind::Begin => self.parse_compound_statement(),
            TokenKind::If => self.parse_if_statement(),
            TokenKind::For => self.parse_for_statement(),
            TokenKind::While => self.parse_while_statement(),
            TokenKind::Repeat => self.parse_repeat_statement(),
            TokenKind::Case => self.parse_case_statement(),
            TokenKind::Goto => self.parse_goto_statement(),
            TokenKind::Integer(_)
                if matches!(self.peek_n(1).map(|t| &t.kind), Some(TokenKind::Colon)) =>
            {
                self.parse_labeled_statement()
            }
            TokenKind::Semicolon | TokenKind::End | TokenKind::Until | TokenKind::Else => {
                let span = self.cur().span;
                Ok(Stmt {
                    kind: StmtKind::Empty,
                    span,
                })
            }
            _ => self.parse_simple_statement(),
        }
    }

    fn parse_compound_statement(&mut self) -> Result<Stmt, Diagnostic> {
        let start = self.cur().span.start;
        self.expect("`begin`", |k| matches!(k, TokenKind::Begin))?;
        let statements = self.parse_stmt_list(Terminator::End)?;
        self.expect("`end`", |k| matches!(k, TokenKind::End))?;
        Ok(Stmt {
            kind: StmtKind::Compound(statements),
            span: self.span_from(start),
        })
    }

    fn parse_if_statement(&mut self) -> Result<Stmt, Diagnostic> {
        let start = self.cur().span.start;
        self.expect("`if`", |k| matches!(k, TokenKind::If))?;
        let condition = self.parse_expression()?;
        self.expect("`then`", |k| matches!(k, TokenKind::Then))?;
        let then_branch = Box::new(self.parse_statement()?);
        let else_branch = if self.eat(|k| matches!(k, TokenKind::Else)).is_some() {
            Some(Box::new(self.parse_statement()?))
        } else {
            None
        };
        Ok(Stmt {
            kind: StmtKind::If {
                condition,
                then_branch,
                else_branch,
            },
            span: self.span_from(start),
        })
    }

    fn parse_for_statement(&mut self) -> Result<Stmt, Diagnostic> {
        let start = self.cur().span.start;
        self.expect("`for`", |k| matches!(k, TokenKind::For))?;
        let variable = self.expect_ident("a loop variable")?;
        self.expect("`:=`", |k| matches!(k, TokenKind::Assign))?;
        let start_expr = self.parse_expression()?;
        let downto = if self.eat(|k| matches!(k, TokenKind::To)).is_some() {
            false
        } else if self.eat(|k| matches!(k, TokenKind::Downto)).is_some() {
            true
        } else {
            return Err(self.expected("`to` or `downto`"));
        };
        let end_expr = self.parse_expression()?;
        self.expect("`do`", |k| matches!(k, TokenKind::Do))?;
        let body = Box::new(self.parse_statement()?);
        Ok(Stmt {
            kind: StmtKind::For {
                variable,
                start: start_expr,
                end: end_expr,
                downto,
                body,
            },
            span: self.span_from(start),
        })
    }

    fn parse_while_statement(&mut self) -> Result<Stmt, Diagnostic> {
        let start = self.cur().span.start;
        self.expect("`while`", |k| matches!(k, TokenKind::While))?;
        let condition = self.parse_expression()?;
        self.expect("`do`", |k| matches!(k, TokenKind::Do))?;
        let body = Box::new(self.parse_statement()?);
        Ok(Stmt {
            kind: StmtKind::While { condition, body },
            span: self.span_from(start),
        })
    }

    fn parse_repeat_statement(&mut self) -> Result<Stmt, Diagnostic> {
        let start = self.cur().span.start;
        self.expect("`repeat`", |k| matches!(k, TokenKind::Repeat))?;
        let body = self.parse_stmt_list(Terminator::Until)?;
        self.expect("`until`", |k| matches!(k, TokenKind::Until))?;
        let condition = self.parse_expression()?;
        Ok(Stmt {
            kind: StmtKind::Repeat { body, condition },
            span: self.span_from(start),
        })
    }

    fn parse_case_statement(&mut self) -> Result<Stmt, Diagnostic> {
        let start = self.cur().span.start;
        self.expect("`case`", |k| matches!(k, TokenKind::Case))?;
        let selector = self.parse_expression()?;
        self.expect("`of`", |k| matches!(k, TokenKind::Of))?;
        let mut arms = Vec::new();
        let mut otherwise = None;

        while !self.at(|k| matches!(k, TokenKind::End)) {
            let arm_start = self.cur().span.start;
            let is_otherwise = matches!(self.peek_kind(), TokenKind::Otherwise)
                || matches!(self.peek_kind(), TokenKind::Ident(name) if name.eq_ignore_ascii_case("others"));
            if is_otherwise {
                self.bump();
                self.expect_colon()?;
                if otherwise.is_some() {
                    return Err(Diagnostic::new(
                        "duplicate `others` arm in case statement",
                        Span::new(arm_start, self.prev_end()),
                    ));
                }
                let body = match self.peek_kind() {
                    TokenKind::End | TokenKind::Semicolon | TokenKind::Else => Box::new(Stmt {
                        kind: StmtKind::Empty,
                        span: self.cur().span,
                    }),
                    _ => Box::new(self.parse_statement()?),
                };
                otherwise = Some(body);
                if self.eat(|k| matches!(k, TokenKind::Semicolon)).is_none()
                    && !self.at(|k| matches!(k, TokenKind::End))
                {
                    return Err(self.expected("`;` or `end` after case arm"));
                }
                continue;
            }

            let mut labels = Vec::new();
            loop {
                let low = self.parse_expression()?;
                let label = if self.eat(|k| matches!(k, TokenKind::DotDot)).is_some() {
                    let high = self.parse_expression()?;
                    CaseLabel::Range { low, high }
                } else {
                    CaseLabel::Value(low)
                };
                labels.push(label);
                if self.eat(|k| matches!(k, TokenKind::Comma)).is_none() {
                    break;
                }
            }
            self.expect_colon()?;
            let body = self.parse_statement()?;
            arms.push(CaseArm {
                labels,
                body,
                span: Span::new(arm_start, self.prev_end()),
            });
            if self.eat(|k| matches!(k, TokenKind::Semicolon)).is_none()
                && !self.at(|k| matches!(k, TokenKind::End))
            {
                return Err(self.expected("`;` or `end` after case arm"));
            }
        }
        self.expect("`end`", |k| matches!(k, TokenKind::End))?;
        Ok(Stmt {
            kind: StmtKind::Case {
                selector,
                arms,
                otherwise,
            },
            span: self.span_from(start),
        })
    }

    fn parse_goto_statement(&mut self) -> Result<Stmt, Diagnostic> {
        let start = self.cur().span.start;
        self.expect("`goto`", |k| matches!(k, TokenKind::Goto))?;
        let (value, span) = self.expect_integer("a numeric label after `goto`")?;
        let label = self.label_from_integer(value, span)?;
        Ok(Stmt {
            kind: StmtKind::Goto(label),
            span: self.span_from(start),
        })
    }

    fn parse_labeled_statement(&mut self) -> Result<Stmt, Diagnostic> {
        let start = self.cur().span.start;
        let (value, span) = self.expect_integer("a label")?;
        let label = self.label_from_integer(value, span)?;
        self.expect_colon()?;
        let statement = match self.peek_kind() {
            TokenKind::End | TokenKind::Until | TokenKind::Else | TokenKind::Semicolon => {
                Box::new(Stmt {
                    kind: StmtKind::Empty,
                    span: self.cur().span,
                })
            }
            _ => Box::new(self.parse_statement()?),
        };
        Ok(Stmt {
            kind: StmtKind::Labeled { label, statement },
            span: self.span_from(start),
        })
    }

    fn parse_simple_statement(&mut self) -> Result<Stmt, Diagnostic> {
        let start = self.cur().span.start;
        let expression = self.parse_expression()?;
        if self.eat(|k| matches!(k, TokenKind::Assign)).is_some() {
            let value = self.parse_expression()?;
            return Ok(Stmt {
                kind: StmtKind::Assign {
                    target: expression,
                    value,
                },
                span: self.span_from(start),
            });
        }

        let statement_span = self.span_from(start);
        let call = match expression.kind {
            ExprKind::Call { name, args } => Call {
                name,
                args,
                span: expression.span,
            },
            ExprKind::Designator(designator) if designator.selectors.is_empty() => Call {
                name: designator.name,
                args: Vec::new(),
                span: expression.span,
            },
            _ => {
                return Err(Diagnostic::new(
                    "a statement must be an assignment or a procedure call",
                    statement_span,
                ));
            }
        };
        Ok(Stmt {
            kind: StmtKind::Call(call),
            span: statement_span,
        })
    }

    // ------------------------------------------------------------------
    // Expressions
    // ------------------------------------------------------------------

    fn parse_expression(&mut self) -> Result<Expr, Diagnostic> {
        self.parse_relational()
    }

    fn parse_relational(&mut self) -> Result<Expr, Diagnostic> {
        let mut left = self.parse_simple_expression()?;
        loop {
            let Some(op) = self.relational_operator() else {
                break;
            };
            self.bump();
            let right = self.parse_simple_expression()?;
            let span = left.span.join(right.span);
            left = Expr {
                kind: ExprKind::Binary {
                    op,
                    left: Box::new(left),
                    right: Box::new(right),
                },
                span,
            };
        }
        Ok(left)
    }

    fn relational_operator(&self) -> Option<BinaryOp> {
        Some(match self.peek_kind() {
            TokenKind::Equal => BinaryOp::Equal,
            TokenKind::NotEqual => BinaryOp::NotEqual,
            TokenKind::Less => BinaryOp::Less,
            TokenKind::LessEqual => BinaryOp::LessEqual,
            TokenKind::Greater => BinaryOp::Greater,
            TokenKind::GreaterEqual => BinaryOp::GreaterEqual,
            _ => return None,
        })
    }

    fn parse_simple_expression(&mut self) -> Result<Expr, Diagnostic> {
        let start = self.cur().span.start;
        let leading_sign = if self.eat(|k| matches!(k, TokenKind::Plus)).is_some() {
            Some(UnaryOp::Plus)
        } else if self.eat(|k| matches!(k, TokenKind::Minus)).is_some() {
            Some(UnaryOp::Minus)
        } else {
            None
        };
        let mut left = self.parse_term()?;
        if let Some(op) = leading_sign {
            let span = self.span_from(start);
            left = Expr {
                kind: ExprKind::Unary {
                    op,
                    operand: Box::new(left),
                },
                span,
            };
        }
        loop {
            let op = match self.peek_kind() {
                TokenKind::Plus => BinaryOp::Add,
                TokenKind::Minus => BinaryOp::Sub,
                TokenKind::Or => BinaryOp::Or,
                _ => break,
            };
            self.bump();
            let right = self.parse_term()?;
            let span = left.span.join(right.span);
            left = Expr {
                kind: ExprKind::Binary {
                    op,
                    left: Box::new(left),
                    right: Box::new(right),
                },
                span,
            };
        }
        Ok(left)
    }

    fn parse_term(&mut self) -> Result<Expr, Diagnostic> {
        let mut left = self.parse_factor()?;
        loop {
            let op = match self.peek_kind() {
                TokenKind::Star => BinaryOp::Mul,
                TokenKind::Slash => BinaryOp::RealDiv,
                TokenKind::Div => BinaryOp::Div,
                TokenKind::Mod => BinaryOp::Mod,
                TokenKind::And => BinaryOp::And,
                _ => break,
            };
            self.bump();
            let right = self.parse_factor()?;
            let span = left.span.join(right.span);
            left = Expr {
                kind: ExprKind::Binary {
                    op,
                    left: Box::new(left),
                    right: Box::new(right),
                },
                span,
            };
        }
        Ok(left)
    }

    fn parse_factor(&mut self) -> Result<Expr, Diagnostic> {
        if self.at(|k| matches!(k, TokenKind::Not)) {
            let start = self.cur().span.start;
            self.bump();
            let operand = self.parse_factor()?;
            return Ok(Expr {
                kind: ExprKind::Unary {
                    op: UnaryOp::Not,
                    operand: Box::new(operand),
                },
                span: self.span_from(start),
            });
        }
        self.parse_primary()
    }

    fn parse_primary(&mut self) -> Result<Expr, Diagnostic> {
        let start = self.cur().span.start;
        match self.peek_kind().clone() {
            TokenKind::Integer(value) => {
                self.bump();
                Ok(Expr {
                    kind: ExprKind::Integer(value),
                    span: self.span_from(start),
                })
            }
            TokenKind::Real(value) => {
                self.bump();
                Ok(Expr {
                    kind: ExprKind::Real(value),
                    span: self.span_from(start),
                })
            }
            TokenKind::StringLit(bytes) => {
                self.bump();
                let kind = if bytes.len() == 1 {
                    ExprKind::Char(bytes[0])
                } else {
                    ExprKind::String(bytes)
                };
                Ok(Expr {
                    kind,
                    span: self.span_from(start),
                })
            }
            TokenKind::True | TokenKind::False => {
                let value = matches!(self.peek_kind(), TokenKind::True);
                self.bump();
                Ok(Expr {
                    kind: ExprKind::Boolean(value),
                    span: self.span_from(start),
                })
            }
            TokenKind::Ident(_) => {
                let name = self.expect_ident("an identifier")?;
                if self.eat(|k| matches!(k, TokenKind::LParen)).is_some() {
                    let args = self.parse_call_args_after_lparen()?;
                    self.expect_rparen()?;
                    return Ok(Expr {
                        kind: ExprKind::Call { name, args },
                        span: self.span_from(start),
                    });
                }
                let mut selectors = Vec::new();
                loop {
                    if self.eat(|k| matches!(k, TokenKind::LBracket)).is_some() {
                        loop {
                            let index = self.parse_expression()?;
                            selectors.push(Selector::Index(index));
                            if self.eat(|k| matches!(k, TokenKind::Comma)).is_none() {
                                break;
                            }
                        }
                        self.expect_rbracket()?;
                    } else if self.eat(|k| matches!(k, TokenKind::Dot)).is_some() {
                        selectors.push(Selector::Field(self.expect_ident("a record field name")?));
                    } else if self.eat(|k| matches!(k, TokenKind::Caret)).is_some() {
                        // File-buffer dereference, `f^`.
                        selectors.push(Selector::Deref);
                    } else {
                        break;
                    }
                }
                let span = self.span_from(start);
                Ok(Expr {
                    kind: ExprKind::Designator(Designator {
                        name,
                        selectors,
                        span,
                    }),
                    span,
                })
            }
            TokenKind::LParen => {
                self.bump();
                let inner = self.parse_expression()?;
                self.expect_rparen()?;
                let span = self.span_from(start);
                Ok(Expr {
                    kind: inner.kind,
                    span,
                })
            }
            _ => Err(self.expected("an expression")),
        }
    }

    fn parse_call_args_after_lparen(&mut self) -> Result<Vec<CallArg>, Diagnostic> {
        let mut args = Vec::new();
        if self.at(|k| matches!(k, TokenKind::RParen)) {
            return Ok(args);
        }
        loop {
            let start = self.cur().span.start;
            let value = self.parse_expression()?;
            let mut width = None;
            let mut precision = None;
            if self.eat(|k| matches!(k, TokenKind::Colon)).is_some() {
                width = Some(self.parse_expression()?);
                if self.eat(|k| matches!(k, TokenKind::Colon)).is_some() {
                    precision = Some(self.parse_expression()?);
                }
            }
            args.push(CallArg {
                value,
                width,
                precision,
                span: self.span_from(start),
            });
            if self.eat(|k| matches!(k, TokenKind::Comma)).is_some() {
                continue;
            }
            break;
        }
        Ok(args)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn empty_program_is_parsed() {
        let program = parse_str("program Empty; begin end.").unwrap();
        assert_eq!(program.name.name, "empty");
        assert!(program.block.body.is_empty());
    }

    #[test]
    fn label_and_goto_are_preserved_in_the_ast() {
        let program = parse_str("program P(output); label 1; begin goto 1; 1: end.").unwrap();
        assert_eq!(program.block.labels.len(), 1);
        assert_eq!(program.block.labels[0].value, 1);
        assert!(matches!(
            &program.block.body[0].kind,
            StmtKind::Goto(Label { value: 1, .. })
        ));
        assert!(matches!(
            &program.block.body[1].kind,
            StmtKind::Labeled {
                label: Label { value: 1, .. },
                ..
            }
        ));
    }

    #[test]
    fn dangling_else_binds_to_the_nearest_if() {
        let program = parse_str(
            "program P; var x: integer; begin if x = 0 then if x = 1 then x := 2 else x := 3 end.",
        )
        .unwrap();
        let StmtKind::If {
            else_branch,
            then_branch,
            ..
        } = &program.block.body[0].kind
        else {
            panic!("expected an if statement");
        };
        assert!(else_branch.is_none());
        assert!(matches!(
            &then_branch.kind,
            StmtKind::If {
                else_branch: Some(_),
                ..
            }
        ));
    }

    #[test]
    fn call_width_syntax_is_parsed() {
        let program = parse_str("program P; begin writeln('x', 3:2) end.").unwrap();
        let StmtKind::Call(call) = &program.block.body[0].kind else {
            panic!("expected call");
        };
        assert_eq!(call.name.name, "writeln");
        assert_eq!(call.args.len(), 2);
        assert!(call.args[1].width.is_some());
    }

    #[test]
    fn errors_point_at_the_current_token() {
        let source = b"program P;\nbegin\n  x := ;\nend.";
        let error = parse(source).unwrap_err();
        let map = crate::source::SourceMap::new(source);
        assert_eq!(map.line_col(error.span.start), (3, 8));
    }
}
