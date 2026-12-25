#!/usr/bin/env bash
# Put a release's cask into the Homebrew tap, from the terminal with your own
# `gh` login (docs/operations/release.md).
#
#   scripts/release/update-tap.sh <tag>           show what would change
#   scripts/release/update-tap.sh <tag> --push    commit and push it
#
# It needs no build folder: it renders packaging/homebrew/orc-notes.rb.in for
# the digest the published release's SHA256SUMS gives, from a checkout at the
# tag's version. A rendered cask's file, such as build-macos.sh's
# orc-notes.rb, works in place of the tag. RELEASE_TOOLS names the
# release-tools command to run in place of `cargo run -p release-tools`.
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
: "${RELEASE_REPOSITORY:=Hexsis-LLC/orc-notes}"

fail() {
  echo "update-tap: $*" >&2
  exit 1
}

release_tools() {
  if [ -n "${RELEASE_TOOLS:-}" ]; then
    "$RELEASE_TOOLS" "$@"
  else
    cargo run --quiet --locked -p release-tools -- "$@"
  fi
}

[ $# -ge 1 ] && [ $# -le 2 ] || fail "usage: update-tap.sh <tag or cask file> [--push]"
cask_file=$1
push=false
case "${2:-}" in
  "") ;;
  --push) push=true ;;
  *) fail "unknown option $2; the only option is --push" ;;
esac
work=$(mktemp -d)
trap 'rm -rf "${work:?}"' EXIT
if [[ $cask_file =~ ^v[0-9]+\.[0-9]+\.[0-9]+$ ]]; then
  release=$cask_file
  root=$(git -C "$(dirname "${BASH_SOURCE[0]}")" rev-parse --show-toplevel)
  cd "$root"
  gh auth status >/dev/null 2>&1 \
    || fail "\`gh\` isn't logged in to GitHub; run \`gh auth login\`, then run this again"
  release_tools check-tag "$release" >/dev/null \
    || fail "this checkout isn't at $release's version, whose cask template it renders; check out $release, then run this again"
  gh release download "$release" --repo "$RELEASE_REPOSITORY" --pattern SHA256SUMS --dir "$work" >/dev/null 2>&1 \
    || fail "can't download the release $release's SHA256SUMS; publish it first with \`scripts/release/publish-release.sh $release --publish\`"
  digest=$(awk -v name="Orc.Notes_${release#v}_universal.app.tar.gz" '$2 == name { print $1 }' "$work/SHA256SUMS")
  [ -n "$digest" ] || fail "the release $release's SHA256SUMS lists no archive; check the release on GitHub"
  cask_file="$work/orc-notes.rb"
  release_tools cask --template packaging/homebrew/orc-notes.rb.in --sha256 "$digest" >"$cask_file"
fi
[ -f "$cask_file" ] || fail "$cask_file doesn't exist; build the release with \`scripts/release/build-macos.sh\`, which writes orc-notes.rb"

token=$(sed -n 's/^cask "\(.*\)" do$/\1/p' "$cask_file")
version=$(sed -n 's/^  version "\(.*\)"$/\1/p' "$cask_file")
[ -n "$token" ] && [ -n "$version" ] || fail "$cask_file isn't a rendered cask: it has no \`cask \"…\" do\` or \`version \"…\"\` line"
[ "$token" = orc-notes ] \
  || fail "$cask_file is the cask \"$token\", not orc-notes; this tap update pushes only Orc Notes's cask, rendered by \`scripts/release/build-macos.sh\`"
if grep -q '{{' "$cask_file"; then
  fail "$cask_file still holds a placeholder; render it with \`release-tools cask\`"
fi

gh auth status >/dev/null 2>&1 \
  || fail "\`gh\` isn't logged in to GitHub; run \`gh auth login\`, then run this again"
# The cask must name an archive people can download: the release for its
# version is published, and its SHA256SUMS gives the cask's digest for the
# archive.
sha256=$(sed -n 's/^  sha256 "\(.*\)"$/\1/p' "$cask_file")
[ -n "$sha256" ] || fail "$cask_file has no \`sha256 \"…\"\` line; render it with \`release-tools cask\`"
tag="v$version"
state=$(gh release view "$tag" --repo "$RELEASE_REPOSITORY" --json isDraft --jq .isDraft 2>/dev/null) \
  || fail "$RELEASE_REPOSITORY has no release $tag; publish it first with \`scripts/release/publish-release.sh $tag --publish\` (docs/operations/release.md#cut-a-release)"
[ "$state" = false ] \
  || fail "the release $tag is still a draft; publish it first with \`scripts/release/publish-release.sh $tag --publish\`"
sums=$(mktemp -d "$work/sums.XXXXXX")
gh release download "$tag" --repo "$RELEASE_REPOSITORY" --pattern SHA256SUMS --dir "$sums" >/dev/null 2>&1 \
  || fail "can't download the release $tag's SHA256SUMS; check it on GitHub"
# Only the archive's own line counts.
archive="Orc.Notes_${version}_universal.app.tar.gz"
published=$(awk -v name="$archive" '$2 == name { print $1 }' "$sums/SHA256SUMS")
[ -n "$published" ] \
  || fail "the release $tag's SHA256SUMS lists no $archive; check the release on GitHub"
[ "$published" = "$sha256" ] \
  || fail "the cask's sha256 is $sha256, but the release's SHA256SUMS gives $archive's as $published: the cask is from another build, such as a rebuild after publishing. Render it from the published release with \`cargo run --quiet --locked -p release-tools -- cask --template packaging/homebrew/orc-notes.rb.in --sha256 $published > $cask_file\`, then run this again"

gh repo view "$TAP_REPOSITORY" --json name >/dev/null 2>&1 \
  || fail "the tap $TAP_REPOSITORY doesn't exist, or \`gh\` can't see it; create it with \`gh repo create $TAP_REPOSITORY --public --add-readme --description \"Homebrew tap for Hexsis software\"\`, then run this again"

# Git with gh's login as its only credential helper.
tap_git() {
  git -c credential.helper= -c 'credential.helper=!gh auth git-credential' "$@"
}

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
