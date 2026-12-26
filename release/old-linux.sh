#!/usr/bin/env bash
# Runs a command in a container of Ubuntu 20.04, whose glibc is 2.31, with this machine's
# Rust and this folder. A program that is linked there starts on every newer glibc too.
#
#     bash release/old-linux.sh cargo build --release --locked -p efe_cli
#
# The image is Docker's official `buildpack-deps:20.04`, which is Ubuntu 20.04 with a C
# compiler for linking, so nothing is installed in it. Its digest pins the exact image.
set -eu
image=buildpack-deps@sha256:2de32588f72f63229c83e3f08529cc15db231b2d95412ab4c30ad49d7cd99591

# The same path inside and outside, because the tests find their files by absolute paths.
exec docker run --rm --user "$(id -u):$(id -g)" \
    --volume "$PWD:$PWD" --workdir "$PWD" \
    --volume "${RUSTUP_HOME:-$HOME/.rustup}:/rustup:ro" --volume "${CARGO_HOME:-$HOME/.cargo}/bin:/cargo-bin:ro" \
    --env RUSTUP_HOME=/rustup --env RUSTUP_TOOLCHAIN="$RUST_VERSION" --env CARGO_HOME=/tmp/cargo \
    --env HOME=/tmp --env PATH=/cargo-bin:/usr/bin:/bin \
    --env CARGO_TERM_COLOR --env CARGO_NET_OFFLINE=true \
    "$image" "$@"
