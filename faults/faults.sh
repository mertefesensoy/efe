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
l=crates/efe_lexer/src/lexer.rs
tests="-p efe_lexer"
fault "the lexer reads a hole like a file again" "bom_in_a_hole_is_an_error_at_its_own_place" r $l 'let inner = crate::lex_part(text);' 'let inner = crate::lex(text);'
fault "the mark is refused at the start of a file too" "bom_at_start_is_skipped_without_a_column" r $l 'if src.starts_with(' 'if false && src.starts_with('
fault "a wrong column for an error in a hole" "line/col wrong" r $l 'col: expr_start.col + e.col - 1,' 'col: expr_start.col + e.col - 2,'
tests="-p efe_parser --test fuzz"
fault "the lexer reads a hole like a file again, seen by the kept finding" "everything_the_fuzzer_found_keeps_the_rules" r $l 'let inner = crate::lex_part(text);' 'let inner = crate::lex(text);'
tests="-p efe_parser --test exprs"
fault "the parser reads a hole like a file again" "a_hole_may_not_start_with_a_byte_order_mark" r crates/efe_parser/src/parser/exprs.rs 'efe_lexer::lex_part(text)' 'efe_lexer::lex(text)'
echo "found $found, not found $missed"

echo "=== before and after"
git worktree add -q ../old c74b6a8
cargo build -q --release -p efe_cli && (cd ../old && cargo build -q --release -p efe_cli)
mkdir -p ../try
printf 'fn main() { let x = 1; print(f"{\xef\xbb\xbfx}"); }\n' > ../try/start.efe
printf 'fn main() { let x = 1; print(f"{ \xef\xbb\xbfx}"); }\n' > ../try/behind-a-space.efe
printf 'fn main() { let x = 1; print(f"{x} {\xef\xbb\xbfx}"); }\n' > ../try/second-hole.efe
printf '\xef\xbb\xbffn main() { let x = 1; print(f"{x}"); }\n' > ../try/start-of-the-file.efe
printf '\xef\xbb\xbffn main() { let x = 1; print(f"{x $}"); }\n' > ../try/columns-behind-it.efe
for f in ../try/*.efe; do
  for v in ../old .; do
    for c in check run ir; do
      echo "--- $(basename $f), $([ $v = . ] && echo after || echo before), efe $c"
      $v/target/release/efe $c $f 2>&1 | head -12; echo "exit status ${PIPESTATUS[0]}"
    done
  done
done
[ "$missed" = 0 ]
