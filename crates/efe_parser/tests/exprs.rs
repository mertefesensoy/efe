//! Expressions: precedence, associativity, ranges, calls, `grad`, postfix forms
//! and literals.

mod common;

use common::{diags, expr, expr_with_errors, parse_error_kinds};
use efe_parser::ParseErrorKind as K;

// ----- Precedence: each level against its neighbours -----

#[test]
fn or_is_looser_than_and() {
    assert_eq!(expr("a || b && c"), "(|| a (&& b c))");
    assert_eq!(expr("a && b || c"), "(|| (&& a b) c)");
}

#[test]
fn and_is_looser_than_comparison() {
    assert_eq!(expr("a && b == c"), "(&& a (== b c))");
    assert_eq!(expr("a < b && c >= d"), "(&& (< a b) (>= c d))");
}

#[test]
fn comparison_is_looser_than_range() {
    assert_eq!(expr("a..b == c..d"), "(== (range a b) (range c d))");
    assert_eq!(expr("x < 0..n"), "(< x (range 0 n))");
}

#[test]
fn range_is_looser_than_pipe() {
    assert_eq!(expr("a |> f..b |> g"), "(range (pipe a f) (pipe b g))");
}

#[test]
fn pipe_is_looser_than_bit_or() {
    // Decision 120, D2: the bit operators sit between `|>` and `+ -`.
    assert_eq!(expr("a | b |> f"), "(pipe (| a b) f)");
    assert_eq!(expr("x |> f | g"), "(pipe x (| f g))");
    assert_eq!(expr("a & b |> f"), "(pipe (& a b) f)");
}

#[test]
fn bit_operators_are_tighter_than_range_and_comparison() {
    // As in Rust: `0..n & m` is `0..(n & m)`, and `a & b == c` is
    // `(a & b) == c`, not C's `a & (b == c)`.
    assert_eq!(expr("0..n & m"), "(range 0 (& n m))");
    assert_eq!(expr("a & b == c"), "(== (& a b) c)");
    assert_eq!(expr("a | b < c ^ d"), "(< (| a b) (^ c d))");
    assert_eq!(expr("x >> 4 == 0"), "(== (>> x 4) 0)");
    assert_eq!(expr("a && b | c"), "(&& a (| b c))");
    assert_eq!(expr("a | b || c"), "(|| (| a b) c)");
}

#[test]
fn bit_or_is_looser_than_bit_xor() {
    assert_eq!(expr("a | b ^ c"), "(| a (^ b c))");
    assert_eq!(expr("a ^ b | c"), "(| (^ a b) c)");
}

#[test]
fn bit_xor_is_looser_than_bit_and() {
    assert_eq!(expr("a ^ b & c"), "(^ a (& b c))");
    assert_eq!(expr("a & b ^ c"), "(^ (& a b) c)");
}

#[test]
fn bit_and_is_looser_than_shifts() {
    assert_eq!(expr("a & b << c"), "(& a (<< b c))");
    assert_eq!(expr("a >> b & c"), "(& (>> a b) c)");
}

#[test]
fn shifts_are_looser_than_additive() {
    // Rust's order: `1 << n - 1` is `1 << (n - 1)`.
    assert_eq!(expr("1 << n - 1"), "(<< 1 (- n 1))");
    assert_eq!(expr("a + b >> c"), "(>> (+ a b) c)");
    assert_eq!(expr("x << 2 * k"), "(<< x (* 2 k))");
}

#[test]
fn bit_operators_are_left_associative() {
    assert_eq!(expr("a | b | c"), "(| (| a b) c)");
    assert_eq!(expr("a ^ b ^ c"), "(^ (^ a b) c)");
    assert_eq!(expr("a & b & c"), "(& (& a b) c)");
    assert_eq!(expr("a << b >> c"), "(>> (<< a b) c)");
    // `!` on the left binds tighter than any of them.
    assert_eq!(expr("!a & b"), "(& (not a) b)");
    assert_eq!(expr("a | !b"), "(| a (not b))");
}

#[test]
fn the_full_ladder_in_one_expression() {
    assert_eq!(
        expr("a || b && c == d..e |> f | g ^ h & i << j + k * l"),
        "(|| a (&& b (== c (range d (pipe e (| f (^ g (& h (<< i (+ j (* k l)))))))))))"
    );
}

#[test]
fn a_bit_operator_needs_both_sides() {
    // One error each; `a | |> f` lexes unambiguously (decision 107) and is
    // a missing operand, not a confusion of `|` with `|>`.
    for src in [
        "fn f() { let x = a & ; }",
        "fn f() { let x = | a; }",
        "fn f() { let x = a | |> g; }",
        "fn f() { let x = a << ; }",
    ] {
        let found = diags(src);
        assert_eq!(found.len(), 1, "{src}: {found:?}");
        assert!(
            found[0].0.contains("expected an expression"),
            "{src}: {found:?}"
        );
    }
}

#[test]
fn pipe_is_looser_than_additive() {
    assert_eq!(expr("a + b |> relu"), "(pipe (+ a b) relu)");
    assert_eq!(expr("x |> f + g"), "(pipe x (+ f g))");
}

#[test]
fn additive_is_looser_than_multiplicative() {
    assert_eq!(expr("a + b * c"), "(+ a (* b c))");
    assert_eq!(expr("a * b - c"), "(- (* a b) c)");
    assert_eq!(
        expr("a - b @ c .* d % e / f"),
        "(- a (/ (% (.* (@ b c) d) e) f))"
    );
}

#[test]
fn multiplicative_is_looser_than_prefix() {
    assert_eq!(expr("-a * b"), "(* (neg a) b)");
    assert_eq!(expr("a @ -b"), "(@ a (neg b))");
    assert_eq!(expr("!a && b"), "(&& (not a) b)");
}

#[test]
fn prefix_is_looser_than_power() {
    assert_eq!(expr("-x ** 2"), "(neg (** x 2))");
    assert_eq!(expr("!a ** b"), "(not (** a b))");
}

#[test]
fn power_is_right_associative_and_takes_a_prefixed_right_side() {
    assert_eq!(expr("2 ** 3 ** 2"), "(** 2 (** 3 2))");
    assert_eq!(expr("2 ** -1"), "(** 2 (neg 1))");
    assert_eq!(expr("2 ** -x ** 2"), "(** 2 (neg (** x 2)))");
    assert_eq!(expr("a * b ** c"), "(* a (** b c))");
}

#[test]
fn power_is_looser_than_postfix() {
    assert_eq!(expr("x.w ** f(y)[0]"), "(** (. x w) (index (call f y) 0))");
    assert_eq!(expr("-f(x).y"), "(neg (. (call f x) y))");
}

#[test]
fn left_associative_levels() {
    assert_eq!(expr("a - b - c"), "(- (- a b) c)");
    assert_eq!(expr("a / b * c"), "(* (/ a b) c)");
    assert_eq!(expr("a || b || c"), "(|| (|| a b) c)");
    assert_eq!(expr("a && b && c"), "(&& (&& a b) c)");
    assert_eq!(expr("x |> f |> g"), "(pipe (pipe x f) g)");
}

#[test]
fn spec_examples() {
    assert_eq!(expr("a + b |> relu"), "(pipe (+ a b) relu)");
    assert_eq!(expr("x |> f == y"), "(== (pipe x f) y)");
    assert_eq!(expr("x @ W₁ + b |> relu"), "(pipe (+ (@ x W₁) b) relu)");
    assert_eq!(expr("-x ** 2"), "(neg (** x 2))");
    assert_eq!(expr("2 ** 3 ** 2"), "(** 2 (** 3 2))");
    assert_eq!(expr("2 ** -1"), "(** 2 (neg 1))");
}

#[test]
fn parentheses_override_precedence_and_are_kept() {
    assert_eq!(expr("(a + b) * c"), "(* (paren (+ a b)) c)");
    assert_eq!(expr("(a < b) < c"), "(< (paren (< a b)) c)");
    assert_eq!(expr("((x))"), "(paren (paren x))");
}

// ----- Non-associative levels -----

#[test]
fn chained_comparison_is_one_error_with_a_hint() {
    let (tree, d) = expr_with_errors("a < b < c");
    assert_eq!(tree, "(error)");
    assert_eq!(d.len(), 1);
    assert_eq!(d[0].message(), "comparison operators cannot be chained");
    assert_eq!(d[0].hint().as_deref(), Some("use a < b && b < c"));

    // The hint uses the real operands and operators.
    let found = diags("let ok = x == y <= z;");
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].1, "<=");
    assert_eq!(found[0].2.as_deref(), Some("use x == y && y <= z"));

    // A longer chain is still one error, and what follows still parses.
    assert_eq!(
        parse_error_kinds("let c = a < b < c < d;\nlet d = 1;"),
        [K::ChainedComparison]
    );
}

#[test]
fn chained_comparison_hint_falls_back_for_long_operands() {
    let found = diags("let c = a < some_rather_long_function_name(with, several, args) < c;");
    assert_eq!(found[0].2.as_deref(), Some("use a < b && b < c"));
}

#[test]
fn chained_range_is_one_error_with_a_hint() {
    let (tree, d) = expr_with_errors("a..b..c");
    assert_eq!(tree, "(error)");
    assert_eq!(d.len(), 1);
    assert_eq!(d[0].message(), "range operators cannot be chained");
    assert_eq!(
        d[0].hint().as_deref(),
        Some("a range has one `..`, as in `start..end`")
    );
    assert_eq!(parse_error_kinds("let r = ..a..b;"), [K::ChainedRange]);
}

// ----- Ranges -----

#[test]
fn open_ranges_in_index_position() {
    assert_eq!(expr("x[.., 0]"), "(index x (range () ()) 0)");
    assert_eq!(expr("x[1..]"), "(index x (range 1 ()))");
    assert_eq!(expr("x[..n]"), "(index x (range () n))");
    assert_eq!(expr("x[a..b]"), "(index x (range a b))");
    assert_eq!(
        expr("x[..n - 1, 1..]"),
        "(index x (range () (- n 1)) (range 1 ()))"
    );
}

#[test]
fn ranges_as_values() {
    assert_eq!(expr("0..n"), "(range 0 n)");
    assert_eq!(expr(".."), "(range () ())");
    assert_eq!(expr("..-1"), "(range () (neg 1))");
}

#[test]
fn a_range_inside_a_tighter_operator_needs_parentheses() {
    let (_, d) = expr_with_errors("a + ..b");
    assert_eq!(d.len(), 1);
    assert!(d[0].hint().unwrap().contains("parentheses"));
    assert_eq!(expr("a + (..b)"), "(+ a (paren (range () b)))");
}

// ----- Calls -----

#[test]
fn calls_with_positional_and_named_arguments() {
    assert_eq!(expr("f()"), "(call f)");
    assert_eq!(expr("f(a, b, key: v)"), "(call f a b (key: v))");
    assert_eq!(
        expr("Config(d: 512, heads: 8)"),
        "(call Config (d: 512) (heads: 8))"
    );
    assert_eq!(expr("f(a,)"), "(call f a)");
    assert_eq!(expr("f(x)(y)"), "(call (call f x) y)");
    assert_eq!(
        expr("m.forward(x, mask: m)"),
        "(call (. m forward) x (mask: m))"
    );
}

#[test]
fn positional_after_named_is_an_error_but_the_call_is_kept() {
    let (tree, d) = expr_with_errors("f(a, key: v, b)");
    assert_eq!(tree, "(call f a (key: v) b)");
    assert_eq!(d.len(), 1);
    assert_eq!(d[0].message(), "positional argument after a named argument");
    let found = diags("let y = f(k: 1, x, y);");
    assert_eq!(found.len(), 1, "reported once per call: {found:?}");
    assert_eq!(found[0].1, "x");
}

#[test]
fn equals_instead_of_colon_in_an_argument_gets_a_hint() {
    let found = diags("let y = f(key = 1);");
    assert_eq!(found.len(), 1);
    assert!(
        found[0]
            .2
            .as_deref()
            .unwrap()
            .contains("named arguments use `:`")
    );
}

// ----- grad -----

#[test]
fn grad_valid() {
    assert_eq!(expr("grad(loss, wrt: θ)"), "(grad loss (wrt: θ))");
    assert_eq!(
        expr("grad(f(x) ** 2, wrt: x.w)"),
        "(grad (** (call f x) 2) (wrt: (. x w)))"
    );
}

#[test]
fn grad_without_wrt() {
    let (tree, d) = expr_with_errors("grad(loss)");
    assert_eq!(tree, "(error)");
    assert_eq!(d.len(), 1);
    assert_eq!(d[0].message(), "`grad` needs a `wrt:` argument");
    assert_eq!(d[0].hint().as_deref(), Some("write `grad(expr, wrt: x)`"));
}

#[test]
fn grad_with_two_positional_arguments() {
    let (tree, d) = expr_with_errors("grad(loss, θ)");
    assert_eq!(tree, "(error)");
    assert_eq!(d.len(), 1);
    assert_eq!(
        d[0].message(),
        "`grad` takes exactly one positional argument"
    );
    assert_eq!(d[0].hint().as_deref(), Some("write `grad(expr, wrt: x)`"));
}

#[test]
fn grad_other_mistakes() {
    assert_eq!(
        parse_error_kinds("let g = grad(L, of: x);"),
        [K::GradExtraNamed]
    );
    assert_eq!(
        parse_error_kinds("let g = grad(L, wrt: x, wrt: y);"),
        [K::GradExtraNamed]
    );
    assert_eq!(parse_error_kinds("let g = grad();"), [K::GradPositional]);
    // The old sketch syntax `grad L`: one error, and the operand is taken along.
    let found = diags("let g = grad L;\nlet h = 1;");
    assert_eq!(found.len(), 1, "{found:?}");
    assert_eq!(found[0].0, "expected `(` after `grad`, found an identifier");
}

// ----- Postfix forms and primaries -----

#[test]
fn index_field_and_arrays() {
    assert_eq!(expr("x[i, j]"), "(index x i j)");
    assert_eq!(expr("x.T.shape[0]"), "(index (. (. x T) shape) 0)");
    assert_eq!(expr("[a, b, c]"), "(array a b c)");
    assert_eq!(expr("[[1, 2], [3, 4]]"), "(array (array 1 2) (array 3 4))");
    assert_eq!(expr("[]"), "(array)");
    assert_eq!(expr("[x,]"), "(array x)");
}

#[test]
fn map_literals() {
    // Stage G3c (decision 200): the first entry decides, from the tokens.
    assert_eq!(expr("[\"a\": 1, \"b\": 2]"), "(map \"a\" 1 \"b\" 2)");
    assert_eq!(expr("[:]"), "(map)");
    assert_eq!(expr("[k: v,]"), "(map k v)");
    assert_eq!(expr("[f(x: 1): [2]]"), "(map (call f (x: 1)) (array 2))");
    assert_eq!(expr("[[1]: [\"a\": 1]]"), "(map (array 1) (map \"a\" 1))");
    // A map's entry without `:`, and a list's item with one.
    let (_, found) = expr_with_errors("[\"a\": 1, 2]");
    assert_eq!(found.len(), 1, "{found:?}");
    assert_eq!(found[0].message(), "expected `:` and a value, found `]`");
    let (_, found) = expr_with_errors("[1, \"a\": 2]");
    assert_eq!(found.len(), 1, "{found:?}");
    // A missing `:` before the end of the text: the error value stays
    // inside the map (found by the fuzzer).
    let (_, found) = expr_with_errors("[k: v, m(x) ");
    assert!(!found.is_empty(), "{found:?}");
}

#[test]
fn literals_keep_the_lexer_payload() {
    assert_eq!(expr("1_000"), "1_000");
    assert_eq!(expr("8_i4"), "8_i4");
    assert_eq!(expr("2.5e-3_bf16"), "2.5e-3_bf16");
    assert_eq!(expr(r#""a\tb""#), r#""a\tb""#);
    assert_eq!(expr("true && !false"), "(&& true (not false))");
}

#[test]
fn block_and_if_expressions() {
    assert_eq!(expr("{ 1 }"), "(block 1)");
    assert_eq!(expr("if c { 1 } else { 2 }"), "(if c (block 1) (block 2))");
    assert_eq!(
        expr("if a { 1 } else if b { 2 } else { 3 }"),
        "(if a (block 1) (if b (block 2) (block 3)))"
    );
    assert_eq!(
        expr("if c { a } else { b } + 1"),
        "(+ (if c (block a) (block b)) 1)"
    );
}

#[test]
fn numeric_fields_are_errors() {
    // `x.0` lexes as `x . 0`; `x.0.1` lexes as `x . 0.1`. Both are one error.
    for src in ["let y = x.0;", "let y = x.0.1;"] {
        let found = diags(src);
        assert_eq!(found.len(), 1, "{src}: {found:?}");
        assert_eq!(found[0].0, "numeric fields are not supported");
        assert_eq!(found[0].1, &src[8..src.len() - 1]);
    }
    let (tree, _) = expr_with_errors("x.0 + 1");
    assert_eq!(tree, "(+ (error) 1)");
}

#[test]
fn fields_on_literals_are_errors() {
    assert_eq!(parse_error_kinds("let y = 1.0.abs;"), [K::FieldOnLiteral]);
    assert_eq!(parse_error_kinds("let y = \"s\".len;"), [K::FieldOnLiteral]);
    assert_eq!(expr("(1.0).abs"), "(. (paren 1.0) abs)");
}

#[test]
fn tuples_and_empty_parentheses_are_errors() {
    assert_eq!(parse_error_kinds("let t = (a, b);"), [K::Tuple]);
    let (tree, _) = expr_with_errors("(a, b)");
    assert_eq!(tree, "(error)");
    let found = diags("let t = ();");
    assert_eq!(found.len(), 1);
    assert!(found[0].2.as_deref().unwrap().contains("no empty value"));
}

#[test]
fn a_stray_operator_is_one_error() {
    let (tree, d) = expr_with_errors("a * * b");
    assert_eq!(d.len(), 1);
    assert_eq!(tree, "(* a (error))");
    let found = diags("let y = || x;");
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].2.as_deref(), Some("closures are not supported"));
    // The lone `|` and `&` hints the lexer gave before G1b, now the parser's.
    let found = diags("let y = |x| x + 1;");
    assert_eq!(found[0].2.as_deref(), Some("closures are not supported"));
    let found = diags("let y = &x;");
    assert_eq!(found.len(), 1);
    assert_eq!(
        found[0].2.as_deref(),
        Some("there are no references: values are passed as they are")
    );
}

#[test]
fn newline_before_call_or_index_starts_a_new_statement() {
    // Without the `;`, `[a, b]` on the next line is not an index of `f(x)`.
    let src = "fn t() {\n    let y = f(x)\n    [a, b] |> g;\n}\n";
    let found = diags(src);
    assert_eq!(found.len(), 1, "{found:?}");
    assert_eq!(found[0].0, "expected `;`");
    // But operators and `.` at a line start continue the expression.
    assert_eq!(
        common::body("let h = x\n    |> norm\n    .T;"),
        "(block\n      (let h (pipe x (. norm T))))"
    );
}

// ----- `f"…"` strings (Stage G1c, decisions 110, 112 and 123) -----

#[test]
fn an_fstring_is_text_and_holes() {
    assert_eq!(
        expr(r#"f"step {i} loss {l:.3}""#),
        r#"(fstr "step " (hole i) " loss " (hole l :.3))"#
    );
    assert_eq!(
        expr(r#"f"{mean(softmax(x, axis: 1)):.3}""#),
        "(fstr (hole (call mean (call softmax x (axis: 1))) :.3))"
    );
    assert_eq!(
        expr(r#"f"{{lit}} {a + b * 2} {x[1..]}{y.z}""#),
        r#"(fstr "{{lit}} " (hole (+ a (* b 2))) " " (hole (index x (range 1 ()))) (hole (. y z)))"#
    );
    assert_eq!(expr(r#"f"""#), "(fstr)");
    assert_eq!(
        expr(r#"f"{if c { 1 } else { 2 }:>3}""#),
        "(fstr (hole (if c (block 1) (block 2)) :>3))"
    );
    // An f-string is a value like any other.
    assert_eq!(
        expr(r#"s + f"{n}" + "!""#),
        r#"(+ (+ s (fstr (hole n))) "!")"#
    );
}

#[test]
fn a_hole_holds_one_expression() {
    let found = diags(r#"fn f() { let s = f"{a b}"; }"#);
    assert_eq!(found.len(), 1, "{found:?}");
    assert_eq!(
        found[0].0,
        "expected `}` after the value, found an identifier"
    );
    assert_eq!(found[0].1, "b");
    assert_eq!(found[0].2.as_deref(), Some("a hole holds one expression"));
    // An expression's own error inside a hole is placed in the source.
    let found = diags(r#"fn f() { let s = f"{a + }"; }"#);
    assert_eq!(found.len(), 1, "{found:?}");
    assert!(found[0].0.contains("expected an expression"), "{found:?}");
}

/// The placeholder for a value that is missing lies inside the hole. `diags` checks that
/// each child lies inside its parent and that the parts of the string don't overlap.
#[test]
fn a_hole_without_a_value_keeps_its_place() {
    // Found by the fuzzing. Only a comment is no value, and the lexer says so.
    for (src, holes) in [
        (r#"fn s({f"{//}""#, 1),
        (r#"fn f() { let s = f"{//x}"; }"#, 1),
        (r#"fn f() { let s = f"ab{  // x}"; }"#, 1),
        (r#"fn f() { let s = f"{//a} {//b}"; }"#, 2),
    ] {
        let found = diags(src);
        let empty = found.iter().filter(|d| d.0 == "`{}` holds no value");
        assert_eq!(empty.count(), holes, "{src}: {found:?}");
    }
    // A hole that starts with something that no value starts with, or that has only a doc comment.
    for hole in [";", ",", ")", "]", "let x", "return", "else", "///x"] {
        let src = format!("fn f() {{ let s = f\"ab{{{hole}}}\"; }}");
        let found = diags(&src);
        assert!(
            found.iter().any(|d| d.0.contains("expected an expression")),
            "{src}: {found:?}"
        );
    }
}

/// The placeholder for a missing value stands exactly where its hole's text begins.
#[test]
fn a_missing_value_begins_where_its_hole_begins() {
    use efe_parser::{ExprKind, InterpPart, ItemKind, Span};
    for (src, at) in [
        ("let s = f\"ab{;}\";", 13),
        ("let s = f\"{x} {let y}\";", 15),
        ("let s = f\"ab{///x}\";", 13),
        ("\u{FEFF}let s = f\"\u{e9}{)}\";", 16),
    ] {
        let out = common::parsed(src);
        let ItemKind::Const(decl) = &out.file.items[0].kind else {
            panic!("{src:?}")
        };
        let ExprKind::Interp(parts) = &decl.value.kind else {
            panic!("{src:?}")
        };
        let Some(InterpPart::Hole { expr, .. }) = parts.last() else {
            panic!("{src:?}")
        };
        assert_eq!(expr.span, Span::new(at, at), "{src:?}");
    }
}

/// Before, Efe skipped a byte order mark at the start of a hole and accepted the program.
#[test]
fn a_hole_may_not_start_with_a_byte_order_mark() {
    for hole in ["\u{FEFF}x", " \u{FEFF}x", "x} {\u{FEFF}x"] {
        let src = format!("fn f(x: i64) {{ print(f\"{{{hole}}}\"); }}");
        let found = diags(&src);
        assert_eq!(found.len(), 1, "{src:?}: {found:?}");
        assert_eq!(found[0].1, "\u{FEFF}", "{src:?}");
        assert!(
            found[0].2.as_ref().unwrap().contains("byte order mark"),
            "{src:?}: {found:?}"
        );
    }
    // At the start of the file it is allowed.
    assert!(diags("\u{FEFF}fn f(x: i64) { print(f\"{x}\"); }").is_empty());
    // The parser reads a hole as the lexer does, also in tokens that somebody made by hand.
    let src = "let s = f\"{\u{FEFF}x}\";";
    let mut tokens = efe_lexer::lex(src).tokens;
    let string = tokens
        .iter_mut()
        .find(|t| t.kind == efe_lexer::TokenKind::Error)
        .expect("the string");
    string.kind = efe_lexer::TokenKind::FStr(&src[10..src.len() - 2]);
    let tree = efe_parser::to_sexpr(&efe_parser::parse_tokens(src, &tokens).file);
    assert!(tree.contains("(error)"), "{tree}");
}

#[test]
fn a_hole_counts_toward_the_nesting_limit() {
    // 255 parentheses, then the f-string: the hole is the 256th level, so
    // the parentheses inside it go past the limit.
    let deep = format!("{}f\"{{(x)}}\"{}", "(".repeat(255), ")".repeat(255));
    assert!(parse_error_kinds(&format!("let y = {deep};")).contains(&K::NestingTooDeep));
    let fits = format!("{}f\"{{x}}\"{}", "(".repeat(254), ")".repeat(254));
    assert!(parse_error_kinds(&format!("let y = {fits};")).is_empty());
}
