#!/usr/bin/env bash
# Fail when a build's record says its working tree changed, and print what
# changed (docs/operations/release.md).
#
#   scripts/release/require-clean-build.sh <release out dir>
#
# The scripts that attach a build's files refuse one whose tree had changes.
# The release workflow runs this right after each platform's build, in a dry
# run too, so an owner is never asked to approve a build that can't be
# attached.
set -euo pipefail

fail() {
  echo "require-clean-build: $*" >&2
  exit 1
}

[ $# -eq 1 ] || fail "usage: require-clean-build.sh <release out dir>"
[ -f "$1/build-info" ] || fail "$1 has no build-info, so it isn't a build"
clean=$(sed -n 's/^clean=//p' "$1/build-info")
[ "$clean" != true ] || exit 0
echo "\`git status --porcelain\` now prints:" >&2
git status --porcelain >&2
fail "$1 was built from a tree with changes, so it can't be attached to a release; the build must leave the checkout as it was, so ignore or move each file it adds"
