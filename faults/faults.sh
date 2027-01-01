# One fault after the other. Each has to make the tests fail with its text.
found=0; missed=0
tests="-p efe_cli --test workflows --test fuzz_folder"
fault() { # name, expected text, command...
  local name=$1 want=$2; shift 2
  if ! "$@"; then echo "BROKEN SCRIPT: $name"; missed=$((missed+1)); return; fi
  git diff --stat | tail -1
  if cargo test -q --no-fail-fast $tests > out.txt 2>&1; then
    echo "MISSED: $name"; missed=$((missed+1))
  elif grep -qF -- "$want" out.txt; then
    echo "FOUND: $name"; found=$((found+1))
  else
    echo "OTHER ERROR: $name"; tail -30 out.txt; missed=$((missed+1))
  fi
  git checkout -q -- . && git clean -fdq .github release fuzz crates
}
r() { python3 faults/rep.py "$@"; }
w=.github/workflows
t=crates/efe_cli/tests
cache='    steps:\n      - uses: actions/cache/restore@55cc8345863c7cc4c66a329aec7e433d2d1c52a9 # v6.1.0\n        with:\n          path: target\n          key: x\n'
tests="-p efe_parser"
m=crates/efe_parser/src/parser/mod.rs
fault "a wrong column behind the last token" "line/col wrong" r $m '(Span::new(tok.span.end, tok.span.end), tok.line, col)' '(Span::new(tok.span.end, tok.span.end), tok.line, col + 1)'
fault "a missing value one place too early" "escapes its parent" r $m '        let at = self.prev_end();\n        Expr {' '        let at = self.prev_end().saturating_sub(1);\n        Expr {'
echo "found $found, not found $missed"
[ "$missed" = 0 ]
