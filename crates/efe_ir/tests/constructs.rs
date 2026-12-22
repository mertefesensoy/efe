//! One small program per construct, each with its golden IR: every
//! `tests/programs/NAME.efe` lowers to `tests/programs/NAME.ir`.
//!
//! To update one after an intended change, predict the diff, run
//! `EFE_BLESS=1 cargo test -p efe_ir --test constructs`, and compare.

mod common;

use common::{PROGRAMS, golden, ir, root};

#[test]
fn every_construct_lowers_to_its_golden_ir() {
    let dir = root().join("crates/efe_ir/tests/programs");
    let mut found: Vec<String> = std::fs::read_dir(&dir)
        .expect("read tests/programs")
        .filter_map(Result::ok)
        .filter_map(|e| {
            let p = e.path();
            if p.extension()? != "efe" {
                return None;
            }
            Some(p.file_stem()?.to_string_lossy().into_owned())
        })
        .collect();
    found.sort();
    assert_eq!(found, PROGRAMS, "update PROGRAMS to match tests/programs");
    for name in PROGRAMS {
        let src = std::fs::read_to_string(dir.join(format!("{name}.efe")))
            .expect("read a program")
            .replace("\r\n", "\n");
        golden(&dir.join(format!("{name}.ir")), &ir(&src));
    }
}

/// The programs of several files (`tests/modules/app.efe` and what it
/// imports) print one golden, labelled by module. `efe_cli` checks that `efe
/// ir` prints the same, from any directory and with CRLF files.
#[test]
fn the_module_program_lowers_to_its_golden_ir() {
    let (_, _, text) = common::module_program();
    golden(&root().join("crates/efe_ir/tests/modules/app.ir"), &text);
}

/// The text of program `name`'s function `f`, from the header to its `}`.
fn function(name: &str, f: &str) -> String {
    let src =
        std::fs::read_to_string(root().join(format!("crates/efe_ir/tests/programs/{name}.efe")))
            .expect("read a program")
            .replace("\r\n", "\n");
    let text = ir(&src);
    // A layer's method is `Lin::forward` (decision 250).
    // A function with size, rank or type variables declares them in
    // brackets before its parameters (decision 242).
    let start = text
        .find(&format!("fn @{f}("))
        .or_else(|| text.find(&format!("fn @{f}[")))
        .unwrap_or_else(|| panic!("no function {f}"));
    let end = text[start..]
        .find("\n}\n")
        .map_or(text.len(), |e| start + e + 3);
    text[start..end].to_owned()
}

// A few properties checked directly, so they don't rest on the snapshots
// alone.

#[test]
fn a_scalar_and_short_circuits_into_an_if() {
    let f = function("short_circuit", "logic");
    // `c && d`: `d` only runs in the `then` region; the `else` gives false.
    assert!(f.contains("%0 = if %c : bool"), "{f}");
    assert!(f.contains("const false : bool"), "{f}");
    // A tensor is elementwise; an unknown rank decides at runtime.
    assert!(f.contains("= or %m, %m : tensor[bool; 3]"), "{f}");
    assert!(f.contains("= and_then %u"), "{f}");
    // The right side of a scalar `||` whose rank isn't known is checked.
    assert!(f.contains("check"), "{f}");
}

#[test]
fn sizes_are_read_from_their_arguments() {
    let f = function("sizes", "sizes");
    assert!(f.contains("dim %x, 0 : i64"), "{f}");
    assert!(f.contains("dim %x, 1 : i64"), "{f}");
    assert!(f.contains("dim %x, -1 : i64"), "{f}");
    // `M` through `o.p.a`.
    assert!(f.contains("field %o.p : @Pair[M]"), "{f}");
    let f = function("sizes", "Lin::forward");
    assert!(f.contains("field %self.W : tensor[f32; I, O]"), "{f}");
    // `N` takes its context's type: `f32` beside a float; converted by
    // `f32(N)`, nothing determines it, so it is weak.
    let f = function("sizes", "scale");
    assert!(f.contains("dim %x, 0 : f32"), "{f}");
    assert!(f.contains("dim %x, 0 : {integer}"), "{f}");
}

#[test]
fn a_construction_reads_its_sizes_from_the_members_given() {
    let f = function("layers", "build");
    // `O` comes from the given `W`, for the initializers of `b` and `m`.
    assert!(f.contains("dim %w, 1 : i64"), "{f}");
    assert!(f.contains("call @Lin::init::b("), "{f}");
    // `Sq(W: q)` gives `W`, so its initializer doesn't run.
    assert!(!f.contains("call @Sq::init::W("), "{f}");
    assert!(!f.contains("dim.unbound"), "{f}");
}

#[test]
fn a_layer_size_is_read_through_a_struct_member() {
    // `K` is `Box`'s `N`, carried by `self.b.v`.
    let f = function("sizes", "Holder::size");
    assert!(f.contains("field %self.b : @Box[K]"), "{f}");
    assert!(f.contains("field %0.v : tensor[f32; K]"), "{f}");
    assert!(f.contains("dim %1, 0"), "{f}");
}

/// `dim.unbound` is a backstop: no program that checks clean needs it
/// (decision 80; every test helper asserts it). Lowering a file the checker
/// rejects shows it, since lowering never panics and does what it can.
#[test]
fn a_size_with_no_source_is_a_runtime_backstop() {
    let src = "struct Twice[N] { x: tensor[f32; 2 * N]; }\nfn half(t: Twice[M]) -> i64 { M }\n";
    let parsed = efe_parser::parse(src);
    let resolved = efe_resolve::resolve(src, &parsed.file);
    let checked = efe_check::check(src, &parsed.file, &resolved);
    assert_eq!(
        checked.diagnostics[0].message,
        "the size `N` only appears inside arithmetic (`2 * N`), so no `Twice` can tell what it is"
    );
    let module = efe_ir::lower(src, &parsed.file, &resolved, &checked);
    assert!(efe_ir::verify(&module).is_empty());
    let text = efe_ir::print(&module, src);
    assert!(text.contains("%0 = dim.unbound M : i64"), "{text}");
}

#[test]
fn a_weak_literal_has_a_weak_element_type() {
    // `u * 2.5` beside an untyped value: the literal takes its type when the
    // program runs (C4), and the IR says of which kind (decision 136);
    // `unknown` (and `_` for an element type) stays for what nothing knows,
    // as the untyped `u`. A literal a context types keeps that type.
    let src = "fn f(u, x: tensor[f32; 4]) -> tensor[f32; 4] {\n    let a = u * 2.5;\n    print(7);\n    x * 2.0\n}\n";
    let text = ir(src);
    assert!(text.contains("const 2.5 : {float}"), "{text}");
    assert!(text.contains("const 7 : {integer}"), "{text}");
    assert!(text.contains("fn @f(%u: unknown,"), "{text}");
    assert!(text.contains("const 2.0 : f32"), "{text}");
}

#[test]
fn assignment_evaluates_the_value_first() {
    let f = function("places", "update");
    // `q.a[0, 1] = 3.0`: the value, the indices, then the read and the writes.
    let after = &f[f.find("const 3.0").expect("the value")..];
    // The indices are weak literals: no context types them (C4).
    let index = after.find("const 0 : {integer}").expect("an index");
    let read = after.find("local.get $q").expect("the read");
    let write = after.find("index_set").expect("the write");
    assert!(index < read && read < write, "{f}");
}

#[test]
fn only_a_function_with_grad_has_a_tape() {
    let src = std::fs::read_to_string(root().join("crates/efe_ir/tests/programs/grad.efe"))
        .expect("read a program");
    let m = common::lowered(&src);
    let taped: Vec<&str> = m
        .functions
        .iter()
        .filter(|f| f.tape)
        .map(|f| f.name.as_str())
        .collect();
    assert_eq!(taped, ["step"]);
}

#[test]
fn constants_are_ordered_by_dependency_then_source() {
    let src = std::fs::read_to_string(root().join("crates/efe_ir/tests/programs/constants.efe"))
        .expect("read a program");
    let m = common::lowered(&src);
    let order: Vec<&str> = m.globals.iter().map(|g| g.name.as_str()).collect();
    assert_eq!(order, ["B", "A", "EPS", "D", "W"]);
    let untyped: Vec<&str> = m
        .globals
        .iter()
        .filter(|g| g.untyped)
        .map(|g| g.name.as_str())
        .collect();
    assert_eq!(untyped, ["B", "A", "EPS"]);
    // An untyped constant is weak, of its kind (decision 136): computed as
    // an `f64` (or an integer) and converted at each use.
    let text = efe_ir::print(&m, &src);
    assert!(text.contains("global @EPS: {float} untyped"), "{text}");
}

/// Decision 111: a `check` names its reason, by a name that reads back to
/// it, and every golden prints each reason it uses that way.
#[test]
fn check_reasons_have_distinct_names_that_read_back() {
    use efe_ir::CheckReason;
    let mut names: Vec<&str> = CheckReason::ALL.iter().map(|r| r.name()).collect();
    for r in CheckReason::ALL {
        assert_eq!(CheckReason::from_name(r.name()), Some(r));
    }
    names.sort_unstable();
    names.dedup();
    assert_eq!(names.len(), CheckReason::ALL.len());
    assert_eq!(CheckReason::from_name("annotations"), None);
    let dir = root().join("crates/efe_ir/tests/programs");
    let mut seen = Vec::new();
    for name in PROGRAMS {
        let text = std::fs::read_to_string(dir.join(format!("{name}.ir"))).expect("read a golden");
        // A `check` of type `()` prints without `%n =` (`check %1, dropped_tail`).
        let checks = text
            .lines()
            .filter(|l| l.contains(" = check ") || l.trim_start().starts_with("check "));
        for line in checks {
            let reason = line
                .split(", ")
                .nth(1)
                .and_then(|rest| rest.split(' ').next())
                .expect("a check names its reason");
            seen.push(CheckReason::from_name(reason).expect("a known reason"));
        }
    }
    for r in CheckReason::ALL {
        assert!(seen.contains(&r), "no golden prints `{}`", r.name());
    }
}

/// Decision 111: a string constant is printed as a source literal, which
/// reads back to the same text through the lexer.
#[test]
fn string_constants_read_back_through_the_lexer() {
    let src = "fn f() -> str {\n    \"a\\tb \\\"c\\\" \\\\ \\u{200B} \\u{7} Ş\"\n}\n";
    let text = ir(src);
    let line = text
        .lines()
        .find(|l| l.contains("= const \""))
        .expect("a string constant");
    let start = line.find('"').expect("an opening quote");
    let end = line.rfind("\" : str").expect("a closing quote");
    let raw = &line[start + 1..end];
    assert_eq!(raw, r#"a\tb \"c\" \\ \u{200b} \u{7} Ş"#);
    assert_eq!(efe_lexer::unescape(raw), "a\tb \"c\" \\ \u{200B} \u{7} Ş");
}

/// The `for` headers' variable types in function `f` of `text`, in order:
/// `for %3 : str in %2 {` gives `str`.
fn loop_types(text: &str, f: &str) -> Vec<String> {
    let start = text
        .find(&format!("fn @{f}("))
        .or_else(|| text.find(&format!("fn @{f}[")))
        .unwrap_or_else(|| panic!("no function {f}"));
    let end = text[start..]
        .find("\n}\n")
        .map_or(text.len(), |e| start + e);
    text[start..end]
        .lines()
        .filter_map(|line| {
            let rest = line.trim_start().strip_prefix("for %")?;
            let (_, rest) = rest.split_once(" : ")?;
            let (ty, _) = rest.split_once(" in ")?;
            Some(ty.to_owned())
        })
        .collect()
}

/// Decision 244: a loop variable has the type the checker gives it. Before
/// it, lowering typed the variable of every loop over a list as `i64`.
#[test]
fn every_loop_form_types_its_variable() {
    let src = "\
struct Point { x: i64; y: i64; }

fn count[type T](xs: list[T]) -> i64 {
    let mut n = 0;
    for x in xs {
        n = n + 1;
    }
    n
}

fn main() {
    let words: list[str] = [\"a\", \"b\"];
    for w in words {
        print(w);
    }
    let nested: list[list[i64]] = [[1, 2], [3]];
    for row in nested {
        for v in row {
            print(v);
        }
    }
    let raw: list[u8] = bytes_to_list(bytes(\"hi\"));
    for b in raw {
        print(b);
    }
    let by_name = [\"a\": 1, \"b\": 2];
    for k in keys(by_name) {
        print(k);
    }
    let by_point = [Point(x: 1, y: 2): \"p\"];
    for p in keys(by_point) {
        print(p.x);
    }
    let n: u8 = 3;
    for i in 0..n {
        print(i);
    }
    print(count(words));
}
";
    let text = ir(src);
    // A list of a type parameter, inside the generic.
    assert_eq!(loop_types(&text, "count"), ["T"], "{text}");
    assert_eq!(
        loop_types(&text, "main"),
        [
            "str",       // list[str]
            "list[i64]", // the outer loop of nested lists
            "i64",       // the inner loop, over one row
            "u8",        // list[u8]
            "str",       // keys of a map with string keys
            "@Point",    // keys of a map with struct keys (decision 248)
            "u8",        // 0..n with n: u8
        ],
        "{text}"
    );
}

/// Decision 252 (a): a match arm's bindings have the matched value's type
/// arguments. Before it, they kept the enum's own type variable (`T` of
/// `Option`), which names nothing in the function that matches.
#[test]
fn match_bindings_take_the_matched_value_s_types() {
    let src = "\
enum Tree[type T] { Node(items: list[T], next: Tree[T]), Leaf }

fn main() {
    let l: list[i64] = [1, 2];
    let xs = Option.Some(v: l);
    match xs { Option.Some(v) => print(v), Option.None => print(\"none\") }
    let r: Result[str, i64] = Result.Ok(v: \"ok\");
    match r { Result.Ok(v) => print(v), Result.Err(e) => print(e) }
    let names: list[str] = [\"a\"];
    let t = Tree.Node(items: names, next: Tree.Leaf);
    match t { Tree.Node(items, next) => print(items, next), Tree.Leaf => print(\"leaf\") }
    print(first(xs), same(xs));
}

fn first[type K](o: Option[list[K]]) -> Option[K] {
    match o { Option.Some(v) => Option.Some(v: v[0]), Option.None => Option.None }
}

fn same[type T](o: Option[list[T]]) -> i64 {
    match o { Option.Some(v) => len(v), Option.None => 0 }
}

fn dynamic(u) {
    match u { Option.Some(v) => print(v), Option.None => print(\"none\") }
}
";
    let m = common::lowered(src);
    let text = efe_ir::print(&m, src);
    // The types of every arm's bindings in function `f`, in text order.
    let binds = |f: &str| -> Vec<String> {
        let f = m.function(m.function_named(f).expect("the function"));
        let mut out = Vec::new();
        for op in &f.body.ops {
            if let efe_ir::OpKind::Match { arms, .. } = &op.kind {
                for (_, v) in arms.iter().flat_map(|a| &a.binds) {
                    out.push(ty_name(&m, &f.values[v.0 as usize]));
                }
            }
        }
        out
    };
    assert_eq!(
        binds("main"),
        ["list[i64]", "str", "i64", "list[str]", "Tree[str]"],
        "{text}"
    );
    // The caller's own variable stays, whatever the enum calls its own.
    assert_eq!(binds("first"), ["list[K]"], "{text}");
    assert_eq!(binds("same"), ["list[T]"], "{text}");
    // Nothing says what an untyped value carries.
    assert_eq!(binds("dynamic"), ["unknown"], "{text}");
    // `same`'s `T` is its own parameter, not `Option`'s.
    let same = m.function(m.function_named("same").expect("the function"));
    let efe_ir::OpKind::Match { arms, .. } = &same.body.ops[0].kind else {
        panic!("{text}")
    };
    let (_, v) = arms[0].binds[0];
    assert_eq!(
        same.values[v.0 as usize].list_elem(),
        Some(&efe_check::ty::Ty::Param(same.type_params[0])),
        "{text}"
    );
}

/// A type as the checker's messages write it, for tests of the types in
/// memory rather than of their IR spelling.
fn ty_name(m: &efe_ir::Module, ty: &efe_check::ty::Ty) -> String {
    struct Names<'m>(&'m efe_ir::Module);
    impl efe_check::ty::Names for Names<'_> {
        fn def_name(&self, def: efe_resolve::DefId) -> String {
            self.0.def_name(def).to_owned()
        }
        fn var_text(&self, _: u32) -> String {
            "?".to_owned()
        }
    }
    efe_check::ty::ty_text(ty, &Names(m))
}

/// Decision 252 (b): what the checker inferred for one call and left open,
/// and a callee's own variables, are unknown in the caller. Before it, the
/// first three printed `_` or `_ + 1` for a size that only inference knew,
/// and the rest the callee's own `N`, `S` and `E`.
#[test]
fn a_callee_s_open_variables_are_unknown_in_the_caller() {
    let src = "\
fn sized(xs: list[tensor[f32; N]], y: tensor[f32; N]) -> i64 { len(xs) }
fn grown(o: Option[tensor[f32; N + 1]], y: tensor[f32; N]) -> i64 { N }
fn ranked(xs: list[tensor[f32; ..S]], y: tensor[f32; ..S]) -> i64 { len(xs) }
fn typed(xs: list[tensor[E; 2]], y: tensor[E; 2]) -> i64 { len(xs) }

fn main() {
    let open = [];
    print(sized(open, ones(3)));
    print(grown(Option.None, ones(3)));
    let none = Option.None;
    print(grown(none, ones(3)));
    direct(ones(3), ones(2));
}

fn direct(y: tensor[f32; _], z: tensor[_; 2]) {
    print(sized([], y), ranked([], y), typed([], z));
}
";
    let m = common::lowered(src);
    let text = efe_ir::print(&m, src);
    let made = |f: &str| -> Vec<String> {
        let f = m.function(m.function_named(f).expect("the function"));
        f.body
            .ops
            .iter()
            .filter(|op| {
                matches!(
                    op.kind,
                    efe_ir::OpKind::ListNew(_) | efe_ir::OpKind::EnumNew { .. }
                )
            })
            .map(|op| {
                // In memory, not only in the text: no size but `_`.
                assert!(
                    !format!("{:?}", op.ty).contains("Fresh"),
                    "{:?}\n{text}",
                    op.ty
                );
                ty_name(&m, &op.ty)
            })
            .collect()
    };
    assert_eq!(
        made("main"),
        [
            "list[tensor[f32; _]]",
            "Option[tensor[f32; _]]",
            "Option[tensor[f32; _]]"
        ],
        "{text}"
    );
    assert_eq!(
        made("direct"),
        [
            "list[tensor[f32; _]]",
            "list[tensor[f32]]",
            "list[tensor[_; 2]]"
        ],
        "{text}"
    );
}

/// The type of the value `r` is set to in `fn f(…) { let r = <e>; print(r); }`.
fn printed(params: &str, e: &str) -> String {
    let text = common::ir(&format!(
        "fn f({params}) {{\n    let r = {e};\n    print(r);\n}}\n"
    ));
    let r = text
        .lines()
        .find_map(|l| l.strip_prefix("  print "))
        .and_then(|l| l.split(' ').next())
        .unwrap_or_else(|| panic!("no print in\n{text}"));
    text.lines()
        .find_map(|l| l.strip_prefix(&format!("  {r} = ")))
        .and_then(|l| l.split_once(" : ")?.1.rsplit_once(" @"))
        .unwrap_or_else(|| panic!("no {r} in\n{text}"))
        .0
        .to_owned()
}

/// A broadcast keeps only the sizes that hold whichever side is longer. With
/// `x: tensor[f32; 3, ..]`, the sum with a 2 by 3 tensor is 2 by 3 when `x` has
/// rank 1.
#[test]
fn a_broadcast_with_an_open_rank_claims_what_is_certain() {
    let params = "x: tensor[f32; 3, ..], y: tensor[f32; .., 3], z: tensor[f32], b: tensor[f32; 2, 3], c: tensor[f32; 3], s: tensor[f32; 4, .., 3], u: tensor[f32; _, _]";
    for (e, want) in [
        ("x + b", "tensor[f32; .., 2, 3]"),
        ("b + x", "tensor[f32; .., 2, 3]"),
        ("b .* z", "tensor[f32; .., 2, 3]"),
        ("maximum(x, b)", "tensor[f32; .., 2, 3]"),
        // The open side can't be the shorter one here.
        ("x + c", "tensor[f32; 3, ..]"),
        ("s + b", "tensor[f32; 4, .., 3]"),
        ("y - c", "tensor[f32; .., 3]"),
        // Neither is certain to be the longer.
        ("x + y", "tensor[f32; .., 3]"),
        ("x + z", "tensor[f32]"),
        // A size one side leaves out comes from the other.
        ("z + (y + u)", "tensor[f32; .., _, 3]"),
        ("x < b", "tensor[bool; .., 2, 3]"),
    ] {
        assert_eq!(printed(params, e), want, "{e}");
    }
    // One rank variable on both sides: the known sizes say which is longer.
    let params = "x: tensor[f32; 2, ..S], y: tensor[f32; ..S]";
    assert_eq!(printed(params, "x + y"), "tensor[f32; 2, ..S]");
    assert_eq!(printed(params, "y + x"), "tensor[f32; 2, ..S]");
    assert_eq!(printed(params, "y + y"), "tensor[f32; ..S]");
}

/// An unknown element type stays unknown in a result, unless the program would
/// stop with any but the other side's: two tensors, or two scalars, must have
/// one type, while a scalar adapts to a tensor and a literal to anything.
#[test]
fn a_result_claims_an_element_type_only_if_it_is_certain() {
    let params =
        "e: tensor[_; 3], u, d: tensor[_], a: tensor[f32; 3], x: f32, i: tensor[i64; 3], n: i64";
    for (e, want) in [
        // Beside a literal or a size, which adapt.
        ("e + 1", "tensor[_; 3]"),
        ("0.5 * e", "tensor[_; 3]"),
        ("maximum(e, 1)", "tensor[_; 3]"),
        ("e[0] + 2", "_"),
        ("e & 7", "tensor[_; 3]"),
        // A known scalar adapts to a tensor of unknown type.
        ("e * x", "tensor[_; 3]"),
        ("d + x", "tensor[_]"),
        // Two tensors and two scalars agree, and a scalar adapts.
        ("e + a", "tensor[f32; 3]"),
        ("d + a", "tensor[f32; .., 3]"),
        ("e[0] * x", "f32"),
        ("a + e[0]", "tensor[f32; 3]"),
        ("e @ a", "f32"),
        ("e @ [1, 2, 3]", "_"),
        // The left side's type, whatever the count's.
        ("i << e[0]", "tensor[i64; 3]"),
        ("e << n", "tensor[_; 3]"),
        // A literal's items: a typed one decides, an untyped one doesn't.
        ("[1.5_f32, u]", "tensor[f32; 2]"),
        ("[e[0], 1]", "tensor[_; 2]"),
        ("[1, 2]", "tensor[i64; 2]"),
    ] {
        assert_eq!(printed(params, e), want, "{e}");
    }
}

/// A reduction along an axis keeps an unknown element type unknown, as one
/// without `axis:` does. Its bound gave it a default.
#[test]
fn a_reduction_of_an_unknown_element_type_claims_none() {
    let params = "e: tensor[_; 3], a: tensor[f32; 3]";
    for (e, want) in [
        ("mean(e, axis: 0)", "_"),
        ("max(e, axis: 0)", "_"),
        ("softmax(e, axis: 0)", "tensor[_; 3]"),
        ("sum(a, axis: 0)", "f32"),
        ("argmax(e, axis: 0)", "i64"),
        ("mean(e)", "_"),
    ] {
        assert_eq!(printed(params, e), want, "{e}");
    }
}

/// A join is typed by what every branch guarantees, whichever comes first
/// (decision 262). It took the known branch's type, or the first that the
/// other fitted.
#[test]
fn a_join_claims_what_every_branch_guarantees() {
    let params = "c: bool, k: Option[i64], u, v: tensor[f32; _], a: tensor[f32; 2], d: tensor[f32], l: list[i64], w: list[_], m: map[str, i64], x: i64, e: tensor[_; 2]";
    for (left, right, want) in [
        ("u", "x", "unknown"),
        ("u", "1", "unknown"),
        ("u", "a", "unknown"),
        ("u", "l", "unknown"),
        ("v", "a", "tensor[f32; _]"),
        ("d", "a", "tensor[f32]"),
        ("e", "a", "tensor[_; 2]"),
        ("w", "l", "list[unknown]"),
        ("[]", "l", "list[i64]"),
        ("1", "x", "i64"),
        ("a", "ones(2)", "tensor[f32; 2]"),
        ("m", "[:]", "map[str, i64]"),
        ("l", "push(l, 1)", "list[i64]"),
        ("Option.None", "k", "@std.Option[i64]"),
        ("x", "{ let q = 1; { u } }", "unknown"),
        ("x", "if c { u } else { 2 }", "unknown"),
    ] {
        for (p, q) in [(left, right), (right, left)] {
            let e = format!("if c {{ {p} }} else {{ {q} }}");
            assert_eq!(printed(params, &e), want, "{e}");
            let e = format!("match k {{ Option.Some(..) => {p}, Option.None => {q} }}");
            assert_eq!(printed(params, &e), want, "{e}");
        }
    }
    // A branch that leaves gives nothing.
    let e = "if c { x } else { return; }";
    assert_eq!(printed(params, e), "i64");
}

/// An assignment is checked where the value's type leaves open what the
/// variable's says, and typed code gets no check (decision 261).
#[test]
fn an_assignment_is_checked_only_where_its_type_is_open() {
    let text = common::ir(
        "fn f(u, v: tensor[f32; _]) {\n    let mut n = 1;\n    n = u;\n    let mut x = ones(2);\n    x = v;\n    let mut y: _ = u;\n    y = 1;\n}\n",
    );
    assert_eq!(text.matches(" = check ").count(), 2, "{text}");
    assert!(
        text.contains("= check %u, annotation : i64 @3:5..3:11"),
        "{text}"
    );
    assert!(
        text.contains("= check %v, annotation : tensor[f32; 2] @5:5..5:11"),
        "{text}"
    );
    let typed = common::ir(
        "fn f(l: list[i64], x: tensor[f32; 3]) -> i64 {\n    let mut s = 0;\n    let mut y = x;\n    let mut k = l;\n    for i in l {\n        s = s + i;\n        y = y * 2.0 + x;\n        k = push(k, s);\n    }\n    s\n}\n",
    );
    assert!(!typed.contains("check"), "{typed}");
}

/// A weak integer used as a float is adapted, and one used as an integer isn't
/// (decision 267).
#[test]
fn a_weak_integer_adapts_to_a_float_use() {
    let text = common::ir("fn f() {\n    let a = 9;\n    print(sqrt(a), a);\n}\n");
    assert!(
        text.contains("  %1 = adapt %0 : {float} @3:16..3:17\n  %2 = sqrt %1 : {float}"),
        "{text}"
    );
    assert!(text.contains("  print %2, %0 "), "{text}");
}

/// A call settles its element-type variables when it runs, so an untyped
/// literal that types one has its default, not a weak type.
#[test]
fn a_call_settles_the_element_type_of_untyped_literals() {
    let src = |e: &str| {
        format!(
            "fn half(x: tensor[E; 2]) -> tensor[E; 2] where E: float {{ x * 0.5 }}\nfn twice(x: E, y: tensor[E; 2]) -> E where E: number {{ x + x + y[0] }}\nfn f() {{ {e} }}\n"
        )
    };
    let text = common::ir(&src("print(half([2.0, 4.0]), twice(1, [2, 3]));"));
    assert!(text.contains("call @half(%2) : tensor[f32; 2]"), "{text}");
    assert!(text.contains("const 2.0 : f32"), "{text}");
    assert!(
        text.contains("call @twice(") && text.contains(") : i64 @3"),
        "{text}"
    );
    // A context still comes first.
    let text = common::ir(&src("let y: tensor[f64; 2] = half([2.0, 4.0]);"));
    assert!(text.contains("call @half(%2) : tensor[f64; 2]"), "{text}");
    // A built-in settles nothing.
    let text = common::ir(&src("print(sqrt(2.0));"));
    assert!(text.contains("sqrt %0 : {float}"), "{text}");
}

/// A generic call is checked where the types its arguments give one type
/// variable differ in what they know, and a result that only its context gives
/// a type is checked as an untyped value is.
#[test]
fn a_generic_call_checks_partly_typed_arguments() {
    let head = "fn add[type T](l: list[T], x: T) -> list[T] { push(l, x) }\nfn cast[type T](x) -> T { x }\nfn fresh[type T]() -> list[T] { [] }\n";
    let params = "l: list[tensor[f32; 2]], w: list[tensor[f32; _]], a: tensor[f32; 2], v: tensor[f32; _], d: tensor[f32], m: map[str, list[i64]], k: list, u";
    let ir = |e: &str| {
        let text = common::ir(&format!("{head}fn f({params}) {{\n    {e}\n}}\n"));
        text.split("fn @f(").nth(1).expect("f").to_owned()
    };
    for e in [
        "print(add(l, v));",
        "print(add(l, d));",
        "print(add(l, u));",
        "print(add([v], d));",
        "print(get_or(m, \"z\", k));",
    ] {
        assert!(ir(e).contains("  check.call @"), "{e}");
    }
    // What is known agrees, or only sizes are open in the first.
    for e in [
        "print(add(l, a));",
        "print(add(w, a));",
        "print(add(w, v));",
    ] {
        assert!(!ir(e).contains("check"), "{e}: {}", ir(e));
    }
    let text = ir("let n: i64 = cast(u); print(n);");
    assert!(
        text.contains("  %0 = call @cast(%u) : unknown")
            && text.contains("  %1 = check %0, annotation : i64"),
        "{text}"
    );
    let text = ir("let n: list[i64] = fresh(); print(n);");
    assert!(text.contains("call @fresh() : list[unknown]"), "{text}");
}

/// An untyped literal beside an argument of unknown type stays weak: that
/// one's type settles it when the call runs, so the result's isn't known
/// (decision 268). Two arguments of open rank may not have one type.
#[test]
fn a_literal_beside_an_argument_of_unknown_type_stays_weak() {
    let head = "fn two(x: tensor[E], y: tensor[E]) -> tensor[E] { y }\nfn pair[type A](x: A, y: A) -> A { y }\n";
    let ir = |e: &str| {
        let text = common::ir(&format!(
            "{head}fn f(u, w: tensor[_; 3], v: tensor[f32], z: tensor[f32]) {{\n    print({e});\n}}\n"
        ));
        text.split("fn @f(").nth(1).expect("f").to_owned()
    };
    for (e, result) in [
        ("two(7, u)", "tensor[_]"),
        ("two(u, 7)", "tensor[_]"),
        ("pair(7, u)", "_"),
        ("pair(u, 7)", "unknown"),
    ] {
        let text = ir(e);
        assert!(text.contains(" = const 7 : {integer} "), "{text}");
        assert!(text.contains(&format!(") : {result} @")), "{text}");
    }
    assert!(ir("two(7, 8)").contains(" = const 7 : i64 "));
    // What makes a tensor from its type alone says which.
    for e in ["pair(ones(3), w)", "two(zeros(3), u)", "pair(normal(3), u)"] {
        assert!(ir(e).contains(" : tensor[{float}; 3] "), "{}", ir(e));
    }
    for e in ["pair(v, z)", "pair(w, [0.5, 1.5, 2.5])"] {
        assert!(ir(e).contains("  check.call @pair("), "{e}");
    }
}

/// `where E: float` is printed, and checked when a call leaves the element
/// type open, and only then (decision 255).
#[test]
fn a_bound_on_an_element_type_is_checked_when_it_is_open() {
    let head = "fn half(x: tensor[E; ..S]) -> tensor[E; ..S] where E: float { x * 0.5 }\nfn two(x: tensor[E], y: tensor[E]) -> tensor[E] { y }\nfn pair[type A](x: A, y: A) -> A { y }\n";
    let ir = |e: &str| {
        let text = common::ir(&format!(
            "{head}fn f(u, x: tensor[f16; 3], w: tensor[_; 3], v: tensor[f32], z: tensor[f32]) {{\n    print({e});\n}}\n"
        ));
        assert!(text.contains("tensor[E; ..S] where E: float @"), "{text}");
        text.split("fn @f(").nth(1).expect("f").to_owned()
    };
    for e in ["half(u)", "half(w)"] {
        assert!(ir(e).contains("  check.call @half("), "{e}");
    }
    for e in ["half(x)", "half(1.5)", "half(half(x))"] {
        assert!(!ir(e).contains("check"), "{e}");
    }
}

/// Every way a value enters a list, a map or a generic enum is checked where
/// its type leaves something open, and only there (decisions 254, 265).
#[test]
fn an_item_is_checked_where_its_type_is_open() {
    let ir = |body: &str| {
        let text = common::ir(&format!(
            "enum Tree[type T] {{ Leaf(v: T), Two(a: T, b: T) }}\nfn f(l: list[tensor[f32; 2]], m: map[str, tensor[f32; 2]], w: list[tensor[f32; _]], a: tensor[f32; 2], v: tensor[f32; _], u) {{\n    let mut l = l;\n    let mut m = m;\n    let mut w = w;\n    {body}\n    print(l, m, w);\n}}\n"
        ));
        text.split("fn @f(").nth(1).expect("f").to_owned()
    };
    for (body, checks) in [
        ("l = push(l, v);", 1),
        ("l = insert(l, 0, u);", 1),
        ("l = concat(l, w);", 1),
        ("l = concat(l, [u]);", 1),
        ("l[0] = v;", 1),
        ("m[\"a\"] = v;", 1),
        ("m[u] = a;", 1),
        ("m[u] = v;", 2),
        ("m = [\"a\": a, u: v];", 2),
        ("let k: list[tensor[f32; 2]] = [a, v]; print(k);", 1),
        ("print(Tree.Two(a: a, b: v));", 1),
        ("print(Tree.Two(a: a, b: u));", 1),
        // Known, or nothing to know.
        ("l = push(l, a);", 0),
        ("l[0] = a;", 0),
        ("m[\"a\"] = a;", 0),
        ("l = concat(l, [a]);", 0),
        ("w = push(w, a);", 0),
        ("w = push(w, v);", 0),
        ("w[0] = v;", 0),
        ("let mut g: list = []; g = push(g, u); print(g);", 0),
        ("print(Tree.Two(a: a, b: a));", 0),
    ] {
        let text = ir(body);
        let n = text.matches(", item : ").count();
        assert_eq!(n, checks, "{body}\n{text}");
        assert_eq!(text.matches(" = check ").count(), checks, "{body}\n{text}");
    }
}

/// `&&` and `||` with a scalar on the left give a scalar, also when the right
/// side leaves its rank open. One that may be a scalar promises no size.
#[test]
fn a_short_circuit_promises_only_what_the_left_side_does() {
    for (e, ty) in [
        ("p && (g == d)", "bool"),
        ("p || (d > 0.0)", "bool"),
        ("p && (d > 0.0) && p", "bool"),
        ("(d > 0.0) && p", "tensor[bool]"),
        ("(d > 0.0) || (g > 0.0)", "tensor[bool]"),
        ("(d == g) || (d > 0.0)", "tensor[bool; .., 3]"),
        ("(g > 0.0) && (d > 0.0)", "tensor[bool; .., 3]"),
    ] {
        let text = common::ir(&format!(
            "fn f(p: bool, d: tensor[f32], g: tensor[f32; 3]) {{\n    let r: _ = {e};\n    print(r);\n}}\n"
        ));
        let v = text
            .lines()
            .find_map(|l| l.trim().strip_prefix("print %"))
            .and_then(|l| l.split(' ').next())
            .expect("a print");
        let line = text
            .lines()
            .find(|l| l.trim().starts_with(&format!("%{v} = ")))
            .expect("its value");
        assert!(line.contains(&format!(" : {ty} @")), "{e}: {line}\n{text}");
    }
}
