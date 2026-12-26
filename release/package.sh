#!/usr/bin/env bash
# Makes the zip of one system: one folder with `efe`, the start page, the examples and the
# licences. Usage, from the repository's root, with the Rust that built `efe`:
#
#     bash release/package.sh <name> <efe>
#
# <name> is windows-x86_64, macos-apple, macos-intel or linux-x86_64. The zip is
# dist/efe-<version>-<name>.zip. On Linux and macOS it keeps `efe` executable.
set -eu
name=$1
efe=$2
version=$(bash release/version.sh)
folder=efe-$version
out=$PWD/dist
work=$(mktemp -d)
mkdir -p "$out" "$work/$folder/examples"

case $name in
    windows-x86_64) system=windows; program=efe.exe; chip= ;;
    macos-apple) system=macos; program=efe; chip="a Mac with an Apple chip" ;;
    macos-intel) system=macos; program=efe; chip="a Mac with an Intel processor" ;;
    linux-x86_64) system=linux; program=efe; chip= ;;
    *) echo "error: no such name: $name" >&2; exit 1 ;;
esac

cp "$efe" "$work/$folder/$program"
chmod 755 "$work/$folder/$program"
cat "release/start/$system.txt" release/start/common.txt |
    sed "s/VERSION/$version/g; s/efe-$version-NAME/efe-$version-$name/; s/CHIP/$chip/" > "$work/$folder/START.txt"
# Older Windows programs show a text without carriage returns as one line.
[ "$system" != windows ] || sed -i 's/$/\r/' "$work/$folder/START.txt"
cp LICENSE NOTICE "$work/$folder"
# Rust brings this file for whoever ships a program with its standard library.
cp "$(rustc --print sysroot)/share/doc/rust/COPYRIGHT-library.html" "$work/$folder/THIRD-PARTY.html"
cp examples/*.efe "$work/$folder/examples"

zip=$out/efe-$version-$name.zip
rm -f "$zip"
cd "$work"
if [ "$system" = windows ]; then
    FOLDER=$folder ZIP=$(cygpath -w "$zip") pwsh -NoProfile -Command \
        '$ErrorActionPreference = "Stop"; Compress-Archive -Path $env:FOLDER -DestinationPath $env:ZIP'
else
    zip -q -r "$zip" "$folder"
fi
rm -r "$work"
echo "$zip"
