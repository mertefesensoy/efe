//! Error recovery: missing `;`, many errors in one pass, lexer errors, unclosed
//! delimiters, nesting limits and the v2-TODO errors.

mod common;

use common::{diags, parse_error_kinds, parsed};
use efe_parser::{
    Diagnostic, ItemKind, MAX_EXPR_DEPTH, MAX_NESTING, ParseErrorKind as K, to_sexpr,
};

// ----- Missing `;` -----

#[test]
fn missing_semicolon_at_a_line_end_points_at_that_line() {
    let src = "fn f() {\n    let a = 1\n    let b = a + 1;\n    b\n}\n";
    let out = parsed(src);
    assert_eq!(out.diagnostics.len(), 1, "{:#?}", out.diagnostics);
    let d = &out.diagnostics[0];
    assert_eq!(d.message(), "expected `;`");
    // Right after the `1` at the end of line 2, as an insertion point.
    assert_eq!((d.line(), d.col()), (2, 14));
    assert!(d.span().is_empty());
    assert_eq!(d.span().start, src.find("1\n").unwrap() + 1);
    assert_eq!(
        efe_parser::render_diagnostic(src, d),
        "error: expected `;`\n --> 2:14\n  |\n2 |     let a = 1\n  |              ^\n"
    );
    // Parsing continued as if the `;` were there.
    assert_eq!(
        to_sexpr(&out.file),
        "(file\n  (fn f ()\n    (block\n      (let a 1)\n      (let b (+ a 1))\n      b)))"
    );
}

#[test]
fn missing_semicolons_everywhere_they_are_expected() {
    let src = "let A = 1\nlet B = 2\nstruct S {\n    x: f32\n    y: f32\n}\nlayer L {\n    param W: f32\n    fn f() { return\n    }\n}\n";
    let kinds = parse_error_kinds(src);
    // After `1`, `2`, both fields, the layer field, and `return`.
    assert_eq!(kinds, [K::MissingSemi; 6], "{:#?}", parsed(src).diagnostics);
    let out = parsed(src);
    assert_eq!(
        to_sexpr(&out.file),
        "(file\n  (const A 1)\n  (const B 2)\n  (struct S\n    (x: f32)\n    (y: f32))\n  (layer L\n    (param W: f32)\n    (fn f ()\n      (block\n        (return)))))"
    );
}

#[test]
fn missing_semicolon_before_a_closing_brace() {
    let found = diags("fn f() { let x = 1 }");
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].0, "expected `;`");
}

// ----- Many errors in one pass -----

#[test]
fn many_unrelated_errors_are_all_reported_and_good_items_survive() {
    let src = "\
fn good_one(x: f32) -> f32 {
    x * 2.0
}

fn bad_one(a: f32 {
    a
}

let OK = 512;

layer Broken {
    W: tensor[f32; D];
    param b: tensor[f32; D];
}

fn good_two() {
    let y = (1 + 2) * 3;
    y
}

let NO = 1 + ;

fn bad_three() {
    let z = a < b < c;
    z = z
}

struct Fine { d: i64; }

fn bad_four(v) {
    v.0 = Config { d: 512 };
}

let ALSO_OK = Config(d: 512);
";
    let out = parsed(src);
    let kinds: Vec<_> = out
        .diagnostics
        .iter()
        .map(|d| match d {
            Diagnostic::Parse(e) => e.kind,
            Diagnostic::Lex(e) => panic!("unexpected lexing error {e}"),
        })
        .collect();
    assert_eq!(
        kinds,
        [
            K::Unclosed { delim: "(" },
            K::Unexpected {
                expected: "a layer member",
                found: efe_parser::Found::Ident
            },
            K::Unexpected {
                expected: "an expression",
                found: efe_parser::Found::Token(";")
            },
            K::ChainedComparison,
            K::MissingSemi,
            K::NumericField,
            K::StructLiteral,
        ],
        "{:#?}",
        out.diagnostics
    );

    // Every valid item between the errors parsed completely.
    let tree = to_sexpr(&out.file);
    for expected in [
        "(fn good_one ((x: f32)) -> f32 (block (* x 2.0)))",
        "(const OK 512)",
        "(param b: (tensor f32 D))",
        "(fn good_two ()\n    (block\n      (let y (* (paren (+ 1 2)) 3))\n      y))",
        "(struct Fine\n    (d: i64))",
        "(const ALSO_OK (call Config (d: 512)))",
    ] {
        assert!(tree.contains(expected), "missing {expected:?} in\n{tree}");
    }
    let names: Vec<_> = out
        .file
        .items
        .iter()
        .map(|item| match &item.kind {
            ItemKind::Fn(f) => f.name.name,
            ItemKind::Layer(l) => l.name.name,
            ItemKind::Struct(s) => s.name.name,
            ItemKind::Enum(e) => e.name.name,
            ItemKind::Const(c) => c.name.name,
            ItemKind::Error => "<error>",
        })
        .collect();
    assert_eq!(
        names,
        [
            "good_one",
            "bad_one",
            "OK",
            "Broken",
            "good_two",
            "NO",
            "bad_three",
            "Fine",
            "bad_four",
            "ALSO_OK"
        ]
    );
}

// ----- Lexer errors -----

#[test]
fn lexer_errors_pass_through_without_duplicates() {
    let cases = [
        "let x = $;",
        "let x = a ` b;",
        "let x = 3abc + 1;",
        "let s = \"bad \\q escape\";",
        "let y = x² + 1;",
        "fn f() { let z = #y; z }",
        "let x = a $ b $ c;",
        "let t: tensor[f16; $] = 0;",
    ];
    for src in cases {
        let out = parsed(src);
        assert!(
            out.diagnostics
                .iter()
                .all(|d| matches!(d, Diagnostic::Lex(_))),
            "{src}: {:#?}",
            out.diagnostics
        );
        assert!(!out.diagnostics.is_empty(), "{src}");
    }
    // The tree around the bad spot is still there.
    let out = parsed("let y = x² + 1;");
    assert_eq!(to_sexpr(&out.file), "(file\n  (const y (+ (error) 1)))");
}

#[test]
fn an_unterminated_string_does_not_hide_later_errors() {
    let src = "let s = \"open\nlet t = a < b < c;\n";
    let out = parsed(src);
    let kinds: Vec<_> = out
        .diagnostics
        .iter()
        .map(|d| match d {
            Diagnostic::Lex(_) => "lex",
            Diagnostic::Parse(_) => "parse",
        })
        .collect();
    assert_eq!(kinds, ["lex", "parse", "parse"], "{:#?}", out.diagnostics);
}

// ----- Delimiters -----

#[test]
fn unclosed_delimiters_are_reported_at_the_opener() {
    let found = diags("let y = f(a, b;\nlet z = 1;");
    assert_eq!(found.len(), 1, "{found:?}");
    assert_eq!(found[0].0, "unclosed `(`");
    assert_eq!(found[0].1, "(");
    assert_eq!(found[0].2.as_deref(), Some("add `)` at 1:15"));

    let found = diags("let y = [1, 2\nlet z = 1;");
    assert_eq!(found[0].0, "unclosed `[`");
    assert_eq!(found[0].2.as_deref(), Some("add `]` at 1:14"));

    let found = diags("fn f() {\n    let x = 1;\n");
    assert_eq!(found.len(), 1, "{found:?}");
    assert_eq!(found[0].0, "unclosed `{`");
    assert_eq!(found[0].2.as_deref(), Some("add `}` at 2:15"));
}

#[test]
fn a_mismatched_closer_is_taken_as_the_right_one() {
    let found = diags("let y = f(a];\nlet z = 1;");
    assert_eq!(found.len(), 1, "{found:?}");
    assert_eq!(
        found[0].0,
        "mismatched closing delimiter: expected `)`, found `]`"
    );
    assert_eq!(
        found[0].2.as_deref(),
        Some("the `(` it should close is at 1:10")
    );
}

#[test]
fn an_outer_closer_ends_an_inner_construct() {
    let found = diags("fn f() { g(a }\nfn h() {}");
    assert_eq!(found.len(), 1, "{found:?}");
    assert_eq!(found[0].0, "unclosed `(`");
    let out = parsed("fn f() { g(a }\nfn h() {}");
    assert_eq!(out.file.items.len(), 2);
}

// ----- Nesting limits -----

#[test]
fn ten_thousand_nested_parentheses_are_an_error_not_a_crash() {
    let n = 10_000;
    let src = format!("let x = {}1{};\nlet y = 2;", "(".repeat(n), ")".repeat(n));
    let out = parsed(&src);
    let kinds: Vec<_> = out
        .diagnostics
        .iter()
        .map(|d| match d {
            Diagnostic::Parse(e) => e.kind,
            Diagnostic::Lex(_) => panic!("lexing error"),
        })
        .collect();
    assert_eq!(kinds, [K::NestingTooDeep]);
    // The error points at the first `(` past the limit; what follows still parses.
    assert_eq!(
        out.diagnostics[0].span().start,
        "let x = ".len() + MAX_NESTING as usize
    );
    assert!(to_sexpr(&out.file).ends_with("(const y 2))"));
}

#[test]
fn nesting_up_to_the_limit_is_fine() {
    let n = MAX_NESTING as usize;
    let src = format!("let x = {}1{};", "(".repeat(n), ")".repeat(n));
    assert!(parsed(&src).diagnostics.is_empty());
    let src = format!("let x = {}1{};", "(".repeat(n + 1), ")".repeat(n + 1));
    assert_eq!(parse_error_kinds(&src), [K::NestingTooDeep]);
}

#[test]
fn every_kind_of_nesting_is_limited() {
    let n = 10_000;
    let cases = [
        format!("fn f() {{ {} }}", "{".repeat(n) + &"}".repeat(n)),
        format!("let x = {}1{};", "[".repeat(n), "]".repeat(n)),
        format!("let x = {}x;", "-".repeat(n)),
        format!("let x = {}x;", "!".repeat(n)),
        format!("let x = 2{};", " ** 2".repeat(n)),
        format!("let x = {}1;", "if c { 1 } else ".repeat(n)),
        format!("let x = {}x{};", "f(".repeat(n), ")".repeat(n)),
        format!("let x = {}x{};", "a[".repeat(n), "]".repeat(n)),
        format!("let x = {}1;", "if ".repeat(n)),
        // A full precedence ladder inside every level: the operator loop keeps
        // its levels on the heap, so this costs no more stack than plain calls.
        format!(
            "let x = {}x{};",
            "f(a || a && a == a..a |> a + a * ".repeat(n),
            ")".repeat(n)
        ),
        // These recursed without any bound before leading `..` and the operand
        // of a paren-less `grad` counted as nesting levels. (Each puts ~256
        // errors on one long line, and rendering each scans the line, so they
        // use `n` repetitions, not more.)
        format!("let x = {}L;", "grad ".repeat(n)),
        format!("let x = a{};", " + ..a".repeat(n)),
        format!("let x = a{};", " |> ..a".repeat(n)),
    ];
    for src in &cases {
        let out = parsed(src);
        let deep = out.diagnostics.iter().any(|d| {
            matches!(d, Diagnostic::Parse(e) if matches!(e.kind, K::NestingTooDeep | K::ExpressionTooDeep))
        });
        assert!(deep, "no depth error for {}…", &src[..40]);
    }
}

#[test]
fn a_cut_off_expression_does_not_cascade() {
    // 10,000 calls, each holding a full precedence ladder: 256 calls in, the
    // nesting limit stops the parse; on the way out, the expression is cut off
    // where its tree passes 1024 levels. Once a part is cut off it must no
    // longer count toward the enclosing levels' depth, or every one of them
    // would report it again (this gave 147 errors before the fix).
    let n = 10_000;
    let src = format!(
        "let x = {}x{};",
        "f(a || a && a == a..a |> a + a * ".repeat(n),
        ")".repeat(n)
    );
    // Diagnostics are sorted by position, so the cut-offs (at outer operators)
    // come before the nesting error (deepest in the source).
    let kinds = parse_error_kinds(&src);
    let nesting = kinds.iter().filter(|k| **k == K::NestingTooDeep).count();
    let too_deep = kinds.iter().filter(|k| **k == K::ExpressionTooDeep).count();
    assert_eq!(nesting, 1, "{kinds:?}");
    assert!((1..=2).contains(&too_deep), "{kinds:?}");
    assert_eq!(kinds.len(), nesting + too_deep, "{kinds:?}");
}

#[test]
fn long_flat_chains_are_bounded_by_the_expression_depth() {
    // A chain within the limit parses...
    let terms = MAX_EXPR_DEPTH as usize - 8;
    let src = format!("let x = {}a;", "a + ".repeat(terms - 1));
    assert!(parsed(&src).diagnostics.is_empty());
    // ...and 100,000 terms are one error, not a stack overflow in `Drop`,
    // `to_sexpr` or the span walker.
    for chain in [
        format!("let x = {}a;\nlet y = 1;", "a + ".repeat(100_000)),
        format!("let x = a{};\nlet y = 1;", ".b".repeat(100_000)),
        format!("let x = f{};\nlet y = 1;", "()".repeat(100_000)),
        format!("let x = a{};\nlet y = 1;", "[0]".repeat(100_000)),
        format!("let x = {}1;\nlet y = 1;", "x |> ".repeat(100_000)),
    ] {
        let out = parsed(&chain);
        assert_eq!(
            parse_error_kinds(&chain),
            [K::ExpressionTooDeep],
            "{}…",
            &chain[..30]
        );
        assert!(to_sexpr(&out.file).ends_with("(const y 1))"));
    }
}

// ----- v2 TODOs -----

#[test]
fn struct_literals_are_a_v2_todo() {
    let src = "fn f() {\n    let c = Config { d: 512 };\n    let e = c;\n}\n";
    let found = diags(src);
    assert_eq!(found.len(), 1, "{found:?}");
    assert_eq!(found[0].0, "struct literals are not supported yet");
    assert_eq!(found[0].1, "Config { d: 512 }");
    assert_eq!(found[0].2.as_deref(), Some("use Config(d: 512)"));
    // Parsing continues correctly after it.
    let out = parsed(src);
    assert_eq!(
        to_sexpr(&out.file),
        "(file\n  (fn f ()\n    (block\n      (let c (error))\n      (let e c))))"
    );
    // Other shapes, and the hint for several fields.
    let found = diags("let c = Config { d: 512, heads: 8 };");
    assert_eq!(found[0].2.as_deref(), Some("use Config(d: 512, heads: 8)"));
    assert_eq!(parse_error_kinds("let c = Empty {};"), [K::StructLiteral]);
    // Never in a header, where `x {` starts the body.
    assert!(
        parsed("fn f() { if ready { go(); } while x { } }")
            .diagnostics
            .is_empty()
    );
}

#[test]
fn what_the_page_says_to_write() {
    let out = common::parsed("/fn i( b {\n match e { 6 | m.I | _ \n }");
    assert!(out.has_errors());
}
