//! Built-ins on values whose type the checker doesn't know (decision 312). The IR then
//! prints `unknown` or as much as holds for every value, and a wrong value is an error of
//! the program: never one of the interpreter.

use std::collections::BTreeSet;
use std::fmt::Write;
use std::sync::atomic::{AtomicUsize, Ordering};

use efe_interp::{Misfit, Options, Stop, run_sound};
use efe_ir::Builtin;

const PRELUDE: &str = include_str!("../../../std/prelude.efe");

/// A value of each kind, and of the kinds of number and content that built-ins tell apart.
/// The text is a path that nothing can write to.
const VALUES: [&str; 24] = [
    "1",
    "3_u8",
    "1.5_f64",
    "true",
    "\"no-such-folder/x\"",
    "u(1)",
    "[1, 0]",
    "[[1.5, 2.5], [0.5, 1.0]]",
    "zeros(0)",
    "zeros(2, 2)",
    "bytes(\"a\")",
    "0..2",
    "push(push([], 1), 2)",
    "push([], \"a\")",
    "u([])",
    "[0: 5, 1: 6]",
    "[\"a\": 1, \"b\": 2]",
    "u([:])",
    "S(x: 1)",
    "E.B(n: 1)",
    "Option.Some(v: 1)",
    "u(Option.None)",
    "L(w: [1.0])",
    "nothing()",
];

const HEAD: &str = "\
fn u(x) -> _ { x }
fn nothing() {}
struct S { x: i64; }
enum E { A, B(n: i64) }
layer L { param w: tensor[f32; 1]; }
";

/// Every choice of `arity` values, as Efe. One argument is also a number as text, `true` as
/// text and the path `file`; of three, the third is one of a few that some built-in takes
/// there.
fn choices(arity: usize, file: &str) -> Vec<Vec<String>> {
    let mut all = vec![Vec::new()];
    for at in 0..arity {
        let mut values: Vec<String> = VALUES.iter().map(|v| (*v).to_owned()).collect();
        if arity == 1 {
            values.extend(["1", "true", file].map(|v| format!("{v:?}")));
        } else if at == 2 {
            values = [0, 4, 7].map(|v| VALUES[v].to_owned()).to_vec();
        }
        all = all
            .iter()
            .flat_map(|c| {
                values
                    .iter()
                    .map(|v| [c.as_slice(), std::slice::from_ref(v)].concat())
            })
            .collect();
    }
    all
}

/// Each built-in, by every name it has, on each kind of value: no result differs from its
/// printed type, and no message calls a mistake an internal error.
#[test]
fn each_builtin_on_each_kind_of_value() {
    // Two numbers in the format of `load_idx`, which `load_bytes` and `read_text` read too.
    let file = format!("{}/unknown.idx", env!("CARGO_TARGET_TMPDIR")).replace('\\', "/");
    std::fs::write(&file, [0, 0, 8, 1, 0, 0, 0, 2, 5, 6]).expect("write the data file");
    let mut names: BTreeSet<&str> = Builtin::ALL.iter().map(|b| b.name()).collect();
    names.extend(PRELUDE.lines().filter_map(|l| {
        let l = l.strip_prefix("fn ")?;
        l.split(['(', '[']).next()
    }));
    // Those that the IR has ops of their own for.
    names.extend(["print", "str", "i64", "u8", "f32", "bool"]);
    // Interpolation has no name in the source.
    names.remove("format");
    let mut calls = vec![("format", "f\"{a}\"".to_owned(), 1)];
    for name in names {
        for (arity, args) in [(1, "a"), (2, "a, b"), (3, "a, b, c")] {
            calls.push((name, format!("{name}({args})"), arity));
        }
    }
    let next = AtomicUsize::new(0);
    let work = || {
        let mut found = Vec::new();
        while let Some((name, call, arity)) = calls.get(next.fetch_add(1, Ordering::Relaxed)) {
            if let Some((ran, wrong)) = sweep(call, *arity, &choices(*arity, &file)) {
                found.push((*name, ran, wrong));
            }
        }
        found
    };
    let threads = std::thread::available_parallelism().map_or(2, |n| n.get().min(8));
    let found: Vec<_> = std::thread::scope(|scope| {
        let start = |_| {
            std::thread::Builder::new()
                .stack_size(efe_interp::STACK_SIZE)
                .spawn_scoped(scope, work)
                .expect("spawn")
        };
        let started: Vec<_> = (0..threads).map(start).collect();
        started
            .into_iter()
            .flat_map(|t| t.join().expect("a thread of the sweep"))
            .collect()
    });
    let wrong: Vec<&String> = found.iter().flat_map(|(.., wrong)| wrong).collect();
    let some = &wrong[..wrong.len().min(20)];
    assert!(
        wrong.is_empty(),
        "{} are wrong, such as\n{some:#?}",
        wrong.len()
    );
    // Every built-in gave a value, so its printed type was compared, but `parameters`: it
    // always stops, since nothing implements it.
    let ran: BTreeSet<&str> = found
        .iter()
        .filter(|(_, n, _)| *n > 0)
        .map(|f| f.0)
        .collect();
    let builtins: BTreeSet<&str> = ran
        .iter()
        .filter_map(|n| Builtin::from_name(n))
        .map(Builtin::name)
        .collect();
    let never: Vec<&str> = Builtin::ALL
        .iter()
        .map(|b| b.name())
        .filter(|n| !builtins.contains(n))
        .collect();
    assert_eq!(never, ["parameters"]);
}

/// Not one of the specification's exceptions: a value that carries nothing, and an open
/// size.
fn misfits(m: &efe_interp::Mismatch) -> bool {
    !matches!(m.misfit, Misfit::Empty | Misfit::Open)
}

/// Runs `call`, of the parameters `a`, `b` and `c`, which have no types, with each choice of
/// values. `None` if it doesn't compile, or how many calls gave a value, and what is wrong.
fn sweep(call: &str, arity: usize, choices: &[Vec<String>]) -> Option<(usize, Vec<String>)> {
    let params = ["a", "b", "c"][..arity].join(", ");
    let (mut ran, mut wrong) = (0, Vec::new());
    // A run starts by setting up every function, so a program has only some of the choices.
    for choices in choices.chunks(48) {
        let mut src = format!("{HEAD}fn call({params}) {{ let r = {call}; }}\n");
        for (i, c) in choices.iter().enumerate() {
            writeln!(src, "fn case{i}() {{ call({}); }}", c.join(", ")).unwrap();
        }
        let mut module = efe_ir::lower_source(&(src + "fn main() {}\n"))?;
        assert!(efe_ir::verify(&module).is_empty(), "{call}");
        for (i, c) in choices.iter().enumerate() {
            let case = format!("case{i}");
            let at = module.functions.iter().position(|f| f.name == case);
            module.main = at.map(|at| efe_ir::FuncId(u32::try_from(at).unwrap()));
            let options = Options::default();
            let (result, found, _) = run_sound(&module, &[], &mut Vec::new(), &options);
            let shown = |what: String| format!("{call} of {}: {what}", c.join(" and "));
            match result {
                Ok(_) => ran += 1,
                Err(Stop::Error(e)) if e.message.contains("internal error") => {
                    wrong.push(shown(e.message.clone()));
                }
                Err(Stop::Error(_)) => {}
                Err(other) => panic!("{}", shown(format!("{other:?}"))),
            }
            wrong.extend(
                found
                    .iter()
                    .filter(|m| misfits(m))
                    .map(|m| shown(m.to_string())),
            );
        }
    }
    Some((ran, wrong))
}

fn main_of(body: &str) -> String {
    format!("{HEAD}fn main() {{ {body} }}\n")
}

/// What `src` prints, or the message of its error: the same with moves on and off, and in
/// the soundness mode, where every value fits its printed type.
fn outcome(src: &str) -> Result<String, String> {
    let module = efe_ir::lower_source(src).unwrap_or_else(|| panic!("doesn't compile:\n{src}"));
    assert!(efe_ir::verify(&module).is_empty(), "{src}");
    let run = |moves: bool, sound: bool| {
        let options = Options {
            moves,
            ..Options::default()
        };
        let mut out = Vec::new();
        let result = if sound {
            let (result, found, _) = run_sound(&module, &[], &mut out, &options);
            let wrong: Vec<_> = found.iter().filter(|m| misfits(m)).collect();
            assert!(wrong.is_empty(), "{src}\n{wrong:#?}");
            result.map(|_| ())
        } else {
            efe_interp::run(&module, &mut out, &options).map(|_| ())
        };
        match result {
            Ok(()) => Ok(String::from_utf8(out).expect("UTF-8")),
            Err(Stop::Error(e)) => Err(e.message),
            Err(other) => panic!("{other:?}\n{src}"),
        }
    };
    let first = run(true, false);
    for (moves, sound) in [(false, false), (true, true), (false, true)] {
        assert_eq!(
            run(moves, sound),
            first,
            "moves {moves}, sound {sound}:\n{src}"
        );
    }
    first
}

/// `remove` of a map of unknown type takes a key of any kind, written out or untyped, by
/// position or by name.
#[test]
fn remove_takes_any_key_of_an_unknown_map() {
    let cases = [
        ("[0: 5, 1: 6]", "1", "[0: 5]"),
        ("[0_u8: 5, 1_u8: 6]", "1", "[0: 5]"),
        ("[0_u8: 5, 1_u8: 6]", "1_u8", "[0: 5]"),
        ("[u(0): 5, u(1): 6]", "1", "[0: 5]"),
        ("[\"a\": 1, \"b\": 2]", "\"a\"", "[\"b\": 2]"),
        ("[true: 1, false: 2]", "false", "[true: 1]"),
        (
            "[Option.None: 1, Option.Some(v: 3): 2]",
            "Option.None",
            "[Option.Some(v: 3): 2]",
        ),
        (
            "[Option.None: 1, Option.Some(v: 3): 2]",
            "Option.Some(v: 3)",
            "[Option.None: 1]",
        ),
        ("[E.A: 1, E.B(n: 2): 2]", "E.B(n: 2)", "[E.A: 1]"),
        ("[S(x: 1): 1, S(x: 2): 2]", "S(x: 1)", "[S(x: 2): 2]"),
        (
            "[push([], 1): 1, push([], 2): 2]",
            "push([], 1)",
            "[[2]: 2]",
        ),
    ];
    for (map, key, left) in cases {
        for key in [key.to_owned(), format!("u({key})")] {
            for call in [
                "remove(u(M), K)",
                "remove(u(M), i: K)",
                "remove(i: K, xs: u(M))",
            ] {
                let call = call.replace('M', map).replace('K', &key);
                let src = main_of(&format!("print({call});"));
                assert_eq!(outcome(&src), Ok(format!("{left}\n")), "{src}");
                assert!(
                    printed(&src).ends_with(" : unknown"),
                    "{src}{}",
                    printed(&src)
                );
            }
        }
    }
}

/// `remove` of a list of unknown type takes any integer in range, and says what is wrong
/// with anything else when it runs.
#[test]
fn remove_of_an_unknown_list_takes_an_integer() {
    let list = "u(push(push([], \"a\"), \"b\"))";
    for key in ["1", "1_u8", "0", "0_i32", "1_u64"] {
        for key in [key.to_owned(), format!("u({key})")] {
            let src = main_of(&format!("print(remove({list}, {key}));"));
            let left = if key.contains('1') {
                "[\"a\"]\n"
            } else {
                "[\"b\"]\n"
            };
            assert_eq!(outcome(&src).as_deref(), Ok(left), "{src}");
        }
    }
    let kind = "`remove` takes an integer index";
    let cases = [
        ("2", "index 2 is out of range for a list of length 2"),
        ("-1", "index -1 is out of range for a list of length 2"),
        ("\"a\"", kind),
        ("true", kind),
        ("false", kind),
        ("0.0", kind),
        ("[0]", kind),
        ("0..1", kind),
        ("Option.None", kind),
        ("Option.Some(v: 0)", kind),
        ("[0: 1]", kind),
        ("push([], 0)", kind),
    ];
    for (key, says) in cases {
        for key in [key.to_owned(), format!("u({key})")] {
            let src = main_of(&format!("print(remove({list}, {key}));"));
            assert_eq!(outcome(&src), Err(says.to_owned()), "{src}");
        }
    }
}

/// The line of `remove` in the IR of `src`, without its place in the source.
fn printed(src: &str) -> String {
    let ir = efe_ir::print(&efe_ir::lower_source(src).expect("compiles"), src);
    let line = ir
        .lines()
        .find(|l| l.contains("= remove "))
        .expect("remove");
    line.split(" @").next().unwrap().trim_end().to_owned()
}

/// What `remove` gives is a list or a map again wherever it goes: a typed variable, a loop,
/// `push` and another `remove`. Where the other kind was needed, the program stops there.
#[test]
fn the_result_of_remove_goes_on_as_what_it_is() {
    let cases = [
        // A typed variable.
        (
            "let r: map[str, i64] = remove(u(M), \"a\"); print(r);",
            Ok("[\"b\": 2]\n"),
        ),
        (
            "let r: list[str] = remove(u(L), 0); print(r);",
            Ok("[\"y\"]\n"),
        ),
        (
            "let r: list[str] = remove(u(M), \"a\");",
            Err("this value should be `list[str]`, but it is `map[str, i64]`"),
        ),
        (
            "let r: map[str, i64] = remove(u(L), 0);",
            Err("this value should be `map[str, i64]`, but it is `list[str]`"),
        ),
        (
            "let r: map[i64, i64] = remove(u(M), \"a\");",
            Err("this value should be `map[i64, i64]`, but it is `map[str, i64]`"),
        ),
        // A loop.
        (
            "let r = remove(u(L), 0); for i in 0..len(r) { print(i, r[i]); }",
            Ok("0 y\n"),
        ),
        (
            "let r = remove(u(M), \"a\"); let k = keys(r); for i in 0..len(k) { print(k[i], r[k[i]]); }",
            Ok("b 2\n"),
        ),
        ("for i in remove(u(L), 0) { print(i); }", Ok("y\n")),
        (
            "for i in remove(u(M), \"a\") { print(i); }",
            Err("a `for` loop runs over a range"),
        ),
        // `push`.
        (
            "print(push(remove(u(L), 0), \"z\"));",
            Ok("[\"y\", \"z\"]\n"),
        ),
        (
            "print(push(remove(u(M), \"a\"), 1));",
            Err("`push` takes a list, not `map`"),
        ),
        // Another `remove`, and one that takes the last item.
        ("print(remove(remove(u(M), \"a\"), \"b\"));", Ok("[:]\n")),
        ("print(remove(remove(u(L), 0), 0));", Ok("[]\n")),
        (
            "print(remove(remove(u(M), \"a\"), \"a\"));",
            Err("the key \"a\" isn't in this map"),
        ),
        // Kept in a variable that goes on changing.
        (
            "let mut m = u(M); m = remove(m, \"a\"); m[\"c\"] = 3; print(m, has(m, \"a\"));",
            Ok("[\"b\": 2, \"c\": 3] false\n"),
        ),
        (
            "let mut l = u(L); l = remove(l, 0); l[0] = \"z\"; print(l, len(l));",
            Ok("[\"z\"] 1\n"),
        ),
    ];
    for (body, expected) in cases {
        let src = main_of(body)
            .replace("u(M)", "u([\"a\": 1, \"b\": 2])")
            .replace("u(L)", "u(push(push([], \"x\"), \"y\"))");
        let got = outcome(&src);
        assert_eq!(got.as_deref().map_err(String::as_str), expected, "{src}");
    }
}

/// `m = remove(m, k)` changes the map in place in untyped code too: nothing is copied.
#[test]
fn removing_in_a_loop_copies_nothing() {
    for (empty, fill, key) in [
        ("[:]", "m[i] = i;", "i"),
        ("[]", "m = push(m, i);", "len(m) - 1"),
    ] {
        let src = main_of(&format!(
            "let mut m = u({empty});
             for i in 0..1000 {{ {fill} }}
             for i in 0..1000 {{ m = remove(m, {key}); }}
             print(len(m));"
        ));
        let module = efe_ir::lower_source(&src).expect("compiles");
        let mut out = Vec::new();
        let stats = efe_interp::run(&module, &mut out, &Options::default()).expect("runs");
        assert_eq!((out.as_slice(), stats.copies), (&b"0\n"[..], 0), "{src}");
    }
}

/// The functions of a list, a map or a `str` name what they take and what they got.
#[test]
fn a_wrong_container_is_named() {
    for name in [
        "push", "pop", "insert", "last", "concat", "remove", "chars", "get", "has", "keys",
        "values",
    ] {
        let rest = match name {
            "push" | "remove" | "get" | "has" => ", 0",
            "insert" => ", 0, 0",
            "concat" => ", u([])",
            _ => "",
        };
        let takes = match name {
            "remove" => "a list or a map",
            "chars" => "a `str`",
            "get" | "has" | "keys" | "values" => "a map",
            _ => "a list",
        };
        for (value, ty) in [
            ("push([], 1_u8)", "list"),
            ("[\"a\": 1.5]", "map"),
            ("\"a\"", "str"),
            ("[1_i32, 2]", "tensor[i32; 2]"),
            ("Option.Some(v: 1)", "Option"),
            ("0..2", "range"),
        ] {
            if takes
                .split(" or ")
                .any(|t| ty.starts_with(t.trim_start_matches("a ").trim_matches('`')))
            {
                continue;
            }
            let src = main_of(&format!("let r = {name}(u({value}){rest});"));
            let says = format!("`{name}` takes {takes}, not `{ty}`");
            assert_eq!(outcome(&src), Err(says), "{src}");
        }
    }
}
