//! A small program for each sentence of `docs/ir/efe-ir-1.md` that says what an
//! operation means where its row doesn't (decisions 301 and 302). Each case names
//! its sentence, and the test checks that the specification still has it, so the
//! text and the interpreter can't drift apart without a failure.

mod common;

use common::{error, run};

/// What a program must do.
enum Gives {
    /// It prints these lines.
    Prints(&'static str),
    /// It stops with a runtime error that contains this.
    Stops(&'static str),
}
use Gives::{Prints, Stops};

/// Functions the programs use: `hide` makes a value's type unknown to the checker.
const HELPERS: &str = "\
fn hide(x) -> _ { x }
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

const OTHER_ITEMS: Gives = Stops("should be `list[str]`, but it is `list[i64]`");
const OTHER_PAIRS: Gives = Stops("should be `map[str, str]`, but it is `map[str, i64]`");
const OTHER_OPTION: Gives = Stops("should be `Option[str]`, but it is `Option[i64]`");

#[test]
fn empty_containers() {
    says(
        "an empty list or map made by a line whose type isn't [closed](#carried-types) carries \
         no item type, and so does a variant without the value, such as `Option.None`.",
        &[
            ("strs(hide([]));", Prints("ok []")),
            ("strmap(hide([:]));", Prints("ok [:]")),
            ("stropt(hide(Option.None));", Prints("ok Option.None")),
            // A line that names a variable isn't closed either.
            (
                "fn g[type T](x: T) { let l: list[T] = []; strs(hide(l)); }\nfn main() { g(5); }",
                Prints("ok []"),
            ),
            (
                "fn g(x: tensor[f32; N]) { let l: list[tensor[f32; N]] = []; strs(hide(l)); }\n\
                 fn main() { g(ones(4)); }",
                Prints("ok []"),
            ),
            (
                "fn g[type T](x: T) { let m: map[str, T] = [:]; strmap(hide(m)); }\n\
                 fn main() { g(5); }",
                Prints("ok [:]"),
            ),
            (
                "fn g[type T](x: T) { let o: Option[T] = Option.None; stropt(hide(o)); }\n\
                 fn main() { g(5); }",
                Prints("ok Option.None"),
            ),
        ],
    );
    says(
        "It fits any item type, and keeps carrying none in any typed place until an item enters.",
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
                "let o: Option[i64] = hide(Option.None); stropt(hide(o));",
                Prints("ok Option.None"),
            ),
            (
                "fn mk() -> list[i64] { hide([]) }\nfn main() { strs(hide(mk())); }",
                Prints("ok []"),
            ),
            (
                "struct S { l: list[i64]; }\nfn main() { let s = S(l: hide([])); strs(hide(s.l)); }",
                Prints("ok []"),
            ),
            (
                "let l: list[i64] = hide([]); let k = push(l, 1); strs(hide(pop(k)));",
                OTHER_ITEMS,
            ),
        ],
    );
    says(
        "Any other empty container carries its item type: one made by a line whose type is \
         closed, and one emptied by a slice or `remove`.",
        &[
            ("let l: list[i64] = []; strs(hide(l));", OTHER_ITEMS),
            (
                "let l: list[i64] = [1, 2]; strs(hide(l[0..0]));",
                OTHER_ITEMS,
            ),
            (
                "let l: list[i64] = [1]; strs(hide(remove(l, 0)));",
                OTHER_ITEMS,
            ),
            ("let m: map[str, i64] = [:]; strmap(hide(m));", OTHER_PAIRS),
            (
                "let m: map[str, i64] = [\"a\": 1]; strmap(hide(remove(m, \"a\")));",
                OTHER_PAIRS,
            ),
            (
                "let o: Option[i64] = Option.None; stropt(hide(o));",
                OTHER_OPTION,
            ),
        ],
    );
    says(
        "A slice of a list that carries none carries none",
        &[
            ("let e = hide([]); strs(hide(e[0..0]));", Prints("ok []")),
            (
                "let l: list[i64] = hide([]); let k: list[i64] = l[0..0]; strs(hide(k));",
                Prints("ok []"),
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
    // The value of `a` can't be compared, and that of `b` differs.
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
         is a difference. The values then follow from the left map's last entry to its first.",
        &[
            (&other, Prints("false")),
            (&last, Prints("false")),
            (&first, Stops("not `i64` and `str`")),
        ],
    );
    says(
        "Keys are compared by value, which is never an error: two integers are the same key if \
         they are equal, whatever their types, and keys of different kinds or declarations differ.",
        &[
            (
                "print(eq(hide([1_u8: 5]), hide([1_i64: 5])), eq(hide([1_u8: 5]), hide([2_i64: 5])));",
                Prints("true false"),
            ),
            (
                "print(eq(hide([\"a\": 1]), hide([1: 1])), eq(hide([true: 1]), hide([1: 1])));",
                Prints("false false"),
            ),
            (
                "print(eq(hide([P(x: 1): 1]), hide([Q(x: 1): 1])));",
                Prints("false"),
            ),
        ],
    );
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
