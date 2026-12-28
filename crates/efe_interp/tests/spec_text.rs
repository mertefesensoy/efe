//! A small program for each sentence of `docs/ir/efe-ir-1.md` that says what an
//! operation means where its row doesn't (decisions 306 and 307). Each case names
//! its sentence, and the test checks that the specification still has it, so the
//! text and the interpreter can't drift apart without a failure.

mod common;

use common::{error, run};

/// What a program must do.
#[derive(Clone, Copy)]
enum Gives<'a> {
    /// It prints these lines.
    Prints(&'a str),
    /// It stops with a runtime error that contains this.
    Stops(&'a str),
}
use Gives::{Prints, Stops};

/// Functions the programs use: `hide` makes a value's type unknown to the checker.
const HELPERS: &str = "\
fn hide(x) -> _ { x }
fn half(x) -> _ { x / 2 }
fn eq(a, b) -> _ { a == b }
fn ne(a, b) -> _ { a != b }
fn both(a, b) -> _ { [a, b] }
fn mm(a, b) -> _ { a @ b }
fn strs(x: list[str]) { print(\"ok\", x); }
fn strmap(x: map[str, str]) { print(\"ok\", x); }
fn stropt(x: Option[str]) { print(\"ok\", x); }
struct P { x: i64; }
struct Q { x: i64; }
struct F { v: f64; }
struct Box[type T] { v: T; }
struct Pt[LEN] { v: tensor[f32; LEN]; }
let THREE = 3;
struct Fixed { v: tensor[f32; THREE]; }
enum E { A, B(n: i64) }
";

/// Checks that the specification has `sentence`, then runs each program after it.
/// A program without `fn main` is the body of one.
fn says(sentence: &str, cases: &[(&str, Gives)]) {
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../../docs/ir/efe-ir-1.md");
    let spec = std::fs::read_to_string(path).expect("read the specification");
    let flat = |s: &str| s.split_whitespace().collect::<Vec<_>>().join(" ");
    assert!(
        flat(&spec).contains(&flat(sentence)),
        "the specification doesn't say: {sentence}"
    );
    for (program, gives) in cases {
        let main = if program.contains("fn main") {
            (*program).to_owned()
        } else {
            format!("fn main() {{ {program} }}")
        };
        let src = format!("{HELPERS}{main}\n");
        match gives {
            Prints(want) => assert_eq!(run(&src).trim_end(), *want, "{program}"),
            Stops(want) => {
                let e = error(&src);
                assert!(e.contains(want), "{program}\nwants: {want}\ngot: {e}");
            }
        }
    }
}

/// What a list, a map or an option passed to a parameter with other items gives, where it
/// carries `ty`.
fn refused(ty: &str) -> String {
    format!(", but it is `{ty}`")
}

/// Types of a tensor whose rank isn't known.
const UNKNOWN_RANK: [&str; 5] = [
    "tensor[f32]",
    "tensor[f32; ..]",
    "tensor[f32; .., 3]",
    "tensor[f32; 3, ..]",
    "tensor[f32; _, ..]",
];

/// The sentences on empty containers, with a case for each kind of item type that a line
/// can write (F1 of the freeze list).
#[test]
fn empty_containers() {
    // Makes an empty list of type `ty`, and passes it where the items are `str`.
    let make = |ty: &str| format!("let l: {ty} = []; strs(hide(l));");
    // The same in a function that is generic over `T`, `K`, `N`, `..S` and the element type
    // `ELEM`. Each is used twice, because a variable that is used once is an error.
    let generic = |body: &str| {
        format!(
            "fn g[type T, type K](a: T, k: K, n: tensor[f32; N, N], s: tensor[f32; ..S], \
             r: tensor[f32; ..S], e: tensor[ELEM; 3], f: tensor[ELEM; 3]) where K: key \
             {{ {body} }}\n\
             fn main() {{ g(5_i64, 6_i64, ones(4, 4), ones(2), ones(2), f64(ones(3)), \
             f64(ones(3))); }}"
        )
    };
    let carries = "An empty list or map carries its item type only if the line that made it writes \
        that type in full: with no `unknown`, unknown rank, type parameter, element-type \
        variable, named size or rank variable in it. Only a size may be `_`.";
    let full = [
        "list[i64]",
        "list[list[i64]]",
        "list[tensor[f32; 3]]",
        "list[tensor[f32; _]]",
        "list[Box[i64]]",
        "list[Pt[3]]",
        "list[Pt[_]]",
        // The named size is in the declaration, not in this type.
        "list[Fixed]",
    ];
    for ty in full {
        let e = refused(ty);
        says(
            carries,
            &[(&make(ty), Stops(&e)), (&generic(&make(ty)), Stops(&e))],
        );
    }
    says(
        carries,
        &[
            (
                "let m: map[str, i64] = [:]; strmap(hide(m));",
                Stops(", but it is `map[str, i64]`"),
            ),
            // A map's two types count as one.
            (
                "let m: map[i64, tensor[f32; _]] = [:]; strmap(hide(m));",
                Stops(", but it is `map[i64, tensor[f32; _]]`"),
            ),
            (
                &generic("let m: map[i64, T] = [:]; strmap(hide(m));"),
                Prints("ok [:]"),
            ),
        ],
    );
    let rank = "The rank is unknown in `tensor[f32]`, and in a shape with `..`.";
    for ty in UNKNOWN_RANK {
        let map = format!("let m: map[str, {ty}] = [:]; strmap(hide(m));");
        says(
            rank,
            &[
                (&make(&format!("list[{ty}]")), Prints("ok []")),
                (&make(&format!("list[Box[{ty}]]")), Prints("ok []")),
                (&map, Prints("ok [:]")),
            ],
        );
    }
    // Such a type isn't closed either, so what is made with items carries their sizes. With
    // `_`, which is closed, it carries `_`.
    let closed = "A closed type names no variable, constant size, `..`, `unknown`, unknown rank, \
        unknown element type or weak number; an unknown size `_` may appear and is carried as \
        unknown.";
    for (ty, carried) in [
        ("tensor[f32]", "tensor[f32; 3]"),
        ("tensor[f32; ..]", "tensor[f32; 3]"),
        ("tensor[f32; .., 3]", "tensor[f32; 3]"),
        ("tensor[f32; _]", "tensor[f32; _]"),
    ] {
        let list = format!("let l: list[{ty}] = [ones(3)]; strs(hide(l));");
        let map = format!("let m: map[str, {ty}] = [\"a\": ones(3)]; strmap(hide(m));");
        let (l, m) = (
            refused(&format!("list[{carried}]")),
            refused(&format!("map[str, {carried}]")),
        );
        says(closed, &[(&list, Stops(&l)), (&map, Stops(&m))]);
    }
    let none = "What carries nothing fits any type, and keeps carrying nothing in any typed place \
        until an item enters.";
    let open = [
        "list[T]",
        "list[list[T]]",
        "list[Box[T]]",
        "list[tensor[f32; N]]",
        "list[tensor[f32; THREE]]",
        "list[Pt[N]]",
        "list[Pt[THREE]]",
        "list[tensor[f32; ..S]]",
        "list[tensor[ELEM; 3]]",
        "list[tensor[_; 3]]",
        "list[tensor[_]]",
        "list[list[_]]",
        "list[_]",
    ];
    for ty in open {
        says(none, &[(&generic(&make(ty)), Prints("ok []"))]);
    }
    says(
        none,
        &[
            ("strs(hide([]));", Prints("ok []")),
            ("strmap(hide([:]));", Prints("ok [:]")),
            (
                &generic("let m: map[str, T] = [:]; strmap(hide(m));"),
                Prints("ok [:]"),
            ),
            (
                &generic("let m: map[K, str] = [:]; strmap(hide(m));"),
                Prints("ok [:]"),
            ),
        ],
    );
    says(
        none,
        &[
            (
                "let l: list[i64] = hide([]); strs(hide(l));",
                Prints("ok []"),
            ),
            (
                "let m: map[str, i64] = hide([:]); strmap(hide(m));",
                Prints("ok [:]"),
            ),
            (
                "fn mk() -> list[i64] { hide([]) }\nfn main() { strs(hide(mk())); }",
                Prints("ok []"),
            ),
            (
                "fn e[type T](x: T) -> list[T] { let l: list[T] = []; l }\n\
                 fn main() { strs(hide(e(1_i64))); }",
                Prints("ok []"),
            ),
            (
                "struct S { l: list[i64]; }\nfn main() { let s = S(l: hide([])); strs(hide(s.l)); }",
                Prints("ok []"),
            ),
            (
                "let l: list[i64] = hide([]); let k = push(l, 1); strs(hide(pop(k)));",
                Stops(", but it is `list[i64]`"),
            ),
        ],
    );
    let i64s = || Stops(", but it is `list[i64]`");
    says(
        "One emptied by a slice or `remove` keeps the type it carried.",
        &[
            ("let l: list[i64] = [1, 2]; strs(hide(l[0..0]));", i64s()),
            ("let l: list[i64] = [1]; strs(hide(remove(l, 0)));", i64s()),
            (
                &generic("let l: list[i64] = [1]; strs(hide(l[0..0]));"),
                i64s(),
            ),
            (
                &generic("let l: list[T] = [a]; strs(hide(l[0..0]));"),
                i64s(),
            ),
            (
                "let m: map[str, i64] = [\"a\": 1]; strmap(hide(remove(m, \"a\")));",
                Stops(", but it is `map[str, i64]`"),
            ),
            // One that carried none still carries none.
            ("let e = hide([]); strs(hide(e[0..0]));", Prints("ok []")),
            (
                "let l: list[i64] = hide([]); let k: list[i64] = l[0..0]; strs(hide(k));",
                Prints("ok []"),
            ),
        ],
    );
}

/// What a value of a generic enum carries, by each type parameter (F17 of the freeze list).
/// An error shows what a value carries.
#[test]
fn enums() {
    const TWO: &str = "\
enum Two[type X, type Y] { None, One(x: X), Other(y: Y), Same(a: X, b: X), Many(l: list[X]) }
fn two(x: Two[str, str]) { print(\"ok\"); }
fn open(t: tensor[f32; _], u: tensor[f32; _]) {
    let e: Two[tensor[f32; _], str] = Two.Same(a: t, b: u);
    two(hide(e));
}
fn sizes(x: Option[tensor[i32; 2]]) { print(\"ok\"); }
fn floats(x: Option[tensor[f32; 2]]) { print(\"ok\"); }
fn lists(x: Option[list[str]]) { print(\"ok\"); }
fn first(x: Result[i64, tensor[i32; 2]]) { print(\"ok\"); }
fn second(x: Result[str, tensor[i32; 2]]) { print(\"ok\"); }
";
    let with = |body: &str| {
        if body.contains("fn main") {
            format!("{TWO}{body}")
        } else {
            format!("{TWO}fn main() {{ {body} }}")
        }
    };
    let check = |sentence: &str, cases: &[(&str, Gives)]| {
        for (body, gives) in cases {
            let gives = match gives {
                Prints(s) => Prints(s),
                Stops(s) => Stops(s),
            };
            says(sentence, &[(&with(body), gives)]);
        }
    };
    check(
        "A value of a generic enum carries something for each type parameter by itself.",
        &[
            (
                "fn g[type T](x: T) { let e: Two[i64, T] = Two.None; two(hide(e)); }\n\
                 fn main() { g(\"a\"); }",
                Stops("but it is `Two[i64, _]`"),
            ),
            (
                "fn g[type T](x: T) { let e: Two[str, T] = Two.None; two(hide(e)); }\n\
                 fn main() { g(1); }",
                Prints("ok"),
            ),
            (
                "let e: Two[i64, tensor[f32; _]] = Two.None; two(hide(e));",
                Stops("but it is `Two[i64, _]`"),
            ),
        ],
    );
    check(
        "What the line that made it writes for the parameter counts first, if that is in full and \
         no size in it is `_`.",
        &[
            // The line writes `Option[list[i64]]`, and the field's list carries nothing.
            (
                "let l: list[i64] = hide([]); let a = Option.Some(v: l); lists(hide(a));",
                Stops("but it is `Option[list[i64]]`"),
            ),
            (
                "let a: Option[list[i64]] = Option.None; lists(hide(a));",
                Stops("but it is `Option[list[i64]]`"),
            ),
            (
                "let a: Option[tensor[f32; 3]] = Option.None; floats(hide(a));",
                Stops("but it is `Option[tensor[f32; 3]]`"),
            ),
            (
                "let a: Option[Fixed] = Option.None; lists(hide(a));",
                Stops("but it is `Option[Fixed]`"),
            ),
            (
                "let a: Option[tensor[f32; _]] = Option.Some(v: ones(3)); floats(hide(a));",
                Stops("but it is `Option[tensor[f32; 3]]`"),
            ),
        ],
    );
    check(
        "Otherwise it is what the values of the fields that show the parameter carry.",
        &[
            // The line writes no type here: the checker doesn't know the field's.
            (
                "let a: Option[list[i64]] = Option.Some(v: hide([])); lists(hide(a));",
                Prints("ok"),
            ),
            (
                "let a: Option[list[i64]] = Option.Some(v: hide([])); stropt(hide(a));",
                Stops("but it is `Option[list[_]]`"),
            ),
            (
                "let e: Two[i64, str] = Two.Many(l: hide([])); two(hide(e));",
                Prints("ok"),
            ),
            (
                "let e: Two[i64, str] = Two.Many(l: hide(push([], 1))); two(hide(e));",
                Stops("but it is `Two[i64, str]`"),
            ),
            (
                "fn g[type T](x: T) { let a = Option.Some(v: x); stropt(hide(a)); }\n\
                 fn main() { g(1_i64); }",
                Stops("but it is `Option[i64]`"),
            ),
        ],
    );
    check(
        "If no field shows it, as in `Option.None` or for the second parameter of `Result.Ok`, it \
         is nothing.",
        &[
            ("lists(hide(Option.None));", Prints("ok")),
            (
                "let a: Option[tensor[f32; _]] = Option.None; sizes(hide(a));",
                Prints("ok"),
            ),
            (
                "let a: Option[Pt[_]] = Option.None; sizes(hide(a));",
                Prints("ok"),
            ),
            (
                "let a: Option[tensor[f32; THREE]] = Option.None; sizes(hide(a));",
                Prints("ok"),
            ),
            (
                "fn g(x: tensor[ELEM; ..S], y: tensor[ELEM; ..S]) { let a: Option[tensor[ELEM; \
                 ..S]] = Option.None; lists(hide(a)); }\nfn main() { g(ones(3), ones(3)); }",
                Prints("ok"),
            ),
            (
                "let r: Result[i64, tensor[f32; _]] = Result.Ok(v: 1); first(hide(r));",
                Prints("ok"),
            ),
            (
                "let r: Result[i64, tensor[f32; _]] = Result.Ok(v: 1); second(hide(r));",
                Stops("but it is `Result[i64, _]`"),
            ),
            (
                "let r: Result[i64, str] = Result.Ok(v: 1); first(hide(r));",
                Stops("but it is `Result[i64, str]`"),
            ),
        ],
    );
    // A tensor of unknown rank isn't in full.
    for ty in UNKNOWN_RANK {
        let none = format!("let a: Option[{ty}] = Option.None; lists(hide(a));");
        let boxed = format!("let a: Option[Box[{ty}]] = Option.None; lists(hide(a));");
        let some = format!("let a: Option[{ty}] = Option.Some(v: ones(3, 3)); lists(hide(a));");
        check(
            "What the line that made it writes for the parameter counts first, if that is in full \
             and no size in it is `_`. Otherwise it is what the values of the fields that show the \
             parameter carry.",
            &[
                (&none, Prints("ok")),
                (&boxed, Prints("ok")),
                (&some, Stops("but it is `Option[tensor[f32; 3, 3]]`")),
            ],
        );
    }
    check(
        "What carries nothing fits any type, and keeps carrying nothing in any typed place.",
        &[
            (
                "let a: Option[i64] = hide(Option.None); lists(hide(a));",
                Prints("ok"),
            ),
            (
                "fn same(x: Option[i64]) -> Option[i64] { x }\n\
                 fn main() { lists(hide(same(hide(Option.None)))); }",
                Prints("ok"),
            ),
            (
                "let l: list[Option[i64]] = [hide(Option.None)]; lists(hide(l[0]));",
                Prints("ok"),
            ),
        ],
    );
    check(
        "Two fields may give one parameter different sizes only where the line's type says \
         something for it other than `unknown`. The parameter then carries an open size.",
        &[
            (
                "open(ones(2), ones(3));",
                Stops("but it is `Two[tensor[f32; _], str]`"),
            ),
            (
                "open(ones(2), ones(2));",
                Stops("but it is `Two[tensor[f32; 2], str]`"),
            ),
            (
                "let e: Two[_, str] = Two.Same(a: hide(ones(2)), b: hide(ones(3)));",
                Stops("from field `a` but"),
            ),
        ],
    );
}

#[test]
fn arrays() {
    says(
        "Where an operand isn't a tensor, which only gradual code can do, the result is a list of \
         them, as `list.new` makes it.",
        &[
            ("print(both(\"x\", \"y\"));", Prints("[\"x\", \"y\"]")),
            (
                "print([\"x\", \"y\"] == both(\"x\", \"y\"), push(both(\"x\", \"y\"), \"z\"));",
                Prints("true [\"x\", \"y\", \"z\"]"),
            ),
            (
                "print(both(P(x: 1), P(x: 2)));",
                Prints("[P(x: 1), P(x: 2)]"),
            ),
            (
                "print(both(\"x\", 1));",
                Stops("a list can't hold both `str` and `{integer}`"),
            ),
        ],
    );
    let past = "can't convert 9223372036854775808 to `i64`";
    says(
        "If every item is an `{integer}` and the line's type names no other element type, a value \
         outside `i64` is a runtime error.",
        &[
            ("print(u64([1, 9223372036854775808]));", Stops(past)),
            (
                "print(both(9223372036854775808, 9223372036854775809));",
                Stops(past),
            ),
            (
                "let t: tensor[u64; 2] = [1, 9223372036854775808]; print(t);",
                Prints("[1, 9223372036854775808]"),
            ),
            (
                "print(both(1_u64, 9223372036854775808));",
                Prints("[1, 9223372036854775808]"),
            ),
        ],
    );
}

#[test]
fn integers_to_floats() {
    says(
        "An integer becomes the nearest value of a float type, rounded once, with ties to even.",
        &[
            (
                "print(f64(f16(2049)), f64(f16(2051)), f64(f16(65519)));",
                Prints("2048.0 2052.0 65504.0"),
            ),
            (
                "print(f64(f32(16777217)), f64(f32(16777219)));",
                Prints("16777216.0 16777220.0"),
            ),
            // Rounding to an `f64` first gives the next value up.
            (
                "print(i64(bf16(2549037389091700735)), i64(bf16(4629700416936869889)));",
                Prints("2540030189836959744 4647714815446351872"),
            ),
        ],
    );
    says(
        "One that is too large becomes infinity, or 448 in `f8e4m3`, with its sign.",
        &[
            (
                "print(f16(65520), f16(100000), f16(-100000), f8e5m2(61440));",
                Prints("inf inf -inf inf"),
            ),
            (
                "print(f64(f8e4m3(1000)), f64(f8e4m3(-1000)));",
                Prints("448.0 -448.0"),
            ),
        ],
    );
}

/// Where a weak integer that `div` gave may become a float (F18 of the freeze list), with a
/// program for each operation that the sentences name.
#[test]
fn integers_from_div() {
    const NO: &str = "an integer computed with `/` can't become";
    let times = |e: &str| format!("print(({e}) * 1.5);");
    let stays = |sentence: &str, exprs: &[&str]| {
        for e in exprs {
            says(sentence, &[(&times(e), Stops(NO))]);
        }
    };
    says(
        "Only `convert` makes a float from a weak integer that `div` gives.",
        &[
            ("print(f32(half(7)));", Prints("3.0")),
            ("print(f64(half([7, 8])));", Prints("[3.0, 4.0]")),
            ("print(f16(half(7)) * 1.5);", Prints("4.5")),
        ],
    );
    let elsewhere = "Anywhere else, one that would have to become a float is a runtime error.";
    stays(elsewhere, &["half(7)", "half([7, 8])", "hide(7 / 2)"]);
    for program in [
        "print(half(7) < 1.5);",
        "print(half(7) == 3.0_f32);",
        "print(maximum(half(7), 1.5));",
        "print(half([7, 8]) @ hide([1.5, 2.5]));",
        "print([hide(1.5), half(7)]);",
        "let x: f32 = half(7);",
        "print(F(v: half(7)));",
        "let mut t = hide([1.5, 2.5]); t[0] = half(7);",
        "let l: list[f32] = hide(push([], half(7)));",
        "print(push(hide(push([], 1.5_f32)), half(7)));",
        "print(eq(push([], half(7)), push([], hide(3.0))));",
    ] {
        says(elsewhere, &[(program, Stops(NO))]);
    }
    let options = "But the options `mean`, `std`, `low`, `high` and `temperature` take a number \
        of any type by its value.";
    for (option, same) in [
        ("normal(3, mean: #)", "3"),
        ("normal(3, std: #)", "3"),
        ("uniform(3, low: #)", "0"),
        ("uniform(3, high: #)", "3"),
        ("sample([0.1, 5.0, 0.2], temperature: #)", "3"),
    ] {
        let src = |n: &str| {
            let call = option.replace('#', n);
            format!("{HELPERS}fn main() {{ print({call}); }}\n")
        };
        let want = run(&src(same));
        let from_div = if same == "0" { "half(1)" } else { "half(7)" };
        for n in [
            from_div,
            &format!("hide({same}_u8)"),
            &format!("hide({same}.0_f16)"),
        ] {
            assert_eq!(run(&src(n)), want, "{option} with {n}");
        }
        says(options, &[]);
    }
    stays(
        "The same holds for a weak integer that `add`, `sub`, `mul`, `div`, `rem`, `pow`, \
         `bitand`, `bitor` or `bitxor` computes with such a one on either side, `shl` or `shr` \
         with one on the left, or `neg`, `not`, `round`, `floor`, `ceil` or `reshape` from one.",
        &[
            "half(7) + 0",
            "hide(0) + half(7)",
            "half(7) - 0",
            "hide(9) - half(7)",
            "half(7) * 1",
            "hide(2) * half(7)",
            "half(7) / 1",
            "hide(9) / half(7)",
            "half(7) % 5",
            "hide(7) % half(9)",
            "half(7) ** 2",
            "hide(2) ** half(7)",
            "half(7) & 3",
            "hide(3) & half(7)",
            "half(7) | 1",
            "hide(1) | half(7)",
            "half(7) ^ 1",
            "hide(1) ^ half(7)",
            "half(7) << 1",
            "half(7) >> 1",
            "-half(7)",
            "!half(7)",
            "round(half(7))",
            "floor(half(7))",
            "ceil(half(7))",
            "reshape(half([7, 8]), 2, 1)",
        ],
    );
    says(
        "It also holds for a tensor that was one before an `index_set`, whatever is written into \
         it.",
        &[
            (
                "let mut t = half([7, 8]); t[0] = 1; print(t * 1.5);",
                Stops(NO),
            ),
            (
                "let mut t = half([7, 8]); t[0..2] = [1, 2]; print(t * 1.5);",
                Stops(NO),
            ),
            // Written without `hide`, `t` would be an `i64` tensor, and the line an error.
            (
                "let mut t = hide([1, 2]); t[0] = half(7); print(t * 1.5);",
                Prints("[4.5, 3.0]"),
            ),
        ],
    );
    let on = "One that is only handed on, as by a variable, a call or an item of a list, stays \
        what it is.";
    for program in [
        "let mut a = hide(1); a = half(7); print(a * 1.5);",
        "print(hide(half(7)) * 1.5);",
        "print(push([], half(7))[0] * 1.5);",
        "print(last(push([], half(7))) * 1.5);",
        "print(hide([\"a\": half(7)])[\"a\"] * 1.5);",
        "print(hide(Box(v: half(7))).v * 1.5);",
        "let H = half(7);\nfn main() { print(H * 1.5); }",
    ] {
        says(on, &[(program, Stops(NO))]);
    }
    let other = "What any other operation gives, such as `abs`, `sum`, `maximum`, `matmul`, \
        `array`, or `index` on a tensor, may become a float.";
    for (e, want) in [
        ("8 << half(7)", "96.0"),
        ("hide(8) << half(7)", "96.0"),
        ("hide(8) >> half(3)", "6.0"),
        ("abs(half(7))", "4.5"),
        ("sum(half([7, 8]))", "10.5"),
        ("sum(half(7))", "4.5"),
        ("max(half([7, 8]))", "6.0"),
        ("min(half([7, 8]))", "4.5"),
        ("maximum(half(7), 1)", "4.5"),
        ("minimum(half(7), 9)", "4.5"),
        ("half([7, 8]) @ hide([1, 2])", "16.5"),
        ("[half(7), half(9)]", "[4.5, 6.0]"),
        ("half([7, 8])[0]", "4.5"),
        ("half([7, 8])[0..1]", "[4.5]"),
        ("expand(half(7), 2)", "[4.5, 4.5]"),
        ("transpose(half([[7, 8]]))", "[[4.5], [6.0]]"),
    ] {
        says(other, &[(&times(e), Prints(want))]);
    }
}

#[test]
fn comparing_values_with_parts() {
    says(
        "`eq` and `ne` of two structs, enums, lists or maps give one `bool`. Structs are equal if \
         their fields are, enums if they are the same variant with equal fields, lists if they \
         have the same length and equal items, and maps if they have the same keys with equal \
         values, in any order.",
        &[
            (
                "print(P(x: 1) == P(x: 1), P(x: 1) == P(x: 2), P(x: 1) != P(x: 2));",
                Prints("true false true"),
            ),
            (
                "print(E.A == E.A, E.A == E.B(n: 1), E.B(n: 1) == E.B(n: 1), E.B(n: 1) == E.B(n: 2));",
                Prints("true false true false"),
            ),
            (
                "print([\"a\"] == [\"a\"], [\"a\"] == [\"b\"], [\"a\"] != [\"a\", \"b\"]);",
                Prints("true false true"),
            ),
            (
                "print([\"a\": 1, \"b\": 2] == [\"b\": 2, \"a\": 1], [\"a\": 1] == [\"a\": 2], \
                 [\"a\": 1] == [\"b\": 1]);",
                Prints("true false false"),
            ),
        ],
    );
    says(
        "Parts that are numbers compare as scalars do: a NaN equals nothing, and `0.0` equals \
         `-0.0`.",
        &[(
            "let n = 0.0 / 0.0; print(F(v: n) == F(v: n), F(v: n) != F(v: n), F(v: 0.0) == \
             F(v: -0.0), [\"a\": n] == [\"a\": n]);",
            Prints("false true true false"),
        )],
    );
    says(
        "The first difference decides, and what comes after it isn't looked at.",
        &[
            (
                "struct G[type A, type B] { a: A; b: B; }\nfn main() { \
                 print(eq(G(a: \"x\", b: 1), G(a: \"y\", b: \"z\"))); }",
                Prints("false"),
            ),
            (
                "struct G[type A, type B] { a: A; b: B; }\nfn main() { \
                 print(eq(G(a: 1, b: \"x\"), G(a: \"z\", b: \"y\"))); }",
                Stops("`==` compares two values of one type"),
            ),
        ],
    );
    says(
        "Lists and maps of different lengths differ before any item is looked at.",
        &[
            (
                "print(eq(push([], 1), push(push([], \"a\"), \"b\")));",
                Prints("false"),
            ),
            (
                "print(eq(hide([\"a\": 1]), hide([\"a\": \"x\", \"b\": \"y\"])));",
                Prints("false"),
            ),
        ],
    );
    let two = "`==` compares two values of one type";
    says(
        "Two parts of different kinds, declarations or number types are a runtime error, if the \
         comparison reaches them.",
        &[
            ("print(eq(push([], 1), push([], \"a\")));", Stops(two)),
            ("print(eq(P(x: 1), Q(x: 1)));", Stops(two)),
            ("print(ne(E.A, P(x: 1)));", Stops(two)),
            (
                "print(eq(push([], 1_u8), push([], 1_i64)));",
                Stops("`==` needs one element type on both sides"),
            ),
        ],
    );
    says(
        "So are two parts that `eq` doesn't compare: tensors of rank 1 or more, ranges, `()` and \
         layers.",
        &[
            (
                "print(eq(push([], ones(2)), push([], ones(2))));",
                Stops("is a tensor"),
            ),
            (
                "print(eq(push([], hide(0..3)), push([], hide(0..3))));",
                Stops("not `range` and `range`"),
            ),
            (
                "fn u() {}\nfn main() { print(eq(push([], hide(u())), push([], hide(u())))); }",
                Stops("not `()` and `()`"),
            ),
            (
                "layer D { param w: tensor[f32; 1]; }\nfn main() { let d = D(w: [1.0]); \
                 print(eq(push([], hide(d)), push([], hide(d)))); }",
                Stops("not `D` and `D`"),
            ),
        ],
    );
}

#[test]
fn comparing_maps() {
    // One value can't be compared, and the other differs: `b` in the last map, `a` in the
    // first one.
    let maps = |r: &str| {
        format!(
            "let l: map[str, list[i64]] = [\"a\": [1], \"b\": [1]]; \
             let r: map[str, list[str]] = {r}; print(eq(hide(l), hide(r)));"
        )
    };
    let (last, first, other) = (
        maps("[\"a\": [\"x\"], \"b\": [\"x\", \"y\"]]"),
        maps("[\"a\": [\"x\", \"y\"], \"b\": [\"x\"]]"),
        maps("[\"a\": [\"x\"], \"c\": [\"x\"]]"),
    );
    says(
        "The keys of two maps are looked at before any value, and a key that only one of them has \
         is a difference. The values then follow in the left map's order, each one completely \
         before the next.",
        &[
            (&other, Prints("false")),
            (&first, Prints("false")),
            (&last, Stops("not `i64` and `str`")),
            // Two items inside `a` can't be compared, and `b` differs already in its length.
            (
                "let l = [\"a\": push([], push([], 1)), \"b\": push([], push([], 1))]; \
                 let r: map[str, list[list[str]]] = [\"a\": push([], push([], \"x\")), \"b\": []]; \
                 print(eq(hide(l), hide(r)));",
                Stops("not `i64` and `str`"),
            ),
        ],
    );
    says(
        "Keys of different kinds, declarations or number types differ, which is no error.",
        &[
            (
                "print(eq(hide([\"a\": 1]), hide([1: 1])), eq(hide([true: 1]), hide([1: 1])));",
                Prints("false false"),
            ),
            (
                "print(eq(hide([P(x: 1): 1]), hide([Q(x: 1): 1])));",
                Prints("false"),
            ),
            (
                "print(eq(hide([1_u8: 1]), hide([1_i64: 1])));",
                Prints("false"),
            ),
            (
                "print(eq(hide([push([], 1_u8): 1]), hide([push([], 1_i64): 1])));",
                Prints("false"),
            ),
            // `[1: 1]` is a `map[i64, i64]`: only a number that comes in untyped is weak.
            ("print(eq(hide([1_u8: 1]), hide([1: 1])));", Prints("false")),
        ],
    );
    let weak = |weak: &str, typed: &str| {
        format!(
            "let a = hide([{weak}: 1]); let b = hide([{typed}: 1]); \
             print(eq(a, b), eq(b, a), ne(a, b));"
        )
    };
    let same = "A weak integer equals a typed one of the same value.";
    for (a, b, prints) in [
        ("hide(1)", "1_u8", "true true false"),
        ("hide(1)", "1_i64", "true true false"),
        ("push([], hide(1))", "push([], 1_u8)", "true true false"),
        (
            "Option.Some(v: hide(1))",
            "Option.Some(v: 1_u8)",
            "true true false",
        ),
        ("hide(1)", "2_u8", "false false true"),
        ("hide(300)", "1_u8", "false false true"),
    ] {
        says(same, &[(&weak(a, b), Prints(prints))]);
    }
}

/// `==` of two maps compares what the keys hold, and a lookup the types they carry
/// (decision 311).
#[test]
fn keys_that_hold_the_same() {
    let sentence = "`eq` compares what two keys hold, and not the types they carry. So two empty \
        lists, two `Option.None`, or `Result.Ok(v: 1)` of `Result[i64, u8]` and of \
        `Result[i64, str]` are equal, although a lookup of one in the other's map is a runtime \
        error.";
    let ok = "Result.Ok(v: 1)";
    for (a, x, b, y, equal) in [
        ("list[u8]", "[]", "list[str]", "[]", true),
        (
            "Option[u8]",
            "Option.None",
            "Option[str]",
            "Option.None",
            true,
        ),
        ("Result[i64, u8]", ok, "Result[i64, str]", ok, true),
        (
            "Option[list[u8]]",
            "Option.Some(v: [])",
            "Option[list[str]]",
            "Option.Some(v: [])",
            true,
        ),
        // Another number type, and another declaration.
        ("Result[i64, u8]", ok, "Result[u8, u8]", ok, false),
        ("E", "E.A", "Other", "Other.A", false),
        ("E", "E.B(n: 1)", "Other", "Other.B(n: 1)", false),
    ] {
        let program = |body: &str| {
            format!(
                "enum Other {{ A, B(n: i64) }}\n\
                 fn a() -> {a} {{ {x} }}\nfn b() -> {b} {{ {y} }}\n\
                 fn main() {{ let m = hide([a(): 1]); let n = hide([b(): 1]); {body} }}"
            )
        };
        let compared = program("print(eq(m, n), eq(n, m), ne(m, n));");
        let prints = if equal {
            "true true false"
        } else {
            "false false true"
        };
        says(sentence, &[(&compared, Prints(prints))]);
        let (in_a, in_b) = (
            format!("this map's keys are `{a}`, not `{b}`"),
            format!("this map's keys are `{b}`, not `{a}`"),
        );
        for look in [
            "K[hide(V)]",
            "get(K, hide(V))",
            "has(K, hide(V))",
            "remove(K, hide(V))",
        ] {
            let ask = |map: &str, key: &str| {
                program(&format!(
                    "print({});",
                    look.replace('K', map).replace('V', key)
                ))
            };
            says(sentence, &[(&ask("m", "b()"), Stops(&in_a))]);
            says(sentence, &[(&ask("n", "a()"), Stops(&in_b))]);
        }
    }
}

/// What a lookup in a map takes as a key (F16), for each of the four operations.
#[test]
fn keys_of_a_map() {
    let look = |op: &str, map: &str, key: &str| {
        let ask = match op {
            "index" => "print(m[k]);",
            "get" => {
                "print(match get(m, k) { Option.None => \"none\", Option.Some(v: _) => \"some\", });"
            }
            "has" => "print(has(m, k));",
            "remove" => "print(len(remove(m, k)));",
            _ => "m[k] = 9; print(len(m));",
        };
        format!("let mut m = hide({map}); let k = hide({key}); {ask}")
    };
    let takes = "`index`, `get`, `has` and `remove` on a map take only the keys that `index_set` \
        could store in it.";
    // A key that the map has, and one that it could have.
    for (op, found, missing) in [
        ("index", "7", Stops("isn't in this map")),
        ("get", "some", Prints("none")),
        ("has", "true", Prints("false")),
        ("remove", "0", Stops("isn't in this map")),
        ("index_set", "1", Prints("2")),
    ] {
        let cases = [
            look(op, "[1_u8: 7]", "1_u8"),
            look(op, "[1_u8: 7]", "hide(1)"),
            look(op, "[push([], 1_u8): 7]", "push([], hide(1))"),
        ];
        for case in &cases {
            says(takes, &[(case, Prints(found))]);
        }
        says(takes, &[(&look(op, "[1_u8: 7]", "2_u8"), missing)]);
    }
    // Each of these is an error for a write, so it is one for a lookup.
    let error_of = |body: &str| common::error(&format!("{HELPERS}fn main() {{ {body} }}\n"));
    let refuses = "Any other key is a runtime error, whether or not the map holds an equal number.";
    for (map, key, error) in [
        // With an equal number in the map, and without one.
        ("[1: 7]", "1_u8", "this map's keys are `i64`, not `u8`"),
        ("[1: 7]", "2_u8", "this map's keys are `i64`, not `u8`"),
        ("[1: 7]", "1.0", "this map's keys are `i64`, not `{float}`"),
        ("[1: 7]", "1.5", "this map's keys are `i64`, not `{float}`"),
        ("[1: 7]", "ones(2, 3)", "this map's keys are `i64`"),
        ("[1: 7]", "zeros(0)", "this map's keys are `i64`"),
        ("[1: 7]", "\"a\"", "this map's keys are `i64`, not `str`"),
        ("[push([], 1): 7]", "push([], 1_u8)", "not `list[u8]`"),
        (
            "[Option.Some(v: 1): 7]",
            "Option.Some(v: 1_u8)",
            "not `Option[u8]`",
        ),
        ("[P(x: 1): 7]", "Q(x: 1)", "not `Q`"),
        // No map can have these.
        ("[:]", "[1]", "can't be a map's key"),
        ("[:]", "1.5", "can't have a float inside"),
        (
            "[:]",
            "Result.Ok(v: 1.5)",
            "a map's key can't have a float inside, and this one is `Result[f32, _]`",
        ),
        // The write would give 300 the type `u8`.
        (
            "[hide(1): 7, hide(300): 8]",
            "1_u8",
            "is 300, and `u8` holds only 0 to 255",
        ),
    ] {
        for op in ["index", "get", "has", "remove"] {
            says(refuses, &[(&look(op, map, key), Stops(error))]);
        }
        // A write names the key's type too, in words of its own.
        let write = look("index_set", map, key);
        let written = error_of(&write);
        let refused = [
            "can't put a key of type",
            "can't be a map's key",
            "float inside",
            "holds only",
        ];
        assert!(
            refused.iter().any(|r| written.contains(r)),
            "{write}: {written}"
        );
    }
    let except = "The one exception is a weak integer that the map's key type can't hold, also \
        inside a key: the map doesn't have that key.";
    for (map, key) in [
        ("[1_u8: 7]", "hide(300)"),
        ("[1_u8: 7]", "hide(-1)"),
        ("[1: 7]", "hide(9223372036854775808)"),
        ("[push([], 1_u8): 7]", "push([], hide(300))"),
        ("[Option.Some(v: 1_u8): 7]", "Option.Some(v: hide(300))"),
    ] {
        for (op, gives) in [
            ("index", Stops("isn't in this map")),
            ("get", Prints("none")),
            ("has", Prints("false")),
            ("remove", Stops("isn't in this map")),
            ("index_set", Stops("holds only")),
        ] {
            says(except, &[(&look(op, map, key), gives)]);
        }
    }
}

#[test]
fn the_order_of_a_map() {
    says(
        "A map keeps its entries in the order their keys were first added, which `keys`, `values` \
         and `print` follow.",
        &[(
            "let mut m = [\"b\": 1, \"a\": 2]; m[\"0\"] = 3; print(m, keys(m), values(m));",
            Prints("[\"b\": 1, \"a\": 2, \"0\": 3] [\"b\", \"a\", \"0\"] [1, 2, 3]"),
        )],
    );
    says(
        "Replacing a value keeps the key's place. Removing a key and adding it again puts it at \
         the end.",
        &[
            (
                "let mut m = [\"b\": 1, \"a\": 2]; m[\"b\"] = 9; print(m);",
                Prints("[\"b\": 9, \"a\": 2]"),
            ),
            (
                "let mut m = [\"b\": 1, \"a\": 2]; m = remove(m, \"b\"); m[\"b\"] = 9; print(m);",
                Prints("[\"a\": 2, \"b\": 9]"),
            ),
        ],
    );
    says(
        "In `map.new`, a key that comes twice keeps its first place and its last value.",
        &[(
            "let m = [\"a\": 1, \"b\": 2, hide(\"a\"): 3]; print(m);",
            Prints("[\"a\": 3, \"b\": 2]"),
        )],
    );
}

#[test]
fn shapes_of_matmul() {
    // Prints the shape of a product, whose rank is `rank`.
    let shape = |a: &str, b: &str, rank: usize| {
        let sizes: Vec<String> = (0..rank).map(|i| format!("len(t, axis: {i})")).collect();
        format!(
            "let t = mm(ones({a}), ones({b})); print({});",
            sizes.join(", ")
        )
    };
    let cases = [
        (shape("2, 3", "3, 5", 2), "2 5"),
        (shape("4, 2, 3", "4, 3, 5", 3), "4 2 5"),
        (shape("6, 4, 2, 3", "4, 3, 5", 4), "6 4 2 5"),
        (shape("2, 3", "4, 3, 5", 3), "4 2 5"),
    ];
    let cases: Vec<(&str, Gives)> = cases.iter().map(|(p, w)| (p.as_str(), Prints(w))).collect();
    says(
        "**`matmul`** of `[…, n, k]` and `[…, k, m]` gives `[…, n, m]`.",
        &cases,
    );
    says(
        "**`matmul`** of `[…, n, k]` and `[…, k, m]` gives",
        &[(
            "print(mm(ones(2, 3), ones(4, 5)));",
            Stops("inner dimensions don't match"),
        )],
    );
    says(
        "A left side of rank 1 is a row and a right side of rank 1 a column, and the result \
         doesn't have that dimension.",
        &[
            (
                "print(mm([1.0, 2.0], [[1.0, 2.0, 3.0], [4.0, 5.0, 6.0]]), \
                 mm([[1.0, 2.0], [3.0, 4.0]], [5.0, 6.0]), mm([1.0, 2.0], [3.0, 4.0]));",
                Prints("[9.0, 12.0, 15.0] [17.0, 39.0] 11.0"),
            ),
            (
                "let t = mm(ones(3), ones(4, 3, 5)); print(len(t), len(t, axis: 1));",
                Prints("4 5"),
            ),
        ],
    );
    let batch = "the batch dimensions of `@` don't match";
    says(
        "The dimensions before the last two are combined as in broadcasting, so a batch dimension \
         of size 1 isn't stretched. A scalar on either side is a runtime error.",
        &[
            ("print(mm(ones(1, 2, 3), ones(4, 3, 5)));", Stops(batch)),
            ("print(mm(ones(4, 2, 3), ones(1, 3, 5)));", Stops(batch)),
            (
                "print(mm(2.0, ones(2)));",
                Stops("needs tensors of rank 1 or more"),
            ),
            (
                "print(mm(ones(2), 2.0));",
                Stops("needs tensors of rank 1 or more"),
            ),
        ],
    );
}

/// What a name without brackets counts as, where a line makes an empty container or a
/// variant without a value. The IR prints such a name as it was written, `list[@M]`.
#[test]
fn names_without_brackets() {
    let declared = "struct M[N] { v: tensor[f32; N]; }\n\
        struct B[type T] { v: T; }\n\
        struct Both[N, type T] { v: tensor[f32; N]; w: T; }\n\
        layer L { param w: tensor[f32; D]; \
        fn forward(self, x: tensor[f32; D]) -> tensor[f32; D] { x .* self.w } }\n\
        fn sized(x: list[M[3]]) { print(\"ok\", x); }\n\
        fn layers(x: list[L]) { print(\"ok []\"); }\n";
    let check = |sentence: &str, ty: &str, to: &str, fine: bool| {
        let empty = match ty.split('[').next() {
            Some("Option") => "Option.None",
            Some("map") => "[:]",
            _ => "[]",
        };
        let program =
            format!("{declared}fn main() {{ let a: {ty} = {empty}; let b = hide(a); {to}(b); }}");
        let printed = format!("ok {empty}");
        // The error says what the container carries.
        let carried = refused(&ty.replace("M]", "M[_]]"));
        let gives = if fine {
            Prints(&printed)
        } else {
            Stops(&carried)
        };
        says(sentence, &[(&program, gives)]);
    };
    let bare = "In both rules, the name of a struct or an enum without brackets counts as if its \
        sizes were written as `_` and its type arguments as `unknown`.";
    for (ty, to, fine) in [
        // A size that is `_` is in full for a list or a map, and not for an enum.
        ("Option[M]", "stropt", true),
        ("Option[M[_]]", "stropt", true),
        ("Option[M[3]]", "stropt", false),
        ("list[M]", "strs", false),
        ("list[M]", "sized", true),
        ("list[M[_]]", "strs", false),
        ("map[str, M]", "strmap", false),
        // `unknown` is in full for neither.
        ("list[B]", "strs", true),
        ("list[Option]", "strs", true),
        ("list[Both]", "strs", true),
        ("map[str, B]", "strmap", true),
        ("Option[B]", "stropt", true),
        ("Option[Option]", "stropt", true),
    ] {
        check(bare, ty, to, fine);
    }
    let layer = "The name of a layer is always in full, although it never shows its sizes.";
    for (ty, to, fine) in [
        ("Option[L]", "stropt", false),
        ("list[L]", "strs", false),
        ("list[L]", "layers", true),
        ("map[str, L]", "strmap", false),
    ] {
        check(layer, ty, to, fine);
    }
}

/// Every float type, shape and side of the zeros (decision 309).
#[test]
fn products_are_added_to_zero() {
    let sentence = "`matmul` and `unembed` add their products to `0.0`, so a result whose \
        products are all `-0.0` is `0.0`.";
    for t in ["f64", "f32", "f16", "bf16", "f8e4m3", "f8e5m2"] {
        // The products are -0.0, and `sum` of them starts from the first.
        let sum = format!("print(sum({t}(-zeros(3)) .* {t}(ones(3))));");
        says(sentence, &[(&sum, Prints("-0.0"))]);
        for n in [1, 3, 8, 17, 64] {
            let zeros = |shape: &str| format!("{t}(-zeros({shape}{n}))");
            let ones = |shape: &str| format!("{t}(ones({shape}{n}))");
            for (expr, gives) in [
                (format!("{} @ {}", zeros(""), ones("")), "0.0"),
                (format!("{} @ {}", ones(""), zeros("")), "0.0"),
                (format!("{} @ {}", zeros("2, "), ones("")), "[0.0, 0.0]"),
                (format!("{} @ {t}(ones({n}, 2))", zeros("")), "[0.0, 0.0]"),
                (
                    format!("{} @ {t}(ones({n}, 1))", zeros("2, 1, ")),
                    "[[[0.0]], [[0.0]]]",
                ),
                (
                    format!("unembed({}, {})", zeros(""), ones("2, ")),
                    "[0.0, 0.0]",
                ),
                (
                    format!("unembed({}, {})", ones(""), zeros("2, ")),
                    "[0.0, 0.0]",
                ),
            ] {
                says(sentence, &[(&format!("print({expr});"), Prints(gives))]);
            }
        }
        says(
            sentence,
            &[(
                &format!("print({t}(ones(0)) @ {t}(ones(0)));"),
                Prints("0.0"),
            )],
        );
    }
    says(
        sentence,
        &[("print(mm(hide([-0.0]), hide([1.0])));", Prints("0.0"))],
    );
}

#[test]
fn products_are_rounded_before_they_are_added() {
    // Fused, these would be the error of `x * x`: 2^-46 and 2^-104.
    says(
        "Each product is rounded to that type before it is added, so no multiplication and \
         addition are fused into one.",
        &[
            (
                "let x = 1.0000001192092896_f32; print(x > 1.0, mm([[-1.0_f32, x]], [[x * x], [x]]));",
                Prints("true [[0.0]]"),
            ),
            (
                "let x = 1.0000000000000002_f64; print(x > 1.0, mm([[-1.0_f64, x]], [[x * x], [x]]));",
                Prints("true [[0.0]]"),
            ),
        ],
    );
}

#[test]
fn numbers_a_match_tries() {
    const F: &str = "\
fn a(x) -> i64 { match x { 5 => 1, 0..300 => 2, _ => 3, } }
fn b(x) -> i64 { match x { 1 | 300 => 1, _ => 3, } }
fn c(x) -> i64 { match x { 300 | 1 => 1, _ => 3, } }
fn d(x) -> i64 { match x { 10..300 => 1, _ => 3, } }
fn e(x) -> i64 { match x { 300 => 1, _ => 3, } }
fn o(x) -> i64 { match x { 200.. => 1, ..0 => 2, _ => 3, } }
";
    let with = |call: &str| format!("{F}fn main() {{ print({call}); }}");
    let of = |calls: [&'static str; 4]| calls.map(with);
    let [a5, b1, a6, c1] = of(["a(5_u8)", "b(1_u8)", "a(6_u8)", "c(1_u8)"]);
    let too_big = "the pattern `300` doesn't fit `u8`";
    says(
        "Arms are tried in order, and the alternatives of an arm from left to right. Nothing after \
         the first one that matches is tried.",
        &[(&a5, Prints("1")), (&b1, Prints("1"))],
    );
    says(
        "Where the value's type isn't known, trying a number that its type at run time can't hold \
         is a runtime error.",
        &[(&a6, Stops(too_big)), (&c1, Stops(too_big))],
    );
    let [d5, o5, o250, a6i] = of(["d(5_u8)", "o(5_i8)", "o(250_u8)", "a(6_i64)"]);
    says(
        "Trying a range tries each bound that it has.",
        &[
            (&d5, Stops(too_big)),
            (&o5, Stops("the pattern `200` doesn't fit `i8`")),
            (&o250, Prints("1")),
            (&a6i, Prints("2")),
        ],
    );
    says(
        "A weak number can be compared with any of them.",
        &[(&with("e(300), e(5)"), Prints("1 3"))],
    );
}

#[test]
fn limits() {
    const DOWN: &str = "fn down(n: i64) -> i64 { if n == 0 { 0 } else { down(n - 1) } }\n";
    let with = |rest: &str| format!("{DOWN}{rest}");
    let (main, main_past, global, global_past) = (
        with("fn main() { print(down(999)); }"),
        with("fn main() { print(down(1000)); }"),
        with("let G = down(999);\nfn main() { print(G); }"),
        with("let G = down(1000);\nfn main() { print(G); }"),
    );
    let past = "too many nested calls: the limit is 1000";
    says(
        "to no fewer than 1,000 calls and 5,000 blocks. One more is a runtime error at that op.",
        &[(&main, Prints("0")), (&main_past, Stops(past))],
    );
    // A `get_or` that is read in place counts as the call that it is written as (F14).
    let in_place = |n: usize| {
        format!(
            "fn f(n: i64) {{ if n > 0 {{ f(n - 1); }} else {{ let mut m: map[str, list[i64]] = [:]; \
             m[\"a\"] = push(get_or(m, \"a\", []), 1); print(m); }} }}\nfn main() {{ f({n}); }}"
        )
    };
    says(
        "One more is a runtime error at that op.",
        &[
            (&in_place(998), Prints("[\"a\": [1]]")),
            (&in_place(999), Stops(past)),
        ],
    );
    says(
        "`main` isn't counted as a call, and neither is a global's body.",
        &[(&global, Prints("0")), (&global_past, Stops(past))],
    );
    // 5 open blocks in each of 1,000 calls is the limit: one more in the last is too many.
    let blocks = |extra: &str| {
        format!(
            "fn f(n: i64) -> i64 {{\n    let mut r = 0;\n    if true {{ match n {{ _ => {{ \
             for i in 0..1 {{ let mut go = true; while go {{ go = false; {extra} }} }} }} }} }}\n    \
             r\n}}\nfn main() {{ print(f(999)); }}"
        )
    };
    let sides = |inner: &str| {
        format!(
            "fn g(n: i64) -> _ {{ if n == 0 {{ true }} else {{ hide(true) && (hide(false) || \
             ({inner})) }} }}\nfn main() {{ print(g(999)); }}"
        )
    };
    let step = "if n > 0 { r = f(n - 1); } else { r = 0; }";
    let deeper = "if n > 0 { r = f(n - 1); } else { if true { r = 0; } }";
    says(
        "A block is a region of an `if`, a `match` arm, a loop's condition or body, or the right \
         side of `and_then` or `or_else`.",
        &[
            (&blocks(step), Prints("0")),
            (
                &blocks(deeper),
                Stops("more than 5000 blocks are open at once"),
            ),
            // An `else` and the right sides of `and_then` and `or_else`, 5 and 6 per call.
            (
                &sides("hide(true) && (hide(false) || g(n - 1))"),
                Prints("true"),
            ),
            (
                &sides("hide(true) && (hide(false) || (hide(true) && g(n - 1)))"),
                Stops("more than 5000 blocks are open at once"),
            ),
        ],
    );
}

/// The special values of Annex F that need no last bits. Each row is a function of
/// 0, -0, infinity, -infinity, NaN and -1.
#[test]
fn special_values_of_the_math_functions() {
    let functions = "let i = T(1.0 / 0.0); let n = T(0.0 / 0.0); let z = T(0.0); let o = T(1.0); \
        for x in [z, -z, i, -i, n, -o] { print(exp(x) .* T(x != -o), log(x), sqrt(x), \
        sin(x) .* T(x != -o), cos(x) .* T(x != -o), tanh(x) .* T(x != -o)); }";
    // `exp`, `sin`, `cos` and `tanh` of -1 are ordinary values, so they are left out.
    let want = "\
1.0 -inf 0.0 0.0 1.0 0.0
1.0 -inf -0.0 -0.0 1.0 -0.0
inf inf inf NaN NaN 1.0
0.0 NaN NaN NaN NaN -1.0
NaN NaN NaN NaN NaN NaN
0.0 NaN NaN -0.0 0.0 -0.0";
    let powers = "let i = T(1.0 / 0.0); let mi = -i; let n = T(0.0 / 0.0); let z = T(0.0); \
        let mz = -z; let o = T(1.0); let mo = -o; let h = T(0.5); let t = T(3.0); let mt = -t; \
        let two = T(2.0); let mh = -h; \
        print(o ** n, o ** i, n ** z, n ** mz, mo ** i, mo ** mi); \
        print(h ** i, h ** mi, t ** i, t ** mi, z ** i, z ** mi); \
        print(z ** mt, mz ** mt, z ** mh, mz ** mh, z ** t, mz ** t, z ** h, mz ** h); \
        print(mi ** t, mi ** mt, mi ** two, mi ** h, i ** h, i ** mh); \
        print(mt ** h, n ** o, t ** n, mt ** t);";
    let want_powers = "\
1.0 1.0 1.0 1.0 1.0 1.0
0.0 inf inf 0.0 0.0 inf
inf -inf inf inf 0.0 -0.0 0.0 0.0
-inf -0.0 inf inf inf 0.0
NaN NaN NaN -27.0";
    let sentence = "For zeros, infinities, NaN and arguments outside the domain, `exp`, `log`, \
        `sqrt`, `sin`, `cos`, `tanh` and `pow` of floats give what Annex F of the C standard says, \
        in the `f32` or `f64` they compute in.";
    for t in ["f32", "f64", "f16", "bf16"] {
        let (f, p) = (
            functions.replace("T(", &format!("{t}(")),
            powers.replace("T(", &format!("{t}(")),
        );
        says(sentence, &[(&f, Prints(want)), (&p, Prints(want_powers))]);
    }
    says(
        "So `pow(1, y)` and `pow(x, 0)` are 1 even when the other operand is a quiet NaN, and \
         `log(0)` is -infinity, which becomes -448 in `f8e4m3`.",
        &[(
            "let n = f8e4m3(0.0 / 0.0); print(f64(f8e4m3(1.0) ** n), f64(n ** f8e4m3(0.0)), \
             f64(log(f8e4m3(0.0))));",
            Prints("1.0 1.0 -448.0"),
        )],
    );
}

#[test]
fn equal_numbers_and_nothing() {
    says(
        "`max`, `min` and `argmax`, with and without `axis`, take the first of equal numbers, and \
         `maximum` and `minimum` their first operand. So `max([0.0, -0.0])` and `minimum(0.0, \
         -0.0)` are 0.0.",
        &[
            (
                "print(max([0.0, -0.0]), max([-0.0, 0.0]), min([0.0, -0.0]), min([-0.0, 0.0]));",
                Prints("0.0 -0.0 0.0 -0.0"),
            ),
            (
                "let t = [[0.0, -0.0], [-0.0, 0.0]]; print(max(t, axis: 0), max(t, axis: 1), \
                 min(t, axis: 0), min(t, axis: 1));",
                Prints("[0.0, -0.0] [0.0, -0.0] [0.0, -0.0] [0.0, -0.0]"),
            ),
            (
                "print(argmax([1.0, 2.0, 2.0]), argmax([[0.0, -0.0], [-0.0, 0.0]], axis: 0));",
                Prints("1 [0, 0]"),
            ),
            (
                "print(maximum(0.0, -0.0), maximum(-0.0, 0.0), minimum(0.0, -0.0), \
                 minimum(-0.0, 0.0));",
                Prints("0.0 -0.0 0.0 -0.0"),
            ),
        ],
    );
    says(
        "A NaN wins over every number.",
        &[(
            "let n = 0.0 / 0.0; let i = 1.0 / 0.0; print(max([i, n]), min([n, -i]), \
             maximum(i, n), minimum(n, 1.0), argmax([i, n, i]));",
            Prints("NaN NaN NaN NaN 1"),
        )],
    );
    says(
        "`max`, `min` and `argmax` of nothing are runtime errors.",
        &[
            ("print(max(zeros(0)));", Stops("`max` of an empty tensor")),
            (
                "print(min(zeros(2, 0), axis: 1));",
                Stops("`min` of an empty tensor"),
            ),
            (
                "print(argmax(zeros(0)));",
                Stops("`argmax` of an empty tensor"),
            ),
        ],
    );
    says(
        "`sum` of nothing is 0, or 0.0 for floats, `norm` of nothing is 0.0, and `mean` of \
         nothing is NaN, for an empty tensor and along an empty `axis`.",
        &[
            (
                "print(sum(i64(zeros(0))), sum(zeros(0)), norm(zeros(0)), mean(zeros(0)));",
                Prints("0 0.0 0.0 NaN"),
            ),
            (
                "let t = zeros(2, 0); print(sum(t, axis: 1), norm(t, axis: 1), mean(t, axis: 1));",
                Prints("[0.0, 0.0] [0.0, 0.0] [NaN, NaN]"),
            ),
        ],
    );
    says(
        "A `sum` of something starts from its first element, so `sum([-0.0])` is -0.0.",
        &[(
            "print(sum([-0.0]), sum([-0.0, -0.0]));",
            Prints("-0.0 -0.0"),
        )],
    );
}

#[test]
fn remove_of_a_map() {
    says(
        "| `remove %m, %k` of a map | | `%m` without the key `%k`; a missing key is a runtime \
         error. The prelude declares only the list's form. On an operand of type `unknown`, the \
         value decides which form it is: `%k` may have any type, and the line's type is \
         `unknown` |",
        &[
            (
                "print(remove([\"a\": 1, \"b\": 2], \"a\"));",
                Prints("[\"b\": 2]"),
            ),
            ("print(remove([\"a\": 1], \"c\"));", Stops("\"c\"")),
            // The same line removes a key from a map and an index from a list.
            (
                "fn at_1(x) -> _ { remove(x, 1) }\n\
                 fn main() { print(at_1([0: 5, 1: 6])); print(at_1(push(push([], 5), 6))); }",
                Prints("[0: 5]\n[5]"),
            ),
            (
                "print(remove(hide([\"a\": 1, \"b\": 2]), hide(\"a\")));",
                Prints("[\"b\": 2]"),
            ),
            ("print(remove(hide([1: 2]), 3));", Stops("3")),
            (
                "print(remove(hide(push([], 5)), \"a\"));",
                Stops("`remove` takes an integer index"),
            ),
        ],
    );
    let src = "fn f(x, k) -> _ { remove(x, k) }\nfn main() { print(f([1: 2], 1)); }\n";
    let ir = efe_ir::print(&efe_ir::lower_source(src).expect("compiles"), src);
    assert!(ir.contains("= remove %x, %k : unknown @"), "{ir}");
}

/// `maximum` and `minimum` convert their operands as `add` does, and then compare (F15).
#[test]
fn operands_of_maximum() {
    says(
        "| `maximum %a, %b`, `minimum %a, %b` | | Elementwise, with operands as for `add`; NaN if \
         either is |",
        &[
            (
                "let s = 1.0004882812509095_f64; print(to_bits(maximum(f16([1.0]), s)), \
                 to_bits(f16([0.0]) + s));",
                Prints("[15360] [15360]"),
            ),
            (
                "print(maximum(f32([-0.0]), 1e-59_f64), maximum(hide(u8([200])), hide(-1_i64)));",
                Prints("[-0.0] [200]"),
            ),
            (
                "print(maximum(hide(u8([200])), hide(300_i64)));",
                Stops("`maximum` overflows `u8`"),
            ),
        ],
    );
}

/// The type of a weak integer (decision 313). `weak_ints.rs` has random chains of these.
#[test]
fn the_type_of_a_weak_integer() {
    // `B` is 2^63 and `C` is 8. `big` and `small` are the same as weak tensors.
    let weak = |sentence: &str, cases: &[(&str, Gives)]| {
        for (body, gives) in cases {
            let gives = match gives {
                Prints(s) => Prints(s),
                Stops(s) => Stops(s),
            };
            let program = format!(
                "let A = 9223372036854775807;\nlet B = A + 1;\nlet C = B >> 60;\n\
                 fn main() {{ let big = hide([1, A]) + 1; let small = big[0..1]; {body} }}"
            );
            says(sentence, &[(&program, gives)]);
        }
    };
    weak(
        "Its value alone decides: it is an `i64` if that holds it, and otherwise a `u64`, \
         whatever it was computed from.",
        &[
            ("print(C, !C, !hide(C));", Prints("8 -9 -9")),
            (
                "print(!B, !hide(B));",
                Prints("9223372036854775807 9223372036854775807"),
            ),
        ],
    );
    weak(
        "A weak tensor is a `u64` one only if an element needs it.",
        &[
            (
                "print(!big);",
                Prints("[18446744073709551613, 9223372036854775807]"),
            ),
            ("print(!small, !zeros_like(big));", Prints("[-3] [-1, -1]")),
        ],
    );
    weak(
        "`not`, `shl` and `shr` use the type of their first operand by that rule.",
        &[
            (
                "print(hide(1) << 63, small << 62);",
                Prints("-9223372036854775808 [-9223372036854775808]"),
            ),
            (
                "print(big << 62, big >> 63);",
                Prints("[9223372036854775808, 0] [0, 1]"),
            ),
        ],
    );
    weak(
        "`index_set` into a weak tensor uses the tensor's type before the write, and a value that \
         this type can't hold is a runtime error.",
        &[
            (
                "let mut t = big; t[1] = 5; t[0] = hide(-1); print(t);",
                Prints("[-1, 5]"),
            ),
            (
                "let mut t = big; t[0] = hide(-1);",
                Stops("can't convert -1 to `u64`"),
            ),
            (
                "let mut t = big; t[1] = 5; t[0] = B;",
                Stops("can't convert 9223372036854775808 to `i64`"),
            ),
        ],
    );
    weak(
        "`neg`, `abs`, `sum`, `max`, `min` and `matmul` of weak integers alone compute exactly, \
         and one of the two types must hold the whole result.",
        &[
            (
                "print(-B, -hide(B), abs(hide(-B)), max(big), min(big));",
                Prints(
                    "-9223372036854775808 -9223372036854775808 9223372036854775808 9223372036854775808 2",
                ),
            ),
            (
                "print(sum(hide([A, A])), hide([A, 1]) @ hide([2, 1]));",
                Prints("18446744073709551614 18446744073709551615"),
            ),
            // The sums on the way leave even an `i128`.
            (
                "let l = hide([-A - 1, -A - 1, A, A, 1, 1]); print(l @ hide([-A - 1, -A - 1, -A - 1, \
                 -A - 1, -A - 1, -A - 1]));",
                Prints("0"),
            ),
            ("print(-(hide(B) + 1));", Stops("`-` overflows `i64`")),
            (
                "print(sum(hide([A, A, A])));",
                Stops("`sum` overflows `u64`"),
            ),
            (
                "print(-(hide([-A, A]) + hide([0, 1])) + hide([1, 0]));",
                Stops("no integer type holds both"),
            ),
        ],
    );
}

/// What only untyped arguments settle (decision 314). `element_types.rs` runs every pair of
/// them, in both orders and with every bound.
#[test]
fn weak_arguments() {
    // `f` prints its arguments, and `is` says in an error which type `D` is, the text's `E`.
    const F: &str = "
fn f(x: tensor[D; N], y: tensor[D; N]) { print(x, y); }
fn is(x: tensor[D; N], y: tensor[D; N]) { let t: bool = hide(x); }
fn fl(x: tensor[D; N], y: tensor[D; N]) where D: float { print(x, y); }
fn int(x: tensor[D; N], y: tensor[D; N]) where D: int { print(x, y); }
fn ty[type T](x: list[T], y: list[T]) { let t: list[str] = hide(x); }
fn big(x) -> _ { x + 9223372036854775807 }
";
    let check = |sentence: &str, cases: &[(&str, Gives)]| {
        for (call, gives) in cases {
            let program = format!("{F}fn main() {{ {call} }}");
            says(sentence, &[(&program, *gives)]);
        }
    };
    check(
        "Where only weak arguments could settle a type variable `T`, they stay weak, and so do \
         their items, as in `list[T]`.",
        &[
            (
                "ty(hide(push([], hide(1))), hide(push([], hide(2))));",
                Stops("but it is `list[{integer}]`"),
            ),
            (
                "ty(hide(push([], hide([1.5]))), hide([]));",
                Stops("but it is `list[tensor[{float}; 1]]`"),
            ),
        ],
    );
    check(
        "If one of them is a float, `E` is `f32`. It is `f64` only if a finite value is beyond \
         the finite range of `f32`, so that it doesn't round to a finite `f32`. Lost precision \
         doesn't count, and neither do infinities and NaN.",
        &[
            ("f(hide([1]), hide([1.5]));", Prints("[1.0] [1.5]")),
            ("f(hide([1.5]), hide([1]));", Prints("[1.5] [1.0]")),
            ("is(hide([1]), hide([1.5]));", Stops("`tensor[f32; 1]`")),
            ("is(hide([1]), hide([1e300]));", Stops("`tensor[f64; 1]`")),
            ("is(hide([1e300]), hide([1]));", Stops("`tensor[f64; 1]`")),
            // It rounds to the largest `f32`, and the next one doesn't round to a finite one.
            (
                "is(hide([3.4028235e38]), hide([1]));",
                Stops("`tensor[f32; 1]`"),
            ),
            (
                "is(hide([3.4028236e38]), hide([1]));",
                Stops("`tensor[f64; 1]`"),
            ),
            (
                "f(hide([16777217]), hide([1.5]));",
                Prints("[16777216.0] [1.5]"),
            ),
            (
                "is(hide([1.0]) / 0.0, hide([1]));",
                Stops("`tensor[f32; 1]`"),
            ),
            (
                "is(hide([0.0]) / 0.0, hide([1]));",
                Stops("`tensor[f32; 1]`"),
            ),
        ],
    );
    check(
        "If all are integers and `f` doesn't bound `E` by `float`, `E` is `i64`. It is `u64` \
         only if one is above the range of `i64`. If another is negative, no type holds both, \
         and that is a runtime error.",
        &[
            ("is(hide([1]), hide([-2]));", Stops("`tensor[i64; 1]`")),
            ("is(hide([1]), big(hide([1])));", Stops("`tensor[u64; 1]`")),
            ("is(big(hide([1])), hide([1]));", Stops("`tensor[u64; 1]`")),
            (
                "f(hide([-2]), big(hide([1])));",
                Stops("can't convert -2 to `u64`"),
            ),
            (
                "f(big(hide([1])), hide([-2]));",
                Stops("can't convert -2 to `u64`"),
            ),
        ],
    );
    check(
        "If all are integers and `f` bounds `E` by `float`, `E` is `f32`. If `f` bounds it by \
         `int`, a float is a runtime error.",
        &[
            ("fl(hide([1]), hide([2]));", Prints("[1.0] [2.0]")),
            (
                "fl(hide([1]), big(hide([1])));",
                Prints("[1.0] [9.223372e18]"),
            ),
            (
                "fl(hide([-2]), big(hide([1])));",
                Prints("[-2.0] [9.223372e18]"),
            ),
            ("int(hide([1]), hide([2]));", Prints("[1] [2]")),
            ("int(hide([1]), hide([1.5]));", Stops("which isn't `int`")),
            ("int(hide([1.5]), hide([1]));", Stops("which isn't `int`")),
        ],
    );
    check(
        "A weak integer that `div` gives can't become a float here either. Where `E` is a \
         float type, it is a runtime error.",
        &[
            ("f(half([7]), hide([1]));", Prints("[3] [1]")),
            (
                "f(half([7]), hide([1.5]));",
                Stops("computed with `/` can't become `f32`"),
            ),
            (
                "f(hide([1.5]), half([7]));",
                Stops("computed with `/` can't become `f32`"),
            ),
            (
                "fl(half([7]), hide([1]));",
                Stops("computed with `/` can't become `f32`"),
            ),
        ],
    );
}

/// Untyped items count like untyped arguments, and so does what an empty container carries.
#[test]
fn weak_items() {
    const F: &str = "
fn l(y: tensor[D; N], x: list[tensor[D; N]]) { print(y, x); }
fn m(y: tensor[D; N], x: map[str, tensor[D; N]]) { print(y, x); }
fn o(y: tensor[D; N], x: Option[tensor[D; N]]) { print(y, x); }
fn b(y: tensor[D; N], x: Box[tensor[D; N]]) { print(y, x); }
fn sub(y: tensor[D; N], x: map[str, tensor[D; N]]) where D: number {
    print(x[\"a\"] / 2, x[\"a\"] - x[\"b\"]);
}
fn late(w: tensor[D; N], x: list[tensor[D; N]], y: tensor[D; N]) { print(w, x, y); }
fn is(y: tensor[D; N], x: list[tensor[D; N]]) { let t: bool = hide(y); }
";
    let check = |sentence: &str, cases: &[(&str, Gives)]| {
        for (call, gives) in cases {
            let program = format!("{F}fn main() {{ {call} }}");
            says(sentence, &[(&program, *gives)]);
        }
    };
    let both = "hide(push(push([], hide([1])), hide([1.5])))";
    let turned = "hide(push(push([], hide([1.5])), hide([1])))";
    check(
        "Weak items of a list, map, enum or struct count like weak arguments wherever the \
         parameter's type names `E`. They help to settle `E`, and they then have that type. \
         The order of the items doesn't matter.",
        &[
            (
                "l(hide([1.5]), hide(push([], hide([1]))));",
                Prints("[1.5] [[1.0]]"),
            ),
            (
                "l(hide([1]), hide(push([], hide([1.5]))));",
                Prints("[1.0] [[1.5]]"),
            ),
            (
                "m(hide([1]), hide([\"a\": hide([1.5])]));",
                Prints("[1.0] [\"a\": [1.5]]"),
            ),
            (
                "o(hide([1.5]), hide(Option.Some(v: hide([1]))));",
                Prints("[1.5] Option.Some(v: [1.0])"),
            ),
            (
                "b(hide([1]), hide(Box(v: hide([1.5]))));",
                Prints("[1.0] Box(v: [1.5])"),
            ),
            (
                "l(hide(u8([1])), hide(push([], hide([300]))));",
                Stops("can't convert 300 to `u8`"),
            ),
            (
                &format!("l(hide([2]), {both});"),
                Prints("[2.0] [[1.0], [1.5]]"),
            ),
            (
                &format!("l(hide([2]), {turned});"),
                Prints("[2.0] [[1.5], [1.0]]"),
            ),
            // They compute as tensors beside a float do.
            (
                "sub(hide([0.5]), hide([\"a\": hide([7]), \"b\": hide([2])]));",
                Prints("[3.5] [5.0]"),
            ),
            (
                "sub(hide([0.5]), hide([\"a\": hide([0.3]), \"b\": hide([0.1])]));",
                Prints("[0.15] [0.20000002]"),
            ),
        ],
    );
    check(
        "An empty container that carries no item type settles nothing; one that carries a type \
         counts as its items would.",
        &[
            ("l(hide([1]), hide([]));", Prints("[1] []")),
            ("m(hide([1]), hide([:]));", Prints("[1] [:]")),
            (
                "o(hide([1]), hide(Option.None));",
                Prints("[1] Option.None"),
            ),
        ],
    );
    let written = "let e: list[tensor[u8; 1]] = [];";
    let removed = "let e = remove(hide(push([], hide(u8([1])))), 0);";
    let sliced = "let e = hide(push([], hide(u8([1]))))[0..0];";
    for empty in [written, removed, sliced] {
        check(
            "If it carries a type such as `u8`, it counts like an argument with a type of its \
             own: it settles `E`, and the weak arguments take that type.",
            &[
                (
                    &format!("{empty} is(hide([1]), hide(e));"),
                    Stops("`tensor[u8; 1]`"),
                ),
                (
                    &format!("{empty} late(hide([1]), hide(e), hide([300]));"),
                    Stops("can't convert 300 to `u8`"),
                ),
                (
                    &format!("{empty} l(hide([1.5]), hide(e));"),
                    Stops("(with D = u8"),
                ),
            ],
        );
    }
    let gone = |item: &str| {
        [
            format!("let e = remove(hide(push([], {item})), 0);"),
            format!("let e = hide(push([], {item}))[0..0];"),
        ]
    };
    for (item, ty) in [
        ("hide([1])", "`tensor[i64; 1]`"),
        ("(hide([1]) + 9223372036854775807)", "`tensor[i64; 1]`"),
        ("hide([1.5])", "`tensor[f32; 1]`"),
        ("hide([1e300])", "`tensor[f32; 1]`"),
    ] {
        for empty in gone(item) {
            check(
                "If it carries only a weak type, there is no value that could need more: a weak \
                 integer counts as one that fits `i64`, and a weak float as one that fits `f32`.",
                &[(&format!("{empty} is(hide([1]), e);"), Stops(ty))],
            );
        }
    }
}

/// Items that meet `D` inside a function: at its `return`, an annotation, an assignment, a
/// field, and as an item of a list or map.
#[test]
fn weak_items_in_a_body() {
    const F: &str = "
struct Holds[type T] { v: T; }
fn back(y: tensor[D; N], s: list[tensor[D; N]], z) -> list[tensor[D; N]] { z }
fn kept(y: tensor[D; N], s: list[tensor[D; N]], z) { let a: list[tensor[D; N]] = z; print(a); }
fn put(y: tensor[D; N], s: list[tensor[D; N]], z) { let mut a = s; a = z; print(a); }
fn field(y: tensor[D; N], s: list[tensor[D; N]], z) { let mut a = Holds(v: s); a.v = z; print(a.v); }
fn item(y: tensor[D; N], s: list[tensor[D; N]], z) { print(last(push(push([], s), z))); }
fn value(y: tensor[D; N], s: list[tensor[D; N]], z) { let m = [\"a\": s, \"b\": z]; print(m[\"b\"]); }
";
    let returns = "This includes the weak items of a list, map, enum or struct.";
    let checks = "A `check` converts the weak items of a list, map, enum or struct like a weak \
                  number.";
    for (call, sentence) in [
        ("print(back(", returns),
        ("(kept(", checks),
        ("(put(", checks),
        ("(field(", checks),
        ("(item(", checks),
        ("(value(", checks),
    ] {
        for (y, item, gives) in [
            ("f32([1])", "2", Prints("[[2.0]]")),
            ("hide([1])", "2", Prints("[[2]]")),
            ("u8([1])", "300", Stops("can't convert 300 to `u8`")),
        ] {
            let list = |x: &str| format!("hide(push([], {x}))");
            let (s, z) = (list(y), list(&format!("hide([{item}])")));
            let main = format!("fn main() {{ {call}{y}, {s}, {z})); }}");
            says(sentence, &[(&format!("{F}{main}"), gives)]);
        }
    }
}

/// A member's items: only weak ones are looked at, where a `check` converts them. So a list
/// that leaves its items' size open passes, whatever size they have.
#[test]
fn items_of_a_member() {
    const F: &str = "
struct Bytes { l: list[tensor[u8; 2]]; }
struct Rows { l: list[tensor[f32; 3]]; }
fn open(x: tensor[f32; _]) -> list[tensor[f32; _]] { push([], x) }
";
    let sentence = "Apart from weak items, which a `check` or a `return` converts, the items aren't \
                    looked at";
    for (main, gives) in [
        (
            "print(Bytes(l: hide(push([], hide([1, 2])))));",
            Prints("Bytes(l: [[1, 2]])"),
        ),
        (
            "print(Bytes(l: hide(push([], hide([1, 300])))));",
            Stops("can't convert 300 to `u8`"),
        ),
        (
            "print(Rows(l: open(ones(2))));",
            Prints("Rows(l: [[1.0, 1.0]])"),
        ),
        (
            "print(Rows(l: hide(open(ones(2)))));",
            Prints("Rows(l: [[1.0, 1.0]])"),
        ),
    ] {
        says(sentence, &[(&format!("{F}fn main() {{ {main} }}"), gives)]);
    }
}

/// An integer `matmul` is exact, so the order of its products doesn't matter, and an error
/// names the result.
#[test]
fn integer_products() {
    says(
        "**Integers** compute exactly, and a result outside the type is a runtime error, that of \
         `neg` too.",
        &[
            (
                "let m = -9223372036854775807_i64 - 1; let x = 9223372036854775807_i64; \
                 print([m, m, m, m, m] @ [x, m, x, m, 2], [m, m, m, m, m] @ [m, m, x, x, 2]);",
                Prints("0 0"),
            ),
            (
                "let m = -9223372036854775807_i64 - 1; print([m, m, m] @ [m, m, m]);",
                Stops("255211775190703847597530955573826158592 is outside"),
            ),
        ],
    );
}
