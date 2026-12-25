//! How a call settles an element-type variable `E` (decision 314).
//!
//! Untyped arguments decide it together, so their order doesn't matter: a float makes it
//! `f32`, or `f64` if a finite value is beyond `f32`, and integers alone make it `i64`, or
//! `u64` if one is above `i64`. Each test compares the run with a model of the rule that
//! shares no code with it. The types come from the run: a value that a `bool` annotation
//! refuses is named with its type.

mod common;

use efe_interp::Options;

const HEAD: &str = "fn u(x) -> _ { x }\n";

fn run(src: &str) -> Result<String, String> {
    let done = common::outcome(src, &Options::default());
    done.map(|(out, _)| out.trim_end().to_owned())
}

/// An untyped argument.
#[derive(Clone, Copy, PartialEq, Debug)]
enum Kind {
    Small,
    Negative,
    AboveI64,
    /// Of a `u64` tensor by how it is stored, though an `i64` holds what is left.
    Stale,
    /// Computed with `/`, so it can't become a float.
    Divided,
    Float,
    NotFinite,
    /// Above the largest `f32`, and it rounds to it.
    RoundsToF32,
    AboveF32,
}

use Kind::*;

const KINDS: [Kind; 9] = [
    Small,
    Negative,
    AboveI64,
    Stale,
    Divided,
    Float,
    NotFinite,
    RoundsToF32,
    AboveF32,
];

impl Kind {
    fn source(self) -> &'static str {
        match self {
            Small => "u([1, 2])",
            Negative => "u([-3, 4])",
            AboveI64 => "(u([1, 9223372036854775807]) + 1)",
            Stale => "(u([1, 2, 9223372036854775807]) + 1)[0..2]",
            Divided => "(u([7, 9]) / 2)",
            Float => "u([0.1, 2.5])",
            NotFinite => "(u([1.0, 0.0]) / 0.0)",
            RoundsToF32 => "u([3.4028235e38, 3.40282355e38])",
            AboveF32 => "u([1e300, 0.1])",
        }
    }

    fn is_float(self) -> bool {
        matches!(self, Float | NotFinite | RoundsToF32 | AboveF32)
    }
}

/// The type the weak arguments `all` settle on, or a part of the error's text.
fn model(all: &[Kind], bound: &str) -> Result<&'static str, &'static str> {
    let float = all.iter().any(|k| k.is_float());
    if bound == "int" && float {
        return Err("which isn't `int`");
    }
    let e = match float || bound == "float" {
        true if all.contains(&AboveF32) => "f64",
        true => "f32",
        false if all.contains(&AboveI64) => "u64",
        false => "i64",
    };
    if e.starts_with('f') && all.contains(&Divided) {
        return Err("computed with `/` can't become");
    }
    if e == "u64" && all.contains(&Negative) {
        return Err("can't convert -3 to `u64`");
    }
    Ok(e)
}

fn head(params: &[&str], bound: &str, body: &str) -> String {
    let params: Vec<String> = params
        .iter()
        .map(|p| format!("{p}: tensor[E; N]"))
        .collect();
    let bound = match bound {
        "" => String::new(),
        b => format!(" where E: {b}"),
    };
    format!("{HEAD}fn f({}){bound} {{ {body} }}\n", params.join(", "))
}

/// Runs `f` on `all` and compares its values and their types with the model.
fn check(all: &[Kind], bound: &str) {
    let names = &["x", "y", "z"][..all.len()];
    let args: Vec<&str> = all.iter().map(|k| k.source()).collect();
    let main = format!("fn main() {{ f({}); }}\n", args.join(", "));
    let what = format!("{all:?} with `E: {bound}`");
    let print = format!("print({});", names.join(", "));
    let got = run(&(head(names, bound, &print) + &main));
    match model(all, bound) {
        Err(text) => {
            let e = got.expect_err(&what);
            assert!(e.contains(text), "{what}: {e}");
        }
        Ok(e) => {
            // An explicit conversion of each says what it should print.
            let each: Vec<String> = args.iter().map(|a| format!("{e}({a})")).collect();
            let want = run(&format!(
                "{HEAD}fn main() {{ print({}); }}\n",
                each.join(", ")
            ));
            assert_eq!(got, want, "{what}");
            for name in names {
                let body = format!("let t: bool = u({name});");
                let err = run(&(head(names, bound, &body) + &main)).expect_err(&what);
                let ty = format!("but it is `tensor[{e}; 2]`");
                assert!(err.contains(&ty), "{what}, {name}: {err}");
            }
        }
    }
}

#[test]
fn every_pair_settles_in_both_orders() {
    for bound in ["", "float", "int"] {
        for a in KINDS {
            for b in KINDS {
                check(&[a, b], bound);
            }
        }
    }
}

#[test]
fn three_arguments_settle_in_every_order() {
    for bound in ["", "float", "int"] {
        for set in [
            [Small, Float, AboveF32],
            [Small, Negative, AboveI64],
            [Small, Stale, AboveI64],
            [Negative, AboveI64, Float],
            [Divided, Small, Float],
            [Divided, Small, AboveI64],
        ] {
            for [i, j, k] in [
                [0, 1, 2],
                [0, 2, 1],
                [1, 0, 2],
                [1, 2, 0],
                [2, 0, 1],
                [2, 1, 0],
            ] {
                check(&[set[i], set[j], set[k]], bound);
            }
        }
    }
}

/// An argument with a type of its own decides, wherever it is, and the others take it.
#[test]
fn a_typed_argument_decides() {
    let f = head(&["x", "y", "z"], "", "print(x, y, z);");
    let call = |args: [&str; 3]| run(&format!("{f}fn main() {{ f({}); }}\n", args.join(", ")));
    for (typed, others, want) in [
        (
            "u8([1, 2])",
            ["u([3, 4])", "u([5, 6])"],
            Ok(["[1, 2]", "[3, 4]", "[5, 6]"]),
        ),
        (
            "u8([1, 2])",
            ["u([3, 4])", "u([5, 600])"],
            Err("can't convert 600 to `u8`"),
        ),
        (
            "u8([1, 2])",
            ["u([3, 4])", "u([0.5, 6.0])"],
            Err("(with E = u8"),
        ),
        (
            "f16([1, 2])",
            ["u([3, 4])", "u([0.5, 6.0])"],
            Ok(["[1.0, 2.0]", "[3.0, 4.0]", "[0.5, 6.0]"]),
        ),
        (
            "f16([1, 2])",
            ["u([3, 4])", "u([0.5, 1e9])"],
            Err("to `f16`"),
        ),
    ] {
        let all = [typed, others[0], others[1]];
        for [i, j, k] in [
            [0, 1, 2],
            [0, 2, 1],
            [1, 0, 2],
            [1, 2, 0],
            [2, 0, 1],
            [2, 1, 0],
        ] {
            let got = call([all[i], all[j], all[k]]);
            match want {
                Ok(p) => assert_eq!(got, Ok([p[i], p[j], p[k]].join(" ")), "{all:?} {i}{j}{k}"),
                Err(text) => {
                    let e = got.expect_err(typed);
                    assert!(e.contains(text), "{all:?} {i}{j}{k}: {e}");
                }
            }
        }
    }
}

/// Two variables settle apart, and one that only a type variable names stays untyped.
#[test]
fn each_variable_settles_alone() {
    let src = "fn u(x) -> _ { x }
fn two(a: tensor[E; N], b: tensor[D; N], c: tensor[D; N], d: tensor[E; N]) { print(a, b, c, d); }
fn t[type T](a: T, b: T, x: tensor[E; N], y: tensor[E; N]) { print(a, b, u(a) * 0.5, x, y); }
fn main() {
    two(u([1, 2]), u([3, 4]), u([0.5, 1.0]), u([5, 6]));
    t(u(2), u(3), u([1, 2]), u([1.5, 2.5]));
}\n";
    let want = "[1, 2] [3.0, 4.0] [0.5, 1.0] [5, 6]\n2 3 1.0 [1.0, 2.0] [1.5, 2.5]";
    assert_eq!(run(src).as_deref(), Ok(want));
}

/// Typed code stays as it is: a literal becomes no `f64` and no `u64` by itself.
#[test]
fn typed_code_keeps_its_rule() {
    let f = head(&["x", "y"], "", "print(x, y);");
    let compiles = |args: &str| {
        let src = format!("{f}fn main() {{ f({args}); }}\n");
        std::panic::catch_unwind(|| run(&src)).is_ok()
    };
    assert!(compiles("[1, 2], [1.5, 2.5]"));
    assert!(compiles("[1.5, 2.5], [1, 2]"));
    assert!(!compiles("[1e300, 1.0], [1.5, 2.5]"));
    assert!(!compiles("[1, 9223372036854775808], [1, 2]"));
}
