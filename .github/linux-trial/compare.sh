#!/usr/bin/env bash
# Compares two builds of `efe` on this machine: the digits of their results, and their
# speed on the slowest examples. Usage, from the repository's root:
#
#     bash .github/linux-trial/compare.sh <efe of ubuntu-latest> <efe of the container>
#
# It only reports. A difference in the digits is a finding for the owner, not a failure.
set -eu
root=$PWD
latest=$(realpath "$1")
old=$(realpath "$2")
work=$(mktemp -d)
cp -r examples std compiler runtime "$work"
cp .github/linux-trial/digits.efe "$work"
cd "$work"

echo "## Digits"
echo
echo "| Function | Lines | Different |"
echo "|---|---|---|"
"$latest" run digits.efe > latest.txt
"$old" run digits.efe > old.txt
# The first two words of a line are the function and the type.
paste -d '\n' latest.txt old.txt | awk '
    NR % 2 { line = $0; next }
    { name = $1 " " $2; total[name]++; bad[name] += (line != $0) }
    END { for (n in total) print "| " n " | " total[n] " | " bad[n] + 0 " |" }' | sort
echo
echo "The first differences, ubuntu-latest and then the container:"
echo '```text'
diff latest.txt old.txt | grep '^[<>]' | head -20 || true
echo '```'

# The two training examples read files that aren't in the repository. Both builds get the
# same made-up ones: only the time counts here, and that both print the same.
mkdir data
while [ "$(cat data/tinyshakespeare.txt 2>/dev/null | wc -c)" -lt 1000000 ]; do
    cat "$root"/docs/guide/*.md "$root"/docs/reference.md >> data/tinyshakespeare.txt
done
images() { # file, count as four bytes, count
    { printf '\0\0\010\003'"$2"'\0\0\0\034\0\0\0\034'; head -c $(($3 * 784)) /dev/urandom; } > "$1"
}
labels() {
    { printf '\0\0\010\001'"$2"; head -c $(($3 * 40)) /dev/urandom | tr -dc '\000-\011' | head -c "$3"; } > "$1"
}
images data/train-images-idx3-ubyte '\0\0\352\140' 60000
labels data/train-labels-idx1-ubyte '\0\0\352\140' 60000
images data/t10k-images-idx3-ubyte '\0\0\047\020' 10000
labels data/t10k-labels-idx1-ubyte '\0\0\047\020' 10000
sed 's/^let EPOCHS: i64 = 3;/let EPOCHS: i64 = 1;/' examples/mnist_mlp.efe > mnist.efe
sed 's/^let STEPS: i64 = 3_000;/let STEPS: i64 = 20;/; s/^let SAMPLE_LEN: i64 = 500;/let SAMPLE_LEN: i64 = 20;/' \
    examples/tiny_transformer.efe > transformer.efe
grep -q 'EPOCHS: i64 = 1;' mnist.efe
grep -q 'STEPS: i64 = 20;' transformer.efe

now() { date +%s%N; }
echo
echo "## Speed"
echo
echo "The median of 5 runs each, one build after the other, on this machine: $(nproc) processors,"
echo "$(sed -n 's/^model name[^:]*: //p' /proc/cpuinfo | head -1)."
echo
echo "| Command | ubuntu-latest, ms | Container, ms | Container / latest | Same output |"
echo "|---|---|---|---|---|"
measure() { # name, arguments of efe
    local name=$1 build start
    shift
    : > times-latest; : > times-old
    for _ in 1 2 3 4 5; do
        for build in latest old; do
            start=$(now)
            "${!build}" "$@" > "out-$build" 2>&1
            echo $((($(now) - start) / 1000000)) >> "times-$build"
        done
    done
    local n s same=yes
    n=$(sort -n times-latest | sed -n 3p)
    s=$(sort -n times-old | sed -n 3p)
    cmp -s out-latest out-old || same="no, $(diff out-latest out-old | grep -c '^>' || true) lines"
    echo "| $name | $n | $s | $(awk "BEGIN { printf \"%.2f\", $s / $n }") | $same |"
}
measure "\`mnist_mlp\`, 1 epoch" run mnist.efe
measure "\`tiny_transformer\`, 20 steps" run transformer.efe
measure "\`efe build\` of \`primes\`" build examples/primes.efe -o primes.exe
measure "\`efe check\` of the compiler" check compiler/build.efe
for name in learn hello strings enums primes; do
    measure "\`$name\`" run "examples/$name.efe"
done
rm -rf "$work"
