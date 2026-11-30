#!/usr/bin/env bash
# Put a rendered cask into the Homebrew tap, from the owner's Mac with the
# owner's own `gh` login (docs/operations/release.md).
#
#   scripts/release/update-tap.sh <cask file>           show what would change
#   scripts/release/update-tap.sh <cask file> --push    commit and push it
#
# Git reaches GitHub over HTTPS with `gh auth git-credential` as its only
# credential helper, so no token appears in a URL, the clone's
# configuration, a file, or the process list. With --push it commits
# "<cask> <version>" with the owner's Git identity to the tap's default
# branch. Pushing a cask the tap already holds changes nothing and succeeds,
# so it can be rerun.
set -euo pipefail

: "${TAP_REPOSITORY:=Hexsis-LLC/homebrew-tap}"
: "${TAP_REMOTE:=https://github.com/$TAP_REPOSITORY.git}"

fail() {
  echo "update-tap: $*" >&2
  exit 1
}

[ $# -ge 1 ] && [ $# -le 2 ] || fail "usage: update-tap.sh <cask file> [--push]"
cask_file=$1
push=false
case "${2:-}" in
  "") ;;
  --push) push=true ;;
  *) fail "unknown option $2; the only option is --push" ;;
esac
[ -f "$cask_file" ] || fail "$cask_file doesn't exist; build the release with \`scripts/release/build-macos.sh\`, which writes orc-notes.rb"

token=$(sed -n 's/^cask "\(.*\)" do$/\1/p' "$cask_file")
version=$(sed -n 's/^  version "\(.*\)"$/\1/p' "$cask_file")
[ -n "$token" ] && [ -n "$version" ] || fail "$cask_file isn't a rendered cask: it has no \`cask \"…\" do\` or \`version \"…\"\` line"
if grep -q '{{' "$cask_file"; then
  fail "$cask_file still holds a placeholder; render it with \`release-tools cask\`"
fi

gh auth status >/dev/null 2>&1 \
  || fail "\`gh\` isn't logged in to GitHub; run \`gh auth login\`, then run this again"
gh repo view "$TAP_REPOSITORY" --json name >/dev/null 2>&1 \
  || fail "the tap $TAP_REPOSITORY doesn't exist, or \`gh\` can't see it; create it with \`gh repo create $TAP_REPOSITORY --public --add-readme --description \"Homebrew tap for Hexsis software\"\`, then run this again"

# Git with gh's login as its only credential helper.
tap_git() {
  git -c credential.helper= -c 'credential.helper=!gh auth git-credential' "$@"
}

work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
tap_git clone --quiet --depth 1 "$TAP_REMOTE" "$work/tap" \
  || fail "can't clone $TAP_REPOSITORY; check that \`gh auth status\` shows a login that can read it"
mkdir -p "$work/tap/Casks"
cp "$cask_file" "$work/tap/Casks/$token.rb"

cd "$work/tap"
git add "Casks/$token.rb"
if git diff --cached --quiet; then
  echo "$TAP_REPOSITORY already holds this Casks/$token.rb ($version); nothing to do."
  exit 0
fi
git --no-pager diff --cached
if ! $push; then
  echo "Not pushed: run this again with --push to commit it to $TAP_REPOSITORY."
  exit 0
fi
git commit --quiet -m "$token $version" \
  || fail "can't commit to the tap; set your Git identity with \`git config --global user.name\` and \`git config --global user.email\`"
tap_git push --quiet origin HEAD \
  || fail "can't push to $TAP_REPOSITORY; check that \`gh auth status\` shows a login that can write to it"
echo "Pushed $token $version to $TAP_REPOSITORY."
