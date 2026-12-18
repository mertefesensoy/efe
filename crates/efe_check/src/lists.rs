//! Lists (Stage G3b, decisions 160, 162, 165, 168, 183, 184).
//!
//! - `[…]` is a list by its items or its context (decision 160). Items that
//!   are text, enums, structs, lists or type variables make a list; numbers
//!   and tensors make a tensor, as before, unless the literal stands where a
//!   list is expected. That context reaches only a literal in a typed
//!   position: an annotation, an argument, a field, a return value, or a
//!   `for` header, looking through parentheses, blocks, `if` and `match` to
//!   the values they give, never through an operator. Each typed position
//!   registers its expected type on the literal's span before the literal is
//!   typed (`expect_list`).
//! - `[]` is always a list; its element type is a hole (decision 171), so
//!   the other branch of an `if` fixes it as well as a typed position does,
//!   and nothing fixing it is an error.

use efe_parser::{Expr, ExprKind, Span};

use crate::checker::Checker;
use crate::error::CheckErrorKind;
use crate::ty::Ty;

impl<'a> Checker<'a, '_> {
    /// Registers `expected`, if it is a list, on every `[…]` literal that
    /// gives `e`'s value: `e` itself, the inside of parentheses, a block's
    /// tail, each branch of an `if` and each arm of a `match`. An item that
    /// is itself a literal takes the element type, if that is a list.
    pub(crate) fn expect_list(&mut self, e: &Expr<'a>, expected: &Ty) {
        let mut work: Vec<(&Expr<'a>, Ty)> = vec![(e, expected.clone())];
        while let Some((e, want)) = work.pop() {
            let want = self.resolve_holes(want);
            if !matches!(want, Ty::List { .. }) {
                continue;
            }
            match &e.kind {
                ExprKind::Paren(inner) => work.push((inner, want)),
                ExprKind::Block(b) => {
                    if let Some(t) = &b.tail {
                        work.push((t, want));
                    }
                }
                ExprKind::If(i) => {
                    if let Some(t) = &i.then_block.tail {
                        work.push((t, want.clone()));
                    }
                    if let Some(e) = &i.else_branch {
                        work.push((e, want));
                    }
                }
                ExprKind::Match(m) => {
                    for arm in &m.arms {
                        work.push((&arm.body, want.clone()));
                    }
                }
                ExprKind::Array(items) => {
                    let elem = want.list_elem().cloned().unwrap_or(Ty::Unknown);
                    for item in items {
                        work.push((item, elem.clone()));
                    }
                    self.list_ctx.insert((e.span.start, e.span.end), want);
                }
                _ => {}
            }
        }
    }

    /// Registers the list types a call's parameters expect on its
    /// arguments that are literals: a function's (the callee's own type
    /// variables read as unknown), a struct's fields, or a variant's.
    pub(crate) fn expect_call_args(&mut self, callee: &Expr<'a>, args: &[efe_parser::Arg<'a>]) {
        let params: Vec<(&str, Ty)> = match &callee.kind {
            ExprKind::Name(name) => match self.use_def(callee.span) {
                Some(def) => match self.kind(def) {
                    efe_resolve::DefKind::Fn => self
                        .fns
                        .get(&def)
                        .map(|s| s.params.iter().map(|(n, t)| (*n, t.clone())).collect())
                        .unwrap_or_default(),
                    efe_resolve::DefKind::Struct => self
                        .structs
                        .get(&def)
                        .map(|s| s.fields.iter().map(|(n, t)| (*n, t.clone())).collect())
                        .unwrap_or_default(),
                    efe_resolve::DefKind::BuiltinFn => crate::library::library_fn(name)
                        .map(|f| f.params.iter().map(|(n, t)| (*n, t.clone())).collect())
                        .unwrap_or_default(),
                    _ => Vec::new(),
                },
                None => Vec::new(),
            },
            ExprKind::Field { name, .. } => self
                .variant_at(name.span)
                .and_then(|v| self.variant_info(v))
                .map(|(_, _, fields)| fields.into_iter().collect())
                .unwrap_or_default(),
            _ => Vec::new(),
        };
        if params.is_empty() {
            return;
        }
        let mut position = 0;
        for arg in args {
            let ty = match arg.name {
                Some(label) => params
                    .iter()
                    .find(|(n, _)| *n == label.name)
                    .map(|(_, t)| t),
                None => {
                    position += 1;
                    params.get(position - 1).map(|(_, t)| t)
                }
            };
            if let Some(ty) = ty {
                let ty = erase_params(ty);
                self.expect_list(&arg.value, &ty);
            }
        }
    }

    /// `[…]` typed as a list: by its context (`expected`, from
    /// `expect_list`), or by items that only a list holds. `None` when it
    /// is a tensor literal.
    #[inline(never)]
    pub(crate) fn list_literal(
        &mut self,
        items: &[Expr<'a>],
        types: &[Ty],
        span: Span,
    ) -> Option<Ty> {
        let expected = self.list_ctx.get(&(span.start, span.end)).cloned();
        if items.is_empty() {
            // `[]`: a list whose element type is a hole, unless the context
            // gives one (decision 160).
            let elem = expected
                .as_ref()
                .and_then(|t| t.list_elem().cloned())
                .filter(|e| !matches!(e, Ty::Unknown));
            let elem = elem.unwrap_or_else(|| {
                self.new_hole(
                    span,
                    "the element type of `[]`".to_owned(),
                    "list[i64]".to_owned(),
                )
            });
            return Some(Ty::list(elem));
        }
        let by_items = types.iter().any(|t| {
            matches!(
                self.resolve_holes(t.clone()),
                Ty::Str
                    | Ty::Enum { .. }
                    | Ty::Struct { .. }
                    | Ty::List { .. }
                    | Ty::Param(_)
                    | Ty::Hole(_)
                    | Ty::Layer { .. }
            )
        });
        let expected = expected.or_else(|| by_items.then(|| Ty::list(Ty::Unknown)))?;
        // The element type: the context's, else the first item's; every
        // item fits it.
        let mut elem = expected
            .list_elem()
            .cloned()
            .filter(|e| !matches!(e, Ty::Unknown))
            .unwrap_or_else(|| types[0].clone());
        for (item, t) in items.iter().zip(types) {
            if self.fits(t, &elem) {
                continue;
            }
            if self.fits(&elem, t) {
                elem = t.clone();
                continue;
            }
            let (a, b) = (self.show(&elem), self.show(t));
            self.error(
                CheckErrorKind::Mismatch,
                item.span,
                format!("the items of a list must have one type: `{a}` and `{b}`"),
                None,
                None,
            );
            return Some(Ty::Error);
        }
        Some(Ty::list(elem))
    }
}

impl Checker<'_, '_> {
    /// `push(xs, x);` as a statement: the result is the changed list, and
    /// dropping it loses the change (decision 162). Only the prelude's
    /// functions: a file's own `push` may return anything.
    pub(crate) fn dropped_change(&mut self, e: &Expr<'_>) {
        let ExprKind::Call { callee, args } = &e.kind else {
            return;
        };
        let ExprKind::Name(name) = &callee.kind else {
            return;
        };
        if !matches!(*name, "push" | "pop" | "insert" | "remove") {
            return;
        }
        if !self
            .use_def(callee.span)
            .is_some_and(|d| self.kind(d) == efe_resolve::DefKind::BuiltinFn)
        {
            return;
        }
        let call = self.text(e.span).to_owned();
        let target = args
            .first()
            .map_or_else(|| "xs".to_owned(), |a| self.text(a.value.span).to_owned());
        self.error(
            CheckErrorKind::DroppedChange,
            e.span,
            format!("`{name}` returns the changed list, and dropping it loses the change"),
            None,
            Some(format!("keep it: `{target} = {call}`")),
        );
    }

    /// The hint for a tensor where a list is wanted (decision 160): a
    /// `[…]` of numbers is a tensor unless a typed position asks for a
    /// list.
    pub(crate) fn list_hint(&mut self, got: &Ty, want: &Ty) -> Option<String> {
        let (Ty::Tensor(_), Ty::List { .. }) = (got, want) else {
            return None;
        };
        let shown = self.show(want);
        Some(format!(
            "a `[…]` of numbers is a tensor unless a typed position asks for a list: write `let xs: {shown} = […];`"
        ))
    }
}

/// `ty` with every type variable read as unknown: a callee's variables mean
/// nothing at the call, where its holes stand for them.
fn erase_params(ty: &Ty) -> Ty {
    match ty {
        Ty::Param(_) => Ty::Unknown,
        Ty::Enum { .. } | Ty::Struct { .. } | Ty::List { .. } => ty.map_type_args(erase_params),
        other => other.clone(),
    }
}
