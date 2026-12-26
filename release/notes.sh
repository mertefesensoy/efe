#!/usr/bin/env bash
# Prints the text of one version from CHANGELOG.md, without its heading. An empty text is an
# error, so a release can't start without one. Usage: bash release/notes.sh <version>
set -eu
notes=$(awk -v heading="## $1" '/^## / { on = ($0 == heading); next } on' CHANGELOG.md)
[ -n "$notes" ] || { echo "error: CHANGELOG.md has no text for $1" >&2; exit 1; }
echo "$notes"
