//! Modules whose globals are in another order, for the tests of the rule that a
//! global is computed before what needs it (decision 295).

use efe_ir::{Module, OpKind, Region};

/// `module` with its globals number `i` and `i + 1` the other way round. Each
/// `global.get` still means the global it meant.
pub fn neighbours_swapped(module: &Module, i: usize) -> Module {
    let mut m = module.clone();
    m.globals.swap(i, i + 1);
    let i = u32::try_from(i).expect("few globals");
    for f in &mut m.functions {
        renumber(&mut f.body, i, i + 1);
    }
    m
}

fn renumber(region: &mut Region, a: u32, b: u32) {
    for op in &mut region.ops {
        match &mut op.kind {
            OpKind::GlobalGet(g) if g.0 == a => g.0 = b,
            OpKind::GlobalGet(g) if g.0 == b => g.0 = a,
            OpKind::If {
                then_region,
                else_region,
                ..
            } => {
                renumber(then_region, a, b);
                renumber(else_region, a, b);
            }
            OpKind::Match { arms, .. } => {
                for arm in arms {
                    renumber(&mut arm.body, a, b);
                }
            }
            OpKind::For { body, .. } => renumber(body, a, b),
            OpKind::While { cond, body } => {
                renumber(cond, a, b);
                renumber(body, a, b);
            }
            OpKind::LogicThen { rhs, .. } => renumber(rhs, a, b),
            _ => {}
        }
    }
}
