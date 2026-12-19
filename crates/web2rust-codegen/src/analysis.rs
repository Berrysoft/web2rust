//! Name resolution and type information for the Tangle-generated Pascal
//! programs compiled by web2rust.
//!
//! The model covers what POOLtype and Tangle themselves use: integer
//! subranges, characters, booleans, fixed-size (possibly multi-dimensional)
//! arrays, records, character files, global and local variables, constants,
//! procedures and functions with value or `var` parameters.  Unsupported
//! constructs produce source-located diagnostics rather than being silently
//! miscompiled.

use std::collections::{HashMap, HashSet};

use web2rust_pascal::{
    BinaryOp, Block, ConstDecl, Diagnostic, Expr, ExprKind, FieldDecl, Program, RoutineDecl, Span,
    Stmt, StmtKind, TypeKind, TypeSpec, UnaryOp, VariantPart,
};

use crate::{CodegenOptions, TargetKind};

/// A fully resolved type.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Type {
    /// An unconstrained Pascal `integer` (32-bit signed in this dialect).
    Integer,
    /// A subrange of integers.  Stored in an `i32`; its bounds matter for
    /// array indexing and diagnostics.
    IntegerRange {
        lo: i64,
        hi: i64,
    },
    /// Pascal `real` (IEEE double in the generated Rust).
    Real,
    Char,
    Boolean,
    /// A fixed-size array with a lower bound and a zero-based length.
    /// Generated Rust uses `Box<[T]>` for tables/buffers so large data does not
    /// live in `ProgramState`; tiny scalar arrays (the line-breaking width and
    /// demerit arrays) are emitted inline as `[T; N]`.
    Array {
        base: i64,
        len: usize,
        element: Box<Type>,
    },
    /// A program-global array whose high bound is a runtime capacity, written
    /// as `array[base..host_capacity('name', default) ± offset] of element`.
    /// The initial Rust storage is allocated from the configured capacity;
    /// locals, record fields and parameters cannot hold runtime-sized arrays.
    DynamicArray {
        base: i64,
        key: String,
        default_hi: i64,
        offset: i64,
        element: Box<Type>,
    },
    /// A record type.  `name` is the generated Rust struct name.
    Record {
        name: String,
        fields: Vec<RecordField>,
    },
    /// A Pascal variant record, represented by a `UnsafeCell` wrapping a
    /// generated `#[repr(C)]` union with typed overlay accessors (for TeX's
    /// `two_halves` and `memory_word`).
    VariantRecord { name: String },
    /// A file of chars.  Tangle and POOLtype only use character files.
    File(Box<Type>),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RecordField {
    pub name: String,
    pub spelling: String,
    pub ty: Type,
}

/// One resolved field path inside a variant record.  Intermediate members
/// (a nested record as a whole) and leaves are both listed.
#[derive(Debug, Clone)]
pub struct VariantMember {
    pub path: Vec<String>,
    pub offset: usize,
    pub width: usize,
    pub ty: Type,
}

#[derive(Debug, Clone)]
pub struct VariantRecordInfo {
    pub name: String,
    pub size: usize,
    pub members: Vec<VariantMember>,
    /// Top-level fixed fields in declaration order.
    pub fixed: Vec<VariantField>,
    /// Top-level fields of each variant arm in declaration order.
    pub arms: Vec<Vec<VariantField>>,
}

/// One top-level record field used to build the union arm layouts.
#[derive(Debug, Clone)]
pub struct VariantField {
    pub name: String,
    pub ty: Type,
}

impl Type {
    pub fn is_integer(&self) -> bool {
        matches!(self, Type::Integer | Type::IntegerRange { .. })
    }

    pub fn is_ordinal(&self) -> bool {
        self.is_integer() || matches!(self, Type::Char)
    }

    pub fn is_file(&self) -> bool {
        matches!(self, Type::File(_))
    }

    /// True when the Rust representation of this type implements `Copy`.
    pub fn is_copy(&self) -> bool {
        match self {
            Type::Integer | Type::IntegerRange { .. } | Type::Real | Type::Char | Type::Boolean => {
                true
            }
            Type::Array { .. } | Type::DynamicArray { .. } => false,
            Type::Record { fields, .. } => fields.iter().all(|field| field.ty.is_copy()),
            Type::VariantRecord { .. } => false,
            Type::File(_) => false,
        }
    }

    /// The Rust type used for a value of this Pascal type.
    pub fn rust_type(&self) -> Result<String, String> {
        match self {
            Type::Integer | Type::IntegerRange { .. } => Ok("i32".to_owned()),
            Type::Real => Ok("f64".to_owned()),
            Type::Char => Ok("u8".to_owned()),
            Type::Boolean => Ok("bool".to_owned()),
            Type::Array { element, .. } | Type::DynamicArray { element, .. } => {
                let element = element.rust_type()?;
                Ok(format!("Box<[{element}]>"))
            }
            Type::Record { name, .. } => Ok(name.clone()),
            Type::VariantRecord { name } => Ok(name.clone()),
            Type::File(element) => {
                let _ = element;
                Ok("runtime::TextFile".to_owned())
            }
        }
    }

    /// A Rust expression for the default value of a variable of this type.
    /// Pascal locals are undefined until assigned; zero/default initialisation
    /// is deterministic and harmless for the programs in this repository.
    pub fn default_value(&self) -> Result<String, String> {
        match self {
            Type::Integer | Type::IntegerRange { .. } => Ok("0i32".to_owned()),
            Type::Real => Ok("0.0f64".to_owned()),
            Type::Char => Ok("0u8".to_owned()),
            Type::Boolean => Ok("false".to_owned()),
            Type::Array { len, element, .. } => {
                let inner = element.default_value()?;
                Ok(format!("vec![{inner}; {len}].into_boxed_slice()"))
            }
            Type::DynamicArray { .. } => Err(
                "runtime-sized arrays are only supported as program globals".to_owned(),
            ),
            Type::Record { name, fields } => {
                let mut text = format!("{name} {{");
                for field in fields {
                    let value = field.ty.default_value()?;
                    text.push_str(&format!(" f_{}: {value},", field.name));
                }
                text.push_str(" }");
                Ok(text)
            }
            Type::VariantRecord { name } => Ok(format!("{name}::default()")),
            Type::File(_) => Ok("runtime::TextFile::closed()".to_owned()),
        }
    }

    /// A human-readable type description for diagnostics.
    pub fn describe(&self) -> String {
        match self {
            Type::Integer => "integer".to_owned(),
            Type::IntegerRange { lo, hi } => format!("integer subrange {lo}..{hi}"),
            Type::Real => "real".to_owned(),
            Type::Char => "char".to_owned(),
            Type::Boolean => "boolean".to_owned(),
            Type::Array { len, element, .. } => {
                format!("array of {len} x {}", element.describe())
            }
            Type::DynamicArray {
                key,
                default_hi,
                offset,
                element,
                ..
            } => format!(
                "runtime-sized array of {} (capacity {key}, default {default_hi}{offset:+})",
                element.describe()
            ),
            Type::Record { name, .. } => format!("record {name}"),
            Type::VariantRecord { name } => format!("variant record {name}"),
            Type::File(element) => format!("file of {}", element.describe()),
        }
    }

    /// Can a value of this type be stored in a variable/field/local?
    fn is_storable(&self) -> bool {
        match self {
            Type::File(_) => false,
            Type::Array { element, .. } => element.is_storable(),
            Type::DynamicArray { .. } => false,
            Type::Record { fields, .. } => fields.iter().all(|field| field.ty.is_storable()),
            Type::VariantRecord { .. } => true,
            _ => true,
        }
    }

    /// A program-level variable may be a bound file or an ordinary value.
    fn is_field_type(&self) -> bool {
        match self {
            Type::File(_) => true,
            Type::Array { element, .. } => {
                matches!(element.as_ref(), Type::File(_)) || element.is_storable()
            }
            Type::DynamicArray { element, .. } => element.is_storable(),
            _ => self.is_storable(),
        }
    }
}

/// Compatibility rules for assigning/passing Pascal values.
pub fn compatible(expected: &Type, actual: &Type) -> bool {
    match (expected, actual) {
        (l, r) if l.is_integer() && r.is_integer() => true,
        (Type::Real, Type::Real) => true,
        (Type::Real, r) if r.is_integer() => true,
        (l, Type::Real) if l.is_integer() => true,
        (Type::Char, Type::Char) => true,
        (Type::Boolean, Type::Boolean) => true,
        (Type::Record { name: ln, .. }, Type::Record { name: rn, .. }) => ln == rn,
        (Type::VariantRecord { name: ln }, Type::VariantRecord { name: rn }) => ln == rn,
        (
            Type::Array {
                len: ll,
                element: le,
                ..
            },
            Type::Array {
                len: rl,
                element: re,
                ..
            },
        ) => ll == rl && compatible(le, re),
        (
            Type::DynamicArray { element: le, .. },
            Type::DynamicArray { element: re, .. },
        ) => compatible(le, re),
        (Type::File(le), Type::File(re)) => compatible(le, re),
        _ => false,
    }
}

/// Collected constants usable in type bounds and constant expressions.
#[derive(Debug, Clone, Default)]
pub struct Constants {
    expressions: HashMap<String, Expr>,
    values: HashMap<String, i64>,
    /// Constants whose value is a string literal (for example TeX's
    /// `poolname`); these are not integer constants and are resolved lazily
    /// by the emitter.
    strings: HashMap<String, Vec<u8>>,
}

impl Constants {
    fn from_decls(decls: &[ConstDecl]) -> Result<Self, Diagnostic> {
        let mut expressions = HashMap::new();
        for decl in decls {
            if expressions
                .insert(decl.name.name.clone(), decl.value.clone())
                .is_some()
            {
                return Err(Diagnostic::new(
                    format!(
                        "constant `{}` is declared more than once",
                        decl.name.spelling
                    ),
                    decl.name.span,
                ));
            }
        }
        let mut strings = HashMap::new();
        for (name, expr) in &expressions {
            if let ExprKind::String(bytes) = &expr.kind {
                strings.insert(name.clone(), bytes.clone());
            }
        }
        let mut constants = Self {
            expressions,
            values: HashMap::new(),
            strings,
        };
        let names: Vec<String> = constants.expressions.keys().cloned().collect();
        for name in names {
            if constants.strings.contains_key(&name) {
                continue;
            }
            let span = constants
                .expressions
                .get(&name)
                .map(|expr| expr.span)
                .unwrap_or_default();
            let mut stack = Vec::new();
            constants.resolve(&name, span, &mut stack)?;
        }
        Ok(constants)
    }

    pub fn get(&self, name: &str) -> Option<i64> {
        self.values.get(name).copied()
    }

    pub fn get_string(&self, name: &str) -> Option<&[u8]> {
        self.strings.get(name).map(Vec::as_slice)
    }

    fn resolve(
        &mut self,
        name: &str,
        span: Span,
        stack: &mut Vec<String>,
    ) -> Result<i64, Diagnostic> {
        if let Some(value) = self.values.get(name) {
            return Ok(*value);
        }
        let Some(expr) = self.expressions.get(name).cloned() else {
            return Err(Diagnostic::new(format!("unknown constant `{name}`"), span));
        };
        if stack.iter().any(|entry| entry == name) {
            return Err(Diagnostic::new(
                format!("constant `{name}` is defined recursively"),
                span,
            ));
        }
        stack.push(name.to_owned());
        let value = self.eval(&expr, stack)?;
        stack.pop();
        self.values.insert(name.to_owned(), value);
        Ok(value)
    }

    fn eval(&mut self, expr: &Expr, stack: &mut Vec<String>) -> Result<i64, Diagnostic> {
        match &expr.kind {
            ExprKind::Integer(value) => Ok(*value),
            ExprKind::Real(_) => Err(Diagnostic::new(
                "real constants are not supported yet",
                expr.span,
            )),
            ExprKind::Char(byte) => Ok(i64::from(*byte)),
            ExprKind::Designator(designator) if designator.selectors.is_empty() => {
                self.resolve(&designator.name.name, designator.span, stack)
            }
            ExprKind::Unary { op, operand } => {
                let value = self.eval(operand, stack)?;
                match op {
                    UnaryOp::Plus => Ok(value),
                    UnaryOp::Minus => value
                        .checked_neg()
                        .ok_or_else(|| Diagnostic::new("constant overflow", expr.span)),
                    UnaryOp::Not => Err(Diagnostic::new(
                        "`not` is not an integer constant operation",
                        expr.span,
                    )),
                }
            }
            ExprKind::Binary { op, left, right } => {
                let lhs = self.eval(left, stack)?;
                let rhs = self.eval(right, stack)?;
                let value = match op {
                    BinaryOp::Add => lhs.checked_add(rhs),
                    BinaryOp::Sub => lhs.checked_sub(rhs),
                    BinaryOp::Mul => lhs.checked_mul(rhs),
                    BinaryOp::Div => {
                        if rhs == 0 {
                            return Err(Diagnostic::new("division by zero in constant", expr.span));
                        }
                        lhs.checked_div(rhs)
                    }
                    BinaryOp::Mod => {
                        if rhs == 0 {
                            return Err(Diagnostic::new("division by zero in constant", expr.span));
                        }
                        lhs.checked_rem(rhs)
                    }
                    _ => {
                        return Err(Diagnostic::new(
                            "operator is not supported in an integer constant expression",
                            expr.span,
                        ));
                    }
                };
                value.ok_or_else(|| Diagnostic::new("constant overflow", expr.span))
            }
            _ => Err(Diagnostic::new(
                "expected a constant integer expression",
                expr.span,
            )),
        }
    }
}

/// Resolves named types and subrange bounds for one block.
pub struct TypeEnv<'a> {
    decls: HashMap<String, &'a TypeSpec>,
    resolved: HashMap<String, Type>,
    constants: &'a Constants,
    variable_names: HashSet<String>,
    next_record: usize,
    variant_records: Vec<VariantRecordInfo>,
}

impl<'a> TypeEnv<'a> {
    pub fn build(block: &'a Block, constants: &'a Constants) -> Result<Self, Diagnostic> {
        let mut decls = HashMap::new();
        for decl in &block.type_decls {
            if decls.insert(decl.name.name.clone(), &decl.ty).is_some() {
                return Err(Diagnostic::new(
                    format!("type `{}` is declared more than once", decl.name.spelling),
                    decl.name.span,
                ));
            }
        }
        let mut env = Self {
            decls,
            resolved: HashMap::new(),
            constants,
            variable_names: block
                .var_decls
                .iter()
                .flat_map(|decl| decl.names.iter().map(|name| name.name.clone()))
                .collect(),
            next_record: 0,
            variant_records: Vec::new(),
        };
        let names: Vec<(String, Span)> = env
            .decls
            .iter()
            .map(|(name, spec)| (name.clone(), spec.span))
            .collect();
        for (name, span) in names {
            let mut stack = Vec::new();
            env.resolve_named(&name, span, &mut stack, Some(&name))?;
        }
        Ok(env)
    }

    pub fn resolve_spec(&mut self, spec: &TypeSpec) -> Result<Type, Diagnostic> {
        let mut stack = Vec::new();
        self.resolve_spec_inner(spec, &mut stack, None)
    }

    fn resolve_named(
        &mut self,
        name: &str,
        span: Span,
        stack: &mut Vec<String>,
        suggested: Option<&str>,
    ) -> Result<Type, Diagnostic> {
        if let Some(ty) = self.resolved.get(name) {
            return Ok(ty.clone());
        }
        if let Some(spec) = self.decls.get(name).copied() {
            if stack.iter().any(|entry| entry == name) {
                return Err(Diagnostic::new(
                    format!("type `{name}` is defined recursively"),
                    span,
                ));
            }
            stack.push(name.to_owned());
            let ty = self.resolve_spec_inner(spec, stack, suggested.or(Some(name)))?;
            stack.pop();
            self.resolved.insert(name.to_owned(), ty.clone());
            return Ok(ty);
        }
        match name {
            "integer" => Ok(Type::Integer),
            "real" => Ok(Type::Real),
            "char" => Ok(Type::Char),
            "boolean" => Ok(Type::Boolean),
            _ => Err(Diagnostic::new(format!("unknown type `{name}`"), span)),
        }
    }

    fn resolve_spec_inner(
        &mut self,
        spec: &TypeSpec,
        stack: &mut Vec<String>,
        suggested: Option<&str>,
    ) -> Result<Type, Diagnostic> {
        match &spec.kind {
            TypeKind::Named(ident) => self.resolve_named(&ident.name, ident.span, stack, suggested),
            TypeKind::Subrange { low, high } => {
                let (lo, hi) = match (self.const_eval(low), self.const_eval(high)) {
                    (Ok(lo), Ok(hi)) => (lo, hi),
                    // Local variables and named types may use a runtime
                    // capacity variable as a subrange bound (for example
                    // `k: 0..buf_size`).  Such subranges are represented as
                    // ordinary 32-bit integers; the compiler does not emit
                    // range checks for subranges anyway.  Unknown identifiers
                    // still produce the original constant-expression error.
                    (Err(_), _) | (_, Err(_))
                        if self.is_runtime_bound(low) && self.is_runtime_bound(high) =>
                    {
                        return Ok(Type::Integer);
                    }
                    (low_result, high_result) => (low_result?, high_result?),
                };
                if lo > hi {
                    return Err(Diagnostic::new(
                        format!("subrange lower bound {lo} exceeds upper bound {hi}"),
                        spec.span,
                    ));
                }
                if lo < i32::MIN as i64 || hi > i32::MAX as i64 {
                    return Err(Diagnostic::new(
                        "subrange bounds do not fit in a 32-bit integer",
                        spec.span,
                    ));
                }
                Ok(Type::IntegerRange { lo, hi })
            }
            TypeKind::Array { index, element } => {
                // Runtime-sized global arrays: `array[base..
                // host_capacity('key', default) ± offset] of T`.
                if let TypeKind::Subrange { low, high } = &index.kind {
                    let base = self.const_eval(low)?;
                    if let Some((key, default_hi, offset)) = self.extract_dynamic_bound(high) {
                        let default_high = default_hi.checked_add(offset).ok_or_else(|| {
                            Diagnostic::new("runtime array bound overflow", index.span)
                        })?;
                        if default_high < base {
                            return Err(Diagnostic::new(
                                "runtime array default upper bound is below its lower bound",
                                index.span,
                            ));
                        }
                        let element = self.resolve_spec_inner(element, stack, None)?;
                        if !element.is_storable() && !element.is_file() {
                            return Err(Diagnostic::new(
                                "arrays of records containing files are not supported",
                                spec.span,
                            ));
                        }
                        return Ok(Type::DynamicArray {
                            base,
                            key,
                            default_hi,
                            offset,
                            element: Box::new(element),
                        });
                    }
                }
                let index_ty = self.resolve_spec_inner(index, stack, None)?;
                let (lo, hi) = match &index_ty {
                    Type::Char => (0i64, 255i64),
                    Type::IntegerRange { lo, hi } => (*lo, *hi),
                    Type::Integer => {
                        return Err(Diagnostic::new(
                            "array index type must have finite bounds",
                            index.span,
                        ));
                    }
                    other => {
                        return Err(Diagnostic::new(
                            format!(
                                "array index type must be an ordinal type, found `{}`",
                                other.describe()
                            ),
                            index.span,
                        ));
                    }
                };
                if lo > hi {
                    return Err(Diagnostic::new("array index subrange is empty", index.span));
                }
                let count = (hi as i128) - (lo as i128) + 1;
                let len = usize::try_from(count).map_err(|_| {
                    Diagnostic::new("array is too large for this target", spec.span)
                })?;
                if len == 0 {
                    return Err(Diagnostic::new("array cannot have zero length", spec.span));
                }
                let element = self.resolve_spec_inner(element, stack, None)?;
                if !element.is_storable() && !element.is_file() {
                    return Err(Diagnostic::new(
                        "arrays of records containing files are not supported",
                        spec.span,
                    ));
                }
                Ok(Type::Array {
                    base: lo,
                    len,
                    element: Box::new(element),
                })
            }
            TypeKind::Record(fields) => {
                let name = match suggested {
                    Some(name) => format!("Rec_{}", sanitize_ident(name)),
                    None => {
                        let index = self.next_record;
                        self.next_record += 1;
                        format!("Rec_inline_{index}")
                    }
                };
                let fields = self.resolve_fields(fields, stack)?;
                Ok(Type::Record { name, fields })
            }
            TypeKind::VariantRecord { fixed, variant } => {
                self.resolve_variant_record(spec, fixed, variant, stack, suggested)
            }
            TypeKind::File(element) => {
                let element = self.resolve_spec_inner(element, stack, None)?;
                if !element.is_storable() {
                    return Err(Diagnostic::new(
                        "files of this element type are not supported by this subset",
                        spec.span,
                    ));
                }
                Ok(Type::File(Box::new(element)))
            }
        }
    }

    fn resolve_fields(
        &mut self,
        fields: &[FieldDecl],
        stack: &mut Vec<String>,
    ) -> Result<Vec<RecordField>, Diagnostic> {
        let mut resolved = Vec::new();
        for field in fields {
            let ty = self.resolve_spec_inner(&field.ty, stack, None)?;
            if matches!(ty, Type::File(_)) || !ty.is_storable() {
                return Err(Diagnostic::new(
                    format!("record field of type `{}` is not storable", ty.describe()),
                    field.ty.span,
                ));
            }
            for name in &field.names {
                if resolved
                    .iter()
                    .any(|existing: &RecordField| existing.name == name.name)
                {
                    return Err(Diagnostic::new(
                        format!(
                            "record field `{}` is declared more than once",
                            name.spelling
                        ),
                        name.span,
                    ));
                }
                resolved.push(RecordField {
                    name: name.name.clone(),
                    spelling: name.spelling.clone(),
                    ty: ty.clone(),
                });
            }
        }
        Ok(resolved)
    }

    fn resolve_variant_record(
        &mut self,
        spec: &TypeSpec,
        fixed: &[FieldDecl],
        variant: &VariantPart,
        stack: &mut Vec<String>,
        suggested: Option<&str>,
    ) -> Result<Type, Diagnostic> {
        let name = match suggested {
            Some(name) => format!("Rec_{}", sanitize_ident(name)),
            None => {
                let index = self.next_record;
                self.next_record += 1;
                format!("Rec_variant_{index}")
            }
        };
        let mut members: Vec<VariantMember> = Vec::new();
        let mut fixed_fields: Vec<VariantField> = Vec::new();
        let mut fixed_width = 0usize;
        for field in fixed {
            let ty = self.resolve_spec_inner(&field.ty, stack, None)?;
            if matches!(ty, Type::File(_)) || !ty.is_storable() {
                return Err(Diagnostic::new(
                    format!("record field of type `{}` is not storable", ty.describe()),
                    field.ty.span,
                ));
            }
            let width = self.type_byte_width(&ty, field.ty.span)?;
            for field_name in &field.names {
                let path = vec![field_name.name.clone()];
                self.append_variant_members(
                    &ty,
                    &path,
                    fixed_width,
                    &mut members,
                    field_name.span,
                )?;
                fixed_fields.push(VariantField {
                    name: field_name.name.clone(),
                    ty: ty.clone(),
                });
                fixed_width += width;
            }
        }
        let mut size = fixed_width;
        let mut arm_fields: Vec<Vec<VariantField>> = Vec::new();
        for arm in &variant.arms {
            let mut offset = fixed_width;
            let mut fields = Vec::new();
            for field in &arm.fields {
                let ty = self.resolve_spec_inner(&field.ty, stack, None)?;
                if matches!(ty, Type::File(_)) || !ty.is_storable() {
                    return Err(Diagnostic::new(
                        format!("record field of type `{}` is not storable", ty.describe()),
                        field.ty.span,
                    ));
                }
                let width = self.type_byte_width(&ty, field.ty.span)?;
                for field_name in &field.names {
                    let path = vec![field_name.name.clone()];
                    self.append_variant_members(
                        &ty,
                        &path,
                        offset,
                        &mut members,
                        field_name.span,
                    )?;
                    fields.push(VariantField {
                        name: field_name.name.clone(),
                        ty: ty.clone(),
                    });
                    offset += width;
                }
            }
            size = size.max(offset);
            arm_fields.push(fields);
        }
        // Reject two field paths that are identical (same arm or across
        // spelling variants); TeX's two variant records have none.
        for (index, member) in members.iter().enumerate() {
            if members[..index]
                .iter()
                .any(|existing| existing.path == member.path)
            {
                return Err(Diagnostic::new(
                    format!(
                        "record field `{}` is declared more than once",
                        member.path.join(".")
                    ),
                    spec.span,
                ));
            }
        }
        if !self.variant_records.iter().any(|info| info.name == name) {
            self.variant_records.push(VariantRecordInfo {
                name: name.clone(),
                size,
                members,
                fixed: fixed_fields,
                arms: arm_fields,
            });
        }
        Ok(Type::VariantRecord { name })
    }

    fn append_variant_members(
        &self,
        ty: &Type,
        path: &[String],
        offset: usize,
        out: &mut Vec<VariantMember>,
        span: Span,
    ) -> Result<usize, Diagnostic> {
        let width = self.type_byte_width(ty, span)?;
        out.push(VariantMember {
            path: path.to_vec(),
            offset,
            width,
            ty: ty.clone(),
        });
        match ty {
            Type::Record { fields, .. } => {
                let mut child_offset = 0usize;
                for field in fields {
                    let mut child_path = path.to_vec();
                    child_path.push(field.name.clone());
                    self.append_variant_members(
                        &field.ty,
                        &child_path,
                        offset + child_offset,
                        out,
                        span,
                    )?;
                    child_offset += self.type_byte_width(&field.ty, span)?;
                }
            }
            Type::VariantRecord { name } => {
                let Some(info) = self.variant_records.iter().find(|info| &info.name == name)
                else {
                    return Err(Diagnostic::new(
                        format!("internal error: unresolved variant record `{name}`"),
                        span,
                    ));
                };
                let children = info.members.clone();
                for child in children {
                    let mut child_path = path.to_vec();
                    child_path.extend(child.path);
                    out.push(VariantMember {
                        path: child_path,
                        offset: offset + child.offset,
                        width: child.width,
                        ty: child.ty,
                    });
                }
            }
            Type::Array { .. } | Type::File(_) => {
                return Err(Diagnostic::new(
                    "arrays/files as variant record fields are not supported",
                    span,
                ));
            }
            _ => {}
        }
        Ok(width)
    }

    fn type_byte_width(&self, ty: &Type, span: Span) -> Result<usize, Diagnostic> {
        Ok(match ty {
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
                let mut width = 0usize;
                for field in fields {
                    width += self.type_byte_width(&field.ty, span)?;
                }
                width
            }
            Type::VariantRecord { name } => self
                .variant_records
                .iter()
                .find(|info| &info.name == name)
                .map(|info| info.size)
                .ok_or_else(|| {
                    Diagnostic::new(
                        format!("variant record `{name}` is not resolved yet"),
                        span,
                    )
                })?,
            Type::Array { len, element, .. } => len * self.type_byte_width(element, span)?,
            Type::DynamicArray { .. } => {
                return Err(Diagnostic::new(
                    "runtime-sized arrays cannot be stored in fixed-layout records",
                    span,
                ));
            }
            Type::File(_) => {
                return Err(Diagnostic::new(
                    "files cannot be stored inside variant records",
                    span,
                ));
            }
        })
    }

    fn const_eval(&self, expr: &Expr) -> Result<i64, Diagnostic> {
        let mut constants = Constants {
            expressions: HashMap::new(),
            values: self.constants.values.clone(),
            strings: self.constants.strings.clone(),
        };
        // `eval` only needs the already evaluated values; a cloned map is
        // cheap for the small constant sets Tangle emits.
        let mut stack = Vec::new();
        constants.eval(expr, &mut stack)
    }

    /// Recognise `host_capacity('key', default)` plus optional integer
    /// offsets (`+ n` / `- n`) in a runtime array's upper bound.
    fn extract_dynamic_bound(&self, expr: &Expr) -> Option<(String, i64, i64)> {
        match &expr.kind {
            ExprKind::Call { name, args }
                if matches!(name.name.as_str(), "host_capacity" | "hostcapacity")
                    && args.len() == 2 =>
            {
                let key = match &args[0].value.kind {
                    ExprKind::String(bytes) => String::from_utf8_lossy(bytes).into_owned(),
                    ExprKind::Char(byte) => String::from_utf8(vec![*byte]).ok()?,
                    _ => return None,
                };
                let default_hi = self.const_eval(&args[1].value).ok()?;
                Some((key, default_hi, 0))
            }
            ExprKind::Binary { op, left, right } => match op {
                BinaryOp::Sub => {
                    let (key, default_hi, offset) = self.extract_dynamic_bound(left)?;
                    let delta = self.const_eval(right).ok()?;
                    Some((key, default_hi, offset.checked_sub(delta)?))
                }
                BinaryOp::Add => {
                    if let Some((key, default_hi, offset)) =
                        self.extract_dynamic_bound(left)
                    {
                        let delta = self.const_eval(right).ok()?;
                        Some((key, default_hi, offset.checked_add(delta)?))
                    } else {
                        let (key, default_hi, offset) =
                            self.extract_dynamic_bound(right)?;
                        let delta = self.const_eval(left).ok()?;
                        Some((key, default_hi, offset.checked_add(delta)?))
                    }
                }
                _ => None,
            },
            _ => None,
        }
    }

    fn is_runtime_bound(&self, expr: &Expr) -> bool {
        match &expr.kind {
            ExprKind::Integer(_) | ExprKind::Char(_) => true,
            ExprKind::Designator(designator) if designator.selectors.is_empty() => {
                self.variable_names.contains(&designator.name.name)
            }
            ExprKind::Unary { op, operand } => {
                matches!(op, UnaryOp::Plus | UnaryOp::Minus) && self.is_runtime_bound(operand)
            }
            ExprKind::Binary { op, left, right } => {
                matches!(
                    op,
                    BinaryOp::Add
                        | BinaryOp::Sub
                        | BinaryOp::Mul
                        | BinaryOp::Div
                        | BinaryOp::Mod
                ) && self.is_runtime_bound(left)
                    && self.is_runtime_bound(right)
            }
            _ => false,
        }
    }
}

fn sanitize_ident(name: &str) -> String {
    name.chars()
        .map(|ch| {
            if ch.is_ascii_alphanumeric() || ch == '_' {
                ch
            } else {
                '_'
            }
        })
        .collect()
}

/// One externally supplied input file parameter (Simple CLI mode).
#[derive(Debug, Clone)]
pub struct InputBinding {
    pub param: String,
}

#[derive(Debug, Clone)]
pub struct GlobalInfo {
    pub name: String,
    pub ty: Type,
    pub span: Span,
    /// Set when this global is a program file parameter bound from the
    /// host (input or output depending on the target's CLI mode).
    pub file_param: Option<String>,
}

#[derive(Debug, Clone)]
pub struct ParamInfo {
    pub name: String,
    pub ty: Type,
    pub by_ref: bool,
    pub span: Span,
}

#[derive(Debug, Clone)]
pub struct LocalInfo {
    pub name: String,
    pub ty: Type,
    pub span: Span,
}

pub struct RoutineInfo<'a> {
    pub decl: &'a RoutineDecl,
    pub params: Vec<ParamInfo>,
    pub param_index: HashMap<String, usize>,
    pub locals: Vec<LocalInfo>,
    pub local_index: HashMap<String, usize>,
    pub return_type: Option<Type>,
    /// True when the body contains a goto and therefore must be lowered to
    /// a state machine.
    pub has_goto: bool,
}

pub struct ProgramAnalysis<'a> {
    pub program: &'a Program,
    pub globals: Vec<GlobalInfo>,
    pub global_index: HashMap<String, usize>,
    pub routines: Vec<RoutineInfo<'a>>,
    pub routine_index: HashMap<String, usize>,
    pub constants: Constants,
    pub inputs: Vec<InputBinding>,
    pub program_name: String,
    pub input_extension: Option<String>,
    pub synopsis: String,
    pub target: TargetKind,
    /// Lower array indices through unchecked helpers (debug assertions stay).
    pub unchecked_array_index: bool,
    /// Unique record struct definitions reachable from variables/params.
    pub records: Vec<(String, Vec<RecordField>)>,
    /// Variant record layouts (TeX's `two_halves`, `memory_word`).
    pub variant_records: Vec<VariantRecordInfo>,
}

pub fn builtin_procedure_names() -> &'static [&'static str] {
    &[
        "write", "writeln", "read", "readln", "reset", "rewrite", "get", "put", "close", "break",
        "breakin", "fail", "halt", "setpos", "set_pos", "host_tex_banner", "hosttexbanner",
    ]
}

pub fn builtin_function_names() -> &'static [&'static str] {
    &[
        "chr",
        "ord",
        "abs",
        "round",
        "trunc",
        "odd",
        "eof",
        "eoln",
        "erstat",
        "host_option_bool",
        "host_option_int",
        "host_capacity",
        "hostcapacity",
        "host_terminal_width",
        "hostterminalwidth",
        "host_tex_output_comment_byte",
        "hosttexoutputcommentbyte",
        "hostoptionbool",
        "hostoptionint",
        "host_option_real",
        "hostoptionreal",
        "host_page_start_count",
        "hostpagestartcount",
        "host_page_start_value",
        "hostpagestartvalue",
        "host_page_start_present",
        "hostpagestartpresent",
        "curpos",
        "cur_pos",
        "host_bibtex_aux_len",
        "hostbibtexauxlen",
        "host_bibtex_aux_byte",
        "hostbibtexauxbyte",
    ]
}

impl<'a> ProgramAnalysis<'a> {
    pub fn build(program: &'a Program, options: &CodegenOptions) -> Result<Self, Diagnostic> {
        let target = options.target;
        let constants = Constants::from_decls(&program.block.const_decls)?;
        let mut env = TypeEnv::build(&program.block, &constants)?;

        let mut globals = Vec::new();
        let mut global_index = HashMap::new();
        for decl in &program.block.var_decls {
            let ty = env.resolve_spec(&decl.ty)?;
            if !ty.is_field_type() {
                return Err(Diagnostic::new(
                    format!("variables of type `{}` are not supported", ty.describe()),
                    decl.ty.span,
                ));
            }
            for name in &decl.names {
                if global_index.contains_key(&name.name) {
                    return Err(Diagnostic::new(
                        format!("variable `{}` is declared more than once", name.spelling),
                        name.span,
                    ));
                }
                if name.name == "output" || name.name == "input" {
                    return Err(Diagnostic::new(
                        format!(
                            "`{}` is a standard file and cannot be redeclared",
                            name.name
                        ),
                        name.span,
                    ));
                }
                let index = globals.len();
                global_index.insert(name.name.clone(), index);
                globals.push(GlobalInfo {
                    name: name.name.clone(),
                    ty: ty.clone(),
                    span: name.span,
                    file_param: None,
                });
            }
        }

        let mut routines = Vec::new();
        let mut routine_index = HashMap::new();
        for decl in &program.block.routines {
            let name = decl.name.name.clone();
            if routine_index.contains_key(&name) {
                return Err(Diagnostic::new(
                    format!(
                        "procedure or function `{}` is declared more than once",
                        decl.name.spelling
                    ),
                    decl.name.span,
                ));
            }
            if decl.is_forward {
                // A forward declaration only promises that the routine
                // exists.  The implementation that follows is processed
                // normally; Rust methods may be declared in any order, so
                // no placeholder signature is needed.  Validate that every
                // forward declaration does get an implementation below.
                continue;
            }
            if builtin_procedure_names().contains(&name.as_str())
                || builtin_function_names().contains(&name.as_str())
            {
                return Err(Diagnostic::new(
                    format!("`{name}` is a built-in name and cannot be redeclared"),
                    decl.name.span,
                ));
            }
            if !decl.block.type_decls.is_empty() {
                return Err(Diagnostic::new(
                    "local type declarations are not supported by this subset yet",
                    decl.block.type_decls[0].span,
                ));
            }
            if !decl.block.const_decls.is_empty() {
                return Err(Diagnostic::new(
                    "local constant declarations are not supported by this subset yet",
                    decl.block.const_decls[0].span,
                ));
            }
            if !decl.block.routines.is_empty() {
                return Err(Diagnostic::new(
                    "nested procedure declarations are not supported by this subset yet",
                    decl.block.routines[0].span,
                ));
            }
            if !decl.block.labels.is_empty() {
                // Labels are accepted; the CFG builder verifies that gotos
                // reference defined labels.
            }

            let mut params = Vec::new();
            let mut param_index = HashMap::new();
            for param in &decl.params {
                let ty = env.resolve_spec(&param.ty)?;
                if param.by_ref {
                    if !ty.is_storable() && !ty.is_file() {
                        return Err(Diagnostic::new(
                            format!("unsupported var parameter type `{}`", ty.describe()),
                            param.ty.span,
                        ));
                    }
                } else if !ty.is_storable() {
                    return Err(Diagnostic::new(
                        format!(
                            "value parameter of type `{}` is not supported",
                            ty.describe()
                        ),
                        param.ty.span,
                    ));
                }
                if param_index.contains_key(&param.name.name) {
                    return Err(Diagnostic::new(
                        format!(
                            "parameter `{}` is declared more than once",
                            param.name.spelling
                        ),
                        param.name.span,
                    ));
                }
                let index = params.len();
                param_index.insert(param.name.name.clone(), index);
                params.push(ParamInfo {
                    name: param.name.name.clone(),
                    ty,
                    by_ref: param.by_ref,
                    span: param.span,
                });
            }
            let return_type = match &decl.return_type {
                Some(spec) => {
                    let ty = env.resolve_spec(spec)?;
                    if !ty.is_storable() {
                        return Err(Diagnostic::new(
                            format!("function return type `{}` is not supported", ty.describe()),
                            spec.span,
                        ));
                    }
                    Some(ty)
                }
                None => None,
            };
            let mut locals = Vec::new();
            let mut local_index = HashMap::new();
            for var_decl in &decl.block.var_decls {
                let ty = env.resolve_spec(&var_decl.ty)?;
                if !ty.is_storable() {
                    return Err(Diagnostic::new(
                        format!(
                            "local variables of type `{}` are not supported",
                            ty.describe()
                        ),
                        var_decl.ty.span,
                    ));
                }
                for local_name in &var_decl.names {
                    if param_index.contains_key(&local_name.name)
                        || local_index.contains_key(&local_name.name)
                    {
                        return Err(Diagnostic::new(
                            format!(
                                "local variable `{}` is declared more than once or shadows a parameter",
                                local_name.spelling
                            ),
                            local_name.span,
                        ));
                    }
                    let index = locals.len();
                    local_index.insert(local_name.name.clone(), index);
                    locals.push(LocalInfo {
                        name: local_name.name.clone(),
                        ty: ty.clone(),
                        span: local_name.span,
                    });
                }
            }
            let index = routines.len();
            routine_index.insert(name, index);
            routines.push(RoutineInfo {
                decl,
                params,
                param_index,
                locals,
                local_index,
                return_type,
                has_goto: contains_goto(&decl.block.body),
            });
        }

        for decl in &program.block.routines {
            if decl.is_forward && !routine_index.contains_key(&decl.name.name) {
                return Err(Diagnostic::new(
                    format!(
                        "forward-declared routine `{}` has no implementation",
                        decl.name.spelling
                    ),
                    decl.name.span,
                ));
            }
        }

        // Bind program file parameters.
        let mut inputs = Vec::new();
        let mut program_file_params = Vec::new();
        for param in &program.file_params {
            let name = param.name.clone();
            if name == "input" || name == "output" {
                continue;
            }
            let Some(index) = global_index.get(&name).copied() else {
                return Err(Diagnostic::new(
                    format!(
                        "program file parameter `{}` is not declared as a file variable",
                        param.spelling
                    ),
                    param.span,
                ));
            };
            if !matches!(globals[index].ty, Type::File(_)) {
                return Err(Diagnostic::new(
                    format!(
                        "program file parameter `{}` must have a file type",
                        param.spelling
                    ),
                    param.span,
                ));
            }
            if program_file_params
                .iter()
                .any(|existing: &String| existing == &name)
            {
                return Err(Diagnostic::new(
                    format!(
                        "file parameter `{}` is listed more than once",
                        param.spelling
                    ),
                    param.span,
                ));
            }
            let is_output = match target {
                TargetKind::Tangle => name == "pascalfile" || name == "pool",
                TargetKind::Weave => name == "texfile" || name == "tex_file",
                TargetKind::Simple
                | TargetKind::Tex
                | TargetKind::Etex
                | TargetKind::Dvitype
                | TargetKind::Bibtex => false,
            };
            globals[index].file_param = Some(name.clone());
            if !is_output {
                inputs.push(InputBinding {
                    param: name.clone(),
                });
            }
            program_file_params.push(name);
        }
        for global in &globals {
            if global.ty.is_file()
                && global.file_param.is_none()
                && !matches!(
                    target,
                    TargetKind::Tex
                        | TargetKind::Etex
                        | TargetKind::Dvitype
                        | TargetKind::Bibtex
                )
            {
                return Err(Diagnostic::new(
                    format!(
                        "file variable `{}` is not bound to a program file parameter; \
                         output files must be declared in the program header",
                        global.name
                    ),
                    global.span,
                ));
            }
        }

        let program_name = options
            .program_name
            .clone()
            .filter(|name| !name.is_empty())
            .unwrap_or_else(|| program.name.name.clone());
        let input_extension = options
            .input_extension
            .as_deref()
            .map(|ext| ext.trim_start_matches('.').to_owned())
            .filter(|ext| !ext.is_empty());
        let synopsis = match target {
            TargetKind::Tangle => "WEBFILE[.web] [{CHANGEFILE[.ch]|-} [OUTFILE[.p]]]".to_owned(),
            TargetKind::Weave => "WEBFILE[.web] [{CHANGEFILE[.ch]|-} [OUTFILE[.tex]]]".to_owned(),
            TargetKind::Tex => "[OPTION]... [FILE]...".to_owned(),
            TargetKind::Etex => "[OPTION]... [FILE]...".to_owned(),
            TargetKind::Dvitype => "[OPTION]... DVIFILE[.dvi]".to_owned(),
            TargetKind::Bibtex => "[OPTION]... AUXFILE[.aux]".to_owned(),
            TargetKind::Simple => match inputs.as_slice() {
                [only] => {
                    let upper = only.param.to_ascii_uppercase();
                    match &input_extension {
                        Some(ext) => format!("{upper}[.{ext}]"),
                        None => upper,
                    }
                }
                [] => String::new(),
                _ => inputs
                    .iter()
                    .map(|binding| binding.param.to_ascii_uppercase())
                    .collect::<Vec<_>>()
                    .join(" "),
            },
        };

        let mut records = Vec::new();
        for global in &globals {
            collect_records(&global.ty, &mut records);
        }
        for routine in &routines {
            for param in &routine.params {
                collect_records(&param.ty, &mut records);
            }
            for local in &routine.locals {
                collect_records(&local.ty, &mut records);
            }
            if let Some(return_type) = &routine.return_type {
                collect_records(return_type, &mut records);
            }
        }
        records.sort_by(|left, right| left.0.cmp(&right.0));
        let variant_records = env.variant_records;

        Ok(Self {
            program,
            globals,
            global_index,
            routines,
            routine_index,
            constants,
            inputs,
            program_name,
            input_extension,
            synopsis,
            target,
            unchecked_array_index: options.unchecked_array_index,
            records,
            variant_records,
        })
    }

    pub fn global(&self, name: &str) -> Option<(usize, &GlobalInfo)> {
        self.global_index
            .get(name)
            .copied()
            .map(|index| (index, &self.globals[index]))
    }

    pub fn routine(&self, name: &str) -> Option<&RoutineInfo<'a>> {
        self.routine_index
            .get(name)
            .map(|&index| &self.routines[index])
    }
}

fn collect_records(ty: &Type, out: &mut Vec<(String, Vec<RecordField>)>) {
    match ty {
        Type::Array { element, .. } => collect_records(element, out),
        Type::Record { name, fields } => {
            if !out.iter().any(|(existing, _)| existing == name) {
                out.push((name.clone(), fields.clone()));
            }
            for field in fields {
                collect_records(&field.ty, out);
            }
        }
        _ => {}
    }
}

/// True if a statement list contains a `goto` (including nested constructs).
/// Routines with a goto are lowered through a small CFG state machine.
pub fn contains_goto(statements: &[Stmt]) -> bool {
    statements.iter().any(stmt_contains_goto)
}

fn stmt_contains_goto(stmt: &Stmt) -> bool {
    match &stmt.kind {
        StmtKind::Goto(_) => true,
        StmtKind::Compound(body) | StmtKind::Repeat { body, .. } => contains_goto(body),
        StmtKind::If {
            then_branch,
            else_branch,
            ..
        } => {
            stmt_contains_goto(then_branch)
                || else_branch.as_deref().is_some_and(stmt_contains_goto)
        }
        StmtKind::For { body, .. } | StmtKind::While { body, .. } => stmt_contains_goto(body),
        StmtKind::Case {
            arms, otherwise, ..
        } => {
            arms.iter().any(|arm| stmt_contains_goto(&arm.body))
                || otherwise.as_deref().is_some_and(stmt_contains_goto)
        }
        StmtKind::Labeled { statement, .. } => stmt_contains_goto(statement),
        _ => false,
    }
}

/// Labels declared in a block, plus any labels introduced by labeled
/// statements in its body.  Used by the CFG builder.
pub fn declared_labels(block: &Block) -> Vec<u32> {
    let mut labels: Vec<u32> = block.labels.iter().map(|label| label.value).collect();
    collect_body_labels(&block.body, &mut labels);
    labels.sort_unstable();
    labels.dedup();
    labels
}

fn collect_body_labels(statements: &[Stmt], out: &mut Vec<u32>) {
    for stmt in statements {
        match &stmt.kind {
            StmtKind::Labeled { label, statement } => {
                out.push(label.value);
                collect_body_labels(std::slice::from_ref(statement.as_ref()), out);
            }
            StmtKind::Compound(body) | StmtKind::Repeat { body, .. } => {
                collect_body_labels(body, out);
            }
            StmtKind::If {
                then_branch,
                else_branch,
                ..
            } => {
                collect_body_labels(std::slice::from_ref(then_branch.as_ref()), out);
                if let Some(else_branch) = else_branch {
                    collect_body_labels(std::slice::from_ref(else_branch.as_ref()), out);
                }
            }
            StmtKind::For { body, .. } | StmtKind::While { body, .. } => {
                collect_body_labels(std::slice::from_ref(body.as_ref()), out);
            }
            StmtKind::Case {
                arms, otherwise, ..
            } => {
                for arm in arms {
                    collect_body_labels(std::slice::from_ref(&arm.body), out);
                }
                if let Some(otherwise) = otherwise {
                    collect_body_labels(std::slice::from_ref(otherwise.as_ref()), out);
                }
            }
            _ => {}
        }
    }
}
