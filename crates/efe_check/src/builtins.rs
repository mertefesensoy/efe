//! Calls of built-in functions.
//!
//! Most built-ins are signatures in the standard library (`std/prelude.efe`),
//! instantiated at each call like a function of your own ([`library`]). The
//! rest can't be one signature, because their result's shape depends on an
//! argument's value, or they take any number of arguments; this module types
//! them by rule:
//!
//! | Call | Type |
//! |------|------|
//! | `print(…)` | `()`; any arguments |
//! | `len(x)`, `len(x, axis: k)` | the size of dimension `k` (0 by default), an integer that adapts like a size |
//! | `transpose(x, a, b)`, `transpose(x)` | `x` with dimensions `a` and `b` (the last two) swapped |
//! | `reshape(x, d1, …, dn)` | `x`'s elements as `[d1, …, dn]`; the count must stay the same |
//! | `zeros(d1, …, dn)`, `ones(…)` | a tensor of those sizes, with a float element type that adapts like `0.0` |
//! | `expand(x, d1, …, dn)` | `x` stretched to `[d1, …, dn]`: only sizes of 1 stretch, and leading dimensions may be added |
//! | `maximum(a, b)`, `minimum(a, b)` | elementwise, broadcast like `+` |
//! | `parameters(l1, …)` | every parameter of those layers: `tensor[_; ..]` until Efe has lists |
//! | `sum`, `mean`, `max`, `min`, `norm`, `softmax` with `axis: k` | `x` without dimension `k` (with it, for `softmax`) |
//! | `argmax(x, axis: k)` | an `i64` tensor: `x`'s shape without dimension `k` |
//! | `load_idx("path")` | a tensor whose element type and shape are known only once the file is read (`tensor[_; ..]`); the path must be a string literal |
//! | `load_bytes("path")` | the file's bytes, `tensor[u8; _]`: the length is known only once the file is read; the path must be a string literal |
//! | `randint(low, high, n)` | `n` integers drawn from `low..high`, a `tensor[i64; n]` |
//! | `sample(logits, temperature: t)` | one index drawn per row of the last dimension: `[..S, V]` gives `tensor[i64; ..S]`; `temperature:` is an optional float |
//! | `print_text(x)` | `()`; `x` is a `u8` tensor of rank 0 or 1, printed as UTF-8 text |
//! | `to_bits(x)` | the bits of each element, in the unsigned integer type of its width (see `bit_calls.rs`) |
//! | `wrapping_add(a, b)`, `wrapping_sub`, `wrapping_mul` | integers, broadcast like `+`, modulo 2^width (see `bit_calls.rs`) |
//!
//! An axis counts from the end when negative (`-1` is the last), and must have
//! a known value: a literal, `-1`, or a constant. When it or the tensor's rank
//! isn't known, the shape is unknown.
//!
//! [`library`]: crate::library

use std::ops::RangeInclusive;

use efe_parser::{ElemType, Ident, Span};

use crate::checker::Checker;
use crate::dim::{Atom, Dim, Poly};
use crate::error::CheckErrorKind;
use crate::expr::{Subst, value_of};
use crate::infer::Kind;
use crate::library::{LibFn, VarSort, library_fn};
use crate::ops::{Sides, certain_dt, same_kind};
use crate::ty::{Dt, Rest, Shape, TensorTy, Ty, f32_ty, i64_ty, shape_text, u8_ty};

/// The built-ins that take `axis:`.
const AXIS_FNS: &[&str] = &["sum", "mean", "max", "min", "norm", "softmax", "argmax"];

/// A call's typed arguments: positional, then named.
type Positional = Vec<(Ty, Span)>;
type Named<'a> = Vec<(Ident<'a>, Ty, Span)>;

impl<'a> Checker<'a, '_> {
    /// A call of the built-in function `name`, once its arguments are typed.
    #[inline(never)]
    pub(crate) fn call_builtin(
        &mut self,
        name: &'a str,
        positional: Positional,
        named: Named<'a>,
        span: Span,
    ) -> Ty {
        // `norm` of a layer: the global L2 norm of its params, for clipping.
        if name == "norm" && named.is_empty() && positional.len() == 1 {
            if let Ty::Layer { .. } = positional[0].0 {
                return Ty::scalar(Dt::Known(f32_ty()));
            }
        }
        // At most 64 sizes (decision 194).
        let sizes = match name {
            "zeros" | "ones" | "normal" | "uniform" => positional.len(),
            "reshape" | "expand" => positional.len().saturating_sub(1),
            _ => 0,
        };
        if sizes > efe_parser::MAX_RANK {
            self.error(
                CheckErrorKind::RankLimit,
                span,
                format!(
                    "a tensor has at most {} dimensions, and `{name}` was given {sizes} sizes",
                    efe_parser::MAX_RANK
                ),
                None,
                None,
            );
            return Ty::Error;
        }
        match name {
            "print" => Ty::Unit,
            "normal" => {
                self.made.insert((span.start, span.end));
                self.random_rule(name, &positional, &named, &["mean", "std"], span)
            }
            "uniform" => {
                self.made.insert((span.start, span.end));
                self.random_rule(name, &positional, &named, &["low", "high"], span)
            }
            "len" => self.len_rule(&positional, &named, span),
            "transpose" => self.transpose_rule(&positional, &named, span),
            "reshape" => self.reshape_rule(&positional, &named, span),
            "zeros" | "ones" => {
                self.made.insert((span.start, span.end));
                self.fill_rule(name, &positional, &named, span)
            }
            "expand" => self.expand_rule(&positional, &named, span),
            "maximum" | "minimum" => self.extremum_rule(name, &positional, &named, span),
            "parameters" => self.parameters_rule(&positional, &named, span),
            "load_idx" => self.load_idx_rule(&positional, &named, span),
            "load_bytes" => self.load_bytes_rule(&positional, &named, span),
            "randint" => self.randint_rule(&positional, &named, span),
            "sample" => self.sample_rule(&positional, &named, span),
            "print_text" => self.print_text_rule(&positional, &named, span),
            "to_bits" => self.bits_rule(&positional, &named, span),
            "wrapping_add" | "wrapping_sub" | "wrapping_mul" => {
                self.wrapping_rule(name, &positional, &named, span)
            }
            _ => {
                let Some(f) = library_fn(name) else {
                    return Ty::Unknown;
                };
                if name == "remove" {
                    return self.remove_rule(f, positional, named, span);
                }
                let axis = named.iter().any(|(label, ..)| label.name == "axis");
                if axis && AXIS_FNS.contains(&name) {
                    self.axis_rule(f, &positional, &named, span)
                } else {
                    self.call_template(f, positional, named, span)
                }
            }
        }
    }

    /// `remove`, one name for two functions: `remove(xs, i)` of a list, which
    /// is the prelude's signature `f`, and `remove(m, k)` of a map (Stage G3c,
    /// decision 164). A value of unknown type may be either, so its result is
    /// unknown, and any key fits (decision 312).
    fn remove_rule(
        &mut self,
        f: &'static LibFn,
        positional: Positional,
        named: Named<'a>,
        span: Span,
    ) -> Ty {
        let labelled = || named.iter().find(|(l, ..)| l.name == f.params[0].0);
        let operand = match positional.first() {
            Some((t, _)) => Some(t),
            None => labelled().map(|(_, t, _)| t),
        };
        let operand = operand.map(|t| self.resolve_holes(t.clone()));
        if let (Some(open @ Ty::Hole(_)), [(_, of), (key, _)]) = (&operand, positional.as_slice()) {
            if self.lacks_form(open, key, *of) {
                // Still the type of `v`, in either form. The error type would settle it
                // in `v = remove(v, k)`, and the hint couldn't name what a later line says.
                return open.clone();
            }
        }
        match operand {
            Some(Ty::Map { .. }) if !positional.is_empty() => {
                self.map_remove_rule(&positional, &named, span)
            }
            Some(Ty::Unknown) => {
                let any: Vec<(&'static str, Ty)> =
                    f.params.iter().map(|(n, _)| (*n, Ty::Unknown)).collect();
                let s = Subst::default();
                self.call_sig(f.name, &any, &Ty::Unknown, s, positional, named, span)
            }
            _ => self.call_template(f, positional, named, span),
        }
    }

    /// True if `remove(v, k)` can't be of a list, as `k` is no integer, while the type of
    /// `v` is open: an operation that needs that type (decision 347). With an integer, or
    /// a key whose type isn't known either, it is taken as a list's, which runs if nothing
    /// ever says more about `v`.
    fn lacks_form(&mut self, open: &Ty, key: &Ty, of: Span) -> bool {
        let key = self.resolve_holes(key.clone());
        if matches!(key, Ty::Hole(_) | Ty::Never) || self.is_int_scalar(&key) {
            return false;
        }
        // The hint's guess: a map with such keys.
        let value = Ty::scalar(Dt::Known(crate::ty::i64_ty()));
        let map = Ty::Map {
            args: vec![crate::generics::without_values(&key), value],
        };
        self.unsettled(open, "`remove`", of, of, Some(&map))
    }

    /// `remove(m, k)`: the map without key `k`, a key of its key type.
    fn map_remove_rule(
        &mut self,
        positional: &[(Ty, Span)],
        named: &[(Ident<'a>, Ty, Span)],
        span: Span,
    ) -> Ty {
        if positional.len() != 2 || !named.is_empty() {
            self.error(
                CheckErrorKind::Arguments,
                span,
                format!(
                    "`remove` of a map takes the map and a key, not {} arguments",
                    positional.len() + named.len()
                ),
                None,
                Some("write `m = remove(m, k)`".to_owned()),
            );
            return Ty::Error;
        }
        let map = self.resolve_holes(positional[0].0.clone());
        let (k, _) = map
            .map_args()
            .map_or((Ty::Unknown, Ty::Unknown), |(k, v)| (k.clone(), v.clone()));
        let (key, at) = &positional[1];
        if !self.fits(key, &k) {
            let (want, got) = (self.show(&k), self.show(key));
            self.error(
                CheckErrorKind::Mismatch,
                *at,
                format!("this map's keys are `{want}`, not `{got}`"),
                None,
                None,
            );
            return Ty::Error;
        }
        map
    }

    /// A call of a library signature: every variable it lists is renamed for
    /// this call (with its bound), then the arguments are bound as for a
    /// function of the file.
    fn call_template(
        &mut self,
        f: &'static LibFn,
        positional: Positional,
        named: Named<'a>,
        span: Span,
    ) -> Ty {
        let mut s = Subst::default();
        for v in &f.vars {
            match v.sort {
                VarSort::Dim => {
                    let n = self.next_fresh();
                    s.atoms.insert(v.def, Atom::Fresh(n));
                }
                VarSort::Rank => {
                    let n = self.next_fresh();
                    s.rests.insert(v.def, Rest::Fresh(n));
                }
                VarSort::Dtype => {
                    let dt = self.infer.fresh(Kind::of_bound(v.bound));
                    s.dtypes.insert(v.def, dt);
                }
                // A hole per call (decision 171), as a user function's.
                VarSort::Type => {
                    let h = self.new_hole(
                        span,
                        format!("`{}`'s `{}`", f.name, v.name),
                        "i64".to_owned(),
                    );
                    s.types.insert(v.def, h);
                }
            }
        }
        s.call_span = Some(span);
        // A library type variable's bound, checked once types settle: the
        // hole stands for the variable, so it is recorded before the call.
        for v in f.vars.iter().filter(|v| v.sort == VarSort::Type) {
            if let (Some(bound), Some(t)) = (v.bound, s.types.get(&v.def)) {
                self.obligations.push(crate::generics::Obligation {
                    ty: t.clone(),
                    bound,
                    at: span,
                    param: v.def,
                    name: Some((f.name, v.name)),
                });
            }
        }
        // A prelude enum in the signature is this file's (by name).
        if f.params.iter().any(|(_, t)| has_library_enum(t)) || has_library_enum(&f.ret) {
            let params: Vec<(&'static str, Ty)> = f
                .params
                .iter()
                .map(|(n, t)| (*n, self.library_type(t, f.name, span)))
                .collect();
            let ret = self.library_type(&f.ret, f.name, span);
            return self.call_sig(f.name, &params, &ret, s, positional, named, span);
        }
        let ty = self.call_sig(f.name, &f.params, &f.ret, s, positional, named, span);
        self.within_rank_limit(ty, f.name, span)
    }

    /// A built-in's result past 64 dimensions, as `embed` of 64-dimension
    /// tokens gives (decision 194), is an error; any other type passes.
    #[inline(never)]
    fn within_rank_limit(&mut self, ty: Ty, name: &str, span: Span) -> Ty {
        let Ty::Tensor(t) = &ty else { return ty };
        let rank = t.shape.prefix.len() + t.shape.suffix.len();
        if t.shape.rest.is_some() || rank <= efe_parser::MAX_RANK {
            return ty;
        }
        self.error(
            CheckErrorKind::RankLimit,
            span,
            format!(
                "a tensor has at most {} dimensions, and `{name}` would give {rank}",
                efe_parser::MAX_RANK
            ),
            None,
            None,
        );
        Ty::Error
    }

    // ----- Arguments -----

    /// Checks a rule's arguments: a positional count in `count` and only the
    /// labels in `labels`. Reports the first problem with `takes` (what the
    /// function takes) and `example`; false if there was one.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn rule_args(
        &mut self,
        name: &str,
        positional: &[(Ty, Span)],
        named: &[(Ident<'a>, Ty, Span)],
        count: RangeInclusive<usize>,
        labels: &[&str],
        takes: &str,
        example: &str,
        span: Span,
    ) -> bool {
        if let Some((label, ..)) = named.iter().find(|(l, ..)| !labels.contains(&l.name)) {
            self.error(
                CheckErrorKind::Arguments,
                label.span,
                format!("`{name}` has no parameter `{}`", label.name),
                None,
                Some(format!("`{name}` takes {takes}, as in `{example}`")),
            );
            return false;
        }
        if !count.contains(&positional.len()) {
            self.error(
                CheckErrorKind::Arguments,
                span,
                format!("`{name}` takes {takes}"),
                None,
                Some(format!("as in `{example}`")),
            );
            return false;
        }
        true
    }

    /// A tensor argument; `Err` with the call's type when it isn't one: unknown
    /// for an unknown argument, an error (reported) for anything else.
    pub(crate) fn tensor_arg(&mut self, name: &str, arg: &(Ty, Span)) -> Result<TensorTy, Ty> {
        match &arg.0 {
            Ty::Tensor(t) => Ok((**t).clone()),
            Ty::Unknown => Err(Ty::Unknown),
            Ty::Error => Err(Ty::Error),
            open if self.unsettled(open, &format!("`{name}`"), arg.1, arg.1, None) => {
                Err(Ty::Error)
            }
            other => {
                let shown = self.show(other);
                self.error(
                    CheckErrorKind::WrongOperand,
                    arg.1,
                    format!("`{name}` needs a tensor, not `{shown}`"),
                    None,
                    None,
                );
                Err(Ty::Error)
            }
        }
    }

    /// A size argument: an integer, whose value (if known) is the size.
    fn size_arg(&mut self, name: &str, arg: &(Ty, Span)) -> Dim {
        if !self.is_int_scalar(&arg.0) {
            let what = format!("a size given to `{name}`");
            if self.lacks_int(&arg.0, &what, arg.1)
                || self.unsettled(&arg.0, &what, arg.1, arg.1, None)
            {
                return Dim::Unknown;
            }
            let shown = self.show(&arg.0);
            self.error(
                CheckErrorKind::WrongOperand,
                arg.1,
                format!("the sizes given to `{name}` are integers, not `{shown}`"),
                None,
                None,
            );
            return Dim::Unknown;
        }
        value_of(&arg.0).map_or(Dim::Unknown, Dim::Known)
    }

    /// An axis argument: an integer whose value is known, or `None`.
    fn axis_arg(&mut self, name: &str, arg: &(Ty, Span)) -> Option<i64> {
        if !self.is_int_scalar(&arg.0) {
            let what = format!("an axis of `{name}`");
            if self.lacks_int(&arg.0, &what, arg.1)
                || self.unsettled(&arg.0, &what, arg.1, arg.1, None)
            {
                return None;
            }
            let shown = self.show(&arg.0);
            self.error(
                CheckErrorKind::WrongOperand,
                arg.1,
                format!("an axis of `{name}` is an integer, not `{shown}`"),
                None,
                None,
            );
            return None;
        }
        value_of(&arg.0).and_then(|p| self.fold(&p))
    }

    /// The integer a size stands for, with constants replaced by their values.
    pub(crate) fn fold(&self, p: &Poly) -> Option<i64> {
        let values = &self.const_values;
        p.substitute(&mut |a| match a {
            Atom::Name(d) => values.get(&d).map(|&n| Poly::constant(n)),
            Atom::Fresh(_) => None,
        })
        .ok()
        .and_then(|p| p.as_constant())
    }

    /// Axis `axis` of a tensor of rank `rank` as an index; reports one out of
    /// range.
    fn axis_index(&mut self, name: &str, axis: i64, rank: usize, at: Span) -> Option<usize> {
        let r = i64::try_from(rank).unwrap_or(i64::MAX);
        let index = if axis < 0 { axis + r } else { axis };
        if (0..r).contains(&index) {
            return usize::try_from(index).ok();
        }
        let s = if rank == 1 { "" } else { "s" };
        self.error(
            CheckErrorKind::Index,
            at,
            format!(
                "axis {axis} of `{name}` is out of range for a tensor with {rank} dimension{s}"
            ),
            None,
            Some(format!(
                "an axis is 0 to {}, or -1 to -{rank} from the end",
                r - 1
            )),
        );
        None
    }

    // ----- The rules -----

    fn len_rule(
        &mut self,
        positional: &[(Ty, Span)],
        named: &[(Ident<'a>, Ty, Span)],
        span: Span,
    ) -> Ty {
        let takes = "a tensor, and optionally `axis:`; or a `str` or a list";
        if !self.rule_args(
            "len",
            positional,
            named,
            1..=1,
            &["axis"],
            takes,
            "len(x, axis: 1)",
            span,
        ) {
            return Ty::Error;
        }
        // A size read as a number: untyped, like an integer literal.
        let dtype = self.infer.fresh(Kind::Number);
        // A list's number of elements (Stage G3b), a map's of entries (G3c),
        // an `i64`.
        if matches!(positional[0].0, Ty::List { .. } | Ty::Map { .. }) {
            if let Some(a) = named.first() {
                let what = if matches!(positional[0].0, Ty::Map { .. }) {
                    "`len` of a map takes no `axis:`: it counts entries"
                } else {
                    "`len` of a list takes no `axis:`: it counts elements"
                };
                self.error(
                    CheckErrorKind::WrongOperand,
                    a.2,
                    what.to_owned(),
                    None,
                    None,
                );
            }
            return Ty::scalar(Dt::Known(crate::ty::i64_ty()));
        }
        // A `str`'s length in bytes (decision 105).
        if matches!(positional[0].0, Ty::Str) {
            if let Some(a) = named.first() {
                self.error(
                    CheckErrorKind::WrongOperand,
                    a.2,
                    "`len` of a `str` takes no `axis:`: it counts bytes".to_owned(),
                    None,
                    None,
                );
                return Ty::Error;
            }
            return Ty::scalar(dtype);
        }
        let Ok(x) = self.tensor_arg("len", &positional[0]) else {
            return Ty::scalar(dtype);
        };
        let axis = match named.first() {
            Some(a) => self.axis_arg("len", &(a.1.clone(), a.2)),
            None => Some(0),
        };
        let value = match (x.shape.dims(), axis) {
            (Some([]), _) => {
                self.error(
                    CheckErrorKind::WrongOperand,
                    positional[0].1,
                    "`len` needs a tensor with at least one dimension, not a scalar".to_owned(),
                    None,
                    None,
                );
                return Ty::Error;
            }
            (Some(dims), Some(k)) => {
                let at = named.first().map_or(positional[0].1, |a| a.2);
                self.axis_index("len", k, dims.len(), at)
                    .and_then(|i| dims[i].poly().cloned())
            }
            _ => None,
        };
        Ty::from_tensor(TensorTy {
            dtype,
            shape: Shape::default(),
            value,
        })
    }

    fn transpose_rule(
        &mut self,
        positional: &[(Ty, Span)],
        named: &[(Ident<'a>, Ty, Span)],
        span: Span,
    ) -> Ty {
        let takes = "a tensor and two axes to swap, or just the tensor to swap its last two";
        let ok = self.rule_args(
            "transpose",
            positional,
            named,
            1..=3,
            &[],
            takes,
            "transpose(x, -2, -1)",
            span,
        );
        if !ok || positional.len() == 2 {
            if ok {
                self.error(
                    CheckErrorKind::Arguments,
                    span,
                    format!("`transpose` takes {takes}"),
                    None,
                    Some("as in `transpose(x, -2, -1)`".to_owned()),
                );
            }
            return Ty::Error;
        }
        let x = match self.tensor_arg("transpose", &positional[0]) {
            Ok(x) => x,
            Err(ty) => return ty,
        };
        if positional.len() == 1 {
            return self.transpose(x, span);
        }
        let a = self.axis_arg("transpose", &positional[1]);
        let b = self.axis_arg("transpose", &positional[2]);
        let Some(dims) = x.shape.dims() else {
            return Ty::tensor(x.dtype, Shape::unknown());
        };
        let rank = dims.len();
        let (Some(a), Some(b)) = (a, b) else {
            return Ty::tensor(x.dtype, Shape::unknown());
        };
        let i = self.axis_index("transpose", a, rank, positional[1].1);
        let j = self.axis_index("transpose", b, rank, positional[2].1);
        let (Some(i), Some(j)) = (i, j) else {
            return Ty::Error;
        };
        let mut dims = dims.to_vec();
        dims.swap(i, j);
        Ty::tensor(x.dtype, Shape::known(dims))
    }

    fn reshape_rule(
        &mut self,
        positional: &[(Ty, Span)],
        named: &[(Ident<'a>, Ty, Span)],
        span: Span,
    ) -> Ty {
        let takes = "a tensor and its new sizes";
        if !self.rule_args(
            "reshape",
            positional,
            named,
            2..=usize::MAX,
            &[],
            takes,
            "reshape(x, B * T, D)",
            span,
        ) {
            return Ty::Error;
        }
        let x = match self.tensor_arg("reshape", &positional[0]) {
            Ok(x) => x,
            Err(ty) => return ty,
        };
        let new: Vec<Dim> = positional[1..]
            .iter()
            .map(|a| self.size_arg("reshape", a))
            .collect();
        // The element count must stay the same, when both are known.
        if let Some(old) = x.shape.dims() {
            if let (Some(a), Some(b)) = (product(old), product(&new)) {
                let (a, b) = (Dim::Known(a), Dim::Known(b));
                if !self.dim_eq(&a, &b) {
                    let names = self.namer();
                    let label = format!(
                        "{} → {}: {} ≠ {}",
                        shape_text(&x.shape, &names),
                        shape_text(&Shape::known(new.clone()), &names),
                        self.dim_shown(&a),
                        self.dim_shown(&b)
                    );
                    self.error(
                        CheckErrorKind::ShapeMismatch,
                        span,
                        "`reshape` can't change the number of elements".to_owned(),
                        Some(label),
                        None,
                    );
                    return Ty::Error;
                }
            }
        }
        Ty::tensor(x.dtype, Shape::known(new))
    }

    fn fill_rule(
        &mut self,
        name: &str,
        positional: &[(Ty, Span)],
        named: &[(Ident<'a>, Ty, Span)],
        span: Span,
    ) -> Ty {
        let example = format!("{name}(B, T)");
        if !self.rule_args(
            name,
            positional,
            named,
            0..=usize::MAX,
            &[],
            "sizes",
            &example,
            span,
        ) {
            return Ty::Error;
        }
        let dims: Vec<Dim> = positional.iter().map(|a| self.size_arg(name, a)).collect();
        // A float that adapts like `0.0`; convert for another, as in
        // `f16(zeros(B, T))`.
        let dtype = self.infer.fresh(Kind::Float);
        Ty::tensor(dtype, Shape::known(dims))
    }

    /// `normal(d1, …, dn, mean:, std:)` and `uniform(d1, …, dn, low:, high:)`:
    /// random tensors of those sizes, for initializers. The labels are
    /// optional floats; the element type adapts like `0.0`.
    fn random_rule(
        &mut self,
        name: &str,
        positional: &[(Ty, Span)],
        named: &[(Ident<'a>, Ty, Span)],
        labels: &[&str],
        span: Span,
    ) -> Ty {
        let example = format!("{name}(D, D, {}: 0.02)", labels[labels.len() - 1]);
        let takes = format!(
            "sizes, and optionally `{}:` and `{}:`",
            labels[0], labels[1]
        );
        if !self.rule_args(
            name,
            positional,
            named,
            0..=usize::MAX,
            labels,
            &takes,
            &example,
            span,
        ) {
            return Ty::Error;
        }
        let dims: Vec<Dim> = positional.iter().map(|a| self.size_arg(name, a)).collect();
        let dtype = self.infer.fresh(Kind::Float);
        for (label, ty, at) in named {
            let fits = match ty {
                Ty::Tensor(t) if t.shape.is_scalar() => self.infer.unify(dtype, t.dtype).is_ok(),
                Ty::Unknown | Ty::Error => true,
                _ => self.unsettled(ty, &format!("`{}` of `{name}`", label.name), *at, *at, None),
            };
            if !fits {
                let shown = self.show(ty);
                self.error(
                    CheckErrorKind::WrongOperand,
                    *at,
                    format!("`{}` of `{name}` is a float, not `{shown}`", label.name),
                    None,
                    None,
                );
            }
        }
        Ty::tensor(dtype, Shape::known(dims))
    }

    fn expand_rule(
        &mut self,
        positional: &[(Ty, Span)],
        named: &[(Ident<'a>, Ty, Span)],
        span: Span,
    ) -> Ty {
        let takes = "a tensor and the sizes to stretch it to";
        if !self.rule_args(
            "expand",
            positional,
            named,
            2..=usize::MAX,
            &[],
            takes,
            "expand(x, B, T, D)",
            span,
        ) {
            return Ty::Error;
        }
        let x = match self.tensor_arg("expand", &positional[0]) {
            Ok(x) => x,
            Err(ty) => return ty,
        };
        let target: Vec<Dim> = positional[1..]
            .iter()
            .map(|a| self.size_arg("expand", a))
            .collect();
        let Some(dims) = x.shape.dims() else {
            return Ty::tensor(x.dtype, Shape::known(target));
        };
        if dims.len() > target.len() {
            self.error(
                CheckErrorKind::ShapeMismatch,
                span,
                format!(
                    "`expand` can't remove dimensions: this has {}, the target {}",
                    dims.len(),
                    target.len()
                ),
                None,
                None,
            );
            return Ty::Error;
        }
        let one = Dim::constant(1);
        let skip = target.len() - dims.len();
        for (d, t) in dims.iter().zip(&target[skip..]) {
            if !self.dim_eq(d, t) && !self.dim_eq(d, &one) {
                let names = self.namer();
                let label = format!(
                    "{} → {}: {} ≠ {}",
                    shape_text(&x.shape, &names),
                    shape_text(&Shape::known(target.clone()), &names),
                    self.dim_shown(d),
                    self.dim_shown(t)
                );
                self.error(
                    CheckErrorKind::ShapeMismatch,
                    span,
                    "`expand` can only stretch a size of 1".to_owned(),
                    Some(label),
                    None,
                );
                return Ty::Error;
            }
        }
        Ty::tensor(x.dtype, Shape::known(target))
    }

    fn extremum_rule(
        &mut self,
        name: &str,
        positional: &[(Ty, Span)],
        named: &[(Ident<'a>, Ty, Span)],
        span: Span,
    ) -> Ty {
        let example = format!("{name}(x, 0.0)");
        if !self.rule_args(
            name,
            positional,
            named,
            2..=2,
            &[],
            "two tensors",
            &example,
            span,
        ) {
            return Ty::Error;
        }
        let a = self.tensor_arg(name, &positional[0]);
        let b = self.tensor_arg(name, &positional[1]);
        let (a, b) = match (a, b) {
            (Ok(a), Ok(b)) => (a, b),
            (Err(Ty::Error), _) | (_, Err(Ty::Error)) => return Ty::Error,
            _ => return Ty::Unknown,
        };
        for (t, at) in [(&a, positional[0].1), (&b, positional[1].1)] {
            if matches!(self.infer.resolve(t.dtype), Dt::Known(ElemType::Bool)) {
                self.error(
                    CheckErrorKind::WrongOperand,
                    at,
                    format!("`{name}` doesn't apply to `bool`"),
                    None,
                    None,
                );
                return Ty::Error;
            }
            if self.lacks_kind(t.dtype, Kind::Number, &format!("`{name}`"), at) {
                return Ty::Error;
            }
        }
        let (l, r) = (self.infer.resolve(a.dtype), self.infer.resolve(b.dtype));
        // A typed scalar with a tensor adapts within its kind, as for `+`.
        let adapted = match (a.shape.is_scalar(), b.shape.is_scalar(), l, r) {
            (true, false, Dt::Known(x), Dt::Known(y)) if same_kind(x, y) => Some(r),
            (false, true, Dt::Known(x), Dt::Known(y)) if same_kind(x, y) => Some(l),
            _ => None,
        };
        let dtype = match adapted.map_or_else(|| self.infer.unify(l, r).ok(), Some) {
            Some(dt) => certain_dt(&a.shape, l, &b.shape, r, dt),
            None => {
                let (x, y) = (self.show_dt(l), self.show_dt(r));
                self.error(
                    CheckErrorKind::DtypeMismatch,
                    span,
                    format!(
                        "`{name}` needs one element type for both, but these are `{x}` and `{y}`"
                    ),
                    None,
                    Some("convert one with a call to its dtype, as in `f32(x)`".to_owned()),
                );
                return Ty::Error;
            }
        };
        let (left, right) = (self.text(positional[0].1), self.text(positional[1].1));
        let sides = Sides::elementwise(&left, &right);
        match self.broadcast(name, &a.shape, &b.shape, span, Some(sides)) {
            Some(shape) => Ty::tensor(dtype, shape),
            None => Ty::Error,
        }
    }

    fn parameters_rule(
        &mut self,
        positional: &[(Ty, Span)],
        named: &[(Ident<'a>, Ty, Span)],
        span: Span,
    ) -> Ty {
        if !self.rule_args(
            "parameters",
            positional,
            named,
            1..=usize::MAX,
            &[],
            "layers",
            "parameters(attn, mlp)",
            span,
        ) {
            return Ty::Error;
        }
        for (ty, at) in positional {
            if !matches!(ty, Ty::Layer { .. } | Ty::Unknown | Ty::Error)
                && !self.unsettled(ty, "`parameters`", *at, *at, None)
            {
                let shown = self.show(ty);
                self.error(
                    CheckErrorKind::WrongOperand,
                    *at,
                    format!("`parameters` takes layers, not `{shown}`"),
                    None,
                    None,
                );
            }
        }
        // A list of tensors of different shapes has no type yet.
        Ty::tensor(Dt::Unknown, Shape::unknown())
    }

    /// `load_idx(path)` (decisions 58 and 71): the path is any `str` (decision
    /// 109), and the result's element type and shape are known only when the file
    /// is read. Unannotated, it stays unknown (gradual); a `let` annotation
    /// is checked against the data when the program runs.
    fn load_idx_rule(
        &mut self,
        positional: &[(Ty, Span)],
        named: &[(Ident<'a>, Ty, Span)],
        span: Span,
    ) -> Ty {
        let example = "load_idx(\"data/train-labels-idx1-ubyte\")";
        if !self.path_arg("load_idx", example, positional, named, span) {
            return Ty::Error;
        }
        Ty::tensor(Dt::Unknown, Shape::unknown())
    }

    /// `load_bytes(path)` (decision 90): the file's bytes as `tensor[u8; _]`.
    /// The element type and rank are known; the length only once the file
    /// is read, so a `let` annotation's size is checked when the program
    /// runs.
    fn load_bytes_rule(
        &mut self,
        positional: &[(Ty, Span)],
        named: &[(Ident<'a>, Ty, Span)],
        span: Span,
    ) -> Ty {
        let example = "load_bytes(\"data/tinyshakespeare.txt\")";
        if !self.path_arg("load_bytes", example, positional, named, span) {
            return Ty::Error;
        }
        Ty::tensor(Dt::Known(u8_ty()), Shape::known(vec![Dim::Unknown]))
    }

    /// The one argument of `load_idx` and `load_bytes`: a path, any `str`
    /// expression (decision 109; it was a literal before Stage G1c). False
    /// if it isn't one, after reporting it.
    fn path_arg(
        &mut self,
        name: &str,
        example: &str,
        positional: &[(Ty, Span)],
        named: &[(Ident<'a>, Ty, Span)],
        span: Span,
    ) -> bool {
        if !self.rule_args(
            name,
            positional,
            named,
            1..=1,
            &[],
            "a path, as a `str`",
            example,
            span,
        ) {
            return false;
        }
        let (ty, at) = &positional[0];
        if self.unsettled(ty, &format!("`{name}`"), *at, *at, None) {
            return false;
        }
        if !matches!(ty, Ty::Str | Ty::Unknown | Ty::Error | Ty::Never) {
            let shown = self.show(ty);
            self.error(
                CheckErrorKind::WrongOperand,
                *at,
                format!("`{name}` takes its path as a `str`, not `{shown}`"),
                None,
                Some(format!("as in `{example}`")),
            );
            return false;
        }
        true
    }

    /// `randint(low, high, n)` (decision 92): `n` integers drawn from
    /// `low..high` (half-open, like a range), as `tensor[i64; n]`. `low` and
    /// `high` are integer scalars; when both are known, the range must not
    /// be empty.
    fn randint_rule(
        &mut self,
        positional: &[(Ty, Span)],
        named: &[(Ident<'a>, Ty, Span)],
        span: Span,
    ) -> Ty {
        let example = "randint(0, len(text) - T, B)";
        if !self.rule_args(
            "randint",
            positional,
            named,
            3..=3,
            &[],
            "a low bound, a high bound and a count",
            example,
            span,
        ) {
            return Ty::Error;
        }
        let mut bounds = [None, None];
        for (k, which) in ["low", "high"].into_iter().enumerate() {
            let (ty, at) = &positional[k];
            if !self.is_int_scalar(ty) {
                let what = format!("`{which}` of `randint`");
                if self.lacks_int(ty, &what, *at) || self.unsettled(ty, &what, *at, *at, None) {
                    return Ty::Error;
                }
                let shown = self.show(ty);
                self.error(
                    CheckErrorKind::WrongOperand,
                    *at,
                    format!("`{which}` of `randint` is an integer, not `{shown}`"),
                    None,
                    None,
                );
                return Ty::Error;
            }
            bounds[k] = value_of(ty).and_then(|p| self.fold(&p));
        }
        if let [Some(low), Some(high)] = bounds {
            if low >= high {
                self.error(
                    CheckErrorKind::Arguments,
                    span,
                    format!("`randint` draws from `low..high`, and `{low}..{high}` is empty"),
                    None,
                    Some("the high bound is excluded: `randint(0, 10, n)` draws 0 to 9".to_owned()),
                );
                return Ty::Error;
            }
        }
        let n = self.size_arg("randint", &positional[2]);
        Ty::tensor(Dt::Known(i64_ty()), Shape::known(vec![n]))
    }

    /// `sample(logits, temperature: t)` (decision 93): one index drawn from
    /// `softmax(logits / t)` along the last dimension, for each position of
    /// the others: `[..S, V]` gives `tensor[i64; ..S]`. The logits are
    /// floats with at least one dimension; `temperature:` is an optional
    /// float scalar.
    fn sample_rule(
        &mut self,
        positional: &[(Ty, Span)],
        named: &[(Ident<'a>, Ty, Span)],
        span: Span,
    ) -> Ty {
        if !self.rule_args(
            "sample",
            positional,
            named,
            1..=1,
            &["temperature"],
            "logits, and optionally `temperature:`",
            "sample(logits, temperature: 0.8)",
            span,
        ) {
            return Ty::Error;
        }
        for (label, ty, at) in named {
            let fits = match ty {
                Ty::Tensor(t) if t.shape.is_scalar() => {
                    let want = self.infer.fresh(Kind::Float);
                    self.infer.unify(want, t.dtype).is_ok()
                }
                Ty::Unknown | Ty::Error => true,
                _ => self.unsettled(ty, &format!("`{}` of `sample`", label.name), *at, *at, None),
            };
            if !fits {
                let shown = self.show(ty);
                self.error(
                    CheckErrorKind::WrongOperand,
                    *at,
                    format!("`{}` of `sample` is a float, not `{shown}`", label.name),
                    None,
                    None,
                );
                return Ty::Error;
            }
        }
        let x = match self.tensor_arg("sample", &positional[0]) {
            Ok(x) => x,
            Err(Ty::Error) => return Ty::Error,
            Err(_) => return Ty::tensor(Dt::Known(i64_ty()), Shape::unknown()),
        };
        let want = self.infer.fresh(Kind::Float);
        if self.infer.unify(want, x.dtype).is_err() {
            self.element_error("sample", "logits", Kind::Float, x.dtype, positional[0].1);
            return Ty::Error;
        }
        let Some(dims) = x.shape.dims() else {
            return Ty::tensor(Dt::Known(i64_ty()), Shape::unknown());
        };
        let Some((_, rows)) = dims.split_last() else {
            self.error(
                CheckErrorKind::WrongOperand,
                positional[0].1,
                "`sample` needs logits with at least one dimension, not a scalar".to_owned(),
                None,
                None,
            );
            return Ty::Error;
        };
        Ty::tensor(Dt::Known(i64_ty()), Shape::known(rows.to_vec()))
    }

    /// `print_text(x)` (decision 93): prints a `u8` tensor of rank 0 or 1 as
    /// UTF-8 text, each invalid sequence shown as U+FFFD.
    fn print_text_rule(
        &mut self,
        positional: &[(Ty, Span)],
        named: &[(Ident<'a>, Ty, Span)],
        span: Span,
    ) -> Ty {
        let example = "print_text(text[0..100])";
        if !self.rule_args(
            "print_text",
            positional,
            named,
            1..=1,
            &[],
            "one `u8` tensor of bytes",
            example,
            span,
        ) {
            return Ty::Unit;
        }
        let x = match self.tensor_arg("print_text", &positional[0]) {
            Ok(x) => x,
            Err(_) => return Ty::Unit,
        };
        let at = positional[0].1;
        if self.infer.unify(Dt::Known(u8_ty()), x.dtype).is_err() {
            let shown = self.show(&positional[0].0);
            let hint = format!("convert it to bytes first: `u8({})`", self.text(at));
            self.error(
                CheckErrorKind::WrongOperand,
                at,
                format!("`print_text` prints bytes, a `u8` tensor, not `{shown}`"),
                None,
                Some(hint),
            );
            return Ty::Unit;
        }
        if x.shape.dims().is_some_and(|d| d.len() > 1) {
            let shown = self.show(&positional[0].0);
            self.error(
                CheckErrorKind::WrongOperand,
                at,
                format!("`print_text` prints a scalar or a row of bytes, not `{shown}`"),
                None,
                Some("print one row at a time, as in `print_text(x[0])`".to_owned()),
            );
        }
        Ty::Unit
    }

    /// `sum(x, axis: k)` and the others of [`AXIS_FNS`]: `x` without dimension
    /// `k`, or with it for `softmax`; an `i64` tensor for `argmax`. The element
    /// type is checked against the library signature's bound.
    fn axis_rule(
        &mut self,
        f: &'static LibFn,
        positional: &[(Ty, Span)],
        named: &[(Ident<'a>, Ty, Span)],
        span: Span,
    ) -> Ty {
        let name = f.name;
        let example = format!("{name}(x, axis: -1)");
        let takes = "a tensor, and optionally `axis:`";
        if !self.rule_args(
            name,
            positional,
            named,
            1..=1,
            &["axis"],
            takes,
            &example,
            span,
        ) {
            return Ty::Error;
        }
        let x = match self.tensor_arg(name, &positional[0]) {
            Ok(x) => x,
            Err(ty) => return ty,
        };
        let need = Kind::of_bound(f.dtype_bound());
        let want = self.infer.fresh(need);
        let Ok(dtype) = self.infer.unify(want, x.dtype) else {
            let param = f.params.first().map_or("x", |p| p.0);
            self.element_error(name, param, need, x.dtype, positional[0].1);
            return Ty::Error;
        };
        // The bound says what the element type may be, not what it is: an
        // unknown one stays unknown, as it does without `axis:`.
        let dtype = if self.infer.resolve(x.dtype) == Dt::Unknown {
            Dt::Unknown
        } else {
            dtype
        };
        let Some((label, axis_ty, at)) = named.first() else {
            return Ty::Error;
        };
        let _ = label;
        let axis = self.axis_arg(name, &(axis_ty.clone(), *at));
        let keep = name == "softmax";
        // `argmax` gives positions: `i64`, whatever `x` holds.
        let dtype = if name == "argmax" {
            Dt::Known(i64_ty())
        } else {
            dtype
        };
        let (Some(dims), Some(k)) = (x.shape.dims(), axis) else {
            let shape = if keep {
                x.shape.clone()
            } else {
                Shape::unknown()
            };
            return Ty::tensor(dtype, shape);
        };
        let Some(i) = self.axis_index(name, k, dims.len(), *at) else {
            return Ty::Error;
        };
        let mut dims = dims.to_vec();
        if !keep {
            dims.remove(i);
        }
        Ty::tensor(dtype, Shape::known(dims))
    }
}

/// The product of some sizes, if every one is known.
fn product(dims: &[Dim]) -> Option<Poly> {
    let mut p = Poly::constant(1);
    for d in dims {
        p = p.mul(d.poly()?).ok()?;
    }
    Some(p)
}

/// True if `ty` names an enum by its library id.
fn has_library_enum(ty: &Ty) -> bool {
    let mut work = vec![ty];
    while let Some(t) = work.pop() {
        if let Ty::Enum { def, .. } = t {
            if def.0 & crate::library::LIBRARY_BIT != 0 {
                return true;
            }
        }
        work.extend(t.type_args());
    }
    false
}

impl Checker<'_, '_> {
    /// `ty` from a library signature with each prelude enum, named by its
    /// library id, made this file's (Stage G3b: `index_of`'s `Option`).
    /// One the file hides with its own enum of that name is an error at the
    /// call.
    fn library_type(&mut self, ty: &Ty, callee: &str, at: Span) -> Ty {
        match ty {
            Ty::Enum { def, args } if def.0 & crate::library::LIBRARY_BIT != 0 => {
                let lib = efe_resolve::library::library();
                let name = lib
                    .resolved
                    .def(efe_resolve::DefId(def.0 & !crate::library::LIBRARY_BIT))
                    .name;
                let args = args
                    .iter()
                    .map(|a| self.library_type(a, callee, at))
                    .collect();
                match self.res.prelude_enums.iter().find(|p| p.name == name) {
                    Some(p) => Ty::Enum { def: p.def, args },
                    None => {
                        self.error(
                            CheckErrorKind::Mismatch,
                            at,
                            format!(
                                "`{callee}` uses the prelude's `{name}`, which this file's own `{name}` hides"
                            ),
                            None,
                            Some(format!(
                                "rename this file's `{name}`, or write `{callee}` here too"
                            )),
                        );
                        Ty::Error
                    }
                }
            }
            Ty::Enum { .. } | Ty::Struct { .. } | Ty::List { .. } | Ty::Map { .. } => {
                ty.map_type_args(|a| self.library_type(a, callee, at))
            }
            other => other.clone(),
        }
    }
}
