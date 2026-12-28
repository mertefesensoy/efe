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
    /// Where the backend refuses it: the last place where the source has this text.
    pub refused: Option<&'static str>,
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
    const OWN: Option<&str> = Some("f(n - 1, b)");
    let main = |body: &str| format!("fn main() {{ let b = true; {body} print(\"end\"); }}\n");
    let case = |name, src: Vec<String>, seed, refused| Case {
        name,
        src: src.concat(),
        seed,
        refused,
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
            None,
        ),
        case(
            "own call 5 deep",
            vec![recursion(5, ""), main("f(1000, b);")],
            Seed::Calls,
            OWN,
        ),
        // 999 calls that are 5 deep, and 6 blocks.
        case(
            "own call 5 deep, 5001 blocks",
            vec![recursion(5, &nest(5, "print(n);")), main("f(999, b);")],
            Seed::Blocks,
            OWN,
        ),
        case(
            "5 deep without a cycle, and to a recursion",
            vec![
                chain(&[5]),
                recursion(4, ""),
                main(&format!("h1(b); {}", nest(5, "f(1000, b);"))),
            ],
            Seed::Calls,
            None,
        ),
        case(
            "six functions, then a recursion",
            vec![
                chain(&[200; 6]).replace("leaf(b); }", "f(990, b); }"),
                recursion(4, ""),
                main("h1(b);"),
            ],
            Seed::Blocks,
            OWN,
        ),
        case(
            "a recursion, then six functions",
            vec![chain(&[200; 6]), recursion(4, "h1(b);"), main("f(990, b);")],
            Seed::Blocks,
            OWN,
        ),
        // The backend doesn't know `n`.
        case(
            "a shorter recursion, then six functions",
            vec![chain(&[200; 6]), recursion(4, "h1(b);"), main("f(900, b);")],
            Seed::Runs,
            OWN,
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
            None,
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
            None,
        ),
        case(
            "a recursion, and blocks behind the last call, 5001",
            vec![
                behind(&[100; 9], 100),
                recursion(4, "h1(b);"),
                main("f(900, b);"),
            ],
            Seed::Runs,
            OWN,
        ),
        case(
            "25 functions, 5000",
            vec![chain(&[200; 25]), main("h1(b);")],
            Seed::Runs,
            None,
        ),
        case(
            "25 functions, 5001",
            vec![
                chain(&[[200; 24].as_slice(), &[201]].concat()),
                main("h1(b);"),
            ],
            Seed::Blocks,
            Some("leaf(b)"),
        ),
        case(
            "blocks behind the last call, 5000",
            vec![behind(&[200; 24], 200), main("h1(b);")],
            Seed::Runs,
            None,
        ),
        case(
            "blocks behind the last call, 5001",
            vec![behind(&[200; 24], 201), main("h1(b);")],
            Seed::Blocks,
            Some("\"deep\""),
        ),
    ]
}
