# shellcheck shell=bash
# Attach one platform's release files to the tag's GitHub Release: the steps
# scripts/release/publish-macos.sh, publish-linux.sh, and publish-windows.sh
# share, which source this file with their arguments
# (docs/operations/release.md, ADRs 0013, 0014, 0020, and 0032). It isn't run
# by itself.
#
# It attaches only a clean, real build of the tag's commit on GitHub, into a
# public repository, to the release made for the tag with `gh release create`.
# It never creates a release and never replaces or deletes a file: a release holding
# one of the files with other bytes is refused before anything is uploaded.
# After uploading, it downloads each file and compares it byte for byte with
# this build's. If the release already holds every file with these bytes, it
# changes nothing and succeeds, so it can be rerun.
#
# With --check as the third argument it makes every check it can without the
# tag's release, and stops before it reads one, changing nothing. The release
# workflow's dry run uses it. Only there may the build be a dry run's, and its
# commit is compared with this checkout's in place of the tag's on GitHub.
#
# The script that sources it sets:
#   attach_script     its own name, without .sh, for messages
#   attach_system     the system's name, for messages
#   attach_platform   the platform its build record names
#   attach_build      the script that builds its files
#   attach_names      a function that, given the version, sets packages, the
#                     files its checksum file lists, and sums_name, that file

# shellcheck disable=SC2154 # those are set by the script that sources this

: "${RELEASE_REPOSITORY:=Hexsis-LLC/orc-notes}"

fail() {
  echo "$attach_script: $*" >&2
  exit 1
}

usage="usage: $attach_script.sh <release out dir> <tag> [--check]"
[ $# -eq 2 ] || [ $# -eq 3 ] || fail "$usage"
check=false
case "${3:-}" in
  "") ;;
  --check) check=true ;;
  *) fail "unknown option $3; $usage" ;;
esac
out=$1
tag=$2
[ -d "$out" ] || fail "$out isn't a folder; $usage"

# --- The build: a clean, real build of this tag's version. ---

record="$out/build-info"
[ -f "$record" ] \
  || fail "$out has no build-info, so it isn't a release build; build it with \`$attach_build\` on the tag's commit"
field() {
  sed -n "s/^$1=//p" "$record"
}
[ "$(field platform)" = "$attach_platform" ] \
  || fail "$out isn't a $attach_system build; build the $attach_system release with \`$attach_build\` on the tag's commit"
version=$(field version)
commit=$(field commit)
[ "$(field dry_run)" = false ] || $check \
  || fail "$out is a dry run's build, which is never published; build the release with \`$attach_build\` without RELEASE_DRY_RUN"
[ "$(field clean)" = true ] \
  || fail "$out was built from a tree with uncommitted changes; commit or discard them, check out the tag, and build again"
[ -n "$version" ] && [ -n "$commit" ] \
  || fail "$record has no version or commit; build again with \`$attach_build\`"
[ "$tag" = "v$version" ] \
  || fail "the build is version $version, so its tag is v$version, not $tag"

attach_names "$version"
names=("${packages[@]}" "$sums_name")
for name in "${names[@]}"; do
  [ -f "$out/$name" ] || fail "$out/$name is missing; build again with \`$attach_build\`"
done
# The checksum file must give each package's own digest.
for name in "${packages[@]}"; do
  listed=$(awk -v name="$name" '$2 == name { print $1 }' "$out/$sums_name")
  # shasum where sha256sum is missing, as on an older Mac.
  if command -v sha256sum >/dev/null; then
    actual=$(sha256sum "$out/$name" | awk '{ print $1 }')
  else
    actual=$(shasum -a 256 "$out/$name" | awk '{ print $1 }')
  fi
  [ "$listed" = "$actual" ] \
    || fail "$out/$sums_name doesn't give $name's digest $actual; build again with \`$attach_build\`"
done

# --- GitHub: logged in, public, and the tag at the built commit. ---

gh auth status >/dev/null 2>&1 \
  || fail "\`gh\` isn't logged in to GitHub; run \`gh auth login\`, then run this again"
visibility=$(gh repo view "$RELEASE_REPOSITORY" --json visibility --jq .visibility) \
  || fail "can't read $RELEASE_REPOSITORY with \`gh\`; check \`gh auth status\` can reach it"
[ "$visibility" = PUBLIC ] \
  || fail "$RELEASE_REPOSITORY is private, so nobody could download the release; it must be made public first (docs/operations/release.md#before-the-first-release)"
if $check; then
  head=$(git -C "$(dirname "${BASH_SOURCE[0]}")" rev-parse HEAD)
  [ "$commit" = "$head" ] \
    || fail "$out is a build of $commit, but this checkout is at $head; build again with \`$attach_build\`"
  echo "Checked $out: a release would attach ${names[*]}. Nothing was changed."
  exit 0
fi
tag_commit=$(gh api "repos/$RELEASE_REPOSITORY/commits/$tag" --jq .sha 2>/dev/null) \
  || fail "the tag $tag isn't on GitHub; push it with \`git push origin $tag\`, then run this again"
[ "$tag_commit" = "$commit" ] \
  || fail "the tag $tag on GitHub is at $tag_commit, but this build is of $commit; check out $tag and build again"

# --- The release: the tag's draft, or one published before every release
# --- needed every platform's files.

gh release view "$tag" --repo "$RELEASE_REPOSITORY" --json isDraft --jq .isDraft >/dev/null 2>&1 \
  || fail "$RELEASE_REPOSITORY has no release $tag; make its draft first with \`gh release create $tag --repo $RELEASE_REPOSITORY --draft --verify-tag --title \"Orc Notes $version\" --notes-file <notes>\`, then run this again"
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
  echo "$tag already holds this build's $attach_system files; nothing to do."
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
