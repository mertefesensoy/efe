//! Who holds what, at every op (`compiler/backend/hold.efe`): the steps that the backend chooses, and a
//! checker in `backend_common/steps.rs` that goes every way through a function without knowing what is held.

mod backend_common;

use std::path::Path;

use backend_common::held;
use backend_common::steps::{Seen, annotated, check, mistakes, read, steps};
use backend_common::texts::tool;
use backend_common::{compile, file, golden, ir, program, repository, results, text};

/// The IR of each file of the seed's tests, of the examples, and of the programs of the backend's tests.
fn corpus() -> Vec<(String, String)> {
    let mut out = Vec::new();
    let name = |path: &Path| path.display().to_string();
    for part in ["programs", "modules", "snapshots"] {
        let folder = repository().join("crates/efe_ir/tests").join(part);
        for entry in std::fs::read_dir(folder).expect("a folder") {
            let path = entry.expect("an entry").path();
            if path.extension().is_some_and(|e| e == "ir") {
                out.push((name(&path), text(&path)));
            }
        }
    }
    for folder in [repository().join("examples"), file("")] {
        for entry in std::fs::read_dir(folder).expect("a folder") {
            let path = entry.expect("an entry").path();
            if path.extension().is_some_and(|e| e == "efe") {
                let src = text(&path);
                // One that is a module of another program, or has modules, stays out.
                if src.contains("\nfn main(") && !src.contains("\nimport ") {
                    out.push((name(&path), program(&src).ir));
                }
            }
        }
    }
    out.sort();
    out
}

/// Checks the steps of every function, and gives what was seen. With `wrong`, each single mistake in them
/// has to be noticed too.
fn all_right(files: &[(String, String)], wrong: bool) -> Seen {
    let args: Vec<String> = files.iter().map(|f| f.1.clone()).collect();
    let printed = results(&tool("steps"), &args);
    assert_eq!(printed.len(), files.len());
    let mut seen = Seen::default();
    for ((name, ir), printed) in files.iter().zip(&printed) {
        let functions = read(ir);
        let chosen = steps(ir, printed);
        assert_eq!(functions.len(), chosen.len(), "{name}");
        for (f, s) in functions.iter().zip(&chosen) {
            seen.add(check(f, s).unwrap_or_else(|why| panic!("{name}: {why}")));
            if wrong {
                for (what, s) in mistakes(s) {
                    assert!(check(f, &s).is_err(), "{name}: {what}");
                }
            }
        }
    }
    println!("{seen:?}");
    seen
}

#[test]
#[cfg_attr(debug_assertions, ignore = "slow in debug, CI runs it in release")]
fn nothing_is_left_or_dropped_twice() {
    let files = corpus();
    assert!(files.len() > 55, "only {} files", files.len());
    let seen = all_right(&files, true);
    assert!(seen.functions > 300, "{seen:?}");
    assert!(seen.moves > 300, "{seen:?}");
    assert!(seen.copies > 50, "{seen:?}");
    assert!(seen.borrows > 300, "{seen:?}");
    assert!(seen.drops > 300, "{seen:?}");
}

/// The random programs of `backend_run_held.rs`, which have some forms that nobody writes often: a variable that changes
/// inside an expression that has read it, a `return` inside an operand, and recursion.
#[test]
#[cfg_attr(debug_assertions, ignore = "slow in debug, CI runs it in release")]
fn the_steps_of_random_programs() {
    let of = |seed: u64| {
        let src = held::source(seed) + "fn which() -> i64 { 0 }\n";
        (format!("seed {seed}"), program(&src).ir)
    };
    let files: Vec<(String, String)> = (1..=12).map(of).collect();
    let seen = all_right(&files[..2], true);
    assert!(seen.functions >= 2 * held::CASES, "{seen:?}");
    all_right(&files[2..], false);
}

/// The compiler itself has more loops, matches and early returns than all the other files.
#[test]
#[cfg_attr(debug_assertions, ignore = "slow in debug, CI runs it in release")]
fn the_compiler_s_own_functions() {
    let folder = repository().join("compiler");
    let read = |path: &str| text(&folder.join(path));
    let entry = read("build.efe");
    let seen = all_right(&[("build.efe".to_owned(), ir(&entry, &read))], false);
    assert!(seen.functions > 700, "{seen:?}");
    assert!(seen.copies > 1000, "{seen:?}");
}

/// The steps of one small function for each rule.
#[test]
#[cfg_attr(debug_assertions, ignore = "slow in debug, CI runs it in release")]
fn the_steps_of_each_rule() {
    let ir = program(&text(&file("holds.efe"))).ir;
    let printed = results(&tool("steps"), std::slice::from_ref(&ir)).remove(0);
    golden("holds.txt", &annotated(&ir, &steps(&ir, &printed)));
}

/// The checker makes no such line, but somebody may write one. What is in the home then would be taken for the
/// address of an object.
#[test]
#[cfg_attr(debug_assertions, ignore = "slow in debug, CI runs it in release")]
fn a_variable_that_is_read_before_it_is_set() {
    let src = "fn f(a: str) -> str {\n    let mut s = a;\n    print(s);\n    s = a;\n    s\n}\nfn main() { print(f(\"b\")); }\n";
    let mut p = program(src);
    let old = "  local.set $s, %a @2:5..2:19\n";
    assert_eq!(p.ir.matches(old).count(), 1, "{}", p.ir);
    p.ir = p.ir.replace(old, "");
    let printed = results(&tool("steps"), std::slice::from_ref(&p.ir)).remove(0);
    let why = check(&read(&p.ir)[0], &steps(&p.ir, &printed)[0]);
    assert_eq!(
        why,
        Err("f: a variable is read before it is set".to_owned())
    );
    let want = "error: main.efe:1:1: the native backend can't compile a variable that may be read before it is set";
    assert_eq!(compile(&[p]).remove(0), want);
}

/// The `yield` of an `and_then` drops the left side if nothing reads it later, and that code would stand behind a jump.
/// `facts.efe` refuses an `and_then` before, but whoever covers it has to notice this too.
#[test]
#[cfg_attr(debug_assertions, ignore = "slow in debug, CI runs it in release")]
fn nothing_is_dropped_behind_a_jump() {
    let src = "fn both(a, b) -> _ { a && b }\nfn one(a: str, c: bool) -> str { if c { a } else { a + \"b\" } }\nfn main() { print(one(\"a\", true)); }\n";
    let ir = program(src).ir;
    let got = results(&tool("problems"), std::slice::from_ref(&ir)).remove(0);
    let why = "the native backend can't compile an op that leaves its region and then has something to drop";
    assert_eq!(got, format!("both: {why}\none: \nmain: \n"), "{ir}");
}
