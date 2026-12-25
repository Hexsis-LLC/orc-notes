#!/usr/bin/env bash
# Put a Linux release's PKGBUILD and .SRCINFO where they belong, from the
# terminal (docs/operations/release.md, ADR 0014).
#
#   scripts/release/update-aur.sh <tag>           show them
#   scripts/release/update-aur.sh <tag> --write   copy them into packaging/aur/orc-notes-bin/
#   scripts/release/update-aur.sh <tag> --push    commit and push them to the AUR
#
# It needs no build folder: it renders both files from the templates in
# packaging/aur/ for the digest the published release's
# SHA256SUMS-linux-x86_64 gives, from a checkout at the tag's version. A Linux
# build's folder, which holds them as scripts/release/build-linux.sh rendered
# them into aur/, works in place of the tag. RELEASE_TOOLS names the
# release-tools command to run in place of `cargo run -p release-tools`.
# Every mode first checks that the tag's release is
# published, holds the tarball, and that its SHA256SUMS-linux-x86_64 gives
# the PKGBUILD's digest, so no PKGBUILD names a tarball people can't
# download or whose bytes differ. --write copies them into this checkout's
# packaging/aur/orc-notes-bin/, to commit in a pull request. --push commits
# them as "orc-notes-bin <version>" with the owner's Git identity in a
# temporary clone of the AUR's orc-notes-bin repository and pushes it over
# SSH; it needs an AUR account with the owner's SSH key, and until there is
# one nobody runs it (the owner installs with `makepkg -si` from
# packaging/aur/orc-notes-bin/). Writing or pushing files already there
# changes nothing and succeeds, so each can be rerun.
set -euo pipefail

: "${RELEASE_REPOSITORY:=Hexsis-LLC/orc-notes}"
: "${AUR_REMOTE:=ssh://aur@aur.archlinux.org/orc-notes-bin.git}"

fail() {
  echo "update-aur: $*" >&2
  exit 1
}

release_tools() {
  if [ -n "${RELEASE_TOOLS:-}" ]; then
    "$RELEASE_TOOLS" "$@"
  else
    cargo run --quiet --locked -p release-tools -- "$@"
  fi
}

usage="usage: update-aur.sh <tag or release out dir> [--write | --push]"
[ $# -ge 1 ] && [ $# -le 2 ] || fail "$usage"
out=$1
mode=show
case "${2:-}" in
  "") ;;
  --write) mode=write ;;
  --push) mode=push ;;
  *) fail "unknown option $2; $usage" ;;
esac
work=$(mktemp -d)
trap 'rm -rf "${work:?}"' EXIT
if [[ $out =~ ^v[0-9]+\.[0-9]+\.[0-9]+$ ]]; then
  release=$out
  out="$work/release"
  mkdir -p "$out/aur"
  gh auth status >/dev/null 2>&1 \
    || fail "\`gh\` isn't logged in to GitHub; run \`gh auth login\`, then run this again"
  # The templates and release-tools are this script's own checkout's.
  source_root=$(git -C "$(dirname "${BASH_SOURCE[0]}")" rev-parse --show-toplevel)
  (cd "$source_root" && release_tools check-tag "$release" >/dev/null) \
    || fail "this checkout isn't at $release's version, whose templates it renders; check out a branch at that version, then run this again"
  gh release download "$release" --repo "$RELEASE_REPOSITORY" --pattern SHA256SUMS-linux-x86_64 --dir "$out" >/dev/null 2>&1 \
    || fail "can't download the release $release's SHA256SUMS-linux-x86_64; publish it first with \`scripts/release/publish-release.sh $release --publish\`"
  digest=$(awk -v name="Orc.Notes_${release#v}_linux_x86_64.tar.gz" '$2 == name { print $1 }' "$out/SHA256SUMS-linux-x86_64")
  [ -n "$digest" ] || fail "the release $release's SHA256SUMS-linux-x86_64 lists no tarball; check the release on GitHub"
  (
    cd "$source_root"
    release_tools pkgbuild --template packaging/aur/PKGBUILD.in --sha256 "$digest" >"$out/aur/PKGBUILD"
    release_tools srcinfo --template packaging/aur/SRCINFO.in --sha256 "$digest" >"$out/aur/.SRCINFO"
  )
fi
[ -d "$out" ] || fail "$out isn't a folder or a release tag, such as v0.8.0; $usage"

# --- The rendered files: one build's, with no placeholder left. ---

pkgbuild="$out/aur/PKGBUILD"
srcinfo="$out/aur/.SRCINFO"
for file in "$pkgbuild" "$srcinfo"; do
  [ -f "$file" ] || fail "$file is missing; build the release with \`scripts/release/build-linux.sh\`, which renders it"
done
for file in "$pkgbuild" "$srcinfo"; do
  if grep -q '{{' "$file"; then
    fail "$file still holds a placeholder; build the release with \`scripts/release/build-linux.sh\`, which renders it"
  fi
done
name=$(sed -n 's/^pkgname=//p' "$pkgbuild")
version=$(sed -n 's/^pkgver=//p' "$pkgbuild")
sha256=$(sed -n "s/^sha256sums_x86_64=('\([0-9a-f]*\)')$/\1/p" "$pkgbuild")
[ "$name" = orc-notes-bin ] && [ -n "$version" ] && [ -n "$sha256" ] \
  || fail "$pkgbuild isn't orc-notes-bin's rendered PKGBUILD: it lacks \`pkgname=orc-notes-bin\`, \`pkgver=\`, or \`sha256sums_x86_64=('…')\`; build the release with \`scripts/release/build-linux.sh\`"
[ "$(sed -n 's/^[[:space:]]*pkgver = //p' "$srcinfo")" = "$version" ] \
  && [ "$(sed -n 's/^[[:space:]]*sha256sums_x86_64 = //p' "$srcinfo")" = "$sha256" ] \
  || fail "$srcinfo isn't for the same version and tarball as $pkgbuild; render both from one build with \`scripts/release/build-linux.sh\`"

# --- The release: published, and its tarball the PKGBUILD's. ---

gh auth status >/dev/null 2>&1 \
  || fail "\`gh\` isn't logged in to GitHub; run \`gh auth login\`, then run this again"
tag="v$version"
tarball="Orc.Notes_${version}_linux_x86_64.tar.gz"
sums_name=SHA256SUMS-linux-x86_64
state=$(gh release view "$tag" --repo "$RELEASE_REPOSITORY" --json isDraft --jq .isDraft 2>/dev/null) \
  || fail "$RELEASE_REPOSITORY has no release $tag; publish it first with \`scripts/release/publish-release.sh $tag --publish\` (docs/operations/release.md#cut-a-release)"
[ "$state" = false ] \
  || fail "the release $tag is still a draft, so nobody can download its tarball; publish it first with \`scripts/release/publish-release.sh $tag --publish\`"
# The tarball itself must be there, not only its digest: after a partly failed
# upload, a PKGBUILD would name a download that doesn't exist.
assets=$(gh release view "$tag" --repo "$RELEASE_REPOSITORY" --json assets --jq '.assets[].name') \
  || fail "can't list the release $tag's files with \`gh\`; check \`gh auth status\` can reach $RELEASE_REPOSITORY"
grep -qxF "$tarball" <<<"$assets" \
  || fail "the release $tag doesn't hold $tarball, so the PKGBUILD's download would fail; attach it with \`scripts/release/publish-linux.sh <release out dir> $tag\`, which uploads only what's missing, then run this again"
gh release download "$tag" --repo "$RELEASE_REPOSITORY" --pattern "$sums_name" --dir "$work" >/dev/null 2>&1 \
  || fail "the release $tag has no $sums_name; attach the Linux files with \`scripts/release/publish-linux.sh <release out dir> $tag\`, then run this again"
published=$(awk -v name="$tarball" '$2 == name { print $1 }' "$work/$sums_name")
[ -n "$published" ] \
  || fail "the release $tag's $sums_name lists no $tarball; check the release on GitHub"
[ "$published" = "$sha256" ] \
  || fail "the PKGBUILD's sha256 is $sha256, but the release's $sums_name gives $tarball's as $published: the PKGBUILD is from another build, such as a rebuild after publishing. Render both from the published digest with \`cargo run --quiet --locked -p release-tools -- pkgbuild --template packaging/aur/PKGBUILD.in --sha256 $published > $pkgbuild\` and \`cargo run --quiet --locked -p release-tools -- srcinfo --template packaging/aur/SRCINFO.in --sha256 $published > $srcinfo\` on the tag's commit, then run this again"

# --- Show, write, or push. ---

# Whether version $1 is newer than $2, as pacman orders versions: with
# vercmp where pacman is, or with `sort -V`.
newer() {
  if command -v vercmp >/dev/null; then
    [ "$(vercmp "$1" "$2")" -gt 0 ]
  else
    [ "$1" != "$2" ] && [ "$(printf '%s\n%s\n' "$1" "$2" | sort -V | tail -n 1)" = "$1" ]
  fi
}

# Stops when the PKGBUILD at $1, in the place $2 names, is for a newer
# version than this one: an older release never replaces a newer one.
refuse_downgrade() {
  local existing
  [ -f "$1" ] || return 0
  existing=$(sed -n 's/^pkgver=//p' "$1")
  [ -n "$existing" ] || return 0
  if newer "$existing" "$version"; then
    fail "$2 already holds orc-notes-bin $existing, newer than $version, and an older release never replaces a newer one; run this with v$existing's build instead"
  fi
}

case $mode in
  show)
    echo "==> PKGBUILD"
    cat "$pkgbuild"
    echo "==> .SRCINFO"
    cat "$srcinfo"
    echo "Not written: run this again with --write to copy them into packaging/aur/orc-notes-bin/."
    ;;
  write)
    root=$(git rev-parse --show-toplevel 2>/dev/null) \
      || fail "this isn't a checkout of Orc Notes; run it from the repository, where --write copies the files into packaging/aur/orc-notes-bin/"
    # Only into Orc Notes' own checkout, which holds the PKGBUILD's template.
    [ -f "$root/packaging/aur/PKGBUILD.in" ] \
      || fail "$root has no packaging/aur/PKGBUILD.in, so it isn't a checkout of Orc Notes; run this from the Orc Notes repository, where --write copies the files into packaging/aur/orc-notes-bin/"
    dest="$root/packaging/aur/orc-notes-bin"
    refuse_downgrade "$dest/PKGBUILD" packaging/aur/orc-notes-bin/
    if cmp -s "$pkgbuild" "$dest/PKGBUILD" && cmp -s "$srcinfo" "$dest/.SRCINFO"; then
      echo "packaging/aur/orc-notes-bin/ already holds orc-notes-bin $version's files; nothing to do."
      exit 0
    fi
    mkdir -p "$dest"
    cp "$pkgbuild" "$dest/PKGBUILD"
    cp "$srcinfo" "$dest/.SRCINFO"
    echo "Wrote orc-notes-bin $version's PKGBUILD and .SRCINFO into packaging/aur/orc-notes-bin/; commit them in a pull request."
    ;;
  push)
    # SSH never prompts, so a missing key or account fails at once.
    aur_git() {
      GIT_SSH_COMMAND="ssh -o BatchMode=yes" git "$@"
    }
    aur_git ls-remote "$AUR_REMOTE" >/dev/null 2>&1 \
      || fail "can't reach $AUR_REMOTE over SSH: --push needs an AUR account holding your SSH key, set up as \`docs/operations/release.md\` says under \"Set up the AUR account\". Until then, install with \`makepkg -si\` in packaging/aur/orc-notes-bin/"
    aur_git clone --quiet "$AUR_REMOTE" "$work/aur" 2>/dev/null \
      || fail "can't clone $AUR_REMOTE; check \`ssh aur@aur.archlinux.org help\` answers, then run this again"
    refuse_downgrade "$work/aur/PKGBUILD" "the AUR's orc-notes-bin"
    cp "$pkgbuild" "$work/aur/PKGBUILD"
    cp "$srcinfo" "$work/aur/.SRCINFO"
    cd "$work/aur"
    git add PKGBUILD .SRCINFO
    if git rev-parse --verify --quiet HEAD >/dev/null && git diff --cached --quiet; then
      echo "The AUR already holds orc-notes-bin $version's files; nothing to do."
      exit 0
    fi
    git --no-pager diff --cached --stat
    git commit --quiet -m "orc-notes-bin $version" \
      || fail "can't commit to the AUR's clone; set your Git identity with \`git config --global user.name\` and \`git config --global user.email\`"
    aur_git push --quiet origin HEAD:master \
      || fail "can't push to $AUR_REMOTE; check \`ssh aur@aur.archlinux.org help\` answers with your account, then run this again"
    echo "Pushed orc-notes-bin $version to the AUR."
    ;;
esac
