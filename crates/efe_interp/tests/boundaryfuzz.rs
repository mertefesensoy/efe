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
    Str,
    Bool,
    List(Box<Ty>),
    Opt(Box<Ty>),
    Boxed(Box<Ty>),
}

#[derive(Clone, Debug)]
enum Val {
    I64,
    F32,
    Str,
    Bool,
    List(Vec<Val>),
    Some(Box<Val>),
    None,
    Boxed(Box<Val>),
}

fn ty_text(t: &Ty) -> String {
    match t {
        Ty::I64 => "i64".to_owned(),
        Ty::F32 => "f32".to_owned(),
        Ty::Str => "str".to_owned(),
        Ty::Bool => "bool".to_owned(),
        Ty::List(e) => format!("list[{}]", ty_text(e)),
        Ty::Opt(e) => format!("Option[{}]", ty_text(e)),
        Ty::Boxed(e) => format!("Box[{}]", ty_text(e)),
    }
}

/// A random type; `in_list` for a list's element, which is never a tensor.
fn ty(r: &mut R, depth: u32, in_list: bool) -> Ty {
    let leaves: &[Ty] = if in_list {
        &[Ty::Str]
    } else {
        &[Ty::I64, Ty::F32, Ty::Str, Ty::Bool]
    };
    if depth >= 3 || r.n(3) == 0 {
        return leaves[r.n(leaves.len() as u64) as usize].clone();
    }
    match r.n(3) {
        0 => Ty::List(Box::new(ty(r, depth + 1, true))),
        1 => Ty::Opt(Box::new(ty(r, depth + 1, false))),
        _ => Ty::Boxed(Box::new(ty(r, depth + 1, false))),
    }
}

/// `t` with one part changed: a different type of the same place.
fn mutate(t: &Ty, r: &mut R, depth: u32, in_list: bool) -> Ty {
    if r.n(3) == 0 {
        let other = ty(r, depth, in_list);
        if other != *t {
            return other;
        }
    }
    match t {
        Ty::List(e) => Ty::List(Box::new(mutate(e, r, depth + 1, true))),
        Ty::Opt(e) => Ty::Opt(Box::new(mutate(e, r, depth + 1, false))),
        Ty::Boxed(e) => Ty::Boxed(Box::new(mutate(e, r, depth + 1, false))),
        leaf => {
            let others: Vec<Ty> = [Ty::I64, Ty::F32, Ty::Str, Ty::Bool]
                .into_iter()
                .filter(|x| x != leaf && (!in_list || *x == Ty::Str))
                .collect();
            if others.is_empty() {
                Ty::Opt(Box::new(Ty::Str))
            } else {
                others[r.n(others.len() as u64) as usize].clone()
            }
        }
    }
}

/// A random value of `t`; `closed` values have no `[]` or `Option.None`,
/// so a generic call can infer its type variable from them.
fn val(t: &Ty, r: &mut R, closed: bool) -> Val {
    match t {
        Ty::I64 => Val::I64,
        Ty::F32 => Val::F32,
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
    }
}

/// The model: whether value `v` fits type `t`.
fn fits(v: &Val, t: &Ty) -> bool {
    match (v, t) {
        (Val::I64, Ty::I64) | (Val::F32, Ty::F32) | (Val::Str, Ty::Str) | (Val::Bool, Ty::Bool) => {
            true
        }
        (Val::List(items), Ty::List(e)) => items.iter().all(|i| fits(i, e)),
        (Val::Some(x), Ty::Opt(e)) | (Val::Boxed(x), Ty::Boxed(e)) => fits(x, e),
        (Val::None, Ty::Opt(_)) => true,
        _ => false,
    }
}

fn has_float(v: &Val) -> bool {
    match v {
        Val::F32 => true,
        Val::List(items) => items.iter().any(has_float),
        Val::Some(x) | Val::Boxed(x) => has_float(x),
        _ => false,
    }
}

/// `v` as typed code writes it (`untyped` false), or as the twin does.
fn lit(v: &Val, untyped: bool) -> String {
    match v {
        Val::I64 => "7_i64".to_owned(),
        Val::F32 => "1.5_f32".to_owned(),
        Val::Str => "\"s\"".to_owned(),
        Val::Bool => "true".to_owned(),
        Val::List(items) if items.is_empty() && untyped => "empty()".to_owned(),
        Val::List(items) => {
            let parts: Vec<String> = items.iter().map(|i| lit(i, untyped)).collect();
            format!("[{}]", parts.join(", "))
        }
        Val::Some(x) => format!("Option.Some(v: {})", lit(x, untyped)),
        Val::None if untyped => "none()".to_owned(),
        Val::None => "Option.None".to_owned(),
        Val::Boxed(x) => format!("Box(v: {})", lit(x, untyped)),
    }
}

const HEADER: &str = "struct Box[type T] {\n    v: T;\n}\n\nfn u(x) -> _ {\n    x\n}\n\nfn empty() -> _ {\n    []\n}\n\nfn none() -> _ {\n    Option.None\n}\n\n";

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
    let want = ty(r, 0, false);
    let kind = r.n(6);
    let closed = kind >= 4;
    let of = if r.n(2) == 0 {
        want.clone()
    } else {
        mutate(&want, r, 0, false)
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
                !has_float(&v),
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
