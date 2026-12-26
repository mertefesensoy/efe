#!/bin/sh
# Starts the static build on this system: an example, whose output is compared, and `efe
# build`. Plain `sh`, because Alpine has no bash. Usage, from the repository's root:
#
#     sh .github/static-linux/start.sh
set -eu
grep PRETTY_NAME /etc/os-release
ls /lib64/ld-linux-x86-64.so.2 2>/dev/null || echo "no loader of glibc"

echo "The normal build:"
bin/efe-gnu run examples/hello.efe || echo "it doesn't start here (status $?)"

echo "The static build:"
bin/efe-musl run examples/hello.efe | tee hello.txt
grep -q '^sum 3.25 mean: 0.8125 positive: 3$' hello.txt
bin/efe-musl build examples/primes.efe -o primes.exe
# The program is for Windows, so only its first two bytes are checked here. The tests
# compare all of them.
[ "$(head -c 2 primes.exe)" = MZ ]
echo "The static build works here."
