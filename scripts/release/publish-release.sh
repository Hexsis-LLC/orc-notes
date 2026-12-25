#!/usr/bin/env bash
# Publish a built release as a GitHub Release, from the owner's Mac with the
# owner's own `gh` login (docs/operations/release.md).
#
#   scripts/release/publish-release.sh <release out dir> <tag>             upload a draft
#   scripts/release/publish-release.sh <release out dir> <tag> --publish   make the draft the latest release
#
# It publishes only a clean, real build (not a dry run) of the tag's commit
# on GitHub, into a public repository. Without --publish it uploads the
# archive, its signature, latest.json, and SHA256SUMS as a draft, which
# nobody's updater sees, and stops. With --publish it checks the draft holds
# exactly those files, downloads each and compares it byte for byte with
# this build's, then makes the draft the latest release. It publishes only
# when the draft also holds every other platform's files:
#   - the four scripts/release/publish-linux.sh attaches: the tarball, the
#     .deb, the .rpm, and SHA256SUMS-linux-x86_64;
#   - the two scripts/release/publish-windows.sh attaches: the installer and
#     SHA256SUMS-windows-x86_64;
# with each package's digest the one its platform's checksum file gives. No
# option publishes without them: every release ships for macOS, Linux, and
# Windows together (docs/product-decisions.md). latest.json names only the
# Mac's archive, since only the Mac app updates itself. If the tag's
# release is already published with these files, it changes nothing and
# succeeds, so it can be rerun.
set -euo pipefail

: "${RELEASE_REPOSITORY:=Hexsis-LLC/orc-notes}"

fail() {
  echo "publish-release: $*" >&2
  exit 1
}

usage="usage: publish-release.sh <release out dir> <tag> [--publish]"
[ $# -eq 2 ] || [ $# -eq 3 ] || fail "$usage"
out=$1
tag=$2
publish=false
case "${3:-}" in
  "") ;;
  --publish) publish=true ;;
  *) fail "unknown option $3; $usage" ;;
esac
[ -d "$out" ] || fail "$out isn't a folder; $usage"

# --- The build: a clean, real build of this tag's version. ---

record="$out/build-info"
[ -f "$record" ] \
  || fail "$out has no build-info, so it isn't a release build; build it with \`scripts/release/build-macos.sh\` on the tag's commit"
field() {
  sed -n "s/^$1=//p" "$record"
}
version=$(field version)
commit=$(field commit)
[ "$(field dry_run)" = false ] \
  || fail "$out is a dry run's build, signed with a throwaway key; build the release with \`scripts/release/build-macos.sh\` without RELEASE_DRY_RUN"
[ "$(field clean)" = true ] \
  || fail "$out was built from a tree with uncommitted changes; commit or discard them, check out the tag, and build again"
[ -n "$version" ] && [ -n "$commit" ] || fail "$record has no version or commit; build again with \`scripts/release/build-macos.sh\`"
[ "$tag" = "v$version" ] \
  || fail "the build is version $version, so its tag is v$version, not $tag"

archive="$out/Orc.Notes_${version}_universal.app.tar.gz"
files=("$archive" "$archive.sig" "$out/latest.json" "$out/SHA256SUMS")
for file in "${files[@]}"; do
  [ -f "$file" ] || fail "$file is missing; build again with \`scripts/release/build-macos.sh\`"
done

# --- GitHub: logged in, public, and the tag at the built commit. ---

gh auth status >/dev/null 2>&1 \
  || fail "\`gh\` isn't logged in to GitHub; run \`gh auth login\`, then run this again"
visibility=$(gh repo view "$RELEASE_REPOSITORY" --json visibility --jq .visibility) \
  || fail "can't read $RELEASE_REPOSITORY with \`gh\`; check \`gh auth status\` can reach it"
[ "$visibility" = PUBLIC ] \
  || fail "$RELEASE_REPOSITORY is private, so installed apps couldn't download the release; it must be made public first (docs/operations/release.md#before-the-first-release)"
tag_commit=$(gh api "repos/$RELEASE_REPOSITORY/commits/$tag" --jq .sha 2>/dev/null) \
  || fail "the tag $tag isn't on GitHub; push it with \`git push origin $tag\`, then run this again"
[ "$tag_commit" = "$commit" ] \
  || fail "the tag $tag on GitHub is at $tag_commit, but this build is of $commit; check out $tag and build again"

# --- The release. ---

sums_match() {
  local downloaded
  downloaded=$(mktemp -d)
  if ! gh release download "$tag" --repo "$RELEASE_REPOSITORY" --pattern SHA256SUMS --dir "$downloaded" >/dev/null 2>&1; then
    rm -rf "$downloaded"
    return 2
  fi
  local result=0
  cmp -s "$downloaded/SHA256SUMS" "$out/SHA256SUMS" || result=1
  rm -rf "$downloaded"
  return $result
}

if state=$(gh release view "$tag" --repo "$RELEASE_REPOSITORY" --json isDraft --jq .isDraft 2>/dev/null); then
  if [ "$state" = false ]; then
    if sums_match; then
      echo "$tag is already published with these files; nothing to do."
      exit 0
    fi
    fail "$tag is already published with other files; release a new version instead of replacing one people may have installed"
  fi
  # A draft exists.
  if ! sums_match; then
    fail "a draft release for $tag holds other files, from an earlier attempt; delete it with \`gh release delete $tag --repo $RELEASE_REPOSITORY --yes\` (the tag stays), then run this again"
  fi
  if ! $publish; then
    echo "The draft for $tag already holds these files. Check it, then run this again with --publish."
    exit 0
  fi
  names=$(gh release view "$tag" --repo "$RELEASE_REPOSITORY" --json assets --jq '.assets[].name')
  for file in "${files[@]}"; do
    grep -qxF "$(basename "$file")" <<<"$names" \
      || fail "the draft for $tag has no $(basename "$file"); delete it with \`gh release delete $tag --repo $RELEASE_REPOSITORY --yes\`, then upload again without --publish"
  done
  # Beside the Mac's files, the draft must hold exactly the Linux files
  # scripts/release/publish-linux.sh attaches and the Windows files
  # scripts/release/publish-windows.sh does, and nothing else.
  linux_packages=("Orc.Notes_${version}_linux_x86_64.tar.gz" orc-notes_amd64.deb orc-notes.x86_64.rpm)
  linux_sums=SHA256SUMS-linux-x86_64
  windows_packages=(orc-notes_x64-setup.exe)
  windows_sums=SHA256SUMS-windows-x86_64
  attached=("${linux_packages[@]}" "$linux_sums" "${windows_packages[@]}" "$windows_sums")
  others=$(grep -vxF -f <(printf '%s\n' "$(basename "$archive")" "$(basename "$archive").sig" latest.json SHA256SUMS "${attached[@]}") <<<"$names" || true)
  [ -z "$others" ] \
    || fail "the draft for $tag holds files beyond the release's own; delete it with \`gh release delete $tag --repo $RELEASE_REPOSITORY --yes\`, then upload again without --publish"
  # Of the files named, those the draft lacks, on one line.
  lacking() {
    local name
    for name in "$@"; do
      grep -qxF "$name" <<<"$names" || printf '%s\n' "$name"
    done | paste -sd ' ' -
  }
  linux_lacking=$(lacking "${linux_packages[@]}" "$linux_sums")
  windows_lacking=$(lacking "${windows_packages[@]}" "$windows_sums")
  advice=
  [ -z "$linux_lacking" ] \
    || advice="the draft for $tag lacks $linux_lacking, and every release is published with its Linux files; on the Arch machine, at the tag, build them with \`scripts/release/build-linux.sh\` and attach them with \`scripts/release/publish-linux.sh target/release-bundle-linux $tag\`, which uploads only what's missing"
  [ -z "$windows_lacking" ] \
    || advice="${advice:+$advice; }the draft for $tag lacks $windows_lacking, and every release is published with its Windows files; on Windows, at the tag, build them with \`scripts/release/build-windows.sh\` and attach them with \`scripts/release/publish-windows.sh target/release-bundle-windows $tag\`, which uploads only what's missing"
  [ -z "$advice" ] || fail "$advice; then run this again"
  # The draft's files must be this build's, byte for byte, not only by name.
  draft=$(mktemp -d)
  for file in "${files[@]}"; do
    name=$(basename "$file")
    if ! gh release download "$tag" --repo "$RELEASE_REPOSITORY" --pattern "$name" --dir "$draft" >/dev/null 2>&1 \
      || ! cmp -s "$draft/$name" "$file"; then
      rm -rf "$draft"
      fail "the draft for $tag holds a $name that isn't this build's; delete it with \`gh release delete $tag --repo $RELEASE_REPOSITORY --yes\`, then upload again without --publish"
    fi
  done
  # Each package must be the one its platform's checksum file gives, and so
  # the PKGBUILD and install.md do.
  for name in "${attached[@]}"; do
    gh release download "$tag" --repo "$RELEASE_REPOSITORY" --pattern "$name" --dir "$draft" >/dev/null 2>&1 \
      || { rm -rf "$draft"; fail "can't download the draft's $name; check the draft for $tag on GitHub"; }
  done
  check_digests() {
    local sums=$1 attach=$2 name listed actual
    shift 2
    for name in "$@"; do
      listed=$(awk -v name="$name" '$2 == name { print $1 }' "$draft/$sums")
      if command -v sha256sum >/dev/null; then
        actual=$(sha256sum "$draft/$name" | awk '{ print $1 }')
      else
        actual=$(shasum -a 256 "$draft/$name" | awk '{ print $1 }')
      fi
      if [ "$listed" != "$actual" ]; then
        rm -rf "$draft"
        fail "the draft for $tag holds a $name whose digest $actual isn't the one its $sums gives; delete both with \`gh release delete-asset $tag $name --repo $RELEASE_REPOSITORY --yes\` and \`gh release delete-asset $tag $sums --repo $RELEASE_REPOSITORY --yes\`, attach them again with $attach, then run this again"
      fi
    done
  }
  check_digests "$linux_sums" "\`scripts/release/publish-linux.sh <release out dir> $tag\` on the Arch machine" "${linux_packages[@]}"
  check_digests "$windows_sums" "\`scripts/release/publish-windows.sh <release out dir> $tag\`" "${windows_packages[@]}"
  rm -rf "$draft"
  gh release edit "$tag" --repo "$RELEASE_REPOSITORY" --draft=false --latest
  echo "Published $tag as the latest release."
  exit 0
fi

$publish && fail "there's no draft release for $tag to publish; upload it first by running this without --publish"

gh release create "$tag" --repo "$RELEASE_REPOSITORY" --draft --verify-tag \
  --title "Orc Notes $version" --generate-notes "${files[@]}"
echo "Uploaded $tag as a draft. Check it, then run this again with --publish."
