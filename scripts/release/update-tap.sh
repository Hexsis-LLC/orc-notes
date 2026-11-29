#!/usr/bin/env bash
# Put a rendered cask into the Homebrew tap (docs/development/release.md).
#
#   scripts/release/update-tap.sh <cask file>           show what would change
#   scripts/release/update-tap.sh <cask file> --push    commit and push it
#
# Without --push it reads the tap if HOMEBREW_TAP_TOKEN is set, and only
# prints; it never writes to the tap. With --push it needs
# HOMEBREW_TAP_TOKEN, a token that can write the tap's contents, and pushes
# one commit, "<cask> <version>", to the tap's default branch. Pushing a cask
# the tap already holds changes nothing and succeeds, so a rerun is safe.
set -euo pipefail

: "${TAP_REPOSITORY:=Hexsis-LLC/homebrew-tap}"

fail() {
  echo "update-tap: $*" >&2
  exit 1
}

[ $# -ge 1 ] || fail "usage: update-tap.sh <cask file> [--push]"
cask_file=$1
push=false
case "${2:-}" in
  "") ;;
  --push) push=true ;;
  *) fail "unknown option $2; the only option is --push" ;;
esac
[ -f "$cask_file" ] || fail "$cask_file doesn't exist"

token=$(sed -n 's/^cask "\(.*\)" do$/\1/p' "$cask_file")
version=$(sed -n 's/^  version "\(.*\)"$/\1/p' "$cask_file")
[ -n "$token" ] && [ -n "$version" ] || fail "$cask_file isn't a rendered cask: it has no \`cask \"…\" do\` or \`version \"…\"\` line"
grep -q '{{' "$cask_file" && fail "$cask_file still holds a placeholder; render it with \`release-tools cask\`"

if [ -z "${HOMEBREW_TAP_TOKEN:-}" ]; then
  $push && fail "HOMEBREW_TAP_TOKEN isn't set; pushing to $TAP_REPOSITORY needs a token that can write its contents (docs/development/release.md#secrets)"
  echo "HOMEBREW_TAP_TOKEN isn't set, so the tap wasn't read. Casks/$token.rb would be:"
  cat "$cask_file"
  exit 0
fi

work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
# The token goes through an askpass helper, so it never appears in a URL,
# the remote's configuration, or the process list.
cat >"$work/askpass" <<'EOF'
#!/bin/sh
case "$1" in
  Username*) echo x-access-token ;;
  *) echo "$HOMEBREW_TAP_TOKEN" ;;
esac
EOF
chmod 700 "$work/askpass"
export GIT_ASKPASS="$work/askpass" GIT_TERMINAL_PROMPT=0

git clone --quiet --depth 1 "https://github.com/$TAP_REPOSITORY.git" "$work/tap" \
  || fail "can't clone $TAP_REPOSITORY; check that it exists and that the token can read it"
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
  echo "Not pushed: rerun with --push to commit this to $TAP_REPOSITORY."
  exit 0
fi
git -c user.name="github-actions[bot]" \
  -c user.email="41898282+github-actions[bot]@users.noreply.github.com" \
  commit --quiet -m "$token $version"
git push --quiet origin HEAD || fail "can't push to $TAP_REPOSITORY; check that the token can write its contents"
echo "Pushed $token $version to $TAP_REPOSITORY."
