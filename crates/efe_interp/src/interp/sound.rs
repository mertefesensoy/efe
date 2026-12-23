//! The soundness mode, for tests (decision 266): every value against the type
//! the IR prints for it.
//!
//! A backend reads types from the text and has to rely on them, so the rule
//! is that a value always fits its printed type, except where the
//! specification lists an exception. [`crate::run_sound`] runs a program as
//! [`crate::run_with_args`] does and compares, as each is written, every op's
//! result, every slot, every block argument (a loop variable, a match arm's
//! bindings), every parameter and every returned value. What doesn't fit is
//! recorded, once per place, and the program goes on as it would have, so one
//! run gives the whole list.
//!
//! Only what the value itself says is compared: a tensor's element type and
//! shape, a struct's or layer's declaration and members, and the type a list,
//! map or generic enum carries. Items are never walked, so a comparison costs
//! the same at any length. A carried type can leave open what the printed one
//! says, which is reported apart, as [`Misfit::Open`] and [`Misfit::Empty`].

use std::collections::{HashMap, HashSet};
use std::fmt;

use super::*;
use efe_check::ty::{TensorTy, WeakKind};

use crate::carried::{RtDt, RtKind, RtTy};

/// How a value fails to fit its printed type.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Misfit {
    /// Another kind of value, or another declaration.
    Kind,
    /// Another element type.
    ElementType,
    /// A number whose type isn't settled (`{integer}`, `{float}`) where a
    /// number type is printed, or a settled one where a weak type is.
    Weak,
    /// Another rank.
    Rank,
    /// Another size.
    Size,
    /// Two values of one type variable have different types.
    Variable,
    /// A container, or a struct whose size only a container in it knows,
    /// carries an unknown size where the printed type names one. An item is
    /// compared when it is read (decision 272).
    Open,
    /// A container carries nothing for a part of the printed type, because it
    /// holds no value there: an empty list, `Option.None`. Nothing can be
    /// wrong, but the carried type doesn't have the printed one either.
    Empty,
}

impl Misfit {
    /// True for the exceptions the specification lists, under "Items": a
    /// container may hold nothing, and may leave a size open. A tensor or a
    /// value read from a container has no exception.
    #[must_use]
    pub const fn is_excepted(self) -> bool {
        matches!(self, Self::Open | Self::Empty)
    }
}

/// The places a run compared, each with its function.
pub type Places = HashSet<(FuncId, Place)>;

/// Where a value was when it was compared.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Place {
    /// An op's result, a parameter or a block argument.
    Value(ValueId),
    /// A slot, by its number.
    Slot(u32),
    /// The value the function returned.
    Return,
}

/// A value that doesn't fit its printed type.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Mismatch {
    /// How.
    pub misfit: Misfit,
    /// The function whose text prints the type.
    pub function: String,
    /// What was compared: `if`, `local.set $n`, `for's variable`, ...
    pub place: String,
    /// The printed type.
    pub printed: String,
    /// What the value has.
    pub got: String,
    /// The op's source.
    pub span: Span,
}

impl fmt::Display for Mismatch {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "{:?}: `{}` in `{}` prints `{}`, but holds `{}` ({}..{})",
            self.misfit,
            self.place,
            self.function,
            self.printed,
            self.got,
            self.span.start,
            self.span.end
        )
    }
}

/// What a run recorded.
#[derive(Default)]
pub(crate) struct Sound {
    pub(crate) found: Vec<Mismatch>,
    seen: HashSet<(FuncId, Place, Misfit)>,
    /// The places compared at least once, to tell what a run reached.
    pub(crate) compared: Places,
}

/// What the type variables of one call hold: the first value of each.
pub(super) type Held = HashMap<DefId, Rc<RtTy>>;

impl<'m> Interp<'m, '_> {
    /// Compares value `id` of `f`, just written, with its printed type.
    #[inline(never)]
    pub(super) fn sound_value(
        &mut self,
        f: &'m Function,
        fr: &mut Frame,
        id: ValueId,
        what: &str,
        at: Span,
    ) {
        let (Some(ty), Some(v)) = (
            f.values.get(id.0 as usize),
            fr.values.get(id.0 as usize).and_then(Option::as_ref),
        ) else {
            return;
        };
        let bad = self.misfit(v, ty, &fr.env, fr.held.get_or_insert_default());
        self.record_misfit(fr.func, Place::Value(id), what, ty, bad, at);
    }

    /// Compares what slot `s` of `f` now holds with the slot's type.
    #[inline(never)]
    pub(super) fn sound_slot(&mut self, f: &'m Function, fr: &mut Frame, s: u32, at: Span) {
        let (Some(slot), Some(v)) = (
            f.slots.get(s as usize),
            fr.slots.get(s as usize).and_then(Option::as_ref),
        ) else {
            return;
        };
        let bad = self.misfit(v, &slot.ty, &fr.env, fr.held.get_or_insert_default());
        let what = format!("local.set ${}", slot.name);
        self.record_misfit(fr.func, Place::Slot(s), &what, &slot.ty, bad, at);
    }

    /// Compares a value `f` returns with its declared return type.
    #[inline(never)]
    pub(super) fn sound_return(&mut self, f: &'m Function, fr: &mut Frame, v: &Value, at: Span) {
        let bad = self.misfit(v, &f.ret, &fr.env, fr.held.get_or_insert_default());
        self.record_misfit(fr.func, Place::Return, "return", &f.ret, bad, at);
    }

    /// Compares what op `op` of `f` just wrote.
    #[inline(never)]
    pub(super) fn sound_op(&mut self, f: &'m Function, fr: &mut Frame, op: &'m Op) {
        if let OpKind::LocalSet(s, _) = &op.kind {
            self.sound_slot(f, fr, s.0, op.span);
        }
        self.sound_value(f, fr, op.result, op.kind.name(), op.span);
    }

    fn record_misfit(
        &mut self,
        func: FuncId,
        place: Place,
        what: &str,
        ty: &Ty,
        bad: Option<(Misfit, String)>,
        at: Span,
    ) {
        let m = self.m;
        let Some(sound) = &mut self.sound else {
            return;
        };
        sound.compared.insert((func, place));
        let Some((misfit, got)) = bad else {
            return;
        };
        if !sound.seen.insert((func, place, misfit)) {
            return;
        }
        let mut printed = String::new();
        write_ty(&mut printed, ty, &ModuleNames(m));
        sound.found.push(Mismatch {
            misfit,
            function: m.function(func).name.clone(),
            place: what.to_owned(),
            printed,
            got,
            span: at,
        });
    }

    /// How `v` fails to fit `ty`, if it does: what is certainly wrong before
    /// what is only open.
    fn misfit(&self, v: &Value, ty: &Ty, env: &Env, held: &mut Held) -> Option<(Misfit, String)> {
        // A part that moved out leaves nothing to compare.
        if matches!(v, Value::Moved) {
            return None;
        }
        let got = self.types.of_value(v);
        let mut found = Vec::new();
        self.compare(ty, &got, env, held, &mut found);
        self.compare_members(v, ty, env, held, &mut found);
        let worst = found.into_iter().min()?;
        Some((worst, self.types.show(&got)))
    }

    /// Compares the type `got` a value has or carries with `want`.
    fn compare(
        &self,
        want: &Ty,
        got: &Rc<RtTy>,
        env: &Env,
        held: &mut Held,
        found: &mut Vec<Misfit>,
    ) {
        match (want, &got.kind) {
            (Ty::Unknown, _) => {}
            // No value has one of these types.
            (Ty::Never | Ty::Error | Ty::Hole(_), _) => found.push(Misfit::Kind),
            (Ty::Param(p), _) => match held.get(p) {
                None => {
                    held.insert(*p, Rc::clone(got));
                }
                Some(old) => match self.types.join(old, got) {
                    Ok(joined) => {
                        held.insert(*p, joined);
                    }
                    Err(_) => found.push(Misfit::Variable),
                },
            },
            (_, RtKind::Unknown) => found.push(Misfit::Empty),
            (Ty::Tensor(t), RtKind::Tensor { dt, dims }) => {
                self.compare_tensor(t, *dt, dims.as_deref(), env, found);
            }
            (Ty::Str, RtKind::Str) | (Ty::Unit, RtKind::Unit) | (Ty::Range, RtKind::Range) => {}
            (Ty::Layer { def, .. }, RtKind::Layer(d)) if d == def => {}
            (Ty::Struct { def, dims, args }, RtKind::Struct(d, have, sizes)) if d == def => {
                for (d, n) in dims.iter().zip(sizes.iter()) {
                    self.compare_size(d, *n, env, found);
                }
                for (a, g) in args.iter().zip(have.iter()) {
                    self.compare(a, g, env, held, found);
                }
            }
            (Ty::Enum { def, args }, RtKind::Enum(d, have)) if d == def => {
                for (a, g) in args.iter().zip(have.iter()) {
                    self.compare(a, g, env, held, found);
                }
            }
            (Ty::List { args }, RtKind::List(elem)) => {
                if let Some(a) = args.first() {
                    self.compare(a, elem, env, held, found);
                }
            }
            (Ty::Map { args }, RtKind::Map(k, v)) => {
                for (a, g) in args.iter().zip([k, v]) {
                    self.compare(a, g, env, held, found);
                }
            }
            _ => found.push(Misfit::Kind),
        }
    }

    fn compare_tensor(
        &self,
        want: &TensorTy,
        dt: RtDt,
        dims: Option<&[Option<usize>]>,
        env: &Env,
        found: &mut Vec<Misfit>,
    ) {
        let known = match want.dtype {
            Dt::Known(e) => Some(e),
            Dt::Param(d) => env.dtypes.get(&d).copied(),
            Dt::Weak(kind) => {
                let same = match kind {
                    WeakKind::Int => dt == RtDt::WeakInt,
                    WeakKind::Float => dt == RtDt::WeakFloat,
                };
                if !same {
                    found.push(Misfit::Weak);
                }
                None
            }
            Dt::Var(_) | Dt::Unknown => None,
        };
        match (known, dt) {
            (Some(e), RtDt::Known(g)) if e != g => found.push(Misfit::ElementType),
            (Some(e), RtDt::WeakInt) => found.push(if is_float_type(e) {
                Misfit::ElementType
            } else {
                Misfit::Weak
            }),
            (Some(e), RtDt::WeakFloat) => found.push(if is_float_type(e) {
                Misfit::Weak
            } else {
                Misfit::ElementType
            }),
            _ => {}
        }
        let shape = &want.shape;
        let (p, s) = (shape.prefix.len(), shape.suffix.len());
        let Some(dims) = dims else {
            if shape.rest.is_none() || p + s > 0 {
                found.push(Misfit::Open);
            }
            return;
        };
        if match shape.rest {
            None => dims.len() != p,
            Some(_) => dims.len() < p + s,
        } {
            found.push(Misfit::Rank);
            return;
        }
        let tail = &dims[dims.len() - s..];
        let pairs = shape.prefix.iter().zip(dims);
        for (d, n) in pairs.chain(shape.suffix.iter().zip(tail)) {
            self.compare_size(d, *n, env, found);
        }
        if let Some(Rest::Param(r)) = shape.rest {
            if let Some(bound) = env.rests.get(&r) {
                let middle = &dims[p..dims.len() - s];
                if bound.len() != middle.len() {
                    found.push(Misfit::Rank);
                } else {
                    for (b, n) in bound.iter().zip(middle) {
                        match n {
                            Some(n) if n != b => found.push(Misfit::Size),
                            Some(_) => {}
                            None => found.push(Misfit::Open),
                        }
                    }
                }
            }
        }
    }

    /// A size nothing has bound says nothing yet, and fits.
    fn compare_size(&self, want: &Dim, got: Option<usize>, env: &Env, found: &mut Vec<Misfit>) {
        let Dim::Known(p) = want else {
            return;
        };
        let Some(n) = self.eval(p, env) else {
            return;
        };
        match got {
            Some(g) if to_i64(g) != n => found.push(Misfit::Size),
            Some(_) => {}
            None => found.push(Misfit::Open),
        }
    }

    /// What the value itself shows beyond the type it carries: the sizes of a
    /// struct, read from its fields, and the members of a layer seen from its
    /// own methods. Depth is the declaration's, not the data's.
    fn compare_members(
        &self,
        v: &Value,
        ty: &Ty,
        env: &Env,
        held: &mut Held,
        found: &mut Vec<Misfit>,
    ) {
        match (ty, v) {
            (Ty::Struct { def, dims, args }, Value::Struct(a)) if a.def == *def => {
                // A struct whose field moved out for a write is compared
                // when the field is back.
                if a.fields.iter().any(|x| matches!(x, Value::Moved)) {
                    return;
                }
                let mut sizes = env.clone();
                if self.struct_sizes(a, dims, args, &mut sizes).is_err() {
                    found.push(Misfit::Size);
                }
            }
            (Ty::Layer { def, own: true }, Value::Layer(a)) if a.def == *def => {
                let Some(layout) = self.m.layer_of(*def) else {
                    return;
                };
                for (member, val) in layout.members.iter().zip(a.fields.iter()) {
                    if !matches!(val, Value::Moved) {
                        let got = self.types.of_value(val);
                        self.compare(&member.ty, &got, env, held, found);
                    }
                }
            }
            _ => {}
        }
    }
}

fn is_float_type(e: ElemType) -> bool {
    matches!(e, ElemType::Num(d) if is_float(d))
}
