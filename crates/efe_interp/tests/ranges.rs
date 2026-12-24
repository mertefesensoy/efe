//! Loops, slices, sizes and powers over the whole range of every integer type, and
//! integers that become floats (decisions 297 to 299).

mod common;

use std::fmt::Write;

use common::{error, run};

const TYPES: [(&str, i128, i128); 9] = [
    ("i4", -8, 7),
    ("i8", i8::MIN as i128, i8::MAX as i128),
    ("i16", i16::MIN as i128, i16::MAX as i128),
    ("i32", i32::MIN as i128, i32::MAX as i128),
    ("i64", i64::MIN as i128, i64::MAX as i128),
    ("u8", 0, u8::MAX as i128),
    ("u16", 0, u16::MAX as i128),
    ("u32", 0, u32::MAX as i128),
    ("u64", 0, u64::MAX as i128),
];

type Type = (&'static str, i128, i128);

/// Why a loop over `lo..hi` whose variable is an `of` doesn't start, if it doesn't.
fn refused(lo: i128, hi: i128, of: Type) -> Option<String> {
    let (name, least, most) = of;
    let (what, bad) = if lo >= hi {
        return None;
    } else if !(least..=most).contains(&lo) {
        ("starts at", lo)
    } else if hi - 1 > most {
        ("goes to", hi - 1)
    } else {
        return None;
    };
    Some(format!(
        "this range {what} {bad}, which the loop's variable can't hold: it is of type `{name}`, which holds {least} to {most}"
    ))
}

fn steps(lo: i128, hi: i128) -> String {
    (lo..hi).fold(String::new(), |mut s, i| {
        writeln!(s, "{i}").expect("write to a string");
        s
    })
}

/// Pairs of bounds of the types `a` and `b`, near the limits of both, whose loop has
/// few steps or doesn't start.
fn bounds(a: Type, b: Type, of: Type) -> Vec<(i128, i128)> {
    let mut near: Vec<i128> = [a.1, a.2, b.1, b.2, 0]
        .into_iter()
        .flat_map(|x| x - 2..=x + 2)
        .collect();
    near.sort_unstable();
    near.dedup();
    let mut out = Vec::new();
    for &lo in near.iter().filter(|x| (a.1..=a.2).contains(x)) {
        for &hi in near.iter().filter(|x| (b.1..=b.2).contains(x)) {
            if (-2..=4).contains(&(hi - lo)) || refused(lo, hi, of).is_some() {
                out.push((lo, hi));
            }
        }
    }
    out
}

/// Runs `f(a, b)` of `decl` for each pair of bounds, whose loop's variable is an `of`,
/// and compares what it prints, or its error, with the model. The error comes before
/// the first step, so nothing is printed.
fn compare(decl: &str, a: Type, b: Type, of: Type) -> usize {
    let mut fine = (String::new(), String::new());
    let pairs = bounds(a, b, of);
    let mut errors = 0;
    for &(lo, hi) in &pairs {
        let call = format!("f({}({lo}), {}({hi}));", a.0, b.0);
        match refused(lo, hi, of) {
            None => {
                writeln!(fine.0, "    {call} print(\"-\");").expect("write to a string");
                fine.1 += &steps(lo, hi);
                fine.1 += "-\n";
            }
            Some(message) => {
                // Each needs a run of its own.
                errors += 1;
                if errors > 6 {
                    continue;
                }
                let src = format!("{decl}\nfn main() {{ {call} }}");
                let (out, e) = printed(&src);
                assert!(e.contains(&message), "{src}\n{e}\nwanted: {message}");
                assert_eq!(out, "", "{src}");
            }
        }
    }
    let src = format!("{decl}\nfn main() {{\n{}}}", fine.0);
    assert_eq!(run(&src), fine.1, "{src}");
    pairs.len()
}

/// What `src` printed before its error, and the error.
fn printed(src: &str) -> (String, String) {
    let module = efe_ir::lower_source(src).unwrap_or_else(|| panic!("it checks: {src}"));
    let mut out = Vec::new();
    match efe_interp::run(&module, &mut out, &efe_interp::Options::default()) {
        Err(efe_interp::Stop::Error(e)) => (String::from_utf8(out).expect("UTF-8"), e.message),
        other => panic!("no error, but {other:?}:\n{src}"),
    }
}

/// `same(i, 0)` is an error unless `i` has the zero's type.
const SAME: &str = "fn same(x, y) { print(x + y); }\n";

#[test]
fn typed_loops_reach_their_type_s_limits() {
    let mut n = 0;
    for t in TYPES {
        let ty = t.0;
        let decl =
            format!("{SAME}fn f(a: {ty}, b: {ty}) {{ for i in a..b {{ same(i, {ty}(0)); }} }}");
        n += compare(&decl, t, t, t);
        // An element type's variable gives the same.
        let decl = format!(
            "{SAME}fn g(x: tensor[E; 2]) where E: int {{ for i in x[0]..x[1] {{ same(i, x[0] - x[0]); }} }}\nfn f(a: {ty}, b: {ty}) {{ g([a, b]); }}"
        );
        n += compare(&decl, t, t, t);
    }
    assert!(n > 300, "{n}");
}

/// A known type stays, whatever the bounds are: only the first and the last integer
/// must fit it.
#[test]
fn a_known_type_takes_bounds_of_other_types() {
    let i64s = TYPES[4];
    let mut n = 0;
    for a in TYPES {
        for b in TYPES {
            let ty = a.0;
            // The start's type is known, and the end's isn't.
            let decl =
                format!("{SAME}fn f(a: {ty}, b) {{ for i in a..b {{ same(i, {ty}(0)); }} }}");
            n += compare(&decl, a, b, a);
        }
        // `0..n` is an `i64` loop, and so is a range in a variable (decision 244).
        let decl = format!("{SAME}fn f(z, n) {{ for i in 0..n {{ same(i, 0_i64); }} }}");
        for hi in [0, 3] {
            let src = format!("{decl}\nfn main() {{ f(0, {}({hi})); }}", a.0);
            assert_eq!(run(&src), steps(0, hi));
        }
        let decl = format!(
            "{SAME}fn f(a: {0}, b: {0}) {{ let r = a..b; for i in r {{ same(i, 0_i64); }} }}",
            a.0
        );
        n += compare(&decl, a, a, i64s);
    }
    assert!(n > 1000, "{n}");
}

/// An unknown type is the bounds' type, which both must have (decision 297).
#[test]
fn an_unknown_type_is_the_bounds_type() {
    let written = format!("{SAME}fn f(a, b) {{ for i in a..b {{ same(i, b - b); }} }}");
    // Through a parameter, a function's result and a struct, the range keeps it.
    let passed = format!(
        "{SAME}fn walk(r, z) {{ for i in r {{ same(i, z); }} }}\nfn f(a, b) {{ walk(a..b, b - b); }}"
    );
    let returned = format!(
        "{SAME}fn mk(a, b) -> _ {{ a..b }}\nfn f(a, b) {{ for i in mk(a, b) {{ same(i, b - b); }} }}"
    );
    let typed = format!("{SAME}fn walk(r, z) {{ for i in r {{ same(i, z); }} }}\n");
    for a in TYPES {
        for decl in [&written, &passed, &returned] {
            compare(decl, a, a, a);
        }
        let ty = a.0;
        let decl = format!("{typed}fn f(a: {ty}, b: {ty}) {{ walk(a..b, {ty}(0)); }}");
        compare(&decl, a, a, a);
        for b in TYPES.into_iter().filter(|b| b.0 != a.0) {
            for decl in [&written, &passed] {
                // Also for an empty range, as typed code says while compiling.
                for hi in [0, 3] {
                    let src = format!("{decl}\nfn main() {{ f({}(1), {}({hi})); }}", a.0, b.0);
                    // `b - b` is no part of the loop.
                    let e = error(&src);
                    let want = format!(
                        "the bounds of this range have different types: `{}` and `{}`",
                        a.0, b.0
                    );
                    assert!(e.contains(&want), "{src}\n{e}");
                }
            }
        }
    }
}

#[test]
fn a_literal_bound_takes_the_other_s_type() {
    let decl = "fn same(x, y) { print(x + y); }\nfn f(a, b, z) { for i in a..b { same(i, z); } }";
    let runs = |call: &str| run(&format!("{decl}\nfn main() {{ {call} }}"));
    assert_eq!(runs("f(1, 3_u8, 0_u8);"), "1\n2\n");
    assert_eq!(runs("f(253_u8, 256, 0_u8);"), "253\n254\n255\n");
    assert_eq!(runs("f(1, 3, 0_i64);"), "1\n2\n");
    // Empty, so its bounds needn't fit.
    assert_eq!(runs("f(5_u8, -1, 0_u8);"), "");
    let fails = |call: &str| error(&format!("{decl}\nfn main() {{ {call} }}"));
    assert!(fails("f(253_u8, 257, 0_u8);").contains("this range goes to 256, which"));
    assert!(fails("f(-1, 2_u8, 0_u8);").contains("this range starts at -1, which"));
    // Two literals are an `i64` loop, as in typed code, where these don't compile.
    assert!(
        fails("f(18446744073709551613, 18446744073709551615, 0);")
            .contains("it is of type `i64`, which holds")
    );
    // A missing start is 0.
    let src = "fn same(x, y) { print(x + y); }\nfn f(b, z) { for i in ..b { same(i, z); } }\nfn main() { f(2_u8, 0_u8); }";
    assert_eq!(run(src), "0\n1\n");
}

/// The owner's examples (decision 298).
#[test]
fn the_last_integer_is_the_end_minus_one() {
    let f = |b: &str| {
        format!("fn f(b) {{ for i in 253_u8..b {{ print(i); }} }}\nfn main() {{ f({b}); }}")
    };
    for b in ["256", "256_i64", "256_u16"] {
        assert_eq!(run(&f(b)), "253\n254\n255\n");
    }
    let (out, e) = printed(&f("257"));
    assert_eq!(out, "");
    assert_eq!(
        e,
        "this range goes to 256, which the loop's variable can't hold: it is of type `u8`, which holds 0 to 255"
    );
    for (src, want) in [
        (
            "fn main() { for i in 9223372036854775805..9223372036854775807 { print(i); } }",
            "9223372036854775805\n9223372036854775806\n",
        ),
        (
            "fn main() { for i in 18446744073709551613_u64..18446744073709551615_u64 { print(i); } }",
            "18446744073709551613\n18446744073709551614\n",
        ),
        // The last step is the type's largest value.
        (
            "fn f(b) { for i in 9223372036854775806..b { print(i); } }\nfn main() { f(9223372036854775808_u64); }",
            "9223372036854775806\n9223372036854775807\n",
        ),
    ] {
        assert_eq!(run(src), want, "{src}");
    }
}

/// A slice or an index past `i64` fails with its own number.
#[test]
fn slices_and_indices_name_the_bound_they_got() {
    for (value, index, want) in [
        (
            "ones(3)",
            "0..n",
            "slice 0..18446744073709551615 is out of range",
        ),
        ("ones(3)", "n", "index 18446744073709551615 is out of range"),
        (
            "\"abc\"",
            "0..n",
            "byte offset 18446744073709551615 is out of range",
        ),
        (
            "\"abc\"",
            "n",
            "byte offset 18446744073709551615 is out of range",
        ),
        (
            "push([1], 2)",
            "0..n",
            "the slice 0..18446744073709551615 is out of range",
        ),
        (
            "push([1], 2)",
            "n",
            "index 18446744073709551615 is out of range",
        ),
    ] {
        for param in ["n: u64", "n"] {
            let src = format!(
                "fn f(x, {param}) {{ print(x[{index}]); }}\nfn main() {{ f({value}, 18446744073709551615_u64); }}"
            );
            assert!(error(&src).contains(want), "{src}\n{}", error(&src));
        }
    }
    // Bounds of two types are fine in a slice.
    assert_eq!(
        run("fn f(x, a, b) { print(x[a..b]); }\nfn main() { f(\"abcd\", 1_u8, 3_u64); }"),
        "bc\n"
    );
}

#[test]
fn a_power_with_a_large_exponent() {
    assert_eq!(
        run(
            "fn f(x, n) { print(x ** n); }\nfn main() { f(1_u64, 18446744073709551615_u64); f(0_u64, 18446744073709551615_u64); f(-1_i64, 5000000001_i64); f(-1_i64, 5000000000_i64); f(2_i64, 62_i64); }"
        ),
        "1\n0\n-1\n1\n4611686018427387904\n"
    );
    // The same in constants.
    assert_eq!(
        run(
            "let A: u64 = 1 ** 5000000000;\nlet B: i64 = (-1) ** 5000000001;\nlet C = 0 ** 5000000000;\nfn main() { print(A, B, C); }"
        ),
        "1 -1 0\n"
    );
    assert!(
        error("fn f(x, n) { print(x ** n); }\nfn main() { f(2_u64, 18446744073709551615_u64); }")
            .contains("overflows `u64`")
    );
}
