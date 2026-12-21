//! Selects Efe prelude bodies from the calls the resolver recorded.

use std::collections::{HashMap, HashSet};

use efe_parser::{ItemKind, Span};
use efe_resolve::{DefId, DefKind, ResolveOutput, library::Library};

/// The reachable Efe bodies in prelude declaration order. A program sees
/// the prelude through built-in declarations in its own resolution. Translate
/// those roots into library IDs, then follow only the library's resolved edges.
pub(crate) fn used_bodies(program: &ResolveOutput<'_>, library: &Library) -> Vec<Span> {
    let functions: HashMap<_, _> = library
        .resolved
        .defs
        .iter()
        .enumerate()
        .filter(|(_, def)| def.kind == DefKind::Fn)
        .map(|(i, def)| (def.name, DefId(i as u32)))
        .collect();
    let mut pending: Vec<_> = program
        .calls
        .iter()
        .map(|call| program.def(call.callee))
        .filter(|def| def.kind == DefKind::BuiltinFn)
        .filter_map(|def| functions.get(def.name).copied())
        .collect();
    if pending.is_empty() {
        return Vec::new();
    }

    let mut outgoing: HashMap<DefId, Vec<DefId>> = HashMap::new();
    for call in &library.resolved.calls {
        outgoing.entry(call.caller).or_default().push(call.callee);
    }
    let mut reached = HashSet::new();
    while let Some(def) = pending.pop() {
        if reached.insert(def) {
            pending.extend(outgoing.get(&def).into_iter().flatten().copied());
        }
    }

    library
        .parsed
        .file
        .items
        .iter()
        .filter_map(|item| {
            let ItemKind::Fn(decl) = &item.kind else {
                return None;
            };
            (decl.body.is_some()
                && functions
                    .get(decl.name.name)
                    .is_some_and(|id| reached.contains(id)))
            .then_some(item.span)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use efe_resolve::{Sources, library, resolve_library, resolve_sources};

    use super::*;
    use crate::{link_prelude, verify};

    #[test]
    fn every_efe_prelude_body_links_into_one_verified_image() {
        let library = library::library();
        let expected: Vec<_> = library
            .parsed
            .file
            .items
            .iter()
            .filter_map(|item| {
                let ItemKind::Fn(decl) = &item.kind else {
                    return None;
                };
                decl.body.as_ref().map(|_| (decl.name.name, item.span))
            })
            .collect();
        assert!(!expected.is_empty());
        let bodies: Vec<_> = expected.iter().map(|(_, span)| *span).collect();
        let module = link_prelude("fn main() {}", None, library::SOURCE, &bodies)
            .expect("every prelude body should check and lower together");
        assert!(verify(&module).is_empty(), "{:#?}", verify(&module));
        let linked: Vec<_> = module
            .functions
            .iter()
            .filter(|f| f.prelude)
            .map(|f| f.name.as_str())
            .collect();
        assert_eq!(
            linked,
            expected.iter().map(|(name, _)| *name).collect::<Vec<_>>()
        );
        let origins: Vec<_> = module
            .prelude
            .iter()
            .map(|segment| Span::new(segment.from, segment.from + segment.len))
            .collect();
        assert_eq!(origins, bodies);
    }

    #[test]
    fn an_import_reaches_transitive_prelude_calls_in_declaration_order() {
        // Today's shipped bodies have no calls to one another. Give the
        // linker a small library with a shared helper and a recursive edge.
        const PRELUDE: &str = r#"
fn contains(xs: list[i64], x: i64) -> bool { len(xs) > 0 && xs[0] == x }
fn reverse(xs: list[i64]) -> list[i64] {
    // get_or(
    print("get_or(");
    index_of (xs, 1);
    contains (xs, 0);
    xs
}
fn get_or() -> i64 { 7 }
fn index_of(xs: list[i64], x: i64) -> bool {
    if x < 0 { return index_of(xs, 0); }
    xs |> contains(x)
}
"#;
        let parsed = efe_parser::parse(PRELUDE);
        assert!(!parsed.has_errors(), "{:?}", parsed.diagnostics);
        let resolved = resolve_library(PRELUDE, &parsed.file);
        assert!(!resolved.has_errors(), "{:?}", resolved.diagnostics);
        let library = Library { parsed, resolved };

        let mut sources = Sources::default();
        sources.push(
            Some("lib".into()),
            "lib.efe".into(),
            "pub fn reorder(xs: list[i64]) -> list[i64] { xs |> reverse }",
        );
        sources.push(
            None,
            "app.efe".into(),
            r#"
import lib;
fn reverse(xs: list[i64]) -> list[i64] { xs }
fn get_or() -> i64 { 42 }
fn main() {
    let xs: list[i64] = [];
    print(lib.reorder(xs), reverse(xs), get_or());
}
"#,
        );
        let program = sources.parse();
        assert!(!program.has_errors(), "{:?}", program.diagnostics);
        let resolved = resolve_sources(sources.text(), &program.file, &sources, None);
        assert!(!resolved.has_errors(), "{:?}", resolved.diagnostics);
        let bodies = used_bodies(&resolved, &library);
        let module = link_prelude(sources.text(), Some(&sources), PRELUDE, &bodies)
            .expect("reachable helpers should check in the prelude namespace");
        assert!(verify(&module).is_empty(), "{:#?}", verify(&module));
        let linked: Vec<_> = module
            .functions
            .iter()
            .filter(|f| f.prelude)
            .map(|f| f.name.as_str())
            .collect();
        assert_eq!(linked, ["contains", "std.reverse", "index_of"]);
    }
}
