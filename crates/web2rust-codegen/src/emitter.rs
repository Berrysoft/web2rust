//! Rust code emission for Tangle-generated Pascal programs.
//!
//! Generated code is ordinary safe Rust: global variables live in one
//! `ProgramState` struct, procedures/functions become methods, local
//! variables are Rust locals, records become Rust structs, and arrays use
//! `Vec` (so the large tables of Tangle and TeX do not sit on the stack).
//!
//! Routines that contain Pascal `goto` are lowered to a small per-routine
//! state machine (`loop { match pc { ... } }`).  Structured routines without
//! gotos are emitted directly as structured Rust.  The only non-local goto
//! in Knuth's Tangle (`jump_out`) is replaced by the host `halt` primitive
//! in our minimal change file.

use std::collections::HashMap;
use std::fmt::Write as _;

use web2rust_pascal::{
    BinaryOp, Block, Call, CallArg, CaseLabel, Designator, Diagnostic, Expr, ExprKind, Ident,
    Label, Selector, Span, Stmt, StmtKind, UnaryOp,
};

use crate::TargetKind;
use crate::analysis::{
    GlobalInfo, ProgramAnalysis, RoutineInfo, Type, builtin_function_names,
    builtin_procedure_names, compatible, contains_goto, declared_labels,
};

pub struct Emitter<'a, 'p> {
    analysis: &'a ProgramAnalysis<'p>,
    out: String,
    current_routine: Option<usize>,
    temp_counter: u32,
    active_labels: Option<HashMap<u32, usize>>,
}

/// Emit the complete generated Rust crate root (without `Cargo.toml`).
pub fn emit<'a, 'p>(analysis: &'a ProgramAnalysis<'p>) -> Result<String, Diagnostic> {
    let mut emitter = Emitter {
        analysis,
        out: String::new(),
        current_routine: None,
        temp_counter: 0,
        active_labels: None,
    };
    emitter.emit_program()?;
    Ok(emitter.out)
}

#[derive(Debug, Clone)]
enum WriteTarget {
    Stdout,
    Stderr,
    File(String),
}

/// How to write through a resolved Pascal place.  Ordinary variables and
/// fields are direct Rust paths; variant-record fields call generated
/// `set_*` overlay accessors; fields of a typed file buffer update the
/// runtime's element buffer.
#[derive(Debug, Clone)]
enum WriteForm {
    Direct(String),
    Setter {
        receiver: String,
        method: String,
    },
    BufferField {
        file: String,
        offset: usize,
        ty: Type,
    },
    BufferWhole {
        file: String,
        ty: Type,
    },
}

#[derive(Debug, Clone)]
struct Place {
    read: String,
    ty: Type,
    write: WriteForm,
    /// Base path of a typed file buffer after `f^`; further field selectors
    /// are lowered to buffer accessors at an offset.
    buffer_file: Option<String>,
}

#[derive(Default)]
struct Cfg {
    states: Vec<Option<String>>,
    prelude: Vec<String>,
}

/// Rust layout plan for one generated Pascal variant-record union.
#[derive(Debug, Clone)]
struct VariantUnionPlan {
    /// Whether each arm layout struct must use `#[repr(C, packed)]` because
    /// natural Rust field alignment would insert padding or grow the record.
    arm_packed: Vec<bool>,
    /// Alignment of the generated `_Data` union (and wrapper struct).
    union_align: usize,
}

fn round_up(value: usize, align: usize) -> usize {
    value.div_ceil(align) * align
}

impl Cfg {
    fn alloc(&mut self) -> usize {
        let id = self.states.len();
        self.states.push(None);
        id
    }

    fn fill(&mut self, id: usize, code: String) {
        self.states[id] = Some(code);
    }
}

impl<'a, 'p> Emitter<'a, 'p> {
    // ------------------------------------------------------------------
    // Small text helpers
    // ------------------------------------------------------------------

    fn line(&mut self, depth: usize, text: &str) {
        for _ in 0..depth {
            self.out.push_str("    ");
        }
        self.out.push_str(text);
        self.out.push('\n');
    }

    fn blank(&mut self) {
        self.out.push('\n');
    }

    fn temp(&mut self, prefix: &str) -> String {
        let name = format!("__{prefix}_{}", self.temp_counter);
        self.temp_counter += 1;
        name
    }

    fn field_name(name: &str) -> String {
        format!("v_{name}")
    }

    fn local_name(name: &str) -> String {
        format!("l_{name}")
    }

    fn param_name(name: &str) -> String {
        format!("p_{name}")
    }

    fn method_name(name: &str) -> String {
        format!("fn_{name}")
    }

    fn type_error(&self, span: Span, message: impl Into<String>) -> Diagnostic {
        Diagnostic::new(message, span)
    }

    fn rust_type(&self, ty: &Type, span: Span) -> Result<String, Diagnostic> {
        ty.rust_type()
            .map_err(|message| self.type_error(span, message))
    }

    fn default_value(&self, ty: &Type, span: Span) -> Result<String, Diagnostic> {
        ty.default_value()
            .map_err(|message| self.type_error(span, message))
    }

    /// Tiny scalar arrays live directly inside `ProgramState` instead of a
    /// separate `Box<[T]>` allocation.  This covers the line-breaking
    /// width/demerit arrays (4–6 elements); larger scalar arrays stay boxed
    /// because inlining them was measured to regress hot CFG functions.
    fn inline_small_array(ty: &Type) -> Option<(&Type, usize)> {
        let Type::Array { len, element, .. } = ty
        else {
            return None;
        };
        let scalar = matches!(
            element.as_ref(),
            Type::Integer
                | Type::IntegerRange { .. }
                | Type::Real
                | Type::Char
                | Type::Boolean
        );
        const MAX_INLINE_SCALAR_ARRAY: usize = 7;
        (*len <= MAX_INLINE_SCALAR_ARRAY && scalar).then_some((element.as_ref(), *len))
    }

    fn state_field_type(&self, ty: &Type, span: Span) -> Result<String, Diagnostic> {
        if let Some((element, len)) = Self::inline_small_array(ty) {
            let element_ty = self.rust_type(element, span)?;
            Ok(format!("[{element_ty}; {len}]"))
        } else {
            self.rust_type(ty, span)
        }
    }

    // ------------------------------------------------------------------
    // Program structure
    // ------------------------------------------------------------------

    fn emit_program(&mut self) -> Result<(), Diagnostic> {
        self.out
            .push_str("// @generated by web2rust from a Tangle-generated Pascal program.\n");
        self.out
            .push_str("// Regenerate with the web2rust compiler; do not edit by hand.\n");
        self.out.push_str(
            "#![allow(dead_code, unused_variables, unused_mut, unused_assignments, unused_parens, non_snake_case, non_camel_case_types)]\n\n",
        );
        self.out.push_str(
            r#"// Clippy style lints inherent in a literal Pascal-to-Rust lowering.
// Performance lints stay enabled so they surface in generated code.
#![allow(
    clippy::assign_op_pattern,
    clippy::blocks_in_conditions,
    clippy::borrow_deref_ref,
    clippy::collapsible_if,
    clippy::collapsible_match,
    clippy::double_parens,
    clippy::eq_op,
    clippy::explicit_auto_deref,
    clippy::identity_op,
    clippy::if_same_then_else,
    clippy::needless_bool_assign,
    clippy::let_and_return,
    clippy::manual_clamp,
    clippy::manual_range_contains,
    clippy::manual_range_patterns,
    clippy::needless_ifs,
    clippy::never_loop,
    clippy::only_used_in_recursion,
    clippy::self_assignment,
    clippy::single_match,
    clippy::unnecessary_operation,
    clippy::wrong_self_convention
)]

"#,
        );
        if matches!(
            self.analysis.target,
            TargetKind::Tex | TargetKind::Etex | TargetKind::Dvitype | TargetKind::Bibtex
        ) {
            self.out
                .push_str("#![allow(unreachable_code, unreachable_patterns)]\n\n");
        }
        self.out.push_str("use web2rust_runtime as runtime;\n\n");

        self.emit_cli_spec();
        self.blank();
        self.emit_record_defs()?;
        self.emit_variant_defs()?;
        self.emit_state_struct()?;
        self.blank();
        self.emit_state_impl()?;
        self.blank();
        self.emit_main();
        Ok(())
    }

    fn emit_cli_spec(&mut self) {
        let inputs = if matches!(
            self.analysis.target,
            TargetKind::Tangle | TargetKind::Weave | TargetKind::Tex | TargetKind::Etex
        ) || self.analysis.inputs.is_empty()
        {
            "&[]".to_owned()
        } else {
            let mut text = String::from("&[\n");
            for binding in &self.analysis.inputs {
                let default = match &self.analysis.input_extension {
                    Some(extension) => format!("Some({})", rust_string(extension)),
                    None => "None".to_owned(),
                };
                let _ = writeln!(
                    text,
                    "        runtime::InputSpec {{ param: {}, default_extension: {} }},",
                    rust_string(&binding.param),
                    default
                );
            }
            text.push_str("    ]");
            text
        };
        let mode = match self.analysis.target {
            TargetKind::Simple => "Simple",
            TargetKind::Tangle => "Tangle",
            TargetKind::Weave => "Weave",
            TargetKind::Tex => "Tex",
            TargetKind::Etex => "Etex",
            TargetKind::Dvitype => "Dvitype",
            TargetKind::Bibtex => "Bibtex",
        };
        let spec = format!(
            "const CLI_SPEC: runtime::CliSpec = runtime::CliSpec {{\n\
             \x20   program: {},\n\
             \x20   version: env!(\"CARGO_PKG_VERSION\"),\n\
             \x20   synopsis: {},\n\
             \x20   mode: runtime::CliMode::{mode},\n\
             \x20   inputs: {},\n\
             }};",
            rust_string(&self.analysis.program_name),
            rust_string(&self.analysis.synopsis),
            inputs
        );
        self.out.push_str(&spec);
    }

    fn emit_record_defs(&mut self) -> Result<(), Diagnostic> {
        for (name, fields) in &self.analysis.records {
            let copy = fields.iter().all(|field| field.ty.is_copy());
            if copy {
                self.line(0, "#[derive(Clone, Copy)]");
            } else {
                self.line(0, "#[derive(Clone)]");
            }
            self.line(0, &format!("struct {name} {{"));
            for field in fields {
                let ty = self.rust_type(&field.ty, Span::default())?;
                self.line(1, &format!("f_{}: {ty},", field.name));
            }
            self.line(0, "}");
            let mut offset = 0usize;
            let mut encode = Vec::new();
            let mut decode = Vec::new();
            for field in fields {
                let ty = &field.ty;
                let width = self.type_byte_width(ty).ok_or_else(|| {
                    self.type_error(
                        Span::default(),
                        format!(
                            "record `{name}` field `{}` has no byte representation",
                            field.name
                        ),
                    )
                })?;
                let access = format!("self.f_{}", field.name);
                match ty {
                    Type::Integer => {
                        encode.push(format!(
                            "__out[__off..__off + 4].copy_from_slice(&({access}).to_le_bytes());"
                        ));
                        decode.push(format!(
                            "let __v_{} = i32::from_le_bytes(__bytes[__off..__off + 4].try_into().unwrap());",
                            field.name
                        ));
                    }
                    Type::Real => {
                        encode.push(format!(
                            "__out[__off..__off + 8].copy_from_slice(&({access}).to_le_bytes());"
                        ));
                        decode.push(format!(
                            "let __v_{} = f64::from_le_bytes(__bytes[__off..__off + 8].try_into().unwrap());",
                            field.name
                        ));
                    }
                    Type::Char => {
                        encode.push(format!("__out[__off] = {access};"));
                        decode.push(format!("let __v_{} = __bytes[__off];", field.name));
                    }
                    Type::Boolean => {
                        encode.push(format!("__out[__off] = ({access}) as u8;"));
                        decode.push(format!("let __v_{} = __bytes[__off] != 0;", field.name));
                    }
                    Type::IntegerRange { lo, .. } => {
                        let signed = *lo < 0;
                        match (width, signed) {
                            (1, false) => {
                                encode.push(format!("__out[__off] = ({access}) as u8;"));
                                decode.push(format!(
                                    "let __v_{} = __bytes[__off] as i32;",
                                    field.name
                                ));
                            }
                            (1, true) => {
                                encode.push(format!("__out[__off] = ({access}) as i8 as u8;"));
                                decode.push(format!(
                                    "let __v_{} = __bytes[__off] as i8 as i32;",
                                    field.name
                                ));
                            }
                            (2, false) => {
                                encode.push(format!(
                                    "__out[__off..__off + 2].copy_from_slice(&(({access}) as u16).to_le_bytes());"
                                ));
                                decode.push(format!(
                                    "let __v_{} = u16::from_le_bytes(__bytes[__off..__off + 2].try_into().unwrap()) as i32;",
                                    field.name
                                ));
                            }
                            (2, true) => {
                                encode.push(format!(
                                    "__out[__off..__off + 2].copy_from_slice(&(({access}) as i16).to_le_bytes());"
                                ));
                                decode.push(format!(
                                    "let __v_{} = i16::from_le_bytes(__bytes[__off..__off + 2].try_into().unwrap()) as i32;",
                                    field.name
                                ));
                            }
                            (_, false) => {
                                encode.push(format!(
                                    "__out[__off..__off + 4].copy_from_slice(&(({access}) as u32).to_le_bytes());"
                                ));
                                decode.push(format!(
                                    "let __v_{} = u32::from_le_bytes(__bytes[__off..__off + 4].try_into().unwrap()) as i32;",
                                    field.name
                                ));
                            }
                            (_, true) => {
                                encode.push(format!(
                                    "__out[__off..__off + 4].copy_from_slice(&({access}).to_le_bytes());"
                                ));
                                decode.push(format!(
                                    "let __v_{} = i32::from_le_bytes(__bytes[__off..__off + 4].try_into().unwrap());",
                                    field.name
                                ));
                            }
                        }
                    }
                    Type::Record { name: child, .. } | Type::VariantRecord { name: child } => {
                        encode.push(format!(
                            "{{ let __b = ({access}).to_bytes(); __out[__off..__off + {width}].copy_from_slice(&__b[..{width}]); }}"
                        ));
                        decode.push(format!(
                            "let __v_{} = {child}::from_bytes(&__bytes[__off..__off + {width}]);",
                            field.name
                        ));
                    }
                    other => {
                        return Err(self.type_error(
                            Span::default(),
                            format!(
                                "record field type `{}` cannot be serialized to bytes",
                                other.describe()
                            ),
                        ));
                    }
                }
                let _ = offset;
                encode.push(format!("__off += {width};"));
                decode.push(format!("__off += {width};"));
                offset += width;
            }
            let field_inits = fields
                .iter()
                .map(|field| format!("f_{}: __v_{},", field.name, field.name))
                .collect::<Vec<_>>()
                .join(" ");
            self.line(0, &format!("impl {name} {{"));
            self.line(1, "fn to_bytes(&self) -> Vec<u8> {");
            self.line(2, &format!("let mut __out = vec![0u8; {offset}];"));
            self.line(2, "let mut __off = 0usize;");
            for stmt in &encode {
                self.line(2, stmt);
            }
            self.line(2, "__out");
            self.line(1, "}");
            self.line(1, "fn from_bytes(__bytes: &[u8]) -> Self {");
            self.line(2, "let mut __off = 0usize;");
            for stmt in &decode {
                self.line(2, stmt);
            }
            self.line(2, &format!("Self {{ {field_inits} }}"));
            self.line(1, "}");
            self.line(0, "}");
            self.blank();
        }
        Ok(())
    }

    fn layout_type_for(&self, ty: &Type, span: Span) -> Result<String, Diagnostic> {
        Ok(match ty {
            Type::Integer => "i32".to_owned(),
            Type::Real => "f64".to_owned(),
            Type::Char | Type::Boolean => "u8".to_owned(),
            Type::IntegerRange { lo, .. } => {
                let width = self.type_byte_width(ty).unwrap_or(4);
                match (width, *lo < 0) {
                    (1, true) => "i8".to_owned(),
                    (1, false) => "u8".to_owned(),
                    (2, true) => "i16".to_owned(),
                    (2, false) => "u16".to_owned(),
                    (_, true) => "i32".to_owned(),
                    (_, false) => "u32".to_owned(),
                }
            }
            Type::Record { name, .. } => format!("{name}_Layout"),
            Type::VariantRecord { name } => format!("{name}_Data"),
            other => {
                return Err(self.type_error(
                    span,
                    format!(
                        "variant field type `{}` cannot be represented in a union arm",
                        other.describe()
                    ),
                ));
            }
        })
    }

    fn layout_align_for(
        &self,
        ty: &Type,
        plans: &mut HashMap<String, VariantUnionPlan>,
        stack: &mut Vec<String>,
    ) -> Result<usize, Diagnostic> {
        Ok(match ty {
            Type::Integer => 4,
            Type::Real => 8,
            Type::Char | Type::Boolean => 1,
            Type::IntegerRange { .. } => self.type_byte_width(ty).unwrap_or(4).min(4),
            Type::Record { .. } => 1,
            Type::VariantRecord { name } => {
                self.variant_union_plan(name, plans, stack)?.union_align
            }
            other => {
                return Err(self.type_error(
                    Span::default(),
                    format!(
                        "variant field type `{}` cannot be laid out in a union arm",
                        other.describe()
                    ),
                ));
            }
        })
    }

    fn variant_union_plan(
        &self,
        name: &str,
        plans: &mut HashMap<String, VariantUnionPlan>,
        stack: &mut Vec<String>,
    ) -> Result<VariantUnionPlan, Diagnostic> {
        if let Some(plan) = plans.get(name) {
            return Ok(plan.clone());
        }
        if stack.iter().any(|active| active == name) {
            return Err(self.type_error(
                Span::default(),
                format!("recursive variant record layout involving `{name}`"),
            ));
        }
        let info = self
            .analysis
            .variant_records
            .iter()
            .find(|info| info.name == name)
            .cloned()
            .ok_or_else(|| {
                self.type_error(
                    Span::default(),
                    format!("internal error: missing variant record `{name}`"),
                )
            })?;
        stack.push(name.to_owned());
        let mut packed = Vec::with_capacity(info.arms.len());
        let mut aligns = Vec::with_capacity(info.arms.len());
        let mut sizes = Vec::with_capacity(info.arms.len());
        for arm in &info.arms {
            let mut logical = 0usize;
            let mut natural = 0usize;
            let mut align = 1usize;
            let mut fits = true;
            for field in info.fixed.iter().chain(arm.iter()) {
                let width = self.type_byte_width(&field.ty).ok_or_else(|| {
                    self.type_error(
                        Span::default(),
                        format!(
                            "variant field type `{}` has no byte width",
                            field.ty.describe()
                        ),
                    )
                })?;
                let field_align = self.layout_align_for(&field.ty, plans, stack)?;
                let natural_offset = round_up(natural, field_align);
                if natural_offset != logical {
                    fits = false;
                }
                natural = natural_offset + width;
                logical += width;
                align = align.max(field_align);
            }
            let natural_size = round_up(natural, align);
            if natural_size > info.size {
                fits = false;
            }
            if fits {
                packed.push(false);
                aligns.push(align);
                sizes.push(natural_size);
            } else {
                packed.push(true);
                aligns.push(1);
                sizes.push(logical);
            }
        }
        let mut union_align = 1usize;
        for (is_packed, align) in packed.iter().zip(aligns.iter()) {
            if !*is_packed {
                union_align = union_align.max(*align);
            }
        }
        // Natural alignment can round a shorter arm up past the Pascal record
        // size.  In that case use packed arms (alignment 1) so the Rust union
        // has exactly the byte layout required by `to_bytes`/`from_bytes`.
        let max_arm_size = sizes.iter().copied().max().unwrap_or(0).max(info.size);
        if round_up(max_arm_size, union_align) != info.size {
            packed.fill(true);
            union_align = 1;
        }
        stack.pop();
        let plan = VariantUnionPlan {
            arm_packed: packed,
            union_align,
        };
        plans.insert(name.to_owned(), plan.clone());
        Ok(plan)
    }

    fn emit_layout_record_defs(&mut self) -> Result<(), Diagnostic> {
        if self.analysis.variant_records.is_empty() {
            return Ok(());
        }
        for (name, fields) in &self.analysis.records {
            self.line(0, "#[repr(C, packed)]");
            self.line(0, "#[derive(Clone, Copy)]");
            self.line(0, &format!("struct {name}_Layout {{"));
            for field in fields {
                let ty = self.layout_type_for(&field.ty, Span::default())?;
                self.line(1, &format!("f_{}: {ty},", field.name));
            }
            self.line(0, "}");
            self.blank();
        }
        Ok(())
    }

    fn variant_layout_path(&self, root: &str, path: &[String]) -> Option<String> {
        let info = self
            .analysis
            .variant_records
            .iter()
            .find(|info| info.name == root)?;
        let first = path.first()?;
        let (arm_index, mut ty) = if let Some(field) = info.fixed.iter().find(|f| &f.name == first)
        {
            (0usize, field.ty.clone())
        } else {
            info.arms.iter().enumerate().find_map(|(index, arm)| {
                arm.iter()
                    .find(|f| &f.name == first)
                    .map(|f| (index, f.ty.clone()))
            })?
        };
        let mut expr = format!("arm{arm_index}.f_{first}");
        for next in &path[1..] {
            match &ty {
                Type::VariantRecord { name: child } => {
                    let child_info = self
                        .analysis
                        .variant_records
                        .iter()
                        .find(|info| &info.name == child)?;
                    let (child_arm, field) =
                        if let Some(field) = child_info.fixed.iter().find(|f| &f.name == next) {
                            (0usize, field)
                        } else {
                            child_info
                                .arms
                                .iter()
                                .enumerate()
                                .find_map(|(index, arm)| {
                                    arm.iter().find(|f| &f.name == next).map(|f| (index, f))
                                })?
                        };
                    expr.push_str(&format!(".arm{child_arm}.f_{next}"));
                    ty = field.ty.clone();
                }
                Type::Record { name: child, .. } => {
                    let fields = self
                        .analysis
                        .records
                        .iter()
                        .find(|(record, _)| record == child)?
                        .1
                        .as_slice();
                    let field = fields.iter().find(|f| &f.name == next)?;
                    expr.push_str(&format!(".f_{next}"));
                    ty = field.ty.clone();
                }
                _ => return None,
            }
        }
        Some(expr)
    }

    fn require_union_place(
        &self,
        layout_path: &Option<String>,
        suffix: &str,
    ) -> Result<String, Diagnostic> {
        match layout_path {
            Some(path) => Ok(format!("(*self.inner.get()).{path}")),
            None => {
                Err(self.type_error(Span::default(), format!("no union accessor for `{suffix}`")))
            }
        }
    }

    fn emit_variant_defs(&mut self) -> Result<(), Diagnostic> {
        let mut plans = HashMap::new();
        for info in &self.analysis.variant_records {
            let mut stack = Vec::new();
            self.variant_union_plan(&info.name, &mut plans, &mut stack)?;
        }
        self.emit_layout_record_defs()?;
        for info in &self.analysis.variant_records {
            let name = info.name.clone();
            let data = format!("{name}_Data");
            let size = info.size;
            let plan = plans.get(&name).cloned().ok_or_else(|| {
                self.type_error(
                    Span::default(),
                    format!("internal error: missing union plan for `{name}`"),
                )
            })?;
            for (index, arm) in info.arms.iter().enumerate() {
                if plan.arm_packed.get(index).copied().unwrap_or(false) {
                    self.line(0, "#[repr(C, packed)]");
                } else {
                    self.line(0, "#[repr(C)]");
                }
                self.line(0, "#[derive(Clone, Copy)]");
                self.line(0, &format!("struct {name}_Arm{index} {{"));
                for field in info.fixed.iter().chain(arm.iter()) {
                    let ty = self.layout_type_for(&field.ty, Span::default())?;
                    self.line(1, &format!("f_{}: {ty},", field.name));
                }
                self.line(0, "}");
                self.blank();
            }
            self.line(0, "#[repr(C)]");
            self.line(0, "#[derive(Clone, Copy)]");
            self.line(0, &format!("union {data} {{"));
            for index in 0..info.arms.len() {
                self.line(1, &format!("arm{index}: {name}_Arm{index},"));
            }
            self.line(1, &format!("raw: [u8; {size}],"));
            self.line(0, "}");
            self.blank();
            self.line(0, "#[repr(C)]");
            self.line(0, &format!("struct {name} {{"));
            self.line(1, &format!("inner: std::cell::UnsafeCell<{data}>,"));
            self.line(0, "}");
            self.blank();
            self.line(0, &format!("impl Clone for {name} {{"));
            self.line(1, "fn clone(&self) -> Self {");
            self.line(2, "Self::from_data(self.copy_data())");
            self.line(1, "}");
            self.line(0, "}");
            self.blank();
            self.line(0, &format!("impl Default for {name} {{"));
            self.line(1, "fn default() -> Self {");
            self.line(
                2,
                &format!(
                    "Self {{ inner: std::cell::UnsafeCell::new({data} {{ raw: [0u8; {size}] }}) }}"
                ),
            );
            self.line(1, "}");
            self.line(0, "}");
            self.blank();
            self.line(0, &format!("impl {name} {{"));
            self.line(1, "#[inline(always)]");
            self.line(1, "fn from_bytes(__bytes: &[u8]) -> Self {");
            self.line(2, &format!("let mut __b = [0u8; {size}];"));
            self.line(2, &format!("__b.copy_from_slice(&__bytes[..{size}]);"));
            self.line(
                2,
                &format!("Self {{ inner: std::cell::UnsafeCell::new({data} {{ raw: __b }}) }}"),
            );
            self.line(1, "}");
            self.line(1, "#[inline(always)]");
            self.line(1, "fn to_bytes(&self) -> Vec<u8> {");
            self.line(2, "self.read_raw().to_vec()");
            self.line(1, "}");
            self.line(1, "#[inline(always)]");
            self.line(1, &format!("fn from_data(__data: {data}) -> Self {{"));
            self.line(2, "Self { inner: std::cell::UnsafeCell::new(__data) }");
            self.line(1, "}");
            self.line(1, "#[inline(always)]");
            self.line(1, &format!("fn copy_data(&self) -> {data} {{"));
            self.line(
                2,
                "// SAFETY: `inner` is an initialized `UnsafeCell` owned by",
            );
            self.line(
                2,
                "// this record; all union fields are plain `Copy` data, so copying",
            );
            self.line(
                2,
                "// the union out through the raw pointer creates no references and",
            );
            self.line(2, "// runs no drop glue.");
            self.line(2, "unsafe { *self.inner.get() }");
            self.line(1, "}");
            self.line(1, "#[inline(always)]");
            self.line(1, &format!("fn read_raw(&self) -> [u8; {size}] {{"));
            self.line(
                2,
                "// SAFETY: `inner` is an initialized `UnsafeCell` owned by",
            );
            self.line(
                2,
                "// this record; `raw` is a plain byte array covering the whole union,",
            );
            self.line(
                2,
                "// and copying it out forms no reference into the union.",
            );
            self.line(2, "unsafe { (*self.inner.get()).raw }");
            self.line(1, "}");
            self.line(1, "#[inline(always)]");
            self.line(1, "fn write_raw(&self, off: usize, bytes: &[u8]) {");
            self.line(
                2,
                "// SAFETY: `inner` is an initialized `UnsafeCell` owned by this",
            );
            self.line(
                2,
                "// record; the union contains only plain `Copy` integer/float/byte",
            );
            self.line(
                2,
                "// fields and the write touches exactly the requested byte range",
            );
            self.line(2, "// through the raw pointer, forming no references.");
            self.line(2, "unsafe {");
            self.line(
                3,
                "let __dst = std::ptr::addr_of_mut!((*self.inner.get()).raw).cast::<u8>();",
            );
            self.line(
                3,
                "std::ptr::copy_nonoverlapping(bytes.as_ptr(), __dst.add(off), bytes.len());",
            );
            self.line(2, "}");
            self.line(1, "}");
            for member in &info.members {
                let suffix = member.path.join("_");
                let rust_ty = self.rust_type(&member.ty, Span::default())?;
                let off = member.offset;
                let width = member.width;
                let layout_path = self.variant_layout_path(&name, &member.path);
                self.line(1, "#[inline(always)]");
                self.line(1, &format!("fn get_{suffix}(&self) -> {rust_ty} {{"));
                match &member.ty {
                    Type::Integer => {
                        let place = self.require_union_place(&layout_path, &suffix)?;
                        self.line(2, "// SAFETY: `inner` holds initialized plain-data union");
                        self.line(
                            2,
                            "// storage; this copies a scalar field out through the raw",
                        );
                        self.line(2, "// pointer without retaining a reference.");
                        self.line(2, &format!("unsafe {{ {place} }}"));
                    }
                    Type::Real => {
                        let place = self.require_union_place(&layout_path, &suffix)?;
                        self.line(2, "// SAFETY: `inner` holds initialized plain-data union");
                        self.line(
                            2,
                            "// storage; this copies a scalar field out through the raw",
                        );
                        self.line(2, "// pointer without retaining a reference.");
                        self.line(2, &format!("unsafe {{ {place} }}"));
                    }
                    Type::Char => {
                        let place = self.require_union_place(&layout_path, &suffix)?;
                        self.line(2, "// SAFETY: `inner` holds initialized plain-data union");
                        self.line(
                            2,
                            "// storage; this copies a scalar field out through the raw",
                        );
                        self.line(2, "// pointer without retaining a reference.");
                        self.line(2, &format!("unsafe {{ {place} as i32 }}"));
                    }
                    Type::Boolean => {
                        let place = self.require_union_place(&layout_path, &suffix)?;
                        self.line(2, "// SAFETY: `inner` holds initialized plain-data union");
                        self.line(
                            2,
                            "// storage; this copies a scalar field out through the raw",
                        );
                        self.line(2, "// pointer without retaining a reference.");
                        self.line(2, &format!("unsafe {{ {place} != 0 }}"));
                    }
                    Type::IntegerRange { lo, .. } => {
                        let place = self.require_union_place(&layout_path, &suffix)?;
                        let signed = *lo < 0;
                        let read = match (width, signed) {
                            (1, true) => format!("unsafe {{ {place} as i8 as i32 }}"),
                            (1, false) => format!("unsafe {{ {place} as i32 }}"),
                            (2, true) => format!("unsafe {{ {place} as i16 as i32 }}"),
                            (2, false) => format!("unsafe {{ {place} as i32 }}"),
                            (_, true) => format!("unsafe {{ {place} }}"),
                            (_, false) => format!("unsafe {{ {place} as i32 }}"),
                        };
                        self.line(2, "// SAFETY: `inner` holds initialized plain-data union");
                        self.line(
                            2,
                            "// storage; this copies a scalar field out through the raw",
                        );
                        self.line(2, "// pointer without retaining a reference.");
                        self.line(2, &read);
                    }
                    Type::Record { name: child, .. } => {
                        self.line(2, "// SAFETY: `inner` holds initialized union storage; the");
                        self.line(
                            2,
                            "// whole raw word is copied out before slicing the record",
                        );
                        self.line(2, "// bytes, and no reference into the union escapes.");
                        self.line(2, "let __all = self.read_raw();");
                        self.line(
                            2,
                            &format!("{child}::from_bytes(&__all[{off}..{}])", off + width),
                        );
                    }
                    Type::VariantRecord { name: child } => {
                        let place = self.require_union_place(&layout_path, &suffix)?;
                        self.line(2, "// SAFETY: the embedded field is a plain-data `Copy`");
                        self.line(
                            2,
                            "// union; copying it out through the raw pointer forms no",
                        );
                        self.line(2, "// reference into the parent union.");
                        self.line(2, &format!("{child}::from_data(unsafe {{ {place} }})"));
                    }
                    other => {
                        return Err(self.type_error(
                            Span::default(),
                            format!("unsupported variant field type `{}`", other.describe()),
                        ));
                    }
                }
                self.line(1, "}");
                self.line(1, "#[inline(always)]");
                self.line(1, &format!("fn set_{suffix}(&self, value: {rust_ty}) {{"));
                match &member.ty {
                    Type::Integer => {
                        let place = self.require_union_place(&layout_path, &suffix)?;
                        self.line(2, "// SAFETY: `inner` holds initialized plain-data union");
                        self.line(
                            2,
                            "// storage; writing this scalar field through the raw pointer",
                        );
                        self.line(2, "// updates only its bytes and creates no references.");
                        self.line(2, &format!("unsafe {{ {place} = value; }}"));
                    }
                    Type::Real => {
                        let place = self.require_union_place(&layout_path, &suffix)?;
                        self.line(2, "// SAFETY: `inner` holds initialized plain-data union");
                        self.line(
                            2,
                            "// storage; writing this scalar field through the raw pointer",
                        );
                        self.line(2, "// updates only its bytes and creates no references.");
                        self.line(2, &format!("unsafe {{ {place} = value; }}"));
                    }
                    Type::Char => {
                        let place = self.require_union_place(&layout_path, &suffix)?;
                        self.line(2, "// SAFETY: `inner` holds initialized plain-data union");
                        self.line(
                            2,
                            "// storage; writing this scalar field through the raw pointer",
                        );
                        self.line(2, "// updates only its bytes and creates no references.");
                        self.line(2, &format!("unsafe {{ {place} = value; }}"));
                    }
                    Type::Boolean => {
                        let place = self.require_union_place(&layout_path, &suffix)?;
                        self.line(2, "// SAFETY: `inner` holds initialized plain-data union");
                        self.line(
                            2,
                            "// storage; writing this scalar field through the raw pointer",
                        );
                        self.line(2, "// updates only its bytes and creates no references.");
                        self.line(2, &format!("unsafe {{ {place} = value as u8; }}"));
                    }
                    Type::IntegerRange { .. } => {
                        let place = self.require_union_place(&layout_path, &suffix)?;
                        let layout_ty = self.layout_type_for(&member.ty, Span::default())?;
                        let write = if layout_ty == "i32" {
                            "value".to_owned()
                        } else {
                            format!("value as {layout_ty}")
                        };
                        self.line(2, "// SAFETY: `inner` holds initialized plain-data union");
                        self.line(
                            2,
                            "// storage; writing this scalar field through the raw pointer",
                        );
                        self.line(2, "// updates only its bytes and creates no references.");
                        self.line(2, &format!("unsafe {{ {place} = {write}; }}"));
                    }
                    Type::Record { .. } => {
                        self.line(2, "let __bytes = value.to_bytes();");
                        self.line(2, "// SAFETY: `write_raw` writes only the record's byte");
                        self.line(
                            2,
                            "// range inside this record's initialized union storage.",
                        );
                        self.line(2, &format!("self.write_raw({off}, &__bytes[..{width}]);"));
                    }
                    Type::VariantRecord { .. } => {
                        let place = self.require_union_place(&layout_path, &suffix)?;
                        self.line(2, "let __value = value.copy_data();");
                        self.line(
                            2,
                            "// SAFETY: overwrites only the embedded plain-data `Copy`",
                        );
                        self.line(
                            2,
                            "// union field through the raw pointer; no drop or reference",
                        );
                        self.line(2, "// is created.");
                        self.line(2, &format!("unsafe {{ {place} = __value; }}"));
                    }
                    _ => unreachable!(),
                }
                self.line(1, "}");
            }
            self.line(0, "}");
            self.blank();
        }
        Ok(())
    }

    fn emit_state_struct(&mut self) -> Result<(), Diagnostic> {
        self.line(0, "struct ProgramState {");
        for global in &self.analysis.globals {
            let ty = self.state_field_type(&global.ty, global.span)?;
            let field = Self::field_name(&global.name);
            self.line(1, &format!("{field}: {ty},"));
        }
        self.line(0, "}");
        Ok(())
    }

    fn emit_state_impl(&mut self) -> Result<(), Diagnostic> {
        self.line(0, "impl ProgramState {");
        self.emit_new()?;
        self.blank();
        self.emit_unchecked_index_helpers();
        for index in 0..self.analysis.routines.len() {
            self.current_routine = Some(index);
            self.emit_routine(index)?;
            self.blank();
        }
        self.current_routine = None;
        self.emit_program_body()?;
        self.line(0, "}");
        Ok(())
    }

    /// Emit the audited unchecked-index helpers when the generic
    /// `--unchecked-index` codegen option is enabled.
    ///
    /// Callers opt into the same unchecked-array contract used by Web2C C:
    /// the Pascal program's algorithm maintains array subscripts within the
    /// declared ranges.  Debug builds assert every generated access so the
    /// full test/fixture suites exercise that invariant.  Arrays of file
    /// handles keep ordinary checked indexing because they need mutable
    /// method calls.  This lowering is independent of target and program.
    fn emit_unchecked_index_helpers(&mut self) {
        if !self.analysis.unchecked_array_index {
            return;
        }
        self.line(1, "// Unchecked Pascal array access helpers; see SAFETY notes below.");
        self.line(1, "#[inline(always)]");
        self.line(1, "fn __index<T>(index: usize, slice: &[T]) -> &T {");
        self.line(2, "debug_assert!(");
        self.line(3, "index < slice.len(),");
        self.line(4, "\"generated array index {index} out of bounds for length {}\",");
        self.line(4, "slice.len()");
        self.line(2, ");");
        self.line(2, "// SAFETY: `--unchecked-index` was requested by the caller. Generated");
        self.line(2, "// call sites index declared Pascal arrays whose subscripts must satisfy");
        self.line(2, "// the program's bounds invariants (the same unchecked contract Web2C C");
        self.line(2, "// relies on). The debug assertion above checks that invariant in");
        self.line(2, "// test/debug builds; release builds are validated by the program's test");
        self.line(2, "// suite. No reference into the slice outlives the returned place.");
        self.line(2, "unsafe { slice.get_unchecked(index) }");
        self.line(1, "}");
        self.line(1, "#[inline(always)]");
        self.line(1, "fn __index_mut<T>(index: usize, slice: &mut [T]) -> &mut T {");
        self.line(2, "debug_assert!(");
        self.line(3, "index < slice.len(),");
        self.line(4, "\"generated array index {index} out of bounds for length {}\",");
        self.line(4, "slice.len()");
        self.line(2, ");");
        self.line(2, "// SAFETY: same bounds contract as `__index`; the returned mutable");
        self.line(2, "// place is used only for the generated assignment target and is not");
        self.line(2, "// aliased with a simultaneous shared borrow (Rust's borrow checker");
        self.line(2, "// enforces the sibling read/write split in generated code).");
        self.line(2, "unsafe { slice.get_unchecked_mut(index) }");
        self.line(1, "}");
        self.blank();
    }

    fn emit_new(&mut self) -> Result<(), Diagnostic> {
        self.line(1, "fn new(host: &mut runtime::Session) -> Self {");
        if self.analysis.globals.is_empty() {
            self.line(2, "Self {}");
        } else {
            self.line(2, "Self {");
            for global in &self.analysis.globals {
                let field = Self::field_name(&global.name);
                let value = self.emit_initial_value(global)?;
                self.line(3, &format!("{field}: {value},"));
            }
            self.line(2, "}");
        }
        self.line(1, "}");
        Ok(())
    }

    fn emit_initial_value(&mut self, global: &GlobalInfo) -> Result<String, Diagnostic> {
        if let Type::DynamicArray {
            base,
            key,
            default_hi,
            offset,
            element,
        } = &global.ty
        {
            let inner = self.default_value(element, global.span)?;
            let capacity = format!("host.capacity({}, {default_hi}i32)", rust_string(key));
            let len = format!(
                "((({capacity}) as i64) + ({offset}i64) - ({base}i64) + 1).max(1) as usize"
            );
            return Ok(format!(
                "vec![{inner}; {len}].into_boxed_slice()"
            ));
        }
        if let Some((element, len)) = Self::inline_small_array(&global.ty) {
            let inner = self.default_value(element, global.span)?;
            return Ok(format!("[{inner}; {len}]"));
        }
        if global.ty.is_file() {
            if global.file_param.is_none()
                && matches!(
                    self.analysis.target,
                    TargetKind::Tex
                        | TargetKind::Etex
                        | TargetKind::Dvitype
                        | TargetKind::Bibtex
                )
            {
                return Ok("runtime::TextFile::closed()".to_owned());
            }
            let param = global.file_param.as_deref().ok_or_else(|| {
                self.type_error(
                    global.span,
                    format!(
                        "file variable `{}` has no command-line binding",
                        global.name
                    ),
                )
            })?;
            let accessor = if matches!(
                self.analysis.target,
                TargetKind::Tangle
                    | TargetKind::Weave
                    | TargetKind::Tex
                    | TargetKind::Etex
            ) {
                "take_file"
            } else {
                "take_input"
            };
            Ok(format!(
                "host.{accessor}({}).expect({})",
                rust_string(param),
                rust_string(&format!("web2rust runtime did not supply file `{param}`"))
            ))
        } else {
            self.default_value(&global.ty, global.span)
        }
    }

    fn routine_signature(&self, routine: &RoutineInfo<'_>) -> Result<(String, String), Diagnostic> {
        let mut params = String::from("&mut self, host: &mut runtime::Session");
        for param in &routine.params {
            let ty = self.rust_type(&param.ty, param.span)?;
            let name = Self::param_name(&param.name);
            if param.by_ref {
                let _ = write!(params, ", {name}: &mut {ty}");
            } else {
                // Pascal value parameters are assignable variables.
                let _ = write!(params, ", mut {name}: {ty}");
            }
        }
        let return_type = match &routine.return_type {
            Some(ty) => format!(" -> {}", self.rust_type(ty, routine.decl.span)?),
            None => String::new(),
        };
        Ok((params, return_type))
    }

    fn emit_routine(&mut self, index: usize) -> Result<(), Diagnostic> {
        let routine = &self.analysis.routines[index];
        let (params, return_type) = self.routine_signature(routine)?;
        let method = Self::method_name(&routine.decl.name.name);
        self.line(1, &format!("fn {method}({params}){return_type} {{"));
        for local in &routine.locals {
            let name = Self::local_name(&local.name);
            let ty = self.rust_type(&local.ty, local.span)?;
            let default = self.default_value(&local.ty, local.span)?;
            self.line(2, &format!("let mut {name}: {ty} = {default};"));
        }
        if let (Some(ret_ty), Some(spec)) = (&routine.return_type, &routine.decl.return_type) {
            let ty = self.rust_type(ret_ty, spec.span)?;
            let default = self.default_value(ret_ty, spec.span)?;
            self.line(2, &format!("let mut __ret: {ty} = {default};"));
        }
        let block = &routine.decl.block;
        if routine.has_goto {
            self.emit_cfg(&block.body, block, 2)?;
        } else {
            self.emit_stmt_list(&block.body, 2)?;
        }
        if routine.return_type.is_some() {
            self.line(2, "__ret");
        }
        self.line(1, "}");
        Ok(())
    }

    fn emit_program_body(&mut self) -> Result<(), Diagnostic> {
        self.current_routine = None;
        self.line(
            1,
            "fn program_body(&mut self, host: &mut runtime::Session) {",
        );
        let block = &self.analysis.program.block;
        if contains_goto(&block.body) {
            self.emit_cfg(&block.body, block, 2)?;
        } else {
            self.emit_stmt_list(&block.body, 2)?;
        }
        self.line(1, "}");
        Ok(())
    }

    fn emit_main(&mut self) {
        self.line(0, "fn main() {");
        self.line(1, "let mut host = runtime::Session::from_env(&CLI_SPEC);");
        self.line(1, "let mut state = ProgramState::new(&mut host);");
        self.line(1, "state.program_body(&mut host);");
        self.line(1, "host.finish();");
        self.line(0, "}");
    }

    // ------------------------------------------------------------------
    // Structured statements (routines without goto)
    // ------------------------------------------------------------------

    fn emit_stmt_list(&mut self, statements: &[Stmt], depth: usize) -> Result<(), Diagnostic> {
        for statement in statements {
            self.emit_stmt(statement, depth)?;
        }
        Ok(())
    }

    fn emit_control_body(&mut self, statement: &Stmt, depth: usize) -> Result<(), Diagnostic> {
        match &statement.kind {
            StmtKind::Compound(body) => self.emit_stmt_list(body, depth),
            _ => self.emit_stmt(statement, depth),
        }
    }

    fn emit_stmt(&mut self, statement: &Stmt, depth: usize) -> Result<(), Diagnostic> {
        match &statement.kind {
            StmtKind::Empty => Ok(()),
            StmtKind::Compound(body) => {
                self.line(depth, "{");
                self.emit_stmt_list(body, depth + 1)?;
                self.line(depth, "}");
                Ok(())
            }
            StmtKind::Assign { target, value } => self.emit_assign(target, value, depth),
            StmtKind::Call(call) => self.emit_call(call, depth),
            StmtKind::If {
                condition,
                then_branch,
                else_branch,
            } => {
                let condition = self.emit_condition(condition, "if condition")?;
                self.line(depth, &format!("if {condition} {{"));
                self.emit_control_body(then_branch, depth + 1)?;
                if let Some(else_branch) = else_branch {
                    self.line(depth, "} else {");
                    self.emit_control_body(else_branch, depth + 1)?;
                }
                self.line(depth, "}");
                Ok(())
            }
            StmtKind::For {
                variable,
                start,
                end,
                downto,
                body,
            } => self.emit_for(variable, start, end, *downto, body, depth),
            StmtKind::While { condition, body } => {
                let condition = self.emit_condition(condition, "while condition")?;
                self.line(depth, &format!("while {condition} {{"));
                self.emit_control_body(body, depth + 1)?;
                self.line(depth, "}");
                Ok(())
            }
            StmtKind::Repeat { body, condition } => {
                self.line(depth, "loop {");
                self.emit_stmt_list(body, depth + 1)?;
                let condition = self.emit_condition(condition, "until condition")?;
                self.line(depth + 1, &format!("if {condition} {{ break; }}"));
                self.line(depth, "}");
                Ok(())
            }
            StmtKind::Case {
                selector,
                arms,
                otherwise,
            } => self.emit_case(selector, arms, otherwise.as_deref(), depth),
            StmtKind::Goto(label) => Err(self.type_error(
                statement.span,
                format!(
                    "internal error: `goto {label}` reached the structured emitter",
                    label = label.value
                ),
            )),
            StmtKind::Labeled { statement, .. } => self.emit_stmt(statement, depth),
        }
    }

    fn emit_assign(&mut self, target: &Expr, value: &Expr, depth: usize) -> Result<(), Diagnostic> {
        let place = self.emit_lvalue(target)?;
        let target_ty = place.ty.clone();
        let target_path = place.read.clone();
        // TeX assigns its string constants (notably `poolname`) to packed
        // arrays of char.  Pascal pads with spaces and truncates to the
        // array bounds when a string constant is assigned to such an array.
        if let Type::Array { element, .. } = &target_ty
            && matches!(element.as_ref(), Type::Char)
            && let Some(bytes) = self.constant_string_bytes(value)
        {
            let literal = rust_byte_string(&bytes);
            self.line(depth, "{");
            self.line(
                depth + 1,
                &format!("let __web2rust_str: &[u8] = {literal};"),
            );
            self.line(
                        depth + 1,
                        &format!(
                            "for (__web2rust_i, __web2rust_slot) in ({target_path}).iter_mut().enumerate() {{"
                        ),
                    );
            self.line(
                        depth + 2,
                        "*__web2rust_slot = if __web2rust_i < __web2rust_str.len() { __web2rust_str[__web2rust_i] } else { b' ' };",
                    );
            self.line(depth + 1, "}");
            self.line(depth, "}");
            return Ok(());
        }
        let (value_code, value_ty) = self.emit_expr(value)?;
        if !compatible(&target_ty, &value_ty) {
            return Err(self.type_error(
                value.span,
                format!(
                    "cannot assign a value of type `{}` to a variable of type `{}`",
                    value_ty.describe(),
                    target_ty.describe()
                ),
            ));
        }
        match place.write {
            WriteForm::Direct(path) => {
                let value_code = if target_ty.is_copy() {
                    value_code
                } else if matches!(
                    target_ty,
                    Type::Record { .. } | Type::VariantRecord { .. } | Type::Array { .. }
                ) {
                    format!("({value_code}).clone()")
                } else {
                    value_code
                };
                self.line(depth, &format!("{path} = {value_code};"));
            }
            WriteForm::Setter { receiver, method } => {
                let temp = self.temp("val");
                let ty = self.rust_type(&target_ty, Span::default())?;
                let value_code = if !target_ty.is_copy()
                    && matches!(
                        target_ty,
                        Type::Record { .. } | Type::VariantRecord { .. } | Type::Array { .. }
                    ) {
                    format!("({value_code}).clone()")
                } else {
                    value_code
                };
                self.line(depth, &format!("let {temp}: {ty} = {value_code};"));
                self.line(depth, &format!("{receiver}.{method}({temp});"));
            }
            WriteForm::BufferField { file, offset, ty } => {
                let temp = self.temp("val");
                let rust_ty = self.rust_type(&ty, Span::default())?;
                let value_code = if !ty.is_copy()
                    && matches!(
                        ty,
                        Type::Record { .. } | Type::VariantRecord { .. } | Type::Array { .. }
                    ) {
                    format!("({value_code}).clone()")
                } else {
                    value_code
                };
                self.line(depth, &format!("let {temp}: {rust_ty} = {value_code};"));
                self.emit_buffer_write(&file, offset, &ty, &temp, depth)?;
            }
            WriteForm::BufferWhole { file, ty } => {
                let temp = self.temp("val");
                let rust_ty = self.rust_type(&ty, Span::default())?;
                let value_code = if !ty.is_copy()
                    && matches!(
                        ty,
                        Type::Record { .. } | Type::VariantRecord { .. } | Type::Array { .. }
                    ) {
                    format!("({value_code}).clone()")
                } else {
                    value_code
                };
                self.line(depth, &format!("let {temp}: {rust_ty} = {value_code};"));
                self.emit_buffer_write(&file, 0, &ty, &temp, depth)?;
            }
        }
        Ok(())
    }

    fn constant_string_bytes(&self, expr: &Expr) -> Option<Vec<u8>> {
        match &expr.kind {
            ExprKind::String(bytes) => Some(bytes.clone()),
            ExprKind::Designator(designator) if designator.selectors.is_empty() => self
                .analysis
                .constants
                .get_string(&designator.name.name)
                .map(<[u8]>::to_vec),
            _ => None,
        }
    }

    fn emit_for(
        &mut self,
        variable: &Ident,
        start: &Expr,
        end: &Expr,
        downto: bool,
        body: &Stmt,
        depth: usize,
    ) -> Result<(), Diagnostic> {
        if self.try_emit_bulk_binary_write_for(variable, start, end, downto, body, depth)? {
            return Ok(());
        }
        let (var_path, var_ty) = self.emit_simple_variable(variable)?;
        if !var_ty.is_integer() {
            return Err(self.type_error(
                variable.span,
                format!(
                    "for-loop variable must be an integer, found `{}`",
                    var_ty.describe()
                ),
            ));
        }
        let (start_code, start_ty) = self.emit_expr(start)?;
        if !start_ty.is_integer() {
            return Err(self.type_error(
                start.span,
                format!(
                    "for-loop start expression must be an integer, found `{}`",
                    start_ty.describe()
                ),
            ));
        }
        let (end_code, end_ty) = self.emit_expr(end)?;
        if !end_ty.is_integer() {
            return Err(self.type_error(
                end.span,
                format!(
                    "for-loop end expression must be an integer, found `{}`",
                    end_ty.describe()
                ),
            ));
        }
        let start_tmp = self.temp("for_start");
        let end_tmp = self.temp("for_end");
        self.line(depth, &format!("let {start_tmp}: i32 = ({start_code});"));
        self.line(depth, &format!("let {end_tmp}: i32 = ({end_code});"));
        self.line(depth, &format!("{var_path} = {start_tmp};"));
        let (cmp, step) = if downto {
            (">=", "wrapping_sub")
        } else {
            ("<=", "wrapping_add")
        };
        self.line(depth, &format!("while ({var_path}) {cmp} {end_tmp} {{"));
        self.emit_control_body(body, depth + 1)?;
        self.line(depth + 1, &format!("{var_path} = ({var_path}).{step}(1);"));
        self.line(depth, "}");
        Ok(())
    }

    /// Recognize the general Pascal loop idiom
    ///
    /// ```text
    /// for i := first to last do write(outfile, buffer[i]);
    /// ```
    ///
    /// where `outfile` is a simple byte-file variable (`file of 0..255`) and
    /// `buffer` is a simple array of integer/char elements, and lower the
    /// whole loop to one runtime bulk call instead of one `write_char` per
    /// element.  The transformation is target- and name-independent; it is a
    /// general loop-idiom optimization over the Pascal AST.  It only applies
    /// when the body is exactly one unformatted binary `write`, so any extra
    /// statement, newline, text file or formatted output falls back to the
    /// ordinary loop lowering.  Non-matching cases emit nothing and return
    /// `false`, leaving diagnostics and temp numbering to the generic path.
    fn try_emit_bulk_binary_write_for(
        &mut self,
        variable: &Ident,
        start: &Expr,
        end: &Expr,
        downto: bool,
        body: &Stmt,
        depth: usize,
    ) -> Result<bool, Diagnostic> {
        let call = match &body.kind {
            StmtKind::Call(call) => call,
            StmtKind::Compound(statements) if statements.len() == 1 => {
                let StmtKind::Call(call) = &statements[0].kind else {
                    return Ok(false);
                };
                call
            }
            _ => return Ok(false),
        };
        if call.name.name != "write"
            || call.args.len() != 2
            || call
                .args
                .iter()
                .any(|arg| arg.width.is_some() || arg.precision.is_some())
        {
            return Ok(false);
        }
        let ExprKind::Designator(file_designator) = &call.args[0].value.kind else {
            return Ok(false);
        };
        if !file_designator.selectors.is_empty()
            || matches!(file_designator.name.name.as_str(), "output" | "stderr")
        {
            return Ok(false);
        }
        let ExprKind::Designator(array_designator) = &call.args[1].value.kind else {
            return Ok(false);
        };
        let [Selector::Index(index_expr)] = array_designator.selectors.as_slice() else {
            return Ok(false);
        };
        let ExprKind::Designator(index_designator) = &index_expr.kind else {
            return Ok(false);
        };
        if !index_designator.selectors.is_empty()
            || index_designator.name.name != variable.name
        {
            return Ok(false);
        }
        let Some((file_path, file_ty)) = self.try_simple_variable(&file_designator.name) else {
            return Ok(false);
        };
        let Type::File(file_element) = file_ty else {
            return Ok(false);
        };
        if !matches!(
            file_element.as_ref(),
            Type::IntegerRange { lo, hi } if *lo >= 0 && *hi <= 255
        ) {
            return Ok(false);
        }
        let Some((source_path, source_ty)) = self.try_simple_variable(&array_designator.name)
        else {
            return Ok(false);
        };
        let Type::Array {
            base, element, ..
        } = source_ty
        else {
            return Ok(false);
        };
        let source_is_char = match element.as_ref() {
            Type::Char => true,
            Type::Integer | Type::IntegerRange { .. } => false,
            _ => return Ok(false),
        };
        let Some((var_path, var_ty)) = self.try_simple_variable(variable) else {
            return Ok(false);
        };
        if !var_ty.is_integer() {
            return Ok(false);
        }

        let (start_code, start_ty) = self.emit_expr(start)?;
        if !start_ty.is_integer() {
            return Err(self.type_error(
                start.span,
                format!(
                    "for-loop start expression must be an integer, found `{}`",
                    start_ty.describe()
                ),
            ));
        }
        let (end_code, end_ty) = self.emit_expr(end)?;
        if !end_ty.is_integer() {
            return Err(self.type_error(
                end.span,
                format!(
                    "for-loop end expression must be an integer, found `{}`",
                    end_ty.describe()
                ),
            ));
        }
        let start_tmp = self.temp("for_start");
        let end_tmp = self.temp("for_end");
        self.line(depth, &format!("let {start_tmp}: i32 = ({start_code});"));
        self.line(depth, &format!("let {end_tmp}: i32 = ({end_code});"));
        self.line(depth, &format!("{var_path} = {start_tmp};"));
        let (cmp, step_back) = if downto {
            (">=", "wrapping_sub")
        } else {
            ("<=", "wrapping_add")
        };
        self.line(depth, &format!("if {start_tmp} {cmp} {end_tmp} {{"));
        let slice_start = format!("((({start_tmp}) as i64) - ({base}i64)) as usize");
        let slice_end = format!("((({end_tmp}) as i64) - ({base}i64)) as usize");
        let method = if source_is_char {
            "write_bytes"
        } else {
            "write_i32_bytes"
        };
        self.line(
            depth + 1,
            &format!(
                "{file_path}.{method}(&{source_path}[{slice_start}..={slice_end}]);"
            ),
        );
        self.line(
            depth + 1,
            &format!("{var_path} = ({end_tmp}).{step_back}(1);"),
        );
        self.line(depth, "}");
        Ok(true)
    }

    fn emit_case(
        &mut self,
        selector: &Expr,
        arms: &[web2rust_pascal::CaseArm],
        otherwise: Option<&Stmt>,
        depth: usize,
    ) -> Result<(), Diagnostic> {
        let (selector_code, selector_ty) = self.emit_expr(selector)?;
        let selector_ty = self.case_selector_type(&selector_ty, selector.span)?;
        let rust_ty = self.rust_type(&selector_ty, selector.span)?;
        let case_tmp = self.temp("case");
        self.line(
            depth,
            &format!("let {case_tmp}: {rust_ty} = {selector_code};"),
        );
        if arms.is_empty() && otherwise.is_none() {
            return Ok(());
        }
        let mut branches: Vec<(String, Option<Vec<String>>, &Stmt)> = Vec::new();
        for arm in arms {
            let (condition, patterns) =
                self.case_arm_condition_and_patterns(&case_tmp, &selector_ty, &arm.labels)?;
            branches.push((condition, patterns, &arm.body));
        }
        // The WEB/Pascal sources use dense integer case labels heavily;
        // emitting a Rust `match` lets LLVM build a jump table instead of a
        // long linear if/else comparison chain.
        if !branches.is_empty() && branches.iter().all(|(_, patterns, _)| patterns.is_some()) {
            self.line(depth, &format!("match {case_tmp} {{"));
            for (_, patterns, body) in branches {
                let patterns = patterns.expect("all arms checked above").join(" | ");
                self.line(depth + 1, &format!("{patterns} => {{"));
                self.emit_stmt(body, depth + 2)?;
                self.line(depth + 1, "}");
            }
            if let Some(otherwise) = otherwise {
                self.line(depth + 1, "_ => {");
                self.emit_stmt(otherwise, depth + 2)?;
                self.line(depth + 1, "}");
            } else {
                self.line(depth + 1, "_ => {}");
            }
            self.line(depth, "}");
            return Ok(());
        }
        let mut first = true;
        for (condition, _, body) in branches {
            if first {
                self.line(depth, &format!("if {condition} {{"));
                first = false;
            } else {
                self.line(depth, &format!("}} else if {condition} {{"));
            }
            self.emit_stmt(body, depth + 1)?;
        }
        if let Some(otherwise) = otherwise {
            if first {
                self.line(depth, "{");
            } else {
                self.line(depth, "} else {");
            }
            self.emit_stmt(otherwise, depth + 1)?;
            self.line(depth, "}");
        } else if !first {
            self.line(depth, "}");
        }
        Ok(())
    }

    fn case_selector_type(&self, ty: &Type, span: Span) -> Result<Type, Diagnostic> {
        if ty.is_integer() || matches!(ty, Type::Char | Type::Boolean) {
            let simplified = match ty {
                Type::IntegerRange { .. } => Type::Integer,
                other => other.clone(),
            };
            Ok(simplified)
        } else {
            Err(self.type_error(
                span,
                format!(
                    "case selector must be an ordinal value, found `{}`",
                    ty.describe()
                ),
            ))
        }
    }

    fn case_arm_condition_and_patterns(
        &mut self,
        selector_tmp: &str,
        selector_ty: &Type,
        labels: &[CaseLabel],
    ) -> Result<(String, Option<Vec<String>>), Diagnostic> {
        let mut parts = Vec::new();
        let mut patterns = Some(Vec::new());
        for label in labels {
            match label {
                CaseLabel::Value(expr) => {
                    let (code, ty) = self.emit_expr(expr)?;
                    let condition_code =
                        self.coerce_comparison(selector_tmp, selector_ty, &code, &ty, expr.span)?;
                    parts.push(format!("({selector_tmp} == {condition_code})"));
                    if let Some(existing) = patterns.as_mut() {
                        if let Some(pattern) = case_value_pattern(&code, selector_ty, &ty) {
                            existing.push(pattern);
                        } else {
                            patterns = None;
                        }
                    }
                }
                CaseLabel::Range { low, high } => {
                    let (low_code, low_ty) = self.emit_expr(low)?;
                    let (high_code, high_ty) = self.emit_expr(high)?;
                    let low_code = self.coerce_comparison(
                        selector_tmp,
                        selector_ty,
                        &low_code,
                        &low_ty,
                        low.span,
                    )?;
                    let high_code = self.coerce_comparison(
                        selector_tmp,
                        selector_ty,
                        &high_code,
                        &high_ty,
                        high.span,
                    )?;
                    parts.push(format!(
                        "(({selector_tmp} >= {low_code}) && ({selector_tmp} <= {high_code}))"
                    ));
                    // Range patterns are uncommon in the WEB programs; keep
                    // the existing comparison path for them for now.
                    patterns = None;
                }
            }
        }
        if parts.is_empty() {
            return Err(Diagnostic::new("empty case label list", Span::default()));
        }
        Ok((parts.join(" || "), patterns))
    }

    fn coerce_comparison(
        &self,
        selector_tmp: &str,
        selector_ty: &Type,
        label_code: &str,
        label_ty: &Type,
        span: Span,
    ) -> Result<String, Diagnostic> {
        let _ = selector_tmp;
        if compatible(selector_ty, label_ty) || compatible(label_ty, selector_ty) {
            return Ok(format!("({label_code})"));
        }
        // Tangle compares character constants with integer codes now and
        // then (`next_control = "("` in the source becomes a numeric code,
        // but a few checks use a quoted character).  Normalise those.
        if selector_ty.is_integer() && matches!(label_ty, Type::Char) {
            return Ok(format!("(({label_code}) as i32)"));
        }
        if matches!(selector_ty, Type::Char) && label_ty.is_integer() {
            return Ok(format!("(({label_code}) as u8)"));
        }
        Err(self.type_error(
            span,
            format!(
                "case label of type `{}` does not match selector type `{}`",
                label_ty.describe(),
                selector_ty.describe()
            ),
        ))
    }

    // ------------------------------------------------------------------
    // CFG lowering for routines containing goto
    // ------------------------------------------------------------------

    fn capture_simple_stmt(&mut self, statement: &Stmt) -> Result<String, Diagnostic> {
        let saved = std::mem::take(&mut self.out);
        let result = self.emit_stmt(statement, 0);
        let captured = std::mem::replace(&mut self.out, saved);
        result?;
        Ok(captured)
    }

    fn emit_cfg(&mut self, body: &[Stmt], block: &Block, depth: usize) -> Result<(), Diagnostic> {
        let mut cfg = Cfg::default();
        let end = cfg.alloc();
        cfg.fill(end, "break;".to_owned());
        let mut trampolines: HashMap<u32, usize> = HashMap::new();
        for label in declared_labels(block) {
            let id = cfg.alloc();
            trampolines.insert(label, id);
        }
        self.active_labels = Some(trampolines.clone());
        let entry = self.cfg_compile_list(body, end, &mut cfg)?;
        self.active_labels = None;
        for id in trampolines.values().copied() {
            if cfg.states[id].is_none() {
                cfg.fill(id, format!("__pc = {end};"));
            }
        }
        coalesce_cfg_chains(&mut cfg, entry);
        inline_case_match_targets(&mut cfg, entry);
        inline_single_reference_targets(&mut cfg, entry);
        inline_small_shared_targets(&mut cfg, entry);
        let single_state = single_state_cfg_body(&cfg, entry);
        for declaration in &cfg.prelude {
            self.line(depth, declaration);
        }
        if let Some(body) = single_state {
            for line in body {
                self.line(depth, &line);
            }
            return Ok(());
        }
        wrap_self_loop_states(&mut cfg);
        self.line(depth, &format!("let mut __pc: usize = {entry};"));
        self.line(depth, "loop {");
        self.line(depth + 1, "match __pc {");
        for (id, state) in cfg.states.iter().enumerate() {
            let Some(code) = state else {
                continue;
            };
            self.line(depth + 2, &format!("{id} => {{"));
            if code.trim().is_empty() {
                self.line(depth + 3, "break;");
            } else {
                for line in code.lines() {
                    let trimmed = line.trim_end();
                    if trimmed.is_empty() {
                        continue;
                    }
                    self.line(depth + 3, trimmed.trim_start());
                }
            }
            self.line(depth + 2, "}");
        }
        self.line(depth + 1, "_ => unreachable!(),");
        self.line(depth + 1, "}");
        self.line(depth, "}");
        Ok(())
    }

    fn cfg_compile_list(
        &mut self,
        statements: &[Stmt],
        next: usize,
        cfg: &mut Cfg,
    ) -> Result<usize, Diagnostic> {
        let mut continuation = next;
        for statement in statements.iter().rev() {
            continuation = self.cfg_compile_stmt(statement, continuation, cfg)?;
        }
        Ok(continuation)
    }

    fn cfg_simple_state(&mut self, code: &str, next: usize, cfg: &mut Cfg) -> usize {
        let id = cfg.alloc();
        let mut text = String::new();
        let trimmed = code.trim();
        if !trimmed.is_empty() {
            text.push_str(trimmed);
            if !trimmed.ends_with(';') {
                text.push(';');
            }
            text.push(' ');
        }
        let _ = write!(text, "__pc = {next};");
        cfg.fill(id, text);
        id
    }

    fn cfg_compile_stmt(
        &mut self,
        statement: &Stmt,
        next: usize,
        cfg: &mut Cfg,
    ) -> Result<usize, Diagnostic> {
        if matches!(statement.kind, StmtKind::Empty) {
            return Ok(next);
        }
        // Structured statements without labels or gotos can keep their native
        // Rust `if`/`while`/`for`/`match` lowering even inside a routine that
        // needs the CFG state machine elsewhere.  Previously all control flow
        // in such a routine was flattened into one PC dispatch per basic block.
        if !stmt_has_goto_or_label(statement) {
            let code = self.capture_simple_stmt(statement)?;
            return Ok(self.cfg_simple_state(&code, next, cfg));
        }
        match &statement.kind {
            StmtKind::Empty => Ok(next),
            StmtKind::Compound(body) => self.cfg_compile_list(body, next, cfg),
            StmtKind::Assign { .. } | StmtKind::Call(_) => {
                let code = self.capture_simple_stmt(statement)?;
                Ok(self.cfg_simple_state(&code, next, cfg))
            }
            StmtKind::If {
                condition,
                then_branch,
                else_branch,
            } => {
                let condition_code = self.emit_condition(condition, "if condition")?;
                let then_entry = self.cfg_compile_stmt(then_branch, next, cfg)?;
                let else_entry = match else_branch {
                    Some(branch) => self.cfg_compile_stmt(branch, next, cfg)?,
                    None => next,
                };
                let id = cfg.alloc();
                cfg.fill(
                    id,
                    format!(
                        "if {condition_code} {{ __pc = {then_entry}; }} else {{ __pc = {else_entry}; }}"
                    ),
                );
                Ok(id)
            }
            StmtKind::While { condition, body } => {
                let cond_id = cfg.alloc();
                let body_entry = self.cfg_compile_stmt(body, cond_id, cfg)?;
                let condition_code = self.emit_condition(condition, "while condition")?;
                cfg.fill(
                    cond_id,
                    format!(
                        "if {condition_code} {{ __pc = {body_entry}; }} else {{ __pc = {next}; }}"
                    ),
                );
                Ok(cond_id)
            }
            StmtKind::Repeat { body, condition } => {
                let cond_id = cfg.alloc();
                let body_entry = self.cfg_compile_list(body, cond_id, cfg)?;
                let condition_code = self.emit_condition(condition, "until condition")?;
                cfg.fill(
                    cond_id,
                    format!(
                        "if {condition_code} {{ __pc = {next}; }} else {{ __pc = {body_entry}; }}"
                    ),
                );
                Ok(body_entry)
            }
            StmtKind::For {
                variable,
                start,
                end,
                downto,
                body,
            } => {
                let (var_path, var_ty) = self.emit_simple_variable(variable)?;
                if !var_ty.is_integer() {
                    return Err(self.type_error(
                        variable.span,
                        format!(
                            "for-loop variable must be an integer, found `{}`",
                            var_ty.describe()
                        ),
                    ));
                }
                let (start_code, start_ty) = self.emit_expr(start)?;
                if !start_ty.is_integer() {
                    return Err(self.type_error(
                        start.span,
                        format!(
                            "for-loop start expression must be an integer, found `{}`",
                            start_ty.describe()
                        ),
                    ));
                }
                let (end_code, end_ty) = self.emit_expr(end)?;
                if !end_ty.is_integer() {
                    return Err(self.type_error(
                        end.span,
                        format!(
                            "for-loop end expression must be an integer, found `{}`",
                            end_ty.describe()
                        ),
                    ));
                }
                let end_tmp = self.temp("for_end");
                cfg.prelude.push(format!("let mut {end_tmp}: i32 = 0;"));
                let cond_id = cfg.alloc();
                let inc_id = cfg.alloc();
                let body_entry = self.cfg_compile_stmt(body, inc_id, cfg)?;
                let (cmp, step) = if *downto {
                    (">=", "wrapping_sub")
                } else {
                    ("<=", "wrapping_add")
                };
                cfg.fill(
                    inc_id,
                    format!("{var_path} = ({var_path}).{step}(1); __pc = {cond_id};"),
                );
                cfg.fill(
                    cond_id,
                    format!(
                        "if ({var_path}) {cmp} {end_tmp} {{ __pc = {body_entry}; }} else {{ __pc = {next}; }}"
                    ),
                );
                let init_id = cfg.alloc();
                cfg.fill(
                    init_id,
                    format!(
                        "{var_path} = ({start_code}); {end_tmp} = ({end_code}); __pc = {cond_id};"
                    ),
                );
                Ok(init_id)
            }
            StmtKind::Case {
                selector,
                arms,
                otherwise,
            } => {
                let (selector_code, selector_ty) = self.emit_expr(selector)?;
                let selector_ty = self.case_selector_type(&selector_ty, selector.span)?;
                let rust_ty = self.rust_type(&selector_ty, selector.span)?;
                let mut arm_entries = Vec::new();
                for arm in arms {
                    let entry = self.cfg_compile_stmt(&arm.body, next, cfg)?;
                    let (condition, patterns) = self.case_arm_condition_and_patterns(
                        "__case_selector",
                        &selector_ty,
                        &arm.labels,
                    )?;
                    arm_entries.push((condition, patterns, entry));
                }
                let otherwise_entry = match otherwise {
                    Some(otherwise) => self.cfg_compile_stmt(otherwise, next, cfg)?,
                    None => next,
                };
                let case_tmp = self.temp("case");
                if arm_entries.is_empty() {
                    let id = cfg.alloc();
                    cfg.fill(
                        id,
                        format!(
                            "let {case_tmp}: {rust_ty} = {selector_code}; __pc = {otherwise_entry};"
                        ),
                    );
                    return Ok(id);
                }
                // The condition strings above refer to a placeholder name;
                // replace it with the actual temporary bound once per state.
                if arm_entries
                    .iter()
                    .all(|(_, patterns, _)| patterns.is_some())
                {
                    let mut code = format!(
                        "let {case_tmp}: {rust_ty} = {selector_code}; __pc = match {case_tmp} {{\n"
                    );
                    for (_, patterns, entry) in arm_entries {
                        let patterns = patterns.expect("all arms checked above").join(" | ");
                        let _ = writeln!(code, "    {patterns} => {entry},");
                    }
                    let _ = writeln!(code, "    _ => {otherwise_entry},");
                    code.push_str("};");
                    let id = cfg.alloc();
                    cfg.fill(id, code);
                    return Ok(id);
                }
                let bindings: Vec<(String, usize)> = arm_entries
                    .into_iter()
                    .map(|(condition, _, entry)| {
                        (condition.replace("__case_selector", &case_tmp), entry)
                    })
                    .collect();
                let mut expression = format!("{otherwise_entry}");
                // Build nested else-if from the back.
                for (condition, entry) in bindings.iter().rev() {
                    expression = format!("if {condition} {{ {entry} }} else {{ {expression} }}");
                }
                let id = cfg.alloc();
                cfg.fill(
                    id,
                    format!("let {case_tmp}: {rust_ty} = {selector_code}; __pc = {expression};"),
                );
                Ok(id)
            }
            StmtKind::Labeled { label, statement } => {
                let inner = self.cfg_compile_stmt(statement, next, cfg)?;
                let label_id = self.cfg_label_trampoline(label);
                match label_id {
                    Some(id) => {
                        cfg.fill(id, format!("__pc = {inner};"));
                        Ok(id)
                    }
                    None => Err(self.type_error(
                        label.span,
                        format!("internal error: label {} was not preallocated", label.value),
                    )),
                }
            }
            StmtKind::Goto(label) => {
                let trampoline = match self.cfg_label_trampoline(label) {
                    Some(trampoline) => trampoline,
                    None => {
                        let nonlocal = self.current_routine.is_some()
                            && declared_labels(&self.analysis.program.block)
                                .contains(&label.value);
                        let message = if nonlocal {
                            format!(
                                "non-local `goto {}` is not supported: label {} is declared in \
                                 the program block, not in this routine; this Rust backend only \
                                 lowers gotos within one routine (adapt the source with a \
                                 change file or restructure the control flow)",
                                label.value, label.value
                            )
                        } else {
                            format!("`goto {}` targets an undeclared label", label.value)
                        };
                        return Err(self.type_error(statement.span, message));
                    }
                };
                let id = cfg.alloc();
                cfg.fill(id, format!("__pc = {trampoline};"));
                Ok(id)
            }
        }
    }

    fn cfg_label_trampoline(&self, label: &Label) -> Option<usize> {
        self.active_labels
            .as_ref()
            .and_then(|map| map.get(&label.value).copied())
    }

    // ------------------------------------------------------------------
    // Designators and lvalues
    // ------------------------------------------------------------------

    fn try_simple_variable(&self, ident: &Ident) -> Option<(String, Type)> {
        if let Some(routine_index) = self.current_routine {
            let routine = &self.analysis.routines[routine_index];
            if let Some(&index) = routine.param_index.get(&ident.name) {
                let param = &routine.params[index];
                let base = Self::param_name(&param.name);
                let path = if param.by_ref {
                    format!("(*{base})")
                } else {
                    base
                };
                return Some((path, param.ty.clone()));
            }
            if let Some(&index) = routine.local_index.get(&ident.name) {
                let local = &routine.locals[index];
                return Some((Self::local_name(&local.name), local.ty.clone()));
            }
            if let Some(ret) = &routine.return_type
                && ident.name == routine.decl.name.name
            {
                return Some(("__ret".to_owned(), ret.clone()));
            }
        }
        if let Some((_, global)) = self.analysis.global(&ident.name) {
            return Some((
                format!("self.{}", Self::field_name(&global.name)),
                global.ty.clone(),
            ));
        }
        None
    }

    fn emit_simple_variable(&mut self, ident: &Ident) -> Result<(String, Type), Diagnostic> {
        self.try_simple_variable(ident).ok_or_else(|| {
            self.type_error(
                ident.span,
                format!("undefined variable `{}`", ident.spelling),
            )
        })
    }

    /// Resolve an actual argument for a `var` parameter.  Unlike a plain
    /// assignment target this may be a file variable (Tangle passes its
    /// input file by reference to `input_ln`); copy-in/copy-out in the
    /// caller preserves the update even for shared handles.
    fn emit_var_argument(&mut self, expr: &Expr) -> Result<(String, Type), Diagnostic> {
        let ExprKind::Designator(designator) = &expr.kind else {
            return Err(self.type_error(
                expr.span,
                "a `var` parameter requires a variable, array element, or record field",
            ));
        };
        let place = self.emit_designator(designator, false)?;
        if matches!(designator.selectors.last(), Some(Selector::Deref)) {
            return Err(self.type_error(
                expr.span,
                "the file buffer `f^` cannot be passed to a `var` parameter",
            ));
        }
        let WriteForm::Direct(path) = place.write else {
            return Err(self.type_error(
                expr.span,
                "a `var` parameter requires a plain variable, array element, or record field",
            ));
        };
        Ok((path, place.ty))
    }

    fn emit_lvalue(&mut self, expr: &Expr) -> Result<Place, Diagnostic> {
        let ExprKind::Designator(designator) = &expr.kind else {
            return Err(self.type_error(
                expr.span,
                "left side of an assignment must be a variable, array element, or record field",
            ));
        };
        let place = self.emit_designator(designator, false)?;
        if place.ty.is_file() {
            return Err(self.type_error(expr.span, "file variables cannot be assigned directly"));
        }
        if matches!(designator.selectors.last(), Some(Selector::Deref))
            && matches!(place.write, WriteForm::Direct(_))
        {
            return Err(self.type_error(
                expr.span,
                "the file buffer `f^` cannot be assigned (use `get(f)` or `read`)",
            ));
        }
        Ok(place)
    }

    fn emit_designator(
        &mut self,
        designator: &Designator,
        allow_constant: bool,
    ) -> Result<Place, Diagnostic> {
        if allow_constant
            && designator.selectors.is_empty()
            && let Some(value) = self.analysis.constants.get(&designator.name.name)
        {
            let read = format!("({value}i32)");
            return Ok(Place {
                write: WriteForm::Direct(read.clone()),
                read,
                ty: Type::Integer,
                buffer_file: None,
            });
        }
        let (base_path, base_ty) = self.emit_simple_variable(&designator.name)?;
        let mut place = Place {
            read: base_path.clone(),
            ty: base_ty,
            write: WriteForm::Direct(base_path),
            buffer_file: None,
        };
        let mut selector_index = 0usize;
        while selector_index < designator.selectors.len() {
            let selector = &designator.selectors[selector_index];
            match selector {
                Selector::Index(index) => {
                    let (base, element) = match &place.ty {
                        Type::Array {
                            base, element, ..
                        }
                        | Type::DynamicArray {
                            base, element, ..
                        } => (*base, (**element).clone()),
                        other => {
                            return Err(self.type_error(
                                index.span,
                                format!(
                                    "cannot index a value of type `{}` (only arrays can be indexed)",
                                    other.describe()
                                ),
                            ));
                        }
                    };
                    let (index_code, index_ty) = self.emit_expr(index)?;
                    if !index_ty.is_ordinal() {
                        return Err(self.type_error(
                            index.span,
                            format!(
                                "array index must be an ordinal value, found `{}`",
                                index_ty.describe()
                            ),
                        ));
                    }
                    let index_usize = format!("((({index_code}) as i64) - ({base}i64)) as usize");
                    let parent_write = match &place.write {
                        WriteForm::Direct(path) => Some(path.clone()),
                        _ => None,
                    };
                    if self.analysis.unchecked_array_index
                        && !matches!(element, Type::File(_))
                        && let Some(write_parent) = parent_write
                    {
                        let read_parent = place.read.clone();
                        let new_read = format!("(*Self::__index({index_usize}, &{read_parent}))");
                        let new_write =
                            format!("(*Self::__index_mut({index_usize}, &mut {write_parent}))");
                        place.read = new_read;
                        place.write = WriteForm::Direct(new_write);
                    } else {
                        let new_read = format!("{}[{index_usize}]", place.read);
                        place.write = WriteForm::Direct(new_read.clone());
                        place.read = new_read;
                    }
                    place.ty = element;
                    place.buffer_file = None;
                    selector_index += 1;
                }
                Selector::Field(field) => match place.ty.clone() {
                    Type::Record { fields, .. } => {
                        let Some(record_field) =
                            fields.iter().find(|candidate| candidate.name == field.name)
                        else {
                            return Err(self.type_error(
                                field.span,
                                format!("record has no field named `{}`", field.spelling),
                            ));
                        };
                        let new_read = format!("{}.f_{}", place.read, record_field.name);
                        if let WriteForm::Direct(path) = &mut place.write {
                            *path = format!("{path}.f_{}", record_field.name);
                        } else {
                            place.write = WriteForm::Direct(new_read.clone());
                        }
                        place.read = new_read;
                        place.ty = record_field.ty.clone();
                        place.buffer_file = None;
                        selector_index += 1;
                    }
                    Type::VariantRecord { name } => {
                        let consumed = self.consume_variant_fields(
                            &mut place,
                            &name,
                            &designator.selectors[selector_index..],
                            field,
                        )?;
                        selector_index += consumed;
                    }
                    other => {
                        return Err(self.type_error(
                                field.span,
                                format!(
                                    "cannot select field `{}` from a value of type `{}` (only records have fields)",
                                    field.spelling,
                                    other.describe()
                                ),
                            ));
                    }
                },
                Selector::Deref => {
                    let Type::File(element) = place.ty.clone() else {
                        return Err(self.type_error(
                            designator.span,
                            format!(
                                "`^` can only be applied to a file variable, found `{}`",
                                place.ty.describe()
                            ),
                        ));
                    };
                    let file = place.read.clone();
                    let element = *element;
                    if matches!(element, Type::Char) {
                        place.read = format!("{file}.peek()");
                        place.ty = Type::Char;
                        place.write = WriteForm::BufferField {
                            file: file.clone(),
                            offset: 0,
                            ty: Type::Char,
                        };
                    } else {
                        place.read = self.emit_buffer_read(&file, 0, &element)?;
                        place.ty = element.clone();
                        place.write = WriteForm::BufferWhole {
                            file: file.clone(),
                            ty: element,
                        };
                    }
                    place.buffer_file = Some(file);
                    selector_index += 1;
                }
            }
        }
        Ok(place)
    }

    fn consume_variant_fields(
        &mut self,
        place: &mut Place,
        record_name: &str,
        selectors: &[Selector],
        first: &Ident,
    ) -> Result<usize, Diagnostic> {
        let info = self
            .analysis
            .variant_records
            .iter()
            .find(|info| info.name == record_name)
            .cloned()
            .ok_or_else(|| {
                self.type_error(
                    first.span,
                    format!("internal error: missing layout for variant record `{record_name}`"),
                )
            })?;
        let mut path = vec![first.name.clone()];
        let mut consumed = 1usize;
        while consumed < selectors.len() {
            let Selector::Field(next) = &selectors[consumed] else {
                break;
            };
            let mut candidate = path.clone();
            candidate.push(next.name.clone());
            if info.members.iter().any(|member| member.path == candidate) {
                path = candidate;
                consumed += 1;
            } else {
                break;
            }
        }
        let Some(member) = info.members.iter().find(|member| member.path == path) else {
            return Err(self.type_error(
                first.span,
                format!(
                    "variant record `{record_name}` has no field named `{}`",
                    first.spelling
                ),
            ));
        };
        let suffix = member.path.join("_");
        if let Some(file) = place.buffer_file.clone() {
            place.read = self.emit_buffer_read(&file, member.offset, &member.ty)?;
            place.write = WriteForm::BufferField {
                file: file.clone(),
                offset: member.offset,
                ty: member.ty.clone(),
            };
            place.ty = member.ty.clone();
        } else {
            let receiver = place.read.clone();
            place.read = format!("{receiver}.get_{suffix}()");
            place.write = WriteForm::Setter {
                receiver,
                method: format!("set_{suffix}"),
            };
            place.ty = member.ty.clone();
            place.buffer_file = None;
        }
        Ok(consumed)
    }

    fn type_byte_width(&self, ty: &Type) -> Option<usize> {
        Some(match ty {
            Type::Integer => 4,
            Type::Real => 8,
            Type::Char | Type::Boolean => 1,
            Type::IntegerRange { lo, hi } => {
                if *lo >= 0 && *hi <= 255 {
                    1
                } else if (*lo >= 0 && *hi <= 65535) || (*lo >= -32768 && *hi <= 32767) {
                    2
                } else {
                    4
                }
            }
            Type::Record { fields, .. } => {
                let mut total = 0usize;
                for field in fields {
                    total += self.type_byte_width(&field.ty)?;
                }
                total
            }
            Type::VariantRecord { name } => self
                .analysis
                .variant_records
                .iter()
                .find(|info| &info.name == name)
                .map(|info| info.size)?,
            Type::Array { len, element, .. } => len * self.type_byte_width(element)?,
            Type::DynamicArray { .. } => return None,
            Type::File(_) => return None,
        })
    }

    fn range_is_signed(lo: i64, _hi: i64) -> bool {
        lo < 0
    }

    fn emit_buffer_read(&self, file: &str, offset: usize, ty: &Type) -> Result<String, Diagnostic> {
        Ok(match ty {
            Type::Char => format!("{file}.peek_buffer_u8({offset})"),
            Type::Boolean => format!("({file}.peek_buffer_u8({offset}) != 0)"),
            Type::Integer => format!("{file}.peek_buffer_i32({offset})"),
            Type::Real => format!("{file}.peek_buffer_f64({offset})"),
            Type::IntegerRange { lo, hi } => {
                let width = self.type_byte_width(ty).unwrap_or(4);
                match (width, Self::range_is_signed(*lo, *hi)) {
                    (1, false) => format!("({file}.peek_buffer_u8({offset}) as i32)"),
                    (1, true) => format!("({file}.peek_buffer_u8({offset}) as i8 as i32)"),
                    (2, false) => format!("({file}.peek_buffer_u16({offset}) as i32)"),
                    (2, true) => format!("({file}.peek_buffer_i16({offset}) as i32)"),
                    (_, false) => format!("({file}.peek_buffer_u32({offset}) as i32)"),
                    (_, true) => format!("{file}.peek_buffer_i32({offset})"),
                }
            }
            Type::Record { name, .. } | Type::VariantRecord { name } => {
                let width = self.type_byte_width(ty).unwrap_or(8);
                if width > 8 {
                    return Err(Diagnostic::new(
                        "file buffer record is wider than eight bytes",
                        Span::default(),
                    ));
                }
                format!(
                    "{name}::from_bytes(&{file}.peek_buffer_bytes({offset}, {width})[..{width}])"
                )
            }
            other => {
                return Err(Diagnostic::new(
                    format!(
                        "cannot read `{}` from a typed file buffer",
                        other.describe()
                    ),
                    Span::default(),
                ));
            }
        })
    }

    fn emit_buffer_write(
        &mut self,
        file: &str,
        offset: usize,
        ty: &Type,
        value_code: &str,
        depth: usize,
    ) -> Result<(), Diagnostic> {
        let line = match ty {
            Type::Char | Type::Boolean => {
                format!("{file}.set_buffer_u8({offset}, ({value_code}) as u8);")
            }
            Type::Integer => format!("{file}.set_buffer_i32({offset}, {value_code});"),
            Type::Real => format!("{file}.set_buffer_f64({offset}, {value_code});"),
            Type::IntegerRange { lo, hi } => {
                let width = self.type_byte_width(ty).unwrap_or(4);
                match (width, Self::range_is_signed(*lo, *hi)) {
                    (1, false) => {
                        format!("{file}.set_buffer_u8({offset}, ({value_code}) as u8);")
                    }
                    (1, true) => {
                        format!("{file}.set_buffer_u8({offset}, ({value_code}) as i8 as u8);")
                    }
                    (2, false) => {
                        format!("{file}.set_buffer_u16({offset}, ({value_code}) as u16);")
                    }
                    (2, true) => {
                        format!("{file}.set_buffer_u16({offset}, ({value_code}) as i16 as u16);")
                    }
                    (_, false) => {
                        format!("{file}.set_buffer_u32({offset}, ({value_code}) as u32);")
                    }
                    (_, true) => format!("{file}.set_buffer_i32({offset}, {value_code});"),
                }
            }
            Type::Record { .. } | Type::VariantRecord { .. } => {
                format!("{file}.set_buffer_bytes({offset}, &({value_code}).to_bytes());")
            }
            other => {
                return Err(Diagnostic::new(
                    format!("cannot write `{}` to a typed file buffer", other.describe()),
                    Span::default(),
                ));
            }
        };
        self.line(depth, &line);
        Ok(())
    }

    // ------------------------------------------------------------------
    // Expressions
    // ------------------------------------------------------------------

    fn emit_condition(&mut self, expr: &Expr, context: &str) -> Result<String, Diagnostic> {
        let (code, ty) = self.emit_expr(expr)?;
        if !matches!(ty, Type::Boolean) {
            return Err(self.type_error(
                expr.span,
                format!(
                    "{context} must have type boolean, found `{}`",
                    ty.describe()
                ),
            ));
        }
        Ok(code)
    }

    /// Emit an expression, returning Rust code and its resolved Pascal type.
    fn emit_expr(&mut self, expr: &Expr) -> Result<(String, Type), Diagnostic> {
        match &expr.kind {
            ExprKind::Integer(value) => {
                if *value < i32::MIN as i64 || *value > i32::MAX as i64 {
                    return Err(self.type_error(
                        expr.span,
                        format!("integer literal `{value}` does not fit in a 32-bit integer"),
                    ));
                }
                Ok((format!("({value}i32)"), Type::Integer))
            }
            ExprKind::Real(value) => Ok((format!("({value:?}f64)"), Type::Real)),
            ExprKind::Char(byte) => Ok((format!("0x{byte:02x}u8"), Type::Char)),
            ExprKind::Boolean(value) => Ok((
                if *value { "true" } else { "false" }.to_owned(),
                Type::Boolean,
            )),
            ExprKind::String(_) => Err(self.type_error(
                expr.span,
                "string literals are only supported as arguments to write/writeln/fail in this subset",
            )),
            ExprKind::Designator(designator) => {
                if designator.selectors.is_empty() {
                    if let Some((path, ty)) = self.try_simple_variable(&designator.name) {
                        self.validate_value_designator(&path, &ty, designator.span)?;
                        return Ok((path, ty));
                    }
                    if let Some(value) = self.analysis.constants.get(&designator.name.name) {
                        return Ok((format!("({value}i32)"), Type::Integer));
                    }
                    if let Some(routine) = self.analysis.routine(&designator.name.name)
                        && routine.return_type.is_some() && routine.params.is_empty() {
                            return self.emit_routine_call(
                                &designator.name,
                                &[],
                                designator.span,
                            ).map(|(code, ty)| {
                                (
                                    code,
                                    ty.expect("function call has a return type"),
                                )
                            });
                        }
                    return Err(self.type_error(
                        designator.span,
                        format!("undefined variable `{}`", designator.name.spelling),
                    ));
                }
                let place = self.emit_designator(designator, false)?;
                self.validate_value_designator(&place.read, &place.ty, designator.span)?;
                Ok((place.read, place.ty))
            }
            ExprKind::Call { name, args } => {
                if let Some(result) = self.emit_builtin_function(name, args, expr.span)? {
                    Ok(result)
                } else {
                    let (code, ty) = self.emit_routine_call(name, args, expr.span)?;
                    match ty {
                        Some(ty) => Ok((code, ty)),
                        None => Err(self.type_error(
                            expr.span,
                            format!(
                                "`{}` is a procedure, not a function, and cannot be used as a value",
                                name.spelling
                            ),
                        )),
                    }
                }
            }
            ExprKind::Unary { op, operand } => {
                let (code, ty) = self.emit_expr(operand)?;
                match op {
                    UnaryOp::Plus | UnaryOp::Minus => {
                        if matches!(ty, Type::Real) {
                            let code = match op {
                                UnaryOp::Plus => format!("({code})"),
                                UnaryOp::Minus => format!("(-({code}))"),
                                UnaryOp::Not => unreachable!(),
                            };
                            return Ok((code, Type::Real));
                        }
                        if !ty.is_integer() {
                            return Err(self.type_error(
                                expr.span,
                                format!(
                                    "unary `{}` expects an integer, found `{}`",
                                    op.as_str(),
                                    ty.describe()
                                ),
                            ));
                        }
                        let code = match op {
                            UnaryOp::Plus => format!("({code})"),
                            UnaryOp::Minus => format!("(({code}).wrapping_neg())"),
                            UnaryOp::Not => unreachable!(),
                        };
                        Ok((code, Type::Integer))
                    }
                    UnaryOp::Not => {
                        if !matches!(ty, Type::Boolean) {
                            return Err(self.type_error(
                                expr.span,
                                format!("`not` expects a boolean, found `{}`", ty.describe()),
                            ));
                        }
                        Ok((format!("(!{code})"), Type::Boolean))
                    }
                }
            }
            ExprKind::Binary { op, left, right } => {
                self.emit_binary(*op, left, right, expr.span)
            }
        }
    }

    fn validate_value_designator(
        &self,
        path: &str,
        ty: &Type,
        span: Span,
    ) -> Result<(), Diagnostic> {
        if ty.is_file() {
            return Err(self.type_error(
                span,
                format!(
                    "file variable `{path}` cannot be used as a value; pass it to eof/eoln/read/reset/write",
                ),
            ));
        }
        if matches!(ty, Type::Array { .. }) {
            return Err(self.type_error(
                span,
                "array value used without an index (whole-array expressions are not supported)",
            ));
        }
        Ok(())
    }

    fn emit_binary(
        &mut self,
        op: BinaryOp,
        left: &Expr,
        right: &Expr,
        span: Span,
    ) -> Result<(String, Type), Diagnostic> {
        let (left_code, left_ty) = self.emit_expr(left)?;
        let (right_code, right_ty) = self.emit_expr(right)?;

        let numeric = |ty: &Type| ty.is_integer() || matches!(ty, Type::Real);
        if matches!(op, BinaryOp::Add | BinaryOp::Sub | BinaryOp::Mul)
            && numeric(&left_ty)
            && numeric(&right_ty)
        {
            if matches!(left_ty, Type::Real) || matches!(right_ty, Type::Real) {
                let left = if matches!(left_ty, Type::Real) {
                    format!("({left_code})")
                } else {
                    format!("(({left_code}) as f64)")
                };
                let right = if matches!(right_ty, Type::Real) {
                    format!("({right_code})")
                } else {
                    format!("(({right_code}) as f64)")
                };
                let symbol = match op {
                    BinaryOp::Add => "+",
                    BinaryOp::Sub => "-",
                    BinaryOp::Mul => "*",
                    _ => unreachable!(),
                };
                return Ok((format!("(({left}) {symbol} ({right}))"), Type::Real));
            }
            if !left_ty.is_integer() || !right_ty.is_integer() {
                return Err(self.type_error(
                    span,
                    format!(
                        "operator `{}` expects integer operands, found `{}` and `{}`",
                        op.as_str(),
                        left_ty.describe(),
                        right_ty.describe()
                    ),
                ));
            }
            let code = match op {
                BinaryOp::Add => format!("(({left_code}).wrapping_add({right_code}))"),
                BinaryOp::Sub => format!("(({left_code}).wrapping_sub({right_code}))"),
                BinaryOp::Mul => format!("(({left_code}).wrapping_mul({right_code}))"),
                _ => unreachable!(),
            };
            return Ok((code, Type::Integer));
        }

        if matches!(op, BinaryOp::RealDiv) {
            if !numeric(&left_ty) || !numeric(&right_ty) {
                return Err(self.type_error(
                    span,
                    format!(
                        "operator `/` expects numeric operands, found `{}` and `{}`",
                        left_ty.describe(),
                        right_ty.describe()
                    ),
                ));
            }
            let left = if matches!(left_ty, Type::Real) {
                format!("({left_code})")
            } else {
                format!("(({left_code}) as f64)")
            };
            let right = if matches!(right_ty, Type::Real) {
                format!("({right_code})")
            } else {
                format!("(({right_code}) as f64)")
            };
            return Ok((format!("(({left}) / ({right}))"), Type::Real));
        }

        if matches!(op, BinaryOp::Div | BinaryOp::Mod) {
            if !left_ty.is_integer() || !right_ty.is_integer() {
                return Err(self.type_error(
                    span,
                    format!(
                        "operator `{}` expects integer operands, found `{}` and `{}`",
                        op.as_str(),
                        left_ty.describe(),
                        right_ty.describe()
                    ),
                ));
            }
            let code = if matches!(op, BinaryOp::Div) {
                format!("(({left_code}) / ({right_code}))")
            } else {
                format!("(({left_code}) % ({right_code}))")
            };
            return Ok((code, Type::Integer));
        }

        if matches!(op, BinaryOp::And | BinaryOp::Or) {
            if !matches!(left_ty, Type::Boolean) || !matches!(right_ty, Type::Boolean) {
                return Err(self.type_error(
                    span,
                    format!(
                        "operator `{}` expects boolean operands, found `{}` and `{}`",
                        op.as_str(),
                        left_ty.describe(),
                        right_ty.describe()
                    ),
                ));
            }
            let symbol = if matches!(op, BinaryOp::And) {
                "&&"
            } else {
                "||"
            };
            return Ok((
                format!("(({left_code}) {symbol} ({right_code}))"),
                Type::Boolean,
            ));
        }

        // Relational operators.  Integer/character mixes are normalised to
        // integers; Pascal comparisons otherwise require matching types.
        let (left_cmp, right_cmp) = if (matches!(left_ty, Type::Real)
            || matches!(right_ty, Type::Real))
            && numeric(&left_ty)
            && numeric(&right_ty)
        {
            let left = if matches!(left_ty, Type::Real) {
                format!("({left_code})")
            } else {
                format!("(({left_code}) as f64)")
            };
            let right = if matches!(right_ty, Type::Real) {
                format!("({right_code})")
            } else {
                format!("(({right_code}) as f64)")
            };
            (left, right)
        } else if matches!(left_ty, Type::Char) && right_ty.is_integer() {
            (format!("(({left_code}) as i32)"), right_code)
        } else if left_ty.is_integer() && matches!(right_ty, Type::Char) {
            (left_code, format!("(({right_code}) as i32)"))
        } else if (left_ty.is_integer() && right_ty.is_integer())
            || (matches!(left_ty, Type::Char) && matches!(right_ty, Type::Char))
            || (matches!(left_ty, Type::Boolean) && matches!(right_ty, Type::Boolean))
        {
            (left_code, right_code)
        } else {
            return Err(self.type_error(
                span,
                format!(
                    "operator `{}` cannot compare `{}` with `{}`",
                    op.as_str(),
                    left_ty.describe(),
                    right_ty.describe()
                ),
            ));
        };
        let symbol = match op {
            BinaryOp::Equal => "==",
            BinaryOp::NotEqual => "!=",
            BinaryOp::Less => "<",
            BinaryOp::LessEqual => "<=",
            BinaryOp::Greater => ">",
            BinaryOp::GreaterEqual => ">=",
            _ => unreachable!(),
        };
        Ok((
            format!("(({left_cmp}) {symbol} ({right_cmp}))"),
            Type::Boolean,
        ))
    }

    fn emit_builtin_function(
        &mut self,
        name: &Ident,
        args: &[CallArg],
        span: Span,
    ) -> Result<Option<(String, Type)>, Diagnostic> {
        let callee = name.name.as_str();
        let value_args = |args: &[CallArg]| -> Result<(), Diagnostic> {
            for arg in args {
                if arg.width.is_some() || arg.precision.is_some() {
                    return Err(Diagnostic::new(
                        format!("width/precision formatting is not valid for `{callee}`"),
                        arg.span,
                    ));
                }
            }
            Ok(())
        };
        match callee {
            "chr" | "ord" | "abs" | "round" | "trunc" | "odd" => {
                value_args(args)?;
                if args.len() != 1 {
                    return Err(
                        self.type_error(span, format!("`{callee}` expects exactly one argument"))
                    );
                }
                let (code, ty) = self.emit_expr(&args[0].value)?;
                match callee {
                    "chr" => {
                        if !ty.is_integer() {
                            return Err(self.type_error(
                                args[0].span,
                                format!(
                                    "`chr` expects an integer argument, found `{}`",
                                    ty.describe()
                                ),
                            ));
                        }
                        Ok(Some((format!("(({code}) as u8)"), Type::Char)))
                    }
                    "ord" => {
                        if !ty.is_ordinal() {
                            return Err(self.type_error(
                                args[0].span,
                                format!(
                                    "`ord` expects an ordinal argument, found `{}`",
                                    ty.describe()
                                ),
                            ));
                        }
                        if matches!(ty, Type::Char) {
                            Ok(Some((format!("(({code}) as i32)"), Type::Integer)))
                        } else {
                            Ok(Some((code, Type::Integer)))
                        }
                    }
                    "abs" => {
                        if matches!(ty, Type::Real) {
                            return Ok(Some((format!("(({code}).abs())"), Type::Real)));
                        }
                        if !ty.is_integer() {
                            return Err(self.type_error(
                                args[0].span,
                                format!(
                                    "`abs` expects an integer argument, found `{}`",
                                    ty.describe()
                                ),
                            ));
                        }
                        Ok(Some((format!("(({code}).wrapping_abs())"), Type::Integer)))
                    }
                    "round" => {
                        if !matches!(ty, Type::Real) && !ty.is_integer() {
                            return Err(self.type_error(
                                args[0].span,
                                format!(
                                    "`round` expects a real or integer argument, found `{}`",
                                    ty.describe()
                                ),
                            ));
                        }
                        let as_f64 = if matches!(ty, Type::Real) {
                            format!("({code})")
                        } else {
                            format!("(({code}) as f64)")
                        };
                        Ok(Some((format!("{as_f64}.round() as i32"), Type::Integer)))
                    }
                    "trunc" => {
                        if !matches!(ty, Type::Real) && !ty.is_integer() {
                            return Err(self.type_error(
                                args[0].span,
                                format!(
                                    "`trunc` expects a real or integer argument, found `{}`",
                                    ty.describe()
                                ),
                            ));
                        }
                        if matches!(ty, Type::Real) {
                            Ok(Some((format!("({code}).trunc() as i32"), Type::Integer)))
                        } else {
                            Ok(Some((code, Type::Integer)))
                        }
                    }
                    "odd" => {
                        if !ty.is_integer() {
                            return Err(self.type_error(
                                args[0].span,
                                format!(
                                    "`odd` expects an integer argument, found `{}`",
                                    ty.describe()
                                ),
                            ));
                        }
                        Ok(Some((format!("((({code}) & 1) != 0)"), Type::Boolean)))
                    }
                    _ => unreachable!(),
                }
            }
            "eof" | "eoln" => {
                value_args(args)?;
                if args.len() != 1 {
                    return Err(self.type_error(
                        span,
                        format!("`{callee}` expects exactly one file argument"),
                    ));
                }
                let target = self.expect_file_target(&args[0].value, callee)?;
                match target {
                    WriteTarget::File(path) => {
                        if callee == "eof" {
                            let width = self
                                .file_element_type(&args[0].value)
                                .map(|ty| self.file_element_width(&ty))
                                .unwrap_or(1);
                            if width > 1 {
                                return Ok(Some((
                                    format!("{path}.eof_element({width})"),
                                    Type::Boolean,
                                )));
                            }
                        }
                        Ok(Some((format!("{path}.{callee}()"), Type::Boolean)))
                    }
                    WriteTarget::Stdout => Err(self.type_error(
                        args[0].value.span,
                        format!("`{callee}` cannot be applied to standard output"),
                    )),
                    WriteTarget::Stderr => Err(self.type_error(
                        args[0].value.span,
                        format!("`{callee}` cannot be applied to standard error"),
                    )),
                }
            }
            "erstat" => {
                value_args(args)?;
                if args.len() != 1 {
                    return Err(self.type_error(span, "`erstat` expects exactly one file argument"));
                }
                let target = self.expect_file_target(&args[0].value, "erstat")?;
                match target {
                    WriteTarget::File(path) => {
                        Ok(Some((format!("{path}.erstat()"), Type::Integer)))
                    }
                    _ => Err(self.type_error(
                        args[0].value.span,
                        "`erstat` requires a Pascal file variable",
                    )),
                }
            }
            "curpos" | "cur_pos" => {
                value_args(args)?;
                if args.len() != 1 {
                    return Err(self.type_error(
                        span,
                        format!("`{callee}` expects exactly one file argument"),
                    ));
                }
                let target = self.expect_file_target(&args[0].value, callee)?;
                match target {
                    WriteTarget::File(path) => {
                        Ok(Some((format!("{path}.cur_pos()"), Type::Integer)))
                    }
                    _ => Err(self.type_error(
                        args[0].value.span,
                        format!("`{callee}` requires a Pascal input file variable"),
                    )),
                }
            }
            "host_option_bool"
            | "host_option_int"
            | "host_option_real"
            | "hostoptionbool"
            | "hostoptionint"
            | "hostoptionreal" => {
                value_args(args)?;
                if args.len() != 1 {
                    return Err(self
                        .type_error(span, format!("`{callee}` expects exactly one option name")));
                }
                let name = match &args[0].value.kind {
                    ExprKind::String(bytes) => String::from_utf8_lossy(bytes).into_owned(),
                    ExprKind::Char(byte) => String::from_utf8(vec![*byte]).unwrap(),
                    _ => {
                        return Err(self.type_error(
                            args[0].value.span,
                            format!("`{callee}` expects a string literal option name"),
                        ));
                    }
                };
                if callee == "host_option_bool" || callee == "hostoptionbool" {
                    Ok(Some((
                        format!("host.option_bool({})", rust_string(&name)),
                        Type::Boolean,
                    )))
                } else if callee == "host_option_int" || callee == "hostoptionint" {
                    Ok(Some((
                        format!("host.option_int({})", rust_string(&name)),
                        Type::Integer,
                    )))
                } else {
                    Ok(Some((
                        format!("host.option_real({})", rust_string(&name)),
                        Type::Real,
                    )))
                }
            }
            "host_page_start_count" | "hostpagestartcount" => {
                value_args(args)?;
                if !args.is_empty() {
                    return Err(self.type_error(
                        span,
                        format!("`{callee}` expects no arguments"),
                    ));
                }
                Ok(Some(("host.page_start_count()".to_owned(), Type::Integer)))
            }
            "host_page_start_value" | "hostpagestartvalue" => {
                value_args(args)?;
                if args.len() != 1 {
                    return Err(self.type_error(
                        span,
                        format!("`{callee}` expects one count index"),
                    ));
                }
                let (index, ty) = self.emit_expr(&args[0].value)?;
                if !ty.is_integer() {
                    return Err(self.type_error(
                        args[0].span,
                        format!(
                            "`{callee}` expects an integer index, found `{}`",
                            ty.describe()
                        ),
                    ));
                }
                Ok(Some((
                    format!("host.page_start_value({index})"),
                    Type::Integer,
                )))
            }
            "host_page_start_present" | "hostpagestartpresent" => {
                value_args(args)?;
                if args.len() != 1 {
                    return Err(self.type_error(
                        span,
                        format!("`{callee}` expects one count index"),
                    ));
                }
                let (index, ty) = self.emit_expr(&args[0].value)?;
                if !ty.is_integer() {
                    return Err(self.type_error(
                        args[0].span,
                        format!(
                            "`{callee}` expects an integer index, found `{}`",
                            ty.describe()
                        ),
                    ));
                }
                Ok(Some((
                    format!("host.page_start_present({index})"),
                    Type::Boolean,
                )))
            }
            "host_bibtex_aux_len" | "hostbibtexauxlen" => {
                value_args(args)?;
                if !args.is_empty() {
                    return Err(self.type_error(span, "`host_bibtex_aux_len` expects no arguments"));
                }
                Ok(Some(("host.bibtex_aux_len()".to_owned(), Type::Integer)))
            }
            "host_bibtex_aux_byte" | "hostbibtexauxbyte" => {
                value_args(args)?;
                if args.len() != 1 {
                    return Err(self.type_error(
                        span,
                        "`host_bibtex_aux_byte` expects one byte index",
                    ));
                }
                let (index, ty) = self.emit_expr(&args[0].value)?;
                if !ty.is_integer() {
                    return Err(self.type_error(
                        args[0].span,
                        format!(
                            "`host_bibtex_aux_byte` expects an integer index, found `{}`",
                            ty.describe()
                        ),
                    ));
                }
                Ok(Some((
                    format!("host.bibtex_aux_byte({index})"),
                    Type::Integer,
                )))
            }
            "host_tex_output_comment_byte" | "hosttexoutputcommentbyte" => {
                value_args(args)?;
                if args.len() != 1 {
                    return Err(
                        self.type_error(span, "`host_tex_output_comment_byte` expects one index")
                    );
                }
                let (code, ty) = self.emit_expr(&args[0].value)?;
                if !ty.is_integer() {
                    return Err(
                        self.type_error(args[0].span, "output comment index must be an integer")
                    );
                }
                Ok(Some((
                    format!("host.tex_output_comment_byte({code})"),
                    Type::Integer,
                )))
            }
            "host_terminal_width" | "hostterminalwidth" => {
                value_args(args)?;
                if !args.is_empty() {
                    return Err(self.type_error(span, "`host_terminal_width` expects no arguments"));
                }
                Ok(Some(("host.terminal_width()".to_owned(), Type::Integer)))
            }
            "host_capacity" | "hostcapacity" => {
                value_args(args)?;
                if args.len() != 2 {
                    return Err(self.type_error(
                        span,
                        "`host_capacity` expects a capacity name and an integer default",
                    ));
                }
                let name = match &args[0].value.kind {
                    ExprKind::String(bytes) => String::from_utf8_lossy(bytes).into_owned(),
                    ExprKind::Char(byte) => String::from_utf8(vec![*byte]).unwrap(),
                    _ => {
                        return Err(self.type_error(
                            args[0].value.span,
                            "`host_capacity` expects a string literal capacity name",
                        ));
                    }
                };
                let (default_code, default_ty) = self.emit_expr(&args[1].value)?;
                if !default_ty.is_integer() {
                    return Err(self.type_error(
                        args[1].span,
                        "`host_capacity` default must be an integer",
                    ));
                }
                Ok(Some((
                    format!("host.capacity({}, {default_code})", rust_string(&name)),
                    Type::Integer,
                )))
            }
            _ if builtin_function_names().contains(&callee) => Err(self.type_error(
                span,
                format!("`{}` cannot be used as a value here", name.spelling),
            )),
            _ => Ok(None),
        }
    }

    fn emit_routine_call(
        &mut self,
        name: &Ident,
        args: &[CallArg],
        span: Span,
    ) -> Result<(String, Option<Type>), Diagnostic> {
        let Some(index) = self.analysis.routine_index.get(&name.name).copied() else {
            if builtin_procedure_names().contains(&name.name.as_str())
                || builtin_function_names().contains(&name.name.as_str())
            {
                return Err(self.type_error(
                    span,
                    format!(
                        "built-in `{}` cannot be called in this context",
                        name.spelling
                    ),
                ));
            }
            return Err(self.type_error(
                span,
                format!("undefined procedure or function `{}`", name.spelling),
            ));
        };
        let params = self.analysis.routines[index].params.clone();
        let return_type = self.analysis.routines[index].return_type.clone();
        let method = Self::method_name(&name.name);
        if args.len() != params.len() {
            return Err(self.type_error(
                span,
                format!(
                    "`{}` expects {} argument(s), found {}",
                    name.spelling,
                    params.len(),
                    args.len()
                ),
            ));
        }

        let mut prelude = Vec::new();
        let mut call_args = vec!["host".to_owned()];
        let mut postlude = Vec::new();
        for (param, arg) in params.iter().zip(args.iter()) {
            if arg.width.is_some() || arg.precision.is_some() {
                return Err(self.type_error(
                    arg.span,
                    format!(
                        "width/precision formatting is not valid for `{}`",
                        name.spelling
                    ),
                ));
            }
            if param.by_ref {
                let (path, arg_ty) = self.emit_var_argument(&arg.value)?;
                if !compatible(&param.ty, &arg_ty) {
                    return Err(self.type_error(
                        arg.value.span,
                        format!(
                            "var parameter `{}` of `{}` has type `{}`, but the argument has type `{}`",
                            param.name,
                            name.spelling,
                            param.ty.describe(),
                            arg_ty.describe()
                        ),
                    ));
                }
                let ty = self.rust_type(&param.ty, arg.span)?;
                let temp = self.temp("arg");
                let value = if param.ty.is_copy() {
                    format!("({path})")
                } else {
                    format!("({path}).clone()")
                };
                prelude.push(format!("let mut {temp}: {ty} = {value};"));
                call_args.push(format!("&mut {temp}"));
                postlude.push(format!("{path} = {temp};"));
            } else {
                if let Type::Array {
                    len, element, ..
                } = &param.ty
                {
                    let ty = self.rust_type(&param.ty, arg.span)?;
                    if let Some(bytes) = self.constant_string_bytes(&arg.value) {
                        if !matches!(element.as_ref(), Type::Char) {
                            return Err(self.type_error(
                                arg.value.span,
                                "string literal can only initialize a char array parameter",
                            ));
                        }
                        let mut bytes = bytes;
                        bytes.resize(*len, b' ');
                        bytes.truncate(*len);
                        let literal = rust_byte_string(&bytes);
                        let expr = if Self::inline_small_array(&param.ty).is_some() {
                            format!("*{literal}")
                        } else {
                            format!("({literal}).to_vec().into_boxed_slice()")
                        };
                        let temp = self.temp("arg");
                        prelude.push(format!("let {temp}: {ty} = {expr};"));
                        call_args.push(temp);
                        continue;
                    }
                    if let ExprKind::Designator(designator) = &arg.value.kind {
                        let place = self.emit_designator(designator, false)?;
                        if !compatible(&param.ty, &place.ty) {
                            return Err(self.type_error(
                                arg.value.span,
                                format!(
                                    "parameter `{}` of `{}` has type `{}`, but the argument has type `{}`",
                                    param.name,
                                    name.spelling,
                                    param.ty.describe(),
                                    place.ty.describe()
                                ),
                            ));
                        }
                        let temp = self.temp("arg");
                        prelude.push(format!("let {temp}: {ty} = ({}).clone();", place.read));
                        call_args.push(temp);
                        continue;
                    }
                }
                let (code, arg_ty) = self.emit_expr(&arg.value)?;
                if !compatible(&param.ty, &arg_ty) {
                    return Err(self.type_error(
                        arg.value.span,
                        format!(
                            "parameter `{}` of `{}` has type `{}`, but the argument has type `{}`",
                            param.name,
                            name.spelling,
                            param.ty.describe(),
                            arg_ty.describe()
                        ),
                    ));
                }
                let code = if matches!(
                    arg_ty,
                    Type::Record { .. } | Type::VariantRecord { .. } | Type::Array { .. }
                ) {
                    format!("({code}).clone()")
                } else {
                    code
                };
                // Bind every value argument to a local before the call.
                // This also lets nested calls each borrow `self`/`host`
                // sequentially instead of overlapping in one argument list.
                let temp = self.temp("arg");
                let ty = self.rust_type(&param.ty, arg.span)?;
                prelude.push(format!("let {temp}: {ty} = {code};"));
                call_args.push(temp);
            }
        }
        let call = format!("self.{method}({})", call_args.join(", "));
        let code = if prelude.is_empty() && postlude.is_empty() {
            call
        } else if return_type.is_some() {
            let result = self.temp("call");
            format!(
                "{{ {} let {result} = {call}; {} {result} }}",
                prelude.join(" "),
                postlude.join(" ")
            )
        } else {
            format!("{{ {} {call}; {} }}", prelude.join(" "), postlude.join(" "))
        };
        Ok((code, return_type))
    }

    // ------------------------------------------------------------------
    // Calls / built-in procedures
    // ------------------------------------------------------------------

    fn emit_call(&mut self, call: &Call, depth: usize) -> Result<(), Diagnostic> {
        let name = call.name.name.as_str();
        match name {
            "write" => self.emit_write(call, false, depth),
            "writeln" => self.emit_write(call, true, depth),
            "read" => self.emit_read(call, false, depth),
            "readln" => self.emit_read(call, true, depth),
            "reset" => self.emit_reset_reset(call, false, depth),
            "rewrite" => self.emit_rewrite(call, depth),
            "get" => {
                self.require_arity(call, 1)?;
                self.reject_format(&call.args[0], "get")?;
                match self.expect_file_target(&call.args[0].value, "get")? {
                    WriteTarget::File(path) => {
                        let width = self
                            .file_element_type(&call.args[0].value)
                            .map(|ty| self.file_element_width(&ty))
                            .unwrap_or(1);
                        if width == 1 {
                            self.line(depth, &format!("{path}.get();"));
                        } else {
                            self.line(depth, &format!("{path}.get_element({width});"));
                        }
                        Ok(())
                    }
                    WriteTarget::Stdout => Err(self.type_error(
                        call.args[0].value.span,
                        "standard output cannot be used as an input file",
                    )),
                    WriteTarget::Stderr => Err(self.type_error(
                        call.args[0].value.span,
                        "standard error cannot be used as an input file",
                    )),
                }
            }
            "put" => {
                self.require_arity(call, 1)?;
                self.reject_format(&call.args[0], "put")?;
                match self.expect_file_target(&call.args[0].value, "put")? {
                    WriteTarget::File(path) => {
                        let width = self
                            .file_element_type(&call.args[0].value)
                            .map(|ty| self.file_element_width(&ty))
                            .unwrap_or(1);
                        self.line(depth, &format!("{path}.put_element({width});"));
                        Ok(())
                    }
                    _ => Err(self.type_error(
                        call.args[0].value.span,
                        "`put` requires a typed output file",
                    )),
                }
            }
            "setpos" | "set_pos" => {
                self.require_arity(call, 2)?;
                for arg in &call.args {
                    self.reject_format(arg, "set_pos")?;
                }
                let target = self.expect_file_target(&call.args[0].value, "set_pos")?;
                let WriteTarget::File(path) = target else {
                    return Err(self.type_error(
                        call.args[0].value.span,
                        "`set_pos` requires a Pascal binary file variable",
                    ));
                };
                let (position, ty) = self.emit_expr(&call.args[1].value)?;
                if !ty.is_integer() {
                    return Err(self.type_error(
                        call.args[1].span,
                        format!(
                            "`set_pos` position must be an integer, found `{}`",
                            ty.describe()
                        ),
                    ));
                }
                self.line(depth, &format!("{path}.set_pos({position});"));
                Ok(())
            }
            "close" => {
                self.require_arity(call, 1)?;
                self.reject_format(&call.args[0], "close")?;
                match self.expect_file_target(&call.args[0].value, "close")? {
                    WriteTarget::File(path) => {
                        self.line(depth, &format!("{path}.close();"));
                        Ok(())
                    }
                    _ => Err(self.type_error(
                        call.args[0].value.span,
                        "only Pascal file variables can be closed",
                    )),
                }
            }
            "break" => {
                self.require_arity(call, 1)?;
                self.reject_format(&call.args[0], "break")?;
                match self.expect_file_target(&call.args[0].value, "break")? {
                    WriteTarget::Stdout => {
                        self.line(depth, "host.flush_stdout();");
                        Ok(())
                    }
                    WriteTarget::Stderr => {
                        self.line(depth, "host.flush_stderr();");
                        Ok(())
                    }
                    WriteTarget::File(path) => {
                        self.line(depth, &format!("{path}.flush();"));
                        Ok(())
                    }
                }
            }
            "breakin" => {
                if call.args.is_empty() || call.args.len() > 2 {
                    return Err(self.type_error(
                        call.span,
                        "`breakin` expects a file variable and an optional boolean",
                    ));
                }
                for arg in &call.args {
                    self.reject_format(arg, "breakin")?;
                }
                match self.expect_file_target(&call.args[0].value, "breakin")? {
                    WriteTarget::File(_) => Ok(()),
                    _ => Err(self.type_error(
                        call.args[0].value.span,
                        "`breakin` requires an input file variable",
                    )),
                }
            }
            "host_tex_banner" | "hosttexbanner" => {
                self.require_arity(call, 1)?;
                self.reject_format(&call.args[0], "host_tex_banner")?;
                match self.expect_file_target(&call.args[0].value, "host_tex_banner")? {
                    WriteTarget::File(path) => {
                        self.line(depth, &format!("host.tex_write_banner(&mut {path});"));
                        Ok(())
                    }
                    _ => Err(self.type_error(
                        call.args[0].value.span,
                        "`host_tex_banner` requires a Pascal file variable",
                    )),
                }
            }
            "fail" => self.emit_fail(call, depth),
            "halt" => {
                self.require_arity(call, 1)?;
                self.reject_format(&call.args[0], "halt")?;
                let (code, ty) = self.emit_expr(&call.args[0].value)?;
                if !ty.is_integer() {
                    return Err(self.type_error(
                        call.args[0].span,
                        format!(
                            "`halt` expects an integer status, found `{}`",
                            ty.describe()
                        ),
                    ));
                }
                self.line(depth, &format!("host.exit({code});"));
                Ok(())
            }
            _ => {
                if self.analysis.routine_index.contains_key(name) {
                    let (code, ret) = self.emit_routine_call(&call.name, &call.args, call.span)?;
                    if ret.is_some() {
                        self.line(depth, &format!("let _ = {code};"));
                    } else {
                        self.line(depth, &format!("{code};"));
                    }
                    Ok(())
                } else if builtin_function_names().contains(&name) {
                    Err(self.type_error(
                        call.span,
                        format!(
                            "`{}` is a function and cannot be called as a statement",
                            call.name.spelling
                        ),
                    ))
                } else {
                    Err(self.type_error(
                        call.span,
                        format!("undefined procedure `{}`", call.name.spelling),
                    ))
                }
            }
        }
    }

    fn require_arity(&self, call: &Call, expected: usize) -> Result<(), Diagnostic> {
        if call.args.len() != expected {
            return Err(self.type_error(
                call.span,
                format!(
                    "`{}` expects {expected} argument(s), found {}",
                    call.name.spelling,
                    call.args.len()
                ),
            ));
        }
        Ok(())
    }

    fn reject_format(&self, arg: &CallArg, callee: &str) -> Result<(), Diagnostic> {
        if arg.width.is_some() || arg.precision.is_some() {
            return Err(self.type_error(
                arg.span,
                format!("width/precision formatting is not valid for `{callee}`"),
            ));
        }
        Ok(())
    }

    fn try_file_target(&mut self, expr: &Expr) -> Result<Option<WriteTarget>, Diagnostic> {
        let ExprKind::Designator(designator) = &expr.kind else {
            return Ok(None);
        };
        if designator.selectors.is_empty() && designator.name.name == "output" {
            return Ok(Some(WriteTarget::Stdout));
        }
        if designator.selectors.is_empty() && designator.name.name == "stderr" {
            return Ok(Some(WriteTarget::Stderr));
        }
        if let Ok(place) = self.emit_designator(designator, false)
            && place.ty.is_file()
            && place.buffer_file.is_none()
        {
            return Ok(Some(WriteTarget::File(place.read)));
        }
        Ok(None)
    }

    fn expect_file_target(
        &mut self,
        expr: &Expr,
        context: &str,
    ) -> Result<WriteTarget, Diagnostic> {
        match self.try_file_target(expr)? {
            Some(target) => Ok(target),
            None => Err(self.type_error(expr.span, format!("`{context}` expects a file variable"))),
        }
    }

    fn emit_rewrite(&mut self, call: &Call, depth: usize) -> Result<(), Diagnostic> {
        self.emit_reset_or_rewrite(call, true, depth)
    }

    fn emit_reset_reset(
        &mut self,
        call: &Call,
        output: bool,
        depth: usize,
    ) -> Result<(), Diagnostic> {
        self.emit_reset_or_rewrite(call, output, depth)
    }

    fn emit_reset_or_rewrite(
        &mut self,
        call: &Call,
        output: bool,
        depth: usize,
    ) -> Result<(), Diagnostic> {
        let callee = if output { "rewrite" } else { "reset" };
        if call.args.is_empty() || call.args.len() > 3 {
            return Err(self.type_error(
                call.span,
                format!("`{callee}` expects a file variable (and optional name and mode)"),
            ));
        }
        self.reject_format(&call.args[0], callee)?;
        let target = self.expect_file_target(&call.args[0].value, callee)?;
        let WriteTarget::File(path) = target else {
            return Err(self.type_error(
                call.args[0].value.span,
                format!("`{callee}` requires an openable Pascal file variable"),
            ));
        };
        if call.args.len() == 1 {
            if !output {
                // Flush progress written before an input `reset` can fail in
                // the runtime's deferred-open path (WEAVE prints its banner
                // before resetting the WEB file).  `write_newline` only
                // flushes automatically on an interactive terminal.
                self.line(depth, "host.flush_stdout();");
            }
            let call_text = if output {
                format!("{path}.rewrite();")
            } else {
                format!("{path}.reset();")
            };
            self.line(depth, &call_text);
            return Ok(());
        }
        for arg in &call.args[2..] {
            self.reject_format(arg, callee)?;
        }
        let width = self
            .file_element_type(&call.args[0].value)
            .map(|ty| self.file_element_width(&ty))
            .unwrap_or(1);
        let name = self.emit_name_slice(&call.args[1].value, depth)?;
        let method = if output { "open_output" } else { "open_input" };
        self.line(depth, &format!("let _ = {path}.{method}({name}, {width});"));
        Ok(())
    }

    fn file_element_type(&mut self, expr: &Expr) -> Option<Type> {
        let ExprKind::Designator(designator) = &expr.kind else {
            return None;
        };
        let place = self.emit_designator(designator, false).ok()?;
        match place.ty {
            Type::File(element) => Some(*element),
            _ => None,
        }
    }

    fn file_element_width(&self, ty: &Type) -> usize {
        match ty {
            Type::Char | Type::Boolean => 1,
            Type::Integer | Type::Real => 4,
            Type::IntegerRange { lo, hi } if *lo >= 0 && *hi <= 255 => 1,
            Type::IntegerRange { .. } => 2,
            Type::Record { fields, .. } => fields
                .iter()
                .map(|field| self.type_byte_width(&field.ty).unwrap_or(1))
                .sum(),
            Type::VariantRecord { name } => self
                .analysis
                .variant_records
                .iter()
                .find(|info| &info.name == name)
                .map(|info| info.size)
                .unwrap_or(8),
            _ => 1,
        }
    }

    fn emit_name_slice(&mut self, expr: &Expr, depth: usize) -> Result<String, Diagnostic> {
        let temp = self.temp("fname");
        if let Some(bytes) = self.constant_string_bytes(expr) {
            self.line(
                depth,
                &format!("let {temp}: &[u8] = {};", rust_byte_string(&bytes)),
            );
            return Ok(temp);
        }
        if let ExprKind::Designator(designator) = &expr.kind {
            let place = self.emit_designator(designator, false)?;
            if matches!(
                &place.ty,
                Type::Array { element, .. } if matches!(element.as_ref(), Type::Char)
            ) {
                self.line(depth, &format!("let {temp} = &{};", place.read));
                return Ok(temp);
            }
        }
        Err(self.type_error(
            expr.span,
            "file name must be a packed array of char or string literal",
        ))
    }

    fn emit_write(&mut self, call: &Call, newline: bool, depth: usize) -> Result<(), Diagnostic> {
        let mut start = 0usize;
        let mut target = WriteTarget::Stdout;
        let mut file_element: Option<Type> = None;
        if let Some(first) = call.args.first()
            && let Some(found) = self.try_file_target(&first.value)?
        {
            self.reject_format(first, &call.name.spelling)?;
            file_element = self.file_element_type(&first.value);
            target = found;
            start = 1;
        }
        let binary_file = matches!(
            &file_element,
            Some(Type::IntegerRange { lo, hi }) if *lo >= 0 && *hi <= 255
        );
        for arg in &call.args[start..] {
            if let Some(bytes) = self.constant_string_bytes(&arg.value) {
                if arg.width.is_some() || arg.precision.is_some() {
                    return Err(self.type_error(
                        arg.span,
                        "width/precision formatting for string literals is not supported by this subset yet",
                    ));
                }
                self.emit_write_bytes(&target, &bytes, depth);
                continue;
            }
            // Pascal text files accept a whole `packed array of char` as a
            // write argument.  Emit the array's bytes directly (BibTeX
            // prints padded file-name buffers this way).
            if let ExprKind::Designator(designator) = &arg.value.kind
                && let Ok(place) = self.emit_designator(designator, false)
                && matches!(
                    &place.ty,
                    Type::Array { element, .. } if matches!(element.as_ref(), Type::Char)
                )
            {
                if arg.width.is_some() || arg.precision.is_some() {
                    return Err(self.type_error(
                        arg.span,
                        "width/precision formatting for char arrays is not supported",
                    ));
                }
                let read = &place.read;
                match &target {
                    WriteTarget::Stdout => {
                        self.line(depth, &format!("host.write_bytes(&{read});"));
                    }
                    WriteTarget::Stderr => {
                        self.line(depth, &format!("host.write_stderr_bytes(&{read});"));
                    }
                    WriteTarget::File(path) => {
                        self.line(depth, &format!("{path}.write_bytes(&{read});"));
                    }
                }
                continue;
            }
            let (mut value_code, value_ty) = self.emit_expr(&arg.value)?;
            // A write argument may call user routines (which borrow `self`
            // and `host` mutably).  Bind it to a local before the output
            // method borrows `host`/the target file, preserving left-to-right
            // evaluation and avoiding overlapping mutable borrows.
            if value_code.contains("host") || value_code.contains("self.fn_") {
                let temp = self.temp("write");
                let rust_ty = self.rust_type(&value_ty, arg.value.span)?;
                self.line(depth, &format!("let {temp}: {rust_ty} = {value_code};"));
                value_code = temp;
            }
            if binary_file {
                if arg.width.is_some() || arg.precision.is_some() {
                    return Err(self.type_error(
                        arg.span,
                        "width/precision formatting is not valid for a binary file element",
                    ));
                }
                if (value_ty.is_integer() || matches!(value_ty, Type::Char))
                    && let WriteTarget::File(path) = &target
                {
                    self.line(depth, &format!("{path}.write_char(({value_code}) as u8);"));
                    continue;
                }
                return Err(self.type_error(
                    arg.value.span,
                    format!(
                        "cannot write a value of type `{}` to a binary file",
                        value_ty.describe()
                    ),
                ));
            }
            let width = match &arg.width {
                Some(width_expr) => {
                    let (width_code, width_ty) = self.emit_expr(width_expr)?;
                    if !width_ty.is_integer() {
                        return Err(self.type_error(
                            width_expr.span,
                            format!(
                                "write field width must be an integer, found `{}`",
                                width_ty.describe()
                            ),
                        ));
                    }
                    format!("Some({width_code})")
                }
                None => "None".to_owned(),
            };
            if arg.precision.is_some() && !matches!(value_ty, Type::Real) {
                return Err(self.type_error(
                    arg.span,
                    "precision formatting is only supported for real values",
                ));
            }
            match &value_ty {
                Type::Integer | Type::IntegerRange { .. } => {
                    self.emit_write_int(&target, &value_code, &width, depth);
                }
                Type::Char => {
                    if arg.width.is_some() {
                        return Err(self.type_error(
                            arg.span,
                            "width formatting for char values is not supported by this subset yet",
                        ));
                    }
                    self.emit_write_char(&target, &value_code, depth);
                }
                Type::Boolean => {
                    self.emit_write_boolean(&target, &value_code, &width, depth);
                }
                Type::Real => {
                    let precision = match &arg.precision {
                        Some(precision_expr) => {
                            let (precision_code, precision_ty) = self.emit_expr(precision_expr)?;
                            if !precision_ty.is_integer() {
                                return Err(self.type_error(
                                    precision_expr.span,
                                    format!(
                                        "write precision must be an integer, found `{}`",
                                        precision_ty.describe()
                                    ),
                                ));
                            }
                            format!("Some({precision_code})")
                        }
                        None => "None".to_owned(),
                    };
                    self.emit_write_real(&target, &value_code, &width, &precision, depth);
                }
                other => {
                    return Err(self.type_error(
                        arg.value.span,
                        format!("cannot write a value of type `{}`", other.describe()),
                    ));
                }
            }
        }
        if newline {
            match &target {
                WriteTarget::Stdout => self.line(depth, "host.write_newline();"),
                WriteTarget::Stderr => self.line(depth, "host.write_stderr_newline();"),
                WriteTarget::File(path) => self.line(depth, &format!("{path}.write_newline();")),
            }
        }
        Ok(())
    }

    fn emit_write_bytes(&mut self, target: &WriteTarget, bytes: &[u8], depth: usize) {
        let literal = rust_byte_string(bytes);
        match target {
            WriteTarget::Stdout => self.line(depth, &format!("host.write_bytes({literal});")),
            WriteTarget::Stderr => {
                self.line(depth, &format!("host.write_stderr_bytes({literal});"))
            }
            WriteTarget::File(path) => self.line(depth, &format!("{path}.write_bytes({literal});")),
        }
    }

    fn emit_write_int(
        &mut self,
        target: &WriteTarget,
        value_code: &str,
        width: &str,
        depth: usize,
    ) {
        match target {
            WriteTarget::Stdout => {
                self.line(depth, &format!("host.write_int({value_code}, {width});"))
            }
            WriteTarget::Stderr => self.line(
                depth,
                &format!("host.write_stderr_int({value_code}, {width});"),
            ),
            WriteTarget::File(path) => {
                self.line(depth, &format!("{path}.write_int({value_code}, {width});"))
            }
        }
    }

    fn emit_write_real(
        &mut self,
        target: &WriteTarget,
        value_code: &str,
        width: &str,
        precision: &str,
        depth: usize,
    ) {
        match target {
            WriteTarget::Stdout => self.line(
                depth,
                &format!("host.write_real({value_code}, {width}, {precision});"),
            ),
            WriteTarget::Stderr => self.line(
                depth,
                &format!("host.write_stderr_real({value_code}, {width}, {precision});"),
            ),
            WriteTarget::File(path) => self.line(
                depth,
                &format!("{path}.write_real({value_code}, {width}, {precision});"),
            ),
        }
    }

    fn emit_write_char(&mut self, target: &WriteTarget, value_code: &str, depth: usize) {
        match target {
            WriteTarget::Stdout => self.line(depth, &format!("host.write_char({value_code});")),
            WriteTarget::Stderr => {
                self.line(depth, &format!("host.write_stderr_char({value_code});"))
            }
            WriteTarget::File(path) => {
                self.line(depth, &format!("{path}.write_char({value_code});"))
            }
        }
    }

    fn emit_write_boolean(
        &mut self,
        target: &WriteTarget,
        value_code: &str,
        width: &str,
        depth: usize,
    ) {
        match target {
            WriteTarget::Stdout => self.line(
                depth,
                &format!("host.write_boolean({value_code}, {width});"),
            ),
            WriteTarget::Stderr => self.line(
                depth,
                &format!("host.write_stderr_boolean({value_code}, {width});"),
            ),
            WriteTarget::File(path) => self.line(
                depth,
                &format!("{path}.write_boolean({value_code}, {width});"),
            ),
        }
    }

    fn emit_read(&mut self, call: &Call, newline: bool, depth: usize) -> Result<(), Diagnostic> {
        let Some((file_arg, target_args)) = call.args.split_first() else {
            return Err(self.type_error(
                call.span,
                format!("`{}` expects an input file argument", call.name.spelling),
            ));
        };
        self.reject_format(file_arg, &call.name.spelling)?;
        let path = match self.expect_file_target(&file_arg.value, &call.name.spelling)? {
            WriteTarget::File(path) => path,
            WriteTarget::Stdout => {
                return Err(self.type_error(
                    file_arg.value.span,
                    "standard output cannot be read as an input file",
                ));
            }
            WriteTarget::Stderr => {
                return Err(self.type_error(
                    file_arg.value.span,
                    "standard error cannot be read as an input file",
                ));
            }
        };
        if !newline && target_args.is_empty() {
            return Err(self.type_error(call.span, "`read` expects at least one target variable"));
        }
        for target in target_args {
            self.reject_format(target, &call.name.spelling)?;
            let place = self.emit_lvalue(&target.value)?;
            let target_is_char = matches!(place.ty, Type::Char);
            let target_is_byte = matches!(
                &place.ty,
                Type::IntegerRange { lo, hi } if *lo >= 0 && *hi <= 255
            );
            if !target_is_char && !target_is_byte {
                return Err(self.type_error(
                    target.value.span,
                    format!(
                        "only char or byte-sized integer read targets are supported by this subset, found `{}`",
                        place.ty.describe()
                    ),
                ));
            }
            let temp = self.temp("read");
            if target_is_char {
                self.line(depth, &format!("let {temp}: u8 = {path}.read_char();"));
            } else {
                self.line(
                    depth,
                    &format!("let {temp}: i32 = ({path}.read_char()) as i32;"),
                );
            }
            match place.write {
                WriteForm::Direct(target_path) => {
                    self.line(depth, &format!("{target_path} = {temp};"));
                }
                WriteForm::Setter { receiver, method } => {
                    self.line(depth, &format!("{receiver}.{method}({temp});"));
                }
                WriteForm::BufferField { file, offset, ty } => {
                    self.emit_buffer_write(&file, offset, &ty, &temp, depth)?;
                }
                WriteForm::BufferWhole { file, ty } => {
                    self.emit_buffer_write(&file, 0, &ty, &temp, depth)?;
                }
            }
        }
        if newline {
            self.line(depth, &format!("{path}.read_ln();"));
        }
        Ok(())
    }

    fn emit_fail(&mut self, call: &Call, depth: usize) -> Result<(), Diagnostic> {
        if call.args.len() != 1 {
            return Err(self.type_error(call.span, "`fail` expects exactly one string argument"));
        }
        let arg = &call.args[0];
        self.reject_format(arg, "fail")?;
        let argument = match &arg.value.kind {
            ExprKind::String(bytes) => rust_byte_string(bytes),
            ExprKind::Char(byte) => rust_byte_string(&[*byte]),
            _ => {
                let (code, ty) = self.emit_expr(&arg.value)?;
                if matches!(ty, Type::Char) {
                    format!("&[{code}]")
                } else {
                    return Err(self.type_error(
                        arg.value.span,
                        "`fail` expects a string or char message in this subset",
                    ));
                }
            }
        };
        self.line(depth, &format!("host.fail({argument});"));
        Ok(())
    }
}

fn rust_string(value: &str) -> String {
    let mut out = String::from("\"");
    for ch in value.chars() {
        match ch {
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if c.is_ascii_graphic() || c == ' ' => out.push(c),
            c => {
                let _ = write!(out, "\\u{{{:x}}}", c as u32);
            }
        }
    }
    out.push('"');
    out
}

fn rust_byte_string(bytes: &[u8]) -> String {
    let mut out = String::from("b\"");
    for &byte in bytes {
        match byte {
            b'\\' => out.push_str("\\\\"),
            b'"' => out.push_str("\\\""),
            0x20..=0x7e => out.push(byte as char),
            _ => {
                let _ = write!(out, "\\x{byte:02x}");
            }
        }
    }
    out.push('"');
    out
}

/// True when a statement subtree contains a Pascal label or goto.  Only such
/// statements need CFG flattening; all other structured control flow can be
/// emitted as native Rust `if`/`while`/`for`/`match` inside a state.
fn stmt_has_goto_or_label(statement: &Stmt) -> bool {
    match &statement.kind {
        StmtKind::Goto(_) | StmtKind::Labeled { .. } => true,
        StmtKind::Compound(body) | StmtKind::Repeat { body, .. } => {
            body.iter().any(stmt_has_goto_or_label)
        }
        StmtKind::If {
            then_branch,
            else_branch,
            ..
        } => {
            stmt_has_goto_or_label(then_branch)
                || else_branch.as_deref().is_some_and(stmt_has_goto_or_label)
        }
        StmtKind::For { body, .. } | StmtKind::While { body, .. } => stmt_has_goto_or_label(body),
        StmtKind::Case {
            arms, otherwise, ..
        } => {
            arms.iter().any(|arm| stmt_has_goto_or_label(&arm.body))
                || otherwise.as_deref().is_some_and(stmt_has_goto_or_label)
        }
        _ => false,
    }
}

/// Strip redundant outer parentheses from a generated literal expression so
/// it can be used directly as a Rust match pattern.
fn strip_case_outer_parens(code: &str) -> &str {
    let mut current = code.trim();
    loop {
        if current.len() < 2 || !current.starts_with('(') || !current.ends_with(')') {
            return current;
        }
        let inner = &current[1..current.len() - 1];
        let mut depth = 0i32;
        let mut wraps = true;
        for ch in inner.chars() {
            match ch {
                '(' => depth += 1,
                ')' => {
                    depth -= 1;
                    if depth < 0 {
                        wraps = false;
                        break;
                    }
                }
                _ => {}
            }
        }
        if wraps && depth == 0 {
            current = inner.trim();
        } else {
            return current;
        }
    }
}

/// True for a plain decimal literal (with optional i32 suffix) that can be
/// copied into a match pattern after outer parentheses are removed.
fn is_simple_int_literal(text: &str) -> bool {
    let body = text.strip_suffix("i32").unwrap_or(text);
    let digits = body.strip_prefix('-').unwrap_or(body);
    !digits.is_empty()
        && digits
            .bytes()
            .all(|byte| byte.is_ascii_digit() || byte == b'_')
        && digits.bytes().any(|byte| byte.is_ascii_digit())
}

fn is_simple_u8_literal(text: &str) -> bool {
    let Some(body) = text.strip_suffix("u8") else {
        return false;
    };
    if let Some(hex) = body.strip_prefix("0x") {
        !hex.is_empty() && hex.bytes().all(|b| b.is_ascii_hexdigit() || b == b'_')
    } else if let Some(bin) = body.strip_prefix("0b") {
        !bin.is_empty() && bin.bytes().all(|b| b == b'0' || b == b'1' || b == b'_')
    } else if let Some(oct) = body.strip_prefix("0o") {
        !oct.is_empty() && oct.bytes().all(|b| (b'0'..=b'7').contains(&b) || b == b'_')
    } else {
        !body.is_empty() && body.bytes().all(|b| b.is_ascii_digit() || b == b'_')
    }
}

/// Build a Rust match pattern for a Pascal case label value when it is a
/// literal of the selector's type.  Non-literal labels fall back to the
/// comparison-chain lowering.
fn case_value_pattern(code: &str, selector_ty: &Type, label_ty: &Type) -> Option<String> {
    if !(compatible(selector_ty, label_ty) || compatible(label_ty, selector_ty)) {
        return None;
    }
    let literal = strip_case_outer_parens(code);
    match selector_ty {
        Type::Integer | Type::IntegerRange { .. } => {
            if !matches!(label_ty, Type::Integer | Type::IntegerRange { .. }) {
                return None;
            }
            if is_simple_int_literal(literal) {
                Some(literal.to_owned())
            } else {
                None
            }
        }
        Type::Char => {
            if !matches!(label_ty, Type::Char) || !is_simple_u8_literal(literal) {
                return None;
            }
            Some(literal.to_owned())
        }
        Type::Boolean => {
            if matches!(label_ty, Type::Boolean) && matches!(literal, "true" | "false") {
                Some(literal.to_owned())
            } else {
                None
            }
        }
        _ => None,
    }
}

/// Find a state's unconditional trailing `__pc = N;`.  Returns `(N, line_start)`.
fn trailing_pc_jump(code: &str) -> Option<(usize, usize)> {
    let trimmed_end = code.trim_end();
    let rest = trimmed_end.strip_suffix(';')?;
    let bytes = rest.as_bytes();
    let mut digits_start = bytes.len();
    while digits_start > 0 && bytes[digits_start - 1].is_ascii_digit() {
        digits_start -= 1;
    }
    if digits_start == bytes.len() {
        return None;
    }
    let key = "__pc = ";
    if digits_start < key.len() || &rest[digits_start - key.len()..digits_start] != key {
        return None;
    }
    let jump_start = digits_start - key.len();
    // The pseudo-Pascal assignments in a state are separated by whitespace or
    // a semicolon, so the `__pc` token must start a trailing statement.
    if jump_start > 0 {
        let before = bytes[jump_start - 1];
        if !before.is_ascii_whitespace() && before != b';' && before != b'{' {
            return None;
        }
    }
    Some((rest[digits_start..].parse().ok()?, jump_start))
}

/// Conservatively collect bare decimal integers in generated state code.
///
/// State ids are emitted bare (`__pc = 42;` and in `__pc = if ... { 42 }`);
/// Pascal constants always carry a Rust suffix such as `42i32`/`42u8`, so
/// they are not counted.  Over-counting an id is harmless (it only prevents
/// a merge), while missing a real reference would be unsound.
fn cfg_bare_ids(code: &str) -> Vec<usize> {
    let bytes = code.as_bytes();
    let mut ids = Vec::new();
    let mut index = 0usize;
    while index < bytes.len() {
        if !bytes[index].is_ascii_digit() {
            index += 1;
            continue;
        }
        let start = index;
        while index < bytes.len() && bytes[index].is_ascii_digit() {
            index += 1;
        }
        let before_is_word =
            start > 0 && (bytes[start - 1].is_ascii_alphanumeric() || bytes[start - 1] == b'_');
        let after_is_word =
            index < bytes.len() && (bytes[index].is_ascii_alphanumeric() || bytes[index] == b'_');
        if !before_is_word
            && !after_is_word
            && let Ok(id) = code[start..index].parse::<usize>()
        {
            ids.push(id);
        }
    }
    ids
}

/// Merge single-predecessor CFG chains into their predecessor state.
///
/// The goto lowering assigns every simple Pascal statement its own match arm
/// (`__pc = next`).  Inlining a target when it is referenced exactly once is
/// semantics-preserving and removes a large fraction of match dispatches,
/// especially in tokenizer/scanner state machines, without duplicating code.
fn coalesce_cfg_chains(cfg: &mut Cfg, entry: usize) {
    let count = cfg.states.len();
    let mut codes: Vec<Option<String>> = cfg.states.clone();
    let mut active = vec![true; count];
    let mut references = vec![0usize; count];
    if entry < count {
        references[entry] += 1;
    }
    for code in codes.iter().flatten() {
        for id in cfg_bare_ids(code) {
            if id < count {
                references[id] += 1;
            }
        }
    }
    for index in 0..count {
        if codes[index].is_none() {
            active[index] = false;
        }
    }
    for source in 0..count {
        if !active[source] {
            continue;
        }
        while let Some(code) = codes[source].clone() {
            let Some((target, jump_start)) = trailing_pc_jump(&code) else {
                break;
            };
            if target >= count
                || target == source
                || target == entry
                || !active[target]
                || references[target] != 1
            {
                break;
            }
            let Some(target_code) = codes[target].take() else {
                break;
            };
            let prefix = code[..jump_start].trim_end();
            let mut merged = String::with_capacity(prefix.len() + 1 + target_code.len());
            if !prefix.is_empty() {
                merged.push_str(prefix);
                merged.push('\n');
            }
            merged.push_str(&target_code);
            codes[source] = Some(merged);
            active[target] = false;
            references[target] = 0;
        }
    }
    cfg.states = codes.into_iter().collect();
}

/// When inlining leaves only the entry state (a self-loop and/or early
/// `break`s), drop the `__pc` variable and the `match __pc` wrapper entirely:
/// self-transitions become `continue` and the body keeps its enclosing loop.
/// This is the common simple-loop shape after case-target inlining; anything
/// with another state or an unexpected transition is left untouched.
fn single_state_cfg_body(cfg: &Cfg, entry: usize) -> Option<Vec<String>> {
    let mut only: Option<(usize, &str)> = None;
    for (id, state) in cfg.states.iter().enumerate() {
        let Some(code) = state else {
            continue;
        };
        if only.is_some() {
            return None;
        }
        only = Some((id, code.as_str()));
    }
    let (id, code) = only?;
    if id != entry {
        return None;
    }
    if cfg_bare_ids(code).iter().any(|bare| *bare != entry) {
        return None;
    }
    let needle = format!("__pc = {entry};");
    let body = if code.trim().is_empty() {
        "break;".to_owned()
    } else {
        code.replace(&needle, "continue;")
    };
    if body.contains("__pc =") {
        return None;
    }
    if !body.contains("break;") && !body.contains("continue;") {
        return None;
    }
    let mut lines = Vec::new();
    lines.push("loop {".to_owned());
    for line in body.lines() {
        let trimmed = line.trim();
        if !trimmed.is_empty() {
            lines.push(format!("    {trimmed}"));
        }
    }
    lines.push("}".to_owned());
    Some(lines)
}

/// Replace a state's direct self-transition with an inner loop instead of
/// re-entering `match __pc` for every iteration:
///
/// ```text
/// 'cfg_state_2: loop {
///     <state body; `__pc = 2;` -> `continue 'cfg_state_2;`>
///     break; // only if the body can fall through to the next dispatch
/// }
/// ```
///
/// Only states with no existing `break;`/`continue;` are wrapped: such
/// statements may target the outer dispatch loop (function return) and would
/// otherwise be captured by the new inner loop.  This deliberately leaves
/// more complex states untouched; `single_state_cfg_body` handles the common
/// single-state case separately.
fn wrap_self_loop_states(cfg: &mut Cfg) {
    for (id, state) in cfg.states.iter_mut().enumerate() {
        let Some(code) = state.as_mut() else {
            continue;
        };
        let self_jump = format!("__pc = {id};");
        if !code.contains(&self_jump) {
            continue;
        }
        // A bare break/continue inside a state belongs to the outer dispatch
        // loop (or a nested loop we cannot distinguish after string lowering).
        // Leave those states for the general `__pc` dispatcher.
        if code.contains("break;") || code.contains("continue;") {
            continue;
        }
        let ends_with_self = trailing_pc_jump(code).is_some_and(|(target, _)| target == id);
        let body = code.replace(&self_jump, &format!("continue 'cfg_state_{id};"));
        let mut wrapped = format!("'cfg_state_{id}: loop {{\n{body}");
        if !body.ends_with('\n') {
            wrapped.push('\n');
        }
        if !ends_with_self {
            // Non-self transitions reach the end of the arm: leave the inner
            // loop so the outer dispatcher can branch to the new state.
            wrapped.push_str("break;\n");
        }
        wrapped.push('}');
        *code = wrapped;
    }
}

/// A generated CFG `case` statement represented as a Rust `match` expression
/// assigning `__pc`.  Case-match arms cannot be handled by replacing a
/// textual `__pc = T;`, so this parser recovers the selector/arms so the
/// inliner can turn the expression into a statement `match` whose arms run
/// target bodies directly.
struct ParsedCaseMatch {
    start: usize,
    end: usize,
    case_tmp: String,
    rust_ty: String,
    selector: String,
    arms: Vec<(String, usize)>,
}

const CASE_MATCH_MARKER: &str = "__pc = match ";

fn parse_case_match_at(code: &str, marker_pos: usize) -> Option<ParsedCaseMatch> {
    if !code[marker_pos..].starts_with(CASE_MATCH_MARKER) {
        return None;
    }
    let after_marker = &code[marker_pos + CASE_MATCH_MARKER.len()..];
    let tmp_len = after_marker
        .bytes()
        .take_while(|b| b.is_ascii_alphanumeric() || *b == b'_')
        .count();
    if tmp_len == 0 {
        return None;
    }
    let case_tmp = &after_marker[..tmp_len];
    let tail = &after_marker[tmp_len..];
    let tail_trimmed = tail.trim_start();
    if !tail_trimmed.starts_with('{') {
        return None;
    }
    let brace_offset = tail.len() - tail_trimmed.len();
    let let_needle = format!("let {case_tmp}:");
    let start = code[..marker_pos].rfind(&let_needle)?;
    if start > 0 {
        let before = code.as_bytes()[start - 1];
        if !before.is_ascii_whitespace() && before != b';' && before != b'{' && before != b'}' {
            return None;
        }
    }
    let header = code[start + let_needle.len()..marker_pos].trim_start();
    let eq = header.find(" = ")?;
    let rust_ty = header[..eq].trim();
    if rust_ty.is_empty() {
        return None;
    }
    let selector_tail = header[eq + 3..].trim_end();
    let selector = selector_tail.strip_suffix(';')?.trim_end();
    if selector.is_empty() {
        return None;
    }
    let arms_start = marker_pos + CASE_MATCH_MARKER.len() + tmp_len + brace_offset + 1;
    let rest = &code[arms_start..];
    let close_rel = rest.find("\n};")?;
    let close = arms_start + close_rel;
    let mut arms = Vec::new();
    for line in rest[..close_rel].lines() {
        let line = line.trim();
        if line.is_empty() {
            continue;
        }
        let arm = line.strip_suffix(',')?;
        let arrow = arm.rfind(" => ")?;
        let pattern = arm[..arrow].trim();
        let target: usize = arm[arrow + 4..].trim().parse().ok()?;
        if pattern.is_empty() {
            return None;
        }
        arms.push((pattern.to_owned(), target));
    }
    if arms.is_empty() {
        return None;
    }
    Some(ParsedCaseMatch {
        start,
        end: close + 3,
        case_tmp: case_tmp.to_owned(),
        rust_ty: rust_ty.to_owned(),
        selector: selector.to_owned(),
        arms,
    })
}

/// Inline states reached directly from generated case-match arms.
///
/// A case dispatch is emitted as `let __case = selector; __pc = match
/// __case { ... => T, ... };`.  Targets referenced only by that arm can be
/// executed inside the arm body instead: turn the expression into a
/// statement `match` and place the target state's code in its arm.  This
/// removes the `__pc` assignment, the outer-loop dispatch to T, and (for a
/// single-reference target) T's own `match __pc` arm without duplicating
/// code.  Tiny or moderately sized shared targets are tail-duplicated into
/// their arms within a bounded byte budget; a shared target is removed when
/// all of its references are in arms handled by the same rewrite.
fn inline_case_match_targets(cfg: &mut Cfg, entry: usize) {
    const MAX_SHARED_TARGET_LEN: usize = 1200;
    const MAX_SHARED_REFERENCES: usize = 16;
    const SHORT_SHARED_TARGET_LEN: usize = 64;
    const MAX_ADDED_BYTES: usize = 512 * 1024;
    let count = cfg.states.len();
    let mut codes: Vec<Option<String>> = cfg.states.clone();
    let mut active = vec![true; count];
    for index in 0..count {
        if codes[index].is_none() {
            active[index] = false;
        }
    }
    let mut added_bytes = 0usize;
    loop {
        let mut references = vec![0usize; count];
        if entry < count {
            references[entry] += 1;
        }
        for code in codes.iter().flatten() {
            for id in cfg_bare_ids(code) {
                if id < count {
                    references[id] += 1;
                }
            }
        }
        let mut changed = false;
        'sources: for source in 0..count {
            if !active[source] {
                continue;
            }
            let Some(code) = codes[source].clone() else {
                continue;
            };
            let mut search = 0usize;
            while let Some(relative) = code[search..].find(CASE_MATCH_MARKER) {
                let marker_pos = search + relative;
                let Some(parsed) = parse_case_match_at(&code, marker_pos) else {
                    search = marker_pos + CASE_MATCH_MARKER.len();
                    continue;
                };
                let mut arm_counts: Vec<(usize, usize)> = Vec::new();
                for (_, target) in &parsed.arms {
                    if let Some(slot) = arm_counts.iter_mut().find(|(id, _)| id == target) {
                        slot.1 += 1;
                    } else {
                        arm_counts.push((*target, 1));
                    }
                }
                let mut inlined = vec![false; parsed.arms.len()];
                let mut remove_targets = Vec::new();
                let mut growth = 0usize;
                let mut any = false;
                for &(target, arm_count) in &arm_counts {
                    if target >= count
                        || target == entry
                        || target == source
                        || !active[target]
                        || codes[target].is_none()
                    {
                        continue;
                    }
                    let references_for_target = references[target];
                    if references_for_target == 0 {
                        continue;
                    }
                    let target_code = codes[target].as_deref().unwrap_or("");
                    if target_code.contains(&format!("__pc = {target};")) {
                        // Self-loops stay as states; copying them into arms
                        // would only inflate code without removing a dispatch.
                        continue;
                    }
                    let target_len = target_code.trim_end().len();
                    let single_reference = references_for_target == 1;
                    let shared = references_for_target >= 2
                        && ((target_len <= SHORT_SHARED_TARGET_LEN)
                            || (target_len <= MAX_SHARED_TARGET_LEN
                                && references_for_target <= MAX_SHARED_REFERENCES
                                && arm_count == references_for_target));
                    if !single_reference && !shared {
                        continue;
                    }
                    let all_references_here = arm_count == references_for_target;
                    let added = if all_references_here && arm_count > 0 {
                        target_len.saturating_mul(arm_count - 1)
                    } else {
                        target_len.saturating_mul(arm_count)
                    };
                    if !single_reference && added_bytes + growth + added > MAX_ADDED_BYTES {
                        continue;
                    }
                    for (index, (_, arm_target)) in parsed.arms.iter().enumerate() {
                        if *arm_target == target {
                            inlined[index] = true;
                        }
                    }
                    if all_references_here {
                        remove_targets.push(target);
                    }
                    growth += added;
                    any = true;
                }
                if !any {
                    search = marker_pos + CASE_MATCH_MARKER.len();
                    continue;
                }
                let mut statement = format!(
                    "let {}: {} = {};\nmatch {} {{\n",
                    parsed.case_tmp, parsed.rust_ty, parsed.selector, parsed.case_tmp
                );
                for (index, (pattern, target)) in parsed.arms.iter().enumerate() {
                    if inlined[index] {
                        let body = codes[*target].as_deref().unwrap_or("").trim_end();
                        let _ = writeln!(statement, "{pattern} => {{\n{body}\n}},");
                    } else {
                        let _ = writeln!(statement, "{pattern} => {{ __pc = {target}; }},");
                    }
                }
                statement.push_str("};\n");
                let mut new_code = String::with_capacity(
                    code.len() - (parsed.end - parsed.start) + statement.len(),
                );
                new_code.push_str(&code[..parsed.start]);
                new_code.push_str(&statement);
                new_code.push_str(&code[parsed.end..]);
                for target in remove_targets {
                    if active[target] {
                        codes[target] = None;
                        active[target] = false;
                    }
                }
                added_bytes += growth;
                codes[source] = Some(new_code);
                changed = true;
                break 'sources;
            }
        }
        if !changed {
            break;
        }
    }
    cfg.states = codes;
}

/// Inline transitions to states that are referenced from exactly one place.
///
/// A state's code only transfers control through `__pc = N;` statements (or
/// through `=> N` arms of a generated case match, which are conservatively
/// counted as references but not rewritten here).  Replacing the unique
/// `__pc = T;` with T's body removes one dispatch without duplicating code;
/// because the replacement also works inside conditional branches, nested
/// targets can be folded iteratively.  Loops and join blocks stay as states.
fn inline_single_reference_targets(cfg: &mut Cfg, entry: usize) {
    let count = cfg.states.len();
    let mut codes: Vec<Option<String>> = cfg.states.clone();
    let mut active = vec![true; count];
    for index in 0..count {
        if codes[index].is_none() {
            active[index] = false;
        }
    }
    loop {
        let mut references = vec![0usize; count];
        if entry < count {
            references[entry] += 1;
        }
        for code in codes.iter().flatten() {
            for id in cfg_bare_ids(code) {
                if id < count {
                    references[id] += 1;
                }
            }
        }
        let mut changed = false;
        for target in 0..count {
            if !active[target] || target == entry || references[target] != 1 {
                continue;
            }
            let needle = format!("__pc = {target};");
            let mut occurrence: Option<(usize, usize)> = None;
            let mut occurrences = 0usize;
            for (source, code) in codes.iter().enumerate() {
                if !active[source] {
                    continue;
                }
                let Some(code) = code else { continue };
                let mut search_from = 0usize;
                while let Some(relative) = code[search_from..].find(&needle) {
                    let position = search_from + relative;
                    occurrences += 1;
                    if occurrences == 1 {
                        occurrence = Some((source, position));
                    } else {
                        break;
                    }
                    search_from = position + needle.len();
                }
                if occurrences > 1 {
                    break;
                }
            }
            if occurrences != 1 {
                continue;
            }
            let (source, position) = occurrence.expect("one occurrence");
            if source == target {
                continue;
            }
            let Some(target_code) = codes[target].take() else {
                continue;
            };
            let Some(mut source_code) = codes[source].take() else {
                continue;
            };
            source_code.replace_range(position..position + needle.len(), target_code.trim_end());
            codes[source] = Some(source_code);
            active[target] = false;
            changed = true;
            break;
        }
        if !changed {
            break;
        }
    }
    cfg.states = codes;
}

/// Tail-duplicate tiny transition-only states that are entered from a few
/// branches.  Copying a handful of bytes of `__pc = target;` or a short block
/// removes a dispatch on every entry, at the cost of bounded code growth.
fn inline_small_shared_targets(cfg: &mut Cfg, entry: usize) {
    const MAX_TARGET_LEN: usize = 1200;
    const MAX_REFERENCES: usize = 16;
    const MAX_ADDED_BYTES: usize = 512 * 1024;
    let count = cfg.states.len();
    let mut codes: Vec<Option<String>> = cfg.states.clone();
    let mut active = vec![true; count];
    for index in 0..count {
        if codes[index].is_none() {
            active[index] = false;
        }
    }
    let mut added_bytes = 0usize;
    loop {
        let mut references = vec![0usize; count];
        if entry < count {
            references[entry] += 1;
        }
        for code in codes.iter().flatten() {
            for id in cfg_bare_ids(code) {
                if id < count {
                    references[id] += 1;
                }
            }
        }
        let mut changed = false;
        for target in 0..count {
            if !active[target] || target == entry {
                continue;
            }
            let Some(target_code) = codes[target].clone() else {
                continue;
            };
            let reference_count = references[target];
            if !(2..=MAX_REFERENCES).contains(&reference_count)
                || target_code.len() > MAX_TARGET_LEN
            {
                continue;
            }
            let needle = format!("__pc = {target};");
            if target_code.contains(&needle) {
                continue;
            }
            let occurrences: usize = codes
                .iter()
                .enumerate()
                .filter(|(source, _)| active[*source])
                .filter_map(|(_, code)| code.as_ref())
                .map(|code| code.matches(&needle).count())
                .sum();
            if occurrences != reference_count {
                // Some reference is not a plain `__pc = N;` transition (for
                // example a case-match arm); leave those states untouched.
                continue;
            }
            let growth = target_code
                .trim_end()
                .len()
                .saturating_mul(reference_count - 1);
            if added_bytes + growth > MAX_ADDED_BYTES {
                continue;
            }
            for source in 0..count {
                if !active[source] {
                    continue;
                }
                let Some(code) = codes[source].clone() else {
                    continue;
                };
                if !code.contains(&needle) {
                    continue;
                }
                let replacement = target_code.trim_end();
                codes[source] = Some(code.replace(&needle, replacement));
            }
            active[target] = false;
            codes[target] = None;
            added_bytes += growth;
            changed = true;
            break;
        }
        if !changed {
            break;
        }
    }
    cfg.states = codes;
}
