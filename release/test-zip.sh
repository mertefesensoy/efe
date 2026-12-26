#!/usr/bin/env bash
# Unpacks a zip on its own system and uses it as somebody who downloaded it: in a folder
# outside the repository, whose name has a space and a letter that isn't English. Usage,
# from the repository's root:
#
#     bash release/test-zip.sh <name>
#
# It prints the unpacked folder last, and writes the SHA-256 of the program that `efe build`
# made there to dist/primes-<name>.sha256. That must be the same on every system.
set -eu
name=$1
root=$PWD
folder=efe-$(bash release/version.sh)
zip=$root/dist/$folder-$name.zip
place="$(mktemp -d)/Efe için deneme"
mkdir "$place"

program=efe
case $name in
    windows-*)
        program=efe.exe
        ZIP=$(cygpath -w "$zip") PLACE=$(cygpath -w "$place") pwsh -NoProfile -Command \
            '$ErrorActionPreference = "Stop"; Expand-Archive -LiteralPath $env:ZIP -DestinationPath $env:PLACE'
        ;;
    # What Finder uses. Unlike `unzip`, it's what a double click does.
    macos-*) ditto -x -k "$zip" "$place" ;;
    *) unzip -q "$zip" -d "$place" ;;
esac

# Exactly these files, and nothing beside the one folder.
cd "$place"
find . -type f | sort > "$root/dist/found.txt"
{
    for file in "$program" LICENSE NOTICE START.txt THIRD-PARTY.html; do echo "./$folder/$file"; done
    for file in "$root"/examples/*.efe; do echo "./$folder/examples/$(basename "$file")"; done
} | sort > "$root/dist/expected.txt"
diff "$root/dist/expected.txt" "$root/dist/found.txt"
cd "$folder"

# No placeholder is left in the start page.
if grep -nE 'VERSION|NAME|CHIP' START.txt; then
    echo "error: a placeholder is left in START.txt"
    exit 1
fi

case $name in
    windows-*)
        # The machines of GitHub have the C runtime, so starting `efe` there wouldn't show
        # that a fresh Windows lacks it. The names of the libraries stand in the file.
        grep -aqi 'kernel32\.dll' "$program"
        if grep -aoiE '(vcruntime|msvcp|ucrtbase|api-ms-win-crt)[a-z0-9_.-]*\.dll' "$program"; then
            echo "error: efe.exe needs a C runtime that not every Windows has"
            exit 1
        fi
        ;;
    macos-*)
        # The mark that a browser leaves, and the command from START.txt that removes it.
        xattr -w com.apple.quarantine '0083;00000000;Safari;' "$program"
        command="xattr -d com.apple.quarantine $program"
        grep -qF "       $command" START.txt
        $command
        ;;
    linux-*) bash "$root/release/linux-needs.sh" "$program" ;;
esac

sh "$root/release/check-folder.sh" "$program"

if [ "$name" = windows-x86_64 ]; then
    ./primes.exe > native.txt
    diff primes.txt native.txt
    echo "primes.exe prints the same as efe run."
fi
{ sha256sum primes.exe 2>/dev/null || shasum -a 256 primes.exe; } | cut -d ' ' -f 1 > "$root/dist/primes-$name.sha256"
cat "$root/dist/primes-$name.sha256"
pwd
