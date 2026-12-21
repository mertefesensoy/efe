//! The resolver's statically known calls.

use efe_resolve::resolve;

#[test]
fn call_edges_keep_their_owners_and_only_statically_known_targets() {
    let src = r#"
let INIT = f(1);
layer State {
    buffer n: i64 = f(2);
    fn step(self, x: i64) -> i64 { f(x) }
    fn run(self, x: i64) -> i64 { x |> self.step }
}
fn f(x: i64) -> i64 { x }
fn main() {
    let s = State();
    f(f(3));
    s.run(4);
    let f = 5;
    f(6);
    let reference = abs;
}
"#;
    let parsed = efe_parser::parse(src);
    assert!(!parsed.has_errors(), "{:?}", parsed.diagnostics);
    let resolved = resolve(src, &parsed.file);
    assert!(!resolved.has_errors(), "{:?}", resolved.diagnostics);
    let calls: Vec<_> = resolved
        .calls
        .iter()
        .map(|call| {
            (
                resolved.def(call.caller).name,
                resolved.def(call.callee).name,
                &src[call.span.range()],
            )
        })
        .collect();
    assert_eq!(
        calls,
        [
            ("INIT", "f", "f(1)"),
            ("n", "f", "f(2)"),
            ("step", "f", "f(x)"),
            ("run", "step", "x |> self.step"),
            ("main", "State", "State()"),
            ("main", "f", "f(f(3))"),
            ("main", "f", "f(3)"),
        ]
    );
}
