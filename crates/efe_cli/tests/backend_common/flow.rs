//! Programs for `match`, `for` and the block counter, made from tables, with what they have to
//! print. As in `whole.rs`, Rust computes that by itself, and the interpreter runs them too.

use std::fmt::Write;

use super::whole::{Cases, Type};

// ----- `match` -----

/// A pattern of a whole number: the text, and which numbers it takes.
struct Pattern {
    text: String,
    from: i128,
    /// The first number that it doesn't take.
    to: i128,
}

fn one(n: i128) -> Pattern {
    Pattern {
        text: n.to_string(),
        from: n,
        to: n + 1,
    }
}

/// `from..to`. A bound left out is the limit of the type.
fn range(t: Type, from: Option<i128>, to: Option<i128>) -> Pattern {
    let text = |n: Option<i128>| n.map_or(String::new(), |n| n.to_string());
    Pattern {
        text: format!("{}..{}", text(from), text(to)),
        from: from.unwrap_or(t.low),
        to: to.unwrap_or(t.high + 1),
    }
}

/// Two functions for each type, on numbers at both limits and beside every bound of a pattern.
/// The first one's patterns cover the type without a `_`. **Some patterns overlap,** so that it
/// shows if they aren't tried in the order of the text.
pub fn matches(types: &[Type]) -> Cases {
    let mut out = Cases::new("matches");
    let mut all = String::new();
    for &t in types {
        // Three numbers that cut the type into quarters. For `u64` the middle one is 2^63 - 1,
        // so a comparison with a sign gives other arms.
        let [a, b, c] = [1, 2, 3].map(|k| t.low + (t.high - t.low) / 4 * k);
        let whole = [
            vec![one(t.low)],
            vec![one(a + 1), range(t, None, Some(a))],
            vec![range(t, Some(a), Some(b))],
            vec![range(t, Some(c - 1), None)],
            vec![one(b), range(t, Some(b + 1), Some(c))],
        ];
        let some = [
            vec![one(t.high)],
            vec![range(t, Some(b), Some(b + 2))],
            vec![one(t.low), one(t.high - 1), one(b - 1)],
        ];
        let mut numbers = t.edges();
        for n in [a, b, c] {
            numbers.extend(n - 2..=n + 2);
        }
        let numbers = t.of(&numbers);
        for (name, arms, rest) in [("whole", &whole[..], ""), ("some", &some[..], "_ => 9")] {
            let _ = write!(
                out.source,
                "fn {name}_{0}(x: {0}) -> i64 {{ match x {{ ",
                t.name
            );
            for (k, arm) in arms.iter().enumerate() {
                let texts: Vec<&str> = arm.iter().map(|p| &*p.text).collect();
                let _ = write!(out.source, "{} => {}, ", texts.join(" | "), k + 1);
            }
            let _ = writeln!(out.source, "{rest} }} }}");
            for &x in &numbers {
                let takes = |p: &Pattern| p.from <= x && x < p.to;
                let arm = arms.iter().position(|arm| arm.iter().any(takes));
                let _ = writeln!(
                    all,
                    "        print({x}_{}, {name}_{}({x}));",
                    t.name, t.name
                );
                let _ = writeln!(out.fits, "{x} {}", arm.map_or(9, |k| k + 1));
            }
        }
    }
    // What an arm gives, or what it does, in every shape that has code of its own.
    out.source += "
fn text(b: bool) -> str { match b { true => \"yes\", false => \"no\" } }
fn other(b: bool) -> bool { match b { false => true, _ => false } }
fn both(b: bool) -> i64 { match b { true | false => 1 } }
fn leaves(x: u8) -> i64 { match x { 1 => { return 5; } 2 => 6, _ => { return 7; } } }
fn never(x: u8) -> i64 { match x { 1 => { return 5; } _ => { return 7; } } }
fn does(x: i64) {
    match x { 1 => { print(\"one\"); } 2 => { } _ => { return; } }
    print(\"after\", x);
}
fn inside(x: i64, b: bool) -> i64 {
    let mut n = 0_i64;
    while n < 5 {
        n = n + match b { true => match x { 0..3 => 1, _ => 2 }, false => { return n - x; } };
    }
    n
}
fn any(x: str) -> str { match x { _ => x } }
";
    all += "        print(text(true), text(false), other(true), other(false), both(true), both(false));
        print(leaves(1), leaves(2), leaves(3), never(1), never(2));
        does(1); does(2); does(3);
        print(inside(0, true), inside(3, true), inside(4, false), any(\"any\"));
";
    out.fits += "yes no false true 1 1\n5 6 7 5 7\none\nafter 1\nafter 2\n5 6 -4 any\n";
    let _ = write!(
        out.source,
        "\npub fn run(n: i64) {{\n    if n == 0 {{\n{all}    }}\n}}\n"
    );
    out
}
