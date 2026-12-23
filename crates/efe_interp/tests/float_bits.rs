//! `to_bits` and `<type>_from_bits` (decisions 285 to 288): every pattern of
//! the narrow float types and chosen and random ones of `f32` and `f64`,
//! exactly, wherever a program keeps the value; and what they refuse.
//!
//! A round trip alone could hide two mistakes that cancel out. So the values
//! are also compared with the format's own formula, computed here, and the
//! storage itself is checked in `src/bits.rs`.

mod common;

use common::{error, main, run};

/// The seed of the random `f32` and `f64` patterns.
const SEED: u64 = 0x5EED_2026_1223;

/// SplitMix64, for the random patterns.
fn next(state: &mut u64) -> u64 {
    *state = state.wrapping_add(0x9E37_79B9_7F4A_7C15);
    let mut z = *state;
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^ (z >> 31)
}

/// Everything a program can do with a float without computing with it. Each
/// line of `check` counts a pattern that came out changed.
fn places(t: &str, u: &str) -> String {
    format!(
        r#"
struct Leaf {{ v: {t}; }}
struct Box[N] {{ v: {t}; t: tensor[{t}; N]; l: list[{t}]; inner: Leaf; }}
enum Kept[type T] {{ Some(v: T), Nothing }}
layer Lay {{ param w: tensor[{t}; 2]; }}

fn typed(x: {t}) -> {t} {{ x }}
fn generic(x: tensor[E; ..S]) -> tensor[E; ..S] {{ x }}
fn any[type T](x: T) -> T {{ x }}
fn untyped(x) -> _ {{ return x; }}
fn row(x: tensor[{t}; N]) -> tensor[{t}; N] {{ let y = x; y }}
fn differs(x: {t}, b: {u}) -> i64 {{ if to_bits(x) == b {{ 0 }} else {{ 1 }} }}
fn differs_untyped(x, b) -> i64 {{ if to_bits(x) == b {{ 0 }} else {{ 1 }} }}

fn check(b: {u}, c: bool) -> i64 {{
    let zero = {t}_from_bits(0);
    let x = {t}_from_bits(b);
    let mut bad = differs({t}_from_bits(b), b) + differs(x, b) + differs_untyped(x, b);
    // Variables.
    let mut m = zero;
    m = x;
    bad = bad + differs(m, b);
    let j = if c {{ x }} else {{ zero }};
    bad = bad + differs(j, b);
    // Calls.
    bad = bad + differs(typed(x), b) + differs(generic(x), b) + differs(any(x), b);
    bad = bad + differs(untyped(x), b) + differs({t}(x), b);
    // Lists.
    let mut l: list[{t}] = [zero, x];
    bad = bad + differs(l[1], b);
    l[0] = x;
    l = push(l, x);
    bad = bad + differs(l[0], b) + differs(last(l), b) + differs(reverse(l)[2], b);
    for y in l {{ bad = bad + differs(y, b); }}
    // Tensors: made, indexed, written, joined, moved around.
    let mut a: tensor[{t}; 2] = [x, zero];
    a[1] = x;
    let t = [a, a];
    bad = bad + differs(a[0], b) + differs(a[1], b) + differs(t[1, 0], b);
    bad = bad + differs(reshape(t, 4)[3], b) + differs(transpose(t, 0, 1)[1, 0], b);
    bad = bad + differs(expand(x, 3)[2], b) + differs(row(a)[1], b) + differs(t[0..1][0, 1], b);
    // Whole tensors at once.
    let both = to_bits(a);
    let back = {t}_from_bits(both);
    if both[0] != b || both[1] != b || to_bits(t)[1, 1] != b {{ bad = bad + 1; }}
    bad = bad + differs(back[0], b) + differs(back[1], b);
    // Fields, payloads, maps.
    let mut s = Box(v: x, t: a, l: l, inner: Leaf(v: x));
    bad = bad + differs(s.v, b) + differs(s.t[1], b) + differs(s.l[0], b) + differs(s.inner.v, b);
    s.v = zero;
    s.v = x;
    s.inner.v = x;
    s.t[0] = x;
    bad = bad + differs(s.v, b) + differs(s.inner.v, b) + differs(s.t[0], b);
    let mut k = Lay(w: a);
    k.w[1] = x;
    bad = bad + differs(k.w[0], b) + differs(k.w[1], b);
    match Kept.Some(v: x) {{
        Kept.Some(v) => {{ bad = bad + differs(v, b); }}
        Kept.Nothing => {{ bad = bad + 1; }}
    }}
    let mut h: map[i64, {t}] = [1: x];
    h[2] = x;
    bad = bad + differs(h[1], b) + differs(h[2], b);
    match get(h, 1) {{
        Option.Some(v) => {{ bad = bad + differs(v, b); }}
        Option.None => {{ bad = bad + 1; }}
    }}
    bad
}}
"#
    )
}

/// Runs `check` over `patterns` (an Efe tensor or range), and expects no
/// change and as many calls as there are patterns.
fn places_keep(t: &str, u: &str, patterns: &str, count: usize) {
    let src = format!(
        "{}\nfn main() {{\n    let mut bad = 0;\n    let mut n = 0;\n    for p in {patterns} {{\n        bad = bad + check({u}(p), true);\n        n = n + 1;\n    }}\n    print(bad, n);\n}}\n",
        places(t, u)
    );
    assert_eq!(run(&src), format!("0 {count}\n"), "{t}");
}

#[test]
fn places_notice_a_changed_pattern() {
    // The test above would pass if `differs` never saw a difference.
    let src = format!(
        "{}\nfn main() {{ print(differs(f16_from_bits(0x7E01), 0x7E00), check(0x7E01, false)); }}\n",
        places("f16", "u16")
    );
    assert_eq!(run(&src), "1 1\n");
}

/// A pattern's value by the format's definition, in Rust alone. `None` for a
/// NaN.
fn value(bits: u32, exponent: u32, mantissa: u32, ieee: bool) -> Option<f64> {
    let bias = (1 << (exponent - 1)) - 1;
    let e = (bits >> mantissa) & ((1 << exponent) - 1);
    let m = bits & ((1 << mantissa) - 1);
    let full = (1 << exponent) - 1;
    let size = if ieee && e == full {
        if m != 0 {
            return None;
        }
        f64::INFINITY
    } else if !ieee && e == full && m == (1 << mantissa) - 1 {
        return None;
    } else {
        let (lead, power) = if e == 0 { (0, 1) } else { (1 << mantissa, e) };
        let power = i32::try_from(power).expect("small") - bias;
        f64::from(lead + m) * 2f64.powi(power - i32::try_from(mantissa).expect("small"))
    };
    let negative = bits >> (exponent + mantissa) == 1;
    Some(if negative { -size } else { size })
}

/// The narrow types: name, unsigned type, exponent and mantissa bits, and
/// whether the top exponent is for infinities and NaNs.
const NARROW: [(&str, &str, u32, u32, bool); 4] = [
    ("f8e4m3", "u8", 4, 3, false),
    ("f8e5m2", "u8", 5, 2, true),
    ("f16", "u16", 5, 10, true),
    ("bf16", "u16", 8, 7, true),
];

#[test]
fn every_narrow_pattern_goes_both_ways_with_its_value() {
    std::thread::scope(|scope| {
        for (t, u, e, m, ieee) in NARROW {
            scope.spawn(move || {
                let n = 1_u32 << (1 + e + m);
                let out = main(&format!(
                    "    for i in 0..{n} {{\n        let x = {t}_from_bits({u}(i));\n        print(to_bits(x), f64(x));\n    }}"
                ));
                assert_eq!(out.lines().count(), n as usize, "{t}");
                let mut nans = 0;
                for (p, line) in (0..n).zip(out.lines()) {
                    let (bits, text) = line.split_once(' ').expect("two values");
                    assert_eq!(bits, p.to_string(), "{t}");
                    match value(p, e, m, ieee) {
                        None => {
                            nans += 1;
                            assert_eq!(text, "NaN", "{t} {p:#x}");
                        }
                        // By bits, so that -0.0 isn't 0.0.
                        Some(v) => assert_eq!(
                            text.parse::<f64>().expect("a number").to_bits(),
                            v.to_bits(),
                            "{t} {p:#x}"
                        ),
                    }
                }
                let want = if ieee { 2 * ((1 << m) - 1) } else { 2 };
                assert_eq!(nans, want, "{t}");
            });
        }
    });
}

#[test]
fn known_patterns() {
    assert_eq!(
        main(
            "    print(to_bits(1.0_f16), to_bits(1.0_bf16), to_bits(1.0_f8e4m3), to_bits(1.0_f8e5m2), to_bits(1.0_f32), to_bits(1.0_f64));"
        ),
        format!(
            "{} {} {} {} {} {}\n",
            0x3C00, 0x3F80, 0x38, 0x3C, 0x3F80_0000, 0x3FF0_0000_0000_0000_u64
        )
    );
    assert_eq!(
        main(
            "    print(f16_from_bits(0x3C00), bf16_from_bits(0x3F80), f8e4m3_from_bits(0x38), f8e5m2_from_bits(0x3C), f32_from_bits(0x3F80_0000), f64_from_bits(0x3FF0_0000_0000_0000));"
        ),
        "1.0 1.0 1.0 1.0 1.0 1.0\n"
    );
    assert_eq!(
        main(
            "    print(to_bits(-0.0_f32), to_bits(-0.0_f16), f32_from_bits(0x8000_0000), f64_from_bits(0xFFF0_0000_0000_0000));"
        ),
        "2147483648 32768 -0.0 -inf\n"
    );
}

/// Every pattern of the 8-bit types through every place. For the 16-bit types
/// every zero, subnormal, infinity and NaN, and in a debug build one normal
/// value in 13: a release run takes them all.
#[test]
fn narrow_patterns_survive_every_place() {
    std::thread::scope(|scope| {
        for (t, u, e, m, _) in NARROW {
            // Four parts, so that the parts of a wide type run side by side.
            for part in 0..4 {
                scope.spawn(move || {
                    let n = 1_u32 << (1 + e + m);
                    let full = (1 << e) - 1;
                    let picked: Vec<String> = (0..n)
                        .filter(|p| {
                            let exponent = (p >> m) & full;
                            n == 256
                                || !cfg!(debug_assertions)
                                || exponent == 0
                                || exponent == full
                                || p % 13 == 0
                        })
                        .skip(part)
                        .step_by(4)
                        .map(|p| p.to_string())
                        .collect();
                    places_keep(t, u, &format!("[{}]", picked.join(", ")), picked.len());
                });
            }
        }
    });
}

/// Patterns of a wide float with `mantissa` bits of `width`: the edges, NaNs
/// of both kinds with every single payload bit, both signs, and random ones.
fn wide_patterns(width: u32, mantissa: u32) -> Vec<u64> {
    let top = u64::MAX >> (64 - width);
    let sign = 1_u64 << (width - 1);
    let inf = (top >> (mantissa + 1)) << mantissa;
    let quiet = 1_u64 << (mantissa - 1);
    let mut v = vec![
        0,
        1,
        (1 << mantissa) - 1,
        1 << mantissa,
        inf - 1,
        inf,
        inf | quiet,
        inf | ((1 << mantissa) - 1),
        inf | (quiet - 1),
        inf | (0x2A_AAAA & (quiet - 1)),
    ];
    for bit in 0..mantissa {
        v.push(inf | (1 << bit));
        v.push(inf | quiet | (1 << bit));
    }
    let mut state = SEED;
    for _ in 0..100 {
        // Any pattern, a subnormal, and a NaN of either kind.
        v.push(next(&mut state) & top & !sign);
        v.push(next(&mut state) & ((1 << mantissa) - 1));
        v.push(inf | (next(&mut state) & ((1 << mantissa) - 1)) | 1);
    }
    let negative: Vec<u64> = v.iter().map(|p| p | sign).collect();
    v.extend(negative);
    v
}

#[test]
fn wide_patterns_survive_every_place() {
    std::thread::scope(|scope| {
        for (t, u, width, mantissa) in [("f32", "u32", 32, 23), ("f64", "u64", 64, 52)] {
            scope.spawn(move || {
                let all = wide_patterns(width, mantissa);
                let list: Vec<String> = all.iter().map(|p| format!("{p}_{u}")).collect();
                places_keep(t, u, &format!("[{}]", list.join(", ")), all.len());
                // The value too, from Rust's own reading of the pattern.
                let out = main(&format!(
                    "    for p in [{}] {{\n        print({t}_from_bits(p));\n    }}",
                    list.join(", ")
                ));
                assert_eq!(out.lines().count(), all.len());
                for (p, text) in all.iter().zip(out.lines()) {
                    let want = if width == 32 {
                        f64::from(f32::from_bits(u32::try_from(*p).expect("32 bits")))
                    } else {
                        f64::from_bits(*p)
                    };
                    if want.is_nan() {
                        assert_eq!(text, "NaN", "{t} {p:#x}");
                    } else if width == 32 {
                        let got: f32 = text.parse().expect("a number");
                        assert_eq!(u64::from(got.to_bits()), *p, "{t}");
                    } else {
                        let got: f64 = text.parse().expect("a number");
                        assert_eq!(got.to_bits(), *p, "{t}");
                    }
                }
            });
        }
    });
}

#[test]
fn signed_integers_reinterpret_both_ways() {
    // Every `i8` and `i16`, against Rust.
    let out =
        main("    for i in -128..128 { print(to_bits(i8(i)), i8_from_bits(to_bits(i8(i)))); }");
    for (i, line) in (i8::MIN..=i8::MAX).zip(out.lines()) {
        assert_eq!(line, format!("{} {i}", u8::from_ne_bytes(i.to_ne_bytes())));
    }
    let out = main(
        "    for i in -32768..32768 { print(to_bits(i16(i)), i16_from_bits(to_bits(i16(i)))); }",
    );
    assert_eq!(out.lines().count(), 65_536);
    for (i, line) in (i16::MIN..=i16::MAX).zip(out.lines()) {
        assert_eq!(line, format!("{} {i}", u16::from_ne_bytes(i.to_ne_bytes())));
    }
    let mut state = SEED;
    for edge in [
        0,
        1,
        u64::MAX,
        1 << 63,
        (1 << 63) - 1,
        1 << 31,
        (1 << 31) - 1,
    ]
    .into_iter()
    .chain((0..20).map(|_| next(&mut state)))
    {
        let low = u32::try_from(edge & 0xFFFF_FFFF).expect("32 bits");
        let (a, b) = (
            i64::from_ne_bytes(edge.to_ne_bytes()),
            i32::from_ne_bytes(low.to_ne_bytes()),
        );
        assert_eq!(
            main(&format!(
                "    print(i64_from_bits({edge}), to_bits({a}_i64), i32_from_bits({low}), to_bits({b}_i32));\n    print(to_bits([{a}_i64, 0]), i32_from_bits([{low}, 0]));"
            )),
            format!("{a} {edge} {b} {low}\n[{edge}, 0] [{b}, 0]\n")
        );
    }
}

#[test]
fn unsigned_integers_are_their_own_bits() {
    assert_eq!(
        main(
            "    let t: tensor[u16; 2, 2] = [[1, 2], [3, 65535]];\n    print(to_bits(255_u8), to_bits(t), to_bits(4294967295_u32), to_bits(18446744073709551615_u64));"
        ),
        "255 [[1, 2], [3, 65535]] 4294967295 18446744073709551615\n"
    );
}

/// The message of the runtime error of `src`.
fn stops(src: &str) -> String {
    let e = error(src);
    let line = e.lines().next().unwrap_or("");
    line.strip_prefix("runtime error: ")
        .unwrap_or(line)
        .to_owned()
}

/// A program calling an untyped `f` with `args`.
fn untyped(params: &str, body: &str, args: &str) -> String {
    format!("fn f({params}) {{\n    print({body});\n}}\nfn main() {{\n    f({args});\n}}\n")
}

#[test]
fn untyped_code_uses_the_types_its_values_have() {
    assert_eq!(run(&untyped("x", "to_bits(x)", "1.0_f16")), "15360\n");
    assert_eq!(
        run(&untyped("x", "to_bits(x)", "[1.0_f32, -0.0]")),
        "[1065353216, 2147483648]\n"
    );
    assert_eq!(run(&untyped("x", "f16_from_bits(x)", "15360_u16")), "1.0\n");
    // The name fixes the type, so a number without one takes it.
    assert_eq!(run(&untyped("x", "f16_from_bits(x)", "15360")), "1.0\n");
    assert_eq!(
        run(&untyped("a, b", "wrapping_mul(a, b)", "200_u8, 2")),
        "144\n"
    );
    assert_eq!(
        run(&untyped("a, b", "wrapping_add(a, b)", "[250_u8, 1], 10_u8")),
        "[4, 11]\n"
    );
}

#[test]
fn untyped_code_stops_where_typed_code_does_not_check() {
    let untyped_bits = "`to_bits` needs a number with a type, since the type decides the bits";
    assert_eq!(stops(&untyped("x", "to_bits(x)", "1.5")), untyped_bits);
    assert_eq!(stops(&untyped("x", "to_bits(x)", "[1, 2]")), untyped_bits);
    assert_eq!(
        stops(&untyped("a, b", "wrapping_add(a, b)", "200, 100")),
        "`wrapping_add` needs a type on one side at least, since the type decides where it wraps"
    );
    for (x, ty) in [("3_i4", "i4"), ("true", "bool")] {
        assert_eq!(
            stops(&untyped("x", "to_bits(x)", x)),
            format!("`to_bits` doesn't apply to `{ty}`: no unsigned integer type has its width")
        );
    }
    assert_eq!(
        stops(&untyped("a, b", "wrapping_mul(a, b)", "1.5_f32, 2")),
        "`wrapping_mul` works on integers, not `f32`"
    );
    assert_eq!(
        stops(&untyped("a, b", "wrapping_mul(a, b)", "true, false")),
        "`wrapping_mul` works on integers, not `bool`"
    );
    assert_eq!(
        stops(&untyped("a, b", "wrapping_mul(a, b)", "1_u8, 1_u16")),
        "`wrapping_mul` needs one element type on both sides, but these are `u8` and `u16`"
    );
    assert_eq!(
        stops(&untyped(
            "a, b",
            "wrapping_add(a, b)",
            "[1_u8, 2], [1_u8, 2, 3]"
        )),
        "shapes of `wrapping_add` don't match: [2] wrapping_add [3]"
    );
    assert_eq!(
        stops(&untyped("x", "f32_from_bits(x)", "3_i64")),
        "`f32_from_bits` needs a `u32`, not `i64`"
    );
    assert_eq!(
        stops(&untyped("x", "f32_from_bits(x)", "3.0")),
        "`f32_from_bits` needs a `u32`, not `{float}`"
    );
}

#[test]
fn what_meets_a_type_must_fit_it_before_it_wraps() {
    let fit = |n: &str| format!("can't convert {n} to `u8`, which holds 0 to 255");
    // Never 44.
    assert_eq!(
        stops(&untyped("a, b", "wrapping_add(a, b)", "200_u8, 300")),
        fit("300")
    );
    assert_eq!(
        stops(&untyped("x", "f8e4m3_from_bits(x)", "300")),
        fit("300")
    );
    // A typed scalar beside a tensor takes its type, as for `+`. `+` checks its
    // result, 199; here the -1 itself doesn't fit.
    for n in ["300", "-1"] {
        let src = format!(
            "fn main() {{\n    let t: tensor[u8; 2] = [200, 1];\n    print(wrapping_add(t, {n}_i64));\n}}\n"
        );
        assert_eq!(stops(&src), fit(n));
        assert_eq!(
            stops(&untyped(
                "a, b",
                "wrapping_add(a, b)",
                &format!("[200_u8, 1], {n}_i64")
            )),
            fit(n)
        );
    }
}

#[test]
fn ordinary_operators_still_overflow() {
    let e = stops("fn main() {\n    let x: u64 = 18446744073709551615;\n    print(x * 3);\n}\n");
    assert!(e.contains("overflows `u64`"), "{e}");
}

// ----- Gradients (decision 288) -----

const FOLLOWED: &str =
    "`to_bits` can't take a value that `grad` follows: no gradient passes through its bits";

#[test]
fn to_bits_of_a_followed_value_stops() {
    // The parameter itself, something computed from it, and in a callee.
    for body in [
        "f32_from_bits(to_bits(x))",
        "f32_from_bits(to_bits(x .* x + 1.0))",
        "through(x)",
    ] {
        let src = format!(
            "fn through(y: tensor[f32; N]) -> tensor[f32; N] {{ f32_from_bits(to_bits(y)) }}\nfn g(x: tensor[f32; 2]) -> tensor[f32; 2] {{\n    let loss = sum({body});\n    grad(loss, wrt: x)\n}}\nfn main() {{\n    print(g([1.0, 2.0]));\n}}\n"
        );
        assert_eq!(stops(&src), FOLLOWED, "{body}");
    }
    // Before the loss needs it, and for a float that isn't the target: every
    // float parameter is followed.
    let src = "fn g(x: tensor[f32; 2], d: tensor[f32; 2]) -> tensor[f32; 2] {\n    let b = to_bits(d);\n    let loss = sum(x .* d);\n    grad(loss, wrt: x)\n}\nfn main() {\n    print(g([1.0, 2.0], [1.0, 2.0]));\n}\n";
    assert_eq!(stops(src), FOLLOWED);
}

/// The specification's list of what is followed ("Bits and wrapping").
#[test]
fn what_a_gradient_follows() {
    let program = |body: &str| {
        format!(
            "struct S {{ v: tensor[f32; 2]; }}\nlayer L {{ param w: tensor[f32; 2]; buffer b: tensor[f32; 2]; }}\nfn g(x: tensor[f32; 2], s: S, l: L, q: list[f32], o: Option[f32], k: tensor[i64; 2]) -> tensor[f32; 2] {{\n    let loss = sum(x .* x);\n    {body}\n    grad(loss, wrt: x)\n}}\nfn main() {{\n    let x: tensor[f32; 2] = [1.0, 2.0];\n    let r = g(x, S(v: x), L(w: x, b: x), [1.0, 2.0], Option.Some(v: 1.0), [1, 2]);\n}}\n"
        )
    };
    for e in [
        "x",
        "s.v",
        "l.w",
        "l.b",
        "x[0]",
        "[x, x]",
        "f16(x)",
        "x % 2.0",
        "max(x)",
        "softmax(x)",
        "norm(l)",
        "loss",
        "expand(x, 2, 2)",
        "if x[0] > 0.0 { x } else { ones(2) }",
    ] {
        assert_eq!(
            stops(&program(&format!("print(to_bits({e}));"))),
            FOLLOWED,
            "{e}"
        );
    }
    for body in [
        "let l2: list[tensor[f32; 2]] = [x]; print(to_bits(l2[0]));",
        "let mut z: tensor[f32; 2] = ones(2); z[0] = x[0]; print(to_bits(z));",
        "let d = grad(loss, wrt: x); print(to_bits(x - d));",
    ] {
        assert_eq!(stops(&program(body)), FOLLOWED, "{body}");
    }
    for body in [
        "print(to_bits(q[0]));",
        "print(to_bits(round(x)), to_bits(floor(x)), to_bits(ceil(x)));",
        "print(to_bits(zeros_like(x)), to_bits(ones_like(x)), to_bits(f32(k)));",
        "print(to_bits(normal(2, std: x[0])), to_bits(uniform(2, high: x[0])));",
        "print(to_bits(grad(loss, wrt: x)));",
        "match o { Option.Some(v) => { print(to_bits(v)); } Option.None => {} }",
    ] {
        assert_eq!(run(&program(body)).lines().count(), 1, "{body}");
    }
}

/// Only the outermost call of a function with a `grad` decides: what an inner
/// one returns, its own `grad` not reached, is still followed.
#[test]
fn an_inner_gradient_function_does_not_end_the_following() {
    let program = |inside: &str, after: &str| {
        format!(
            "fn maybe(x: tensor[f32; 2], c: bool) -> tensor[f32; 2] {{\n    let y = x * 2.0;\n    if c {{ let l = sum(y); return grad(l, wrt: x); }}\n    y\n}}\nfn outer(x: tensor[f32; 2], k: list[f32]) -> tensor[f32; 2] {{\n    let l = sum(x .* x);\n    {inside}\n    grad(l, wrt: x)\n}}\nfn main() {{\n    let x: tensor[f32; 2] = [1.0, 2.0];\n    let r = outer(x, [1.0]);\n    {after}\n}}\n"
        )
    };
    for inside in [
        "print(to_bits(maybe(x, false)));",
        "let q = maybe(x, false); print(to_bits(x));",
    ] {
        assert_eq!(stops(&program(inside, "")), FOLLOWED, "{inside}");
    }
    for (inside, after) in [
        ("print(to_bits(maybe([k[0], 1.0], false)));", ""),
        ("print(to_bits(parse_f32(str(x[0]))));", ""),
        ("", "print(to_bits(maybe(x, false)), to_bits(r));"),
    ] {
        assert_eq!(
            run(&program(inside, after)).lines().count(),
            1,
            "{inside}{after}"
        );
    }
}

/// Globals keep a pattern, signalling NaNs included.
#[test]
fn patterns_survive_globals() {
    for (t, u, bits) in [
        ("f8e4m3", "u8", "0xFF"),
        ("f8e5m2", "u8", "0x7D"),
        ("f16", "u16", "0x7C01"),
        ("bf16", "u16", "0xFF81"),
        ("f32", "u32", "0x7F80_0001"),
        ("f64", "u64", "0x7FF0_0000_0000_0001"),
    ] {
        let src = format!(
            "let A = {t}_from_bits({bits}_{u});\nlet T: tensor[{t}; 2] = [A, A];\nfn read() -> {t} {{ A }}\nfn main() {{ print(to_bits(A) == {bits}_{u}, to_bits({t}(A)) == {bits}_{u}, to_bits(T)[1] == {bits}_{u}, to_bits(read()) == {bits}_{u}); }}\n"
        );
        assert_eq!(run(&src), "true true true true\n", "{t}");
    }
}

#[test]
fn the_ways_round_a_followed_value_work() {
    // As its message says: in the caller, passing the bits in, and on what
    // the function returns. Integers and constants are never followed.
    let src = "fn g(x: tensor[f32; 2], b: tensor[u32; 2], k: tensor[i64; 2]) -> tensor[f32; 2] {\n    print(to_bits(k), to_bits(1.0_f32), wrapping_mul(b, 2));\n    let loss = sum(x .* f32_from_bits(b));\n    grad(loss, wrt: x)\n}\nfn main() {\n    let x = [1.0_f32, 2.0];\n    print(to_bits(g(x, to_bits(x), [1, 2])));\n}\n";
    assert_eq!(
        run(src),
        "[1, 2] 1065353216 [2130706432, 2147483648]\n[1065353216, 1073741824]\n"
    );
}
