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
for f in ci release llvm-mc quick; do
  fault "a clock in $f.yml" "$f.yml: it starts on \`schedule\`" r $w/$f.yml '\non:\n' '\non:\n  schedule:\n    - cron: 17 2 * * *\n'
  fault "a start by hand in $f.yml" "$f.yml: it starts on \`workflow_dispatch\`" r $w/$f.yml '\non:\n' '\non:\n  workflow_dispatch:\n'
done
fault "the cache in release.yml" "may not use this action" r $w/release.yml '    steps:\n' "$cache"
fault "the cache in ci.yml" "may not use this action" r $w/ci.yml '    steps:\n' "$cache"
fault "fuzz.yml starts for a pull request" "isn't what \`FUZZ_ON\` says" r $w/fuzz.yml '  workflow_dispatch:\n' '  workflow_dispatch:\n  pull_request:\n'
fault "fuzz.yml may write" "is more than the test allows" r $w/fuzz.yml 'contents: read #' 'contents: write #'
fault "quick.yml goes into fuzz/" "only \`fuzz.yml\` may name" r $w/quick.yml '      - run: cargo fmt' '      - run: cd fuzz && cargo build\n      - run: cargo fmt'
fault "a script of a release names fuzz" "only \`fuzz.yml\` may name" bash -c 'echo "cargo run --manifest-path fuzz/Cargo.toml" >> release/together.sh'
fault "fuzz.yml is gone" "fuzz.yml" rm $w/fuzz.yml
fault "a second target" "fuzzing.md first" cp fuzz/fuzz_targets/parser.rs fuzz/fuzz_targets/checker.rs
fault "the checker in the lock file" "efe_check 0.1.0 isn't on the lists" bash -c 'printf "\n[[package]]\nname = \"efe_check\"\nversion = \"0.1.0\"\n" >> fuzz/Cargo.lock'
fault "another version of a package" "cc 1.14.0 is missing" r fuzz/Cargo.lock 'version = "1.14.0"' 'version = "1.17.0"'
fault "a package without its hash" "has no hash of crates.io" r fuzz/Cargo.lock 'checksum = "a9fd' 'checksums = "a9fd'
fault "the workspace names fuzz" "may not name \`fuzz\`" r Cargo.toml '[workspace]\n' '[workspace]\nexclude = ["fuzz"]\n'
# Faults in the tests themselves: the test of each change has to notice.
fault "every workflow may use the cache" "has to say" r $t/workflows.rs 'is_some_and(|only| only != file)' 'is_some_and(|only| only == "no")'
fault "nobody looks for the word fuzz" "has to say" r $t/workflows.rs 'if file != FUZZ && names_fuzz(text)' 'if file == "no" && names_fuzz(text)'
fault "the start of fuzz.yml isn't compared" "has to say" r $t/workflows.rs 'file == FUZZ && shown != FUZZ_ON' 'file == "no" && shown != FUZZ_ON'
fault "the clock is allowed everywhere" "has to say" r $t/workflows.rs 'const EVENTS: [(&str, &[&str]); 2] = [' 'const EVENTS: [(&str, &[&str]); 3] = [\n    ("schedule", &["-"]),'
fault "the source of a package isn't compared" "has to say" r $t/fuzz_folder.rs 'package.source != CRATES_IO || ' ''
fault "the source of our own isn't compared" "has to say" r $t/fuzz_folder.rs '!package.name.starts_with("efe_") || !package.source.is_empty()' '!package.name.starts_with("efe_")'
# The rules that moved to syntax.rs still run in the normal tests.
tests="-p efe_parser"
fault "a wrong column" "line/col wrong" r crates/efe_parser/src/parser/mod.rs '    (line, col)\n}\n\n/// An' '    (line, col + 1)\n}\n\n/// An'
fault "check_syntax isn't what it was" "parse_tokens disagrees" r crates/efe_parser/src/lib.rs 'let (file, parse_errors) = parser::Parser::new(src, tokens).run();' 'let (mut file, parse_errors) = parser::Parser::new(src, tokens).run();\n    file.span.end += 1;'
# The repair of the first finding.
tests="-p efe_lexer -p efe_parser"
x=crates/efe_parser/src/parser/exprs.rs
fault "a comment counts as a value" "a_hole_without_a_value_keeps_its_place" r crates/efe_lexer/src/lexer.rs 'inner.tokens.len() <= 1' 'inner.tokens.is_empty()'
fault "the parser of a hole begins at 0" "escapes its parent" r $x 'sub.from = base + start;' ''
fault "the parser of a hole begins at the string" "escapes its parent" r $x 'sub.from = base + start;' 'sub.from = base - 2;'
echo "found $found, not found $missed"
[ "$missed" = 0 ]
