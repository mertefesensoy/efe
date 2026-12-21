//! Decision 122 (Stage G1d): a value moves on its last use, so building text
//! or a tensor through a helper or a struct field writes in place, as a
//! local does. The owner's measurement before G1d: through a helper, 100k →
//! 200k appends took 0.20 s → 0.71 s (quadratic), against 0.024 s → 0.044 s
//! for a local. Each shape now makes no copy, and takes linear time.
//!
//! Moving never changes what a program computes: every test here also runs
//! with moves off and must print the same.

mod common;

use std::time::{Duration, Instant};

use common::outcome;
use efe_interp::Options;

fn off() -> Options {
    Options {
        moves: false,
        ..Options::default()
    }
}

/// What `src` prints with moves on, after checking it prints the same with
/// them off; and the copies made with moves on.
fn both(src: &str) -> (String, u64) {
    let (on, stats) = outcome(src, &Options::default()).expect("runs");
    let (without, _) = outcome(src, &off()).expect("runs with moves off");
    assert_eq!(on, without, "moves changed the output of\n{src}");
    (on, stats.copies)
}

/// Separately lowered integer expressions must name the same bucket.
fn repeated_key_shapes(steps: usize) -> [(&'static str, String); 5] {
    let group = |buckets, init, append, bucket| {
        format!(
            "fn main() {{
    let n: i64 = {buckets};
    {init}
    for i in 0..{steps} {{ {append} }}
    let mut count = 0;
    for k in 0..n {{ count = count + len({bucket}); }}
    print(count);
}}"
        )
    };
    let list = "let mut xs: list[list[i64]] = []; for k in 0..n { xs = push(xs, []); }";
    let map = "let mut m: map[i64, list[i64]] = [:];";
    [
        (
            "a list of lists at a repeated remainder",
            group(100, list, "xs[i % 100] = push(xs[i % 100], i);", "xs[k]"),
        ),
        (
            "a map of lists at a repeated remainder",
            group(
                100,
                map,
                "m[i % 100] = push(get_or(m, i % 100, []), i);",
                "m[k]",
            ),
        ),
        (
            "a list of lists at a repeated sum inside a remainder",
            group(
                10,
                list,
                "xs[(i + 1) % n] = push(xs[(i + 1) % n], i);",
                "xs[k]",
            ),
        ),
        (
            "a list of lists at a repeated bit mask",
            group(8, list, "xs[i & 7] = push(xs[i & 7], i);", "xs[k]"),
        ),
        (
            "a map of lists at a repeated offset remainder",
            group(
                11,
                map,
                "m[i % 10 + 1] = push(get_or(m, i % 10 + 1, []), i);",
                "get_or(m, k, [])",
            ),
        ),
    ]
}

fn constant_key_shapes(steps: usize) -> [(&'static str, String); 3] {
    let group = |global, local, divisor| {
        format!(
            "{global}
fn main() {{
    {local}
    let mut xs: list[list[str]] = [];
    for k in 0..10 {{ xs = push(xs, []); }}
    for i in 0..{steps} {{
        xs[(i + 1) % {divisor}] = push(xs[(i + 1) % {divisor}], \"x\");
    }}
    let mut count = 0;
    for bucket in xs {{ count = count + len(bucket); }}
    print(count);
}}"
        )
    };
    [
        (
            "a list of lists at a repeated untyped local divisor",
            group("", "let n = 10;", "n"),
        ),
        (
            "a list of lists at a repeated untyped global divisor",
            group("let N = 10;", "", "N"),
        ),
        (
            "a list of lists at a repeated typed global divisor",
            group("let N: i64 = 10;", "", "N"),
        ),
    ]
}

/// The shapes of decision 122 and later, each `n` times with a `piece` of text
/// (or, for the tensors, a write per step), printing a length or a sum.
fn shapes(n: usize, piece: &str) -> Vec<(&'static str, String)> {
    let header = "struct In {\n    out: str;\n}\n\nstruct St {\n    out: str;\n    a: In;\n    w: tensor[f32; 4];\n    n: i64;\n}\n\nfn emit(out: str, piece: str) -> str {\n    out + piece\n}\n\nfn step(x: tensor[f32; 4]) -> tensor[f32; 4] {\n    let mut y = x;\n    y[0] = y[0] + 1.0;\n    y\n}\n\nfn next(st: St, piece: str) -> St {\n    St(out: st.out + piece, a: st.a, w: st.w, n: st.n + 1)\n}\n\nfn next2(st: St, piece: str) -> St {\n    let n = st.n + 1;\n    St(out: st.out + piece, a: st.a, w: st.w, n: n)\n}\n\nfn idg[type T](x: T) -> T {\n    x\n}\n\nstruct L {\n    xs: list[i64];\n}\n\nfn add(xs: list[i64], x: i64) -> list[i64] {\n    push(xs, x)\n}\n\nfn hide(x) -> _ {\n    x\n}\n\nstruct LM {\n    m: map[str, list[i64]];\n}\n\nstruct LC {\n    m: map[str, i64];\n}\n\nfn total(m: map[str, i64]) -> i64 {\n    let mut s = 0;\n    for v in values(m) {\n        s = s + v;\n    }\n    s\n}\n\n";
    let body = |name: &'static str, init: &str, each: &str, show: &str| {
        (
            name,
            format!(
                "{header}fn main() {{\n    let piece = \"{piece}\";\n    {init}\n    for i in 0..{n} {{\n        {each}\n    }}\n    print({show});\n}}\n"
            ),
        )
    };
    let mut shapes = vec![
        body(
            "a local",
            "let mut out = \"\";",
            "out = out + piece;",
            "len(out)",
        ),
        body(
            "a helper",
            "let mut out = \"\";",
            "out = emit(out, piece);",
            "len(out)",
        ),
        body(
            "a field",
            "let mut st = St(out: \"\", a: In(out: \"\"), w: zeros(4), n: 0);",
            "st.out = st.out + piece;",
            "len(st.out)",
        ),
        body(
            "a nested field",
            "let mut st = St(out: \"\", a: In(out: \"\"), w: zeros(4), n: 0);",
            "st.a.out = st.a.out + piece;",
            "len(st.a.out)",
        ),
        body(
            "a tensor through a helper",
            "let mut x = zeros(4);",
            "x = step(x);",
            "i64(x[0])",
        ),
        body(
            "state through a struct",
            "let mut st = St(out: \"\", a: In(out: \"\"), w: zeros(4), n: 0);",
            "st = next(st, piece);",
            "len(st.out)",
        ),
        body(
            "state through a struct, with a `let`",
            "let mut st = St(out: \"\", a: In(out: \"\"), w: zeros(4), n: 0);",
            "st = next2(st, piece);",
            "len(st.out)",
        ),
        body(
            "a field in a branch",
            "let mut st = St(out: \"\", a: In(out: \"\"), w: zeros(4), n: 0);",
            "st.out = if i % 2 == 0 { st.out + piece } else { emit(st.out, piece) };",
            "len(st.out)",
        ),
        // Stage G3a: through a generic function, as G3b's lists will be.
        body(
            "a generic helper",
            "let mut out = \"\";",
            "out = idg(out) + piece;",
            "len(out)",
        ),
        body(
            "a struct through a generic helper",
            "let mut st = St(out: \"\", a: In(out: \"\"), w: zeros(4), n: 0);",
            "st = idg(next(idg(st), piece));",
            "len(st.out)",
        ),
        // Stage G3b: a list through `push`, as decisions 162 and 165 ask.
        body(
            "a list",
            "let mut xs: list[i64] = [];",
            "xs = push(xs, i);",
            "len(xs)",
        ),
        body(
            "a list through a helper",
            "let mut xs: list[i64] = [];",
            "xs = add(xs, i);",
            "len(xs)",
        ),
        body(
            "a list in a field",
            "let mut l = L(xs: []);",
            "l.xs = push(l.xs, i);",
            "len(l.xs)",
        ),
        // Decision 190: an item of a list in a variable, by a constant, an
        // immutable `let` and a `let mut` index, as G1d's fields.
        body(
            "a list in a list, at a constant",
            "let mut xs: list[list[i64]] = [[]];",
            "xs[0] = push(xs[0], i);",
            "len(xs[0])",
        ),
        body(
            "a list in a list, at a `let`",
            "let mut xs: list[list[i64]] = [[], []];\n    let j = 1;",
            "xs[j] = push(xs[j], i);",
            "len(xs[1])",
        ),
        body(
            "a list in a list, at a `let mut`",
            "let mut xs: list[list[i64]] = [[], []];\n    let mut k = 0;",
            "xs[k] = push(xs[k], i);",
            "len(xs[0])",
        ),
        body(
            "a stack of `push`, `last` and `pop`",
            "let mut xs: list[i64] = [];",
            "xs = push(xs, i);\n        let top = last(xs);\n        xs = pop(xs);\n        xs = push(xs, top);",
            "len(xs)",
        ),
        // Stage G3b2: through untyped code, so a `check.call` reads each
        // argument between the move and the call; it borrows, so the value
        // is still held once when the call writes it.
        body(
            "a list through a helper, from untyped code",
            "let mut xs: list[i64] = [];",
            "xs = add(hide(xs), i);",
            "len(xs)",
        ),
        body(
            "a list in a field through a helper, from untyped code",
            "let mut l = L(xs: []);",
            "l.xs = add(hide(l.xs), i);",
            "len(l.xs)",
        ),
        body(
            "text through a generic helper, from untyped code",
            "let mut out = \"\";",
            "out = idg(hide(out)) + piece;",
            "len(out)",
        ),
        // Stage G3c (decision 201): a map's value through `get_or`, read as
        // `m[k]`, and through `m[k]` itself, written back in place.
        body(
            "counting in a map through `get_or`",
            "let mut c: map[i64, i64] = [:];",
            "c[0] = get_or(c, 0, 0) + 1;",
            "c[0]",
        ),
        // Decision 164's shape, `m[w] = m[w] + 1`, through a local and a
        // field; counting through `get_or` in a field and over 100 keys.
        body(
            "counting in a map through `m[w]`",
            "let mut c: map[str, i64] = [\"w\": 0];",
            "c[\"w\"] = c[\"w\"] + 1;",
            "c[\"w\"]",
        ),
        body(
            "counting in a map in a field through `m[w]`",
            "let mut l = LC(m: [\"w\": 0]);",
            "l.m[\"w\"] = l.m[\"w\"] + 1;",
            "l.m[\"w\"]",
        ),
        body(
            "counting in a map in a field through `get_or`",
            "let mut l = LC(m: [:]);",
            "l.m[\"w\"] = get_or(l.m, \"w\", 0) + 1;",
            "l.m[\"w\"]",
        ),
        body(
            "counting 100 words in a map through `get_or`",
            "let mut c: map[str, i64] = [:];",
            "let w = str(i % 100);\n        c[w] = get_or(c, w, 0) + 1;",
            "total(c)",
        ),
        body(
            "a map of lists through `get_or`",
            "let mut m: map[str, list[i64]] = [:];",
            "m[\"k\"] = push(get_or(m, \"k\", []), i);",
            "len(m[\"k\"])",
        ),
        body(
            "a map of lists through `get_or`, at a computed key",
            "let mut m: map[str, list[i64]] = [:];",
            "let k = if i % 2 == 0 { \"a\" } else { \"b\" };\n        m[k] = push(get_or(m, k, []), i);",
            "len(m[\"a\"]) + len(m[\"b\"])",
        ),
        body(
            "a map of lists in a field through `get_or`",
            "let mut l = LM(m: [:]);",
            "l.m[\"k\"] = push(get_or(l.m, \"k\", []), i);",
            "len(l.m[\"k\"])",
        ),
        body(
            "a map of lists at a key",
            "let mut m: map[str, list[i64]] = [\"k\": []];",
            "m[\"k\"] = push(m[\"k\"], i);",
            "len(m[\"k\"])",
        ),
        body(
            "a tensor field",
            "let mut st = St(out: \"\", a: In(out: \"\"), w: zeros(4), n: 0);",
            "st.w[1] = st.w[1] + 1.0;",
            "i64(st.w[1])",
        ),
    ];
    shapes.extend(repeated_key_shapes(n));
    shapes.extend(constant_key_shapes(n));
    shapes
}

#[test]
fn every_shape_writes_in_place() {
    // 100,000 steps each: one copy per step would move gigabytes; the count
    // proves there is none.
    // A list copied per step copies every item each time, quadratic in its
    // length: with moves off, lists run 2,000 steps instead (below).
    let is_list = |name: &str| name.contains("list") || name.contains("stack");
    for (name, src) in shapes(100_000, "x") {
        let (out, stats) = outcome(&src, &Options::default()).expect("runs");
        assert_eq!(out, "100000\n", "{name}");
        assert_eq!(stats.copies, 0, "{name} copied");
        if is_list(name) {
            continue;
        }
        // With moves off, every step copies: the counts measure something.
        let (out, stats) = outcome(&src, &off()).expect("runs");
        assert_eq!(out, "100000\n", "{name}, moves off");
        assert!(
            stats.copies >= 99_999,
            "{name}, moves off: {} copies",
            stats.copies
        );
    }
    for (name, src) in shapes(2_000, "x").into_iter().filter(|(n, _)| is_list(n)) {
        let (out, stats) = outcome(&src, &off()).expect("runs");
        assert_eq!(out, "2000\n", "{name}, moves off");
        assert!(
            stats.copies >= 1_999,
            "{name}, moves off: {} copies",
            stats.copies
        );
    }
}

#[test]
fn every_shape_takes_linear_time() {
    // The owner's measurement as the test: twice the appends take about
    // twice as long, not 3.5 times. With a copy per append, 40,000 appends
    // of 256 bytes take about sixteen times as long as 10,000; in place,
    // about four. The best of three runs, against a generous bound.
    let piece = "0123456789abcdef".repeat(16);
    let time = |src: &str| -> Duration {
        (0..3)
            .map(|_| {
                let start = Instant::now();
                outcome(src, &Options::default()).expect("runs");
                start.elapsed()
            })
            .min()
            .unwrap_or_default()
    };
    let small = shapes(10_000, &piece);
    let large = shapes(40_000, &piece);
    for ((name, s), (_, l)) in small
        .iter()
        .zip(&large)
        .filter(|((n, _), _)| !n.contains("tensor"))
    {
        let (ts, tl) = (time(s), time(l));
        let ratio = tl.as_secs_f64() / ts.as_secs_f64().max(1e-9);
        assert!(
            ratio < 8.0,
            "{name}: 40,000 appends took {tl:?}, 10,000 took {ts:?}: {ratio:.1}x, not linear"
        );
    }
}

#[test]
fn unchanged_mutable_operands_and_nested_remainders_match() {
    let src = "fn main() {
        let mut xs: list[list[i64]] = [[], []];
        let mut k: i64 = 0;
        while k < 6 {
            xs[(k % 4) % 2] = push(xs[(k % 4) % 2], k);
            k = k + 1;
        }
        print(xs[0], xs[1]);
    }";
    assert_eq!(both(src), ("[0, 2, 4] [1, 3, 5]\n".into(), 0));
}

#[test]
fn only_identical_integer_expressions_refill_an_index() {
    for (append, want) in [
        ("xs[a % 3] = push(xs[a % 2], 9);", "[0] [1] [0, 9]\n"),
        ("xs[b % a] = push(xs[a % b], 9);", "[0] [0, 9] [2]\n"),
        ("xs[a - b] = push(xs[a % b], 9);", "[0] [0, 9] [2]\n"),
        (
            "xs[k % 2] = { let out = push(xs[k % 2], 9); k = 1; out };",
            "[0] [0, 9] [2]\n",
        ),
        (
            "xs[key(1) % 2] = push(xs[key(0) % 2], 9);",
            "0\n1\n[0] [0, 9] [2]\n",
        ),
    ] {
        let src = format!(
            "fn key(k: i64) -> i64 {{ print(k); k }}
            fn main() {{
                let a: i64 = 2;
                let b: i64 = 1;
                let mut k: i64 = 0;
                let mut xs: list[list[i64]] = [[0], [1], [2]];
                {append}
                print(xs[0], xs[1], xs[2]);
            }}"
        );
        assert_eq!(both(&src).0, want);
    }

    let src = "fn main() {
        let mut xs: list[list[i64]] = [];
        for i in 0..257 {
            let bucket: list[i64] = [i];
            xs = push(xs, bucket);
        }
        xs[128_u16 << 1] = push(xs[128_u8 << 1], 9);
        print(xs[0], xs[256]);
    }";
    assert_eq!(both(src).0, "[0] [0, 9]\n");

    let src = "let N = 2;
    let M: i64 = 3;
    fn main() {
        let a: i64 = 2;
        let mut xs: list[list[i64]] = [[0], [1], [2]];
        xs[a % N] = push(xs[a % M], 9);
        print(xs[0], xs[2]);
    }";
    assert_eq!(both(src).0, "[2, 9] [2]\n");
}

#[test]
fn fixed_width_integer_operators_can_name_a_bucket() {
    for (key, index) in [
        ("a + b", 3),
        ("a - b", 1),
        ("a * b", 2),
        ("a / b", 2),
        ("a % b", 0),
        ("a & b", 0),
        ("a | b", 3),
        ("a ^ b", 3),
        ("a << count", 4),
        ("a >> 1", 1),
        ("-(-b)", 1),
    ] {
        let src = format!(
            "fn main() {{
                let a: i64 = 2;
                let b: i64 = 1;
                let count: u8 = 1;
                let mut xs: list[list[i64]] = [[0], [1], [2], [3], [4]];
                xs[{key}] = push(xs[{key}], 9);
                print(xs[{index}]);
            }}"
        );
        assert_eq!(both(&src), (format!("[{index}, 9]\n"), 0), "{key}");
    }
}

#[test]
fn repeated_integer_expressions_keep_arithmetic_errors() {
    for (key, arg, message) in [
        ("1 % d", 0, "by zero"),
        ("1 / d", 0, "by zero"),
        ("d + 1", 127, "overflows"),
        ("-d", -128, "overflows"),
        ("d << count", 1, "shift count"),
    ] {
        // Pass the integer at run time so the checker's known-value rules
        // do not reject the operation before the interpreter reaches it.
        let src = format!(
            "fn run(d: i8, count: i64) {{
                let mut xs: list[list[i64]] = [[0]];
                xs[{key}] = push(xs[{key}], 9);
            }}
            fn main() {{ run({arg}, 64); }}"
        );
        let on = outcome(&src, &Options::default()).unwrap_err();
        let without = outcome(&src, &off()).unwrap_err();
        assert_eq!(on, without);
        assert!(on.contains(message), "{on}");
    }
}

#[test]
fn sharing_still_copies() {
    // Another owner of the value keeps its old contents.
    let src = "fn emit(out: str, piece: str) -> str {\n    out + piece\n}\n\nfn main() {\n    let mut out = \"ab\";\n    let keep = out;\n    out = emit(out, \"c\");\n    print(keep, out);\n}\n";
    assert_eq!(both(src), ("ab abc\n".to_owned(), 1));
    let src = "struct St {\n    out: str;\n}\n\nfn main() {\n    let mut st = St(out: \"ab\");\n    let keep = st;\n    st.out = st.out + \"c\";\n    print(keep.out, st.out);\n}\n";
    assert_eq!(both(src), ("ab abc\n".to_owned(), 1));
    let src = "struct St {\n    w: tensor[f32; 2];\n}\n\nfn main() {\n    let mut st = St(w: zeros(2));\n    let keep = st.w;\n    st.w[0] = 1.0;\n    print(keep, st.w);\n}\n";
    assert_eq!(both(src), ("[0.0, 0.0] [1.0, 0.0]\n".to_owned(), 1));
}

#[test]
fn a_value_read_again_is_not_moved() {
    let cases = [
        // The same value twice in one call.
        (
            "fn emit(out: str, piece: str) -> str {\n    out + piece\n}\n\nfn main() {\n    let mut out = \"ab\";\n    out = emit(out, out);\n    print(out);\n}\n",
            "abab\n",
        ),
        // The field read again on the right side, whole or through the struct.
        (
            "struct St {\n    out: str;\n}\n\nfn whole(st: St) -> str {\n    st.out\n}\n\nfn main() {\n    let mut st = St(out: \"ab\");\n    st.out = st.out + whole(st);\n    st.out = st.out + st.out;\n    print(st.out);\n}\n",
            "abababab\n",
        ),
        // Another field read in between moves nothing it shouldn't.
        (
            "struct St {\n    out: str;\n    n: str;\n}\n\nfn main() {\n    let mut st = St(out: \"a\", n: \"b\");\n    for i in 0..3 {\n        st.out = st.out + st.n;\n    }\n    print(st.out, st.n);\n}\n",
            "abbb b\n",
        ),
        // A loop that only reads keeps the value for the next pass.
        (
            "fn main() {\n    let out = \"ab\";\n    let mut n = 0;\n    for i in 0..3 {\n        n = n + len(out);\n    }\n    print(n, out);\n}\n",
            "6 ab\n",
        ),
        // A read in one branch only, then after the branch.
        (
            "fn emit(out: str, piece: str) -> str {\n    out + piece\n}\n\nfn main() {\n    let mut out = \"a\";\n    for i in 0..4 {\n        if i % 2 == 0 {\n            out = emit(out, \"b\");\n        } else {\n            print(out);\n        }\n    }\n    print(out);\n}\n",
            "ab\nabb\nabb\n",
        ),
        // A parameter read in a loop is shared, not moved, each pass.
        (
            "fn many(piece: str, n: i64) -> str {\n    let mut out = \"\";\n    for i in 0..n {\n        out = out + piece;\n    }\n    out\n}\n\nfn main() {\n    print(many(\"ab\", 3));\n}\n",
            "ababab\n",
        ),
        // A `while` whose condition reads the slot the body writes.
        (
            "fn main() {\n    let mut out = \"\";\n    while len(out) < 5 {\n        out = out + \"ab\";\n    }\n    print(out);\n}\n",
            "ababab\n",
        ),
    ];
    for (src, want) in cases {
        assert_eq!(both(src).0, want, "{src}");
    }
}

#[test]
fn moving_leaves_gradients_alone() {
    // `x = step(x)` and a field write inside a function `grad` records.
    let src = "struct St {\n    w: tensor[f32; 2];\n}\n\nfn step(x: tensor[f32; 2]) -> tensor[f32; 2] {\n    let mut y = x;\n    y[0] = y[0] * 3.0;\n    y\n}\n\nfn loss(w: tensor[f32; 2]) -> f32 {\n    let mut x = w * 1.0;\n    x = step(x);\n    let mut st = St(w: x);\n    st.w[1] = st.w[1] * 2.0;\n    sum(st.w .* st.w)\n}\n\nfn slope(w: tensor[f32; 2]) -> tensor[f32; 2] {\n    grad(loss(w), wrt: w)\n}\n\nfn main() {\n    let w = ones(2);\n    print(loss(w), slope(w));\n}\n";
    let (out, _) = both(src);
    assert_eq!(out, "13.0 [18.0, 8.0]\n");
}

/// What running `src` gives with `options`: its output or its rendered
/// error; `None` if it doesn't lower.
fn result(src: &str, options: &Options) -> Option<Result<String, String>> {
    let module = efe_ir::lower_source(src)?;
    let run = std::thread::scope(|scope| {
        std::thread::Builder::new()
            .stack_size(efe_interp::STACK_SIZE)
            .spawn_scoped(scope, || {
                let mut out = Vec::new();
                efe_interp::run(&module, &mut out, options).map(|_| out)
            })
            .expect("spawn the interpreter's thread")
            .join()
            .expect("the interpreter's thread finished")
    });
    Some(match run {
        Ok(out) => Ok(String::from_utf8_lossy(&out).into_owned()),
        Err(efe_interp::Stop::Error(e)) => Err(efe_interp::render(src, "t.efe", &e)),
        Err(other) => Err(format!("{other:?}")),
    })
}

#[test]
fn every_program_runs_the_same_with_moves_off() {
    // The IR's test programs and the examples that need no data: the same
    // output, or the same error, either way.
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let mut files: Vec<_> = std::fs::read_dir(root.join("crates/efe_ir/tests/programs"))
        .expect("the IR's programs")
        .map(|e| e.expect("an entry").path())
        .filter(|p| p.extension().is_some_and(|x| x == "efe"))
        .collect();
    files.extend(
        ["strings.efe", "enums.efe", "attention.efe", "hello.efe"]
            .map(|f| root.join("examples").join(f)),
    );
    files.sort();
    let mut ran = 0;
    for path in files {
        let src = std::fs::read_to_string(&path).expect("read");
        let Some(on) = result(&src, &Options::default()) else {
            continue;
        };
        let without = result(&src, &off()).expect("lowers");
        assert_eq!(on, without, "{}", path.display());
        ran += 1;
    }
    assert!(ran >= 20, "only {ran} programs ran");
}

#[test]
fn the_edges_of_path_liveness() {
    // Decision 135's edges. Reading all of `st` keeps every `st.…` path
    // live: the field can't move, so each append copies, and the value read
    // whole sees the old text.
    let src = "struct St {\n    out: str;\n}\n\nfn whole(st: St) -> i64 {\n    len(st.out)\n}\n\nfn main() {\n    let mut st = St(out: \"ab\");\n    let mut seen = 0;\n    for i in 0..3 {\n        st.out = st.out + \"c\";\n        seen = seen + whole(st);\n    }\n    print(st.out, seen);\n}\n";
    let (out, copies) = both(src);
    assert_eq!(out, "abccc 12\n");
    assert_eq!(copies, 0, "`whole(st)` after the write reads the new text");
    let src = "struct St {\n    out: str;\n}\n\nfn main() {\n    let mut st = St(out: \"ab\");\n    let mut keep = st;\n    for i in 0..3 {\n        st.out = st.out + \"c\";\n        keep = st;\n    }\n    print(st.out, keep.out);\n}\n";
    let (out, copies) = both(src);
    assert_eq!(out, "abccc abccc\n");
    assert_eq!(
        copies, 3,
        "`keep = st` shares the text, so each next append copies"
    );
    // Assigning `st.inner` ends `st.inner.s`: the read just before it is the
    // path's last use, so it moves, and the loop makes no copy.
    let src = "struct In {\n    s: str;\n}\n\nstruct St {\n    inner: In;\n    n: i64;\n}\n\nfn main() {\n    let mut st = St(inner: In(s: \"\"), n: 0);\n    for i in 0..1000 {\n        let t = st.inner.s + \"x\";\n        st.inner = In(s: t);\n    }\n    print(len(st.inner.s));\n}\n";
    assert_eq!(both(src), ("1000\n".to_owned(), 0));
    // A value the next pass of a loop needs never moves: a parameter's field
    // read in a loop, and a slot's field read without a write.
    let src = "struct St {\n    out: str;\n}\n\nfn shout(st: St) -> str {\n    let mut all = \"\";\n    for i in 0..3 {\n        all = all + st.out + \"!\";\n    }\n    all + st.out\n}\n\nfn main() {\n    let st = St(out: \"ab\");\n    let mut t = St(out: \"x\");\n    for i in 0..2 {\n        print(t.out + \"y\");\n    }\n    print(shout(st), t.out);\n}\n";
    assert_eq!(both(src).0, "xy\nxy\nab!ab!ab!ab x\n");
}

/// Stage G2a: a `match` arm is a branch like an `if`'s, so an append in an
/// arm, or through one (`st.out = match t { … }`), writes in place; and the
/// fields an arm binds move out of a matched value held once, so a value
/// rebuilt from its own fields appends in place too.
#[test]
fn appends_through_match_arms_write_in_place() {
    let src = "enum Tok {\n    Word(s: str),\n    End,\n}\n\nstruct St {\n    out: str;\n}\n\nfn main() {\n    let mut st = St(out: \"\");\n    let mut t = Tok.Word(s: \"\");\n    for i in 0..1000 {\n        let u = if i % 2 == 0 { Tok.Word(s: \"ab\") } else { Tok.End };\n        st.out = match u {\n            Tok.Word(s) => st.out + s,\n            Tok.End => st.out + \"-\",\n        };\n        t = match t {\n            Tok.Word(s) => Tok.Word(s: s + \"x\"),\n            Tok.End => Tok.End,\n        };\n    }\n    print(len(st.out), t == Tok.End);\n}\n";
    let (out, copies) = both(src);
    assert_eq!(out, "1500 false\n");
    assert_eq!(copies, 0);
    // On the `_` path `out` keeps its text, so the field built from it
    // shares it, and the append in the other arm copies: correct, not a
    // missed move.
    let src = "enum Tok {\n    Word(s: str),\n    End,\n}\n\nfn main() {\n    let mut out = \"\";\n    for i in 0..10 {\n        match Tok.Word(s: out) {\n            Tok.Word(s) => {\n                out = s + \"x\";\n            }\n            _ => {}\n        }\n    }\n    print(len(out));\n}\n";
    let (out, copies) = both(src);
    assert_eq!(out, "10\n");
    assert_eq!(copies, 10);
}

/// Stage G2a: a matched value that an arm reads again is not moved into the
/// `match`, nor are its fields moved out; nor is a top-level enum constant.
#[test]
fn a_matched_value_read_again_is_not_moved() {
    let src = "enum Tok {\n    Word(s: str),\n    End,\n}\n\nlet ORIGIN = Tok.Word(s: \"o\");\n\nfn show(t: Tok) -> str {\n    match t {\n        Tok.Word(s) => s,\n        _ => \"-\",\n    }\n}\n\nfn main() {\n    let u = Tok.Word(s: \"ab\");\n    match u {\n        Tok.Word(s) => print(s, show(u), u),\n        _ => {}\n    }\n    match ORIGIN {\n        Tok.Word(s) => print(s + \"!\"),\n        _ => {}\n    }\n    let v = u;\n    match v {\n        Tok.Word(s) => {\n            let w = s + \"!\";\n            print(w, v, ORIGIN);\n        }\n        _ => {}\n    }\n}\n";
    let (out, _) = both(src);
    assert_eq!(
        out,
        "ab ab Tok.Word(s: \"ab\")\no!\nab! Tok.Word(s: \"ab\") Tok.Word(s: \"o\")\n"
    );
}

#[test]
fn an_item_moves_only_when_the_read_and_the_write_name_it() {
    // Decision 190's edges, each the same with moves off: another item read
    // between (it may be the same one), the index variable written between,
    // a different index written back, and the whole list read after.
    let cases = [
        // `xs[k]` and `xs[0]` may be one item: nothing moves.
        (
            "let mut k = 0;\n    xs[k] = push(xs[k], len(xs[0]));",
            "[[1, 2, 2], [3]]",
        ),
        // `k` changes between the read and the write.
        (
            "let mut k = 0;\n    let t = xs[k];\n    k = 1;\n    xs[k] = push(t, 9);",
            "[[1, 2], [1, 2, 9]]",
        ),
        // Read one item, write another.
        (
            "let mut k = 1;\n    xs[k] = push(xs[0], 5);",
            "[[1, 2], [1, 2, 5]]",
        ),
        // A constant read, a variable write of the same item.
        (
            "let mut k = 0;\n    xs[k] = push(xs[0], 7);",
            "[[1, 2, 7], [3]]",
        ),
    ];
    for (body, want) in cases {
        let src = format!(
            "fn main() {{\n    let mut xs: list[list[i64]] = [[1, 2], [3]];\n    {body}\n    print(xs);\n}}\n"
        );
        let (out, _) = both(&src);
        assert_eq!(out, format!("{want}\n"), "{body}");
    }
}
