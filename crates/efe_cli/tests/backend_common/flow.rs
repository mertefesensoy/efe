//! Programs for `match`, `for` and the block counter, made from tables, with what they have to
//! print. As in `whole.rs`, Rust computes that by itself, and the interpreter runs them too. Where
//! it can't, because no program that was checked gives such IR, the test says so.

use std::fmt::Write;

use super::whole::{Cases, Stop, TYPES, Type, off};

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

// ----- `for` -----

/// The four types with which `loops` runs in a debug build: small and large, with and without a sign.
pub const FOUR: [Type; 4] = [TYPES[1], TYPES[6], TYPES[7], TYPES[8]];

/// How many steps a loop of these programs takes at most.
pub const STEPS: usize = 3;

/// The error of a loop over `a..b` whose variable is an `item`, or none: `first` or `last`, the
/// number, and the text.
pub fn refused(item: Type, a: i128, b: i128) -> Option<(&'static str, i128, String)> {
    if a >= b {
        return None;
    }
    let (which, verb, v) = if !item.has(a) {
        ("first", "starts at", a)
    } else if !item.has(b - 1) {
        ("last", "goes to", b - 1)
    } else {
        return None;
    };
    let Type { name, low, high } = item;
    Some((
        which,
        v,
        format!(
            "this range {verb} {v}, which the loop's variable can't hold: it is of type `{name}`, \
             which holds {low} to {high}|"
        ),
    ))
}

/// Loops over ranges whose bounds have each two of `types`, or are constants without a type. **Every
/// range is one step to three steps long, empty, or starts at a number that has to be refused.** A
/// longer one ends by `return`. So a loop that runs past its end shows.
///
/// `item` is the type of the variables. A checked program gives them `i64` here, and for any other
/// type somebody has to change the IR.
pub fn loops(types: &[Type], item: Type) -> Cases {
    let mut out = Cases::new("loops");
    let mut all = String::new();
    let mut one = String::new();
    let mut case = 0;
    let body = "{ print(i); n = n + 1; if n == 3 { return; } }";
    let mut run = |out: &mut Cases, group: String, call: String, item: Type, a: i128, b: i128| {
        case += 1;
        match refused(item, a, b) {
            Some((which, v, why)) => {
                let _ = writeln!(one, "    if n == {case} {{ {call} }}");
                out.stops.push(Stop {
                    case,
                    group: format!("{group} {which}"),
                    off: off(item, v),
                    why,
                });
            }
            None => {
                let _ = writeln!(all, "        {call}");
                let _ = writeln!(out.fits, "{a}..{b}");
                for i in (a..b).take(STEPS) {
                    let _ = writeln!(out.fits, "{i}");
                }
            }
        }
    };
    // The limits of the variable's type and of the bounds' own are what matters.
    let near = |t: Type| {
        let mut some = vec![-1, 0, 1];
        for of in [item, t] {
            some.extend([of.low - 1, of.low, of.high - 2, of.high, of.high + 1]);
        }
        t.of(&some)
    };
    let ends = |t: Type, a: i128| t.of(&[a - 1, a, a + 1, a + 3, 0, t.high]);

    for &from in types {
        for &to in types {
            let name = format!("{}_{}", from.name, to.name);
            let _ = writeln!(
                out.source,
                "fn over_{name}(a: {}, b: {}) {{\n    let r = a..b;\n    print(r);\n    let mut n = 0_i64;\n    for i in r {body}\n}}\n",
                from.name, to.name
            );
            for a in near(from) {
                for b in ends(to, a) {
                    run(
                        &mut out,
                        name.clone(),
                        format!("over_{name}({a}, {b});"),
                        item,
                        a,
                        b,
                    );
                }
            }
        }
    }

    // Constants without a type: both bounds, or one beside a bound of each type, whose type has to
    // hold the constant. Each has a function of its own.
    let any = Type {
        name: "",
        low: TYPES[6].low,
        high: TYPES[8].high,
    };
    let mut constants = Vec::new();
    for a in near(any) {
        for b in any.of(&[a, a + 1, a + 3, any.high]) {
            constants.push((
                String::new(),
                a,
                b,
                a.to_string(),
                b.to_string(),
                String::new(),
            ));
        }
    }
    for &t in types {
        for c in t.of(&[
            item.low - 1,
            item.low,
            0,
            item.high,
            item.high + 1,
            t.high - 1,
        ]) {
            for other in t.of(&[c, c + 1, c + 2]) {
                let of = format!("x: {}", t.name);
                constants.push((of, c, other, c.to_string(), "x".into(), other.to_string()));
            }
            for other in t.of(&[c, c - 1, c - 2]) {
                let of = format!("x: {}", t.name);
                constants.push((of, other, c, "x".into(), c.to_string(), other.to_string()));
            }
        }
    }
    for (k, (of, a, b, from, to, x)) in constants.into_iter().enumerate() {
        let _ = writeln!(
            out.source,
            "fn constant_{k}({of}) {{ let r = {from}..{to}; print(r); let mut n = 0_i64; for i in r {body} }}"
        );
        run(
            &mut out,
            format!("constant {of}"),
            format!("constant_{k}({x});"),
            item,
            a,
            b,
        );
    }

    // The range stands in the loop, so its bounds and the variable have one type.
    if item == TYPES[6] {
        for &t in types {
            let name = t.name;
            let _ = writeln!(
                out.source,
                "fn own_{name}(a: {name}, b: {name}) {{ print(a..b); let mut n = 0_i64; for i in a..b {body} }}\n\
                 fn end_{name}(b: {name}) {{ print(0..b); let mut n = 0_i64; for i in ..b {body} }}\n\
                 fn high_{name}(a: {name}) {{ print(a..{high}); let mut n = 0_i64; for i in a..{high} {body} }}",
                high = t.high
            );
            for a in near(t) {
                for b in ends(t, a) {
                    run(
                        &mut out,
                        name.into(),
                        format!("own_{name}({a}, {b});"),
                        t,
                        a,
                        b,
                    );
                }
                run(&mut out, name.into(), format!("end_{name}({a});"), t, 0, a);
                run(
                    &mut out,
                    name.into(),
                    format!("high_{name}({a});"),
                    t,
                    a,
                    t.high,
                );
            }
        }
    }
    let _ = write!(
        out.source,
        "\npub fn run(n: i64) {{\n    if n == 0 {{\n{all}    }}\n{one}}}\n"
    );
    out
}
