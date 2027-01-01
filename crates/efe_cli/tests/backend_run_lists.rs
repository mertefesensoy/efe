//! The lists of the runtime (`runtime/lists.efe`, `types.efe`, `bounds.efe`), natively.
//!
//! No program can use them yet. So `print(text)` runs its text as a script (`backend_files/lists/machine.efe`), and the
//! interpreter runs a program that does the same with real lists. Both print the same lines. At the end of a script the
//! native program also says how many objects are left, and that has to be 0.
#![cfg(windows)]

mod backend_common;

use std::fmt::Write;
use std::path::Path;
use std::process::Command;
use std::sync::OnceLock;
use std::time::Instant;

use backend_common::containers::{compile_with, runtime};
use backend_common::native::{Cases, WHICH, agrees_as, build, folder, output, show};
use backend_common::{Program, program, well_formed};

/// For each program its assembly text, with the runtime that runs scripts.
fn compiled(programs: &[Program]) -> Vec<String> {
    static RUNTIME: OnceLock<String> = OnceLock::new();
    compile_with(
        RUNTIME.get_or_init(|| runtime(true, &|_, text| text)),
        programs,
    )
}

fn literal(text: &str) -> String {
    format!("\"{}\"", efe_lexer::escape(text))
}

/// A program that runs these scripts.
fn scripted(scripts: &[&str]) -> Program {
    let mut source = String::from("fn main() {\n");
    for script in scripts {
        writeln!(source, "    print({});", literal(script)).unwrap();
    }
    program(&format!("{source}}}\n"))
}

/// What the program with this text prints.
fn printed(test: &str, got: &str) -> String {
    let exe = build(&folder(test), got, &str::to_owned);
    let ran = output(&mut Command::new(exe));
    assert_eq!(ran.status.code(), Some(0), "{}", show(&ran));
    assert!(ran.stderr.is_empty(), "{}", show(&ran));
    String::from_utf8(ran.stdout).expect("UTF-8")
}

fn scripts(test: &str, scripts: &[&str]) -> String {
    printed(test, &compiled(&[scripted(scripts)])[0])
}

// ----- Random scripts -----

struct Random(u64);

impl Random {
    fn below(&mut self, n: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0.wrapping_mul(0x2545_F491_4F6C_DD1D) >> 33) as usize % n
    }
}

/// What the innermost lists hold.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Item {
    Text,
    /// A number whose type has this name and this code.
    Number(&'static str, u64),
    Range,
}

const ITEMS: [Item; 16] = [
    Item::Text,
    Item::Number("bool", 1),
    Item::Number("i4", 2),
    Item::Number("i8", 3),
    Item::Number("i16", 4),
    Item::Number("i32", 5),
    Item::Number("i64", 6),
    Item::Number("u8", 7),
    Item::Number("u16", 8),
    Item::Number("u32", 9),
    Item::Number("u64", 10),
    Item::Number("f32", 13),
    Item::Number("f64", 14),
    // No program of this increment has a list of numbers without a type. They print like an `i64`.
    Item::Number("i64", 17),
    Item::Number("()", 20),
    Item::Range,
];

/// Ranges, as a script has them and as Efe has them.
const RANGES: [(&str, &str); 7] = [
    ("r17 0 17 3 ", "(0..3)"),
    ("r17 1 0 0 ", "(1..)"),
    ("r0 0 17 18446744073709551612 ", "(..-4)"),
    ("r0 0 0 0 ", "(..)"),
    (
        "r10 9 10 18446744073709551615 ",
        "(9_u64..18446744073709551615_u64)",
    ),
    ("r3 18446744073709551488 3 127 ", "(i8(-128)..i8(127))"),
    ("r7 200 7 255 ", "(200_u8..255_u8)"),
];

const FLOATS: [f64; 7] = [0.0, -0.0, 1.5, -2.25, 1024.0, 0.007_812_5, f64::NAN];

const TEXTS: [&str; 7] = [
    "",
    "a",
    "constant",
    "zwölf",
    "🦀 \"crab\"\\",
    "two\nlines",
    "a text that is longer than one block of the smallest size",
];

impl Item {
    fn name(self) -> &'static str {
        match self {
            Item::Text => "str",
            Item::Number(name, _) => name,
            Item::Range => "range",
        }
    }

    /// An item whose type nobody can write, and that `==` doesn't compare.
    fn unnamed(self) -> Option<&'static str> {
        match self.name() {
            "()" => Some("nothing()"),
            "range" => Some("0..1"),
            _ => None,
        }
    }

    /// An item as the script has it, and as Efe has it.
    fn any(self, random: &mut Random) -> (String, String) {
        if self == Item::Range {
            let (script, shown) = RANGES[random.below(RANGES.len())];
            return (script.to_owned(), shown.to_owned());
        }
        let Item::Number(name, code) = self else {
            let text = TEXTS[random.below(TEXTS.len())];
            let script = if text == "constant" {
                "k".to_owned()
            } else {
                format!("t{}:{text}", text.len())
            };
            return (script, literal(text));
        };
        let bits = match name {
            "bool" => 1,
            "i4" => 4,
            "i8" | "u8" => 8,
            "i16" | "u16" => 16,
            "i32" | "u32" => 32,
            _ => 64,
        };
        if name == "f32" || name == "f64" {
            return Item::float(name, FLOATS[random.below(FLOATS.len())]);
        }
        let (payload, shown) = match name {
            "()" => (0, "nothing()".to_owned()),
            "bool" => {
                let v = random.below(2) as u64;
                (v, (v == 1).to_string())
            }
            _ if name.starts_with('u') => {
                let most = u64::MAX >> (64 - bits);
                let v = [0, 1, most / 2, most / 2 + 1, most][random.below(5)];
                (v, format!("{v}_{name}"))
            }
            _ => {
                let most = i64::MAX >> (64 - bits);
                let v = [0, 1, -1, most, -most, -most - 1][random.below(6)];
                let shown = match v {
                    i64::MIN => "(-9223372036854775807 - 1)".to_owned(),
                    _ => format!("{name}({v})"),
                };
                (v as u64, shown)
            }
        };
        (format!("n{code} {payload} "), shown)
    }

    /// The `f32` or `f64` that is `v`.
    fn float(name: &str, v: f64) -> (String, String) {
        let (code, payload) = match name {
            "f32" if v.is_nan() => (13, 0x7fc0_0000),
            "f32" => (13, u64::from((v as f32).to_bits())),
            _ if v.is_nan() => (14, 0x7ff8 << 48),
            _ => (14, v.to_bits()),
        };
        let shown = if v.is_finite() {
            format!("{name}({v:?})")
        } else {
            format!("parse_{name}(\"{v}\")")
        };
        (format!("n{code} {payload} "), shown)
    }

    /// The command that makes an empty list.
    fn empty(self, r: usize, random: &mut Random) -> String {
        let node = match self {
            Item::Text => 22,
            Item::Number(_, code) => code,
            Item::Range => 23,
        };
        match random.below(3) {
            0 => format!("h{r} "),
            1 => format!("e{r} 21 "),
            _ => format!("e{r} {node} "),
        }
    }
}

/// Random changes of some lists, as a script and as the body of a function.
///
/// With `deep` levels around the innermost lists, the lists of each level hold those of the next one.
fn random_script(seed: u64, item: Item, deep: usize, steps: usize) -> (String, String) {
    let random = &mut Random(seed * 2 + 1);
    let each = if deep == 2 { 2 } else { 3 };
    let all = (deep + 1) * each;
    let mut script = String::new();
    let mut efe = String::new();
    let mut lens = vec![0; all];
    for r in 0..all {
        let level = r / each;
        let inside = deep - level;
        // Nobody can write the type of a list of `()` or of ranges, so it comes out of a generic function.
        let start = if let Some(one) = item.unnamed() {
            format!(
                " = {}{one}{}",
                "empty(".repeat(inside + 1),
                ")".repeat(inside + 1)
            )
        } else {
            format!(
                ": {}{}{} = []",
                "list[".repeat(inside + 1),
                item.name(),
                "]".repeat(inside + 1)
            )
        };
        writeln!(efe, "    let mut r{r}{start};").unwrap();
        script += &if inside == 0 {
            item.empty(r, random)
        } else {
            [format!("h{r} "), format!("e{r} 21 ")][random.below(2)].clone()
        };
    }
    for _ in 0..steps {
        let r = random.below(all);
        let level = r / each;
        let most = if level == 0 { 40 } else { 7 };
        let other = level * each + random.below(each);
        let n = lens[r];
        let code = [6, 10, 7, 17][random.below(4)];
        let any = |random: &mut Random| {
            if level == deep {
                return item.any(random);
            }
            let inner = (level + 1) * each + random.below(each);
            (format!("g{inner} "), format!("r{inner}"))
        };
        let op = random.below(14);
        match op {
            0..=3 if n < most => {
                let (x, y) = any(random);
                write!(script, "p{r} {x}").unwrap();
                writeln!(efe, "    r{r} = push(r{r}, {y});").unwrap();
                lens[r] += 1;
            }
            4 if n > 0 => {
                write!(script, "o{r} ").unwrap();
                writeln!(efe, "    r{r} = pop(r{r});").unwrap();
                lens[r] -= 1;
            }
            5 if n < most => {
                let (x, y) = any(random);
                let i = random.below(n + 1);
                write!(script, "i{r} {code} {i} {x}").unwrap();
                writeln!(efe, "    r{r} = insert(r{r}, {i}, {y});").unwrap();
                lens[r] += 1;
            }
            6 if n > 0 => {
                let i = random.below(n);
                write!(script, "d{r} {code} {i} ").unwrap();
                writeln!(efe, "    r{r} = remove(r{r}, {i});").unwrap();
                lens[r] -= 1;
            }
            7 if n > 0 => {
                let (x, y) = any(random);
                let i = random.below(n);
                match random.below(3) {
                    2 => write!(script, "s{r} {code} {i} {x}").unwrap(),
                    shared => write!(script, "v{r} {shared} {code} {i} {x}").unwrap(),
                }
                writeln!(efe, "    r{r}[{i}] = {y};").unwrap();
            }
            8 if n + lens[other] <= most => {
                write!(script, "c{r} {other} ").unwrap();
                writeln!(efe, "    r{r} = concat(r{r}, r{other});").unwrap();
                lens[r] += lens[other];
            }
            9 => {
                let a = random.below(n + 1);
                let b = a + random.below(n + 1 - a);
                let (script_part, efe_part, len) = match random.below(3) {
                    0 => (
                        format!("{code} {a} {code} {b} "),
                        format!("{a}..{b}"),
                        b - a,
                    ),
                    1 => (format!("0 0 {code} {b} "), format!("..{b}"), b),
                    _ => (format!("{code} {a} 0 0 "), format!("{a}.."), n - a),
                };
                write!(script, "l{other} {r} {script_part}").unwrap();
                writeln!(efe, "    r{other} = r{r}[{efe_part}];").unwrap();
                lens[other] = len;
            }
            10 if other != r => {
                write!(script, "={other} {r} ").unwrap();
                writeln!(efe, "    r{other} = r{r};").unwrap();
                lens[other] = n;
            }
            11 if n > 0 => {
                let i = random.below(n);
                write!(script, "x{r} {code} {i} z{r} ").unwrap();
                writeln!(efe, "    print(r{r}[{i}]);\n    print(last(r{r}));").unwrap();
            }
            12 if item.unnamed().is_none() => {
                write!(script, "E{r} {other} ").unwrap();
                writeln!(efe, "    print(r{r} == r{other});").unwrap();
            }
            _ => {}
        }
        write!(script, "a{r} ").unwrap();
        writeln!(efe, "    print(len(r{r}), r{r});").unwrap();
    }
    for r in 0..all {
        write!(script, "a{r} ").unwrap();
        writeln!(efe, "    print(len(r{r}), r{r});").unwrap();
    }
    script += "q";
    efe += "    print(0);\n";
    (script, efe)
}

/// Random changes of lists of every item type, of lists in lists, and of lists in those.
#[test]
#[cfg_attr(debug_assertions, ignore = "slow in debug, CI runs it in release")]
fn random_lists() {
    let mut cases = Vec::new();
    for round in 0..8 {
        for (k, item) in ITEMS.into_iter().enumerate() {
            let seed = round * 1000 + k as u64 * 10 + 1;
            cases.push(random_script(seed, item, 0, 60));
            if k % 5 == round as usize % 5 {
                cases.push(random_script(seed + 1, item, 1, 60));
                cases.push(random_script(seed + 2, item, 2, 50));
            }
        }
    }
    // All programs are compiled at once, which reads the runtime once.
    let mut natives = Vec::new();
    let mut wants = Vec::new();
    for part in cases.chunks(24) {
        let mut native = String::from("fn main() {\n");
        let mut efe = String::from("fn nothing() { }\nfn empty[type T](x: T) -> list[T] { [] }\n");
        for (k, (script, body)) in part.iter().enumerate() {
            writeln!(native, "    print({});", literal(script)).unwrap();
            writeln!(efe, "fn case{k}() {{\n{body}    print(\"\");\n}}").unwrap();
        }
        efe += "fn main() {\n";
        for k in 0..part.len() {
            writeln!(efe, "    case{k}();").unwrap();
        }
        natives.push(program(&format!("{native}}}\n")));
        wants.push(program(&format!("{efe}}}\n")));
    }
    for (n, (got, want)) in compiled(&natives).iter().zip(&wants).enumerate() {
        agrees_as(&format!("random_lists{n}"), want, got);
    }
}

/// A list, and what is in it. `Leaf` has an item as a script has it, and as Efe has it.
#[derive(Clone)]
enum Tree {
    Leaf(String, String),
    List(Vec<Tree>),
}

impl Tree {
    /// A list with `deep` levels of lists in it.
    fn any(random: &mut Random, item: Item, deep: usize) -> Tree {
        let n = random.below(5);
        let one = |random: &mut Random| {
            if deep > 0 {
                return Tree::any(random, item, deep - 1);
            }
            let (script, efe) = item.any(random);
            Tree::Leaf(script, efe)
        };
        Tree::List((0..n).map(|_| one(random)).collect())
    }

    /// The same with another item somewhere, or without one.
    fn changed(&self, random: &mut Random, item: Item) -> Tree {
        let Tree::List(items) = self else {
            let (script, efe) = item.any(random);
            return Tree::Leaf(script, efe);
        };
        let mut items = items.clone();
        if !items.is_empty() {
            let k = random.below(items.len());
            if random.below(6) == 0 {
                items.remove(k);
            } else {
                items[k] = items[k].changed(random, item);
            }
        }
        Tree::List(items)
    }

    /// The commands that make the list `r`. Lists in it go through those behind it.
    fn script(&self, r: usize) -> String {
        match self {
            Tree::Leaf(script, _) => format!("p{} {script}", r - 1),
            Tree::List(items) => {
                let mut out = format!("h{r} ");
                for item in items {
                    out += &item.script(r + 1);
                    if let Tree::List(_) = item {
                        write!(out, "p{r} g{} ", r + 1).unwrap();
                    }
                }
                out
            }
        }
    }

    fn efe(&self) -> String {
        match self {
            Tree::Leaf(_, efe) => efe.clone(),
            Tree::List(items) => {
                let items: Vec<String> = items.iter().map(Tree::efe).collect();
                format!("[{}]", items.join(", "))
            }
        }
    }
}

/// `==` of two lists that are the same, or differ in one place, for every item type and with lists in lists. And each pair
/// of floats, since 0 is equal to -0, and a NaN to nothing.
#[test]
#[cfg_attr(debug_assertions, ignore = "slow in debug, CI runs it in release")]
fn comparing_of_lists() {
    let random = &mut Random(77);
    // The type, and the two lists.
    let mut cases = Vec::new();
    for item in ITEMS.into_iter().filter(|i| i.unnamed().is_none()) {
        for n in 0..36 {
            let deep = n % 3;
            let a = Tree::any(random, item, deep);
            let b = if n % 4 == 0 {
                a.clone()
            } else {
                a.changed(random, item)
            };
            let (begin, end) = ("list[".repeat(deep + 1), "]".repeat(deep + 1));
            cases.push((format!("{begin}{}{end}", item.name()), a, b));
        }
    }
    for name in ["f32", "f64"] {
        let all = [&FLOATS[..], &[f64::INFINITY, f64::NEG_INFINITY]].concat();
        for a in &all {
            for b in &all {
                let of = |v: f64| {
                    let (script, efe) = Item::float(name, v);
                    Tree::List(vec![Tree::Leaf(script, efe)])
                };
                cases.push((format!("list[{name}]"), of(*a), of(*b)));
            }
        }
    }
    let mut native = String::from("fn main() {\n");
    let mut efe = String::new();
    let mut calls = String::new();
    for (k, (ty, a, b)) in cases.iter().enumerate() {
        let script = format!("{}{}E0 4 E4 0 q", a.script(0), b.script(4));
        writeln!(native, "    print({});", literal(&script)).unwrap();
        let (a, b) = (a.efe(), b.efe());
        writeln!(
            efe,
            "fn case{k}() {{\n    let a: {ty} = {a};\n    let b: {ty} = {b};\n    print(a == b);\n    print(b == a);\n}}"
        )
        .unwrap();
        writeln!(calls, "    case{k}();\n    print(0);\n    print(\"\");").unwrap();
    }
    let got = compiled(&[program(&format!("{native}}}\n"))]).remove(0);
    let want = program(&format!("{efe}fn main() {{\n{calls}}}\n"));
    agrees_as("comparing_of_lists", &want, &got);
}

/// Lists of numbers without a type, whole ones and floats. No typed program has one. So no interpreter says what is right
/// here, but a second version of the lists in Rust does. Each item shows as the number that it is, and a list that once got
/// a float has the type of floats without a type (19), also when whole numbers came first.
#[test]
#[cfg_attr(debug_assertions, ignore = "slow in debug, CI runs it in release")]
fn numbers_without_a_type() {
    // Its code and payload, and its text. Marks of `/` (32) and of bit operations (64) change nothing here.
    let items = [
        (17, 5, "5"),
        (17, u64::MAX, "-1"),
        (18, 1 << 63, "9223372036854775808"),
        (17 + 32, 3, "3"),
        (18 + 64, u64::MAX, "18446744073709551615"),
        (19, 1.5_f64.to_bits(), "1.5"),
        (19, (-0.0_f64).to_bits(), "-0.0"),
        (19, 1e300_f64.to_bits(), "1e300"),
        (19, f64::NAN.to_bits(), "NaN"),
    ];
    let random = &mut Random(99);
    let mut parts = Vec::new();
    let mut want = String::new();
    // Lists that got a float after whole numbers.
    let mut changed = 0;
    for _ in 0..100 {
        // For each of three lists its items and the code of its type.
        let mut lists = [(Vec::new(), 21), (Vec::new(), 21), (Vec::new(), 21)];
        let mut script = String::from("h0 e1 21 h2 ");
        for _ in 0..40 {
            let (r, other) = (random.below(3), random.below(3));
            let most = if random.below(3) == 0 { 9 } else { 5 };
            let (code, payload, text) = items[random.below(most)];
            let n = lists[r].0.len();
            let i = random.below(n + 1);
            let kind = if code == 19 { 19 } else { 17 };
            let op = random.below(8);
            let before = lists[r].1;
            match op {
                0..=2 => {
                    write!(script, "p{r} n{code} {payload} ").unwrap();
                    lists[r].0.push(text);
                }
                3 => {
                    write!(script, "i{r} 6 {i} n{code} {payload} ").unwrap();
                    lists[r].0.insert(i, text);
                }
                4 if i < n => {
                    write!(script, "s{r} 6 {i} n{code} {payload} ").unwrap();
                    lists[r].0[i] = text;
                }
                5 if i < n => {
                    write!(script, "d{r} 6 {i} ").unwrap();
                    lists[r].0.remove(i);
                }
                6 if other != r && n < 40 => {
                    write!(script, "c{r} {other} ").unwrap();
                    let (more, its) = lists[other].clone();
                    lists[r].0.extend(more);
                    lists[r].1 = if before == 21 { its } else { before };
                    if its == 19 {
                        lists[r].1 = 19;
                    }
                }
                7 if other != r => {
                    // A slice, or one more holder.
                    if random.below(2) == 0 {
                        write!(script, "l{other} {r} 6 {i} 0 0 ").unwrap();
                        lists[other] = (lists[r].0[i..].to_vec(), before);
                    } else {
                        write!(script, "={other} {r} ").unwrap();
                        lists[other] = lists[r].clone();
                    }
                }
                _ => {}
            }
            if op < 5 && (op < 4 || i < n) {
                lists[r].1 = if before == 19 { 19 } else { kind };
            }
            changed += usize::from(before == 17 && lists[r].1 == 19);
            let (shown, of) = &lists[r];
            write!(script, "a{r} T{r} ").unwrap();
            writeln!(want, "{} [{}]", shown.len(), shown.join(", ")).unwrap();
            let of = Type::Plain(*of).shown();
            writeln!(want, "{of}").unwrap();
        }
        // Each list is equal to itself, unless it has a NaN.
        for (r, (shown, _)) in lists.iter().enumerate() {
            write!(script, "E{r} {r} ").unwrap();
            writeln!(want, "{}", !shown.contains(&"NaN")).unwrap();
        }
        want += "0\n\n";
        parts.push(script + "q");
    }
    println!("{changed} times a list of whole numbers got a float");
    assert!(changed > 50);
    let parts: Vec<&str> = parts.iter().map(String::as_str).collect();
    let out = scripts("numbers_without_a_type", &parts);
    for (n, (got, want)) in out.lines().zip(want.lines()).enumerate() {
        assert_eq!(got, want, "line {n}");
    }
    assert_eq!(out.len(), want.len());
}

// ----- Deep lists, and types -----

/// Lists in each other are compared and printed without a call for each. 3,000,000 are too many for the stack, as in
/// `freeing_of_many`.
#[test]
#[cfg_attr(debug_assertions, ignore = "slow in debug, CI runs it in release")]
fn comparing_and_printing_of_deep_lists() {
    let five = "m0 6 1 n6 5 y0 3000000 m1 6 1 n6 5 y1 3000000 E0 1 a0 q";
    let six = "m0 6 1 n6 5 y0 3000000 m1 6 1 n6 6 y1 3000000 E0 1 q";
    // Each list is in the next one twice, so a walk has to come back to it.
    let twice = "h0 p0 n6 5 h1 p1 g0 p1 g0 h2 p2 g1 p2 g1 h3 p3 g2 p3 g2 a3 q";
    // Two types of which each says something that the other doesn't, in 200,000 lists. So all of these are new too.
    let types = "K2 6 K3 21 R0 8 1 2 2 3 R1 8 1 2 3 2 N0 200000 N1 200000 J0 1 q";
    let out = scripts(
        "comparing_and_printing_of_deep_lists",
        &[five, six, twice, types],
    );
    let deep = 3_000_001;
    let list = format!("{}5{}", "[".repeat(deep), "]".repeat(deep));
    let inner = "[[[5], [5]], [[5], [5]]]";
    let want = format!(
        "true\n1 {list}\n0\n\nfalse\n0\n\n2 [{inner}, {inner}]\n0\n\n\
         {}8:1:32:2 2:6:32:0 2:6:32:0  lacks\n0\n\n",
        "6:0:32:1 ".repeat(200_000)
    );
    // Such a line is too long to show.
    let at = out.bytes().zip(want.bytes()).position(|(a, b)| a != b);
    assert_eq!((at, out.len()), (None, want.len()));
}

/// A type: how a script names it, and its parts.
#[derive(Clone, PartialEq)]
enum Type {
    /// One of the constant nodes, by its number there.
    Plain(u64),
    List(Box<Type>),
    /// 8 for a struct and 9 for an enum, its number, and its arguments. An enum without any has a variant that says
    /// nothing of them.
    Record(u64, u64, Vec<Type>),
}

const UNKNOWN: Type = Type::Plain(21);

impl Type {
    fn any(random: &mut Random, deep: usize) -> Type {
        let n = if deep == 0 { 7 } else { 20 };
        match random.below(n) {
            k @ 0..=6 => Type::Plain([6, 13, 17, 19, 20, 21, 22][k]),
            7..=10 => Type::List(Box::new(Type::any(random, deep - 1))),
            k => {
                let parts = 1 + k % 2;
                let (kind, number) = (8 + (k as u64 / 2) % 2, 1 + k as u64 % 4);
                let none = kind == 9 && random.below(5) == 0;
                let parts = if none { 0 } else { parts };
                let parts = (0..parts).map(|_| Type::any(random, deep - 1));
                Type::Record(kind, number, parts.collect())
            }
        }
    }

    /// The same type, with some of its parts unknown or another number.
    fn varied(&self, random: &mut Random) -> Type {
        match (random.below(12), self) {
            (0..=2, _) => UNKNOWN,
            (3, Type::Plain(_)) => Type::Plain([6, 17, 19][random.below(3)]),
            (_, Type::Plain(k)) => Type::Plain(*k),
            // Another struct or enum with the same parts.
            (4, Type::Record(kind, number, parts)) => {
                Type::Record(*kind, 1 + number % 4, parts.clone())
            }
            (_, Type::List(item)) => Type::List(Box::new(item.varied(random))),
            (3, Type::Record(9, number, _)) => Type::Record(9, *number, Vec::new()),
            (_, Type::Record(kind, number, parts)) => {
                let parts = parts.iter().map(|p| p.varied(random)).collect();
                Type::Record(*kind, *number, parts)
            }
        }
    }

    /// The commands that make its node in the slot `r`, with its parts in those behind it.
    fn script(&self, r: usize) -> String {
        match self {
            Type::Plain(k) => format!("K{r} {k} "),
            Type::List(item) => format!("{}L{r} {} ", item.script(r + 1), r + 1),
            Type::Record(kind, number, parts) => {
                let mut out = String::new();
                let mut slots = String::new();
                for (i, part) in parts.iter().enumerate() {
                    out += &part.script(r + 1 + i);
                    write!(slots, "{} ", r + 1 + i).unwrap();
                }
                format!("{out}R{r} {kind} {number} {} {slots}", parts.len())
            }
        }
    }

    /// The flags of its node, as `Types::fresh` of the interpreter has them: 1 for a float, 2 for something that `==`
    /// can't compare, 4 for an unknown part, 16 for a number without a type, and 32 for one with a type.
    fn flags(&self) -> u64 {
        match self {
            Type::Plain(20) => 2,
            Type::Plain(21) => 4,
            Type::Plain(22) => 0,
            Type::Plain(17) => 16,
            Type::Plain(19) => 17,
            Type::Plain(k) => 32 + u64::from(*k > 10),
            Type::List(item) => item.flags(),
            Type::Record(_, _, parts) => parts.iter().fold(0, |all, p| all | p.flags()),
        }
    }

    fn shown(&self) -> String {
        let flags = self.flags();
        match self {
            Type::Plain(20) => format!("4:0:{flags}:0 "),
            Type::Plain(21) => format!("1:0:{flags}:0 "),
            Type::Plain(22) => format!("3:0:{flags}:0 "),
            Type::Plain(k) => format!("2:{k}:{flags}:0 "),
            Type::List(item) => format!("6:0:{flags}:1 {}", item.shown()),
            Type::Record(kind, number, parts) => {
                let all: String = parts.iter().map(Type::shown).collect();
                format!("{kind}:{number}:{flags}:{} {all}", parts.len())
            }
        }
    }

    /// The type that holds both, as `Types::join` of the interpreter has it.
    fn joined(&self, other: &Type) -> Option<Type> {
        Some(match (self, other) {
            (a, b) if a == b || *b == UNKNOWN => a.clone(),
            (a, b) if *a == UNKNOWN => b.clone(),
            (Type::Plain(17), Type::Plain(19)) | (Type::Plain(19), Type::Plain(17)) => {
                Type::Plain(19)
            }
            (Type::List(a), Type::List(b)) => Type::List(Box::new(a.joined(b)?)),
            (Type::Record(k, n, a), Type::Record(l, m, b)) if k == l && n == m => {
                match (a.len(), b.len()) {
                    (0, _) => other.clone(),
                    (_, 0) => self.clone(),
                    _ => {
                        let parts = a.iter().zip(b).map(|(a, b)| a.joined(b));
                        Type::Record(*k, *n, parts.collect::<Option<_>>()?)
                    }
                }
            }
            _ => return None,
        })
    }
}

/// The type of a list whose items say different things about themselves: with structs and enums of several parts too,
/// where the result may be a type that neither of them is.
#[test]
#[cfg_attr(debug_assertions, ignore = "slow in debug, CI runs it in release")]
fn joined_types() {
    let random = &mut Random(4711);
    let mut commands = Vec::new();
    let mut want = Vec::new();
    let mut new = 0;
    for _ in 0..3000 {
        let of = Type::any(random, 3);
        let (a, b) = (of.varied(random), of.varied(random));
        let joined = a.joined(&b);
        let holds = joined.as_ref() == Some(&a);
        new += usize::from(!holds && joined.is_some() && joined.as_ref() != Some(&b));
        commands.push(format!("{}{}J0 1 ", a.script(0), b.script(1)));
        want.push((
            joined.map_or("none".to_owned(), |t| t.shown()),
            if holds { " holds" } else { " lacks" },
            format!("{} and {}", a.shown(), b.shown()),
        ));
    }
    println!("{new} of 3,000 types are neither of the two");
    assert!(new > 50);
    let parts: Vec<String> = commands.chunks(100).map(|c| c.concat() + "q").collect();
    let parts: Vec<&str> = parts.iter().map(String::as_str).collect();
    let out = scripts("joined_types", &parts);
    let mut lines = out.lines();
    for (n, (shown, holds, what)) in want.iter().enumerate() {
        let line = lines.next().expect("a line");
        assert!(line.starts_with(shown.as_str()), "{n}: {what}: {line}");
        assert!(line.ends_with(holds), "{n}: {what}: {line}");
        if n % 100 == 99 {
            assert_eq!(lines.next(), Some("0"), "{n}");
            assert_eq!(lines.next(), Some(""), "{n}");
        }
    }
}

// ----- Errors -----

/// Each error, with the words of the interpreter. The places differ: here the call is that of the script.
#[test]
#[cfg_attr(debug_assertions, ignore = "slow in debug, CI runs it in release")]
fn errors_of_lists() {
    // The script, and the same in Efe. The list `xs` has the items 1 and 2, and `no` has none.
    let cases = [
        ("x0 6 2", "print(xs[i(2)])"),
        ("x0 6 18446744073709551615", "print(xs[i(-1)])"),
        (
            "x0 10 18446744073709551615",
            "print(xs[u(18446744073709551615)])",
        ),
        ("x0 7 200", "print(xs[b(200)])"),
        ("x1 6 0", "print(no[i(0)])"),
        ("z1", "print(last(no))"),
        ("o1", "print(pop(no))"),
        ("i0 6 3 n6 1", "print(insert(xs, i(3), 1))"),
        (
            "i0 6 18446744073709551615 n6 1",
            "print(insert(xs, i(-1), 1))",
        ),
        ("d0 6 2", "print(remove(xs, i(2)))"),
        ("d1 6 0", "print(remove(no, i(0)))"),
        ("s0 6 2 n6 1", "xs[i(2)] = 1;"),
        (
            "s0 10 9223372036854775808 n6 1",
            "xs[u(9223372036854775808)] = 1;",
        ),
        ("l2 0 6 1 6 3", "print(xs[i(1)..i(3)])"),
        ("l2 0 0 0 6 3", "print(xs[..i(3)])"),
        ("l2 0 6 3 0 0", "print(xs[i(3)..])"),
        ("l2 0 6 18446744073709551615 6 1", "print(xs[i(-1)..i(1)])"),
        ("l2 0 6 2 6 1", "print(xs[i(2)..i(1)])"),
        ("l2 0 6 5 6 4", "print(xs[i(5)..i(4)])"),
    ];
    let arms = |native: bool| -> String {
        let mut out = String::new();
        for (k, (script, efe)) in cases.iter().enumerate() {
            let line = if native {
                format!("print(\"m0 6 2 n6 1 n6 2 h1 {script} \");")
            } else {
                format!("{};", efe.trim_end_matches(';'))
            };
            writeln!(out, "        {k} => {{ {line} }}").unwrap();
        }
        out
    };
    let of = |which: &str, native: bool| {
        let more = if native {
            ""
        } else {
            "fn i(n: i64) -> i64 { n }\nfn u(n: u64) -> u64 { n }\nfn b(n: u8) -> u8 { n }\n"
        };
        let lists = if native {
            ""
        } else {
            "    let mut xs: list[i64] = [1, 2];\n    let no: list[i64] = [];\n"
        };
        program(&format!(
            "{which}{more}fn main() {{\n{lists}    match which() {{\n{}        _ => {{}}\n    }}\n}}\n",
            arms(native)
        ))
    };
    let source = |which: &str| of(which, false);
    let got = compiled(&[of(WHICH, true)]).remove(0);
    let cases_of = Cases::of("errors_of_lists", &got, &source);
    for (k, case) in cases.iter().enumerate() {
        let ran = output(&mut cases_of.native(k));
        let want = output(&mut cases_of.interpreter(k));
        let said = [&ran, &want].map(|o| {
            assert_eq!(o.status.code(), Some(3), "{case:?}: {}", show(o));
            let text = String::from_utf8_lossy(&o.stderr).into_owned();
            let help = text.lines().find_map(|l| l.split_once("= help: "));
            let help = help.map(|h| h.1.to_owned());
            (text.lines().next().map(str::to_owned), help)
        });
        assert_eq!(said[0], said[1], "{case:?}");
    }
}

// ----- Blocks -----

/// For each step size and each size of a block: a list that fills it to the last byte, with a neighbour right behind
/// it, and then one item more.
#[test]
#[cfg_attr(debug_assertions, ignore = "slow in debug, CI runs it in release")]
fn full_blocks() {
    // Each in a program of its own, because a block that is used again may stand anywhere.
    let tags = [(1, 7), (2, 4), (4, 9), (8, 10), (16, 17)];
    let programs = tags.map(|(_, tag)| scripted(&[&format!("b{tag} q")]));
    for ((step, _), got) in tags.iter().zip(compiled(&programs)) {
        let out = printed(&format!("full_blocks{step}"), &got);
        let (neighbours, rest) = out.split_once('\n').expect("a line");
        let neighbours: u64 = neighbours.parse().expect("a number");
        println!("items of {step} bytes: {neighbours} of 74 sizes had a neighbour right behind");
        assert!((70..=74).contains(&neighbours), "{out}");
        assert_eq!(rest, "0\n\n", "{out}");
    }
    // A list that grows goes to blocks of 64 bytes, 128, and so on. The last one holds 1,000,000 items, and has 2^23. The
    // second list starts as a constant, so its first block is a copy with room for one item.
    let out = scripts("full_blocks", &["h0 g0 1000 q", "e0 6 g0 1000000 q"]);
    assert_eq!(out, "8\n0\n\n19\n0\n\n");
}

/// Windows gives no more blocks from some point on. Then each function stops with a message, and the program has
/// written nothing outside of its memory before.
#[test]
#[cfg_attr(debug_assertions, ignore = "slow in debug, CI runs it in release")]
fn no_memory_for_lists() {
    // `w0` allows no block more. A chunk has 4 MiB, and a list of more than 1 MiB has a block of its own.
    no_memory(
        "no_memory_for_lists",
        &[
            ("e0 6 w0 p0 n6 1", 1),
            ("w0 m0 6 5", 5),
            ("w0 f0 3 n6 1", 3),
            ("h0 r0 131068 w0 p0 n6 1", 131_069),
            ("h0 r0 131068 w0 i0 6 0 n6 1", 131_069),
            ("h0 r0 131068 w0 c0 0", 262_136),
            ("h0 r0 200000 w0 =1 0 o1", 200_000),
            ("h0 r0 200000 w0 =1 0 s1 6 0 n6 1", 200_000),
            ("h0 r0 200000 w0 l1 0 0 0 6 150000", 150_000),
        ],
    );
}

/// Windows refuses a block in the middle of a walk: for the stack of `print`, for a type that two types make, and for
/// the type of a list. The message then names no length.
#[test]
#[cfg_attr(debug_assertions, ignore = "slow in debug, CI runs it in release")]
fn no_memory_for_walks() {
    // Two types of which each says something that the other doesn't.
    let two = "K2 6 K3 21 R0 8 1 2 2 3 R1 8 1 2 3 2 N0 200000 N1 200000 w0 J0 1";
    // From here on, a type and a list take turns, with 48 bytes each. So one more object of 48 bytes before them decides
    // which of the two doesn't fit any more.
    let lists = "m0 6 1 n6 5 w0 y0 200000";
    let shifted = "K2 6 R1 8 1 1 2 m0 6 1 n6 5 w0 y0 200000";
    let said = refused(
        "no_memory_for_walks",
        &["m0 6 1 n6 5 y0 200000 w0 a0", two, lists, shifted],
    );
    let of_a_type = "runtime error: there isn't enough memory for a `list`\n";
    let of_a_list = "runtime error: there isn't enough memory for a `list` of 1 items\n";
    assert!(said[0].starts_with(of_a_type), "{}", said[0]);
    assert!(said[1].starts_with(of_a_type), "{}", said[1]);
    let (a, b) = (&said[2], &said[3]);
    assert!(
        a.starts_with(of_a_type) && b.starts_with(of_a_list)
            || a.starts_with(of_a_list) && b.starts_with(of_a_type),
        "{a}{b}"
    );
}

/// The longest lists. One item more is refused before its size is computed, so no size can pass 2^64 and turn out small.
/// The longest one itself is refused by Windows, with the same message.
#[test]
#[cfg_attr(debug_assertions, ignore = "slow in debug, CI runs it in release")]
fn lists_that_are_too_long() {
    let longest = 9_223_372_036_854_775_807;
    no_memory(
        "lists_that_are_too_long",
        &[
            ("m0 7 140737488355296", 140_737_488_355_296),
            ("m0 7 140737488355297", 140_737_488_355_297),
            ("m0 8 70368744177649", 70_368_744_177_649),
            ("m0 9 35184372088825", 35_184_372_088_825),
            ("m0 6 17592186044412", 17_592_186_044_412),
            ("m0 6 17592186044413", 17_592_186_044_413),
            ("m0 17 8796093022207", 8_796_093_022_207),
            // 8 times this is 2^63, 2^64, and 2^64 and 8 more.
            ("m0 6 1152921504606846976", 1 << 60),
            ("m0 22 2305843009213693952", 1 << 61),
            ("m0 22 2305843009213693953", (1 << 61) + 1),
            ("m0 7 18446744073709551615", u64::MAX),
            ("f0 2305843009213693952 n6 1", 1 << 61),
            // A list of `()` only counts, up to the largest `i64`.
            ("m0 20 9223372036854775808", longest + 1),
            ("m0 20 9223372036854775807 p0 n20 0", longest + 1),
            ("m0 20 9223372036854775807 i0 6 5 n20 0", longest + 1),
            ("m0 20 9223372036854775807 c0 0", u64::MAX - 1),
            ("m0 20 9223372036854775807 =1 0 o1 c1 0", u64::MAX - 2),
        ],
    );
    // What doesn't get longer goes on.
    let script = "m0 20 9223372036854775807 o0 p0 n20 0 d0 6 7 i0 10 9 n20 0 =1 0 l2 0 6 9223372036854775805 0 0 a2 q";
    let out = scripts("lists_that_are_too_long", &[script]);
    assert_eq!(out, "2 [(), ()]\n0\n\n");
}

/// Each script ends with the message that there is no memory for a list of so many items.
fn no_memory(test: &str, cases: &[(&str, u64)]) {
    let scripts: Vec<&str> = cases.iter().map(|c| c.0).collect();
    for (said, (script, items)) in refused(test, &scripts).iter().zip(cases) {
        let want =
            format!("runtime error: there isn't enough memory for a `list` of {items} items\n");
        assert!(said.starts_with(&want), "{script}: {said}");
    }
}

/// What each script writes to stderr. Each ends with the status 3, which is that of memory that ran out.
fn refused(test: &str, scripts: &[&str]) -> Vec<String> {
    let arms: String = (0..scripts.len())
        .map(|k| format!("        {k} => {{ print({}); }}\n", literal(scripts[k])))
        .collect();
    let source =
        format!("{WHICH}fn main() {{\n    match which() {{\n{arms}        _ => {{}}\n    }}\n}}\n");
    let of = |_: &str| program(&source);
    let got = compiled(&[of(WHICH)]).remove(0);
    let cases_of = Cases::of(test, &got, &of);
    let said = |(k, script): (usize, &&str)| {
        let ran = output(&mut cases_of.native(k));
        assert_eq!(ran.status.code(), Some(3), "{script}: {}", show(&ran));
        String::from_utf8_lossy(&ran.stderr).into_owned()
    };
    scripts.iter().enumerate().map(said).collect()
}

/// 3,000,000 lists in each other, and a list of 1,000,000 texts. All of them are freed by one `drop`, and nothing is left.
/// The stack of the program has 64 MiB, which is 22 bytes for each list. One call needs 32 at least, so a call for each
/// list could not pass.
#[test]
#[cfg_attr(debug_assertions, ignore = "slow in debug, CI runs it in release")]
fn freeing_of_many() {
    let out = scripts(
        "freeing_of_many",
        &[
            "m0 6 1 n6 5 y0 3000000 q",
            "h0 u0 1000000 q",
            // Each list is in two lists, and the text in all of them.
            "h0 p0 t2:ab =1 0 y0 1000 =2 0 y0 1000 p1 k o1 q",
            // A list that somebody else still holds stays, with all that is in it.
            "h0 p0 t2:ab y0 2 =1 0 y0 100000 h0 a1 q",
        ],
    );
    assert_eq!(out, "0\n\n0\n\n0\n\n1 [[[\"ab\"]]]\n0\n\n");
}

/// How long 100,000 and 200,000 pushes take, then the same with texts, and with lists in each other. Everything is
/// freed too. The second has to take about twice as long. It only prints the times, because a busy machine says anything.
#[test]
#[cfg_attr(debug_assertions, ignore = "slow in debug, CI runs it in release")]
fn time_of_pushes() {
    times(
        "time_of_pushes",
        &[
            "h0 q",
            "h0 r0 100000 q",
            "h0 r0 200000 q",
            "h0 r0 1000000 q",
            "h0 u0 100000 q",
            "h0 u0 200000 q",
            "h0 u0 1000000 q",
            "m0 6 1 n6 5 y0 100000 q",
            "m0 6 1 n6 5 y0 200000 q",
            "m0 6 1 n6 5 y0 1000000 q",
        ],
    );
}

/// The same for `print` and `==` of lists that are long, and of lists in each other. Making them is part of the time.
#[test]
#[cfg_attr(debug_assertions, ignore = "slow in debug, CI runs it in release")]
fn time_of_walks() {
    times(
        "time_of_walks",
        &[
            "h0 r0 100000 a0 q",
            "h0 r0 200000 a0 q",
            "m0 6 1 n6 5 y0 100000 a0 q",
            "m0 6 1 n6 5 y0 200000 a0 q",
            "h0 r0 100000 h1 r1 100000 E0 1 q",
            "h0 r0 200000 h1 r1 200000 E0 1 q",
            "h0 u0 100000 h1 u1 100000 E0 1 q",
            "h0 u0 200000 h1 u1 200000 E0 1 q",
            "m0 6 1 n6 5 y0 100000 m1 6 1 n6 5 y1 100000 E0 1 q",
            "m0 6 1 n6 5 y0 200000 m1 6 1 n6 5 y1 200000 E0 1 q",
        ],
    );
}

fn times(test: &str, scripts: &[&str]) {
    let programs: Vec<Program> = scripts.iter().map(|s| scripted(&[s])).collect();
    let got = compiled(&programs);
    for (k, (script, got)) in scripts.iter().zip(&got).enumerate() {
        well_formed(got);
        let exe = build(&folder(&format!("{test}{k}")), got, &str::to_owned);
        let best = (0..5).map(|_| time(&exe)).min().expect("five");
        println!("{script}: {best} microseconds");
    }
}

fn time(exe: &Path) -> u128 {
    let begin = Instant::now();
    let ran = output(&mut Command::new(exe));
    let took = begin.elapsed().as_micros();
    assert!(
        ran.status.success() && ran.stderr.is_empty(),
        "{}",
        show(&ran)
    );
    // No object is left. What `print` and `==` say comes before it.
    let end = &ran.stdout[ran.stdout.len().saturating_sub(4)..];
    assert!(end == b"0\n\n" || end == b"\n0\n\n", "{end:?}");
    took
}
