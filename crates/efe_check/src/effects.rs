//! Static checks for file effects along the resolver's call graph.

use std::collections::{HashMap, HashSet};
use std::sync::LazyLock;

use efe_resolve::effects::{FileEffectContext, is_file_io};
use efe_resolve::{DefId, DefKind, MemberRole, ResolveOutput, library};

use crate::checker::Checker;
use crate::error::CheckErrorKind;

impl Checker<'_, '_> {
    pub(crate) fn check_file_effects(&mut self) {
        static PRELUDE: LazyLock<HashSet<&'static str>> = LazyLock::new(|| {
            let resolved = &library::library().resolved;
            file_callers(resolved, |def| {
                def.kind == DefKind::Fn && is_file_io(def.name)
            })
            .into_iter()
            .map(|id| resolved.def(id).name)
            .collect()
        });
        let effectful = file_callers(self.res, |def| {
            def.kind == DefKind::BuiltinFn && (is_file_io(def.name) || PRELUDE.contains(def.name))
        });
        if effectful.is_empty() {
            return;
        }
        let differentiated: HashSet<_> = self.res.differentiated.iter().copied().collect();
        for call in &self.res.calls {
            if !effectful.contains(&call.callee) {
                continue;
            }
            let context = if self.res.def(call.caller).kind == DefKind::Const {
                FileEffectContext::ModuleInitializer
            } else if differentiated.contains(&call.caller) {
                FileEffectContext::Differentiated
            } else {
                continue;
            };
            self.error(
                CheckErrorKind::FileEffect,
                call.span,
                context.message().to_owned(),
                None,
                context.hint().map(str::to_owned),
            );
        }
    }
}

/// Walks backwards from file operations, marking each caller only once.
/// Constructing a layer can run the initializers declared on its members.
fn file_callers(
    res: &ResolveOutput<'_>,
    is_root: impl Fn(&efe_resolve::Def<'_>) -> bool,
) -> HashSet<DefId> {
    let mut pending: Vec<_> = res
        .calls
        .iter()
        .map(|call| call.callee)
        .filter(|&id| is_root(res.def(id)))
        .collect();
    if pending.is_empty() {
        return HashSet::new();
    }
    let mut incoming: HashMap<DefId, Vec<DefId>> = HashMap::new();
    for call in &res.calls {
        incoming.entry(call.callee).or_default().push(call.caller);
    }
    let mut reached = HashSet::new();
    while let Some(id) = pending.pop() {
        if reached.insert(id) {
            pending.extend(incoming.get(&id).into_iter().flatten().copied());
            if let DefKind::Member {
                layer,
                role: MemberRole::Param | MemberRole::Buffer,
            } = res.def(id).kind
            {
                pending.push(layer);
            }
        }
    }
    reached
}
