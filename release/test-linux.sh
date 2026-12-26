#!/usr/bin/env bash
# Uses the unpacked Linux zip in containers of the systems that START.txt names. Usage,
# from the repository's root, after `release/test-zip.sh linux-x86_64`:
#
#     bash release/test-linux.sh <unpacked folder>
#
# Each image is pinned by its digest. The container has no network, and only this folder.
set -eu
folder=$1
expected=$(cat dist/primes-linux-x86_64.sha256)
on() { # name, image
    echo
    echo "== $1"
    rm -f "$folder/primes.exe"
    docker run --rm --network none --user "$(id -u):$(id -g)" \
        --volume "$folder:$folder" --volume "$PWD/release:/release:ro" --workdir "$folder" \
        "$2" sh -c 'grep PRETTY_NAME /etc/os-release && sh /release/check-folder.sh efe'
    [ "$(sha256sum "$folder/primes.exe" | cut -d ' ' -f 1)" = "$expected" ]
}
on "Ubuntu 20.04" ubuntu@sha256:8feb4d8ca5354def3d8fce243717141ce31e2c428701f6682bd2fafe15388214
on "Debian 13" debian@sha256:faa19aad47c2bab02ff384beff2e98af8a452d6a089015a639b502e123d48979
on "Fedora 44" fedora@sha256:15da97ed9aa94dd3d92c3925eb89520f6c80e07ea7ee24cba848d1f8b6912b3e
