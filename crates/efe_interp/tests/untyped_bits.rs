//! Decision 125: typed and untyped code agree on the bit operators. Random
//! bit expressions over an integer `x` run in a typed function
//! (`fn t(x: u8)`) and in an untyped one (`fn u(x)`, called with a `u8`).
//! Wherever the typed one checks and runs, the untyped one prints the same
//! value, or fails because an untyped bit operation computed as an `i64`
//! didn't fit (`x & !0x0F` with a `u8` `x`), with the hint to write the type
//! (`!u8(0x0F)`). It never prints a different value.

use efe_interp::{Options, Stop};

/// The program's output, `Err` with its rendered runtime error, or `None`
/// if it doesn't check clean.
fn try_run(src: &str) -> Option<Result<String, String>> {
    let module = efe_ir::lower_source(src)?;
    let result = std::thread::scope(|scope| {
        std::thread::Builder::new()
            .stack_size(efe_interp::STACK_SIZE)
            .spawn_scoped(scope, || {
                let mut out = Vec::new();
                efe_interp::run(&module, &mut out, &Options::default()).map(|_| out)
            })
            .expect("spawn the interpreter's thread")
            .join()
            .expect("the interpreter's thread finished")
    });
    Some(match result {
        Ok(out) => Ok(String::from_utf8(out).expect("UTF-8 output")),
        Err(Stop::Error(e)) => Err(efe_interp::render(src, "t.efe", &e)),
        Err(other) => panic!("unexpected stop: {other:?}"),
    })
}

/// A small linear congruential generator: the same expressions every run.
struct Lcg(u64);

impl Lcg {
    fn below(&mut self, n: usize) -> usize {
        self.0 = self
            .0
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        #[allow(clippy::cast_possible_truncation)]
        let v = (self.0 >> 33) as usize;
        v % n
    }
}

const LITERALS: [&str; 10] = [
    "0", "1", "2", "3", "7", "0x0F", "0xF0", "0b1010", "0o17", "0x55",
];

/// A random bit expression over `x`, at most `depth` operators deep.
fn expr(rng: &mut Lcg, depth: u32) -> String {
    let k = rng.below(10);
    if depth == 0 || k < 3 {
        return if rng.below(2) == 0 {
            "x".to_owned()
        } else {
            LITERALS[rng.below(LITERALS.len())].to_owned()
        };
    }
    match k {
        3 | 4 => format!("!{}", expr(rng, depth - 1)),
        5..=7 => {
            let op = ["&", "|", "^"][rng.below(3)];
            format!("({} {op} {})", expr(rng, depth - 1), expr(rng, depth - 1))
        }
        _ => {
            let op = ["<<", ">>"][rng.below(2)];
            format!("({} {op} {})", expr(rng, depth - 1), rng.below(8))
        }
    }
}

const HINT: &str =
    "an untyped bit operation works on 64 bits before it meets a type; write the type explicitly";

#[test]
fn untyped_bit_expressions_match_typed_ones_or_say_how_to() {
    // The type of `x`, the value `t` gets, and the same value as a typed
    // literal for `u`.
    let types = [
        ("u8", "165", "165_u8"),
        ("i8", "-91", "-91_i8"),
        ("u16", "42405", "42405_u16"),
        ("i32", "-1234567", "-1234567_i32"),
        ("u64", "12345678901", "12345678901_u64"),
    ];
    let mut rng = Lcg(0x0EFE_0000_0000_0125);
    let (mut matched, mut hinted, mut skipped) = (0, 0, 0);
    for case in 0..400 {
        let (ty, value, typed_value) = types[case % types.len()];
        let e = expr(&mut rng, 3);
        let typed =
            format!("fn t(x: {ty}) {{\n    print({e});\n}}\n\nfn main() {{\n    t({value});\n}}\n");
        let untyped =
            format!("fn u(x) {{\n    print({e});\n}}\n\nfn main() {{\n    u({typed_value});\n}}\n");
        // Typed code that doesn't check (a literal its type can't hold, as
        // `0xF0` for an `i8`) or fails says nothing about agreement.
        let Some(Ok(want)) = try_run(&typed) else {
            skipped += 1;
            continue;
        };
        match try_run(&untyped).expect("untyped code always checks") {
            Ok(got) => {
                assert_eq!(got, want, "{ty}: `{e}` differs");
                matched += 1;
            }
            Err(error) => {
                assert!(
                    error.contains("can't convert") && error.contains(HINT),
                    "{ty}: `{e}` failed without the hint:\n{error}"
                );
                hinted += 1;
            }
        }
    }
    eprintln!(
        "400 expressions: {matched} match, {hinted} fail with the hint, {skipped} don't check typed"
    );
    // The generator must exercise both outcomes, or this tests nothing.
    assert!(matched > 150, "only {matched} matched");
    assert!(hinted > 10, "only {hinted} failed with the hint");
}

#[test]
fn let_bound_masks_agree_too() {
    // Decision 128: `let m = 0x0F;` adapts to each use like a constant. With
    // a mask bound by an immutable `let`, typed and untyped code still give
    // the same value, or untyped code fails with the hint; and the typed
    // code prints what the same mask written inline prints.
    let types = [
        ("u8", "165", "165_u8"),
        ("i8", "-91", "-91_i8"),
        ("u16", "42405", "42405_u16"),
        ("i32", "-1234567", "-1234567_i32"),
        ("u64", "12345678901", "12345678901_u64"),
    ];
    let mut rng = Lcg(0x0EFE_0000_0000_0128);
    let (mut matched, mut inline) = (0, 0);
    for case in 0..200 {
        let (ty, value, typed_value) = types[case % types.len()];
        let mask = LITERALS[rng.below(LITERALS.len())];
        let op = ["&", "|", "^"][rng.below(3)];
        let e = expr(&mut rng, 2);
        let body = format!("let m = {mask};\n    print(({e}) {op} m);");
        let typed =
            format!("fn t(x: {ty}) {{\n    {body}\n}}\n\nfn main() {{\n    t({value});\n}}\n");
        let untyped =
            format!("fn u(x) {{\n    {body}\n}}\n\nfn main() {{\n    u({typed_value});\n}}\n");
        let written = format!(
            "fn t(x: {ty}) {{\n    print(({e}) {op} {mask});\n}}\n\nfn main() {{\n    t({value});\n}}\n"
        );
        let Some(Ok(want)) = try_run(&typed) else {
            continue;
        };
        match try_run(&untyped).expect("untyped code always checks") {
            Ok(got) => {
                assert_eq!(got, want, "{ty}: `{body}` differs");
                matched += 1;
            }
            Err(error) => assert!(
                error.contains("can't convert") && error.contains(HINT),
                "{ty}: `{body}` failed without the hint:\n{error}"
            ),
        }
        if let Some(Ok(out)) = try_run(&written) {
            assert_eq!(
                out, want,
                "{ty}: `{body}` differs from the mask written inline"
            );
            inline += 1;
        }
    }
    assert!(matched > 80, "only {matched} matched");
    assert!(inline > 80, "only {inline} compared with the inline mask");
}

#[test]
fn a_returned_adaptive_local_adapts_where_it_lands() {
    // The owner's case: a value returned through `-> _` stays weak, so
    // `x + k()` with a `u8` `x` is 16 whether `k` returns a local constant,
    // a top-level one or a literal.
    for body in ["let m = 15;\n    m", "M", "15"] {
        let src = format!(
            "let M = 15;\n\nfn k() -> _ {{\n    {body}\n}}\n\nfn main() {{\n    let x = 1_u8;\n    print(x + k());\n}}\n"
        );
        assert_eq!(
            try_run(&src).expect("checks").as_deref(),
            Ok("16\n"),
            "{body}"
        );
    }
    // And an untyped function's local constant meets a `u8` the same way.
    let src = "fn g(x) {\n    let m = 15;\n    print(x + m);\n}\n\nfn main() {\n    g(1_u8);\n}\n";
    assert_eq!(try_run(src).expect("checks").as_deref(), Ok("16\n"));
}

#[test]
fn constants_from_division_agree_or_refuse_to_become_floats() {
    // Decision 133's fix. Each constant form, typed and untyped, with each
    // type for `x`: as an integer both print the same; as a float typed code
    // doesn't compile and untyped code stops at the use, with the hint.
    let forms = [
        ("", "let q = 7 / 2;\n    ", "q"),
        ("let Q = 7 / 2;\n\n", "", "Q"),
        ("let HALF = 1 / 2;\n\n", "", "HALF"),
        ("", "let q = 7 / 2;\n    let r = q + 1;\n    ", "r"),
        ("let Q = 7 / 2;\nlet R = Q + 1;\n\n", "", "R"),
    ];
    let types = [
        ("i32", "3", "3_i32"),
        ("u8", "3", "3_u8"),
        ("f32", "3.0", "3.0_f32"),
        ("f64", "3.0", "3.0_f64"),
        ("bf16", "3.0", "3.0_bf16"),
    ];
    for (top, local, name) in forms {
        for (ty, value, typed_value) in types {
            let typed = format!(
                "{top}fn t(x: {ty}) {{\n    {local}print(x * {name});\n}}\n\nfn main() {{\n    t({value});\n}}\n"
            );
            let untyped = format!(
                "{top}fn u(x) {{\n    {local}print(x * {name});\n}}\n\nfn main() {{\n    u({typed_value});\n}}\n"
            );
            match try_run(&typed) {
                Some(Ok(want)) => {
                    let got = try_run(&untyped).expect("checks");
                    assert_eq!(got, Ok(want), "{ty} `{name}`");
                }
                Some(Err(e)) => panic!("{ty} `{name}`: {e}"),
                None => {
                    let e = try_run(&untyped).expect("checks").expect_err("refuses");
                    assert!(
                        e.contains(&format!("an integer computed with `/` can't become `{ty}`"))
                            && e.contains("as in `7.0 / 2.0`"),
                        "{ty} `{name}`: {e}"
                    );
                }
            }
        }
        // The integer results, by value: 3 * 3, or 3 * 0 for `HALF`, or
        // 3 * 4 for `r`.
        let want = match name {
            "HALF" => "0\n",
            "r" | "R" => "12\n",
            _ => "9\n",
        };
        let typed = format!(
            "{top}fn t(x: i32) {{\n    {local}print(x * {name});\n}}\n\nfn main() {{\n    t(3);\n}}\n"
        );
        assert_eq!(
            try_run(&typed).expect("checks").as_deref(),
            Ok(want),
            "{name}"
        );
    }
    // Untyped code divides two untyped integers the same way inline, where
    // typed code divides as floats (10.5): it refuses too.
    let src = "fn u(x) {\n    print(x * (7 / 2));\n}\n\nfn main() {\n    u(3.0_f32);\n}\n";
    let e = try_run(src).expect("checks").expect_err("refuses");
    assert!(e.contains("can't become `f32`"), "{e}");
    let src = "fn t(x: f32) {\n    print(x * (7 / 2));\n}\n\nfn main() {\n    t(3.0);\n}\n";
    assert_eq!(try_run(src).expect("checks").as_deref(), Ok("10.5\n"));
    // An explicit conversion is always fine.
    let src = "fn u(x) {\n    let q = 7 / 2;\n    print(x * f32(q));\n}\n\nfn main() {\n    u(3.0_f32);\n}\n";
    assert_eq!(try_run(src).expect("checks").as_deref(), Ok("9.0\n"));
}

/// The hint goes with the value, not with one op: wherever a weak value a bit
/// operator computed meets a type it doesn't fit (an argument, an annotation,
/// a return, a store, a conversion, an array, a built-in, any operator), the
/// error says to write the type. A weak value no bit operator touched gets
/// the plain error.
#[test]
fn the_hint_follows_a_bit_result_to_every_conversion() {
    let fails = [
        "fn k(v: u8) { print(v); }\nfn f(x) { k(!x); }\nfn main() { f(15); }",
        "fn f(x) { let y: u8 = !x; print(y); }\nfn main() { f(15); }",
        "fn f(x) -> u8 { !x }\nfn main() { print(f(15)); }",
        "fn f(x) { let mut c = bytes(\"ab\"); c[0] = !x; print(c); }\nfn main() { f(15); }",
        "fn f(x) { print(u8(!x)); }\nfn main() { f(15); }",
        "fn f(x) { print(maximum(x, !0x0F)); }\nfn main() { f(1_u8); }",
        "fn f(x) { print([x, !0x0F]); }\nfn main() { f(1_u8); }",
        "fn f(x) { print(x & !0x0F); }\nfn main() { f(255_u8); }",
        "fn f(x) { print(x + (!0x0F + 1)); }\nfn main() { f(1_u8); }",
        "fn f(x) { print(x | (1 << 8)); }\nfn main() { f(1_u8); }",
    ];
    for src in fails {
        let error = try_run(src)
            .expect("checks clean")
            .expect_err("fails when it runs");
        assert!(
            error.contains("can't convert")
                && error.contains(&format!("{HINT}, as in `!u8(0x0F)`")),
            "{src}\n{error}"
        );
    }
    // The same values typed, or converted first, give what typed code gives.
    let fine = [
        (
            "fn k(v: u8) { print(v); }\nfn f(x) { k(!u8(x)); }\nfn main() { f(15); }",
            "240\n",
        ),
        (
            "fn f(x) { print(x & !u8(0x0F)); }\nfn main() { f(255_u8); }",
            "240\n",
        ),
        (
            "fn f(x: u8) { print(x & !0x0F); }\nfn main() { f(255); }",
            "240\n",
        ),
    ];
    for (src, out) in fine {
        assert_eq!(
            try_run(src).expect("checks clean").as_deref(),
            Ok(out),
            "{src}"
        );
    }
    // A weak value no bit operator computed: the plain message.
    let src = "fn f(x) { let y: u8 = x + 300; print(y); }\nfn main() { f(1); }";
    let error = try_run(src).expect("checks clean").expect_err("fails");
    assert!(
        error.contains("can't convert 301 to `u8`") && !error.contains("help:"),
        "{error}"
    );
}

/// An untyped top-level constant built with bit operators is computed as an
/// `i64` too, by typed ops in its initializer, so the hint comes from the
/// IR: where a use's type can't hold it, the error says to write the type.
/// One built without them gets the plain message.
#[test]
fn the_hint_reaches_untyped_constants_built_with_bit_operators() {
    // Each constant meets an `i8` in typed code, where its value is known
    // while compiling (a compile error, decision 137), and in untyped code,
    // where the run checks it; with the hint both times, the value weak
    // either way (decision 136), directly or through a constant it names.
    let cases = [
        ("let K = 1 << 7;", "K"),
        ("let K = (1 << 7) + 0;", "K"),
        ("let K = 0xFF & 0x80;", "K"),
        ("let K = -(!127);", "K"),
        ("let K = 1 << 7;\nlet K2 = K + 0;", "K2"),
    ];
    for (top, name) in cases {
        let typed = format!("{top}\nfn main() {{\n    let x = 1_i8;\n    print(x & {name});\n}}\n");
        assert!(try_run(&typed).is_none(), "{top}: compiles");
        let parsed = efe_parser::parse(&typed);
        let resolved = efe_resolve::resolve(&typed, &parsed.file);
        let checked = efe_check::check(&typed, &parsed.file, &resolved);
        let e = &checked.diagnostics[0];
        assert!(
            e.message
                .contains("is 128, and `i8` holds only -128 to 127"),
            "{top}: {e:?}"
        );
        assert_eq!(
            e.hint.as_deref(),
            Some(
                "an untyped bit operation works on 64 bits before it meets a type; write the type explicitly, as in `!i8(0x0F)`"
            ),
            "{top}"
        );
        let untyped = format!(
            "{top}\nfn u(x) {{\n    print(x & {name});\n}}\nfn main() {{\n    u(1_i8);\n}}\n"
        );
        let error = try_run(&untyped)
            .expect("checks clean")
            .expect_err("fails when it runs");
        assert!(
            error.contains("can't convert 128 to `i8`")
                && error.contains(&format!("{HINT}, as in `!i8(0x0F)`")),
            "{top}\n{error}"
        );
    }
    // Built without bit operators: the plain message, while compiling.
    let src = "let K = 100 + 28;\nfn main() {\n    let x = 1_i8;\n    print(x & K);\n}\n";
    assert!(try_run(src).is_none(), "compiles");
    let src = "let K = (1 << 6) - 1;\nfn main() {\n    print(0xFF_u8 & K, 0xFFFF_u32 & K);\n}\n";
    assert_eq!(
        try_run(src).expect("checks clean").as_deref(),
        Ok("63 63\n")
    );
}
