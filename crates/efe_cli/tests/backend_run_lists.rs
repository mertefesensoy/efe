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

/// What a program with these scripts prints.
fn scripts(test: &str, scripts: &[&str]) -> String {
    let mut source = String::from("fn main() {\n");
    for script in scripts {
        writeln!(source, "    print({});", literal(script)).unwrap();
    }
    let got = compiled(&[program(&format!("{source}}}\n"))]).remove(0);
    let ran = output(&mut Command::new(build(
        &folder(test),
        &got,
        &str::to_owned,
    )));
    assert_eq!(ran.status.code(), Some(0), "{}", show(&ran));
    assert!(ran.stderr.is_empty(), "{}", show(&ran));
    String::from_utf8(ran.stdout).expect("UTF-8")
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
}

const ITEMS: [Item; 15] = [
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
];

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
        }
    }

    /// An item as the script has it, and as Efe has it.
    fn any(self, random: &mut Random) -> (String, String) {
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
        let float = [0.0, -0.0, 1.5, -2.25, 1024.0, 0.007_812_5][random.below(6)];
        let (payload, shown) = match name {
            "()" => (0, "nothing()".to_owned()),
            "f32" => (
                u64::from((float as f32).to_bits()),
                format!("f32({float:?})"),
            ),
            "f64" => (f64::to_bits(float), format!("f64({float:?})")),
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

    /// The command that makes an empty list.
    fn empty(self, r: usize, random: &mut Random) -> String {
        let node = match self {
            Item::Text => 22,
            Item::Number(_, code) => code,
        };
        if random.below(2) == 0 {
            format!("h{r} ")
        } else {
            format!("e{r} {node} ")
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
        // Nobody can write the type of a list of `()`, so that one comes out of a generic function.
        let start = if item.name() == "()" {
            format!(
                " = {}nothing(){}",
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
            format!("h{r} ")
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
        let op = random.below(13);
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
    for (n, part) in cases.chunks(24).enumerate() {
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
        let got = compiled(&[program(&format!("{native}}}\n"))]).remove(0);
        agrees_as(
            &format!("random_lists{n}"),
            &program(&format!("{efe}}}\n")),
            &got,
        );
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
    for (step, tag) in [(1, 7), (2, 4), (4, 9), (8, 10), (16, 17)] {
        let out = scripts(&format!("full_blocks{step}"), &[&format!("b{tag} q")]);
        let (neighbours, rest) = out.split_once('\n').expect("a line");
        let neighbours: u64 = neighbours.parse().expect("a number");
        println!("items of {step} bytes: {neighbours} of 74 sizes had a neighbour right behind");
        assert!((70..=74).contains(&neighbours), "{out}");
        assert_eq!(rest, "0\n\n", "{out}");
    }
}

/// Windows gives no more blocks from some point on. Then each function stops with a message, and the program has
/// written nothing outside of its memory before.
#[test]
#[cfg_attr(debug_assertions, ignore = "slow in debug, CI runs it in release")]
fn no_memory_for_lists() {
    // `w0` allows no block more. A chunk has 4 MiB, and a list of more than 1 MiB has a block of its own.
    let cases = [
        ("e0 6 w0 p0 n6 1", Some(1)),
        ("w0 m0 6 5", Some(5)),
        ("w0 f0 3 n6 1", Some(3)),
        ("h0 r0 131068 w0 p0 n6 1", Some(131_069)),
        ("h0 r0 131068 w0 i0 6 0 n6 1", Some(131_069)),
        ("h0 r0 131068 w0 c0 0", Some(262_136)),
        ("h0 r0 200000 w0 =1 0 o1", Some(200_000)),
        ("h0 r0 200000 w0 =1 0 s1 6 0 n6 1", Some(200_000)),
        ("h0 r0 200000 w0 l1 0 0 0 6 150000", Some(150_000)),
    ];
    let arms: String = (0..cases.len())
        .map(|k| format!("        {k} => {{ print({}); }}\n", literal(cases[k].0)))
        .collect();
    let source =
        format!("{WHICH}fn main() {{\n    match which() {{\n{arms}        _ => {{}}\n    }}\n}}\n");
    let of = |_: &str| program(&source);
    let got = compiled(&[of(WHICH)]).remove(0);
    let cases_of = Cases::of("no_memory_for_lists", &got, &of);
    for (k, (script, items)) in cases.iter().enumerate() {
        let ran = output(&mut cases_of.native(k));
        assert_eq!(ran.status.code(), Some(3), "{script}: {}", show(&ran));
        let said = String::from_utf8_lossy(&ran.stderr).into_owned();
        let items = items.map_or(String::new(), |n| format!(" of {n} items"));
        let want = format!("runtime error: there isn't enough memory for a `list`{items}\n");
        assert!(said.starts_with(&want), "{script}: {said}");
    }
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
    let of = |script: &str| {
        program(&format!(
            "fn main() {{\n    print({});\n}}\n",
            literal(script)
        ))
    };
    let scripts = [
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
    ];
    let got = compiled(&scripts.map(of));
    for (k, (script, got)) in scripts.iter().zip(&got).enumerate() {
        well_formed(got);
        let exe = build(&folder(&format!("time_of_pushes{k}")), got, &str::to_owned);
        let best = (0..5).map(|_| time(&exe)).min().expect("five");
        println!("{script}: {best} microseconds");
    }
}

fn time(exe: &Path) -> u128 {
    let begin = Instant::now();
    let ran = output(&mut Command::new(exe));
    let took = begin.elapsed().as_micros();
    assert_eq!(
        String::from_utf8_lossy(&ran.stdout),
        "0\n\n",
        "{}",
        show(&ran)
    );
    took
}
