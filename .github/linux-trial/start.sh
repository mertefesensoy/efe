#!/bin/sh
# Starts the finished Linux file on this system: an example, whose output is compared, and
# `efe build`, whose bytes are compared with those of the machine that built it. It leaves
# the digits of this system in `digits-<name>.txt`. Usage, from the repository's root:
#
#     sh .github/linux-trial/start.sh <name>
set -eu
grep PRETTY_NAME /etc/os-release
bin/efe run examples/hello.efe | tee hello.txt
grep -q '^sum 3.25 mean: 0.8125 positive: 3$' hello.txt
bin/efe build examples/primes.efe -o primes-here.exe
cmp primes-here.exe bin/primes.exe
bin/efe run .github/linux-trial/digits.efe > "digits-$1.txt"
echo "It works here."
