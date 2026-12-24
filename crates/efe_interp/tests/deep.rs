//! Types are compared at any depth, without recursion (decision 308).
//!
//! The checker takes seconds for a type of 2,000 levels, and a source file can't write one. So
//! most tests here lower a small program with types of three lists, and then make those types
//! as deep as they need ([`deepen`]). The interpreter gets what it would get from the checker,
//! which `deepening_gives_what_the_checker_gives` compares.

mod common;

use common::{error, run};
use efe_check::ty::Ty;
use efe_interp::{Misfit, Options, Stop};
use efe_ir::{Module, Region};

const DEPTHS: [usize; 5] = [255, 256, 257, 258, 2000];

/// What meets a type of `n` lists of `i64`, and whether it fits. `a` is a value of that type,
/// `b` one of the same depth over `str`, and `u` hides a type.
const LISTS: [(&str, bool); 7] = [
    ("deep(1_i64, n)", true),
    ("deep(\"s\", n)", false),
    ("deep(1_i64, n - 1)", false),
    // Untyped numbers take the type.
    ("deep(1, n)", true),
    // The innermost list carries nothing.
    ("deep([], n - 1)", true),
    // An empty list carries what its line writes.
    ("{ let mut e = a; e = []; u(e) }", true),
    ("{ let mut e = b; e = []; u(e) }", false),
];

/// Where a list meets it.
const LIST_PLACES: [&str; 9] = [
    "let mut v = a; v = x;",
    "let r = same(a, x);",
    "let r = back(a, x);",
    "let t = Two(v: a, w: x);",
    "let mut t = Two(v: a, w: a); t.w = x;",
    "let l = push(push([], a), x);",
    "let l = push(push([], u(a)), x);",
    "let e = Pair.Both(v: a, w: x);",
    // A lookup by a key of the map's static type, and by one that comes in untyped.
    "let m = [a: 1]; let h = has(m, a); let g = has(m, x);",
];

/// The same for `Option`, whose `None` carries what its line writes too.
const OPTIONS: [(&str, bool); 5] = [
    ("Option.Some(v: u(a))", true),
    ("Option.Some(v: u(b))", false),
    (
        "{ let mut o = Option.Some(v: a); o = Option.None; u(o) }",
        true,
    ),
    (
        "{ let mut o = Option.Some(v: b); o = Option.None; u(o) }",
        false,
    ),
    ("Option.None", true),
];

const OPTION_PLACES: [&str; 5] = [
    "let mut v = Option.Some(v: a); v = x;",
    "let r = same(Option.Some(v: a), x);",
    "let r = back(Option.Some(v: a), x);",
    "let t = Two(v: Option.Some(v: a), w: x);",
    "let l = push(push([], Option.Some(v: a)), x);",
];

/// What every program starts with. `typed` gives a list of `lists` lists in each other.
fn head(lists: usize) -> String {
    let ty = format!("{}T{}", "list[".repeat(lists), "]".repeat(lists));
    format!(
        "\
struct Two[type T] {{ v: T; w: T; }}
enum Pair[type T] {{ Both(v: T, w: T) }}
fn u(x) -> _ {{ x }}
fn deep(x, n) -> _ {{ let mut l: _ = x; for i in 0..n {{ l = push([], l); }} l }}
fn typed[type T](x: T, n) -> {ty} {{ deep(x, n) }}
fn same[type T](a: T, b: T) -> T {{ b }}
fn back[type T](a: T, x) -> T {{ x }}
"
    )
}

/// The program that puts `value` in `place`, for types of `lists` lists. It takes their number.
fn program(lists: usize, value: &str, place: &str) -> String {
    format!(
        "{}fn main(args: list[str]) {{
    let n = parse_i64(args[0]);
    let a = typed(1_i64, n);
    let b = typed(\"s\", n);
    let x = u({value});
    {place}
    print(\"ok\", len(b));
}}
",
        head(lists)
    )
}

/// Puts `by` more lists around the items of each type of three lists or more in each other.
fn deepen(module: &Module, by: usize) -> Module {
    fn ty(t: &mut Ty, by: usize) {
        let mut lists = 0;
        let mut inner = &*t;
        while let Ty::List { args } = inner {
            lists += 1;
            inner = &args[0];
        }
        if lists >= 3 {
            for _ in 0..by {
                let args = vec![std::mem::replace(t, Ty::Unit)];
                *t = Ty::List { args };
            }
        } else if let Ty::List { args }
        | Ty::Struct { args, .. }
        | Ty::Enum { args, .. }
        | Ty::Map { args } = t
        {
            args.iter_mut().for_each(|t| ty(t, by));
        }
    }
    /// The types of the ops in inner regions are out of reach here, so none may be deep.
    fn none_inside(region: &Region) {
        for op in &region.ops {
            for inner in op.kind.regions() {
                for op in &inner.ops {
                    let mut same = op.ty.clone();
                    ty(&mut same, 1);
                    assert_eq!(same, op.ty, "a deep type in an inner region");
                }
                none_inside(inner);
            }
        }
    }
    let mut module = module.clone();
    for f in &mut module.functions {
        none_inside(&f.body);
        f.params.iter_mut().for_each(|p| ty(&mut p.ty, by));
        f.slots.iter_mut().for_each(|s| ty(&mut s.ty, by));
        f.values.iter_mut().for_each(|t| ty(t, by));
        f.body.ops.iter_mut().for_each(|op| ty(&mut op.ty, by));
        ty(&mut f.ret, by);
    }
    module
}

/// Whether the value of a program may be put in its place, for types of `n` lists: the same
/// with moves off, and with every value compared with its printed type.
fn fits(module: &Module, n: usize) -> Result<(), String> {
    let args = [n.to_string()];
    let one = |moves: bool, sound: bool| {
        let options = Options {
            moves,
            ..Options::default()
        };
        let mut out = Vec::new();
        let result = if sound {
            let (result, found, _) = efe_interp::run_sound(module, &args, &mut out, &options);
            // A list that carries nothing fits (decision 306): only its item type is unknown.
            let wrong: Vec<_> = found
                .iter()
                .filter(|m| m.misfit != Misfit::Empty)
                .map(|m| (m.misfit, &m.place))
                .collect();
            assert!(wrong.is_empty(), "{wrong:?}");
            result
        } else {
            efe_interp::run_with_args(module, &args, &mut out, &options)
        };
        match result {
            Ok(_) => {
                assert_eq!(out, b"ok 1\n");
                Ok(())
            }
            Err(Stop::Error(e)) => Err(e.message),
            Err(other) => panic!("unexpected stop: {other:?}"),
        }
    };
    let result = one(true, false);
    assert_eq!(result, one(false, false));
    assert_eq!(result, one(true, true));
    result
}

/// `f`, on a thread as large as the one `efe run` uses.
fn on_a_large_stack(f: impl FnOnce() + Send) {
    std::thread::scope(|scope| {
        std::thread::Builder::new()
            .stack_size(efe_interp::STACK_SIZE)
            .spawn_scoped(scope, f)
            .expect("spawn the thread")
            .join()
            .expect("every case is as it should be");
    });
}

/// Every value in every place, for each depth.
#[test]
fn a_wrong_type_is_refused_at_any_depth() {
    let every = |values: &[(&str, bool)], place: &str| {
        for (value, fine) in values {
            let src = program(3, value, place);
            let module = efe_ir::lower_source(&src).expect("the program checks");
            for n in DEPTHS {
                let deep = deepen(&module, n - 3);
                let result = fits(&deep, n);
                assert_eq!(result.is_ok(), *fine, "{n} levels, {result:?}: {src}");
                if let Err(e) = result {
                    let refuses = [
                        "but it is `",
                        "can't put a `",
                        "` from its ",
                        " but `",
                        "this map's keys are `",
                    ];
                    assert!(refuses.iter().any(|r| e.contains(r)), "{e}");
                }
            }
        }
    };
    let every = &every;
    std::thread::scope(|scope| {
        for places in LIST_PLACES.chunks(2) {
            scope.spawn(move || {
                on_a_large_stack(|| places.iter().for_each(|place| every(&LISTS, place)));
            });
        }
        for places in OPTION_PLACES.chunks(3) {
            scope.spawn(move || {
                on_a_large_stack(|| places.iter().for_each(|place| every(&OPTIONS, place)));
            });
        }
    });
}

/// A program with types of three lists, made deeper, is the one that the checker and the
/// lowering give for a source with the deeper types, and it verifies.
#[test]
fn deepening_gives_what_the_checker_gives() {
    // The text without the position that ends a line, as in ` @1:5..1:9`, which differs with
    // the length of the source. A name starts with `@` too, but not with a digit after it.
    let text = |module: &Module, src: &str| -> Vec<String> {
        let line = |l: &str| match l.rsplit_once(" @") {
            Some((l, at)) if at.starts_with(|c: char| c.is_ascii_digit()) => l.to_owned(),
            _ => l.to_owned(),
        };
        efe_ir::print(module, src).lines().map(line).collect()
    };
    let cases = |values: &[(&str, bool)], places: &[&str]| {
        for (value, _) in values {
            for place in places {
                let (short, long) = (program(3, value, place), program(40, value, place));
                let lower = |src: &str| efe_ir::lower_source(src).expect("the program checks");
                let deep = deepen(&lower(&short), 37);
                assert!(efe_ir::verify(&deep).is_empty(), "{short}");
                let (got, want) = (text(&deep, &short), text(&lower(&long), &long));
                assert_eq!(got, want, "{short}");
                assert!(
                    want.iter().any(|l| l.contains(&"list[".repeat(40))),
                    "{long}"
                );
            }
        }
    };
    cases(&LISTS, &LIST_PLACES);
    cases(&OPTIONS, &OPTION_PLACES);
}

/// From the source, without [`deepen`]: a function's written type of 200 lists goes around
/// one of 57.
#[test]
fn a_type_that_the_checker_makes_257_levels_deep() {
    let lists = |n: usize| format!("{}T{}", "list[".repeat(n), "]".repeat(n));
    let src = |item: &str, take: &str| {
        format!(
            "{}fn more[type T](x: T) -> {} {{ deep(x, 57) }}\n\
             fn main() {{ let a = more(typed(1_i64, 200)); let x = deep({item}, 257);\n\
             {take} print(\"ok\"); }}\n",
            head(200),
            lists(57)
        )
    };
    on_a_large_stack(|| {
        for take in ["let mut v = a; v = x;", "let r = same(a, x);"] {
            assert_eq!(run(&src("1_i64", take)), "ok\n");
            assert_eq!(run(&src("1", take)), "ok\n");
            let e = error(&src("\"s\"", take));
            assert!(
                e.contains("but it is `list[") || e.contains("from its"),
                "{e}"
            );
        }
    });
}

/// The size that a list carries is compared through 70 structs that hold each other. Past
/// 65 of them it wasn't.
#[test]
fn a_size_is_compared_through_any_number_of_structs() {
    let mut structs = String::from("struct S0[N] { l: list[tensor[f32; N]]; }\n");
    let mut value = String::from("S0(l: sized(n))");
    for i in 1..70 {
        structs.push_str(&format!("struct S{i}[N] {{ s: S{}[N]; }}\n", i - 1));
        value = format!("S{i}(s: {value})");
    }
    let program = |call: &str| {
        format!(
            "fn u(x) -> _ {{ x }}\nfn sized(n) -> _ {{ push(u([]), ones(n)) }}\n{structs}\
             fn build(n: i64) -> S69[_] {{ {value} }}\n\
             fn take(s: S69[3]) {{ print(\"took\"); }}\nfn main() {{ {call} }}\n"
        )
    };
    assert_eq!(run(&program("take(build(3));")), "took\n");
    for call in ["take(build(4));", "take(u(build(4)));"] {
        let e = error(&program(call));
        assert!(e.contains("should be `S69[3]`, but it is `S69[4]`"), "{e}");
    }
}

/// Values a million levels deep, or fewer where a debug build would take minutes. Each pair
/// joins, converts or is refused, and none of it recurses.
#[test]
fn a_value_of_any_depth_needs_no_recursion() {
    let n = if cfg!(debug_assertions) {
        200_000
    } else {
        1_000_000
    };
    let head = format!(
        "\
struct Two[type T] {{ v: T; w: T; }}
fn u(x) -> _ {{ x }}
fn deep(x) -> _ {{ let mut l: _ = x; for i in 0..{n} {{ l = push([], l); }} l }}
fn same[type T](a: T, b: T) -> T {{ b }}
fn back[type T](a: T, x) -> T {{ x }}
fn two(a, b) -> i64 {{ let l = push(push([], a), b); len(l) + len(l[1]) }}
fn key(k) -> _ {{ let mut m = u([:]); m[k] = 3; m }}
"
    );
    let fine = [
        "let a = deep(\"x\"); let b = deep(\"x\"); print(two(a, b), a == b);",
        "let a = deep(1_u8); let b = deep(1); print(two(a, b), a == b);",
        "let a = deep(1); let b = deep(1_u8); print(two(a, b), a == b);",
        "print(two(deep(u([])), deep(push([], 1_u8))), u([]) == u([]));",
        "print(two(deep(ones(2)), deep(ones(3))), true);",
        "let a = deep(1_u8); let b = deep(1); print(len(same(a, b)) + len(back(a, b)) + 1, true);",
        "let t = Two(v: deep(1_u8), w: deep(1)); print(len(t.v) + len(t.w) + 1, t.v == t.w);",
        "let m = key(deep(1_u8)); print(m[deep(1)], !has(m, deep(2)));",
        "let m = key(deep(1)); print(m[deep(1_u8)], !has(m, deep(2_u8)));",
    ];
    let refused = "let a = deep(\"x\"); let b = deep(1_u8); print(two(a, b));";
    std::thread::scope(|scope| {
        for part in fine.chunks(3) {
            let head = &head;
            scope.spawn(move || {
                for body in part {
                    let out = run(&format!("{head}fn main() {{ {body} }}\n"));
                    assert_eq!(out, "3 true\n", "{body}");
                }
            });
        }
        let e = error(&format!("{head}fn main() {{ {refused} }}\n"));
        assert!(e.contains("can't put a `list[list["), "{e}");
    });
}
