#!/usr/bin/env bash
# Attach the Linux release files to the tag's GitHub Release, from the
# owner's Arch machine with the owner's own `gh` login
# (docs/operations/release.md, ADR 0014).
#
#   scripts/release/publish-linux.sh <release out dir> <tag>
#
# It attaches only a clean, real Linux build (not a dry run) of the tag's
# commit on GitHub, into a public repository. It adds
# Orc.Notes_<version>_linux_x86_64.tar.gz, orc-notes_amd64.deb,
# orc-notes.x86_64.rpm, and SHA256SUMS-linux-x86_64 to the release the Mac
# flow made for the tag (scripts/release/publish-release.sh), which publishes
# only once they're attached, so it is normally still a draft; it also
# attaches to a release published before that rule (ADRs 0014 and 0020). It
# never creates a
# release and never replaces or deletes a file: a release holding a Linux
# file with other bytes is refused before anything is uploaded. After
# uploading, it downloads each file and compares it byte for byte with this
# build's. If the release already holds all four files with these bytes, it
# changes nothing and succeeds, so it can be rerun. The Mac's SHA256SUMS is
# never touched.
set -euo pipefail

: "${RELEASE_REPOSITORY:=Hexsis-LLC/orc-notes}"

fail() {
  echo "publish-linux: $*" >&2
  exit 1
}

usage="usage: publish-linux.sh <release out dir> <tag>"
[ $# -eq 2 ] || fail "$usage"
out=$1
tag=$2
[ -d "$out" ] || fail "$out isn't a folder; $usage"

# --- The build: a clean, real Linux build of this tag's version. ---

record="$out/build-info"
[ -f "$record" ] \
  || fail "$out has no build-info, so it isn't a release build; build it with \`scripts/release/build-linux.sh\` on the tag's commit"
field() {
  sed -n "s/^$1=//p" "$record"
}
[ "$(field platform)" = linux-x86_64 ] \
  || fail "$out isn't a Linux build; build the Linux release with \`scripts/release/build-linux.sh\` on the tag's commit"
version=$(field version)
commit=$(field commit)
[ "$(field dry_run)" = false ] \
  || fail "$out is a dry run's build, which is never published; build the release with \`scripts/release/build-linux.sh\` without RELEASE_DRY_RUN"
[ "$(field clean)" = true ] \
  || fail "$out was built from a tree with uncommitted changes; commit or discard them, check out the tag, and build again"
[ -n "$version" ] && [ -n "$commit" ] \
  || fail "$record has no version or commit; build again with \`scripts/release/build-linux.sh\`"
[ "$tag" = "v$version" ] \
  || fail "the build is version $version, so its tag is v$version, not $tag"

tarball_name="Orc.Notes_${version}_linux_x86_64.tar.gz"
deb_name=orc-notes_amd64.deb
rpm_name=orc-notes.x86_64.rpm
sums_name=SHA256SUMS-linux-x86_64
names=("$tarball_name" "$deb_name" "$rpm_name" "$sums_name")
for name in "${names[@]}"; do
  [ -f "$out/$name" ] || fail "$out/$name is missing; build again with \`scripts/release/build-linux.sh\`"
done
# The checksum file must give each package's own digest, as the PKGBUILD and
# install.md will.
for name in "$tarball_name" "$deb_name" "$rpm_name"; do
  listed=$(awk -v name="$name" '$2 == name { print $1 }' "$out/$sums_name")
  # sha256sum on Linux; shasum where it's missing, so the tests run on the Mac.
  if command -v sha256sum >/dev/null; then
    actual=$(sha256sum "$out/$name" | awk '{ print $1 }')
  else
    actual=$(shasum -a 256 "$out/$name" | awk '{ print $1 }')
  fi
  [ "$listed" = "$actual" ] \
    || fail "$out/$sums_name doesn't give $name's digest $actual; build again with \`scripts/release/build-linux.sh\`"
done

# --- GitHub: logged in, public, and the tag at the built commit. ---

gh auth status >/dev/null 2>&1 \
  || fail "\`gh\` isn't logged in to GitHub; run \`gh auth login\`, then run this again"
visibility=$(gh repo view "$RELEASE_REPOSITORY" --json visibility --jq .visibility) \
  || fail "can't read $RELEASE_REPOSITORY with \`gh\`; check \`gh auth status\` can reach it"
[ "$visibility" = PUBLIC ] \
  || fail "$RELEASE_REPOSITORY is private, so nobody could download the release; it must be made public first (docs/operations/release.md#before-the-first-release)"
tag_commit=$(gh api "repos/$RELEASE_REPOSITORY/commits/$tag" --jq .sha 2>/dev/null) \
  || fail "the tag $tag isn't on GitHub; push it with \`git push origin $tag\`, then run this again"
[ "$tag_commit" = "$commit" ] \
  || fail "the tag $tag on GitHub is at $tag_commit, but this build is of $commit; check out $tag and build again"

# --- The release: the Mac flow's draft, or one published before the rule. ---

gh release view "$tag" --repo "$RELEASE_REPOSITORY" --json isDraft --jq .isDraft >/dev/null 2>&1 \
  || fail "$RELEASE_REPOSITORY has no release $tag; the Mac flow makes it first: run \`scripts/release/publish-release.sh <release out dir> $tag\` on the Mac, then run this again"
assets=$(gh release view "$tag" --repo "$RELEASE_REPOSITORY" --json assets --jq '.assets[].name') \
  || fail "can't list the release $tag's files with \`gh\`; check \`gh auth status\` can reach $RELEASE_REPOSITORY"

work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT

# Whether the release's file `name` holds this build's bytes: 0 when it
# does, 1 when its bytes differ, 2 when it can't be downloaded, which says
# nothing about its bytes.
same_as_build() {
  local name=$1 into
  into=$(mktemp -d "$work/download.XXXXXX")
  gh release download "$tag" --repo "$RELEASE_REPOSITORY" --pattern "$name" --dir "$into" >/dev/null 2>&1 \
    || return 2
  cmp -s "$into/$name" "$out/$name"
}

# What to do about a release file with other bytes than this build's. The
# release may have been published since this run began, so the advice reads
# its state again: a published file is never deleted.
other_bytes() {
  local name=$1 now
  now=$(gh release view "$tag" --repo "$RELEASE_REPOSITORY" --json isDraft --jq .isDraft 2>/dev/null) \
    || fail "the release $tag holds a $name that isn't this build's, and its state can't be read now; check the release on GitHub"
  if [ "$now" = true ]; then
    fail "the draft release $tag holds a $name that isn't this build's; delete it with \`gh release delete-asset $tag $name --repo $RELEASE_REPOSITORY --yes\`, then run this again"
  fi
  fail "the published release $tag holds a $name that isn't this build's, and a published file is never replaced; release a new version instead"
}

# Stops unless the release's file `name` is this build's, with advice for
# what it found. `stage` is before or after this run's upload, which says
# what a failed download has changed.
require_same() {
  local name=$1 stage=$2 status=0
  same_as_build "$name" || status=$?
  case $status in
    0) ;;
    1) other_bytes "$name" ;;
    *)
      if [ "$stage" = before ]; then
        fail "can't download $name from the release $tag to compare it with this build's, so nothing was changed; check \`gh auth status\` and the release on GitHub, then run this again"
      fi
      fail "uploaded $name to the release $tag, but can't download it back to compare it with this build's; check \`gh auth status\` and the release on GitHub, then run this again, which compares the files already there"
      ;;
  esac
}

# Every check before any upload: a release file with other bytes stops it all.
missing=()
for name in "${names[@]}"; do
  if grep -qxF "$name" <<<"$assets"; then
    require_same "$name" before
  else
    missing+=("$name")
  fi
done
if [ ${#missing[@]} -eq 0 ]; then
  echo "$tag already holds this build's Linux files; nothing to do."
  exit 0
fi

uploads=()
for name in "${missing[@]}"; do
  uploads+=("$out/$name")
done
gh release upload "$tag" --repo "$RELEASE_REPOSITORY" "${uploads[@]}" \
  || fail "uploading to $tag failed; check the release on GitHub, then run this again, which uploads only what's missing"

# Each uploaded file, downloaded back, must be this build's byte for byte.
for name in "${missing[@]}"; do
  require_same "$name" after
done

echo "Attached ${missing[*]} to the release $tag."
