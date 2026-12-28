//! Decision 196 (Stage G3b2): untyped code fails where typed code fails to
//! compile.
//!
//! Each random program puts one value at one boundary, on one line: a typed
//! parameter, a `let` annotation, a field, a return, a generic call whose
//! two arguments bind one type variable, or a `key` bound. Its typed form
//! writes the value there; its untyped twin erases the value's static type
//! by passing it through `fn u(x) -> _ { x }`, with `[]` and `Option.None`
//! written as untyped helpers (`empty()`, `none()`) since nothing there
//! fixes their type. A model of the values says whether each fits:
//!
//! - **It fits:** the typed form compiles, and both forms print the same.
//! - **It doesn't:** the typed form's first compile error and the twin's
//!   runtime error are on the boundary's line, so the twin fails there and
//!   not later inside a callee.
//!
//! The model decides on the value, not its type: an empty list fits any
//! list type and `Option.None` any `Option`, as a context gives them in
//! typed code and as an unknown carried part passes in untyped code. A
//! list's items are never numbers or `bool`, which `[…]` makes a tensor
//! where nothing asks for a list.
//!
//! Since Stage G3c the values include maps (decisions 204 and 207): keys of
//! `str`, `i64` or `u8`, distinct by construction, weak keys and values
//! among them; the twin builds a map by untyped inserts, so its weak
//! entries stay weak until a boundary converts them. A map is never a
//! `key`.
//!
//! `EFE_BOUNDARYFUZZ` sets the count (200 by default), `EFE_BOUNDARYFUZZ_SEED`
//! the seed: `$env:EFE_BOUNDARYFUZZ = "20000"; cargo test --release -p
//! efe_interp --test boundaryfuzz -- --nocapture`.

mod common;

use std::fmt::Write;

use common::outcome;
use efe_interp::Options;

struct R(u64);

impl R {
    fn n(&mut self, k: u64) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0 % k
    }
}

#[derive(Clone, Debug, PartialEq)]
enum Ty {
    I64,
    F32,
    U8,
    Str,
    Bool,
    List(Box<Ty>),
    Opt(Box<Ty>),
    Boxed(Box<Ty>),
    Map(Box<Ty>, Box<Ty>),
}

#[derive(Clone, Debug)]
enum Val {
    I64,
    F32,
    U8,
    /// Weak literals (decision 197): `7` takes any number type, `300` any
    /// but `u8`, `2.5` a float type.
    W7,
    W300,
    WF,
    Str,
    Bool,
    List(Vec<Val>),
    Some(Box<Val>),
    None,
    Boxed(Box<Val>),
    /// Entries; a key is `I64`, `U8`, `W7`, `W300` or `Str`, written with
    /// its position so no two are equal (decision 203).
    Map(Vec<(Val, Val)>),
}

fn ty_text(t: &Ty) -> String {
    match t {
        Ty::I64 => "i64".to_owned(),
        Ty::F32 => "f32".to_owned(),
        Ty::U8 => "u8".to_owned(),
        Ty::Str => "str".to_owned(),
        Ty::Bool => "bool".to_owned(),
        Ty::List(e) => format!("list[{}]", ty_text(e)),
        Ty::Opt(e) => format!("Option[{}]", ty_text(e)),
        Ty::Boxed(e) => format!("Box[{}]", ty_text(e)),
        Ty::Map(k, v) => format!("map[{}, {}]", ty_text(k), ty_text(v)),
    }
}

const KEYS: [Ty; 3] = [Ty::Str, Ty::I64, Ty::U8];

fn key_ty(r: &mut R) -> Ty {
    KEYS[r.n(3) as usize].clone()
}

const NUMBERS: [Ty; 3] = [Ty::I64, Ty::F32, Ty::U8];

/// A random type; `in_list` for a list's element, a number only if `nums`
/// (a typed context makes `[7, 300]` a list; in a generic call it would be
/// a tensor), never `bool`.
fn ty(r: &mut R, depth: u32, in_list: bool, nums: bool) -> Ty {
    let leaves: &[Ty] = match (in_list, nums) {
        (true, false) => &[Ty::Str],
        (true, true) => &[Ty::Str, Ty::I64, Ty::F32, Ty::U8],
        (false, _) => &[Ty::I64, Ty::F32, Ty::U8, Ty::Str, Ty::Bool],
    };
    if depth >= 3 || r.n(3) == 0 {
        return leaves[r.n(leaves.len() as u64) as usize].clone();
    }
    // A list of numbers only where a list type reaches it directly: inside
    // `Option.Some(v: …)` or `Box(v: …)` typed code gives `[7]` no list
    // context, so it would be a tensor.
    match r.n(4) {
        0 => Ty::List(Box::new(ty(r, depth + 1, true, nums))),
        1 => Ty::Opt(Box::new(ty(r, depth + 1, false, false))),
        2 => Ty::Map(Box::new(key_ty(r)), Box::new(ty(r, depth + 1, false, nums))),
        _ => Ty::Boxed(Box::new(ty(r, depth + 1, false, false))),
    }
}

/// `t` with one part changed: a different type of the same place.
fn mutate(t: &Ty, r: &mut R, depth: u32, in_list: bool, nums: bool) -> Ty {
    if r.n(3) == 0 {
        let other = ty(r, depth, in_list, nums);
        if other != *t {
            return other;
        }
    }
    match t {
        Ty::List(e) => Ty::List(Box::new(mutate(e, r, depth + 1, true, nums))),
        Ty::Opt(e) => Ty::Opt(Box::new(mutate(e, r, depth + 1, false, false))),
        Ty::Boxed(e) => Ty::Boxed(Box::new(mutate(e, r, depth + 1, false, false))),
        Ty::Map(k, v) => {
            if r.n(2) == 0 {
                let others: Vec<Ty> = KEYS.into_iter().filter(|x| x != &**k).collect();
                let k2 = others[r.n(others.len() as u64) as usize].clone();
                Ty::Map(Box::new(k2), v.clone())
            } else {
                Ty::Map(k.clone(), Box::new(mutate(v, r, depth + 1, false, nums)))
            }
        }
        leaf => {
            let others: Vec<Ty> = [Ty::I64, Ty::F32, Ty::U8, Ty::Str, Ty::Bool]
                .into_iter()
                .filter(|x| {
                    x != leaf && (!in_list || *x == Ty::Str || (nums && NUMBERS.contains(x)))
                })
                .collect();
            if others.is_empty() {
                Ty::Opt(Box::new(Ty::Str))
            } else {
                others[r.n(others.len() as u64) as usize].clone()
            }
        }
    }
}

/// A random value of `t`; `closed` values have no `[]`, `Option.None` or
/// weak literal, so a generic call infers its type variable from them as
/// the model does. A `u8` place never gets `300`, so a list's own items
/// agree (`[300, 5_u8]` fails while it is built, before any boundary).
fn val(t: &Ty, r: &mut R, closed: bool) -> Val {
    let pick = |r: &mut R, typed: Val, weak: &[Val]| {
        let k = r.n(1 + weak.len() as u64) as usize;
        if closed || k == 0 {
            typed
        } else {
            weak[k - 1].clone()
        }
    };
    match t {
        Ty::I64 => pick(r, Val::I64, &[Val::W7, Val::W300]),
        Ty::F32 => pick(r, Val::F32, &[Val::W7, Val::W300, Val::WF]),
        Ty::U8 => pick(r, Val::U8, &[Val::W7]),
        Ty::Str => Val::Str,
        Ty::Bool => Val::Bool,
        Ty::List(e) => {
            let n = if closed { 1 + r.n(2) } else { r.n(3) };
            Val::List((0..n).map(|_| val(e, r, closed)).collect())
        }
        Ty::Opt(e) => {
            if !closed && r.n(3) == 0 {
                Val::None
            } else {
                Val::Some(Box::new(val(e, r, closed)))
            }
        }
        Ty::Boxed(e) => Val::Boxed(Box::new(val(e, r, closed))),
        Ty::Map(k, v) => {
            let n = if closed { 1 + r.n(2) } else { r.n(3) };
            Val::Map(
                (0..n)
                    .map(|_| (val(k, r, closed), val(v, r, closed)))
                    .collect(),
            )
        }
    }
}

/// The model: whether value `v` fits type `t`.
fn fits(v: &Val, t: &Ty) -> bool {
    match (v, t) {
        (Val::I64, Ty::I64)
        | (Val::F32, Ty::F32)
        | (Val::U8, Ty::U8)
        | (Val::W7, Ty::I64 | Ty::F32 | Ty::U8)
        | (Val::W300, Ty::I64 | Ty::F32)
        | (Val::WF, Ty::F32)
        | (Val::Str, Ty::Str)
        | (Val::Bool, Ty::Bool) => true,
        (Val::List(items), Ty::List(e)) => items.iter().all(|i| fits(i, e)),
        (Val::Some(x), Ty::Opt(e)) | (Val::Boxed(x), Ty::Boxed(e)) => fits(x, e),
        (Val::None, Ty::Opt(_)) => true,
        (Val::Map(es), Ty::Map(kt, vt)) => es.iter().all(|(k, v)| fits(k, kt) && fits(v, vt)),
        _ => false,
    }
}

/// Whether `v` is a `key` (decision 163): no float and no map inside.
fn is_key(v: &Val) -> bool {
    match v {
        Val::F32 | Val::WF | Val::Map(_) => false,
        Val::List(items) => items.iter().all(is_key),
        Val::Some(x) | Val::Boxed(x) => is_key(x),
        _ => true,
    }
}

/// A map's key at position `i`: distinct from the others by its text.
fn key_lit(k: &Val, i: usize) -> String {
    match k {
        Val::I64 => format!("{i}_i64"),
        Val::U8 => format!("{i}_u8"),
        Val::W7 => format!("{i}"),
        Val::W300 => format!("{}", 300 + i),
        Val::Str => format!("\"k{i}\""),
        other => unreachable!("a key is never {other:?}"),
    }
}

fn number(v: &Val) -> bool {
    matches!(
        v,
        Val::I64 | Val::F32 | Val::U8 | Val::W7 | Val::W300 | Val::WF
    )
}

/// `v` as typed code writes it (`untyped` false), or as the twin does: its
/// records built by untyped helpers, so weak fields stay weak, and a list
/// of numbers by untyped pushes, since an untyped `[7]` is a tensor.
fn lit(v: &Val, untyped: bool) -> String {
    match v {
        Val::I64 => "7_i64".to_owned(),
        Val::F32 => "1.5_f32".to_owned(),
        Val::U8 => "5_u8".to_owned(),
        Val::W7 => "7".to_owned(),
        Val::W300 => "300".to_owned(),
        Val::WF => "2.5".to_owned(),
        Val::Str => "\"s\"".to_owned(),
        Val::Bool => "true".to_owned(),
        Val::List(items) if items.is_empty() && untyped => "empty()".to_owned(),
        Val::List(items) if untyped && items.iter().any(number) => {
            items.iter().fold("empty()".to_owned(), |xs, i| {
                format!("app({xs}, {})", lit(i, true))
            })
        }
        Val::List(items) => {
            let parts: Vec<String> = items.iter().map(|i| lit(i, untyped)).collect();
            format!("[{}]", parts.join(", "))
        }
        Val::Some(x) if untyped => format!("some({})", lit(x, true)),
        Val::Some(x) => format!("Option.Some(v: {})", lit(x, untyped)),
        Val::None if untyped => "none()".to_owned(),
        Val::None => "Option.None".to_owned(),
        Val::Boxed(x) if untyped => format!("boxed({})", lit(x, true)),
        Val::Boxed(x) => format!("Box(v: {})", lit(x, untyped)),
        Val::Map(es) if untyped => es
            .iter()
            .enumerate()
            .fold("mempty()".to_owned(), |m, (i, (k, v))| {
                format!("put({m}, {}, {})", key_lit(k, i), lit(v, true))
            }),
        Val::Map(es) if es.is_empty() => "[:]".to_owned(),
        Val::Map(es) => {
            let parts: Vec<String> = es
                .iter()
                .enumerate()
                .map(|(i, (k, v))| format!("{}: {}", key_lit(k, i), lit(v, false)))
                .collect();
            format!("[{}]", parts.join(", "))
        }
    }
}

const HEADER: &str = "struct Box[type T] {\n    v: T;\n}\n\nfn u(x) -> _ {\n    x\n}\n\nfn empty() -> _ {\n    []\n}\n\nfn none() -> _ {\n    Option.None\n}\n\nfn some(x) -> _ {\n    Option.Some(v: x)\n}\n\nfn boxed(x) -> _ {\n    Box(v: x)\n}\n\nfn app(xs, x) -> _ {\n    push(xs, x)\n}\n\nfn mempty() -> _ {\n    [:]\n}\n\nfn put(m, k, v) -> _ {\n    let mut n = m;\n    n[k] = v;\n    n\n}\n\n";

/// A case: the typed program, its twin, the boundary's line, and whether
/// the value fits.
struct Case {
    kind: &'static str,
    typed: String,
    twin: String,
    line: u32,
    fit: bool,
}

fn line_of(src: &str, marker: &str) -> u32 {
    let at = src.find(marker).expect("the boundary is in the program");
    1 + src[..at].matches('\n').count() as u32
}

fn case(r: &mut R) -> Case {
    let kind = r.n(6);
    let closed = kind >= 4;
    let want = ty(r, 0, false, !closed);
    let of = if r.n(2) == 0 {
        want.clone()
    } else {
        mutate(&want, r, 0, false, !closed)
    };
    let v = val(&of, r, closed);
    let (t, u) = (lit(&v, false), format!("u({})", lit(&v, true)));
    let w = ty_text(&want);
    let build = |decl: &str, body: &str| format!("{HEADER}{decl}fn main() {{\n{body}\n}}\n");
    let (kind, typed, twin, fit) = match kind {
        0 => {
            let decl = format!("fn take(x: {w}) -> i64 {{\n    1\n}}\n\n");
            (
                "argument",
                build(&decl, &format!("    print(take({t})); // boundary")),
                build(&decl, &format!("    print(take({u})); // boundary")),
                fits(&v, &want),
            )
        }
        1 => (
            "let",
            build(
                "",
                &format!("    let x: {w} = {t}; // boundary\n    print(1);"),
            ),
            build(
                "",
                &format!("    let x: {w} = {u}; // boundary\n    print(1);"),
            ),
            fits(&v, &want),
        ),
        2 => {
            let decl = format!("struct F {{\n    x: {w};\n}}\n\n");
            (
                "field",
                build(
                    &decl,
                    &format!("    let f = F(x: {t}); // boundary\n    print(1);"),
                ),
                build(
                    &decl,
                    &format!("    let f = F(x: {u}); // boundary\n    print(1);"),
                ),
                fits(&v, &want),
            )
        }
        3 => {
            let decl = |x: &str| format!("fn ret() -> {w} {{\n    {x} // boundary\n}}\n\n");
            (
                "return",
                build(&decl(&t), "    let r = ret();\n    print(1);"),
                build(&decl(&u), "    let r = ret();\n    print(1);"),
                fits(&v, &want),
            )
        }
        4 => {
            // Two arguments bind one type variable: the first, typed, seeds
            // it (decision 195); the second must fit what it bound.
            let a = lit(&val(&want, r, true), false);
            let v2 = val(&of, r, false);
            let decl = "fn same[type T](a: T, b: T) -> i64 {\n    1\n}\n\n";
            (
                "generic call",
                build(
                    decl,
                    &format!("    print(same({a}, {})); // boundary", lit(&v2, false)),
                ),
                build(
                    decl,
                    &format!("    print(same({a}, u({}))); // boundary", lit(&v2, true)),
                ),
                fits(&v2, &want),
            )
        }
        _ => {
            let decl = "fn key[type K](x: K) -> i64 where K: key {\n    1\n}\n\n";
            (
                "key bound",
                build(decl, &format!("    print(key({t})); // boundary")),
                build(decl, &format!("    print(key({u})); // boundary")),
                is_key(&v),
            )
        }
    };
    let line = line_of(&typed, "// boundary");
    assert_eq!(line, line_of(&twin, "// boundary"));
    Case {
        kind,
        typed,
        twin,
        line,
        fit,
    }
}

/// The line of the first compile error of `src`, if it has one.
fn compile_error(src: &str) -> Option<u32> {
    let parsed = efe_parser::parse(src);
    let resolved = efe_resolve::resolve(src, &parsed.file);
    let checked = efe_check::check(src, &parsed.file, &resolved);
    let mut lines: Vec<u32> = parsed
        .diagnostics
        .iter()
        .map(|d| d.line())
        .chain(resolved.diagnostics.iter().map(|d| d.line))
        .chain(checked.diagnostics.iter().map(|d| d.line))
        .collect();
    lines.sort_unstable();
    lines.first().copied()
}

/// The line a rendered runtime error points at.
fn error_line(rendered: &str) -> Option<u32> {
    let at = rendered.find("t.efe:")?;
    rendered[at + 6..].split(':').next()?.parse().ok()
}

fn env(name: &str) -> Option<u64> {
    std::env::var(name).ok().and_then(|v| v.parse().ok())
}

#[test]
fn untyped_twins_fail_where_typed_programs_fail_to_compile() {
    let count = env("EFE_BOUNDARYFUZZ").unwrap_or(200);
    let seed = env("EFE_BOUNDARYFUZZ_SEED").unwrap_or(0x2545_F491_4F6C_DD1D);
    let mut r = R(seed);
    let (mut fit, mut misfit) = (0, 0);
    let mut kinds: Vec<(&str, u32)> = Vec::new();
    let mut findings = String::new();
    for i in 0..count {
        let c = case(&mut r);
        match kinds.iter_mut().find(|(k, _)| *k == c.kind) {
            Some((_, n)) => *n += 1,
            None => kinds.push((c.kind, 1)),
        }
        assert_eq!(
            compile_error(&c.twin),
            None,
            "the twin must compile:\n{}",
            c.twin
        );
        let twin = outcome(&c.twin, &Options::default());
        let problem = if c.fit {
            match (compile_error(&c.typed), &twin) {
                (Some(l), _) => Some(format!(
                    "the model says it fits, but the typed form fails to compile at line {l}"
                )),
                (None, Err(e)) => {
                    Some(format!("the model says it fits, but the twin failed:\n{e}"))
                }
                (None, Ok((out, _))) => {
                    let typed = outcome(&c.typed, &Options::default());
                    match typed {
                        Ok((t, _)) if t == *out => {
                            fit += 1;
                            None
                        }
                        other => Some(format!("the forms differ: {other:?} and {out:?}")),
                    }
                }
            }
        } else {
            match (compile_error(&c.typed), &twin) {
                (Some(l), Err(e)) if l == c.line && error_line(e) == Some(c.line) => {
                    misfit += 1;
                    None
                }
                (typed, twin) => Some(format!(
                    "the model says it doesn't fit (line {}): typed compile error at {typed:?}, twin {twin:?}",
                    c.line
                )),
            }
        };
        if let Some(p) = problem {
            let _ = writeln!(
                findings,
                "program {i} ({}): {p}\n--- typed\n{}--- twin\n{}",
                c.kind, c.typed, c.twin
            );
            if findings.len() > 20_000 {
                break;
            }
        }
    }
    eprintln!(
        "{count} programs (seed {seed}): {fit} fit and ran the same, {misfit} failed on the boundary's line in both forms; {kinds:?}"
    );
    assert!(findings.is_empty(), "{findings}");
}

// ----- Routes (decision 266) -----

/// Declarations every route program has.
const PARTS: &str = "struct Q[N] { a: tensor[f32; N]; }
struct Two { x: %T; k: i64; }
struct Box[type A] { v: A; }
enum Full[type A] { Of(v: A), No }
struct Bag[type A] { l: list[A]; m: map[str, A]; }
struct Pair[type A] { a: A; b: A; }
struct Rows { l: list[tensor[f32; 2]]; }
struct Held[N] { l: list[tensor[f32; N]]; }
enum K { A, B }
layer Net { param w: tensor[f32; 2]; fn take(self, x: %T) -> %T { x } fn same[type A](self, x: A) -> A { x } }
fn any(x) -> _ { x }
fn weak(x) -> _ { let mut l: _ = any([\"\"]); l = []; push(l, x) }
fn mnone() -> _ { [:] }
fn wmap(x) -> _ { let mut m: _ = mnone(); m[\"a\"] = x; m }
fn ints2() -> tensor[i64; 2] { let t: tensor[i64; 2] = [1, 2]; t }
fn f2() -> tensor[f32; 2] { ones(2) }
fn f3() -> tensor[f32; 3] { ones(3) }
fn lt(n: i64) -> list[tensor[f32; _]] { let l: list[tensor[f32; _]] = [ones(n) * 1.0]; l }
fn good() -> %T { %G }
fn goods() -> list[%T] { let l: list[%T] = [good()]; l }
fn goodm() -> map[str, %T] { let m: map[str, %T] = [\"a\": good()]; m }
fn mt(n: i64) -> map[str, tensor[f32; _]] { let m: map[str, tensor[f32; _]] = [\"a\": ones(n) * 1.0]; m }
fn mixed(n: i64) -> list[tensor[f32; _]] { let l: list[tensor[f32; _]] = [f2(), ones(n) * 1.0]; l }
fn lq(n: i64) -> list[Q[_]] { let l: list[Q[_]] = [Q(a: ones(n) * 1.0)]; l }
fn pick[type A](a: A, x) -> A { x }
fn first[type A](l: list[A]) -> A { l[0] }
fn at[type A](m: map[str, A]) -> A { m[\"a\"] }
fn inner[type A](b: Bag[A]) -> A { b.l[0] }
fn opened[type A](o: Option[A], a: A) -> A { match o { Option.Some(v) => v, Option.None => a } }
fn sized(l: list[tensor[E; N, ..R]], w: tensor[E; N, ..R]) -> tensor[E; N, ..R] { l[0] }
fn rows(h: Held[N]) -> tensor[f32; N] { h.l[0] }
fn take(x: %T) -> %T { x }
fn add[type A](l: list[A], x: A) -> list[A] { push(l, x) }
fn pair[type A](a: A, b: A) -> list[A] { let l: list[A] = [a, b]; l }
fn untyped(x) -> _ { x }
fn cast[type A](x) -> A { x }
fn wrap[type A](x) -> list[A] { let l: list[A] = weak(x); l }
";

/// A type, a value of it, values that fit it or don't, and statements that read
/// all that a value `e` of it holds.
const TYPES: &[(&str, &str, &[&str], &str)] = &[
    (
        "i64",
        "1",
        &[
            "7", "300", "7_i64", "5_u8", "1.5_f32", "\"s\"", "ones(2)", "true",
        ],
        "",
    ),
    (
        "u8",
        "1",
        &["7", "300", "5_u8", "7_i64", "2.5", "\"s\""],
        "",
    ),
    (
        "f32",
        "1.5",
        &["7", "2.5", "1.5_f32", "1.5_f64", "7_i64", "\"s\"", "f2()"],
        "",
    ),
    ("str", "\"g\"", &["\"s\"", "7", "[\"a\"]"], ""),
    ("bool", "true", &["false", "7", "ones(2) > 0.0"], ""),
    (
        "tensor[f32; 2]",
        "ones(2)",
        &[
            "f2()",
            "f3()",
            "ones(2)",
            "ones(3)",
            "ones(2, 2)",
            "ints2()",
            "[7, 7]",
            "1.5",
            "\"s\"",
        ],
        "",
    ),
    (
        "Q[2]",
        "Q(a: ones(2))",
        &["Q(a: f2())", "Q(a: f3())", "Box(v: 1)", "\"s\""],
        "print(e.a);",
    ),
    (
        "list[i64]",
        "[1]",
        &["weak(7)", "weak(\"s\")", "weak(5_u8)", "[\"a\"]", "[1, 2]"],
        "for y in e { print(y); }",
    ),
    (
        "list[tensor[f32; 2]]",
        "[ones(2)]",
        &[
            "lt(2)",
            "lt(3)",
            "weak(f2())",
            "weak(f3())",
            "weak(ints2())",
        ],
        "for y in e { print(y); } print(e[0], last(e), first(e), sized(e, f2()));",
    ),
    (
        "map[str, u8]",
        "[\"a\": 1]",
        &[
            "wmap(7)",
            "wmap(5_u8)",
            "wmap(300)",
            "wmap(\"s\")",
            "weak(7)",
        ],
        "print(e[\"a\"]);",
    ),
    (
        "Option[i64]",
        "Option.Some(v: 1)",
        &[
            "Option.Some(v: 7)",
            "Option.Some(v: \"s\")",
            "Option.None",
            "7",
        ],
        "match e { Option.Some(v) => print(v), Option.None => {} }",
    ),
    (
        "Option[tensor[f32; 2]]",
        "Option.Some(v: ones(2))",
        &[
            "Option.Some(v: f2())",
            "Option.Some(v: f3())",
            "Option.None",
        ],
        "match e { Option.Some(v) => print(v), Option.None => {} } print(opened(e, f2()));",
    ),
    (
        "Box[map[str, u8]]",
        "Box(v: [\"a\": 1])",
        &["Box(v: wmap(7))", "Box(v: wmap(5_u8))", "Box(v: 7)"],
        "print(e.v[\"a\"]);",
    ),
    (
        "Box[list[f32]]",
        "Box(v: [1.5])",
        &[
            "Box(v: weak(7))",
            "Box(v: weak(2.5))",
            "Box(v: weak(\"s\"))",
        ],
        "print(e.v[0]);",
    ),
    (
        "Net",
        "Net(w: ones(2))",
        &["Net(w: ones(2))", "Q(a: f2())", "7"],
        "",
    ),
    (
        "list[list[tensor[f32; 2]]]",
        "[[f2()]]",
        &[
            "weak(lt(2))",
            "weak(lt(3))",
            "weak(weak(f3()))",
            "[mixed(3)]",
            "[mixed(2)]",
        ],
        "for y in e { for z in y { print(z); } } print(e[0][0], last(last(e)), first(first(e)));",
    ),
    (
        "map[str, tensor[f32; 2]]",
        "[\"a\": f2()]",
        &[
            "mt(2)",
            "mt(3)",
            "wmap(f2())",
            "wmap(f3())",
            "wmap(ints2())",
        ],
        "for y in values(e) { print(y); } print(e[\"a\"], get_or(e, \"a\", f2()), at(e)); match get(e, \"a\") { Option.Some(v) => print(v), Option.None => {} }",
    ),
    (
        "map[str, list[tensor[f32; 2]]]",
        "[\"a\": [f2()]]",
        &[
            "wmap(lt(2))",
            "wmap(lt(3))",
            "wmap(mixed(3))",
            "wmap(weak(f3()))",
        ],
        "print(last(e[\"a\"]), at(e)[0]);",
    ),
    (
        "list[Q[2]]",
        "[Q(a: ones(2))]",
        &["lq(2)", "lq(3)", "weak(Q(a: f2()))", "weak(Q(a: f3()))"],
        "for q in e { print(q.a); } print(e[0].a, first(e));",
    ),
    (
        "Option[Q[2]]",
        "Option.Some(v: Q(a: ones(2)))",
        &[
            "Option.Some(v: Q(a: f2()))",
            "Option.Some(v: Q(a: f3()))",
            "Option.Some(v: lq(3)[0])",
            "Option.None",
        ],
        "match e { Option.Some(v) => print(v.a), Option.None => {} }",
    ),
    (
        "Option[list[tensor[f32; 2]]]",
        "Option.Some(v: [f2()])",
        &[
            "Option.Some(v: lt(2))",
            "Option.Some(v: lt(3))",
            "Option.Some(v: mixed(3))",
            "Option.None",
        ],
        "match e { Option.Some(v) => print(last(v)), Option.None => {} }",
    ),
    (
        "Bag[tensor[f32; 2]]",
        "Bag(l: [f2()], m: [\"a\": f2()])",
        &[
            "Bag(l: lt(2), m: mt(2))",
            "Bag(l: lt(2), m: mt(3))",
            "Bag(l: lt(3), m: mt(2))",
            "Bag(l: weak(f3()), m: wmap(f2()))",
        ],
        "print(inner(e), at(e.m), e.l[0], e.m[\"a\"]);",
    ),
    (
        "Pair[tensor[f32; 2]]",
        "Pair(a: f2(), b: f2())",
        &[
            "Pair(a: any(f2()), b: any(f3()))",
            "Pair(a: any(f2()), b: any(f2()))",
            "Pair(a: any(f2()), b: any(\"s\"))",
        ],
        "print(e.a, e.b);",
    ),
    (
        "Pair[list[tensor[f32; 2]]]",
        "Pair(a: [f2()], b: [f2()])",
        &["Pair(a: lt(2), b: lt(3))", "Pair(a: lt(2), b: mixed(2))"],
        "print(e.a[0], last(e.b));",
    ),
    (
        "Rows",
        "Rows(l: [f2()])",
        &[
            "Rows(l: any(lt(2)))",
            "Rows(l: any(lt(3)))",
            "Rows(l: any(mixed(3)))",
        ],
        "for y in e.l { print(y); } print(e.l[0]);",
    ),
    (
        "Held[2]",
        "Held(l: any(weak(f2())))",
        &[
            "Held(l: lt(2))",
            "Held(l: lt(3))",
            "Held(l: any(weak(f3())))",
            "Held(l: any(weak(f2())))",
        ],
        "print(e.l[0], rows(e));",
    ),
];

/// A route: its name, its statements, and what holds the value after it: the
/// value itself, a list of it, or a map of it at `"a"`.
type Route = (&'static str, &'static str, char);

const ROUTES: &[Route] = &[
    ("let", "let n: %T = u;", 'v'),
    ("assign, annotated", "let mut n: %T = good(); n = u;", 'v'),
    ("assign, inferred", "let mut n = good(); n = u;", 'v'),
    (
        "assign, in a loop",
        "let mut n = good(); for i in 0..2 { n = u; }",
        'v',
    ),
    (
        "assign, in a branch",
        "let mut n = good(); if c { n = u; }",
        'v',
    ),
    (
        "if, unknown first",
        "let n = if c { u } else { good() };",
        'v',
    ),
    (
        "if, unknown second",
        "let n = if c { good() } else { u };",
        'v',
    ),
    (
        "if, else if",
        "let n = if c { good() } else if c { good() } else { u };",
        'v',
    ),
    (
        "match, unknown first",
        "let n = match k { K.A => u, K.B => good() };",
        'v',
    ),
    (
        "match, unknown last",
        "let n = match k { K.B => good(), K.A => u };",
        'v',
    ),
    (
        "nested blocks",
        "let n = if c { { { u } } } else { { good() } };",
        'v',
    ),
    ("block", "let n = { let q = 1; u };", 'v'),
    (
        "generic function, untyped result",
        "let n = pick(good(), u);",
        'v',
    ),
    (
        "generic function reads an item",
        "let l: list[%T] = any(weak(u)); let n = first(l);",
        'v',
    ),
    (
        "in a struct's list",
        "let b: Bag[%T] = any(Bag(l: weak(u), m: wmap(u))); let n = inner(b);",
        'v',
    ),
    (
        "in an enum's payload",
        "let o: Option[%T] = any(Option.Some(v: u)); let n = opened(o, good());",
        'v',
    ),
    (
        "two fields of one type",
        "let p: Pair[%T] = any(Pair(a: any(good()), b: u)); let n = p.b;",
        'v',
    ),
    (
        "two fields of one type, in a list",
        "let l: list[Pair[%T]] = any(weak(Pair(a: any(good()), b: u))); let n = l[0].b;",
        'v',
    ),
    ("argument", "let n = take(u);", 'v'),
    ("method argument", "let n = Net(w: ones(2)).take(u);", 'v'),
    (
        "method by name",
        "let n: %T = any(Net(w: ones(2))).take(u);",
        'v',
    ),
    (
        "generic method",
        "let n: %T = Net(w: ones(2)).same(u);",
        'v',
    ),
    ("return", "let n: %T = untyped(u);", 'v'),
    ("struct field", "let n = Two(x: u, k: 1).x;", 'v'),
    (
        "field write",
        "let mut s = Two(x: good(), k: 1); s.x = u; let n = s.x;",
        'v',
    ),
    (
        "field write by name",
        "let mut s: _ = any(Two(x: good(), k: 1)); s.x = u; let r: Two = s; let n = r.x;",
        'v',
    ),
    (
        "generic struct",
        "let s: Box[%T] = Box(v: u); let n = s.v;",
        'v',
    ),
    (
        "generic enum",
        "let s: Full[%T] = Full.Of(v: u); let n = match s { Full.Of(v) => v, Full.No => good() };",
        'v',
    ),
    (
        "Option",
        "let s: Option[%T] = Option.Some(v: u); let n = match s { Option.Some(v) => v, Option.None => good() };",
        'v',
    ),
    ("literal", "let n: list[%T] = [u];", 'l'),
    (
        "literal beside a typed item",
        "let n: list[%T] = [good(), u];",
        'l',
    ),
    ("push", "let mut n = goods(); n = push(n, u);", 'l'),
    ("insert", "let mut n = goods(); n = insert(n, 0, u);", 'l'),
    ("index_set", "let mut n = goods(); n[0] = u;", 'l'),
    (
        "nested index_set",
        "let mut m: list[list[%T]] = [goods()]; m[0][0] = u; let n = m[0];",
        'l',
    ),
    ("concat", "let mut n = goods(); n = concat(n, [u]);", 'l'),
    (
        "concat an untyped list",
        "let mut n = goods(); n = concat(n, weak(u));",
        'l',
    ),
    ("whole untyped list", "let n: list[%T] = weak(u);", 'l'),
    (
        "whole untyped list, assigned",
        "let mut n = goods(); n = weak(u);",
        'l',
    ),
    (
        "generic function",
        "let mut n = goods(); n = add(n, u);",
        'l',
    ),
    (
        "generic function, two values",
        "let n = pair(good(), u);",
        'l',
    ),
    (
        "generic function, unknown first",
        "let n: list[%T] = pair(u, good());",
        'l',
    ),
    ("map literal", "let n: map[str, %T] = [\"a\": u];", 'm'),
    ("map insert", "let mut n = goodm(); n[\"b\"] = u;", 'm'),
    ("map replace", "let mut n = goodm(); n[\"a\"] = u;", 'm'),
    ("whole untyped map", "let n: map[str, %T] = wmap(u);", 'm'),
    (
        "whole untyped map, assigned",
        "let mut n = goodm(); n = wmap(u);",
        'm',
    ),
    (
        "grouping",
        "let mut m: map[str, list[%T]] = [:]; m[\"a\"] = push(get_or(m, \"a\", []), u); let n = m[\"a\"];",
        'l',
    ),
    (
        "get_or's default",
        "let n = get_or(goodm(), \"z\", u);",
        'v',
    ),
    ("result typed by its context", "let n: %T = cast(u);", 'v'),
    (
        "result typed by its context, inside",
        "let n: list[%T] = wrap(u);",
        'l',
    ),
];

/// One program of one route: the route's name and the source.
fn route(r: &mut R) -> (&'static str, String) {
    let (ty, good, values, deep) = TYPES[r.n(TYPES.len() as u64) as usize];
    let (name, body, holds) = ROUTES[r.n(ROUTES.len() as u64) as usize];
    let value = values[r.n(values.len() as u64) as usize];
    // Mostly a parameter without a type; sometimes one known in part.
    let part = match (ty, r.n(4)) {
        ("tensor[f32; 2]", 0) => ": tensor[f32; _]",
        ("tensor[f32; 2]", 1) => ": tensor[_; 2]",
        ("tensor[f32; 2]", 2) => ": tensor[f32]",
        ("Q[2]", 0) => ": Q",
        ("list[i64]" | "list[tensor[f32; 2]]", 0) => ": list",
        ("list[tensor[f32; 2]]", 1) => ": list[tensor[f32; _]]",
        ("Option[i64]", 0) => ": Option",
        _ => "",
    };
    let read = match (holds, r.n(5)) {
        ('v', _) => "let x = n;",
        ('l', 0) => "let x = n[0];",
        ('l', 1) => "let x = last(n);",
        ('l', 2) => "for y in n { print(y); } let x = n[len(n) - 1];",
        ('l', 3) => "let x = n[0..1][0];",
        ('l', _) => "let x = last(reverse(n));",
        (_, 0) => "for y in values(n) { print(y); } let x = last(values(n));",
        (_, 1) => "let x = match get(n, \"a\") { Option.Some(v) => v, Option.None => good() };",
        (_, 2) => "let x = get_or(n, \"a\", good());",
        _ => "let x = n[\"a\"];",
    };
    let flag = r.n(2) == 0;
    let src = format!(
        "{PARTS}fn go(c: bool, k: K, u{part}) {{\n    {body}\n    {read}\n    let e: %T = x;\n    print(take(e));\n    {deep}\n}}\nfn main() {{\n    go({flag}, K.A, any({value}));\n}}\n"
    );
    (name, src.replace("%G", good).replace("%T", ty))
}

/// Every value fits the type the IR prints for it, whatever untyped code
/// passes through assignments, joins, containers and fields. `EFE_ROUTES`
/// sets the count, `EFE_ROUTES_SEED` the seed, and `EFE_SOUND` a file that
/// takes the programs with findings.
#[test]
fn untyped_values_fit_their_printed_types() {
    use efe_interp::{Misfit, run_sound};
    let count = env("EFE_ROUTES").unwrap_or(1_000);
    let seed = env("EFE_ROUTES_SEED").unwrap_or(0x2545_F491_4F6C_DD1D);
    let mut r = R(seed);
    let (mut ran, mut stopped, mut uncompiled) = (0, 0, 0);
    let mut found: std::collections::BTreeMap<(Misfit, &str, String), (u32, String)> =
        std::collections::BTreeMap::new();
    for _ in 0..count {
        let (name, src) = route(&mut r);
        if compile_error(&src).is_some() {
            uncompiled += 1;
            continue;
        }
        let module = efe_ir::lower_source(&src).expect("it checks clean");
        assert!(efe_ir::verify(&module).is_empty(), "{src}");
        common::keep_ir(&module, &src);
        let (result, mismatches, places) =
            run_sound(&module, &[], &mut Vec::new(), &Options::default());
        common::not_internal(&result, &src);
        common::note_reached(&module, &places);
        if result.is_ok() {
            ran += 1;
        } else {
            stopped += 1;
        }
        // The first is the cause; what reads it afterwards follows from it.
        if let Some(m) = mismatches.iter().find(|m| !m.misfit.is_excepted()) {
            let place = m.place.split('$').next().unwrap_or("");
            let place = format!("{place}: `{}` holds `{}`", m.printed, m.got);
            let entry = found
                .entry((m.misfit, name, place))
                .or_insert_with(|| (0, format!("{m}\n{src}")));
            entry.0 += 1;
        }
    }
    eprintln!(
        "{count} programs (seed {seed}): {ran} ran, {stopped} stopped, {uncompiled} don't compile"
    );
    assert!(uncompiled * 2 < count, "most programs must compile");
    let mut report = String::new();
    for ((misfit, name, place), (n, first)) in &found {
        let _ = writeln!(report, "{n:6} {misfit:?} | {name} | {place}");
        if let Some(path) = std::env::var_os("EFE_SOUND") {
            use std::io::Write as _;
            let mut file = std::fs::OpenOptions::new()
                .create(true)
                .append(true)
                .open(path)
                .expect("open EFE_SOUND's file");
            writeln!(file, "FOUND {n} {misfit:?} | {name} | {place}\n{first}END").expect("write");
        }
    }
    assert!(found.is_empty(), "\n{report}");
}

/// A random operand of a bit function: a scalar or a row, of any element type
/// or of none.
fn operand(r: &mut R) -> String {
    const TYPES: [&str; 16] = [
        "i4", "i8", "i16", "i32", "i64", "u8", "u16", "u32", "u64", "f16", "bf16", "f32", "f64",
        "f8e4m3", "f8e5m2", "",
    ];
    // Two draws in three from a few types, so that the two sides often agree.
    let t = if r.n(3) == 0 {
        TYPES[usize::try_from(r.n(16)).expect("small")]
    } else {
        ["u8", "i64", "u32", "", "i4"][usize::try_from(r.n(5)).expect("small")]
    };
    let mut one = || {
        let n = [
            "0", "1", "2", "7", "100", "200", "255", "300", "70000", "-1", "-8",
        ][usize::try_from(r.n(11)).expect("small")];
        let dot = if t.starts_with('f') || t.starts_with('b') || (t.is_empty() && r.n(6) == 0) {
            ".0"
        } else {
            ""
        };
        let suffix = if t.is_empty() {
            String::new()
        } else {
            format!("_{t}")
        };
        format!("{n}{dot}{suffix}")
    };
    let (a, b) = (one(), one());
    match r.n(12) {
        0 => "true".to_owned(),
        1..=4 => format!("[{a}, {b}]"),
        _ => a,
    }
}

/// The bit functions follow decision 196 too: a call that doesn't compile with
/// typed operands stops when their types are only known as the program runs,
/// and one that compiles prints the same, or stops with the same message.
#[test]
fn bit_functions_agree_between_typed_and_untyped_code() {
    const ONE: [&str; 11] = [
        "to_bits",
        "f16_from_bits",
        "bf16_from_bits",
        "f32_from_bits",
        "f64_from_bits",
        "f8e4m3_from_bits",
        "f8e5m2_from_bits",
        "i8_from_bits",
        "i16_from_bits",
        "i32_from_bits",
        "i64_from_bits",
    ];
    let count = env("EFE_BOUNDARYFUZZ").unwrap_or(200).max(1_000);
    let seed = env("EFE_BOUNDARYFUZZ_SEED").unwrap_or(0x2545_F491_4F6C_DD1D);
    let mut r = R(seed);
    let (mut same, mut refused, mut both_stop) = (0, 0, 0);
    let first = |e: &str| e.lines().next().unwrap_or("").to_owned();
    for _ in 0..count {
        let (typed, twin) = if r.n(3) == 0 {
            let f = ONE[usize::try_from(r.n(11).min(r.n(11))).expect("small")];
            let x = operand(&mut r);
            (format!("{f}({x})"), format!("{f}(u({x}))"))
        } else {
            let f = ["wrapping_add", "wrapping_sub", "wrapping_mul"]
                [usize::try_from(r.n(3)).expect("small")];
            let (x, y) = (operand(&mut r), operand(&mut r));
            (format!("{f}({x}, {y})"), format!("{f}(u({x}), u({y}))"))
        };
        let program =
            |e: &str| format!("fn u(x) -> _ {{ x }}\nfn main() {{\n    print({e});\n}}\n");
        // An operand that doesn't fit its own suffix is no test.
        if efe_ir::lower_source(&program(&twin)).is_none() {
            continue;
        }
        let loose = outcome(&program(&twin), &Options::default()).map(|(out, _)| out);
        if efe_ir::lower_source(&program(&typed)).is_none() {
            refused += 1;
            assert!(
                loose.is_err(),
                "{typed} doesn't compile, but its twin printed {loose:?}"
            );
            continue;
        }
        let strict = outcome(&program(&typed), &Options::default()).map(|(out, _)| out);
        match (&strict, &loose) {
            (Ok(a), Ok(b)) => {
                same += 1;
                assert_eq!(a, b, "{typed}");
            }
            (Err(a), Err(b)) => {
                both_stop += 1;
                assert_eq!(first(a), first(b), "{typed}");
            }
            _ => panic!("{typed}: typed gives {strict:?}, untyped {loose:?}"),
        }
    }
    eprintln!(
        "{count} calls of bit functions (seed {seed}): {same} print the same, {refused} are refused by both, {both_stop} stop in both"
    );
    assert!(same > count / 20 && refused > count / 20 && both_stop > 0);
}
