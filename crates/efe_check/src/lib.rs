//! Type and shape checking for `.efe` files: the fourth stage of the `efe`
//! toolchain, after the lexer, the parser and name resolution.
//!
//! [`check`] gives every expression a type, and reports what doesn't fit:
//! element types that mix, shapes that don't line up, the wrong arguments,
//! assignments to what isn't `let mut`, and the rest.
//!
//! ```
//! let src = "fn f(h: tensor[f16; B, T, D], W: tensor[f16; V, D]) -> tensor[f16; B, T, V] {\n    h @ W\n}\n";
//! let parsed = efe_parser::parse(src);
//! let resolved = efe_resolve::resolve(src, &parsed.file);
//! let checked = efe_check::check(src, &parsed.file, &resolved);
//! let err = &checked.diagnostics[0];
//! assert_eq!(err.message, "matmul inner dimensions don't match");
//! assert_eq!(err.label.as_deref(), Some("[B, T, D] @ [V, D]: D ≠ V"));
//! assert_eq!(err.hint.as_deref(), Some("did you mean `h @ W.T`?"));
//! ```
//!
//! # The rules
//!
//! - **Types.** A tensor has an element type and a shape; a scalar is a tensor
//!   of rank 0 (`f32`). Sizes are polynomials over names, compared in a normal
//!   form and with constants' values, so `4 * D` equals `2048` when `D` is 512.
//!   A constant used as a size must be an integer. `_` and an unknown rank
//!   match anything (gradual checking).
//! - **Element types.** Two tensors, or two scalars, share one element type. A
//!   scalar with a tensor adapts to it within its kind; integers and floats
//!   never mix. Unsuffixed literals, sizes read as numbers, and unannotated
//!   integer constants take their type from context (`i64` or `f32` by
//!   default). `f32(x)` converts.
//! - **Operators.** `+ - / % ** .*` and comparisons are elementwise: a lower-rank
//!   tensor must equal the other's last dimensions. `*` needs a scalar side.
//!   `@` follows NumPy. `/` on integers truncates.
//! - **Calls.** A function's plain sizes are bound fresh at each call, then
//!   the rest is checked against them. Arguments are matched by position, then
//!   by label. `x |> f(a)` is `f(x, a)`. Structs are built with named
//!   arguments. An element type no argument determines is unknown in the
//!   result.
//! - **Bounds.** `where E: float` (or `int`, `number`) limits a function's
//!   element-type variable: at each call the argument must fit it, and inside
//!   the body `E` may only do what it allows (`x * 0.5` needs `float`, `x + x`
//!   `number`, an index `int`; nothing makes `E` a `bool`).
//! - **Layers.** A member may have an initializer (`param W: T = normal(D, D);`);
//!   `L(…)` builds a layer, with members by name. A layer's gradient is that
//!   layer: two of one type add and subtract, and a float scalar scales one
//!   (`model - lr * g`). A `param` is a float tensor or a layer, and a layer
//!   can't contain itself.
//! - **Built-ins.** The standard library (`std/prelude.efe`) declares most of
//!   them as signatures, instantiated at each call; the rest (`print`, `len`,
//!   `transpose`, `reshape`, `zeros`, `ones`, `expand`, `maximum`, `minimum`,
//!   `parameters`, and `axis:` on the reductions and `softmax`) are typed by
//!   rule.
//! - **Statements.** Annotations are checked; only `let mut` can be assigned;
//!   returns match the declared type; conditions are `bool` scalars; `for` runs
//!   over an integer range, and its variable has the bounds' integer type
//!   (`i64` when they are literals). An `if` without `else` has no value: it
//!   is an error wherever its value would be used, and fine as a statement.

#![forbid(unsafe_code)]
#![warn(missing_docs)]

mod bit_calls;
pub mod bits;
mod builtins;
mod checker;
mod const_order;
mod consts;
pub mod decimal;
pub mod dim;
mod effects;
mod enums;
mod error;
mod expr;
pub mod fmt;
mod generics;
mod infer;
mod joins;
mod library;
mod lists;
pub mod math;
mod ops;
mod patterns;
mod settled;
pub use patterns::PatternValue;
pub mod text;
pub mod ty;
mod typed_consts;

pub use error::{CheckError, CheckErrorKind, render_check_error};

use efe_parser::{File, Span};
use efe_resolve::{DefId, ResolveOutput, Sources};

use crate::ty::{Names, Ty};

/// What checking a file produces.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CheckOutput {
    /// Every expression's type, sorted by span (start, then end). Each span
    /// appears once. A call's callee and a pipe's right side are not values,
    /// so they have no entry.
    pub types: Vec<(Span, Ty)>,
    /// Every problem found, sorted by span start.
    pub diagnostics: Vec<CheckError>,
    /// The top-level constants that stay untyped (Go-like): a scalar without
    /// an annotation whose value only literals, sizes and other untyped
    /// constants determine, such as `let WARMUP = 1_000;`. Each use adapts
    /// to its context, so the type table gives each use its own type.
    /// Sorted.
    pub untyped_constants: Vec<DefId>,
    /// Every top-level constant, in the order they are computed: each after the
    /// constants it needs, those that the functions it calls read included, and
    /// otherwise in source order.
    pub constant_order: Vec<DefId>,
    /// The locals that adapt to each use like an untyped constant (decision
    /// 128): an immutable `let` without an annotation whose value is a
    /// constant expression (number literals, arithmetic and bit operators,
    /// constants) of a number kind no context fixed, such as `let mask =
    /// 0x3F;`. Its value is weak, computed as an `i64` or `f64` where the
    /// `let` is; the type table gives each use its own type. Sorted.
    pub adaptive_locals: Vec<DefId>,
    /// The weak values: those whose element type no context determined, so
    /// the table gives them their default (`i64`, or `f32` for a float), as
    /// a literal beside an untyped value (`u * 300`) or with nothing around
    /// it (`print(3)`). When the program runs they take the type of what
    /// they meet, as an unsuffixed literal does. A value a rule fixes (`let
    /// k = 3;` is an `i64`) is not weak. Sorted by span (start, then end).
    pub weak: Vec<Span>,
    /// Each literal, range or constant alternative of a `match` arm's
    /// pattern, with its constants folded (Stage G2b, decision 156), sorted
    /// by span. Variants and `_` aren't listed.
    pub patterns: Vec<(Span, PatternValue)>,
    /// The bound of each bounded type variable (`where T: eq`), its own or
    /// implied by a declaration it is an argument of (decision 173), and of
    /// each bounded element-type variable (`where E: float`), sorted by
    /// variable. Lowering prints them, and a run-time check of a call
    /// from untyped code holds the arguments to them (Stage G3b2, decision
    /// 195).
    pub type_bounds: Vec<(DefId, efe_parser::BoundKind)>,
}

impl CheckOutput {
    /// What the pattern alternative at exactly `span` matches, if it is a
    /// literal, a range or a constant.
    #[must_use]
    pub fn pattern_at(&self, span: Span) -> Option<&PatternValue> {
        self.patterns
            .binary_search_by_key(&(span.start, span.end), |(s, _)| (s.start, s.end))
            .ok()
            .map(|i| &self.patterns[i].1)
    }

    /// The type of the expression whose span is exactly `span`.
    #[must_use]
    pub fn type_at(&self, span: Span) -> Option<&Ty> {
        self.types
            .binary_search_by_key(&(span.start, span.end), |(s, _)| (s.start, s.end))
            .ok()
            .map(|i| &self.types[i].1)
    }

    /// True if the value at exactly `span` is weak (see [`Self::weak`]).
    #[must_use]
    pub fn is_weak(&self, span: Span) -> bool {
        self.weak
            .binary_search_by_key(&(span.start, span.end), |s| (s.start, s.end))
            .is_ok()
    }

    /// True if checking found at least one problem.
    #[must_use]
    pub fn has_errors(&self) -> bool {
        !self.diagnostics.is_empty()
    }
}

/// Checks a parsed and resolved file.
///
/// Never panics. On a tree with `Error` nodes or unresolved names it checks
/// what it can and treats the rest as already reported; `efe check` only
/// calls it on files that parsed and resolved cleanly.
#[must_use]
pub fn check<'a>(src: &'a str, file: &File<'a>, resolved: &ResolveOutput<'a>) -> CheckOutput {
    check_file(file, checker::Checker::new(src, resolved))
}

/// Checks a source graph, reporting line and column relative to each file.
#[must_use]
pub fn check_sources<'a>(
    src: &'a str,
    file: &File<'a>,
    resolved: &ResolveOutput<'a>,
    sources: &'a Sources,
) -> CheckOutput {
    check_file(
        file,
        checker::Checker::new(src, resolved).with_sources(sources),
    )
}

fn check_file<'a>(file: &File<'a>, checker: checker::Checker<'a, '_>) -> CheckOutput {
    let out = checker.run(file);
    CheckOutput {
        types: out.types,
        diagnostics: out.errors,
        untyped_constants: out.untyped,
        constant_order: out.constant_order,
        adaptive_locals: out.adaptive,
        weak: out.weak,
        patterns: out.patterns,
        type_bounds: out.type_bounds,
    }
}

/// The text of a type, as a user would write it: `tensor[bf16; B, _, 4 * D]`,
/// `f32`, `Config`.
#[must_use]
pub fn type_text(ty: &Ty, resolved: &ResolveOutput<'_>) -> String {
    ty::ty_text(ty, &ResolvedNames(resolved))
}

struct ResolvedNames<'x, 'a>(&'x ResolveOutput<'a>);

impl Names for ResolvedNames<'_, '_> {
    fn def_name(&self, def: DefId) -> String {
        self.0
            .defs
            .get(def.0 as usize)
            .map_or_else(|| "?".to_owned(), |d| d.name.to_owned())
    }

    fn var_text(&self, _var: u32) -> String {
        "_".to_owned()
    }
}
