//! Operations on a value whose type isn't settled yet (decision 347).
//!
//! `[]`, `[:]` and `Option.None` leave a type open: a hole, which a later line may
//! fill (decision 171). Most places take such a value as it is, or fill its type. An
//! operation that has to know the type can do neither, so the program is wrong there
//! even if a later line fills the hole.
//!
//! Such a use is noted where it is met, and reported once the whole program is
//! checked. By then the type that a later line settled is known, and the hint can
//! write it out. If nothing ever settled it, the error at the `[]` says so, and the
//! use adds nothing.

use efe_parser::{Ident, Span};

use crate::checker::Checker;
use crate::error::CheckErrorKind;
use crate::ty::Ty;

/// An operation that met an open type.
pub(crate) struct Use {
    /// The hole that was open there.
    hole: u32,
    /// What needs the type, as the message names it: `` `+` ``, "an index".
    what: String,
    /// The value whose type is open.
    of: Span,
    /// Where the error is reported.
    at: Span,
    /// The type on an operator's other side: the best guess for the hint if the
    /// error itself kept the type from being settled.
    other: Option<Ty>,
}

/// A `let` without an annotation whose value left a type open.
pub(crate) struct Opened {
    /// `mut l` or `l`.
    name: String,
    ty: Ty,
    value: Span,
}

impl<'a> Checker<'a, '_> {
    /// True if `ty` is still open. Then the use is noted, to be reported by
    /// [`Checker::report_unsettled`], and the operation has the error type.
    ///
    /// `what` needs the type, `of` is the value, `at` is where to report it, and
    /// `other` is the type on an operator's other side.
    #[inline(never)]
    pub(crate) fn unsettled(
        &mut self,
        ty: &Ty,
        what: &str,
        of: Span,
        at: Span,
        other: Option<&Ty>,
    ) -> bool {
        let Ty::Hole(_) = ty else {
            return false;
        };
        let Ty::Hole(hole) = self.resolve_holes(ty.clone()) else {
            return false;
        };
        if self.left.is_some() {
            // Something before it in the same expression has left the function, as in
            // `f({ return; }, x + 1)`.
            self.dead.push(at);
        }
        self.unsettled.push(Use {
            hole,
            what: what.to_owned(),
            of,
            at,
            other: other.cloned(),
        });
        true
    }

    /// Notes a `let` whose value has an open type, for the hint.
    pub(crate) fn note_opened(&mut self, name: Ident<'a>, mutable: bool, ty: &Ty, value: Span) {
        if self.holes.is_empty() || !self.has_open_hole(ty) {
            return;
        }
        self.opened.push(Opened {
            name: format!("{}{}", if mutable { "mut " } else { "" }, name.name),
            ty: ty.clone(),
            value,
        });
    }

    /// Reports the patterns noted in [`Checker::misfits`] that do run, and the uses
    /// noted, except:
    ///
    /// - those whose type nothing settled: that has an error of its own
    ///   (`report_open_holes`, which runs next);
    /// - those in code that never runs, unless one gave its error type to a value
    ///   that does exist.
    #[inline(never)]
    pub(crate) fn report_unsettled(&mut self) {
        for (at, message) in std::mem::take(&mut self.misfits) {
            if !self.never_runs(at) {
                self.error(CheckErrorKind::Mismatch, at, message, None, None);
            }
        }
        if self.unsettled.is_empty() {
            return;
        }
        let spoiled = self.errors.is_empty() && self.spoils_live_value();
        let mut done: Vec<Span> = Vec::new();
        for u in std::mem::take(&mut self.unsettled) {
            let hole = Ty::Hole(u.hole);
            if matches!(self.resolve_holes(hole), Ty::Hole(_))
                || done.contains(&u.at)
                || (self.never_runs(u.at) && !spoiled)
            {
                continue;
            }
            done.push(u.at);
            let text = self.text(u.of).trim_end_matches(['.', ' ', '\n']).trim();
            let value = if text.len() <= 40 && !text.contains('\n') {
                format!("`{text}`")
            } else {
                "this value".to_owned()
            };
            let hint = self.settling_hint(&u);
            self.error(
                CheckErrorKind::CannotInfer,
                u.at,
                format!(
                    "{} needs the type of {value}, and nothing before it settles that type",
                    u.what
                ),
                None,
                Some(hint),
            );
        }
    }

    /// True if `at` is in code that a `return` before it keeps from running.
    pub(crate) fn never_runs(&self, at: Span) -> bool {
        self.dead
            .iter()
            .any(|d| d.start <= at.start && at.end <= d.end)
    }

    /// True if the error type fills a hole that code which runs opened, as
    /// `return; w = w + 1;` does to a `w` made before the `return`.
    fn spoils_live_value(&self) -> bool {
        (0..self.holes.len()).any(|h| {
            let id = u32::try_from(h).unwrap_or(u32::MAX);
            !self.never_runs(self.hole_origins[h].0)
                && holds_error(&self.resolve_holes(Ty::Hole(id)))
        })
    }

    /// The line that settles the type of `u` where the value is made.
    fn settling_hint(&mut self, u: &Use) -> String {
        // The first `let` whose type holds the hole: the variable itself, not one
        // that was read from it.
        let from = self
            .opened
            .iter()
            .position(|o| self.mentions(&o.ty, u.hole));
        let Some(i) = from else {
            let example = self.hole_origins[u.hole as usize].2.clone();
            return format!("annotate the value, as in `let x: {example} = …`");
        };
        let (name, value) = (self.opened[i].name.clone(), self.opened[i].value);
        let ty = self.opened[i].ty.clone();
        let ty = self.zonk(&ty, true);
        // What the error itself, or a value of unknown type, left open.
        let other = u.other.as_ref().map(|t| self.zonk(t, true));
        let guess = match other {
            Some(t) if !t.is_gradual() && !self.has_open_hole(&t) && t != Ty::Never => t,
            _ => Ty::scalar(crate::ty::Dt::Known(crate::ty::i64_ty())),
        };
        let ty = crate::generics::without_values(&filled(&ty, &guess));
        let text = self.text(value);
        let text = if text.len() <= 40 && !text.contains('\n') {
            text
        } else {
            "…"
        };
        let shown = self.show(&ty);
        format!("write the type where the value is made: `let {name}: {shown} = {text}`")
    }

    /// True if `ty` holds the hole `h`, itself or in what fills its own holes.
    fn mentions(&self, ty: &Ty, h: u32) -> bool {
        let mut work = vec![ty.clone()];
        while let Some(t) = work.pop() {
            match t {
                Ty::Hole(x) if x == h => return true,
                Ty::Hole(x) => work.extend(self.holes.get(x as usize).cloned().flatten()),
                Ty::Enum { args, .. }
                | Ty::Struct { args, .. }
                | Ty::List { args }
                | Ty::Map { args } => work.extend(args),
                _ => {}
            }
        }
        false
    }
}

/// True if the error type is in `ty`.
fn holds_error(ty: &Ty) -> bool {
    let mut work = vec![ty];
    while let Some(t) = work.pop() {
        match t {
            Ty::Error => return true,
            Ty::Enum { args, .. }
            | Ty::Struct { args, .. }
            | Ty::List { args }
            | Ty::Map { args } => work.extend(args),
            _ => {}
        }
    }
    false
}

/// `ty` with `guess` for each type argument that isn't known.
fn filled(ty: &Ty, guess: &Ty) -> Ty {
    match ty {
        Ty::Unknown | Ty::Error | Ty::Hole(_) => guess.clone(),
        other => other.map_type_args(|a| filled(a, guess)),
    }
}
