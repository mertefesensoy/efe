//! What the native backend prints, and what it refuses. None of this runs a program, so
//! it is checked on every system.

mod backend_common;

use backend_common::{
    Program, compile, compile_tool, file, golden, modules, on_stack, program, program_part, run,
    text,
};

fn tool(name: &str) -> efe_ir::Module {
    compile_tool(&text(&file(&format!("tools/{name}.efe"))))
}

// ----- The text -----

/// The program of the slice: arguments, results, a check that fails, a place for every op
/// that calls, `print` with a label, and an `if`.
#[test]
fn the_text_of_a_program() {
    let slice = program(&text(&file("slice.efe")));
    let got = compile(&[slice.clone(), slice]);
    golden("slice.s", &program_part(&got[0]));
    assert!(got[0] == got[1], "the same program gave two texts");
}

/// Names from modules, names outside ASCII, results that nobody uses, a `()` as a result,
/// and numbers on both sides of 32 bits.
#[test]
fn the_text_of_calls() {
    let main = "import geo.shapes;\n\nfn nothing() { }\n\nfn größe(a: i64, b: i64) -> i64 { b }\n\n\
        fn main() {\n    nothing();\n    größe(2147483647, 2147483648);\n    größe(-2147483648, -2147483649);\n    \
        print(shapes.area(7));\n}\n";
    let shapes = "pub fn area(side: i64) -> i64 { side + 2147483648 }\n";
    let got = compile(&[modules("main.efe", main, &[("geo.shapes", shapes)])]);
    golden("calls.s", &program_part(&got[0]));
}

/// The runtime's role: loops, variables, conversions, `!`, an `if` with a value, `return`
/// inside a region, what replaces a call of `raw`, and a failed check, which gives its
/// place to `rt.fail.internal`. The assembler takes the text.
#[test]
fn the_text_of_regions() {
    let raw = text(&backend_common::repository().join("runtime/raw.efe"));
    let fail = "pub fn internal(place: u64) { }\n";
    let entry = text(&file("regions.efe"));
    let ir = modules("main.efe", &entry, &[("raw", &raw), ("fail", fail)]).ir;
    // What `raw.s` has, as far as this program uses it.
    let rest = ".data\nrt.raw.state:\n  .zero 48\n".to_owned();
    let got = backend_common::results(&tool("functions"), &[ir, rest]);
    golden("regions.s", got[0].strip_suffix('\n').expect("a line"));
    assert_eq!(got[1], "assembled: \n");
}

// ----- Refusals -----

/// Compiles one program for each line and compares the errors.
fn refused(cases: &[(&str, &str)]) {
    let programs: Vec<Program> = cases.iter().map(|c| program(c.0)).collect();
    for ((src, want), got) in cases.iter().zip(compile(&programs)) {
        assert_eq!(got, format!("error: {want}"), "{src}");
    }
}

/// `cases` are the bodies of `main`, on line 3. `f` gives an `i64`.
fn refused_in_main(cases: &[(&str, &str)]) {
    let cases: Vec<(String, String)> = cases
        .iter()
        .map(|(body, want)| {
            (
                format!("fn f() -> i64 {{ 1 }}\n\nfn main() {{ {body} }}\n"),
                format!("main.efe:3:{want} yet"),
            )
        })
        .collect();
    let cases: Vec<(&str, &str)> = cases.iter().map(|c| (&*c.0, &*c.1)).collect();
    refused(&cases);
}

#[test]
fn refuses_ops_that_are_not_covered() {
    const NOT: &str = "the native backend can't compile";
    refused_in_main(&[
        ("print(f() - 1);", &format!("19: {NOT} `sub`")),
        ("print(abs(f()));", &format!("19: {NOT} `abs`")),
        ("if \"a\" == \"b\" { }", &format!("16: {NOT} `eq` on `str`")),
        // A bare number has no type of its own yet.
        ("print(4);", &format!("19: {NOT} `const` on `{{integer}}`")),
        (
            "print(n: 4);",
            &format!("22: {NOT} `const` on `{{integer}}`"),
        ),
        ("print(true);", &format!("19: {NOT} `const` on `bool`")),
        ("print();", &format!("13: {NOT} `print`")),
        ("print(f() == 1);", &format!("13: {NOT} `print` on `bool`")),
        (
            "print(if f() == 1 { f() } else { 2 });",
            &format!("19: {NOT} `if` on `i64`"),
        ),
        ("while f() == 2 { }", &format!("13: {NOT} `while`")),
        (
            "let mut x = f(); x = 2; print(x);",
            &format!("13: {NOT} `local.set`"),
        ),
        ("let xs = [f()];", &format!("22: {NOT} `array`")),
    ]);
}

/// Types that no op shows.
#[test]
fn refuses_types_that_are_not_covered() {
    const NOT: &str = "the native backend can't compile";
    refused(&[
        (
            "fn main(args: list[str]) { print(\"ran\"); }",
            &format!("main.efe:1:1: {NOT} `list[str]` yet"),
        ),
        (
            "fn f(m: map[str, tensor[f32; 2, _]]) { }\nfn g() -> Option[i64] { Option.None }\nfn main() { g(); f([:]); }",
            &format!("main.efe:1:1: {NOT} `map[str, tensor[f32; 2, _]]` yet"),
        ),
        (
            "fn f() -> Option[i64] { Option.None }\nfn main() { f(); }",
            &format!("main.efe:1:1: {NOT} `@std.Option[i64]` yet"),
        ),
        (
            "fn main() { let mut s = \"a\"; s = \"b\"; }",
            &format!("main.efe:1:1: {NOT} `str` yet"),
        ),
        (
            "fn f[type T](x: i64, y: T) { }\nfn main() { f(1, \"a\"); }",
            &format!("main.efe:1:1: {NOT} `[type T]` yet"),
        ),
    ]);
}

/// The interpreter computes every global before `main`, also one that nothing uses.
#[test]
fn refuses_globals() {
    const NOT: &str = "the native backend can't compile a global yet";
    refused(&[
        (
            "fn noisy() -> i64 { print(\"first\"); 1 }\nlet G = noisy();\nfn main() { print(G); }",
            &format!("main.efe:2:1: {NOT}"),
        ),
        (
            "fn big() -> i64 { 9223372036854775807 }\n\nlet G = big() + 1;\nfn main() { print(\"ran\"); }",
            &format!("main.efe:3:1: {NOT}"),
        ),
        (
            "let G = 1;\nfn main() { print(\"ran\"); }",
            &format!("main.efe:1:1: {NOT}"),
        ),
    ]);
    let main = "import geo;\nfn main() { print(geo.f()); }";
    let geo = "pub fn f() -> i64 { 1 }\nlet G = f();\n";
    let got = compile(&[modules("./main.efe", main, &[("geo", geo)])]);
    assert_eq!(got[0], format!("error: .\\geo.efe:2:1: {NOT}"));
}

#[test]
fn refuses_what_is_no_main() {
    const SHAPE: &str = "main.efe:1:1: `main` must take no parameters or one `list[str]`, and return nothing or a `Result`";
    refused(&[
        (
            "fn helper() { }",
            "main.efe: this program has no `fn main()`",
        ),
        ("fn main() -> i64 { 1 }", SHAPE),
        ("fn main(n: i64) { print(n); }", SHAPE),
    ]);
}

/// Nothing counts calls yet, so none of these may run.
#[test]
fn refuses_recursion() {
    const NOT: &str =
        "the native backend can't compile a call that could reach the limit of 1000 calls yet";
    refused(&[
        (
            "fn f(n: i64) -> i64 {\n    f(n + 1)\n}\nfn main() { print(f(0)); }",
            &format!("main.efe:2:5: {NOT}"),
        ),
        (
            "fn f(n: i64) {\n    if n == 5 { g(n); }\n}\nfn g(n: i64) { f(n + 1); }\nfn main() { f(0); }",
            &format!("main.efe:4:16: {NOT}"),
        ),
        ("fn main() { main(); }", &format!("main.efe:1:13: {NOT}")),
    ]);
}

/// A function that `main` doesn't reach isn't looked at, and isn't in the text.
#[test]
fn leaves_out_what_is_not_reached() {
    let src = "fn unused(xs: list[str]) -> i64 { unused(xs) }\nfn main() { print(\"ran\"); }";
    let got = compile(&[program(src)]).remove(0);
    assert!(got.contains("\nfn.main:\n"), "{got}");
    assert!(!got.contains("unused"), "{got}");
}

/// A frame of 4,080 bytes is the largest one without stack probes.
#[test]
fn refuses_a_large_frame() {
    // One home for each `+`, 16 bytes of arguments for the report, and 8 for the place.
    let sums = |n: usize| {
        let sum = "a".to_owned() + &" + 1".repeat(n);
        program(&format!(
            "fn f(a: i64) -> i64 {{\n    {sum}\n}}\n\nfn main() {{ print(f(1)); }}\n"
        ))
    };
    let got = compile(&[sums(507), sums(508)]);
    assert!(got[0].contains("fn.f:\n  push rbp\n  mov rbp, rsp\n  sub rsp, 4080\n"));
    assert_eq!(
        got[1],
        "error: main.efe:1:1: the native backend can't compile a frame of 4096 bytes or more yet"
    );
}

// ----- The walk over the calls -----

/// What the walk gets from a program: the deepest block, and how deep each call is.
#[test]
fn reads_calls_and_blocks() {
    let src = "fn a() -> i64 { 1 }\n\
        fn b() { a(); if a() == 1 { a(); if a() == 2 { } else { a(); if a() == 3 {\n a(); } } } b(); }\n\
        fn c() { while a() == 1 { a(); } }\n\
        fn main() { }\n";
    let ir = program(src).ir;
    let got = on_stack(|| run(&tool("nodes"), &[ir]));
    assert_eq!(
        got,
        "a: 0 at line 1\n\
         b: 3 at line 3, a 0, a 0, b 0, a 1, a 1, a 2, a 2, a 3\n\
         c: 1 at line 4, a 1, a 1\n\
         main: 0 at line 5\n"
    );
}

/// The verdict for each graph, written as in `tools/walk.efe`.
fn walk(graphs: &[String]) -> Vec<String> {
    let out = on_stack(|| run(&tool("walk"), graphs));
    out.lines().map(str::to_owned).collect()
}

#[test]
fn stops_at_both_limits() {
    // `calls` functions behind `main`, each called by the one before it, `depth` blocks deep.
    let chain = |calls: usize, depth: usize, last: &str| {
        let mut out: Vec<String> = (1..=calls).map(|n| format!("0 {n}:{depth}")).collect();
        out.push(last.to_owned());
        out.join(";")
    };
    // 24 calls 200 deep. The last function calls `small` at depth 0, and has a deeper block.
    let behind = |deepest: usize| format!("{};0", chain(24, 200, &format!("{deepest} 25:0")));
    let cases = [
        (chain(999, 0, "0"), "fine"),
        (chain(1000, 0, "0"), "calls: function 0, call 0"),
        (chain(25, 200, "0"), "fine"),
        (chain(24, 200, "201"), "blocks: function 24"),
        (behind(200), "fine"),
        (behind(201), "blocks: function 24"),
        ("5000".to_owned(), "fine"),
        ("5001".to_owned(), "blocks: function 0"),
        // The second call is the heavier one, and the third is seen before.
        ("0 1:0 2:4999 1:4000;1000;1".to_owned(), "fine"),
        (
            "0 1:0 2:4999 1:4001;1000;1".to_owned(),
            "blocks: function 1",
        ),
        // Behind two functions, and into itself.
        ("0 1:0;0 2:0;0 1:3".to_owned(), "calls: function 2, call 0"),
        ("0 1:0;0 1:0".to_owned(), "calls: function 1, call 0"),
        // Function 1 is a recursion that nobody calls.
        ("0;0 1:0".to_owned(), "fine"),
    ];
    let graphs: Vec<String> = cases.iter().map(|c| c.0.clone()).collect();
    for (case, got) in cases.iter().zip(walk(&graphs)) {
        assert_eq!(got, case.1, "{}", case.0);
    }
}

/// Random graphs against a search of every chain of calls.
#[test]
fn walks_random_graphs() {
    type Graph = Vec<(u64, Vec<(usize, u64)>)>;
    /// The most blocks open from the start of `at` on, or nothing if it can reach itself.
    fn most(graph: &Graph, at: usize, open: &mut Vec<usize>) -> Option<u64> {
        if open.contains(&at) {
            return None;
        }
        open.push(at);
        let mut out = graph[at].0;
        for &(to, depth) in &graph[at].1 {
            out = out.max(depth + most(graph, to, open)?);
        }
        open.pop();
        Some(out)
    }
    let mut seed = 0x9E37_79B9_7F4A_7C15_u64;
    let mut below = |n: u64| {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        seed % n
    };
    let mut graphs = Vec::new();
    let mut want = Vec::new();
    for _ in 0..400 {
        let n = 1 + below(7) as usize;
        let graph: Graph = (0..n)
            .map(|from| {
                let calls = (0..below(4))
                    .map(|_| {
                        // Most calls go to a later function, or nearly every graph has a cycle.
                        let to = if below(12) == 0 {
                            below(n as u64)
                        } else {
                            from as u64 + 1 + below(3)
                        };
                        (to as usize, below(2500))
                    })
                    .filter(|c| c.0 < n)
                    .collect();
                (below(2500), calls)
            })
            .collect();
        want.push(match most(&graph, 0, &mut Vec::new()) {
            None => "calls",
            Some(b) if b > 5000 => "blocks",
            Some(_) => "fine",
        });
        let functions: Vec<String> = graph
            .iter()
            .map(|(deepest, calls)| {
                let calls: String = calls.iter().map(|(to, d)| format!(" {to}:{d}")).collect();
                format!("{deepest}{calls}")
            })
            .collect();
        graphs.push(functions.join(";"));
    }
    for kind in ["calls", "blocks", "fine"] {
        let n = want.iter().filter(|w| **w == kind).count();
        assert!(n > 40, "only {n} graphs are {kind}");
    }
    for ((graph, want), got) in graphs.iter().zip(want).zip(walk(&graphs)) {
        assert_eq!(got.split(':').next(), Some(want), "{graph}");
    }
}

// ----- Paths -----

/// What `efe run` of a24b0b4 shows on Windows for the module `geo.shapes`. The last three
/// are only read off the seed's source, because a test would need a file in a root.
#[test]
fn shows_a_module_as_the_interpreter_does() {
    const CASES: [(&str, &str); 24] = [
        ("main.efe", r".\geo\shapes.efe"),
        ("./main.efe", r".\geo\shapes.efe"),
        (r".\main.efe", r".\geo\shapes.efe"),
        ("././main.efe", r".\geo\shapes.efe"),
        (".//main.efe", r".\geo\shapes.efe"),
        ("mod/main.efe", r"mod\geo\shapes.efe"),
        (r"mod\main.efe", r"mod\geo\shapes.efe"),
        ("mod//main.efe", r"mod\geo\shapes.efe"),
        ("mod/./main.efe", r"mod\geo\shapes.efe"),
        ("mod/.//./main.efe", r"mod\geo\shapes.efe"),
        ("./mod/main.efe", r"./mod\geo\shapes.efe"),
        ("mod/../main.efe", r"mod/..\geo\shapes.efe"),
        ("../pm/main.efe", r"../pm\geo\shapes.efe"),
        ("../pm/./mod/main.efe", r"../pm/./mod\geo\shapes.efe"),
        (r"mod.\main.efe", r"mod.\geo\shapes.efe"),
        (r".\.\mod\.\.\main.efe", r".\.\mod\geo\shapes.efe"),
        ("C:main.efe", r"C:geo\shapes.efe"),
        ("C:mod/main.efe", r"C:mod\geo\shapes.efe"),
        ("C:./main.efe", r"C:.\geo\shapes.efe"),
        ("C:mod/../main.efe", r"C:mod/..\geo\shapes.efe"),
        ("C:/x/mod/main.efe", r"C:/x/mod\geo\shapes.efe"),
        ("C:/main.efe", r"C:/geo\shapes.efe"),
        ("/main.efe", r"/geo\shapes.efe"),
        (r"C:\.\main.efe", r"C:\geo\shapes.efe"),
    ];
    let entries: Vec<String> = CASES.iter().map(|c| c.0.to_owned()).collect();
    let got = on_stack(|| run(&tool("paths"), &entries));
    assert_eq!(got.lines().count(), CASES.len());
    for (case, got) in CASES.iter().zip(got.lines()) {
        assert_eq!(got, case.1, "{}", case.0);
    }
}

// ----- Every IR golden -----

/// Every IR file of the seed's tests gives a text or a refusal, and no op stops the
/// interpreter. Few of them have a `main`, so the list of what isn't covered is asked for
/// all their functions as well.
#[test]
fn goes_through_every_golden() {
    let folder = backend_common::repository().join("crates/efe_ir/tests");
    let mut args = Vec::new();
    for part in ["programs", "modules", "snapshots"] {
        for entry in std::fs::read_dir(folder.join(part)).expect("a folder") {
            let path = entry.expect("an entry").path();
            if path.extension().is_some_and(|e| e == "ir") {
                args.push(text(&path));
            }
        }
    }
    let count = args.len();
    assert!(count > 40, "only {count} files");
    let got = backend_common::results(&tool("sweep"), &args);
    assert_eq!(got.len(), count);
    let (mut without_main, mut globals) = (0, 0);
    for (ir, got) in args.iter().zip(&got) {
        let (result, list) = got.split_once('\n').expect("two lines");
        let first = ir.lines().find(|l| l.starts_with("global "));
        if !ir.contains("\nfn @main(") {
            assert_eq!(result, "error: main.efe: this program has no `fn main()`");
            without_main += 1;
        } else if let Some(line) = first {
            let place = line.rsplit_once('@').expect("a place").1;
            let place = place.split_once("..").expect("a range").0;
            // `geo.shapes:1:2` in a module, and `1:2` in the entry file.
            let shown = match place.rsplit(':').collect::<Vec<_>>()[..] {
                [col, line] => format!("main.efe:{line}:{col}"),
                [col, line, module] => format!("{module}:{line}:{col}"),
                _ => panic!("{place}"),
            };
            let want = format!("error: {shown}: the native backend can't compile a global yet");
            assert_eq!(result, want);
            globals += 1;
        } else {
            assert!(
                result.starts_with("error: ") || result == "text",
                "{result}"
            );
        }
        // Each of them has something that isn't covered.
        assert_ne!(list, "0\n", "{ir}");
    }
    assert!(without_main > 10 && globals > 5, "{without_main} {globals}");
}
