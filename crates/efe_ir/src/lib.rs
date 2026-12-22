//! The intermediate representation (IR) of `.efe` programs: the fifth stage
//! of the `efe` toolchain, after the lexer, the parser, name resolution and
//! type checking.
//!
//! [`lower`] turns a checked file into a [`Module`]: SSA values with
//! structured control flow, like MLIR's `scf` dialect. [`verify`] checks its
//! structural rules, and [`print()`] gives its text form, which `efe ir`
//! prints.
//!
//! ```
//! let src = "fn double(x: tensor[f32; N]) -> tensor[f32; N] { x * 2.0 }\n";
//! let module = efe_ir::lower_source(src).expect("checks clean");
//! assert!(efe_ir::verify(&module).is_empty());
//! let text = efe_ir::print(&module, src);
//! assert!(text.contains("%0 = const 2.0 : f32 @1:54..1:57"));
//! assert!(text.contains("%1 = mul %x, %0 : tensor[f32; N] @1:50..1:57"));
//! ```
//!
//! # The IR
//!
//! - **Functions stay functions.** A layer's methods are functions named
//!   `Layer.method` whose first parameter is `self`; each member initializer
//!   is a function `Layer.init.member` of the layer's sizes it reads; each
//!   constant's value is computed by a function `NAME.init`.
//! - **Every op defines one value,** with a type (the checker's [`Ty`], sizes
//!   kept symbolic, unknowns allowed) and the span of the source it came
//!   from. Ops with no meaningful value define a `()` value.
//! - **`let mut` variables live in slots,** read with `local.get` and written
//!   with `local.set`. Everything else is SSA.
//! - **Control flow is structured:** `if` (with a value, yielded by both
//!   regions), `for` over a range, `while` with a condition region. `return`
//!   ends any region and leaves the function.
//! - **Tensors, structs and layers are values.** `x[i] = v` lowers to an
//!   `index_set` that gives the new tensor, then `local.set`.
//!
//! # What lowering removes
//!
//! - `x |> f(a)` is `f(x, a)`; named arguments are put in parameter order.
//! - An `if` used as a value yields from its regions; a block's tail is its
//!   value; a body's tail is returned.
//! - `L(member: v)` builds a layer from the given members and calls the
//!   initializers of the rest, with the layer's sizes read from the members
//!   given. `model - lr * g` and `norm(model)` expand member by member.
//! - A scalar `a && b` becomes an `if`, so `b` runs only when needed.
//! - A size read as a number (`zeros(B, T)`) reads the dimension of the
//!   argument that binds it (`dim %x, 0`).
//!
//! [`Ty`]: efe_check::ty::Ty

#![forbid(unsafe_code)]
#![warn(missing_docs)]

pub mod ir;
mod lower;
mod prelude;
mod print;
mod types;
mod verify;

pub use ir::*;
pub use verify::VerifyError;

use efe_check::CheckOutput;
use efe_parser::File;
use efe_resolve::ResolveOutput;

/// Lowers a parsed, resolved and checked file.
///
/// Call it only on a file with no diagnostics from any stage: lowering
/// relies on what they guarantee. Never panics; on a file with errors it
/// lowers what it can.
#[must_use]
pub fn lower<'a>(
    src: &'a str,
    file: &File<'a>,
    resolved: &ResolveOutput<'a>,
    checked: &CheckOutput,
) -> Module {
    lower::lower_file(src, file, resolved, checked)
}

/// Every structural rule `module` breaks (see the `verify` module's
/// documentation); empty for a module [`lower`] made from a clean file.
#[must_use]
pub fn verify(module: &Module) -> Vec<VerifyError> {
    verify::verify(module)
}

/// The first line of every IR text, without its line break (decisions 233
/// and 238). A reader rejects text that does not start with it.
pub const HEADER: &str = "efe-ir 1";

/// The text form of `module`; `src` is the source it was lowered from, for
/// the `@line:col` positions. It starts with [`HEADER`].
#[must_use]
pub fn print(module: &Module, src: &str) -> String {
    print::print(module, src, None)
}

/// Prints a module graph with stable, file-relative source positions.
#[must_use]
pub fn print_sources(module: &Module, sources: &efe_resolve::Sources) -> String {
    print::print(module, sources.text(), Some(sources))
}

/// Parses, resolves and checks `src`, and lowers it if every stage was
/// clean; `None` otherwise. The test suites of the earlier stages call this
/// on every program they check.
#[must_use]
pub fn lower_source(src: &str) -> Option<Module> {
    let parsed = efe_parser::parse(src);
    if !parsed.diagnostics.is_empty() {
        return None;
    }
    let resolved = efe_resolve::resolve(src, &parsed.file);
    if resolved.has_errors() {
        return None;
    }
    let checked = efe_check::check(src, &parsed.file, &resolved);
    if checked.has_errors() {
        return None;
    }
    lower_linked(src, &parsed.file, &resolved, &checked, None)
}

/// Lowers a checked source graph, linking the existing Efe prelude bodies
/// used by its files.
#[must_use]
pub fn lower_sources<'a>(
    sources: &'a efe_resolve::Sources,
    file: &File<'a>,
    resolved: &ResolveOutput<'a>,
    checked: &CheckOutput,
) -> Option<Module> {
    lower_linked(sources.text(), file, resolved, checked, Some(sources))
}

fn lower_linked<'a>(
    src: &'a str,
    file: &File<'a>,
    resolved: &ResolveOutput<'a>,
    checked: &CheckOutput,
    sources: Option<&efe_resolve::Sources>,
) -> Option<Module> {
    let bodies = prelude::used_bodies(resolved, efe_resolve::library::library());
    if bodies.is_empty() {
        return Some(lower(src, file, resolved, checked));
    }
    link_prelude(src, sources, efe_resolve::library::SOURCE, &bodies)
}

/// Appends the selected functions' text so the program's spans stay fixed
/// (decision 187). `bodies` holds item spans in prelude declaration order.
fn link_prelude(
    src: &str,
    sources: Option<&efe_resolve::Sources>,
    prelude_src: &str,
    bodies: &[efe_parser::Span],
) -> Option<Module> {
    let mut combined = src.to_owned();
    let mut segments = Vec::with_capacity(bodies.len());
    for body in bodies {
        combined.push_str("\n\n");
        let text = &prelude_src[body.range()];
        segments.push(PreludeSegment {
            at: combined.len(),
            from: body.start,
            len: text.len(),
        });
        combined.push_str(text);
    }
    combined.push('\n');
    let parsed = match sources {
        Some(sources) => sources.parse_with_suffix(&combined),
        None => efe_parser::parse(&combined),
    };
    if !parsed.diagnostics.is_empty() {
        return None;
    }
    // The appended functions see only the prelude (decision 189).
    let resolved = match sources {
        Some(sources) => {
            efe_resolve::resolve_sources(&combined, &parsed.file, sources, Some(src.len()))
        }
        None => efe_resolve::resolve_linked(&combined, &parsed.file, src.len()),
    };
    if resolved.has_errors() {
        return None;
    }
    let checked = match sources {
        Some(sources) => efe_check::check_sources(&combined, &parsed.file, &resolved, sources),
        None => efe_check::check(&combined, &parsed.file, &resolved),
    };
    if checked.has_errors() {
        return None;
    }
    let mut module = lower(&combined, &parsed.file, &resolved, &checked);
    for f in &mut module.functions {
        f.prelude = PreludeSegment::map(&segments, f.span.start).is_some();
    }
    module.prelude = segments;
    Some(module)
}
