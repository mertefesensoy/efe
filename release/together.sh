#!/usr/bin/env bash
# Checks the four zips together and writes one file with their checksums. Usage, from the
# repository's root, with the zips and the primes-*.sha256 files in dist/:
#
#     bash release/together.sh
#
# It leaves in release-files/ exactly what the release gets, and its text in notes.md.
set -eu
version=$(bash release/version.sh)
mkdir release-files
for name in linux-x86_64 macos-apple macos-intel windows-x86_64; do
    cp "dist/efe-$version-$name.zip" release-files
    cat "dist/primes-$name.sha256"
done | sort -u > primes.txt
# `efe build` makes the same bytes on every system.
if [ "$(grep -cE '^[0-9a-f]{64}$' primes.txt)" != 1 ] || [ "$(grep -c '' primes.txt)" != 1 ]; then
    echo "error: primes.exe differs between the systems"
    cat primes.txt
    exit 1
fi
bash release/notes.sh "$version" > notes.md
cd release-files
sha256sum ./*.zip | sed 's| \./| |; s|\*\./|*|' > SHA256SUMS.txt
[ "$(grep -c '' SHA256SUMS.txt)" = 4 ]
sha256sum --check SHA256SUMS.txt
cat SHA256SUMS.txt
