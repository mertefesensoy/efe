//! A lookup in a map refuses every key that a write would refuse, whether or not the map
//! holds an equal number (decision 305, F16 of the freeze list). Typed code finds these
//! while compiling, so each program here hides its types.

mod common;

use std::sync::atomic::{AtomicUsize, Ordering};

use common::run;
use efe_interp::{Options, Stop};

const HEAD: &str = "\
fn u(x) -> _ { x }
fn none_i() -> Option[i64] { Option.None }
fn none_s() -> Option[str] { Option.None }
struct P { a: i64; b: bool; }
struct Q { a: i64; b: bool; }
struct Box[type T] { v: T; }
enum E { A, B(n: u8), C(l: list[i64]) }
enum Two[type A, type B] { L(a: A), R(b: B), N }
fn ask[type K, type V](m: map[K, V], k: K) -> bool where K: key { has(m, k) }
fn untyped(a, b) -> _ { let mut m = u([:]); m[a] = 1; m[b] = 2; m }
";

/// Maps with one or two entries, or none, of every kind of key.
const MAPS: [&str; 24] = [
    "u([:])",
    "u([1_u8: 1])",
    "u([1: 1, -1: 2])",
    "u([1_i4: 1])",
    "u([18446744073709551615_u64: 1])",
    "u([true: 1])",
    "u([\"a\": 1, \"\": 2])",
    "u([Option.Some(v: 1): 1, none_i(): 2])",
    "u([Option.Some(v: 1_u8): 1])",
    "u([Option.Some(v: \"a\"): 1, none_s(): 2])",
    "u([push([], 1): 1, push([], 1)[0..0]: 2])",
    "u([push([], 1_u8): 1, push([], 1_u8)[0..0]: 2])",
    "u([P(a: 1, b: true): 1])",
    "u([Box(v: 1): 1])",
    "u([Box(v: push([], 1_u8)[0..0]): 1])",
    "u([E.A: 1, E.B(n: 1): 2, E.C(l: []): 3])",
    // Numbers without a type, which a typed key settles.
    "untyped(1, 2)",
    "untyped(1, 300)",
    "untyped(1, -1)",
    "untyped(Option.Some(v: u(1)), Option.Some(v: u(300)))",
    "untyped(push([], u(1)), push([], u(-1)))",
    "u([u([]): 1])",
    // Their type says nothing about one argument.
    "u([Result.Ok(v: 1): 1])",
    "u([push([], Two.L(a: 1)): 1, push([], Two.N): 2])",
];

/// Keys of every kind, some equal to one above in their first number only.
const KEYS: [&str; 58] = [
    "1_i4",
    "1_i8",
    "1_u8",
    "1_i32",
    "1_i64",
    "2_i64",
    "18446744073709551615_u64",
    "-1_i64",
    "1",
    "2",
    "300",
    "-1",
    "1.0",
    "1.5",
    "1.0_f64",
    "0.0 / 0.0",
    "true",
    "false",
    "\"a\"",
    "\"\"",
    "zeros(0)",
    "u8(zeros(0))",
    "ones(2, 3)",
    "u8([1])",
    "i64([1, 2])",
    "Option.Some(v: 1)",
    "Option.Some(v: 1_i64)",
    "Option.Some(v: 1_u8)",
    "Option.Some(v: 1.5)",
    "Option.Some(v: \"a\")",
    "Option.Some(v: u(1))",
    "Option.Some(v: u(300))",
    "none_i()",
    "none_s()",
    "Option.None",
    "push([], u(1))",
    "push([], u(300))",
    "push([], u(1.5))",
    "push([], 1_i64)",
    "push([], 1_u8)",
    "push([], 1.5)",
    "push([], 1_i64)[0..0]",
    "push([], 1_u8)[0..0]",
    "u([])",
    "P(a: 1, b: true)",
    "Q(a: 1, b: true)",
    "Box(v: 1_u8)",
    "Box(v: push([], 1_i64)[0..0])",
    "E.C(l: [])",
    "u([1: 1])",
    // Nothing says one of the type arguments. A float inside is still a float.
    "Result.Ok(v: 1.5)",
    "Result.Err(e: 1.5)",
    "Two.L(a: 1.5)",
    "Two.R(b: 1.5)",
    "push([], Two.L(a: 1.5))",
    "Result.Ok(v: 1)",
    "Two.L(a: 1)",
    "push([], Two.N)",
];

/// The ways to ask a map for a key. Each prints whether the map has it.
const ASK: [&str; 7] = [
    "print(has(m, k));",
    "match get(m, k) { Option.Some(v: _) => print(true), Option.None => print(false), }",
    "let v = m[k]; print(true);",
    "let n = len(m); m = remove(m, k); print(len(m) == n - 1);",
    // Reads the value in place.
    "m[k] = m[k] + 1; print(true);",
    // Calls, which compare the types of their arguments first: the second reads the value in
    // place of its call. So an untyped integer that doesn't fit is an error here.
    "print(ask(m, k));",
    "let n = len(m); m[k] = get_or(m, k, 0) + 1; print(len(m) == n);",
];

/// How many of [`ASK`] aren't calls.
const DIRECT: usize = 5;

/// Prints whether the map had the key, too.
const WRITE: &str = "let n = len(m); m[k] = 9; print(len(m) == n);";

/// One program with every map, key and operation. Its arguments choose.
fn all() -> efe_ir::Module {
    let arms = |of: &[&str]| -> String {
        let arm = |(i, x): (usize, &&str)| format!("        {i} => u({x}),\n");
        of.iter().enumerate().map(arm).collect()
    };
    let ops: String = [WRITE]
        .iter()
        .chain(&ASK)
        .enumerate()
        .map(|(i, op)| format!("        {i} => {{ {op} }},\n"))
        .collect();
    let src = format!(
        "{HEAD}fn map_of(i: i64) -> _ {{\n    match i {{\n{}        _ => 0,\n    }}\n}}
fn key_of(i: i64) -> _ {{\n    match i {{\n{}        _ => 0,\n    }}\n}}
fn main(args: list[str]) {{
    let mut m = map_of(parse_i64(args[0]));
    let k = key_of(parse_i64(args[1]));
    match parse_i64(args[2]) {{\n{ops}        _ => {{}},\n    }}
}}
",
        arms(&MAPS),
        arms(&KEYS),
    );
    efe_ir::lower_source(&src).expect("the program checks")
}

/// Whether map `m` has key `k`, by operation `op`, or the error.
fn asked(all: &efe_ir::Module, m: usize, k: usize, op: usize, moves: bool) -> Result<bool, String> {
    let options = Options {
        moves,
        ..Options::default()
    };
    let mut out = Vec::new();
    let args = [m, k, op].map(|n| n.to_string());
    match efe_interp::run_with_args(all, &args, &mut out, &options) {
        Ok(_) => Ok(out == b"true\n"),
        Err(Stop::Error(e)) if e.message.contains("isn't in this map") => Ok(false),
        Err(Stop::Error(e)) => Err(e.message),
        Err(other) => panic!("unexpected stop: {other:?}"),
    }
}

/// Every map with every key: a lookup finds the key, misses it or refuses it as a write
/// replaces a value, adds an entry or is an error. The one exception is an untyped integer
/// that the map's keys can't hold: the map doesn't have it.
#[test]
fn a_lookup_refuses_what_a_write_refuses() {
    let program = all();
    let next = AtomicUsize::new(0);
    let worker = || {
        let mut seen = [0; 4];
        loop {
            let m = next.fetch_add(1, Ordering::Relaxed);
            let Some(map) = MAPS.get(m) else {
                return seen;
            };
            for (k, key) in KEYS.iter().enumerate() {
                let kinds = one_pair(&program, (m, map), (k, key));
                seen.iter_mut().zip(kinds).for_each(|(n, k)| *n += k);
            }
        }
    };
    let seen = std::thread::scope(|scope| {
        let workers: Vec<_> = (0..4).map(|_| scope.spawn(worker)).collect();
        workers.into_iter().fold([0; 4], |mut all, w| {
            let one = w.join().expect("every pair agrees");
            all.iter_mut().zip(one).for_each(|(n, k)| *n += k);
            all
        })
    });
    // A miss, a hit, the exception and an error each happen.
    assert!(seen.iter().all(|n| *n >= 20), "{seen:?}");
}

/// Asks one map for one key in each way. Gives how many were a miss, a hit, the exception
/// and an error.
fn one_pair(
    program: &efe_ir::Module,
    (m, map): (usize, &str),
    (k, key): (usize, &str),
) -> [u32; 4] {
    let wrote = asked(program, m, k, 0, true);
    // In a map with typed keys, only a new untyped one can fail to fit.
    let too_large =
        matches!(&wrote, Err(e) if e.contains(" holds only ")) && !map.starts_with("untyped");
    let mut seen = [0; 4];
    for (op, text) in ASK.iter().enumerate() {
        let found = asked(program, m, k, op + 1, true);
        if text.contains("m = ") || text.contains("m[k] = ") {
            assert_eq!(
                asked(program, m, k, op + 1, false),
                found,
                "`{text}` with {key} in {map}, without moves"
            );
        }
        match (&wrote, &found) {
            (Ok(w), Ok(f)) if w == f => seen[usize::from(*w)] += 1,
            (Err(_), Ok(false)) if too_large && op < DIRECT => seen[2] += 1,
            (Err(_), Err(_)) if !too_large || op >= DIRECT => seen[3] += 1,
            _ => panic!("{key} in {map}: a write gave {wrote:?}, and `{text}` {found:?}"),
        }
    }
    seen
}

/// The owner's examples, with their messages.
#[test]
fn keys_of_another_type() {
    let error = |map: &str, key: &str| {
        common::error(&format!(
            "{HEAD}fn main() {{ print(has({map}, u({key}))); }}\n"
        ))
    };
    for (map, key, says) in [
        (
            "u([1: 7])",
            "1.5",
            "this map's keys are `i64`, not `{float}`",
        ),
        (
            "u([1: 7])",
            "ones(2, 3)",
            "this map's keys are `i64`, not `tensor[{float}; 2, 3]`",
        ),
        ("u([1: 7])", "1_i32", "this map's keys are `i64`, not `i32`"),
        (
            "u([1: 7])",
            "zeros(0)",
            "this map's keys are `i64`, not `tensor[",
        ),
        (
            "u([:])",
            "[1]",
            "`tensor[{integer}; 1]` can't be a map's key",
        ),
        ("u([:])", "u([1: 1])", "can't be a map's key"),
        ("u([:])", "print()", "`()` can't be a map's key"),
        (
            "u([Option.Some(v: 1): 7])",
            "Option.Some(v: 1_i32)",
            "this map's keys are `Option[i64]`, not `Option[i32]`",
        ),
        (
            "u([none_i(): 7])",
            "none_s()",
            "this map's keys are `Option[i64]`, not `Option[str]`",
        ),
        (
            "u([push([], 1): 7])",
            "push([], 1_i32)",
            "this map's keys are `list[i64]`, not `list[i32]`",
        ),
        (
            "u([push([], 1)[0..0]: 7])",
            "push([], 1_u8)[0..0]",
            "this map's keys are `list[i64]`, not `list[u8]`",
        ),
        // The write would give the untyped keys a type that one of them doesn't fit.
        (
            "untyped(1, 300)",
            "1_u8",
            "the key of entry 1 is 300, and `u8` holds only 0 to 255",
        ),
    ] {
        let e = error(map, key);
        assert!(e.contains(says), "{key} in {map}: {e}");
    }
}

/// A list of `i64`s keeps raw numbers, and one that was untyped doesn't. Both are the
/// same key.
#[test]
fn an_untyped_key_equals_a_typed_one() {
    let src = format!(
        "{HEAD}fn main() {{
    let m = u([push([], 1_i64): \"list\"]);
    print(m[u(push([], 1))], has(m, u(push([], 2))));
    print(u([Option.Some(v: 1_u8): 5])[u(Option.Some(v: u(1)))]);
    print(untyped(1, 2)[2_u8], untyped(1, 2)[1_i64]);
}}
"
    );
    assert_eq!(run(&src), "list false\n5\n2 1\n");
}

/// `==` on maps asks for each key, and a key of another type is another key. An untyped
/// integer still equals the same integer of any type.
#[test]
fn maps_with_keys_of_two_types_differ() {
    let src = format!(
        "{HEAD}fn main() {{
    print(u([1_u8: 5]) == u([1_i64: 5]), u([2_u8: 5]) == u([1_i64: 5]));
    print(untyped(1, 2) == u([2_u8: 2, 1_u8: 1]), u([1: 5]) == u([1: 5]));
    print(u([Option.Some(v: 1_u8): 5]) == u([Option.Some(v: 1): 5]));
}}
"
    );
    assert_eq!(run(&src), "false false\ntrue true\nfalse\n");
}

/// A key with a float inside is refused also where nothing says the rest of its type:
/// `Result.Ok(v: 1.5)` in untyped code carries `Result[f32, _]`. It was stored, a second
/// write added it again, and a map that held it wasn't equal to itself.
#[test]
fn a_float_inside_a_key_of_an_open_type_is_refused() {
    let program = |body: &str| format!("{HEAD}fn main() {{ {body} }}\n");
    let shapes = [
        ("Result.Ok(v: X)", "Result["),
        ("Result.Err(e: X)", "Result[_, "),
        ("Two.L(a: X)", "Two["),
        ("Two.R(b: X)", "Two[_, "),
        ("push([], Two.L(a: X))", "list[Two["),
        ("push([], Two.R(b: X))", "list[Two[_, "),
        ("Box(v: Two.L(a: X))", "Box[Two["),
        ("Result.Ok(v: Result.Err(e: X))", "Result[Result[_, "),
    ];
    for (shape, ty) in shapes {
        for (float, name) in [("1.5", "f32"), ("1.5_f64", "f64"), ("u(1.5)", "{float}")] {
            let key = shape.replace('X', float);
            let says =
                format!("a map's key can't have a float inside, and this one is `{ty}{name}");
            for body in [
                // Written.
                "let mut m = u([:]); m[u(K)] = 1;",
                "let m = u([u(K): 1]);",
                "let m = untyped(K, K);",
                // Looked up.
                "print(has(u([:]), u(K)));",
                "let v = get(u([:]), u(K));",
                "print(u([:])[u(K)]);",
                "let m = remove(u([:]), u(K));",
                // In `==`, which finds each key of one map in the other.
                "print(u([u(K): 1]) == u([:]));",
                "print(u([:]) == u([u(K): 1]));",
                "print(u([1: u([u(K): 1])]) == u([1: u([u(K): 1])]));",
            ] {
                let src = program(&body.replace('K', &key));
                let e = common::error(&src);
                assert!(e.contains(&says), "{src}{e}");
            }
            // The same value outside a key compares as any other.
            let src = program(&"print(u(K) == u(K), u([1: K]) == u([1: K]));".replace('K', &key));
            assert_eq!(run(&src), "true true\n", "{src}");
        }
        // Without a float, a second write replaces the value and the map equals itself.
        for value in ["1", "u(1)", "true", "\"a\""] {
            let key = shape.replace('X', value);
            let body = "let mut m = u([:]); m[u(K)] = 1; m[u(K)] = 2;
                print(len(m), m[u(K)], has(m, u(K)), m == m, m == u([u(K): 2]));";
            let src = program(&body.replace('K', &key));
            assert_eq!(run(&src), "1 2 true true true\n", "{src}");
        }
    }
}
