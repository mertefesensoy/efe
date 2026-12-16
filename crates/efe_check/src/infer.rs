//! Element-type inference.
//!
//! An unsuffixed literal's element type, a dimension read as a value, and a
//! callee's dtype variable at one call are inference variables ([`Dt::Var`]).
//! Unification solves them; whatever is still open when a `let` binds it, or
//! when checking ends, takes its default.
//!
//! # Kinds
//!
//! Each variable has a [`Kind`], what it may still become:
//!
//! | Kind | May become | Default |
//! |------|------------|---------|
//! | [`Kind::Int`] (an integer literal, a size) | any number type | `i64` |
//! | [`Kind::Float`] (a float literal) | a float type | `f32` |
//! | [`Kind::Any`] (a callee's dtype variable) | any element type | unknown |
//!
//! Joining two variables keeps the stricter kind: `Int` with `Float` is
//! `Float`, and `Any` with anything is the other. That is how `2 * 0.5` becomes
//! a float, and how `x * 2` takes `x`'s dtype.
//!
//! The variables form a union-find forest; `find` compresses paths with a loop,
//! not recursion.

use crate::ty::{Dt, f32_ty, i64_ty, is_float, is_int};
use efe_parser::ElemType;

/// What an open variable may still become.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// Any number type: an integer literal, or a size.
    Int,
    /// A float type: a float literal.
    Float,
    /// Any element type: a callee's dtype variable.
    Any,
}

#[derive(Debug, Clone, Copy)]
struct Var {
    parent: u32,
    kind: Kind,
    bound: Option<Dt>,
}

/// The inference variables of one check.
#[derive(Debug, Default)]
pub struct Infer {
    vars: Vec<Var>,
}

/// Two element types that can't be the same.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Clash;

impl Infer {
    /// A new open variable.
    pub fn fresh(&mut self, kind: Kind) -> Dt {
        let n = u32::try_from(self.vars.len()).unwrap_or(u32::MAX);
        self.vars.push(Var {
            parent: n,
            kind,
            bound: None,
        });
        Dt::Var(n)
    }

    fn find(&mut self, v: u32) -> u32 {
        let mut root = v;
        while let Some(var) = self.vars.get(root as usize) {
            if var.parent == root {
                break;
            }
            root = var.parent;
        }
        let mut cur = v;
        while cur != root {
            let Some(var) = self.vars.get_mut(cur as usize) else {
                break;
            };
            let next = var.parent;
            var.parent = root;
            cur = next;
        }
        root
    }

    /// `dt` with solved variables replaced, and an open one as its root.
    pub fn resolve(&mut self, dt: Dt) -> Dt {
        match dt {
            Dt::Var(v) => {
                let root = self.find(v);
                match self.vars.get(root as usize).and_then(|var| var.bound) {
                    Some(bound) => bound,
                    None => Dt::Var(root),
                }
            }
            other => other,
        }
    }

    /// The kind of an open variable.
    pub fn kind(&mut self, dt: Dt) -> Option<Kind> {
        match self.resolve(dt) {
            Dt::Var(v) => self.vars.get(v as usize).map(|var| var.kind),
            _ => None,
        }
    }

    /// Makes `a` and `b` the same element type, and returns it.
    ///
    /// Unknown agrees with anything and binds nothing. A known type agrees with
    /// itself, and with a variable whose kind allows it. A dtype variable of
    /// the function (`E`) agrees with itself, and with any variable: a literal
    /// adapts to it.
    ///
    /// # Errors
    ///
    /// [`Clash`] if they can't be the same; nothing is bound then.
    pub fn unify(&mut self, a: Dt, b: Dt) -> Result<Dt, Clash> {
        let (a, b) = (self.resolve(a), self.resolve(b));
        match (a, b) {
            _ if a == b => Ok(a),
            (Dt::Unknown, other) | (other, Dt::Unknown) => Ok(other),
            (Dt::Var(x), Dt::Var(y)) => {
                let kind = meet(self.vars[x as usize].kind, self.vars[y as usize].kind);
                self.vars[y as usize].parent = x;
                self.vars[x as usize].kind = kind;
                Ok(Dt::Var(x))
            }
            (Dt::Var(x), fixed) | (fixed, Dt::Var(x)) => {
                let allowed = match fixed {
                    Dt::Known(e) => admits(self.vars[x as usize].kind, e),
                    Dt::Param(_) => true,
                    Dt::Var(_) | Dt::Unknown => false,
                };
                if allowed {
                    self.vars[x as usize].bound = Some(fixed);
                    Ok(fixed)
                } else {
                    Err(Clash)
                }
            }
            _ => Err(Clash),
        }
    }

    /// Gives an open variable its default (`i64`, `f32`, or unknown for a
    /// callee's dtype variable), and returns the resolved element type.
    pub fn default_dt(&mut self, dt: Dt) -> Dt {
        match self.resolve(dt) {
            Dt::Var(v) => {
                let fixed = match self.vars[v as usize].kind {
                    Kind::Int => Dt::Known(i64_ty()),
                    Kind::Float => Dt::Known(f32_ty()),
                    Kind::Any => Dt::Unknown,
                };
                self.vars[v as usize].bound = Some(fixed);
                fixed
            }
            other => other,
        }
    }
}

/// The stricter of two kinds.
fn meet(a: Kind, b: Kind) -> Kind {
    match (a, b) {
        (Kind::Float, _) | (_, Kind::Float) => Kind::Float,
        (Kind::Int, _) | (_, Kind::Int) => Kind::Int,
        (Kind::Any, Kind::Any) => Kind::Any,
    }
}

/// True if a variable of `kind` may become `e`.
fn admits(kind: Kind, e: ElemType) -> bool {
    match kind {
        Kind::Int => is_int(e) || is_float(e),
        Kind::Float => is_float(e),
        Kind::Any => true,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn known(name: &str) -> Dt {
        Dt::Known(ElemType::from_name(name).unwrap())
    }

    #[test]
    fn literals_adapt_and_default() {
        let mut inf = Infer::default();
        let two = inf.fresh(Kind::Int);
        assert_eq!(inf.unify(two, known("bf16")), Ok(known("bf16")));
        assert_eq!(inf.resolve(two), known("bf16"));
        let half = inf.fresh(Kind::Float);
        assert_eq!(inf.unify(half, known("i64")), Err(Clash));
        assert_eq!(inf.default_dt(half), known("f32"));
        let n = inf.fresh(Kind::Int);
        assert_eq!(inf.default_dt(n), known("i64"));
        assert_eq!(inf.unify(known("f32"), known("bf16")), Err(Clash));
        assert_eq!(inf.unify(Dt::Unknown, known("bf16")), Ok(known("bf16")));
    }

    #[test]
    fn joining_keeps_the_stricter_kind() {
        let mut inf = Infer::default();
        let two = inf.fresh(Kind::Int);
        let half = inf.fresh(Kind::Float);
        inf.unify(two, half).unwrap();
        assert_eq!(inf.kind(two), Some(Kind::Float));
        assert_eq!(inf.unify(two, known("i32")), Err(Clash));
        assert_eq!(inf.default_dt(two), known("f32"));
        let any = inf.fresh(Kind::Any);
        assert_eq!(inf.unify(any, known("bool")), Ok(known("bool")));
        let int = inf.fresh(Kind::Int);
        assert_eq!(inf.unify(int, known("bool")), Err(Clash));
    }

    #[test]
    fn long_chains_resolve_without_recursion() {
        let mut inf = Infer::default();
        let first = inf.fresh(Kind::Int);
        let mut prev = first;
        for _ in 0..100_000 {
            let next = inf.fresh(Kind::Int);
            inf.unify(next, prev).unwrap();
            prev = next;
        }
        inf.unify(prev, known("i32")).unwrap();
        assert_eq!(inf.resolve(first), known("i32"));
    }
}
