#!/usr/bin/env bash
# Publish a built release as a GitHub Release (docs/operations/release.md).
#
#   scripts/release/publish-release.sh <release out dir> <tag>
#
# Needs `gh` with GH_TOKEN and GH_REPO set. It creates the release as a draft
# with every file, then publishes it as the latest, so the updater never sees
# a release without its manifest. If the tag's release is already published
# with the same SHA256SUMS, it changes nothing and succeeds, so the publish
# job can be rerun after a later step fails; any other existing release is
# refused.
set -euo pipefail

fail() {
  echo "publish-release: $*" >&2
  exit 1
}

[ $# -eq 2 ] || fail "usage: publish-release.sh <release out dir> <tag>"
out=$1
tag=$2
version=${tag#v}
[ -f "$out/SHA256SUMS" ] && [ -f "$out/latest.json" ] || fail "$out isn't a built release: it has no SHA256SUMS or latest.json"
archive=$(ls "$out"/*_universal.app.tar.gz)

if state=$(gh release view "$tag" --json isDraft --jq '.isDraft' 2>/dev/null); then
  if [ "$state" = true ]; then
    fail "a draft release for $tag exists from an earlier attempt; delete it with \`gh release delete $tag --yes\` (the tag stays), then rerun this job"
  fi
  published=$(mktemp -d)
  trap 'rm -rf "$published"' EXIT
  gh release download "$tag" --pattern SHA256SUMS --dir "$published" \
    || fail "the published release $tag has no SHA256SUMS; check it by hand before releasing again"
  if cmp -s "$published/SHA256SUMS" "$out/SHA256SUMS"; then
    echo "$tag is already published with these files; nothing to do."
    exit 0
  fi
  fail "$tag is already published with other files; tag a new version instead of replacing a release people may have installed"
fi

gh release create "$tag" --draft --verify-tag \
  --title "Orc Notes $version" --generate-notes \
  "$archive" "$archive.sig" "$out/latest.json" "$out/SHA256SUMS"
gh release edit "$tag" --draft=false --latest
echo "Published $tag."
