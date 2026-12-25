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

/// How a container holds the tensor `{}`, untyped, and its type.
const HELD: [(&str, &str); 5] = [
    ("u(push([], {}))", "list[tensor[E; N]]"),
    ("u(Option.Some(v: {}))", "Option[tensor[E; N]]"),
    ("u([\"a\": {}])", "map[str, tensor[E; N]]"),
    ("u(Box(v: {}))", "Box[tensor[E; N]]"),
    (
        "u(push([], [\"a\": Box(v: {})]))",
        "list[map[str, Box[tensor[E; N]]]]",
    ),
];

const BOX: &str = "struct Box[type T] { v: T; }\n";

/// What a list, map, enum or struct carries settles the variable with the rest, and takes
/// its type: `x` in it and `y` beside it give what two tensors give.
#[test]
fn what_a_container_carries_settles_with_the_rest() {
    for (form, ty) in HELD {
        for bound in ["", "float", "int"] {
            let clause = match bound {
                "" => String::new(),
                b => format!(" where E: {b}"),
            };
            for a in KINDS {
                for b in KINDS {
                    // The variable has to be declared by a tensor, so that comes first.
                    let what = format!("{a:?} beside {ty} of {b:?} with `E: {bound}`");
                    let f = |body: &str| {
                        format!(
                            "{HEAD}{BOX}fn f(y: tensor[E; N], x: {ty}){clause} {{ {body} }}\n\
                             fn main() {{ f({}, {}); }}\n",
                            a.source(),
                            form.replace("{}", b.source())
                        )
                    };
                    let got = run(&f("print(y, x);"));
                    match model(&[a, b], bound) {
                        Err(text) => {
                            let e = got.expect_err(&what);
                            assert!(e.contains(text), "{what}: {e}");
                        }
                        Ok(e) => {
                            let typed = |k: Kind| format!("{e}({})", k.source());
                            let want = run(&format!(
                                "{HEAD}{BOX}fn main() {{ print({}, {}); }}\n",
                                typed(a),
                                form.replace("{}", &typed(b))
                            ));
                            assert_eq!(got, want, "{what}");
                            let err = run(&f("let t: list[str] = u(x);")).expect_err(&what);
                            let ty = ty.replace("E; N", &format!("{e}; 2"));
                            assert!(err.contains(&format!("but it is `{ty}`")), "{what}: {err}");
                        }
                    }
                }
            }
        }
    }
}

/// The variable of the call holds inside it too: what is returned or annotated with a type
/// that names it takes its type, or is an error.
#[test]
fn a_return_and_an_annotation_name_the_variable() {
    for (form, ty) in HELD {
        for (body, main) in [
            (format!("-> {ty} {{ z }}"), "print(f(?));"),
            (format!("{{ let a: {ty} = z; print(a); }}"), "f(?);"),
        ] {
            let call = |y: &str, z: &str| {
                let main = main.replace('?', &format!("{y}, {}", form.replace("{}", z)));
                run(&format!(
                    "{HEAD}{BOX}fn f(y: tensor[E; N], z) {body}\nfn main() {{ {main} }}\n"
                ))
            };
            let what = format!("{body} with {form}");
            let want = run(&format!(
                "{HEAD}{BOX}fn main() {{ print({}); }}\n",
                form.replace("{}", "f64([1, 300])")
            ));
            assert_eq!(call("f64([1, 2])", "u([1, 300])"), want, "{what}");
            for (y, z) in [
                ("u8([1, 2])", "u([1, 300])"),
                ("u8([1, 2])", "u([1.5, 2.5])"),
                ("u8([1, 2])", "u(i64([1, 2]))"),
                ("f16([1, 2])", "u([1e9, 2.5])"),
                ("f32([1, 2])", "(u([7, 9]) / 2)"),
            ] {
                assert!(call(y, z).is_err(), "{what}: {y}, {z}");
            }
        }
    }
}

/// A typed item decides, though an untyped tensor comes first.
#[test]
fn a_typed_item_decides() {
    for (form, ty) in HELD {
        let call = |y: &str, x: &str, clause: &str| {
            run(&format!(
                "{HEAD}{BOX}fn f(y: tensor[E; N], x: {ty}){clause} {{ print(y); print(x); }}\n\
                 fn main() {{ f({y}, {}); }}\n",
                form.replace("{}", x)
            ))
        };
        let first = |r: Result<String, String>| r.map(|s| s.lines().next().map(str::to_owned));
        let floats = Ok(Some("[1.0, 2.0]".to_owned()));
        assert_eq!(
            first(call("u([1, 2])", "u(f16([3, 4]))", "")),
            floats,
            "{ty}"
        );
        let e = call("u([1, 300])", "u(u8([3, 4]))", "").expect_err(ty);
        assert!(
            e.contains("argument `y` of `f`") && e.contains("300"),
            "{e}"
        );
        let e = call("u([1.5, 2.5])", "u(u8([3, 4]))", "").expect_err(ty);
        assert!(e.contains("(with E = u8"), "{e}");
        // The bound holds for what the container carries.
        let e = call("u([1, 2])", "u(f32([3, 4]))", " where E: int").expect_err(ty);
        assert!(e.contains("isn't `int`"), "{e}");
    }
}

/// A list that lost its items still says what they were.
#[test]
fn an_emptied_list_still_decides() {
    let src = "fn u(x) -> _ { x }
fn f(y: tensor[E; N], x: list[tensor[E; N]]) { print(y, x); }
fn main() {
    let some = u(push([], u([0.5, 1.5])));
    f(u([1, 2]), remove(some, 0));
    f(u([1, 2]), u([]));
}\n";
    assert_eq!(run(src).as_deref(), Ok("[1.0, 2.0] []\n[1, 2] []"));
}

/// Beside a float tensor, a number computes the same as a tensor and inside a map: 7 / 2 is
/// 3.5 and not 3, and 0.3 - 0.1 is computed as `f32`.
#[test]
fn an_item_computes_as_a_tensor_does() {
    let f32s = run(&format!(
        "{HEAD}fn main() {{ print(f32([0.3]) - f32([0.1])); }}\n"
    ))
    .unwrap();
    let weak = run(&format!(
        "{HEAD}fn main() {{ print(u([0.3]) - u([0.1])); }}\n"
    ));
    assert_ne!(weak.as_deref(), Ok(&*f32s), "the types have to show");
    for y in ["u([0.5])", "f32([0.5])", "u(f32([0.5]))"] {
        let plain = |a: &str, b: &str, body: &str| {
            run(&format!(
                "{HEAD}fn f(y: tensor[E; N], a: tensor[E; N], b: tensor[E; N]) where E: number {{ print({body}); }}\n\
                 fn main() {{ f({y}, u([{a}]), u([{b}])); }}\n"
            ))
        };
        let held = |a: &str, b: &str, body: &str| {
            run(&format!(
                "{HEAD}fn g(y: tensor[E; N], m: map[str, tensor[E; N]]) where E: number {{\n\
                 let a = m[\"a\"]; let b = m[\"b\"]; print({body}); }}\n\
                 fn main() {{ g({y}, u([\"a\": u([{a}]), \"b\": u([{b}])])); }}\n"
            ))
        };
        for (a, b, body, want) in [
            ("7", "2", "a / 2", "[3.5]"),
            ("7", "2", "a / b", "[3.5]"),
            ("0.3", "0.1", "a - b", &*f32s),
        ] {
            assert_eq!(plain(a, b, body).as_deref(), Ok(want), "{y}: {body}");
            assert_eq!(
                held(a, b, body).as_deref(),
                Ok(want),
                "{y}: {body} in a map"
            );
        }
    }
}

/// The order of the items doesn't matter, and that of the arguments beside them neither.
#[test]
fn the_order_of_the_items_does_not_matter() {
    let kinds = [
        Kind::Small,
        Kind::Negative,
        Kind::AboveI64,
        Kind::Stale,
        Kind::Float,
        Kind::AboveF32,
    ];
    let orders = [
        [0, 1, 2],
        [0, 2, 1],
        [1, 0, 2],
        [1, 2, 0],
        [2, 0, 1],
        [2, 1, 0],
    ];
    for a in kinds {
        for b in kinds {
            for c in kinds {
                let three = [a, b, c];
                let want = model(&three, "");
                for [i, j, k] in orders {
                    let (x, y, z) = (three[i], three[j], three[k]);
                    let what = format!("{x:?} beside a list of {y:?} and {z:?}");
                    let got = run(&format!(
                        "{HEAD}fn f(y: tensor[E; N], x: list[tensor[E; N]]) {{\n\
                         let t: list[str] = u(x); }}\n\
                         fn main() {{ f({}, u(push(push([], {}), {}))); }}\n",
                        x.source(),
                        y.source(),
                        z.source()
                    ))
                    .expect_err(&what);
                    match &want {
                        Err(text) => assert!(got.contains(text), "{what}: {got}"),
                        Ok(e) => {
                            let ty = format!("but it is `list[tensor[{e}; 2]]`");
                            assert!(got.contains(&ty), "{what}: {got}");
                        }
                    }
                }
            }
        }
    }
}

/// Untyped items of a type variable stay untyped, also beside an element-type variable
/// that settles.
#[test]
fn a_type_variable_leaves_its_items_weak() {
    let call = |args: &str| {
        run(&format!(
            "{HEAD}fn f[type T](y: tensor[E; N], z: tensor[E; N], a: T, x: list[T]) {{\n\
             let t: list[str] = u(x); }}\n\
             fn main() {{ f({args}); }}\n"
        ))
        .expect_err(args)
    };
    for (y, a, x, carried) in [
        ("[1.5, 2.5]", "1", "u(1)", "{integer}"),
        (
            "[1, 2]",
            "u([0.5, 1.5])",
            "u([1, 2])",
            "tensor[{integer}; 2]",
        ),
        ("[1, 2]", "u([1, 2])", "u([0.5, 1.5])", "tensor[{float}; 2]"),
        // A typed argument still gives them its type.
        ("[1.5, 2.5]", "u8(1)", "u(1)", "u8"),
    ] {
        let e = call(&format!("u({y}), u({y}), u({a}), u(push([], {x}))"));
        assert!(e.contains(&format!("but it is `list[{carried}]`")), "{e}");
    }
}

/// An empty container that carries nothing settles nothing.
#[test]
fn an_empty_container_settles_nothing() {
    for (empty, ty) in [
        ("[]", "list[tensor[E; N]]"),
        ("[:]", "map[str, tensor[E; N]]"),
        ("Option.None", "Option[tensor[E; N]]"),
    ] {
        for (y, e) in [
            ("[1, 2]", "i64"),
            ("[0.5, 1.5]", "f32"),
            ("u8([1, 2])", "u8"),
        ] {
            let got = run(&format!(
                "{HEAD}fn f(y: tensor[E; N], x: {ty}) {{ let t: bool = u(y); }}\n\
                 fn main() {{ f(u({y}), u({empty})); }}\n"
            ))
            .expect_err(empty);
            assert!(
                got.contains(&format!("but it is `tensor[{e}; 2]`")),
                "{empty}: {got}"
            );
        }
    }
}
