#!/usr/bin/env bash
# Prints the version of the workspace, as in Cargo.toml.
set -eu
version=$(sed -n '/^\[workspace.package\]/,/^\[/s/^version = "\(.*\)"$/\1/p' Cargo.toml)
[ -n "$version" ] || { echo "error: no version in Cargo.toml" >&2; exit 1; }
echo "$version"
