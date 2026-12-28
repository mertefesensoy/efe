//! Programs on both sides of the limit of 5,000 open blocks: the table "Blocks and stack" in
//! the record of increment 1.

/// How the interpreter ends a program.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Seed {
    Runs,
    Calls,
    Blocks,
}

pub struct Case {
    pub name: &'static str,
    pub src: String,
    pub seed: Seed,
    /// Whether the program has to count its blocks. Increment 1 refused these.
    pub counted: bool,
}

impl Case {
    /// True for a program that is so large that the backend needs a minute or more for it in a
    /// debug build.
    pub fn is_large(&self) -> bool {
        self.src.matches("if b {").count() > 1100
    }
}

/// `inner` in `depth` blocks.
fn nest(depth: usize, inner: &str) -> String {
    format!("{}{inner}{}", "if b { ".repeat(depth), " }".repeat(depth))
}

/// The functions `h1`, `h2` and so on, each called by the one before it, as deep as `depths`
/// says. The last one calls `leaf`, which has no block.
fn chain(depths: &[usize]) -> String {
    let mut out = "fn leaf(b: bool) { }\n".to_owned();
    for (i, &depth) in depths.iter().enumerate() {
        let next = if i + 1 == depths.len() {
            "leaf(b);".to_owned()
        } else {
            format!("h{}(b);", i + 2)
        };
        out += &format!("fn h{}(b: bool) {{ {} }}\n", i + 1, nest(depth, &next));
    }
    out
}

/// The recursion `f`, whose own call is `depth` blocks deep. When `n` is 0 it does `end`, one
/// block deep.
fn recursion(depth: usize, end: &str) -> String {
    let own = nest(depth - 1, "f(n - 1, b);");
    format!("fn f(n: i64, b: bool) {{ if n > 0 {{ {own} }} else {{ {end} }} }}\n")
}

pub fn cases() -> Vec<Case> {
    let main = |body: &str| format!("fn main() {{ let b = true; {body} print(\"end\"); }}\n");
    let case = |name, src: Vec<String>, seed, counted| Case {
        name,
        src: src.concat(),
        seed,
        counted,
    };
    // As `chain`, and then a function that calls `leaf` at depth 0 and has deeper blocks.
    let behind = |depths: &[usize], deepest: usize| {
        let more = format!("leaf(b); {}", nest(deepest, "print(\"deep\");"));
        chain(depths).replace("leaf(b); }", "last(b); }")
            + &format!("fn last(b: bool) {{ {more} }}\n")
    };
    vec![
        case(
            "own call 4 deep",
            vec![recursion(4, ""), main("f(1000, b);")],
            Seed::Calls,
            false,
        ),
        case(
            "own call 5 deep",
            vec![recursion(5, ""), main("f(1000, b);")],
            Seed::Calls,
            true,
        ),
        // 999 calls that are 5 deep, and 6 blocks.
        case(
            "own call 5 deep, 5001 blocks",
            vec![recursion(5, &nest(5, "print(n);")), main("f(999, b);")],
            Seed::Blocks,
            true,
        ),
        case(
            "5 deep without a cycle, and to a recursion",
            vec![
                chain(&[5]),
                recursion(4, ""),
                main(&format!("h1(b); {}", nest(5, "f(1000, b);"))),
            ],
            Seed::Calls,
            false,
        ),
        case(
            "six functions, then a recursion",
            vec![
                chain(&[200; 6]).replace("leaf(b); }", "f(990, b); }"),
                recursion(4, ""),
                main("h1(b);"),
            ],
            Seed::Blocks,
            true,
        ),
        case(
            "a recursion, then six functions",
            vec![chain(&[200; 6]), recursion(4, "h1(b);"), main("f(990, b);")],
            Seed::Blocks,
            true,
        ),
        // The backend doesn't know `n`.
        case(
            "a shorter recursion, then six functions",
            vec![chain(&[200; 6]), recursion(4, "h1(b);"), main("f(900, b);")],
            Seed::Runs,
            true,
        ),
        case(
            "a helper called from 5 deep",
            vec![
                "fn leaf(b: bool) { }\n".to_owned(),
                format!(
                    "fn f(n: i64, b: bool) {{ {} if n > 0 {{ f(n - 1, b); }} }}\n",
                    nest(5, "leaf(b);")
                ),
                main("f(990, b);"),
            ],
            Seed::Runs,
            false,
        ),
        // 1,000 times 4, the block of `else`, 900, and the blocks behind the last call.
        case(
            "a recursion, and blocks behind the last call, 5000",
            vec![
                behind(&[100; 9], 99),
                recursion(4, "h1(b);"),
                main("f(900, b);"),
            ],
            Seed::Runs,
            false,
        ),
        case(
            "a recursion, and blocks behind the last call, 5001",
            vec![
                behind(&[100; 9], 100),
                recursion(4, "h1(b);"),
                main("f(900, b);"),
            ],
            Seed::Runs,
            true,
        ),
        case(
            "25 functions, 5000",
            vec![chain(&[200; 25]), main("h1(b);")],
            Seed::Runs,
            false,
        ),
        case(
            "25 functions, 5001",
            vec![
                chain(&[[200; 24].as_slice(), &[201]].concat()),
                main("h1(b);"),
            ],
            Seed::Blocks,
            true,
        ),
        case(
            "blocks behind the last call, 5000",
            vec![behind(&[200; 24], 200), main("h1(b);")],
            Seed::Runs,
            false,
        ),
        case(
            "blocks behind the last call, 5001",
            vec![behind(&[200; 24], 201), main("h1(b);")],
            Seed::Blocks,
            true,
        ),
    ]
}

/// Every way to open a block, in one program. Kind `k` runs with exactly 5,000 blocks open in case
/// `2 * k`, and with one more in case `2 * k + 1`. Case 0 does all that run in one go, so the counter
/// has to be right again after each.
pub struct Kinds {
    /// Without the function `which`.
    pub src: String,
    pub kinds: Vec<Kind>,
}

#[derive(Clone, Copy)]
pub struct Kind {
    pub name: &'static str,
    /// The body of a function with `n: i64`, `b`, which is `true`, and `u: u64`, which is 0.
    body: &'static str,
    /// How many blocks it opens inside each other.
    opens: usize,
    /// How the error starts with one block more, or "" if there is none.
    pub more: &'static str,
}

impl Kind {
    /// Whether it runs with 5,000 blocks. Only the errors of a range come before that of the blocks.
    pub fn runs(&self) -> bool {
        self.more.is_empty() || self.more == BLOCKS
    }
}

const BLOCKS: &str =
    "too deeply nested: more than 5000 blocks are open at once in the active calls";

pub fn kinds() -> Kinds {
    let kind = |name, body, opens, more| Kind {
        name,
        body,
        opens,
        more,
    };
    let one = |name, body| kind(name, body, 1, BLOCKS);
    let kinds = vec![
        one("if", "if b { print(1_i64); }"),
        one("if, not taken", "if !b { print(1_i64); }"),
        one("else", "if !b { print(1_i64); } else { print(2_i64); }"),
        one("if with a value", "print(if b { 1_i64 } else { 2_i64 });"),
        one(
            "match",
            "match n { 1 => { print(1_i64); } _ => { print(2_i64); } }",
        ),
        one("match on _", "match b { _ => { print(2_i64); } }"),
        one("&&", "print(b && n >= 0);"),
        one("&&, decided", "print(!b && n >= 0);"),
        one("||", "print(!b || n >= 0);"),
        one("||, decided", "print(b || n >= 0);"),
        one("while, false at once", "while !b { print(1_i64); }"),
        one(
            "while",
            "let mut i = 0_i64; while i < 3 { i = i + 1; } print(i);",
        ),
        one("for", "for i in 0..2_i64 { print(i); }"),
        one("for, checked", "let r = u..3; for i in r { print(i); }"),
        // An empty `for` opens none, in both forms of its code.
        kind(
            "empty for",
            "for i in 1..u { print(i); } let r = u..0; for i in r { print(i); } print(n);",
            1,
            "",
        ),
        kind(
            "call in a condition",
            "let mut i = 0_i64; while less(i, b) { i = i + 1; } print(i);",
            2,
            BLOCKS,
        ),
        kind(
            "call in a for",
            "for i in 0..2_i64 { less(i, b); } print(n);",
            2,
            BLOCKS,
        ),
        kind("call in &&", "print(b && less(1, b));", 2, BLOCKS),
        kind(
            "call in a match",
            "print(match n { 1 => true, _ => less(1, b) });",
            2,
            BLOCKS,
        ),
        kind(
            "return out of blocks",
            "print(leaves(b)); if b { print(n); }",
            3,
            BLOCKS,
        ),
        // These come before the check of the block, also where that would fail.
        kind(
            "for, no end",
            "for i in 1_i64.. { print(i); }",
            1,
            "a `for` loop needs a range with an end",
        ),
        kind(
            "for, first number",
            "let r = 9223372036854775808..9223372036854775810; for i in r { print(i); }",
            1,
            "this range starts at 9223372036854775808,",
        ),
        kind(
            "for, last number",
            "let r = 9223372036854775806..9223372036854775810; for i in r { print(i); }",
            1,
            "this range goes to 9223372036854775809,",
        ),
    ];
    let mut src = "\
fn less(i: i64, b: bool) -> bool { if b { i < 3 } else { b } }
fn leaves(b: bool) -> i64 {
    if b { for i in 0..5_i64 { match i { 2 => { return i; } _ => { } } } }
    7
}
"
    .to_owned();
    // `main` calls `f` one block deep. Then 990 more calls of it are made 5 deep, and the last one is
    // in its `else` and in the `if` that chooses.
    let open = 1 + 990 * 5 + 2;
    let mut end = "\n".to_owned();
    for (k, kind) in kinds.iter().enumerate() {
        src += &format!("fn kind{k}(n: i64, b: bool, u: u64) {{ {} }}\n", kind.body);
        for case in [2 * k, 2 * k + 1] {
            let inside = nest(
                5000 - open - kind.opens + case % 2,
                &format!("kind{k}(k, b, 0);"),
            );
            end += &format!("    if k == {case} {{ {inside} }}\n");
        }
    }
    src += &recursion(5, &end)
        .replace("f(n: i64, b", "f(n: i64, k: i64, b")
        .replace("f(n - 1, b)", "f(n - 1, k, b)");
    let running = kinds.iter().enumerate().filter(|(_, kind)| kind.runs());
    let all: String = running
        .map(|(k, _)| format!("        f(990, {}, b);\n", 2 * k))
        .collect();
    src += &format!(
        "fn main() {{\n    let b = true;\n    let n = which();\n    if n == 0 {{\n{all}    }} else {{\n        f(990, n, b);\n    }}\n    print(\"end\");\n}}\n"
    );
    Kinds { src, kinds }
}
