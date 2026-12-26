//! The inventory behind `docs/ir/efe-ir-1.md` (decision 236): every form the
//! IR can hold appears in a golden and in the specification.
//!
//! Two mechanisms, neither with a wildcard:
//!
//! - **Forms.** [`forms!`] turns one list into both an exhaustive `match` and
//!   the list of forms the goldens must show. A new variant of `OpKind`, `Ty`
//!   or any other enum here doesn't compile until it is listed, and once
//!   listed it fails until a golden has it.
//! - **Fields.** [`Seen::field`] is called for every field of every struct,
//!   which are taken apart without `..`. A new field doesn't compile until it
//!   is named here, and a printed one then fails until a golden holds a value
//!   other than its default.
//!
//! `efe-ir 1` is frozen, so a third part compares these forms, and the grammar in the
//! specification, with `tests/efe-ir-1/forms.md`, the list from the freeze.

mod common;

use std::collections::{BTreeMap, BTreeSet};

use common::{module_program, programs, root};
use efe_check::dim::{Atom, Dim};
use efe_check::ty::{Dt, Rest, Shape, TensorTy, Ty, WeakKind};
use efe_ir::{
    ArmPattern, BinOp, Builtin, BuiltinOpt, CheckReason, Const, EnumLayout, FieldLayout, FnKind,
    Function, Global, Items, LayerLayout, Logic, MatchArm, MemberLayout, MemberRole, Module, Op,
    OpKind, Param, Region, Slot, StructLayout, UnOp, VariantLayout,
};
use efe_parser::{BoundKind, Dtype, ElemType};
use efe_resolve::DefKind;

/// `fn $name(&$ty) -> &str`, an exhaustive match, and `$all`, every name it
/// can give.
macro_rules! forms {
    ($name:ident, $all:ident, $ty:ty, { $($pat:pat => $form:literal,)+ }) => {
        fn $name(x: &$ty) -> &'static str {
            match x { $($pat => $form,)+ }
        }
        const $all: &[&str] = &[$($form,)+];
    };
}

forms!(op_form, OP_FORMS, OpKind, {
    OpKind::Const(_) => "const",
    OpKind::GlobalGet(_) => "global.get",
    OpKind::Dim { .. } => "dim",
    OpKind::DimUnbound { .. } => "dim.unbound",
    OpKind::Unary(UnOp::Neg, _) => "neg",
    OpKind::Unary(UnOp::Not, _) => "not",
    OpKind::Binary(..) => "a binary operator",
    OpKind::Convert(_) => "convert",
    OpKind::Adapt(_) => "adapt",
    OpKind::Array(_) => "array",
    OpKind::ListNew(_) => "list.new",
    OpKind::MapNew(_) => "map.new",
    OpKind::Range { .. } => "range",
    OpKind::Index { .. } => "index",
    OpKind::IndexSet { .. } => "index_set",
    OpKind::Field { index: Some(_), .. } => "field",
    OpKind::Field { index: None, .. } => "field by name",
    OpKind::FieldSet { index: Some(_), .. } => "field_set",
    OpKind::FieldSet { index: None, .. } => "field_set by name",
    OpKind::StructNew { .. } => "struct.new",
    OpKind::EnumNew { .. } => "enum.new",
    OpKind::LayerNew { .. } => "layer.new",
    OpKind::Call { .. } => "call",
    OpKind::CallMethod { .. } => "call.method",
    OpKind::Builtin { .. } => "a built-in",
    OpKind::Print(_) => "print",
    OpKind::Grad { .. } => "grad",
    OpKind::Check { .. } => "check",
    OpKind::CheckCall { .. } => "check.call",
    OpKind::LocalGet(_) => "local.get",
    OpKind::LocalSet(..) => "local.set",
    OpKind::If { .. } => "if",
    OpKind::Match { .. } => "match",
    OpKind::For { .. } => "for",
    OpKind::While { .. } => "while",
    OpKind::LogicThen { op: Logic::And, .. } => "and_then",
    OpKind::LogicThen { op: Logic::Or, .. } => "or_else",
    OpKind::Yield(_) => "yield",
    OpKind::Return(_) => "return",
    OpKind::Condition(_) => "condition",
    OpKind::Unreachable => "unreachable",
});

forms!(bin_form, BIN_FORMS, BinOp, {
    BinOp::Add => "add",
    BinOp::Sub => "sub",
    BinOp::Mul => "mul",
    BinOp::Div => "div",
    BinOp::Rem => "rem",
    BinOp::Pow => "pow",
    BinOp::MatMul => "matmul",
    BinOp::Eq => "eq",
    BinOp::Ne => "ne",
    BinOp::Lt => "lt",
    BinOp::Gt => "gt",
    BinOp::Le => "le",
    BinOp::Ge => "ge",
    BinOp::And => "and",
    BinOp::Or => "or",
    BinOp::BitAnd => "bitand",
    BinOp::BitOr => "bitor",
    BinOp::BitXor => "bitxor",
    BinOp::Shl => "shl",
    BinOp::Shr => "shr",
});

forms!(option_form, OPTION_FORMS, BuiltinOpt, {
    BuiltinOpt::Axis => "axis",
    BuiltinOpt::Mean => "mean",
    BuiltinOpt::Std => "std",
    BuiltinOpt::Low => "low",
    BuiltinOpt::High => "high",
    BuiltinOpt::Temperature => "temperature",
});

forms!(builtin_form, BUILTIN_FORMS, Builtin, {
    Builtin::Abs => "abs",
    Builtin::Exp => "exp",
    Builtin::Log => "log",
    Builtin::Sqrt => "sqrt",
    Builtin::Round => "round",
    Builtin::Floor => "floor",
    Builtin::Ceil => "ceil",
    Builtin::Sin => "sin",
    Builtin::Cos => "cos",
    Builtin::Tanh => "tanh",
    Builtin::Relu => "relu",
    Builtin::Gelu => "gelu",
    Builtin::Sigmoid => "sigmoid",
    Builtin::Softmax => "softmax",
    Builtin::Sum => "sum",
    Builtin::Mean => "mean",
    Builtin::Max => "max",
    Builtin::Min => "min",
    Builtin::Norm => "norm",
    Builtin::Argmax => "argmax",
    Builtin::ZerosLike => "zeros_like",
    Builtin::OnesLike => "ones_like",
    Builtin::Finite => "finite",
    Builtin::CrossEntropy => "cross_entropy",
    Builtin::Embed => "embed",
    Builtin::Unembed => "unembed",
    Builtin::Len => "len",
    Builtin::Transpose => "transpose",
    Builtin::Reshape => "reshape",
    Builtin::Zeros => "zeros",
    Builtin::Ones => "ones",
    Builtin::Normal => "normal",
    Builtin::Uniform => "uniform",
    Builtin::Expand => "expand",
    Builtin::Maximum => "maximum",
    Builtin::Minimum => "minimum",
    Builtin::Parameters => "parameters",
    Builtin::LoadIdx => "load_idx",
    Builtin::LoadBytes => "load_bytes",
    Builtin::ReadText => "read_text",
    Builtin::ReadBytes => "read_bytes",
    Builtin::WriteText => "write_text",
    Builtin::WriteBytes => "write_bytes",
    Builtin::Randint => "randint",
    Builtin::Sample => "sample",
    Builtin::PrintText => "print_text",
    Builtin::Bytes => "bytes",
    Builtin::FromUtf8 => "from_utf8",
    Builtin::FromUtf8Lossy => "from_utf8_lossy",
    Builtin::Parse => "parse",
    Builtin::ToBits => "to_bits",
    Builtin::FromBits => "from_bits",
    Builtin::WrappingAdd => "wrapping_add",
    Builtin::WrappingSub => "wrapping_sub",
    Builtin::WrappingMul => "wrapping_mul",
    Builtin::Push => "push",
    Builtin::Pop => "pop",
    Builtin::Insert => "insert",
    Builtin::Remove => "remove",
    Builtin::Last => "last",
    Builtin::Concat => "concat",
    Builtin::Chars => "chars",
    Builtin::Get => "get",
    Builtin::Has => "has",
    Builtin::Keys => "keys",
    Builtin::Values => "values",
    Builtin::Format => "format",
});

forms!(reason_form, REASON_FORMS, CheckReason, {
    CheckReason::Annotation => "annotation",
    CheckReason::ScalarLogic => "scalar_logic",
    CheckReason::Loaded => "loaded",
    CheckReason::LoadedBytes => "loaded_bytes",
    CheckReason::DroppedTail => "dropped_tail",
    CheckReason::DroppedReturn => "dropped_return",
    CheckReason::Field => "field",
    CheckReason::Return => "return",
    CheckReason::Item => "item",
});

forms!(number_form, NUMBER_FORMS, Dtype, {
    Dtype::F16 => "f16",
    Dtype::Bf16 => "bf16",
    Dtype::F32 => "f32",
    Dtype::F64 => "f64",
    Dtype::F8E4M3 => "f8e4m3",
    Dtype::F8E5M2 => "f8e5m2",
    Dtype::I4 => "i4",
    Dtype::I8 => "i8",
    Dtype::I16 => "i16",
    Dtype::I32 => "i32",
    Dtype::I64 => "i64",
    Dtype::U8 => "u8",
    Dtype::U16 => "u16",
    Dtype::U32 => "u32",
    Dtype::U64 => "u64",
});

forms!(const_form, CONST_FORMS, Const, {
    Const::Int(_) => "integer constant",
    Const::Float(_) => "float constant",
    Const::Bool(_) => "bool constant",
    Const::Str(_) => "string constant",
    Const::Unit => "unit constant",
});

forms!(pattern_form, PATTERN_FORMS, ArmPattern, {
    ArmPattern::Variant { .. } => "variant pattern",
    ArmPattern::Int(_) => "integer pattern",
    ArmPattern::Range { start: Some(_), end: Some(_) } => "pattern a..b",
    ArmPattern::Range { start: Some(_), end: None } => "pattern a..",
    ArmPattern::Range { start: None, end: Some(_) } => "pattern ..b",
    ArmPattern::Range { start: None, end: None } => "pattern ..",
    ArmPattern::Bool(_) => "bool pattern",
    ArmPattern::Str(_) => "string pattern",
    ArmPattern::Wild => "pattern _",
});

forms!(kind_form, KIND_FORMS, FnKind, {
    FnKind::Item(_) => "item function",
    FnKind::Method { .. } => "method",
    FnKind::Init { .. } => "member initializer",
    FnKind::GlobalInit(_) => "global initializer",
});

forms!(role_form, ROLE_FORMS, MemberRole, {
    MemberRole::Param => "param",
    MemberRole::Buffer => "buffer",
});

forms!(bound_form, BOUND_FORMS, BoundKind, {
    BoundKind::Float => "float",
    BoundKind::Int => "int",
    BoundKind::Number => "number",
    BoundKind::Eq => "eq",
    BoundKind::Key => "key",
});

forms!(ty_form, TY_FORMS, Ty, {
    Ty::Tensor(_) => "tensor or scalar type",
    Ty::Struct { .. } => "struct type",
    Ty::Layer { own: false, .. } => "layer type",
    Ty::Layer { own: true, .. } => "own layer type",
    Ty::Enum { .. } => "enum type",
    Ty::Param(_) => "type variable",
    Ty::Hole(_) => "Ty::Hole",
    Ty::List { .. } => "list type",
    Ty::Map { .. } => "map type",
    Ty::Str => "str",
    Ty::Unit => "()",
    Ty::Range => "range type",
    Ty::Never => "never",
    Ty::Unknown => "unknown",
    Ty::Error => "Ty::Error",
});

forms!(dt_form, DT_FORMS, Dt, {
    Dt::Known(_) => "known element type",
    Dt::Param(_) => "element-type variable",
    Dt::Var(_) => "Dt::Var",
    Dt::Unknown => "unknown element type",
    Dt::Weak(WeakKind::Int) => "{integer}",
    Dt::Weak(WeakKind::Float) => "{float}",
});

forms!(rest_form, REST_FORMS, Rest, {
    Rest::Param(_) => "rank variable",
    Rest::Fresh(_) => "Rest::Fresh",
    Rest::Unknown => "unknown rank",
});

forms!(dim_form, DIM_FORMS, Dim, {
    Dim::Known(_) => "known size",
    Dim::Unknown => "unknown size",
});

forms!(atom_form, ATOM_FORMS, Atom, {
    Atom::Name(_) => "named size",
    Atom::Fresh(_) => "Atom::Fresh",
});

/// Forms no checked program holds, each with the reason. The test fails if a
/// golden has one, so an entry can't outlive its reason.
const NEVER: &[(&str, &str)] = &[
    (
        "dim.unbound",
        "a backstop: the checker rejects a layer whose size nothing binds (decision 80)",
    ),
    (
        "pattern ..",
        "the parser has no pattern without either bound; `_` is written instead",
    ),
    (
        "Ty::Hole",
        "an open type argument is a compile error (decision 171)",
    ),
    ("Ty::Error", "only a program with a compile error has one"),
    (
        "Dt::Var",
        "the checker gives every open element type its default",
    ),
    (
        "Atom::Fresh",
        "lowering writes a leftover inferred size as unknown",
    ),
    (
        "Rest::Fresh",
        "lowering writes a leftover inferred rank as unknown",
    ),
];

/// What the goldens' modules hold, and every printed field looked for.
#[derive(Default)]
struct Seen {
    forms: BTreeSet<String>,
    fields: BTreeMap<&'static str, bool>,
}

impl Seen {
    fn form(&mut self, form: &str) {
        if !self.forms.contains(form) {
            self.forms.insert(form.to_owned());
        }
    }

    /// Field `name` is printed; `present` when this value isn't its default,
    /// so the text shows it.
    fn field(&mut self, name: &'static str, present: bool) {
        *self.fields.entry(name).or_default() |= present;
    }

    fn module(&mut self, m: &Module) {
        let Module {
            functions,
            globals,
            structs,
            enums,
            layers,
            // Names and kinds, printed wherever a declaration is named.
            defs: _,
            main,
            // Internal: bounds the spans.
            source_len: _,
            prelude,
        } = m;
        self.field("Module.functions", !functions.is_empty());
        self.field("Module.globals", !globals.is_empty());
        self.field("Module.structs", !structs.is_empty());
        self.field("Module.enums", !enums.is_empty());
        self.field("Module.layers", !layers.is_empty());
        self.field("Module.main", main.is_some());
        self.field("Module.prelude", !prelude.is_empty());
        for f in functions {
            self.function(f);
        }
        for g in globals {
            let Global {
                def: _,
                name,
                ty,
                untyped,
                init: _,
                span: _,
            } = g;
            self.field("Global.name", !name.is_empty());
            self.field("Global.untyped", *untyped);
            self.ty(ty);
        }
        for s in structs {
            let StructLayout {
                def: _,
                name,
                dims,
                type_params,
                bounds,
                fields,
                span: _,
            } = s;
            self.field("StructLayout.name", !name.is_empty());
            self.field("StructLayout.dims", !dims.is_empty());
            self.field("StructLayout.type_params", !type_params.is_empty());
            self.field("StructLayout.bounds", !bounds.is_empty());
            self.bounds(bounds);
            self.layout_fields(fields);
        }
        for e in enums {
            let EnumLayout {
                def: _,
                name,
                type_params,
                bounds,
                prelude,
                variants,
                span: _,
            } = e;
            self.field("EnumLayout.name", !name.is_empty());
            self.field("EnumLayout.type_params", !type_params.is_empty());
            self.field("EnumLayout.bounds", !bounds.is_empty());
            self.field("EnumLayout.prelude", *prelude);
            self.bounds(bounds);
            for v in variants {
                let VariantLayout {
                    def: _,
                    name,
                    fields,
                } = v;
                self.field("VariantLayout.name", !name.is_empty());
                self.field("VariantLayout.fields", !fields.is_empty());
                self.layout_fields(fields);
            }
        }
        for l in layers {
            let LayerLayout {
                def: _,
                name,
                dims,
                members,
                methods,
                span: _,
            } = l;
            self.field("LayerLayout.name", !name.is_empty());
            self.field("LayerLayout.dims", !dims.is_empty());
            self.field("LayerLayout.methods", !methods.is_empty());
            for x in members {
                let MemberLayout {
                    name,
                    role,
                    ty,
                    init,
                } = x;
                self.field("MemberLayout.name", !name.is_empty());
                self.field("MemberLayout.init", init.is_some());
                self.form(role_form(role));
                self.ty(ty);
            }
        }
    }

    fn layout_fields(&mut self, fields: &[FieldLayout]) {
        for f in fields {
            let FieldLayout { name, ty } = f;
            self.field("FieldLayout.name", !name.is_empty());
            self.ty(ty);
        }
    }

    fn bounds<D>(&mut self, bounds: &[(D, BoundKind)]) {
        for (_, b) in bounds {
            self.form(bound_form(b));
        }
    }

    fn function(&mut self, f: &Function) {
        let Function {
            name,
            kind,
            params,
            ret,
            vars,
            prelude,
            type_params,
            bounds,
            slots,
            body,
            values,
            tape,
            span: _,
        } = f;
        self.field("Function.name", !name.is_empty());
        self.field("Function.params", !params.is_empty());
        self.field("Function.ret", *ret != Ty::Unit);
        self.field("Function.vars", !vars.is_empty());
        self.field("Function.prelude", *prelude);
        self.field("Function.type_params", !type_params.is_empty());
        self.field("Function.bounds", !bounds.is_empty());
        self.field("Function.slots", !slots.is_empty());
        self.field("Function.tape", *tape);
        self.form(kind_form(kind));
        self.bounds(bounds);
        self.ty(ret);
        for p in params {
            let Param {
                name,
                value: _,
                ty,
                size_of,
            } = p;
            self.field("Param.name", !name.is_empty());
            self.field("Param.size_of", size_of.is_some());
            self.ty(ty);
        }
        let mut names = BTreeSet::new();
        for s in slots {
            let Slot { name, ty } = s;
            self.field("Slot.name", !name.is_empty());
            // `$x.1`, a second slot of one name.
            self.field("Slot.name, repeated", !names.insert(name));
            self.ty(ty);
        }
        for ty in values {
            self.ty(ty);
        }
        self.region(body);
    }

    fn region(&mut self, r: &Region) {
        let Region { ops } = r;
        for op in ops {
            let Op {
                result: _,
                ty,
                span: _,
                kind,
            } = op;
            self.ty(ty);
            self.op(kind, ty);
            for r in kind.regions() {
                self.region(r);
            }
        }
    }

    fn op(&mut self, kind: &OpKind, ty: &Ty) {
        self.form(op_form(kind));
        match kind {
            OpKind::Const(c) => {
                self.form(const_form(c));
                let float = matches!(ty, Ty::Tensor(t) if matches!(t.dtype, Dt::Known(e) if efe_check::ty::is_float(e)));
                self.field(
                    "integer text with a float type",
                    float && matches!(c, Const::Int(_)),
                );
            }
            OpKind::Binary(b, _, _) => self.form(bin_form(b)),
            OpKind::Builtin {
                func,
                args: _,
                options,
            } => {
                self.form(&format!("built-in {}", func.name()));
                for (o, _) in options {
                    self.form(&format!("option {}", option_form(o)));
                }
            }
            OpKind::Check { value: _, reason } => {
                self.form(&format!("check reason {}", reason.name()))
            }
            OpKind::Print(items) => {
                self.field("print's labels", items.iter().any(|(l, _)| l.is_some()));
            }
            OpKind::CallMethod {
                base: _,
                name: _,
                args,
            } => {
                self.field(
                    "call.method's labels",
                    args.iter().any(|(l, _)| l.is_some()),
                );
            }
            OpKind::Range { start, end } => {
                self.field("range's start", start.is_some());
                self.field("range without a start", start.is_none());
                self.field("range's end", end.is_some());
                self.field("range without an end", end.is_none());
            }
            OpKind::Yield(v) => {
                self.field("yield's value", v.is_some());
                self.field("yield without a value", v.is_none());
            }
            OpKind::Return(v) => {
                self.field("return's value", v.is_some());
                self.field("return without a value", v.is_none());
            }
            OpKind::Match { value: _, arms } => {
                for a in arms {
                    let MatchArm {
                        patterns,
                        binds,
                        body: _,
                    } = a;
                    self.field("MatchArm.patterns, several", patterns.len() > 1);
                    self.field("MatchArm.binds", !binds.is_empty());
                    for p in patterns {
                        self.form(pattern_form(p));
                    }
                }
            }
            OpKind::EnumNew {
                def: _,
                variant: _,
                fields,
            } => {
                self.field("enum.new's fields", !fields.is_empty());
                self.field("enum.new without fields", fields.is_empty());
            }
            // Printed whole, whatever they hold: listed by field, without
            // `..`, so that a new field has to be placed here.
            OpKind::GlobalGet(_)
            | OpKind::Dim { value: _, axis: _ }
            | OpKind::DimUnbound { name: _, layer: _ }
            | OpKind::Unary(_, _)
            | OpKind::Convert(_)
            | OpKind::Adapt(_)
            | OpKind::Array(_)
            | OpKind::ListNew(_)
            | OpKind::MapNew(_)
            | OpKind::Index {
                base: _,
                indices: _,
            }
            | OpKind::IndexSet {
                base: _,
                indices: _,
                value: _,
            }
            | OpKind::Field {
                base: _,
                name: _,
                index: _,
            }
            | OpKind::FieldSet {
                base: _,
                name: _,
                index: _,
                value: _,
            }
            | OpKind::StructNew { def: _, fields: _ }
            | OpKind::LayerNew { def: _, members: _ }
            | OpKind::Call { func: _, args: _ }
            | OpKind::Grad { loss: _, wrt: _ }
            | OpKind::CheckCall { func: _, args: _ }
            | OpKind::LocalGet(_)
            | OpKind::LocalSet(_, _)
            | OpKind::If {
                cond: _,
                then_region: _,
                else_region: _,
            }
            | OpKind::For {
                range: _,
                var: _,
                body: _,
            }
            | OpKind::While { cond: _, body: _ }
            | OpKind::LogicThen {
                op: _,
                lhs: _,
                rhs: _,
            }
            | OpKind::Condition(_)
            | OpKind::Unreachable => {}
        }
    }

    fn ty(&mut self, ty: &Ty) {
        self.form(ty_form(ty));
        match ty {
            Ty::Tensor(t) => {
                let TensorTy {
                    dtype,
                    shape,
                    // Internal: checking's known value of an integer scalar.
                    value: _,
                } = &**t;
                self.form(dt_form(dtype));
                if let Dt::Known(e) = dtype {
                    self.form(&format!("element type {}", e.as_str()));
                }
                let Shape {
                    prefix,
                    rest,
                    suffix,
                } = shape;
                self.field("Shape.prefix", !prefix.is_empty());
                self.field("Shape.suffix", !suffix.is_empty());
                if let Some(r) = rest {
                    self.form(rest_form(r));
                }
                for d in prefix.iter().chain(suffix) {
                    self.dim(d);
                }
            }
            Ty::Struct { def: _, dims, args } => {
                self.field("struct type's sizes", !dims.is_empty());
                self.field("struct type's arguments", !args.is_empty());
                for d in dims {
                    self.dim(d);
                }
                self.args(args);
            }
            Ty::Enum { def: _, args } | Ty::List { args } | Ty::Map { args } => self.args(args),
            Ty::Layer { def: _, own: _ }
            | Ty::Param(_)
            | Ty::Hole(_)
            | Ty::Str
            | Ty::Unit
            | Ty::Range
            | Ty::Never
            | Ty::Unknown
            | Ty::Error => {}
        }
    }

    /// Type arguments: the two unknowns that differ there each need a golden.
    fn args(&mut self, args: &[Ty]) {
        for a in args {
            let scalar =
                matches!(a, Ty::Tensor(t) if t.shape.is_scalar() && t.dtype == Dt::Unknown);
            self.field("type argument: anything", *a == Ty::Unknown);
            self.field("type argument: a scalar of unknown element type", scalar);
            self.ty(a);
        }
    }

    fn dim(&mut self, d: &Dim) {
        self.form(dim_form(d));
        if let Dim::Known(p) = d {
            self.field(
                "a size with arithmetic",
                p.as_atom().is_none() && p.as_constant().is_none(),
            );
            for a in p.atoms() {
                self.form(atom_form(&a));
            }
        }
    }
}

/// Every form the goldens must show, from the lists the matches above are
/// made of and the IR's own lists.
fn required() -> BTreeSet<String> {
    let mut out: BTreeSet<String> = [
        OP_FORMS,
        BIN_FORMS,
        CONST_FORMS,
        PATTERN_FORMS,
        KIND_FORMS,
        ROLE_FORMS,
        BOUND_FORMS,
        TY_FORMS,
        DT_FORMS,
        REST_FORMS,
        DIM_FORMS,
        ATOM_FORMS,
    ]
    .into_iter()
    .flatten()
    .map(|f| (*f).to_owned())
    .collect();
    out.extend(OPTION_FORMS.iter().map(|o| format!("option {o}")));
    out.extend(
        Builtin::ALL
            .iter()
            .map(|b| format!("built-in {}", b.name())),
    );
    out.extend(
        CheckReason::ALL
            .iter()
            .map(|r| format!("check reason {}", r.name())),
    );
    out.extend(
        efe_parser::Dtype::ALL
            .into_iter()
            .map(ElemType::Num)
            .chain([ElemType::Bool])
            .map(|e| format!("element type {}", e.as_str())),
    );
    out
}

fn goldens() -> Vec<(String, Module, String)> {
    let mut all = programs();
    all.push(module_program());
    all
}

#[test]
fn every_form_and_printed_field_has_a_golden() {
    let mut seen = Seen::default();
    for (_, module, _) in &goldens() {
        seen.module(module);
    }
    let never: BTreeSet<String> = NEVER.iter().map(|(f, _)| (*f).to_owned()).collect();
    let required = required();
    assert!(never.is_subset(&required), "NEVER names an unknown form");
    let missing: Vec<&String> = required
        .iter()
        .filter(|f| !never.contains(*f) && !seen.forms.contains(*f))
        .collect();
    assert!(missing.is_empty(), "no golden has: {missing:?}");
    let unexpected: Vec<&String> = never.intersection(&seen.forms).collect();
    assert!(
        unexpected.is_empty(),
        "NEVER is wrong about: {unexpected:?}"
    );
    let fields: Vec<&&str> = seen
        .fields
        .iter()
        .filter_map(|(name, present)| (!present).then_some(name))
        .collect();
    assert!(fields.is_empty(), "no golden shows: {fields:?}");
}

/// Every golden starts with the header line (decision 236).
#[test]
fn every_golden_starts_with_the_header() {
    for (name, _, text) in goldens() {
        assert!(text.starts_with("efe-ir 1\n\n"), "{name}");
    }
}

/// The specification names every op, built-in, option, check reason, bound
/// and element type.
#[test]
fn the_specification_names_every_form() {
    let spec = std::fs::read_to_string(root().join("docs/ir/efe-ir-1.md")).expect("read the spec");
    let words: BTreeSet<&str> = spec
        .split(|c: char| !(c.is_alphanumeric() || c == '_' || c == '.'))
        .map(|w| w.trim_matches('.'))
        .collect();
    let described = [
        "a binary operator",
        "a built-in",
        "field by name",
        "field_set by name",
    ];
    let names = OP_FORMS
        .iter()
        .filter(|f| !described.contains(f))
        .chain(BIN_FORMS)
        .chain(OPTION_FORMS)
        .copied()
        .chain(["eq", "key"])
        .chain(Builtin::ALL.iter().map(|b| b.name()))
        .chain(CheckReason::ALL.iter().map(|r| r.name()))
        .chain(efe_parser::Dtype::ALL.iter().map(|d| d.as_str()));
    let missing: Vec<&str> = names.filter(|n| !words.contains(n)).collect();
    assert!(
        missing.is_empty(),
        "docs/ir/efe-ir-1.md doesn't name: {missing:?}"
    );
}

/// A declaration kind a type names: `DefKind` isn't printed, so the layouts
/// must tell a reader the same thing.
#[test]
fn every_type_names_a_layout() {
    for (name, m, _) in goldens() {
        for (i, d) in m.defs.iter().enumerate() {
            let id = efe_resolve::DefId(u32::try_from(i).expect("few declarations"));
            let layouts = usize::from(m.struct_of(id).is_some())
                + usize::from(m.enum_of(id).is_some())
                + usize::from(m.layer_of(id).is_some());
            match d.kind {
                DefKind::Struct | DefKind::Layer => assert_eq!(layouts, 1, "{name}: {}", d.name),
                // A prelude enum the program doesn't use has no layout.
                DefKind::Enum => assert!(layouts <= 1, "{name}: {}", d.name),
                _ => assert_eq!(layouts, 0, "{name}: {}", d.name),
            }
        }
    }
}

/// Two derivable rules rest on names being unique (decision 250): a call's
/// callee is the function of its name, and a type's or op's `@Name` the
/// layout of its name. Read from the text, as a reader has it.
#[test]
fn function_names_and_type_names_are_unique_in_a_module() {
    for (name, m, text) in goldens() {
        let declared = |starts: &[&str]| -> Vec<String> {
            text.lines()
                .filter_map(|l| starts.iter().find_map(|s| l.strip_prefix(s)))
                .map(|rest| {
                    let end = rest.find(|c| " ([{".contains(c)).unwrap_or(rest.len());
                    rest[..end].to_owned()
                })
                .collect()
        };
        let functions = declared(&["fn @"]);
        let types = declared(&["struct @", "enum @", "layer @"]);
        let globals = declared(&["global @"]);
        let inits = m
            .functions
            .iter()
            .filter(|f| matches!(f.kind, FnKind::GlobalInit(_)))
            .count();
        assert_eq!(functions.len(), m.functions.len() - inits, "{name}");
        assert_eq!(
            types.len(),
            m.structs.len() + m.enums.len() + m.layers.len(),
            "{name}"
        );
        assert_eq!(globals.len(), m.globals.len(), "{name}");
        for (what, names) in [
            ("function", &functions),
            ("type", &types),
            ("global", &globals),
        ] {
            let mut seen = BTreeSet::new();
            for n in names {
                assert!(seen.insert(n), "{name}: two {what}s are called @{n}");
            }
        }
        // A call names one of them, and only the entry is called `main`.
        for line in text.lines() {
            for op in ["= call @", " call @", "check.call @"] {
                if let Some((_, rest)) = line.split_once(op) {
                    let callee = rest.split('(').next().unwrap_or_default().to_owned();
                    assert!(functions.contains(&callee), "{name}: no function @{callee}");
                }
            }
        }
        let main = m.main.map(|f| m.function(f).name.clone());
        assert_eq!(
            main.is_some(),
            functions.iter().any(|f| f == "main"),
            "{name}: {main:?}"
        );
        // `std.` marks exactly the prelude's (decision 241).
        let prelude = m.functions.iter().filter(|f| f.prelude).count();
        assert_eq!(
            functions.iter().filter(|f| f.starts_with("std.")).count(),
            prelude,
            "{name}"
        );
        assert_eq!(
            types.iter().filter(|t| t.starts_with("std.")).count(),
            m.enums.iter().filter(|e| e.prelude).count(),
            "{name}"
        );
    }
}

/// Names that collided before decision 250, in programs too small for a
/// golden: a layer called `std` beside the prelude's `contains`.
#[test]
fn a_layer_called_std_doesn_t_look_like_the_prelude() {
    let text = common::ir(
        "\
layer std { param w: tensor[f32; 2] = zeros(2); fn contains(self, x: i64) -> i64 { x } }
fn main() { print(std().contains(1), contains([1, 2], 2)); }
",
    );
    for want in [
        "fn @std::contains(",
        "fn @std::init::w(",
        "fn @std.contains[",
    ] {
        assert_eq!(text.matches(want).count(), 1, "{want}\n{text}");
    }
}

/// Two types that differ never print the same: every form a value's type
/// can have, alone and as an argument. This is the check that finds a form
/// the text doesn't carry, as `list[_]` was (decision 249).
#[test]
fn types_that_differ_print_differently() {
    use efe_check::dim::Poly;
    let src = "\
let SIDE = 3;
struct S[M, type U] { x: tensor[f32; M]; u: U; }
enum E[type V] { Some(v: V), None }
layer L { param w: tensor[f32; K]; param b: tensor[f32; K]; }
fn f[type T](p, x: tensor[D; N, ..R], y: tensor[D; N, ..R], t: T) where D: float {}
fn sides(x: tensor[f32; SIDE]) {}
";
    let m = common::lowered(src);
    let def = |name: &str| {
        let i = m.defs.iter().position(|d| d.name == name).expect(name);
        efe_resolve::DefId(u32::try_from(i).expect("few declarations"))
    };
    let known = |n: &str| Dt::Known(ElemType::from_name(n).expect(n));
    let size = |n: &str| Poly::atom(Atom::Name(def(n)));
    let shape = |dims: Vec<Dim>, rest: Option<Rest>| Shape {
        prefix: dims,
        rest,
        suffix: Vec::new(),
    };
    let sizes = [
        Dim::Unknown,
        Dim::constant(0),
        Dim::constant(3),
        Dim::Known(size("N")),
        Dim::Known(size("SIDE")),
        Dim::Known(size("N").add(&Poly::constant(1)).expect("small")),
        Dim::Known(size("SIDE").add(&Poly::constant(1)).expect("small")),
    ];
    let mut base = vec![
        Ty::Str,
        Ty::Unit,
        Ty::Range,
        Ty::Never,
        Ty::Unknown,
        Ty::Param(def("T")),
    ];
    for dt in [
        known("f32"),
        known("bool"),
        Dt::Param(def("D")),
        Dt::Unknown,
        Dt::Weak(WeakKind::Int),
        Dt::Weak(WeakKind::Float),
    ] {
        base.push(Ty::scalar(dt));
        base.push(Ty::tensor(dt, Shape::unknown()));
        base.push(Ty::tensor(
            dt,
            shape(Vec::new(), Some(Rest::Param(def("R")))),
        ));
        for s in &sizes {
            base.push(Ty::tensor(dt, shape(vec![s.clone()], None)));
            base.push(Ty::tensor(dt, shape(vec![s.clone()], Some(Rest::Unknown))));
        }
    }
    for own in [false, true] {
        base.push(Ty::Layer { def: def("L"), own });
    }
    let mut types = base.clone();
    for a in &base {
        types.push(Ty::list(a.clone()));
        types.push(Ty::map(a.clone(), Ty::Str));
        types.push(Ty::map(Ty::Str, a.clone()));
        types.push(Ty::Enum {
            def: def("E"),
            args: vec![a.clone()],
        });
        for d in &sizes {
            types.push(Ty::Struct {
                def: def("S"),
                dims: vec![d.clone()],
                args: vec![a.clone()],
            });
        }
    }
    let mut printed: BTreeMap<String, &Ty> = BTreeMap::new();
    let f = m.function_named("f").expect("f").0 as usize;
    // The parameter's type, from the one line that has it.
    let mut one = m.clone();
    one.functions = vec![m.functions[f].clone()];
    one.main = None;
    for ty in &types {
        one.functions[0].params[0].ty = ty.clone();
        let text = efe_ir::print(&one, src);
        let line = text
            .lines()
            .find(|l| l.starts_with("fn @f"))
            .expect("the function");
        let (_, rest) = line.split_once("%p: ").expect("the parameter");
        let (spelled, _) = rest.split_once(", %x: ").expect("the next parameter");
        if let Some(other) = printed.insert(spelled.to_owned(), ty) {
            // `map[str, str]` is made twice.
            assert!(other == ty, "`{spelled}` is both {other:?} and {ty:?}");
        }
    }
    assert!(printed.len() > 700, "{}", printed.len());
}

/// The ops of a table of the specification's "Reading an item": the words in
/// backquotes in the first column of the table under `heading`.
fn table_under(spec: &str, heading: &str) -> BTreeSet<String> {
    let after = spec
        .split_once(heading)
        .unwrap_or_else(|| panic!("the specification has no {heading:?}"))
        .1;
    after
        .lines()
        .skip_while(|l| !l.starts_with('|'))
        .take_while(|l| l.starts_with('|'))
        .skip(2)
        .flat_map(|l| {
            let first = l.split('|').nth(1).unwrap_or_default();
            first
                .split('`')
                .skip(1)
                .step_by(2)
                .map(str::to_owned)
                .collect::<Vec<_>>()
        })
        .collect()
}

/// Every op and built-in that reads an item is in the specification's list,
/// and so is every one that takes a container as a whole (decision 273).
/// `OpKind::items` and `Builtin::items` have no wildcard, so a new op doesn't
/// compile until it says what it does, and it then fails here until the list
/// has it. The interpreter compares exactly the ops they call `Read`.
#[test]
fn the_specification_lists_every_op_that_reads_an_item() {
    let spec = std::fs::read_to_string(root().join("docs/ir/efe-ir-1.md"))
        .expect("read the spec")
        .replace("\r\n", "\n");
    let read = table_under(&spec, "### Reading an item");
    let whole = table_under(&spec, "**Ops that take a container as a whole.**");
    let mut kinds: BTreeMap<&str, BTreeSet<String>> = BTreeMap::new();
    let mut note = |items: Items, name: &str| {
        let kind = match items {
            Items::Read => "read",
            Items::Whole => "whole",
            Items::None => return,
        };
        kinds.entry(kind).or_default().insert(name.to_owned());
    };
    for b in Builtin::ALL {
        note(b.items(), b.name());
    }
    // One op of every form is in a golden, as the first test requires.
    for (_, m, _) in goldens() {
        for f in &m.functions {
            let mut regions = vec![&f.body];
            while let Some(r) = regions.pop() {
                for op in &r.ops {
                    regions.extend(op.kind.regions());
                    if !matches!(op.kind, OpKind::Builtin { .. }) {
                        note(op.kind.items(), op.kind.name());
                    }
                }
            }
        }
    }
    assert_eq!(read, kinds["read"], "the ops that read an item");
    // `index` of a range is a list as a whole.
    let mut wholes = kinds["whole"].clone();
    wholes.insert("index".to_owned());
    assert_eq!(whole, wholes, "the ops that take a container as a whole");
}

/// The prelude's own signatures say which functions can give an item out: one
/// that takes a container of `T` and returns a `T`. A built-in like that must
/// be `Items::Read`, one that returns a container of it `Items::Whole`, and
/// the specification names a function written in Efe.
#[test]
fn the_prelude_s_signatures_agree_about_items() {
    let prelude = std::fs::read_to_string(root().join("std/prelude.efe"))
        .expect("read the prelude")
        .replace("\r\n", "\n");
    let spec = std::fs::read_to_string(root().join("docs/ir/efe-ir-1.md")).expect("read the spec");
    let spec = spec
        .split_once("### Reading an item")
        .expect("the section")
        .1;
    let (mut items, mut containers) = (Vec::new(), Vec::new());
    for line in prelude.lines().filter_map(|l| l.strip_prefix("fn ")) {
        let Some((name, rest)) = line.split_once('[') else {
            continue;
        };
        if name.contains('(') {
            continue;
        }
        let (vars, rest) = rest.split_once("](").expect("a parameter list");
        let (params, ret) = rest.split_once(") -> ").expect("a result");
        let ret = ret
            .split(" where ")
            .next()
            .unwrap_or_default()
            .trim_end_matches([';', '{', ' ']);
        let vars: Vec<&str> = vars
            .split(", ")
            .map(|v| v.trim_start_matches("type "))
            .collect();
        assert!(
            params.contains("list[") || params.contains("map["),
            "{line}"
        );
        let names = |v: &&&str| ret.split(|c: char| !c.is_alphanumeric()).any(|w| w == **v);
        if vars.contains(&ret) {
            items.push(name);
        } else if vars.iter().any(|v| names(&v)) {
            containers.push(name);
        }
    }
    assert_eq!(items, ["last", "get_or"]);
    for name in items.iter().chain(&containers) {
        let want = if items.contains(name) {
            Items::Read
        } else {
            Items::Whole
        };
        match Builtin::from_name(name) {
            Some(b) => assert_eq!(b.items(), want, "{name}"),
            None => assert!(spec.contains(&format!("`@std.{name}`")), "{name}"),
        }
    }
    assert!(containers.contains(&"get") && containers.contains(&"reverse"));
}

// ----- The frozen forms (decisions 282, 316 and 319) -----

/// The list of forms from the freeze. `EFE_BLESS` doesn't write it: it changes only
/// together with a new version of the format.
const FROZEN: &str = "crates/efe_ir/tests/efe-ir-1/forms.md";

/// Every type form as the printer writes it, taken from one parameter whose type is set
/// to each in turn. [`Seen`] checks that no form of a type is left out.
fn written_types() -> BTreeSet<String> {
    use efe_check::dim::Poly;
    let src = "\
let SIDE = 3;
struct S[M, type U] { x: tensor[f32; M]; u: U; }
enum E[type V] { Some(v: V), None }
layer L { param w: tensor[f32; K]; param b: tensor[f32; K]; }
fn f[type T](p, x: tensor[D; N, ..R], y: tensor[D; N, ..R], t: T) {}
fn sides(x: tensor[f32; SIDE]) {}
";
    let m = common::lowered(src);
    // The last one, since the prelude has a type variable `E` too.
    let def = |name: &str| {
        let i = m.defs.iter().rposition(|d| d.name == name).expect(name);
        efe_resolve::DefId(u32::try_from(i).expect("few declarations"))
    };
    let size = |n: &str| Dim::Known(Poly::atom(Atom::Name(def(n))));
    let tensor = |prefix: Vec<Dim>, rest: Option<Rest>| {
        let shape = Shape {
            prefix,
            rest,
            suffix: Vec::new(),
        };
        Ty::tensor(Dt::Known(ElemType::Num(Dtype::F32)), shape)
    };
    let types = [
        Ty::Str,
        Ty::Unit,
        Ty::Range,
        Ty::Never,
        Ty::Unknown,
        Ty::Param(def("T")),
        Ty::scalar(Dt::Known(ElemType::Bool)),
        Ty::scalar(Dt::Param(def("D"))),
        Ty::scalar(Dt::Unknown),
        Ty::scalar(Dt::Weak(WeakKind::Int)),
        Ty::scalar(Dt::Weak(WeakKind::Float)),
        tensor(vec![Dim::constant(3)], None),
        tensor(vec![size("N")], None),
        tensor(vec![size("SIDE")], None),
        tensor(vec![Dim::Unknown], None),
        tensor(Vec::new(), Some(Rest::Param(def("R")))),
        tensor(Vec::new(), Some(Rest::Unknown)),
        Ty::list(Ty::Str),
        Ty::map(Ty::Str, Ty::Unit),
        Ty::Enum {
            def: def("E"),
            args: vec![Ty::Str],
        },
        Ty::Struct {
            def: def("S"),
            dims: vec![Dim::constant(3)],
            args: vec![Ty::Str],
        },
        Ty::Layer {
            def: def("L"),
            own: false,
        },
        Ty::Layer {
            def: def("L"),
            own: true,
        },
    ];
    let mut seen = Seen::default();
    let f = m.function_named("f").expect("f").0 as usize;
    let mut one = m.clone();
    one.functions = vec![m.functions[f].clone()];
    one.main = None;
    let mut out = BTreeSet::new();
    for ty in &types {
        seen.ty(ty);
        one.functions[0].params[0].ty = ty.clone();
        let text = efe_ir::print(&one, src);
        let (_, rest) = text.split_once("\nfn @f").expect("the function");
        let (_, rest) = rest.split_once("%p: ").expect("the parameter");
        let (written, _) = rest.split_once(", %x: ").expect("the next parameter");
        assert!(out.insert(written.to_owned()), "`{written}` is there twice");
    }
    let never: Vec<&str> = NEVER.iter().map(|(f, _)| *f).collect();
    let left_out: Vec<&&str> = [TY_FORMS, DT_FORMS, REST_FORMS, DIM_FORMS, ATOM_FORMS]
        .into_iter()
        .flatten()
        .filter(|f| !never.contains(*f) && !seen.forms.contains(**f))
        .collect();
    assert!(left_out.is_empty(), "no type here has: {left_out:?}");
    out
}

/// The forms that the printer has now, one a line: `op: add`. The words of the ops,
/// built-ins, options, reasons, bounds and element types are the printer's own
/// ([`every_name_is_the_printed_one`] compares them), and so are the types.
///
/// Forms that no module can print are left out, so that they stay the compiler's own
/// matter. `dim.unbound` stays in: the specification has it.
fn forms_now() -> BTreeSet<String> {
    let lists: [(&str, &[&str]); 12] = [
        ("op", OP_FORMS),
        ("op", BIN_FORMS),
        ("built-in", BUILTIN_FORMS),
        ("option", OPTION_FORMS),
        ("check reason", REASON_FORMS),
        ("bound", BOUND_FORMS),
        ("element type", NUMBER_FORMS),
        ("constant", CONST_FORMS),
        ("pattern", PATTERN_FORMS),
        ("function", KIND_FORMS),
        ("member", ROLE_FORMS),
        ("element type", &["bool"]),
    ];
    let mut out: BTreeSet<String> = lists
        .into_iter()
        .flat_map(|(kind, forms)| forms.iter().map(move |f| (kind, *f)))
        .filter(|(kind, f)| *kind == "op" || !NEVER.iter().any(|(never, _)| never == f))
        // Their names are the binary operators and built-ins themselves.
        .filter(|(_, f)| !["a binary operator", "a built-in"].contains(f))
        .map(|(kind, f)| format!("{kind}: {f}"))
        .collect();
    out.extend(written_types().iter().map(|t| format!("type: {t}")));
    // The word that starts each declaration, from the text of every program.
    for (_, _, text) in goldens() {
        for line in text.lines().skip(1) {
            if !line.is_empty() && !line.starts_with([' ', '}']) {
                let word = line.split(' ').next().unwrap_or_default();
                out.insert(format!("declaration: {word}"));
            }
        }
    }
    out
}

/// The text of every fenced block of `lang` in a Markdown file.
fn blocks(markdown: &str, lang: &str) -> Vec<String> {
    markdown
        .split(&format!("\n```{lang}\n"))
        .skip(1)
        .map(|rest| {
            let (block, _) = rest.split_once("\n```\n").expect("the block's end");
            block.to_owned()
        })
        .collect()
}

/// The labels in this file are the words that the printer writes, and the lists `ALL`
/// have every variant. So a word that changes in `efe_ir` can't keep its old label here.
#[test]
fn every_name_is_the_printed_one() {
    for b in Builtin::ALL {
        assert_eq!(b.name(), builtin_form(&b));
    }
    for r in CheckReason::ALL {
        assert_eq!(r.name(), reason_form(&r));
    }
    for d in Dtype::ALL {
        assert_eq!(d.as_str(), number_form(&d));
    }
    for b in BoundKind::ALL {
        assert_eq!(b.as_str(), bound_form(&b));
    }
    assert_eq!(ElemType::Bool.as_str(), "bool");
    let lengths = [
        (Builtin::ALL.len(), BUILTIN_FORMS.len()),
        (CheckReason::ALL.len(), REASON_FORMS.len()),
        (Dtype::ALL.len(), NUMBER_FORMS.len()),
        (BoundKind::ALL.len(), BOUND_FORMS.len()),
    ];
    for (all, forms) in lengths {
        assert_eq!(all, forms, "a list `ALL` misses a variant");
    }
    // One op of every form is in a golden, as the first test requires, but this one.
    let unbound = OpKind::DimUnbound {
        name: String::new(),
        layer: String::new(),
    };
    assert_eq!(unbound.name(), op_form(&unbound));
    for (name, m, _) in goldens() {
        for f in &m.functions {
            let mut regions = vec![&f.body];
            while let Some(r) = regions.pop() {
                for op in &r.ops {
                    regions.extend(op.kind.regions());
                    let form = match &op.kind {
                        OpKind::Binary(b, ..) => bin_form(b),
                        OpKind::Builtin { func, options, .. } => {
                            for (o, _) in options {
                                assert_eq!(o.name(), option_form(o));
                            }
                            builtin_form(func)
                        }
                        kind => op_form(kind).trim_end_matches(" by name"),
                    };
                    assert_eq!(op.kind.name(), form, "{name}");
                }
            }
        }
    }
}

/// No form is added, removed or renamed since the freeze, and no block of the grammar
/// has changed.
#[test]
fn the_forms_are_the_frozen_ones() {
    let read = |path: &str| {
        std::fs::read_to_string(root().join(path))
            .unwrap_or_else(|e| panic!("read {path}: {e}"))
            .replace("\r\n", "\n")
    };
    let frozen = read(FROZEN);
    let lists = blocks(&frozen, "text");
    assert_eq!(lists.len(), 1, "the list of forms in {FROZEN}");
    let want: BTreeSet<String> = lists[0].lines().map(str::to_owned).collect();
    let now = forms_now();
    let added: Vec<&String> = now.difference(&want).collect();
    let removed: Vec<&String> = want.difference(&now).collect();
    assert!(
        added.is_empty() && removed.is_empty(),
        "`efe-ir 1` is frozen, so this needs `efe-ir 2` (section 13 of the specification).\n\
         not in the frozen list: {added:?}\nonly in the frozen list: {removed:?}"
    );
    let grammar = blocks(&read("docs/ir/efe-ir-1.md"), "ebnf");
    let want = blocks(&frozen, "ebnf");
    assert_eq!((grammar.len(), want.len()), (9, 9), "blocks of grammar");
    for (now, want) in grammar.iter().zip(&want) {
        assert_eq!(
            now, want,
            "`efe-ir 1` is frozen, so a change to its grammar needs `efe-ir 2`"
        );
    }
}
