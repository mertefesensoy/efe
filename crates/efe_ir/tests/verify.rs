//! The verifier catches what it claims to: each test breaks one rule in a
//! module that verifies, and expects that rule's error. A verifier that
//! accepted everything would fail every test here.

mod common;

use efe_check::ty::Ty;
use efe_ir::{Const, Function, Module, Op, OpKind, SlotId, ValueId};
use efe_parser::Span;

const SRC: &str = "
layer Lin { param W: tensor[f32; 2, 2] = zeros(2, 2); }

fn f(n: i64, c: bool) -> i64 {
    let mut s = 0;
    let t = if c { n + 1 } else { n - 1 };
    for i in 0..n {
        s = s + i;
    }
    s + t
}

fn g(l: Lin) -> Lin { l }
";

/// A module that verifies.
fn good() -> Module {
    common::lowered(SRC)
}

fn func(m: &mut Module, name: &str) -> usize {
    m.functions
        .iter()
        .position(|f| f.name == name)
        .unwrap_or_else(|| panic!("no function {name}"))
}

/// The verifier's messages for `m`.
fn broken(m: &Module) -> Vec<String> {
    efe_ir::verify(m).into_iter().map(|e| e.message).collect()
}

/// Asserts that one of the verifier's messages contains `needle`.
fn reports(m: &Module, needle: &str) {
    let found = broken(m);
    assert!(
        found.iter().any(|e| e.contains(needle)),
        "expected an error containing {needle:?}, got {found:#?}"
    );
}

/// The function's top-level ops, for finding one to break.
fn ops_mut(f: &mut Function) -> impl Iterator<Item = &mut Op> {
    f.body.ops.iter_mut()
}

#[test]
fn the_unbroken_module_verifies() {
    assert!(broken(&good()).is_empty());
}

#[test]
fn a_value_used_before_it_is_defined() {
    let mut m = good();
    let i = func(&mut m, "f");
    let f = &mut m.functions[i];
    // The first op reads the value the last op defines.
    let last = f.body.ops.last().map(|op| op.result).expect("an op");
    let first = &mut f.body.ops[0];
    first.kind = OpKind::Unary(efe_ir::UnOp::Neg, last);
    reports(&m, "is used where it isn't defined");
}

#[test]
fn a_value_used_outside_its_region() {
    let mut m = good();
    let i = func(&mut m, "f");
    let f = &mut m.functions[i];
    // A value defined inside the `if`'s then-region, used after the `if`.
    let inner = f
        .body
        .ops
        .iter()
        .find_map(|op| match &op.kind {
            OpKind::If { then_region, .. } => then_region.ops.first().map(|o| o.result),
            _ => None,
        })
        .expect("an if with ops");
    let at = f.body.ops.len() - 1;
    f.body.ops[at].kind = OpKind::Return(Some(inner));
    reports(&m, "is used where it isn't defined");
}

#[test]
fn a_region_without_a_terminator() {
    let mut m = good();
    let i = func(&mut m, "f");
    m.functions[i].body.ops.pop();
    reports(&m, "not a terminator");
}

#[test]
fn a_terminator_in_the_middle() {
    let mut m = good();
    let i = func(&mut m, "f");
    let f = &mut m.functions[i];
    let span = f.body.ops[0].span;
    let result = ValueId(u32::try_from(f.values.len()).expect("small"));
    f.values.push(Ty::Unit);
    f.body.ops.insert(
        1,
        Op {
            result,
            ty: Ty::Unit,
            span,
            kind: OpKind::Unreachable,
        },
    );
    reports(&m, "ends a region but isn't last");
}

#[test]
fn a_yield_that_doesnt_match_its_if() {
    let mut m = good();
    let i = func(&mut m, "f");
    let f = &mut m.functions[i];
    for op in &mut f.body.ops {
        if let OpKind::If { then_region, .. } = &mut op.kind {
            if let Some(last) = then_region.ops.last_mut() {
                last.kind = OpKind::Yield(None);
            }
        }
    }
    reports(&m, "can't end in this `yield`");
}

#[test]
fn a_return_that_doesnt_match_the_function() {
    let mut m = good();
    let i = func(&mut m, "f");
    let f = &mut m.functions[i];
    let at = f.body.ops.len() - 1;
    f.body.ops[at].kind = OpKind::Return(None);
    reports(&m, "doesn't match the function's return type");
    // A value of another type.
    let mut m = good();
    let i = func(&mut m, "g");
    let f = &mut m.functions[i];
    let at = f.body.ops.len() - 1;
    let span = f.body.ops[at].span;
    let result = ValueId(u32::try_from(f.values.len()).expect("small"));
    let ty = Ty::scalar(efe_check::ty::Dt::Known(efe_parser::ElemType::Bool));
    f.values.push(ty.clone());
    f.body.ops.insert(
        at,
        Op {
            result,
            ty,
            span,
            kind: OpKind::Const(Const::Bool(true)),
        },
    );
    f.body.ops[at + 1].kind = OpKind::Return(Some(result));
    reports(&m, "but the function returns");
}

#[test]
fn an_op_whose_type_disagrees_with_the_table() {
    let mut m = good();
    let i = func(&mut m, "f");
    m.functions[i].body.ops[0].ty = Ty::Str;
    reports(&m, "has two types");
}

#[test]
fn the_error_type() {
    let mut m = good();
    let i = func(&mut m, "f");
    let f = &mut m.functions[i];
    f.body.ops[0].ty = Ty::Error;
    f.values[f.body.ops[0].result.0 as usize] = Ty::Error;
    reports(&m, "the error type");
}

#[test]
fn a_call_with_the_wrong_number_of_arguments() {
    let mut m = good();
    let g = m.function_named("g").expect("g");
    let i = func(&mut m, "f");
    let f = &mut m.functions[i];
    f.body.ops[0].kind = OpKind::Call {
        func: g,
        args: Vec::new(),
    };
    reports(&m, "takes 1 arguments, but the call has 0");
}

#[test]
fn a_layer_built_with_too_few_members() {
    let mut m = good();
    let i = func(&mut m, "g");
    let layer = m.layers[0].def;
    m.functions[i].body.ops[0].kind = OpKind::LayerNew {
        def: layer,
        members: Vec::new(),
    };
    reports(&m, "has 1 members, but 0 are given");
}

#[test]
fn a_slot_that_doesnt_exist() {
    let mut m = good();
    let i = func(&mut m, "f");
    let f = &mut m.functions[i];
    let op = ops_mut(f)
        .find(|op| matches!(op.kind, OpKind::LocalSet(..)))
        .expect("a local.set");
    if let OpKind::LocalSet(slot, _) = &mut op.kind {
        *slot = SlotId(99);
    }
    reports(&m, "slot $99 doesn't exist");
}

#[test]
fn a_span_outside_the_source() {
    let mut m = good();
    let i = func(&mut m, "f");
    m.functions[i].body.ops[0].span = Span::new(0, SRC.len() + 10);
    reports(&m, "outside the source");
    let mut m = good();
    let i = func(&mut m, "f");
    m.functions[i].body.ops[0].span = Span::new(0, 1);
    reports(&m, "outside its function's");
}

#[test]
fn a_tape_mark_without_a_grad() {
    let mut m = good();
    let i = func(&mut m, "f");
    m.functions[i].tape = true;
    reports(&m, "marked `tape` but has no `grad`");
}

#[test]
fn a_value_defined_twice() {
    let mut m = good();
    let i = func(&mut m, "f");
    let f = &mut m.functions[i];
    let first = f.body.ops[0].result;
    let ty = f.body.ops[0].ty.clone();
    f.body.ops[1].result = first;
    f.body.ops[1].ty = ty;
    reports(&m, "is defined twice");
}

// ----- Stage G2a: `enum.new` and `match` -----

const ENUMS: &str = "
enum Shape {
    Circle(r: f32),
    Rect(w: f32, h: f32),
    Empty,
}

fn area(s: Shape) -> f32 {
    match s {
        Shape.Circle(r) => r,
        Shape.Rect(w, ..) => w,
        Shape.Empty => 0.0,
    }
}

fn make() -> Shape {
    Shape.Rect(w: 1.0, h: 2.0)
}
";

/// The `match` of `area` in a module that verifies.
fn match_of(m: &mut Module) -> &mut Vec<efe_ir::MatchArm> {
    let i = func(m, "area");
    let op = m.functions[i]
        .body
        .ops
        .iter_mut()
        .find(|op| matches!(op.kind, OpKind::Match { .. }))
        .expect("a match");
    let OpKind::Match { arms, .. } = &mut op.kind else {
        unreachable!()
    };
    arms
}

#[test]
fn the_unbroken_enum_module_verifies() {
    assert!(broken(&common::lowered(ENUMS)).is_empty());
}

#[test]
fn a_match_that_misses_a_variant_without_a_wildcard() {
    let mut m = common::lowered(ENUMS);
    match_of(&mut m).pop();
    reports(
        &m,
        "a `match` on `Shape` covers neither every value nor `_`",
    );
}

#[test]
fn a_match_with_a_wildcard_may_miss_variants() {
    let src = format!(
        "{ENUMS}\nfn round(s: Shape) -> bool {{\n    match s {{\n        Shape.Circle(..) => true,\n        _ => false,\n    }}\n}}\n"
    );
    assert!(broken(&common::lowered(&src)).is_empty());
}

#[test]
fn a_match_without_arms() {
    let mut m = common::lowered(ENUMS);
    match_of(&mut m).clear();
    reports(&m, "a `match` has no arms");
}

#[test]
fn a_bind_of_a_field_the_variant_lacks() {
    let mut m = common::lowered(ENUMS);
    match_of(&mut m)[0].binds[0].0 = 5;
    reports(&m, "`Shape.Circle` has no field 5");
}

#[test]
fn a_variant_the_enum_lacks() {
    let mut m = common::lowered(ENUMS);
    if let efe_ir::ArmPattern::Variant { variant, .. } = &mut match_of(&mut m)[0].patterns[0] {
        *variant = 9;
    }
    reports(&m, "`Shape` has no variant 9");
}

#[test]
fn an_enum_new_with_the_wrong_number_of_fields() {
    let mut m = common::lowered(ENUMS);
    let i = func(&mut m, "make");
    let op = m.functions[i]
        .body
        .ops
        .iter_mut()
        .find(|op| matches!(op.kind, OpKind::EnumNew { .. }))
        .expect("an enum.new");
    if let OpKind::EnumNew { fields, .. } = &mut op.kind {
        fields.pop();
    }
    reports(&m, "`Shape.Rect` has 2 fields, but 1 are given");
}

// ----- Stage G2b: literal, range and or-patterns -----

const BYTES: &str = "
fn half(x: u8) -> i64 {
    match x {
        ..0x80 => 0,
        0x80.. => 1,
    }
}
";

fn byte_arms(m: &mut Module) -> &mut Vec<efe_ir::MatchArm> {
    let i = func(m, "half");
    let op = m.functions[i]
        .body
        .ops
        .iter_mut()
        .find(|op| matches!(op.kind, OpKind::Match { .. }))
        .expect("a match");
    let OpKind::Match { arms, .. } = &mut op.kind else {
        unreachable!()
    };
    arms
}

#[test]
fn an_integer_match_that_misses_values_without_a_wildcard() {
    let mut m = common::lowered(BYTES);
    assert!(broken(&m).is_empty(), "{:#?}", broken(&m));
    byte_arms(&mut m).pop();
    reports(&m, "a `match` on `u8` covers neither every value nor `_`");
}

#[test]
fn a_number_outside_the_value_s_type() {
    let mut m = common::lowered(BYTES);
    byte_arms(&mut m)[0].patterns = vec![efe_ir::ArmPattern::Int(300)];
    reports(&m, "the pattern 300 is outside its type");
    let mut m = common::lowered(BYTES);
    byte_arms(&mut m)[1].patterns = vec![efe_ir::ArmPattern::Range {
        start: Some(0x80),
        end: Some(0x100),
    }];
    reports(&m, "a range pattern's bound is outside its type");
}

#[test]
fn a_pattern_of_another_kind_than_the_value() {
    let mut m = common::lowered(BYTES);
    byte_arms(&mut m)[0].patterns = vec![efe_ir::ArmPattern::Str("a".to_owned())];
    reports(&m, "a `match` pattern is of another kind than its value");
}

#[test]
fn an_arm_of_alternatives_binds_nothing() {
    let mut m = common::lowered(ENUMS);
    let arms = match_of(&mut m);
    let extra = arms[2].patterns[0].clone();
    arms[0].patterns.push(extra);
    reports(&m, "a `match` arm binds a field but isn't one variant");
}

// ----- Stage G3c: maps -----

#[test]
fn a_map_new_with_a_key_and_no_value() {
    let mut m =
        common::lowered("fn f() -> i64 {\n    let m = [\"a\": 1, \"b\": 2];\n    len(m)\n}\n");
    assert!(broken(&m).is_empty(), "{:#?}", broken(&m));
    let i = func(&mut m, "f");
    let op = ops_mut(&mut m.functions[i])
        .find(|op| matches!(op.kind, OpKind::MapNew(_)))
        .expect("a map.new");
    if let OpKind::MapNew(items) = &mut op.kind {
        items.pop();
    }
    reports(
        &m,
        "`map.new` has 3 operands: its keys and values come in pairs",
    );
}

// ----- Variables a reader can't resolve (decision 252) -----

const SCOPES: &str = "\
let SIDE = 3;
struct S[M, type U] { x: tensor[f32; M]; u: U; }
enum E[type V] { Some(v: V), None }
layer Box { param w: tensor[f32; K]; param b: tensor[f32; K]; fn width(self) -> tensor[f32; K] { self.w } }
let G: tensor[f32; 3] = [1.0, 2.0, 3.0];
fn f[type T](x: tensor[E1; N, ..R], y: tensor[E1; N, ..R], t: T) -> T where E1: float {
    let mut s = x;
    s = y;
    t
}
fn sides(x: tensor[f32; SIDE]) -> tensor[f32; SIDE + 1] { zeros(SIDE + 1) }
";

/// The declaration called `name`.
fn def(m: &Module, name: &str) -> efe_resolve::DefId {
    let i = m.defs.iter().position(|d| d.name == name).expect(name);
    efe_resolve::DefId(u32::try_from(i).expect("few declarations"))
}

#[test]
fn variables_in_scope_and_constants_verify() {
    // The function's own, its layer's sizes, a layout's own, and a constant.
    assert!(broken(&common::lowered(SCOPES)).is_empty());
}

/// Each type that names nothing here, and what the verifier calls it.
fn unresolved(m: &Module, list: bool) -> Vec<(Ty, &'static str)> {
    use efe_check::dim::{Atom, Dim, Poly};
    use efe_check::ty::{Dt, Rest, Shape};
    let size = |a: Atom| Dim::Known(Poly::atom(a));
    let f32s = |dims: Vec<Dim>| Ty::tensor(Dt::Known(f32_ty()), Shape::known(dims));
    let rest = |r: Rest| {
        let shape = Shape {
            prefix: Vec::new(),
            rest: Some(r),
            suffix: Vec::new(),
        };
        Ty::tensor(Dt::Known(f32_ty()), shape)
    };
    let plus_one = Poly::atom(Atom::Fresh(0))
        .add(&Poly::constant(1))
        .expect("a small size");
    let types = vec![
        (Ty::Hole(0), "an open type argument"),
        (Ty::Error, "the error type"),
        (Ty::scalar(Dt::Var(0)), "an open element type"),
        (rest(Rest::Fresh(0)), "an open rank"),
        (f32s(vec![size(Atom::Fresh(0))]), "an open size"),
        (f32s(vec![Dim::Known(plus_one)]), "an open size"),
        // `S`'s, `E`'s and `Box`'s own variables, which `f` doesn't declare.
        (
            f32s(vec![size(Atom::Name(def(m, "M")))]),
            "a size not declared here",
        ),
        (
            f32s(vec![size(Atom::Name(def(m, "K")))]),
            "a size not declared here",
        ),
        (Ty::Param(def(m, "V")), "a type variable not declared here"),
    ];
    types
        .into_iter()
        .map(|(t, what)| (if list { Ty::list(t) } else { t }, what))
        .collect()
}

fn f32_ty() -> efe_parser::ElemType {
    efe_parser::ElemType::from_name("f32").expect("f32")
}

#[test]
fn a_type_that_names_nothing_here_is_rejected_everywhere() {
    let clean = common::lowered(SCOPES);
    // Alone, and inside another type.
    for (ty, what) in [unresolved(&clean, false), unresolved(&clean, true)].concat() {
        let check = |place: &str, change: &dyn Fn(&mut Module)| {
            let mut m = clean.clone();
            change(&mut m);
            let found = broken(&m);
            assert!(
                found.iter().any(|e| e.contains(what)),
                "{place}: `{what}` not reported for {ty:?}: {found:?}"
            );
        };
        let fi = clean.function_named("f").expect("f").0 as usize;
        check("a value", &|m| m.functions[fi].values[0] = ty.clone());
        check("a slot", &|m| m.functions[fi].slots[0].ty = ty.clone());
        check("a return type", &|m| m.functions[fi].ret = ty.clone());
        check("a global", &|m| m.globals[1].ty = ty.clone());
        if what != "a size not declared here" {
            check("a struct field", &|m| {
                m.structs[0].fields[0].ty = ty.clone()
            });
            check("a layer member", &|m| {
                m.layers[0].members[0].ty = ty.clone()
            });
        }
        if what != "a type variable not declared here" {
            check("an enum field", &|m| {
                m.enums[0].variants[0].fields[0].ty = ty.clone()
            });
        }
    }
}

/// A function's own variables mean nothing in another function, a layer's
/// sizes nothing outside its own methods and initializers.
#[test]
fn another_function_s_variables_are_rejected() {
    let clean = common::lowered(SCOPES);
    let f = clean.function_named("f").expect("f").0 as usize;
    let sides = clean.function_named("sides").expect("sides").0 as usize;
    for (value, what) in [
        (0, "an element-type variable not declared here"),
        (2, "a type variable not declared here"),
    ] {
        let mut m = clean.clone();
        m.functions[sides].values[0] = clean.functions[f].values[value].clone();
        assert!(
            broken(&m).iter().any(|e| e.contains(what)),
            "{what}: {:?}",
            broken(&m)
        );
    }
}

/// A `where` clause bounds the variables in the brackets, in their order, by a
/// bound of their kind (decision 255).
#[test]
fn a_bound_out_of_place() {
    let mut m = common::lowered(
        "fn f[type T](x: tensor[E; ..S], y: tensor[E; ..S], t: T, u: T) -> bool where E: float, T: eq { t == u }",
    );
    assert!(broken(&m).is_empty());
    let i = func(&mut m, "f");
    assert_eq!(m.functions[i].bounds.len(), 2);
    let with = |change: fn(&mut Function)| {
        let mut m = m.clone();
        change(&mut m.functions[i]);
        m
    };
    reports(&with(|f| f.bounds.swap(0, 1)), "`E: float` out of place");
    reports(
        &with(|f| f.bounds[0].1 = efe_parser::BoundKind::Key),
        "`E: key` out of place",
    );
    reports(
        &with(|f| {
            let b = f.bounds[0];
            f.bounds.insert(0, b);
        }),
        "`E: float` out of place",
    );
    reports(&with(|f| f.vars.clear()), "`E: float` out of place");
}

/// Constants that reach others in every way the text shows.
const ORDERED: &str = "
let M = 3;
let N = f();
let S = h([1.0, 2.0, 3.0]);
let T = ask(A(w: [1.0]));
fn f() -> i64 { g() }
fn g() -> i64 { M }
struct Box { x: tensor[f32; M]; }
fn h(u) -> Box { Box(x: u) }
layer A { param w: tensor[f32; 1]; fn size(self) -> i64 { N } }
layer B { param w: tensor[f32; 1]; fn size(self) -> i64 { T } }
fn ask(u) -> i64 { u.size() }
fn main() { print(N, S, T, B(w: [1.0]).size()); }
";

/// Swaps two of the globals, as the order they are computed in.
fn swapped(a: &str, b: &str) -> Module {
    let mut m = common::lowered(ORDERED);
    let at = |name: &str| m.globals.iter().position(|g| g.name == name);
    let (a, b) = (at(a).expect("a global"), at(b).expect("a global"));
    m.globals.swap(a, b);
    // Each `global.get` still means the global it meant.
    let fix = |g: &mut efe_ir::GlobalId| {
        if g.0 as usize == a {
            g.0 = b as u32;
        } else if g.0 as usize == b {
            g.0 = a as u32;
        }
    };
    for f in &mut m.functions {
        for op in ops_mut(f) {
            if let OpKind::GlobalGet(g) = &mut op.kind {
                fix(g);
            }
        }
    }
    m
}

#[test]
fn a_global_is_computed_before_what_needs_it() {
    // Through two calls, and through a size in a struct's field.
    let found = efe_ir::verify(&swapped("M", "S"));
    let text: Vec<String> = found.iter().map(ToString::to_string).collect();
    assert_eq!(text.len(), 2, "{text:#?}");
    assert!(
        text.iter()
            .any(|t| t.contains("in `Box`: reads the global `M`, which isn't computed before `S`")),
        "{text:#?}"
    );
    assert!(
        text.iter().any(|t| t.starts_with("in `g` at ")
            && t.contains("reads the global `M`, which isn't computed before `N`")),
        "{text:#?}"
    );
    // Through a method found by name.
    let m = swapped("N", "T");
    reports(
        &m,
        "reads the global `N`, which isn't computed before `T`, and that one can reach this",
    );
}

#[test]
fn a_method_found_by_name_counts_only_when_a_global_makes_its_layer() {
    // `B.size` reads `T`, which `ask` serves; no global makes a `B`.
    let mut m = common::lowered(ORDERED);
    let layer = |m: &Module, name: &str| m.layers.iter().find(|l| l.name == name).map(|l| l.def);
    let (a, b) = (layer(&m, "A"), layer(&m, "B").expect("a layer"));
    let i = func(&mut m, "T.init");
    for op in ops_mut(&mut m.functions[i]) {
        if let OpKind::LayerNew { def, .. } = &mut op.kind {
            assert_eq!(Some(*def), a);
            *def = b;
        }
    }
    reports(
        &m,
        "reads the global `T`, which isn't computed before `T`, and that one can reach this",
    );
}
