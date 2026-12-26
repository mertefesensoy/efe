#!/bin/sh
# Does in an unpacked folder what its START.txt says. Plain `sh` and few other programs,
# because it also runs in small containers. Usage, inside the unpacked folder:
#
#     sh check-folder.sh <efe or efe.exe>
#
# It leaves primes.exe there, whose bytes the caller compares.
set -eu
efe=./$1
[ -x "$efe" ] || { echo "error: $1 isn't executable"; exit 1; }

# The first example prints what START.txt shows, line for line.
"$efe" run examples/hello.efe > hello.txt
cat hello.txt
[ "$(grep -c '' hello.txt)" = 2 ]
while IFS= read -r line; do
    grep -qF -- "       $line" START.txt || { echo "error: START.txt doesn't show: $line"; exit 1; }
done < hello.txt

for name in learn strings enums primes; do
    "$efe" run "examples/$name.efe" > "$name.txt"
    [ -s "$name.txt" ]
done
"$efe" build examples/primes.efe
[ -s primes.exe ]
echo "The folder works."
