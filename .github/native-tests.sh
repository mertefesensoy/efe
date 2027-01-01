#!/usr/bin/env bash
# Runs one part of the tests that start a real .exe or are about names and paths, on Windows:
#
#     bash .github/native-tests.sh 1 2     the first of two parts
#
# The tests are those of `backend_run*.rs`, `build.rs` and `pe_writer.rs`, and of `hidden*.rs` and
# `strangers_*.rs`, with the ones that a normal run leaves out. So a new file with such a name is in here by
# itself, **and one with another name is not.** All tests of these files are listed, and each part takes every
# second one (or third, with three parts). So none of them can be forgotten, and the script fails if fewer ran
# than it asked for.
set -euo pipefail

part=$1
parts=$2
tests=(--release --locked -p efe_cli --test 'backend_run*' --test build --test pe_writer)
# They start no .exe of their own, but paths and names are different on Windows.
tests+=(--test 'hidden*' --test 'strangers_*')

# It only measures a time, in pe_writer.rs. ci.yml leaves it out too.
measures=how_long_writing_takes

cargo test "${tests[@]}" --no-run
all=$(cargo test "${tests[@]}" -- --list 2>/dev/null | tr -d '\r' | sed -n 's/: test$//p' | grep -vx "$measures" | sort -u)
mine=$(awk -v p="$part" -v n="$parts" 'NR % n == p % n' <<<"$all")
count=$(wc -l <<<"$mine")
echo "part $part of $parts: $count of $(wc -l <<<"$all") tests"
if [ "$count" -lt 10 ]; then
  echo "error: that can't be all"
  exit 1
fi

status=0
# shellcheck disable=SC2086 # The names have no spaces.
cargo test "${tests[@]}" --no-fail-fast -- --exact --include-ignored $mine 2>&1 | tee result.txt || status=$?
ran=$(tr -d '\r' <result.txt | sed -nE 's/^test result: .* ([0-9]+) passed; ([0-9]+) failed;.*/\1 \2/p' | awk '{ n += $1 + $2 } END { print n + 0 }')
if [ "$ran" -lt "$count" ]; then
  echo "error: $ran tests ran, and not $count"
  exit 1
fi
exit "$status"
