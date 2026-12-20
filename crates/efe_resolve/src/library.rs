//! The standard library: `std/prelude.efe`, the built-in functions written in
//! Efe itself.
//!
//! The file is compiled into the toolchain, then parsed and resolved once, the
//! first time anything asks for it. Its function names become the prelude's
//! built-ins (see [`crate::prelude::functions`]), and the type checker reads
//! their signatures from here. A test asserts the file parses and resolves with
//! no diagnostics; if it ever didn't, the library would still load with what
//! parsed, and nothing panics.

use std::sync::LazyLock;

use efe_parser::{ItemKind, ParseOutput, parse};

use crate::{ResolveOutput, resolver::Resolver};

/// The text of `std/prelude.efe`.
pub const SOURCE: &str = include_str!("../../../std/prelude.efe");

/// The standard library, parsed and resolved.
#[derive(Debug)]
pub struct Library {
    /// The parsed file, including signatures and functions written in Efe.
    pub parsed: ParseOutput<'static>,
    /// Its names, resolved in library mode (see [`crate::resolve_library`]).
    pub resolved: ResolveOutput<'static>,
}

impl Library {
    /// The names of the functions the library declares, in source order.
    pub fn function_names(&self) -> impl Iterator<Item = &'static str> + '_ {
        self.parsed
            .file
            .items
            .iter()
            .filter_map(|item| match &item.kind {
                ItemKind::Fn(decl) => Some(decl.name.name),
                _ => None,
            })
    }
}

/// The standard library, loaded on first use.
#[must_use]
pub fn library() -> &'static Library {
    static LIBRARY: LazyLock<Library> = LazyLock::new(|| {
        let parsed = parse(SOURCE);
        let resolved = Resolver::new(SOURCE, true).run(&parsed.file);
        Library { parsed, resolved }
    });
    &LIBRARY
}
