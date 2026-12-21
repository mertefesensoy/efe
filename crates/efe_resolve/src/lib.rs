//! Name resolution for `.efe` files: the third stage of the `efe` toolchain, after
//! the lexer and the parser.
//!
//! [`resolve`] connects every name in a parsed file to its declaration: each
//! name used as a value, a type or a tensor dimension, and each `self.member`.
//! It reports names that nothing declares (with a "did you mean …?" hint),
//! names used as the wrong kind of thing, and duplicate declarations.
//!
//! ```
//! let src = "let D = 512;\nfn f(x: tensor[f32; B, D]) -> tensor[f32; B, D] { x |> relu }\n";
//! let parsed = efe_parser::parse(src);
//! let resolved = efe_resolve::resolve(src, &parsed.file);
//! assert!(resolved.diagnostics.is_empty());
//!
//! // `relu` is a built-in, `D` the constant, `B` a dimension variable of `f`.
//! let kinds: Vec<_> = resolved.uses.iter().map(|u| resolved.def(u.def).kind).collect();
//! assert!(kinds.contains(&efe_resolve::DefKind::BuiltinFn));
//!
//! let typo = efe_parser::parse("fn f(W_q) { Wq }");
//! let resolved = efe_resolve::resolve("fn f(W_q) { Wq }", &typo.file);
//! assert_eq!(resolved.diagnostics[0].message, "`Wq` is not defined");
//! assert_eq!(resolved.diagnostics[0].hint.as_deref(), Some("did you mean `W_q`?"));
//! ```
//!
//! # The rules
//!
//! - **Items.** Top-level items (`fn`, `layer`, `struct`, `let` constants) share
//!   one namespace and are visible everywhere in the file, in any order.
//! - **Locals.** `let`, parameters and `for` variables are visible from the next
//!   statement to the end of their block. A `let` may shadow any earlier name, in
//!   the same block or an outer one (`let x = x |> norm;` reads the old `x`).
//! - **Duplicates.** These are errors: two items with one name, two parameters
//!   of one function, two members of one layer, two fields of one struct, and
//!   two `name:` arguments in one call.
//! - **`self`.** It may only be the first parameter of a layer method, untyped.
//!   There it names the layer, and `self.member` is checked against the layer's
//!   members. A bare member name is an error, with the hint to write `self.`.
//! - **Dimensions.** A name in a tensor shape is a top-level constant or a
//!   dimension variable. An unknown name in a function's signature or a layer
//!   member's type declares a dimension variable for that function or layer.
//!   Anywhere else (bodies, constants) it must already exist, and a struct
//!   field's must be one the struct declares (`struct Batch[B, T]`) or a
//!   constant. Names inside arithmetic (`4 * D`) resolve the same way. A
//!   parameter is never a dimension. A dimension variable reads as an integer
//!   in the body (`zeros(B, T)`), and no `let` or `for` may take its name.
//! - **Rank and dtype variables.** A function's signature declares `..S` (any
//!   number of dimensions) and capitalized names in a tensor's element slot
//!   (`tensor[E; ..S]`); a bare `E` in the signature refers to the latter.
//! - **Conversions.** A dtype called like a function converts: `f32(x)`.
//! - **Bounds.** A `where` clause (`where E: float`) bounds the function's
//!   element-type variables; each bound must name one of them, once.
//! - **The guard.** A dimension, rank or dtype variable named only once in its
//!   function or layer is an error: it relates nothing, so it is a typo or
//!   should be a wildcard (`_`, or `..` for a rank). A bound counts as a use.
//! - **Bodies.** A function without a body is an error outside the standard
//!   library ([`resolve_library`]).
//! - **Built-ins.** The prelude's names ([`prelude::functions`], mostly
//!   declared by `std/prelude.efe`, and [`prelude::TYPES`]) are visible
//!   everywhere and can be shadowed.
//! - **Not yet resolved.** Field access on anything but `self`, and named-argument
//!   labels, need the type checker.

#![forbid(unsafe_code)]
#![warn(missing_docs)]

pub mod effects;
mod error;
pub mod library;
mod lines;
pub mod prelude;
mod resolver;
mod sources;
mod suggest;

pub use error::{ResolveError, ResolveErrorKind, render_resolve_error};
/// Line and column of a byte offset, by the lexer's rules. Later stages use it
/// to position their own diagnostics.
pub use lines::LineIndex;
pub use sources::{SourceFile, SourceId, SourceLines, Sources};
/// The "did you mean" rule: the closest candidate name within the edit-distance
/// limit. Later stages use it for their own hints (a misspelt field).
pub use suggest::closest;

use efe_parser::{File, Span};

/// Index of a declaration in [`ResolveOutput::defs`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct DefId(pub u32);

/// One declaration: something a name can refer to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Def<'a> {
    /// The declared name.
    pub name: &'a str,
    /// What was declared.
    pub kind: DefKind,
    /// The name's span in the declaration, or `None` for a built-in.
    pub span: Option<Span>,
}

/// The kinds of declaration.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum DefKind {
    /// A top-level function.
    Fn,
    /// A top-level layer.
    Layer,
    /// A top-level struct.
    Struct,
    /// A top-level enum (Stage G2).
    Enum,
    /// A variant of an enum, reached as `Shape.Circle`.
    Variant {
        /// The enum.
        owner: DefId,
    },
    /// A top-level `let` constant.
    Const,
    /// A member of a layer: a `param`, a `buffer` or a method.
    Member {
        /// The layer.
        layer: DefId,
        /// Which kind of member.
        role: MemberRole,
    },
    /// A field of a struct, or of an enum's variant.
    Field {
        /// The struct, or the variant.
        owner: DefId,
    },
    /// A function parameter (other than `self`).
    Param {
        /// The function or method it belongs to.
        function: DefId,
    },
    /// The `self` parameter of a layer method.
    SelfParam {
        /// The layer `self` refers to.
        layer: DefId,
    },
    /// A `let` inside a function.
    Local {
        /// True for `let mut`.
        mutable: bool,
    },
    /// A `for` loop variable.
    LoopVar,
    /// A dimension variable: declared by its first use in a function's
    /// signature or a layer member's type, or in a struct's dimension list
    /// (`struct Batch[B, T]`).
    DimVar {
        /// The function, method, layer or struct that declares it.
        owner: DefId,
    },
    /// A rank variable, the `S` of `..S`: any number of dimensions. Declared by
    /// its first use in a function's signature.
    RankVar {
        /// The function or method whose signature declares it.
        owner: DefId,
    },
    /// A type variable, declared `[type T]` on a function, an enum or a
    /// struct (Stage G3a, decision 161).
    TypeVar {
        /// The function, enum or struct that declares it.
        owner: DefId,
    },
    /// A dtype variable, such as the `E` of `tensor[E; ..S]`: declared by its
    /// first use in the element slot of a function's signature.
    DtypeVar {
        /// The function or method whose signature declares it.
        owner: DefId,
    },
    /// A built-in function from the prelude.
    BuiltinFn,
    /// A built-in type from the prelude: `bool` or a numeric dtype.
    BuiltinType,
}

/// Which kind of layer member.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum MemberRole {
    /// `param name: type;`
    Param,
    /// `buffer name: type;`
    Buffer,
    /// A method.
    Method,
}

/// One resolved use of a name.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Use {
    /// The name's span at the use.
    pub span: Span,
    /// What it refers to.
    pub def: DefId,
    /// Where it was used.
    pub role: Role,
}

/// A call whose target is known during name resolution.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Call {
    /// The function, method, constant or layer member containing the call.
    pub caller: DefId,
    /// The resolved function, method or layer constructor.
    pub callee: DefId,
    /// The call expression, including the pipe for a bare piped callee.
    pub span: Span,
}

/// The position a name was used in.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Role {
    /// An expression. That includes a dimension variable read as an integer
    /// (`zeros(B, T)`) and a dtype called as a conversion (`f32(x)`).
    Value,
    /// An item referred to through an imported module binding.
    QualifiedValue,
    /// A type annotation, including the element slot of a tensor type.
    Type,
    /// A tensor dimension, or a rank variable (`..S`).
    Dim,
    /// The `name` in `self.name`.
    Member,
}

/// Everything one resolution produces.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResolveOutput<'a> {
    /// Every declaration. The built-ins come first, in prelude order, then the
    /// file's top-level items in source order. Then come the declarations inside
    /// them (members, fields, parameters, locals, dimension variables), in the
    /// order the walk reaches them. That is not always source order: the walk
    /// visits the right operand of a binary operator before the left one, so in
    /// `{ let a = 1; a } + { let b = 2; b }` the `b` gets the lower id. Do not
    /// rely on ids growing with position; use the spans. A [`DefId`] indexes
    /// this list.
    pub defs: Vec<Def<'a>>,
    /// Every resolved use, sorted by span start. Each name use appears at most
    /// once; a use that could not be resolved has an error instead.
    pub uses: Vec<Use>,
    /// Statically resolved calls in source order. Calls through a receiver
    /// whose type is learned later have no edge here.
    pub calls: Vec<Call>,
    /// Functions containing a `grad`. The interpreter records their entire
    /// invocation, including their callees.
    pub differentiated: Vec<DefId>,
    /// Every problem found, sorted by span start.
    pub diagnostics: Vec<ResolveError>,
    /// The standard library's enums (`Option`, `Result`; Stage G3a, decision
    /// 166), declared for this file unless it declares an item of the same
    /// name, which hides it. In prelude order. Their declarations have no
    /// span in this file; their fields' types are in
    /// [`library::library`]'s parsed file.
    pub prelude_enums: Vec<PreludeEnum>,
    /// Linkage names of items declared in imported modules.
    pub qualified_names: std::collections::HashMap<DefId, String>,
    pub(crate) visibility: std::collections::HashMap<DefId, bool>,
}

/// One of the standard library's enums, as declared for a file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PreludeEnum {
    /// Its name.
    pub name: &'static str,
    /// The enum's declaration.
    pub def: DefId,
    /// Its type parameters, in order.
    pub type_params: Vec<DefId>,
    /// Its variants, in order, each with its fields' declarations in order.
    pub variants: Vec<(DefId, Vec<DefId>)>,
}

impl<'a> ResolveOutput<'a> {
    /// Whether this declaration is a public top-level item.
    #[must_use]
    pub fn is_public(&self, id: DefId) -> bool {
        self.visibility.get(&id) == Some(&true)
    }

    /// Whether this type is declared by a private top-level item.
    #[must_use]
    pub fn is_private_type(&self, id: DefId) -> bool {
        self.visibility.get(&id) == Some(&false)
            && matches!(
                self.def(id).kind,
                DefKind::Struct | DefKind::Enum | DefKind::Layer
            )
    }

    /// The stable linkage name, qualified for imported declarations.
    #[must_use]
    pub fn item_name(&self, id: DefId) -> &str {
        self.qualified_names
            .get(&id)
            .map_or(self.def(id).name, String::as_str)
    }

    /// The target of a module-qualified value use at the given member span.
    #[must_use]
    pub fn qualified_value(&self, span: Span) -> Option<DefId> {
        self.use_at(span)
            .filter(|u| u.role == Role::QualifiedValue)
            .map(|u| u.def)
    }
    /// The declaration `id` refers to.
    ///
    /// # Panics
    ///
    /// If `id` did not come from this output.
    #[must_use]
    pub fn def(&self, id: DefId) -> &Def<'a> {
        &self.defs[id.0 as usize]
    }

    /// The resolved use whose name starts at `span.start`, if any.
    #[must_use]
    pub fn use_at(&self, span: Span) -> Option<&Use> {
        self.uses
            .binary_search_by_key(&span.start, |u| u.span.start)
            .ok()
            .and_then(|i| self.uses.get(i))
    }

    /// True if resolution found at least one problem.
    #[must_use]
    pub fn has_errors(&self) -> bool {
        !self.diagnostics.is_empty()
    }
}

/// Resolves every name in `file`, which should be the result of parsing `src`.
///
/// Never panics. `Error` nodes from parse recovery are skipped; names inside the
/// rest of the tree are still resolved. (`efe check` runs this only on files
/// that parsed cleanly, because a declaration lost to a syntax error would
/// otherwise make its uses look undefined.)
#[must_use]
pub fn resolve<'a>(src: &'a str, file: &File<'a>) -> ResolveOutput<'a> {
    resolver::Resolver::new(src, false).run(file)
}

/// Resolves the parsed items of a loaded module graph, optionally followed
/// by the prelude bodies selected by the existing linker.
#[must_use]
pub fn resolve_sources<'a>(
    src: &'a str,
    file: &File<'a>,
    sources: &'a Sources,
    prelude_from: Option<usize>,
) -> ResolveOutput<'a> {
    let mut resolver = resolver::Resolver::new(src, false);
    resolver.set_sources(sources);
    if let Some(at) = prelude_from {
        resolver.set_prelude_from(at);
    }
    resolver.run(file)
}

/// Resolves a program with the prelude's functions it calls appended from
/// byte `prelude_from` on (decision 187): those resolve against the prelude
/// and the built-ins only, never the program's items, and the program sees
/// them where it has no item of the name (decision 189).
#[must_use]
pub fn resolve_linked<'a>(src: &'a str, file: &File<'a>, prelude_from: usize) -> ResolveOutput<'a> {
    let mut r = resolver::Resolver::new(src, false);
    r.set_prelude_from(prelude_from);
    r.run(file)
}

/// Resolves a file of the standard library: like [`resolve`], but functions may
/// have no body, and the built-in functions are not in scope, since this is
/// where they are declared. [`library::library`] resolves `std/prelude.efe`
/// this way.
#[must_use]
pub fn resolve_library<'a>(src: &'a str, file: &File<'a>) -> ResolveOutput<'a> {
    resolver::Resolver::new(src, true).run(file)
}
