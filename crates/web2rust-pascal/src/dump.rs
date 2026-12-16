//! A compact, human-readable rendering of the AST.
//!
//! The derived `Debug` representation is complete but dominated by byte
//! spans.  This module is what `web2rust parse` prints by default: it keeps
//! the structure of declarations, statements, and expressions visible while
//! leaving source locations to diagnostics.  It is a debugging view, not a
//! second parser or a round-trippable source format.

use std::fmt::Write as _;

use crate::ast::*;

pub fn dump_program(program: &Program) -> String {
    let mut dumper = Dumper {
        out: String::new(),
        indent: 0,
    };
    dumper.program(program);
    dumper.out
}

struct Dumper {
    out: String,
    indent: usize,
}

impl Dumper {
    fn line(&mut self, text: &str) {
        for _ in 0..self.indent {
            self.out.push_str("  ");
        }
        self.out.push_str(text);
        self.out.push('\n');
    }

    fn program(&mut self, program: &Program) {
        let params = program
            .file_params
            .iter()
            .map(|ident| ident.spelling.as_str())
            .collect::<Vec<_>>()
            .join(", ");
        if params.is_empty() {
            self.line(&format!("program {};", program.name.spelling));
        } else {
            self.line(&format!("program {}({});", program.name.spelling, params));
        }
        self.indent += 1;
        self.declarations(&program.block);
        self.line("begin");
        self.indent += 1;
        for statement in &program.block.body {
            self.statement(statement);
        }
        self.indent -= 1;
        self.line("end.");
        self.indent -= 1;
    }

    fn declarations(&mut self, block: &Block) {
        if !block.labels.is_empty() {
            let labels = block
                .labels
                .iter()
                .map(|label| label.value.to_string())
                .collect::<Vec<_>>()
                .join(", ");
            self.line(&format!("label {labels};"));
        }
        for decl in &block.const_decls {
            self.line(&format!(
                "const {} = {};",
                decl.name.spelling,
                expression_string(&decl.value)
            ));
        }
        for decl in &block.type_decls {
            self.line(&format!(
                "type {} = {};",
                decl.name.spelling,
                type_spec_string(&decl.ty)
            ));
        }
        for decl in &block.var_decls {
            let names = decl
                .names
                .iter()
                .map(|ident| ident.spelling.as_str())
                .collect::<Vec<_>>()
                .join(", ");
            self.line(&format!("var {names}: {};", type_spec_string(&decl.ty)));
        }
        for routine in &block.routines {
            let keyword = if routine.return_type.is_some() {
                "function"
            } else {
                "procedure"
            };
            let params = routine
                .params
                .iter()
                .map(|param| {
                    format!(
                        "{}{}: {}",
                        if param.by_ref { "var " } else { "" },
                        param.name.spelling,
                        type_spec_string(&param.ty)
                    )
                })
                .collect::<Vec<_>>()
                .join("; ");
            let signature = if params.is_empty() {
                format!("{keyword} {}", routine.name.spelling)
            } else {
                format!("{keyword} {}({params})", routine.name.spelling)
            };
            let signature = match &routine.return_type {
                Some(ty) => format!("{signature}: {}", type_spec_string(ty)),
                None => signature,
            };
            if routine.is_forward {
                self.line(&format!("{signature}; forward;"));
                continue;
            }
            self.line(&format!("{signature};"));
            self.indent += 1;
            self.declarations(&routine.block);
            self.line("begin");
            self.indent += 1;
            for statement in &routine.block.body {
                self.statement(statement);
            }
            self.indent -= 1;
            self.line("end;");
            self.indent -= 1;
        }
    }

    fn statement(&mut self, statement: &Stmt) {
        match &statement.kind {
            StmtKind::Empty => {}
            StmtKind::Compound(body) => {
                self.line("begin");
                self.indent += 1;
                for inner in body {
                    self.statement(inner);
                }
                self.indent -= 1;
                self.line("end;");
            }
            StmtKind::Assign { target, value } => {
                self.line(&format!(
                    "{} := {};",
                    expression_string(target),
                    expression_string(value)
                ));
            }
            StmtKind::Call(call) => {
                self.line(&format!("{};", call_string(call)));
            }
            StmtKind::If {
                condition,
                then_branch,
                else_branch,
            } => {
                self.line(&format!("if {} then", expression_string(condition)));
                self.indented_statement(then_branch);
                if let Some(else_branch) = else_branch {
                    self.line("else");
                    self.indented_statement(else_branch);
                }
            }
            StmtKind::For {
                variable,
                start,
                end,
                downto,
                body,
            } => {
                self.line(&format!(
                    "for {} := {} {} {} do",
                    variable.spelling,
                    expression_string(start),
                    if *downto { "downto" } else { "to" },
                    expression_string(end)
                ));
                self.indented_statement(body);
            }
            StmtKind::While { condition, body } => {
                self.line(&format!("while {} do", expression_string(condition)));
                self.indented_statement(body);
            }
            StmtKind::Repeat { body, condition } => {
                self.line("repeat");
                self.indent += 1;
                for inner in body {
                    self.statement(inner);
                }
                self.indent -= 1;
                self.line(&format!("until {};", expression_string(condition)));
            }
            StmtKind::Case {
                selector,
                arms,
                otherwise,
            } => {
                self.line(&format!("case {} of", expression_string(selector)));
                self.indent += 1;
                for arm in arms {
                    let labels = arm
                        .labels
                        .iter()
                        .map(case_label_string)
                        .collect::<Vec<_>>()
                        .join(", ");
                    self.line(&format!("{labels}:"));
                    self.indented_statement(&arm.body);
                }
                if let Some(otherwise) = otherwise {
                    self.line("others:");
                    self.indented_statement(otherwise);
                }
                self.indent -= 1;
                self.line("end;");
            }
            StmtKind::Goto(label) => self.line(&format!("goto {};", label.value)),
            StmtKind::Labeled { label, statement } => {
                self.line(&format!("{}:", label.value));
                self.indented_statement(statement);
            }
        }
    }

    fn indented_statement(&mut self, statement: &Stmt) {
        self.indent += 1;
        self.statement(statement);
        self.indent -= 1;
    }
}

fn type_spec_string(spec: &TypeSpec) -> String {
    let base = match &spec.kind {
        TypeKind::Named(ident) => ident.spelling.clone(),
        TypeKind::Subrange { low, high } => {
            format!("{}..{}", expression_string(low), expression_string(high))
        }
        TypeKind::Array { index, element } => format!(
            "array [{}] of {}",
            type_spec_string(index),
            type_spec_string(element)
        ),
        TypeKind::File(element) => format!("file of {}", type_spec_string(element)),
        TypeKind::Record(fields) => {
            let body = fields
                .iter()
                .map(|field| {
                    let names = field
                        .names
                        .iter()
                        .map(|ident| ident.spelling.as_str())
                        .collect::<Vec<_>>()
                        .join(", ");
                    format!("{names}: {}", type_spec_string(&field.ty))
                })
                .collect::<Vec<_>>()
                .join("; ");
            format!("record {body} end")
        }
        TypeKind::VariantRecord { fixed, variant } => {
            let fixed_body = fixed
                .iter()
                .map(field_decl_string)
                .collect::<Vec<_>>()
                .join("; ");
            let arms = variant
                .arms
                .iter()
                .map(|arm| {
                    let labels = arm
                        .labels
                        .iter()
                        .map(case_label_string)
                        .collect::<Vec<_>>()
                        .join(", ");
                    let fields = arm
                        .fields
                        .iter()
                        .map(field_decl_string)
                        .collect::<Vec<_>>()
                        .join("; ");
                    format!("{labels}: ({fields})")
                })
                .collect::<Vec<_>>()
                .join("; ");
            let tag = match &variant.tag_name {
                Some(name) => format!("{}: {}", name.spelling, variant.tag_type.spelling),
                None => variant.tag_type.spelling.clone(),
            };
            if fixed_body.is_empty() {
                format!("record case {tag} of {arms} end")
            } else {
                format!("record {fixed_body}; case {tag} of {arms} end")
            }
        }
    };
    if spec.packed {
        format!("packed {base}")
    } else {
        base
    }
}

fn field_decl_string(field: &FieldDecl) -> String {
    let names = field
        .names
        .iter()
        .map(|ident| ident.spelling.as_str())
        .collect::<Vec<_>>()
        .join(", ");
    format!("{names}: {}", type_spec_string(&field.ty))
}

fn case_label_string(label: &CaseLabel) -> String {
    match label {
        CaseLabel::Value(value) => expression_string(value),
        CaseLabel::Range { low, high } => {
            format!("{}..{}", expression_string(low), expression_string(high))
        }
    }
}

fn call_string(call: &Call) -> String {
    let args = call
        .args
        .iter()
        .map(call_arg_string)
        .collect::<Vec<_>>()
        .join(", ");
    format!("{}({args})", call.name.spelling)
}

fn call_arg_string(arg: &CallArg) -> String {
    let mut text = expression_string(&arg.value);
    if let Some(width) = &arg.width {
        let _ = write!(text, ":{}", expression_string(width));
    }
    if let Some(precision) = &arg.precision {
        let _ = write!(text, ":{}", expression_string(precision));
    }
    text
}

fn expression_string(expr: &Expr) -> String {
    match &expr.kind {
        ExprKind::Integer(value) => value.to_string(),
        ExprKind::Real(value) => format!("{value:?}"),
        ExprKind::Char(byte) => {
            if byte.is_ascii_graphic() || *byte == b' ' {
                format!("'{}'", (*byte as char).to_string().replace('\'', "''"))
            } else {
                format!("(char {byte})")
            }
        }
        ExprKind::String(bytes) => quoted_bytes(bytes),
        ExprKind::Boolean(value) => value.to_string(),
        ExprKind::Designator(designator) => designator_string(designator),
        ExprKind::Call { name, args } => {
            let args = args
                .iter()
                .map(call_arg_string)
                .collect::<Vec<_>>()
                .join(", ");
            format!("{}({args})", name.spelling)
        }
        ExprKind::Unary { op, operand } => {
            format!("({} {})", op.as_str(), expression_string(operand))
        }
        ExprKind::Binary { op, left, right } => format!(
            "({} {} {})",
            op.as_str(),
            expression_string(left),
            expression_string(right)
        ),
    }
}

fn designator_string(designator: &Designator) -> String {
    let mut text = designator.name.spelling.clone();
    for selector in &designator.selectors {
        match selector {
            Selector::Index(index) => {
                let _ = write!(text, "[{}]", expression_string(index));
            }
            Selector::Field(field) => {
                let _ = write!(text, ".{}", field.spelling);
            }
            Selector::Deref => text.push('^'),
        }
    }
    text
}

fn quoted_bytes(bytes: &[u8]) -> String {
    let mut out = String::from("'");
    for &byte in bytes {
        match byte {
            b'\'' => out.push_str("''"),
            b'\\' => out.push_str("\\\\"),
            0x20..=0x7e => out.push(byte as char),
            _ => {
                let _ = write!(out, "\\x{byte:02x}");
            }
        }
    }
    out.push('\'');
    out
}
