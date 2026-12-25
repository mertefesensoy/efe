//! Decision 313: the value alone decides the type of a weak integer. It is an `i64` if
//! that holds it, and a `u64` if not. A weak tensor is a `u64` one only if an element
//! needs it, whatever its elements were before.
//!
//! Generated chains of operators around `2^63` compare three answers: the value the checker
//! folds, the value the run computes, and exact arithmetic in this file. A constant in a
//! pattern holds the checker's value, so `match x { c => …, _ => … }` compares it with the
//! run's.
//!
//! `EFE_WEAKFUZZ` sets the number of chains of each kind (200 by default) and
//! `EFE_WEAKFUZZ_SEED` the seed.

mod common;

use common::{error, main, outcome, run};
use efe_interp::Options;

const M: i128 = 1 << 64;
const HALF: i128 = 1 << 63;

/// Numbers next to the ends of `i64` and `u64`, and small ones.
const NEAR: [i128; 20] = [
    0,
    1,
    2,
    3,
    5,
    63,
    64,
    -1,
    -2,
    -5,
    1 << 31,
    1 << 62,
    HALF - 2,
    HALF - 1,
    HALF,
    HALF + 1,
    M - 2,
    M - 1,
    1 - HALF,
    -HALF,
];

/// The exact answers. A weak tensor is its elements, and a scalar is one of them.
mod exact {
    use super::{HALF, M};

    /// True if it is a `u64` tensor.
    pub fn large(x: &[i128]) -> bool {
        x.iter().any(|v| *v >= HALF)
    }

    /// `v`, if one of the two types holds all of it.
    pub fn held(v: Vec<i128>) -> Option<Vec<i128>> {
        let i64s = v.iter().all(|x| (-HALF..HALF).contains(x));
        let u64s = v.iter().all(|x| (0..M).contains(x));
        (i64s || u64s).then_some(v)
    }

    pub fn not(x: &[i128]) -> Vec<i128> {
        let top = if large(x) { M - 1 } else { -1 };
        x.iter().map(|v| top - v).collect()
    }

    pub fn shl(x: &[i128], c: u32) -> Vec<i128> {
        let large = large(x);
        let one = |v: &i128| {
            let low = (v.rem_euclid(M) * (1_i128 << c)).rem_euclid(M);
            if large || low < HALF { low } else { low - M }
        };
        x.iter().map(one).collect()
    }

    pub fn shr(x: &[i128], c: u32) -> Vec<i128> {
        x.iter().map(|v| v.div_euclid(1_i128 << c)).collect()
    }

    /// `x op y` of one pair, or `None` past `i128`.
    pub fn pair(op: &str, x: i128, y: i128) -> Option<i128> {
        match op {
            "+" => x.checked_add(y),
            "-" => x.checked_sub(y),
            "*" => x.checked_mul(y),
            "/" => x.checked_div(y),
            "%" => x.checked_rem(y),
            "**" => x.checked_pow(u32::try_from(y).ok()?),
            "&" => Some(x & y),
            "|" => Some(x | y),
            "^" => Some(x ^ y),
            _ => unreachable!("{op}"),
        }
    }
}

/// The same chains every run.
struct Rng(u64);

impl Rng {
    fn below(&mut self, n: usize) -> usize {
        self.0 = self
            .0
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        usize::try_from(self.0 >> 33).expect("31 bits") % n
    }

    fn near(&mut self) -> i128 {
        NEAR[self.below(NEAR.len())]
    }

    /// Such a number that `fits`.
    fn one(&mut self, fits: impl Fn(i128) -> bool) -> i128 {
        loop {
            let v = self.near();
            if fits(v) {
                return v;
            }
        }
    }
}

fn env(name: &str) -> Option<u64> {
    std::env::var(name).ok()?.parse().ok()
}

fn chains() -> u64 {
    env("EFE_WEAKFUZZ").unwrap_or(200)
}

fn rng(kind: u64) -> Rng {
    let seed = env("EFE_WEAKFUZZ_SEED").unwrap_or(0x5EED_2026_1225);
    Rng(seed.wrapping_mul(8).wrapping_add(kind))
}

/// A number as an operand.
fn lit(v: i128) -> String {
    if v < 0 {
        format!("({v})")
    } else {
        v.to_string()
    }
}

/// An untyped tensor of `v`, which `[…]` alone can hold only as `i64`s.
fn tensor(v: &[i128]) -> String {
    let top = v.iter().copied().max().unwrap_or(0);
    let by = (top - (HALF - 1)).max(0);
    let items: Vec<String> = v.iter().map(|x| (x - by).to_string()).collect();
    let made = format!("u([{}])", items.join(", "));
    if by == 0 {
        made
    } else {
        format!("({made} + {by})")
    }
}

fn shown(v: &[i128]) -> String {
    let items: Vec<String> = v.iter().map(ToString::to_string).collect();
    format!("[{}]", items.join(", "))
}

/// One operator: its text with `@` for the operand, and what it gives of `x`.
fn step(r: &mut Rng, x: &[i128]) -> (String, Option<Vec<i128>>) {
    let count = [0, 1, 2, 31, 60, 61, 62, 63][r.below(8)];
    let (text, v) = match r.below(12) {
        0..=2 => ("!@".to_owned(), Some(exact::not(x))),
        3 | 4 => ("-@".to_owned(), Some(x.iter().map(|v| -v).collect())),
        5 => (format!("@ << {count}"), Some(exact::shl(x, count))),
        6 | 7 => (format!("@ >> {count}"), Some(exact::shr(x, count))),
        k => {
            let op = ["+", "-", "*", "/", "%", "**", "&", "|", "^"][r.below(9)];
            let y = match op {
                "**" => r.below(4) as i128,
                "/" | "%" => loop {
                    let y = r.near();
                    if y != 0 {
                        break y;
                    }
                },
                _ => r.near(),
            };
            // `y - x` too: what is on the left isn't always the tensor.
            if k == 11 && matches!(op, "+" | "-" | "*" | "&" | "|" | "^") {
                let v = x.iter().map(|v| exact::pair(op, y, *v)).collect();
                (format!("{} {op} @", lit(y)), v)
            } else {
                let v = x.iter().map(|v| exact::pair(op, *v, y)).collect();
                (format!("@ {op} {}", lit(y)), v)
            }
        }
    };
    (text, v.and_then(exact::held))
}

/// `src` must stop with an error of the program itself.
fn refused(src: &str) {
    let e = error(src);
    assert!(
        e.contains("overflows") || e.contains("no integer type holds both"),
        "{e}\n{src}"
    );
}

const U: &str = "fn u(x) -> _ { x }\n";

#[test]
fn the_reported_programs() {
    let consts = "let A = 9223372036854775807;\nlet B = A + 1;\nlet C = B >> 60;\nlet D = !C;\n";
    assert_eq!(
        run(&format!(
            "{consts}fn u(x) -> _ {{ x }}
             fn main() {{
                 print(A, B, C, D, -B);
                 match u(D) {{ D => print(\"same\"), _ => print(\"differs\") }}
             }}"
        )),
        "9223372036854775807 9223372036854775808 8 -9 -9223372036854775808\nsame\n"
    );
    // The untyped count of a typed shift, which another evaluator folds.
    assert_eq!(
        main(
            "let k: u64 = 1 << (!((9223372036854775807 + 1) >> 60) + 12);
             match k { k => print(\"same\"), _ => print(\"differs\") }
             print(k);"
        ),
        "same\n8\n"
    );
}

/// Scalars and tensors of one element, each step compared with the checker's constant.
#[test]
fn the_checker_and_the_run_agree() {
    let mut r = rng(0);
    let (mut steps, mut stops) = (0, 0);
    for _ in 0..chains() {
        let mut x = vec![r.near()];
        let mut src = format!(
            "{U}fn main() {{\nlet c0 = {};\nlet s0 = u({});\nlet t0 = {};\n",
            x[0],
            x[0],
            tensor(&x)
        );
        let mut want = String::new();
        for k in 1..=12 {
            let (text, next) = step(&mut r, &x);
            let of = |name: &str| text.replace('@', &format!("{name}{}", k - 1));
            let Some(next) = next else {
                // Neither a value for the checker nor for the run.
                stops += 1;
                let bad = text.replace('@', &lit(x[0]));
                let alone = format!("{U}fn main() {{ print({bad}); }}");
                // `-9223372036854775809` is a literal, which doesn't compile.
                if text != "-@" || x[0] < 0 {
                    refused(&alone);
                }
                refused(&format!(
                    "{U}fn main() {{ print({}); }}",
                    text.replace('@', &format!("u({})", x[0]))
                ));
                refused(&format!(
                    "{U}fn main() {{ print({}); }}",
                    text.replace('@', &tensor(&x))
                ));
                let folded = format!(
                    "{U}fn main() {{ let c = {bad}; match u(0) {{ c => print(1), _ => print(2) }} }}"
                );
                assert!(efe_ir::lower_source(&folded).is_none(), "{folded}");
                src.push_str(&format!(
                    "let c{k} = c{0};\nlet s{k} = s{0};\nlet t{k} = t{0};\n",
                    k - 1
                ));
                continue;
            };
            steps += 1;
            x = next;
            src.push_str(&format!(
                "let c{k} = {};\nlet s{k} = {};\nlet t{k} = {};\n",
                of("c"),
                of("s"),
                of("t")
            ));
            for got in [format!("s{k}"), format!("t{k}[0]"), format!("u(c{k})")] {
                src.push_str(&format!(
                    "match {got} {{ c{k} => print(\"=\"), _ => print(\"{got} differs\", {got}) }}\n"
                ));
                want.push_str("=\n");
            }
            src.push_str(&format!(
                "print(s{k}, t{k}, sum(t{k}), max(t{k}), min(t{k}), t{k} @ u([1]));\n"
            ));
            let v = x[0];
            want.push_str(&format!("{v} [{v}] {v} {v} {v} {v}\n"));
        }
        src.push_str("}\n");
        assert_eq!(run(&src), want, "{src}");
    }
    eprintln!("{steps} steps with a value, {stops} without");
    assert!(steps > stops && stops > 0);
}

/// The untyped part of a typed constant is folded by an evaluator of its own. `1 << (e - k)`
/// is right only if `e` is exactly the number that `k` was chosen for.
#[test]
fn the_untyped_part_of_a_typed_constant() {
    let mut r = rng(1);
    let mut tried = 0;
    for _ in 0..chains() {
        let mut x = vec![r.near()];
        let mut text = lit(x[0]);
        for _ in 0..6 {
            let (op, next) = step(&mut r, &x);
            if let Some(next) = next {
                x = next;
                text = format!("({})", op.replace('@', &text));
            }
        }
        let count = r.below(64) as i128;
        let by = x[0] - count;
        if !(-HALF..M).contains(&by) {
            continue;
        }
        tried += 1;
        let src = format!(
            "{U}fn main() {{
                 let k: u64 = 1 << ({text} - {});
                 match u(k) {{ k => print(\"=\"), _ => print(\"differs\") }}
                 print(k);
             }}",
            lit(by)
        );
        assert_eq!(run(&src), format!("=\n{}\n", 1_i128 << count), "{src}");
    }
    assert!(tried * 2 > chains(), "{tried}");
}

/// Tensors of several elements, where one large element makes a `u64` tensor of all: with
/// slices and writes, which leave small numbers in one, and with the reductions and `@`.
#[test]
fn tensors_follow_all_their_elements() {
    let mut r = rng(2);
    let (mut stale, mut stops) = (0, 0);
    for _ in 0..chains() {
        // Of either type: with negative numbers, or with ones that need a `u64`.
        let (n, sign) = (2 + r.below(3), r.below(2) == 0);
        let mut x: Vec<i128> = (0..n)
            .map(|_| r.one(|v| if sign { v < HALF } else { v >= 0 }))
            .collect();
        let mut src = format!("{U}fn main() {{\nlet mut t = {};\n", tensor(&x));
        let mut want = String::new();
        // Whether `t` came from a `u64` tensor by slices and writes alone.
        let mut kept = false;
        let mut stopped = false;
        for _ in 0..12 {
            let n = x.len();
            let (mut i, mut y) = (r.below(n), r.near());
            // Numbers for the other side of `@`.
            let w: Vec<i128> = (0..n).map(|_| r.near() % 5).collect();
            let sum = |v: Vec<i128>| vec![v.iter().sum::<i128>()];
            kept |= exact::large(&x);
            let small = kept && !exact::large(&x);
            let mut kind = r.below(12);
            // Often what this is about: the large numbers go, and then an operator that
            // reads the type.
            if let (Some(k), 0) = (x.iter().position(|v| *v >= HALF), r.below(2)) {
                (kind, i, y) = (0, k, r.one(|v| (0..HALF).contains(&v)));
            } else if small && r.below(2) == 0 {
                kind = 9;
            }
            let (text, next) = match kind {
                // A write takes the type that the tensor has before it.
                k @ 0..=2 => {
                    let to = if k == 0 { n } else { i + 1 };
                    let at = if k == 1 {
                        i.to_string()
                    } else {
                        format!("{i}..{to}")
                    };
                    let mut next = x.clone();
                    next[i..to].fill(y);
                    let fits = if exact::large(&x) {
                        (0..M).contains(&y)
                    } else {
                        (-HALF..HALF).contains(&y)
                    };
                    (format!("t[{at}] = {y};"), fits.then_some(next))
                }
                3 if n > 1 => {
                    let i = i.min(n - 2);
                    let part = x[i..i + 2].to_vec();
                    (format!("t = t[{i}..{}];", i + 2), Some(part))
                }
                // These print what they give and leave `t` as it is.
                k @ 4..=7 => {
                    let (text, v) = match k {
                        4 => ("reshape(sum(t), 1)".to_owned(), sum(x.clone())),
                        5 => {
                            let text = format!("reshape(t @ {}, 1)", tensor(&w));
                            (text, sum(x.iter().zip(&w).map(|(a, b)| a * b).collect()))
                        }
                        6 => {
                            let text = format!(
                                "reshape(reshape(t, {n}, 1) @ reshape({}, 1, {n}), {})",
                                tensor(&w),
                                n * n
                            );
                            let v = x.iter().flat_map(|a| w.iter().map(move |b| a * b));
                            (text, v.collect())
                        }
                        _ => {
                            let (top, low) = (x.iter().max(), x.iter().min());
                            src.push_str("print(max(t), min(t));\n");
                            want.push_str(&format!("{} {}\n", top.unwrap(), low.unwrap()));
                            continue;
                        }
                    };
                    let Some(v) = exact::held(v) else {
                        // Most chains should go on.
                        if r.below(8) > 0 {
                            continue;
                        }
                        src.push_str(&format!("print({text});\n"));
                        stopped = true;
                        break;
                    };
                    src.push_str(&format!("print({text});\n"));
                    want.push_str(&format!("{}\n", shown(&v)));
                    continue;
                }
                8 => {
                    kept = false;
                    let (text, v): (_, Vec<i128>) = match r.below(3) {
                        0 => ("abs(t)".to_owned(), x.iter().map(|v| v.abs()).collect()),
                        1 => {
                            let v = x.iter().map(|v| *v.max(&y)).collect();
                            (format!("maximum(t, {y})"), v)
                        }
                        _ => {
                            let v = x.iter().map(|v| *v.min(&y)).collect();
                            (format!("minimum({y}, t)"), v)
                        }
                    };
                    (format!("t = {text};"), exact::held(v))
                }
                _ => {
                    let (text, next) = step(&mut r, &x);
                    // What reads the type, on a tensor that may be stored as the other.
                    let reads = text == "!@" || text.contains("@ <<");
                    stale += u32::from(reads && small);
                    kept = false;
                    (format!("t = {};", text.replace('@', "t")), next)
                }
            };
            let before = src.clone();
            src.push_str(&format!("{text}\nprint(t);\n"));
            let Some(next) = next else {
                // All up to here runs, and prints what it should.
                assert_eq!(run(&format!("{before}}}")), want, "{before}");
                stopped = true;
                break;
            };
            x = next;
            want.push_str(&format!("{}\n", shown(&x)));
        }
        stops += u32::from(stopped);
        src.push_str("}\n");
        for moves in [true, false] {
            let options = Options {
                moves,
                ..Options::default()
            };
            match outcome(&src, &options) {
                Ok((out, _)) => {
                    assert!(!stopped, "it should stop:\n{src}\nbut it printed\n{out}");
                    assert_eq!(out, want, "{src}");
                }
                Err(e) => assert!(
                    stopped
                        && ["overflows", "no integer type holds both", "can't convert"]
                            .iter()
                            .any(|m| e.contains(m)),
                    "{e}\n{src}"
                ),
            }
        }
    }
    eprintln!("{stale} times `!` or `<<` of small numbers from a `u64` tensor; {stops} stops");
    assert!(stale > 0 && stops > 0);
}

/// A write into a tensor whose large number is gone, and what it keeps.
#[test]
fn a_write_takes_the_type_of_the_tensor_before_it() {
    let t = "let mut t = u([1, 9223372036854775807]) + 1;";
    let go = |body: &str| run(&format!("{U}fn main() {{ {t} {body} }}"));
    let stop = |body: &str| error(&format!("{U}fn main() {{ {t} {body} }}"));
    // `[2, 2^63]` is a `u64` tensor until its large number is replaced.
    assert!(stop("t[0] = -1;").contains("can't convert -1 to `u64`"));
    assert_eq!(
        go("t[1] = 5; t[0] = -1; print(t, !t);"),
        "[-1, 5] [0, -6]\n"
    );
    assert_eq!(
        go("t[0] = 18446744073709551615; print(t);"),
        "[18446744073709551615, 9223372036854775808]\n"
    );
    // Then it is an `i64` one, which a large number doesn't fit.
    let e = stop("t[1] = 5; t[0] = 9223372036854775808;");
    assert!(
        e.contains("can't convert 9223372036854775808 to `i64`"),
        "{e}"
    );
    let e = error(&format!(
        "{U}fn main() {{ let mut t = u([1, 2]); t[0] = 9223372036854775808; }}"
    ));
    assert!(
        e.contains("can't convert 9223372036854775808 to `i64`"),
        "{e}"
    );
    // A copy that something else holds stays as it was.
    assert_eq!(
        go("let s = t; t[1] = 5; t[0] = -1; print(s, t);"),
        "[2, 9223372036854775808] [-1, 5]\n"
    );
    // A number that `/` computed never becomes a float, also after such a write
    // (decision 133), and an untyped bit operation still explains itself.
    let e = error(&format!(
        "{U}fn main() {{
             let mut t = u([2, 9223372036854775807]) / 1 + 1;
             t[1] = 5; t[0] = -1; print(t); print(t * 1.5);
         }}"
    ));
    assert!(e.contains("an integer computed with `/`"), "{e}");
    let e = error(&format!(
        "{U}fn main() {{
             let mut t = (u([2, 9223372036854775807]) | 0) + 1;
             t[1] = 500; t[0] = -1; print(u8(t));
         }}"
    ));
    assert!(
        e.contains("an untyped bit operation works on 64 bits"),
        "{e}"
    );
}

/// The words of the errors, and what typed code keeps.
#[test]
fn what_no_type_holds_is_an_error() {
    let of = |x: &str| {
        let e = error(&format!("{U}fn main() {{ print({x}); }}"));
        let line = e.lines().next().unwrap_or("");
        line.trim_start_matches("runtime error: ").to_owned()
    };
    assert_eq!(
        of("-u(9223372036854775809)"),
        "`-` overflows `i64`: -9223372036854775809 is outside -9223372036854775808 to 9223372036854775807"
    );
    assert_eq!(
        of("sum(u([9223372036854775807, 9223372036854775807, 2]))"),
        "`sum` overflows `u64`: 18446744073709551616 is outside 0 to 18446744073709551615"
    );
    // It said that -4 is outside of `i64`.
    assert_eq!(
        of("u([9223372036854775807, -5]) + 1"),
        "`+` gives -4 and 9223372036854775808, and no integer type holds both"
    );
    assert_eq!(
        of("-u([-9223372036854775808, 1])"),
        "`-` gives -1 and 9223372036854775808, and no integer type holds both"
    );
    assert_eq!(
        of("-u(9223372036854775808_u64)"),
        "`-` overflows `u64`: -9223372036854775808 is outside 0 to 18446744073709551615"
    );
    assert_eq!(
        of("sum(u([9223372036854775807_i64, 1]))"),
        "`sum` overflows `i64`: 9223372036854775808 is outside -9223372036854775808 to 9223372036854775807"
    );
    assert_eq!(
        main("print(!5_u64, !5_i64, (9223372036854775808_u64 >> 60) - 8);"),
        "18446744073709551610 -6 0\n"
    );
}

/// An untyped number that settles an element type has that type from then on. One above
/// `i64` made the type a `u64`, but stayed untyped itself.
#[test]
fn a_number_that_settles_an_element_type_has_it() {
    let of = |v: &str, body: &str| {
        let src = format!(
            "{U}fn f(x: tensor[E; N], y: tensor[E; N]) -> tensor[E; N] where E: int {{ {body} }}
             fn main() {{ let t = u([1, {v}]) + 1; print(f(t, t)); }}"
        );
        outcome(&src, &Options::default()).map(|(out, _)| out)
    };
    // `u` hides the type from the checker, and the run still knows it.
    for (v, ty) in [("5", "i64"), ("9223372036854775807", "u64")] {
        for p in ["x", "y"] {
            let e = of(v, &format!("print(u({p}) * 0.5); x")).unwrap_err();
            let want = format!("these are `tensor[{ty}; 2]` and `{{float}}`");
            assert!(e.contains(&want), "{e}");
        }
    }
    // So its operators are those of the type, whatever the numbers in a part of it are.
    assert_eq!(
        of("9223372036854775807", "print(!x[0..1], !u(x)[0..1]); !x").unwrap(),
        "[18446744073709551613] [18446744073709551613]\n[18446744073709551613, 9223372036854775807]\n"
    );
    let e = of("9223372036854775807", "-x").unwrap_err();
    assert!(e.contains("`-` overflows `u64`: -2 is outside"), "{e}");
    assert_eq!(of("5", "!x").unwrap(), "[-3, -7]\n");
}

/// Only the result of `@` has to fit. Its sums may leave even an `i128` on the way.
#[test]
fn a_matrix_product_is_exact() {
    let ends = "let lo = -9223372036854775807_i64 - 1; let hi = 9223372036854775807_i64;";
    // 2^127 after two terms, and 0 at the end.
    let left = "[lo, lo, hi, hi, 1_i64, 1_i64]";
    let right = "[lo, lo, lo, lo, lo, lo]";
    assert_eq!(main(&format!("{ends} print({left} @ {right});")), "0\n");
    // The same without types, and down first: the other half of the terms comes first.
    let (lo, hi) = ("-9223372036854775808", "9223372036854775807");
    for (left, right) in [
        (
            format!("{lo}, {lo}, {hi}, {hi}, 1, 1"),
            format!("{lo}, {lo}, {lo}, {lo}, {lo}, {lo}"),
        ),
        (
            format!("{hi}, {hi}, {hi}, {lo}, {lo}, {lo}, 3"),
            format!("{lo}, {lo}, {lo}, {lo}, {lo}, {lo}, {lo}"),
        ),
    ] {
        assert_eq!(
            run(&format!(
                "{U}fn main() {{ print(u([{left}]) @ u([{right}])); }}"
            )),
            "0\n"
        );
    }
    // Two rows, of which one never leaves `i128`.
    assert_eq!(
        main(&format!(
            "{ends} print([{left}, [1_i64, 0, 0, 0, 0, 0]] @ {right});"
        )),
        "[0, -9223372036854775808]\n"
    );
    let e = error(&format!(
        "fn main() {{ {ends} print([lo, lo, 1_i64] @ [lo, lo, 1_i64]); }}"
    ));
    assert!(
        e.contains("`@` overflows `i64`: 170141183460469231731687303715884105729 is outside"),
        "{e}"
    );
    let big = "(u([1, 9223372036854775807]) + 9223372036854775800)";
    let e = error(&format!("{U}fn main() {{ print({big} @ {big}); }}"));
    assert!(
        e.contains("`@` overflows `u64`: 425352958651173078868049657446971474050 is outside 0 to"),
        "{e}"
    );
    let e = error(&format!(
        "{U}fn main() {{ print(-u([{lo}, {lo}, {lo}]) @ u([{lo}, {lo}, {lo}])); }}"
    ));
    assert!(
        e.contains("`@` overflows `i64`: -255211775190703847597530955573826158592 is outside"),
        "{e}"
    );
}

/// Every order of `0..n`.
fn orders(n: usize) -> Vec<Vec<usize>> {
    if n == 0 {
        return vec![vec![]];
    }
    let mut out = Vec::new();
    for order in orders(n - 1) {
        for at in 0..n {
            let mut order = order.clone();
            order.insert(at, n - 1);
            out.push(order);
        }
    }
    out
}

/// The order of the products doesn't matter: the sum is exact, and so is the number in an
/// error. The review's sum gave 0 in one order and an overflow in another.
#[test]
fn a_matrix_product_is_one_number_in_every_order() {
    const LOW: &str = "-9223372036854775808";
    const HIGH: &str = "9223372036854775807";
    let sum = |terms: &[(&str, &str)], order: &[usize], ty: &str| {
        let side = |second: bool| {
            let pick = |&i: &usize| if second { terms[i].1 } else { terms[i].0 };
            order.iter().map(pick).collect::<Vec<_>>().join(", ")
        };
        let (a, b, n) = (side(false), side(true), order.len());
        match ty {
            "" => format!("{U}fn main() {{ print(u([{a}]) @ u([{b}])); }}"),
            ty => format!(
                "fn main() {{ let a: tensor[{ty}; {n}] = [{a}]; let b: tensor[{ty}; {n}] = [{b}]; \
                 print(a @ b); }}"
            ),
        }
    };
    for ty in ["i64", ""] {
        let zero = [(LOW, HIGH), (LOW, LOW), (LOW, HIGH), (LOW, LOW), (LOW, "2")];
        let far = [
            (LOW, LOW),
            (LOW, LOW),
            (HIGH, LOW),
            (HIGH, HIGH),
            (LOW, LOW),
        ];
        for order in orders(5) {
            assert_eq!(run(&sum(&zero, &order, ty)), "0\n", "{ty} {order:?}");
            // 3 * 2^126 - (2^63 - 1) * 2^63 + (2^63 - 1)^2, which no `i128` holds.
            let e = error(&sum(&far, &order, ty));
            let exact = "255211775190703847588307583536971382785 is outside";
            assert!(e.contains(exact), "{ty} {order:?}: {e}");
        }
    }
    // Of several results, the first one that doesn't fit is named, however far it is.
    let ends = "let lo = -9223372036854775807_i64 - 1; let b = [lo, lo, lo];";
    let (near, far) = ("[-1_i64, 0, 0]", "[lo, lo, lo]");
    for (rows, named) in [
        (
            format!("[[1_i64, 0, 0], {near}, {far}]"),
            "`i64`: 9223372036854775808 is",
        ),
        (
            format!("[[1_i64, 0, 0], {far}, {near}]"),
            "`i64`: 255211775190703847597530955573826158592 is",
        ),
    ] {
        let e = error(&format!("fn main() {{ {ends} print({rows} @ b); }}"));
        assert!(e.contains(named), "{rows}: {e}");
    }
}
