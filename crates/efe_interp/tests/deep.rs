//! Types are compared at any depth, without recursion (decision 308).
//!
//! The values are lists in lists. A written type may be about 256 levels deep, so the deeper
//! ones come from functions that each put 200 lists around what they are given.

mod common;

use common::{error, run};
use efe_interp::{Misfit, Options, Stop};

const DEPTHS: [usize; 5] = [255, 256, 257, 258, 2000];

/// What meets a type of `N` lists of `i64`, and whether it fits. `a` is a value of that type,
/// `b` one of the same depth over `str`, and `u` hides a type.
const LISTS: [(&str, bool); 7] = [
    ("deep(1_i64, N)", true),
    ("deep(\"s\", N)", false),
    ("deep(1_i64, N - 1)", false),
    // Untyped numbers take the type.
    ("deep(1, N)", true),
    // The innermost list carries nothing.
    ("deep([], N - 1)", true),
    // An empty list carries what its line writes.
    ("{ let mut e = a; e = []; u(e) }", true),
    ("{ let mut e = b; e = []; u(e) }", false),
];

/// Where a list meets it.
const LIST_PLACES: [&str; 8] = [
    "let mut v = a; v = x;",
    "let r = same(a, x);",
    "let r = back(a, x);",
    "let t = Two(v: a, w: x);",
    "let mut t = Two(v: a, w: a); t.w = x;",
    "let l = push(push([], a), x);",
    "let l = push(push([], u(a)), x);",
    "let e = Pair.Both(v: a, w: x);",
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

/// One program with every value and every place for types of `n` lists. Its arguments choose.
fn all(n: usize) -> efe_ir::Module {
    let list = |k: usize, of: &str| format!("{}{of}{}", "list[".repeat(k), "]".repeat(k));
    let (times, rest) = ((n - 1) / 200, (n - 1) % 200 + 1);
    let typed = |x: &str| format!("rest({}{x}{})", "more(".repeat(times), ")".repeat(times));
    let arms = |of: &mut dyn Iterator<Item = &str>| -> String {
        let arm = |(i, x): (usize, &str)| format!("        {i} => {x},\n");
        of.enumerate().map(arm).collect()
    };
    let values = LISTS.iter().chain(&OPTIONS).map(|(x, _)| *x);
    let places: Vec<String> = LIST_PLACES
        .iter()
        .chain(&OPTION_PLACES)
        .map(|x| format!("{{ {x} print(\"ok\"); }}"))
        .collect();
    let src = format!(
        "\
let N = {n};
struct Two[type T] {{ v: T; w: T; }}
enum Pair[type T] {{ Both(v: T, w: T) }}
fn u(x) -> _ {{ x }}
fn deep(x, n) -> _ {{ let mut l: _ = x; for i in 0..n {{ l = push([], l); }} l }}
fn more[type T](x: T) -> {} {{ deep(x, 200) }}
fn rest[type T](x: T) -> {} {{ deep(x, {rest}) }}
fn same[type T](a: T, b: T) -> T {{ b }}
fn back[type T](a: T, x) -> T {{ x }}
fn main(args: list[str]) {{
    let a = {};
    let b = {};
    let x = match parse_i64(args[0]) {{
{}        _ => u(0),
    }};
    match parse_i64(args[1]) {{
{}        _ => {{}},
    }}
}}
",
        list(200, "T"),
        list(rest, "T"),
        typed("1_i64"),
        typed("\"s\""),
        arms(&mut values.into_iter()),
        arms(&mut places.iter().map(String::as_str)),
    );
    efe_ir::lower_source(&src).expect("the program checks")
}

/// Whether value `x` may be put in place `at`: the same with moves off, and with every value
/// compared with its printed type.
fn fits(program: &efe_ir::Module, x: usize, at: usize) -> Result<(), String> {
    let args = [x, at].map(|n| n.to_string());
    let one = |moves: bool, sound: bool| {
        let options = Options {
            moves,
            ..Options::default()
        };
        let mut out = Vec::new();
        let result = if sound {
            let (result, found, _) = efe_interp::run_sound(program, &args, &mut out, &options);
            // A list that carries nothing fits (decision 306): only its item type is unknown.
            let wrong: Vec<_> = found
                .iter()
                .filter(|m| m.misfit != Misfit::Empty)
                .map(|m| (m.misfit, &m.place))
                .collect();
            assert!(wrong.is_empty(), "value {x}, place {at}: {wrong:?}");
            result
        } else {
            efe_interp::run_with_args(program, &args, &mut out, &options)
        };
        match result {
            Ok(_) => {
                assert_eq!(out, b"ok\n");
                Ok(())
            }
            Err(Stop::Error(e)) => Err(e.message),
            Err(other) => panic!("unexpected stop: {other:?}"),
        }
    };
    let result = one(true, false);
    assert_eq!(result, one(false, false), "value {x}, place {at}");
    assert_eq!(result, one(true, true), "value {x}, place {at}");
    result
}

/// Checks every value in every place for types of `n` lists.
fn every_place(n: usize) {
    let program = all(n);
    let check = |x: usize, at: usize, fine: bool| {
        let result = fits(&program, x, at);
        assert_eq!(
            result.is_ok(),
            fine,
            "{n} levels, value {x}, place {at}: {result:?}"
        );
        if let Err(e) = result {
            let refuses = ["but it is `", "can't put a `", "` from its ", " but `"];
            assert!(refuses.iter().any(|r| e.contains(r)), "{e}");
        }
    };
    for (x, (_, fine)) in LISTS.iter().enumerate() {
        for at in 0..LIST_PLACES.len() {
            check(x, at, *fine);
        }
    }
    for (x, (_, fine)) in OPTIONS.iter().enumerate() {
        for at in 0..OPTION_PLACES.len() {
            check(LISTS.len() + x, LIST_PLACES.len() + at, *fine);
        }
    }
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

#[test]
fn a_wrong_type_is_refused_at_any_depth() {
    std::thread::scope(|scope| {
        for n in DEPTHS {
            scope.spawn(move || on_a_large_stack(|| every_place(n)));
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
