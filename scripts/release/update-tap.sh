#!/usr/bin/env bash
# Put a release's cask into the Homebrew tap (docs/operations/release.md). The
# release workflow runs it once it has published the release; it also runs
# from the terminal with your own `gh` login.
#
#   scripts/release/update-tap.sh <tag>            show what would change
#   scripts/release/update-tap.sh <tag> --push     commit and push it
#   scripts/release/update-tap.sh <cask> --check   show what a build's cask would change
#   scripts/release/update-tap.sh --can-push       check that a push would be let in
#
# It needs no build folder: it renders packaging/homebrew/orc-notes.rb.in for
# the digest the published release's SHA256SUMS gives, from a checkout at the
# tag's version. A rendered cask's file, such as build-macos.sh's
# orc-notes.rb, works in place of the tag. RELEASE_TOOLS names the
# release-tools command to run in place of `cargo run -p release-tools`.
#
# From the terminal, Git reaches GitHub over HTTPS with
# `gh auth git-credential` as its only credential helper, so no token appears
# in a URL, the clone's configuration, a file, or the process list. With
# --push it commits "<cask> <version>" with the owner's Git identity to the
# tap's default branch.
#
# In the workflow, HOMEBREW_TAP_DEPLOY_KEY holds the private half of an SSH
# deploy key that can write to the tap and to nothing else. When it's set, Git
# reaches the tap over SSH with that key alone, and commits as
# github-actions[bot]. The key leaves this script's environment first thing.
# It's written only when Git needs it, to a file only this user can read,
# outside the checkout and the clone, which is deleted at the end. Nothing
# prints it, and no command line or configuration holds more than the file's
# path. Reading the release still takes a `gh` login, the workflow's token.
#
# Pushing a cask the tap already holds changes nothing and succeeds, so it can
# be rerun. A cask for a newer version is never replaced by an older one's.
#
# --check is for the workflow's dry run, whose cask no release has: it skips
# the checks of the release, and never pushes. --can-push clones the tap and
# asks GitHub to take a push that holds nothing, which it refuses for a key or
# a login that can only read; nothing changes in the tap.
set -euo pipefail

: "${TAP_REPOSITORY:=Hexsis-LLC/homebrew-tap}"
: "${RELEASE_REPOSITORY:=Hexsis-LLC/orc-notes}"

# GitHub's SSH host key, the only one a push with the deploy key accepts.
# Taken on 2026-12-30 from GitHub's own page, "GitHub's SSH key fingerprints",
# https://docs.github.com/en/authentication/keeping-your-account-and-data-secure/githubs-ssh-key-fingerprints,
# which gives this line and its fingerprint,
# SHA256:+DiY3wvvV6TuJJhbpZisF/zLDA0zPMSvHdkr4UvCOqU (Ed25519).
# https://api.github.com/meta gives the same key under `ssh_keys`.
#
# If GitHub changes it, SSH refuses to connect and says that the host key
# isn't known. That stops a whole release at --can-push, before anything is
# signed, and every rerun of it, since a rerun runs the tag's own copy of this
# script: docs/operations/release.md#when-a-rerun-cant-work says how to finish
# it. Pushing the cask from the terminal, which uses HTTPS, helps only a
# release that is already published. For the next one, check that GitHub
# announced the change, on that page and its blog, never from what the failed
# connection offers, and copy the new Ed25519 line from that page over this
# one, in a reviewed pull request.
github_host_key="github.com ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAIOMqqnkVzrm0SdG6UOoqKLsabgH5C9okWi0dh2l9GKJl"

fail() {
  echo "update-tap: $*" >&2
  exit 1
}

# --- The workflow's key, out of the environment before anything runs. ---

deploy_key=
with_key=false
if [ -n "${HOMEBREW_TAP_DEPLOY_KEY+set}" ]; then
  # A secret GitHub doesn't have arrives as an empty value.
  [ -n "$HOMEBREW_TAP_DEPLOY_KEY" ] \
    || fail "HOMEBREW_TAP_DEPLOY_KEY is empty; add it to the \`release\` environment's secrets (docs/operations/release.md#the-taps-deploy-key), or unset it to use your own \`gh\` login"
  deploy_key=$HOMEBREW_TAP_DEPLOY_KEY
  with_key=true
fi
unset HOMEBREW_TAP_DEPLOY_KEY
if $with_key; then
  : "${TAP_REMOTE:=git@github.com:$TAP_REPOSITORY.git}"
else
  : "${TAP_REMOTE:=https://github.com/$TAP_REPOSITORY.git}"
fi

release_tools() {
  if [ -n "${RELEASE_TOOLS:-}" ]; then
    "$RELEASE_TOOLS" "$@"
  else
    cargo run --quiet --locked -p release-tools -- "$@"
  fi
}

usage="usage: update-tap.sh <tag or cask file> [--push], update-tap.sh <cask file> --check, or update-tap.sh --can-push"
[ $# -ge 1 ] && [ $# -le 2 ] || fail "$usage"
cask_file=$1
case "${2:-}" in
  "") mode=show ;;
  --push) mode=push ;;
  --check) mode=check ;;
  *) fail "unknown option $2; $usage" ;;
esac
if [ "$1" = --can-push ]; then
  [ $# -eq 1 ] || fail "$usage"
  mode=can-push
fi
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
# shellcheck source=scripts/release/newer-version.sh
. "$here/newer-version.sh"
work=$(mktemp -d)
trap 'rm -rf "${work:?}"' EXIT

# --- Git, with the deploy key alone, or with gh's login alone. ---

# Clones the tap into $work/tap.
clone_tap() {
  local access="check that \`gh auth status\` shows a login that can read it"
  if $with_key; then
    access="check that HOMEBREW_TAP_DEPLOY_KEY is the private half of a deploy key of $TAP_REPOSITORY (docs/operations/release.md#the-taps-deploy-key), and that GitHub's host key hasn't changed"
    (umask 077 && mkdir "$work/ssh" && printf '%s\n' "$deploy_key" >"$work/ssh/key")
    deploy_key=
    printf '%s\n' "$github_host_key" >"$work/ssh/known_hosts"
    # Nothing of the user's: no SSH configuration, agent, key, or known host.
    export GIT_SSH_COMMAND="ssh -F /dev/null -i '$work/ssh/key' -o IdentitiesOnly=yes -o IdentityAgent=none -o BatchMode=yes -o StrictHostKeyChecking=yes -o UserKnownHostsFile='$work/ssh/known_hosts' -o GlobalKnownHostsFile=/dev/null -o HostKeyAlgorithms=ssh-ed25519 -o UpdateHostKeys=no"
    export GIT_AUTHOR_NAME="github-actions[bot]" GIT_COMMITTER_NAME="github-actions[bot]"
    export GIT_AUTHOR_EMAIL="41898282+github-actions[bot]@users.noreply.github.com"
    export GIT_COMMITTER_EMAIL=$GIT_AUTHOR_EMAIL
  fi
  tap_git clone --quiet --depth 1 "$TAP_REMOTE" "$work/tap" \
    || fail "can't clone $TAP_REPOSITORY; $access"
}
tap_git() {
  if $with_key; then
    git -c credential.helper= "$@"
  else
    git -c credential.helper= -c 'credential.helper=!gh auth git-credential' "$@"
  fi
}
if $with_key; then
  can_write="check that the deploy key HOMEBREW_TAP_DEPLOY_KEY holds has write access to it (docs/operations/release.md#the-taps-deploy-key)"
else
  can_write="check that \`gh auth status\` shows a login that can write to it"
fi

if [ "$mode" = can-push ]; then
  clone_tap
  cd "$work/tap"
  tap_git push --quiet --dry-run origin HEAD \
    || fail "can't push to $TAP_REPOSITORY; $can_write"
  echo "A push to $TAP_REPOSITORY would be let in. Nothing was changed."
  exit 0
fi

# --- The cask, rendered for the published release or given as a file. ---

if [[ $cask_file =~ ^v[0-9]+\.[0-9]+\.[0-9]+$ ]]; then
  release=$cask_file
  [ "$mode" != check ] || fail "--check takes the cask a build wrote, not a tag; $usage"
  cd "$(git -C "$here" rev-parse --show-toplevel)"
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

# --- The release: published, and its archive the cask's. ---

if [ "$mode" != check ]; then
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
fi

# --- The tap: the cask it holds, and this one. ---

# With the key, the clone says whether the tap is there.
if ! $with_key; then
  gh repo view "$TAP_REPOSITORY" --json name >/dev/null 2>&1 \
    || fail "the tap $TAP_REPOSITORY doesn't exist, or \`gh\` can't see it; create it with \`gh repo create $TAP_REPOSITORY --public --add-readme --description \"Homebrew tap for Hexsis software\"\`, then run this again"
fi
clone_tap
held=$(sed -n 's/^  version "\(.*\)"$/\1/p' "$work/tap/Casks/$token.rb" 2>/dev/null || true)
if [ "$mode" != check ] && [[ $held =~ ^[0-9]+\.[0-9]+\.[0-9]+$ ]] && newer_version "$held" "$version"; then
  fail "$TAP_REPOSITORY already holds $token $held, which is newer than $version, and an older release never replaces a newer one; nothing was pushed, and nothing is left to do for $version. To put $held's cask there again, check out v$held and run \`scripts/release/update-tap.sh v$held --push\`"
fi
mkdir -p "$work/tap/Casks"
cp "$cask_file" "$work/tap/Casks/$token.rb"

cd "$work/tap"
git add "Casks/$token.rb"
if git diff --cached --quiet; then
  echo "$TAP_REPOSITORY already holds this Casks/$token.rb ($version); nothing to do."
  exit 0
fi
git --no-pager diff --cached
case $mode in
  show)
    echo "Not pushed: run this again with --push to commit it to $TAP_REPOSITORY."
    exit 0
    ;;
  check)
    echo "Not pushed: this is what a release of this build would change in $TAP_REPOSITORY."
    exit 0
    ;;
esac
git commit --quiet -m "$token $version" \
  || fail "can't commit to the tap; set your Git identity with \`git config --global user.name\` and \`git config --global user.email\`"
tap_git push --quiet origin HEAD \
  || fail "can't push to $TAP_REPOSITORY; $can_write"
echo "Pushed $token $version to $TAP_REPOSITORY."
