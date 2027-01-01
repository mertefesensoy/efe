//! Only on a throwaway branch: counts what a program runs.
#![allow(missing_docs, clippy::all, clippy::pedantic)]

use std::cell::{Cell, RefCell};
use std::collections::HashMap;

use efe_check::ty::{Dt, Ty, WeakKind};
use efe_ir::{ArmPattern, Builtin, Function, Module, Op, OpKind, Region};
use efe_parser::{Dtype, ElemType};

use crate::value::{Value, int_range};

thread_local! {
    static ON: Cell<bool> = const { Cell::new(false) };
    static HITS: RefCell<HashMap<String, u64>> = RefCell::new(HashMap::new());
}

pub fn start() {
    ON.with(|o| o.set(true));
    HITS.with(|h| h.borrow_mut().clear());
}

pub fn take() -> HashMap<String, u64> {
    ON.with(|o| o.set(false));
    HITS.with(|h| std::mem::take(&mut *h.borrow_mut()))
}

pub(crate) fn on() -> bool {
    ON.with(Cell::get)
}

pub(crate) fn hit(key: String) {
    HITS.with(|h| *h.borrow_mut().entry(key).or_insert(0) += 1);
}

pub fn ty(t: &Ty) -> String {
    match t {
        Ty::Tensor(t) => match t.dtype {
            Dt::Known(e) => e.as_str().to_owned(),
            Dt::Weak(WeakKind::Int) => "{integer}".to_owned(),
            Dt::Weak(WeakKind::Float) => "{float}".to_owned(),
            _ => "?".to_owned(),
        },
        Ty::Unit => "()".to_owned(),
        Ty::Str => "str".to_owned(),
        Ty::Never => "never".to_owned(),
        _ => "other".to_owned(),
    }
}

/// The form of an op, by its types in the IR: `add i8`, `convert i4>u16`.
pub(crate) fn form(f: &Function, op: &Op) -> Vec<String> {
    let of = |v: efe_ir::ValueId| ty(&f.values[v.0 as usize]);
    let name = op.kind.name();
    let res = ty(&op.ty);
    match &op.kind {
        OpKind::Const(_) | OpKind::GlobalGet(_) | OpKind::If { .. } => vec![format!("{name} {res}")],
        OpKind::Convert(a) | OpKind::Adapt(a) => vec![format!("{name} {}>{res}", of(*a))],
        OpKind::Unary(_, a) => vec![format!("{name} {}", of(*a))],
        OpKind::Binary(_, a, b) => {
            let (a, b) = (of(*a), of(*b));
            if a == b { vec![format!("{name} {a}")] } else { vec![format!("{name} {a}|{b}")] }
        }
        OpKind::Builtin { func: Builtin::FromBits, args, .. } => {
            vec![format!("{name} {}>{res}", of(args[0]))]
        }
        OpKind::Builtin { args, .. } if !args.is_empty() => vec![format!("{name} {}", of(args[0]))],
        OpKind::Print(args) => args
            .iter()
            .map(|(_, a)| match &f.values[a.0 as usize] {
                Ty::Range => "print range".to_owned(),
                _ => format!("print {}", of(*a)),
            })
            .collect(),
        OpKind::Range { start, end } => {
            let s = start.map_or("-".to_owned(), of);
            let e = end.map_or("-".to_owned(), of);
            vec![format!("range {s}..{e}")]
        }
        OpKind::For { var, .. } => vec![format!("for {}", of(*var))],
        OpKind::Match { value, arms } => {
            let mut out = Vec::new();
            for a in arms {
                for p in &a.patterns {
                    let k = match p {
                        ArmPattern::Int(_) => "n",
                        ArmPattern::Range { start: Some(_), end: Some(_) } => "a..b",
                        ArmPattern::Range { start: Some(_), .. } => "a..",
                        ArmPattern::Range { end: Some(_), .. } => "..b",
                        ArmPattern::Bool(_) => "bool",
                        ArmPattern::Wild => "_",
                        _ => "other",
                    };
                    let key = format!("match {} {k}", of(*value));
                    if !out.contains(&key) {
                        out.push(key);
                    }
                }
            }
            out.push(format!("match gives {res}"));
            out
        }
        _ => vec![name.to_owned()],
    }
}

/// Every form that stands in the module, whether it runs or not.
pub fn forms(m: &Module) -> Vec<String> {
    fn walk(f: &Function, r: &Region, out: &mut Vec<String>) {
        for op in &r.ops {
            out.extend(form(f, op));
            for r in op.kind.regions() {
                walk(f, r, out);
            }
        }
    }
    let mut out = Vec::new();
    for f in &m.functions {
        walk(f, &f.body, &mut out);
    }
    out
}

/// What the probe needs of a number.
#[derive(Clone, Copy)]
pub(crate) enum Num {
    Int(Option<Dtype>, i128),
    Float(Option<Dtype>, f64),
    Bool(bool),
}

pub(crate) fn num(v: Option<&Value>) -> Option<Num> {
    let Some(Value::Tensor(t)) = v else { return None };
    if let Some(b) = t.as_bool() {
        return Some(Num::Bool(b));
    }
    let ElemType::Num(d) = t.dtype() else { return None };
    let d = (!t.weak).then_some(d);
    if let Some(n) = t.as_int() {
        return Some(Num::Int(d, n));
    }
    t.as_f64().map(|x| Num::Float(d, x))
}

fn name(d: Option<Dtype>, weak: &str) -> String {
    d.map_or(weak.to_owned(), |d| d.as_str().to_owned())
}

fn range(d: Option<Dtype>) -> (i128, i128) {
    d.map_or((i64::MIN.into(), u64::MAX.into()), int_range)
}

const BIG: i128 = 1 << 63;

/// How large a whole number is.
fn size(d: Option<Dtype>, n: i128) -> &'static str {
    let (lo, hi) = range(d);
    if n == 0 {
        "0"
    } else if n == lo {
        "least"
    } else if n == hi {
        "largest"
    } else if n >= BIG {
        ">=2^63"
    } else if n < 0 {
        if n < -(1 << 31) { "<-2^31" } else { "neg" }
    } else if n >= 1 << 32 {
        ">=2^32"
    } else if n > 200 {
        ">200"
    } else {
        "small"
    }
}

fn class(d: Option<Dtype>, x: f64) -> &'static str {
    let least = if d == Some(Dtype::F32) { f64::from(f32::MIN_POSITIVE) } else { f64::MIN_POSITIVE };
    if x.is_nan() {
        "nan"
    } else if x.is_infinite() {
        if x > 0.0 { "inf" } else { "-inf" }
    } else if x == 0.0 {
        if x.is_sign_negative() { "-0" } else { "0" }
    } else if x.abs() < least {
        "subnormal"
    } else {
        "normal"
    }
}

/// The classes of the values of one op. `out` is `None` if it failed.
pub(crate) fn values(op: &Op, ins: &[Option<Num>], out: Option<Num>) {
    let n = op.kind.name();
    let get = |k: usize| ins.get(k).copied().flatten();
    let out_is = |what: &str| hit(format!("v {what}"));
    match (get(0), get(1)) {
        (Some(Num::Int(d, a)), Some(Num::Int(e, b))) if matches!(op.kind, OpKind::Binary(..) | OpKind::Builtin { .. }) => {
            let t = name(d.or(e), "{integer}");
            let t2 = d.or(e);
            let ok = if out.is_some() { "" } else { " fails" };
            out_is(&format!("{n} {t} right={}{ok}", size(t2, b)));
            out_is(&format!("{n} {t} left={}{ok}", size(t2, a)));
            if (a >= BIG) != (b >= BIG) {
                out_is(&format!("{n} {t} across 2^63{ok}"));
            }
            if a == b {
                out_is(&format!("{n} {t} equal{ok}"));
            }
            if a < 0 && b < 0 {
                out_is(&format!("{n} {t} both neg{ok}"));
            }
            if (a < 0) != (b < 0) {
                out_is(&format!("{n} {t} signs differ{ok}"));
            }
            if b != 0 && a % b != 0 {
                out_is(&format!("{n} {t} inexact{ok}"));
            }
        }
        (Some(Num::Float(d, a)), Some(Num::Float(e, b))) => {
            let t = name(d.or(e), "{float}");
            out_is(&format!("{n} {t} {}|{}", class(d, a), class(e, b)));
            if a == b {
                out_is(&format!("{n} {t} equal"));
            }
        }
        (Some(Num::Int(d, a)), None) => {
            let t = name(d, "{integer}");
            let ok = if out.is_some() { "" } else { " fails" };
            let to = if matches!(op.kind, OpKind::Convert(_) | OpKind::Adapt(_)) {
                format!(">{}", ty(&op.ty))
            } else {
                String::new()
            };
            out_is(&format!("{n} {t}{to} in={}{ok}", size(d, a)));
            if let Some(Num::Float(Some(Dtype::F32), x)) = out {
                #[allow(clippy::cast_precision_loss, clippy::cast_possible_truncation)]
                if f64::from((a as f64) as f32) != x {
                    out_is(&format!("{n} {t}{to} double rounding shows"));
                }
            }
        }
        (Some(Num::Float(d, a)), None) => {
            let t = name(d, "{float}");
            let ok = if out.is_some() { "" } else { " fails" };
            let to = if matches!(op.kind, OpKind::Convert(_) | OpKind::Adapt(_)) {
                format!(">{}", ty(&op.ty))
            } else {
                String::new()
            };
            out_is(&format!("{n} {t}{to} in={}{ok}", class(d, a)));
            if a.abs() >= 2_251_799_813_685_248.0 && a.abs() < 4_503_599_627_370_496.0 {
                out_is(&format!("{n} {t}{to} in 2^51..2^52{ok}"));
            }
            if matches!(op.kind, OpKind::Print(_)) {
                let x = a.abs();
                if (1e15..1e17).contains(&x) || (1e-5..1e-3).contains(&x) {
                    out_is(&format!("print {t} near a limit of the exponent"));
                }
            }
        }
        _ => {}
    }
    match out {
        Some(Num::Int(d, r)) if !matches!(op.kind, OpKind::Const(_) | OpKind::GlobalGet(_) | OpKind::LocalGet(_)) => {
            out_is(&format!("{n} {} gives={}", name(d, "{integer}"), size(d, r)));
        }
        Some(Num::Float(d, r)) if !matches!(op.kind, OpKind::Const(_) | OpKind::GlobalGet(_) | OpKind::LocalGet(_)) => {
            out_is(&format!("{n} {} gives={}", name(d, "{float}"), class(d, r)));
        }
        Some(Num::Bool(b)) if matches!(op.kind, OpKind::Binary(..)) => out_is(&format!("{n} gives {b}")),
        _ => {}
    }
}
