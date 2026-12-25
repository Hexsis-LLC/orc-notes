#!/usr/bin/env bash
# Check the tag's draft GitHub Release, and publish it as the latest release,
# from the terminal with your own `gh` login (docs/operations/release.md).
#
#   scripts/release/publish-release.sh <tag>             check the draft
#   scripts/release/publish-release.sh <tag> --publish   check it, then publish it
#
# It needs no build folder: it downloads the draft's files and checks them.
# A draft is published only when:
#
# - it holds exactly the release's files, every platform's: the Mac's four
#   (scripts/release/publish-macos.sh), the four Linux files
#   (scripts/release/publish-linux.sh), and the three Windows files
#   (scripts/release/publish-windows.sh). There is no way to publish without
#   one of them: every release ships for macOS, Linux, and Windows together
#   (docs/product-decisions.md);
# - each file has the digest its platform's checksum file gives;
# - the Mac's and the Windows update's signatures verify with the key the app
#   embeds, packaging/updater/update-key.pub, and latest.json names this
#   version and gives each platform its own file and signature, since an
#   update with any of them wrong would leave installed apps unable to update.
#
# The scripts that attach the files already refused a dry run's build, a
# changed tree, and another commit than the tag's. A release already
# published is left as it is, so this can be rerun. RELEASE_TOOLS names the
# release-tools command to run in place of `cargo run -p release-tools`.
set -euo pipefail

: "${RELEASE_REPOSITORY:=Hexsis-LLC/orc-notes}"
: "${RELEASE_TOOLS:=}"

fail() {
  echo "publish-release: $*" >&2
  exit 1
}

usage="usage: publish-release.sh <tag> [--publish]"
[ $# -eq 1 ] || [ $# -eq 2 ] || fail "$usage"
tag=$1
publish=false
case "${2:-}" in
  "") ;;
  --publish) publish=true ;;
  *) fail "unknown option $2; $usage" ;;
esac
[[ $tag =~ ^v[0-9]+\.[0-9]+\.[0-9]+$ ]] || fail "$tag isn't a release tag, such as v0.8.0; $usage"
version=${tag#v}
cd "$(git -C "$(dirname "${BASH_SOURCE[0]}")" rev-parse --show-toplevel)"

# --- GitHub: logged in, public, and the tag there. ---

gh auth status >/dev/null 2>&1 \
  || fail "\`gh\` isn't logged in to GitHub; run \`gh auth login\`, then run this again"
visibility=$(gh repo view "$RELEASE_REPOSITORY" --json visibility --jq .visibility) \
  || fail "can't read $RELEASE_REPOSITORY with \`gh\`; check \`gh auth status\` can reach it"
[ "$visibility" = PUBLIC ] \
  || fail "$RELEASE_REPOSITORY is private, so installed apps couldn't download the release; it must be made public first (docs/operations/release.md#before-the-first-release)"
gh api "repos/$RELEASE_REPOSITORY/commits/$tag" --jq .sha >/dev/null 2>&1 \
  || fail "the tag $tag isn't on GitHub; push it with \`git push origin $tag\`, then run this again"

state=$(gh release view "$tag" --repo "$RELEASE_REPOSITORY" --json isDraft --jq .isDraft 2>/dev/null) \
  || fail "$RELEASE_REPOSITORY has no release $tag; make its draft with \`gh release create $tag --repo $RELEASE_REPOSITORY --draft --verify-tag --title \"Orc Notes $version\" --notes-file <notes>\`, then run the release workflow, \`gh workflow run release.yml --repo $RELEASE_REPOSITORY --ref $tag\`"
if [ "$state" = false ]; then
  echo "$tag is already published; nothing to do."
  exit 0
fi

# --- The draft holds every platform's files, and nothing else. ---

archive="Orc.Notes_${version}_universal.app.tar.gz"
mac_files=("$archive" "$archive.sig" latest.json SHA256SUMS)
linux_files=("Orc.Notes_${version}_linux_x86_64.tar.gz" orc-notes_amd64.deb orc-notes.x86_64.rpm SHA256SUMS-linux-x86_64)
installer=orc-notes_x64-setup.exe
windows_files=("$installer" "$installer.sig" SHA256SUMS-windows-x86_64)
files=("${mac_files[@]}" "${linux_files[@]}" "${windows_files[@]}")

names=$(gh release view "$tag" --repo "$RELEASE_REPOSITORY" --json assets --jq '.assets[].name') \
  || fail "can't list the draft for $tag with \`gh\`; check \`gh auth status\` can reach $RELEASE_REPOSITORY"
workflow="\`gh workflow run release.yml --repo $RELEASE_REPOSITORY --ref $tag\`"
# How to replace the Mac's and the Windows files, always together: one run of
# sign-updates.sh signs both updates, and latest.json, among the Mac's files,
# carries both signatures. Signing again for one platform would leave the
# other's signature in the draft different from the one latest.json gives.
replace_updates() {
  local held=() name delete=""
  for name in "${windows_files[@]}" "${mac_files[@]}"; do
    if grep -qxF "$name" <<<"$names"; then held+=("$name"); fi
  done
  if [ ${#held[@]} -gt 0 ]; then
    delete="delete those the draft holds with \`for file in ${held[*]}; do gh release delete-asset $tag \"\$file\" --repo $RELEASE_REPOSITORY --yes; done\`, then "
  fi
  echo "the Mac's and the Windows update are signed together, so replace both platforms' files: ${delete}rerun the release run's \`sign and attach\` job, or run the release workflow with $workflow, or, at the tag, build them with \`scripts/release/build-windows.sh\` and \`scripts/release/build-macos.sh\`, sign once with \`scripts/release/sign-updates.sh target/release-bundle target/release-bundle-windows\`, and attach both with \`scripts/release/publish-windows.sh target/release-bundle-windows $tag\` and \`scripts/release/publish-macos.sh target/release-bundle $tag\`; then run this again"
}
# Stops when the draft lacks one of <file>..., with <how to add them>.
require_files() {
  local advice=$1 lacking=() name
  shift
  for name in "$@"; do
    grep -qxF "$name" <<<"$names" || lacking+=("$name")
  done
  [ ${#lacking[@]} -eq 0 ] \
    || fail "the draft for $tag lacks ${lacking[*]}, and every release is published with every platform's files; $advice"
}
require_files "$(replace_updates)" "${mac_files[@]}" "${windows_files[@]}"
require_files "run the release workflow with $workflow, or, at the tag, build them with \`scripts/release/build-linux.sh\` and attach them with \`scripts/release/publish-linux.sh target/release-bundle-linux $tag\`, which uploads only what's missing, then run this again" \
  "${linux_files[@]}"
others=$(grep -vxF -f <(printf '%s\n' "${files[@]}") <<<"$names" || true)
[ -z "$others" ] \
  || fail "the draft for $tag holds files beyond the release's own: $(tr '\n' ' ' <<<"$others"). Delete each with \`gh release delete-asset $tag <file> --repo $RELEASE_REPOSITORY --yes\`, then run this again"

# --- Each file is the one its checksum file gives. ---

draft=$(mktemp -d)
trap 'rm -rf "${draft:?}"' EXIT
for name in "${files[@]}"; do
  gh release download "$tag" --repo "$RELEASE_REPOSITORY" --pattern "$name" --dir "$draft" >/dev/null 2>&1 \
    || fail "can't download the draft's $name; check the draft for $tag on GitHub, then run this again"
done
sha256_of() {
  if command -v sha256sum >/dev/null; then
    sha256sum "$1" | awk '{ print $1 }'
  else
    shasum -a 256 "$1" | awk '{ print $1 }'
  fi
}
# <checksum file> <file>...
check_digests() {
  local sums=$1 name listed actual advice
  shift
  for name in "$@"; do
    listed=$(awk -v name="$name" '$2 == name { print $1 }' "$draft/$sums")
    actual=$(sha256_of "$draft/$name")
    [ "$listed" != "$actual" ] || continue
    if [ "$sums" = SHA256SUMS-linux-x86_64 ]; then
      advice="delete both with \`gh release delete-asset $tag $name --repo $RELEASE_REPOSITORY --yes\` and \`gh release delete-asset $tag $sums --repo $RELEASE_REPOSITORY --yes\`, attach them again with \`scripts/release/publish-linux.sh <release out dir> $tag\` or the release workflow, then run this again"
    else
      advice=$(replace_updates)
    fi
    fail "the draft for $tag holds a $name whose digest $actual isn't the one its $sums gives; $advice"
  done
}
check_digests SHA256SUMS "${mac_files[@]:0:3}"
check_digests SHA256SUMS-linux-x86_64 "${linux_files[@]:0:3}"
check_digests SHA256SUMS-windows-x86_64 "${windows_files[@]:0:2}"

# --- Installed apps can update to it. ---

release_tools() {
  if [ -n "$RELEASE_TOOLS" ]; then
    "$RELEASE_TOOLS" "$@"
  else
    cargo run --quiet --locked -p release-tools -- "$@"
  fi
}
check_signature() {
  release_tools verify-signature --public-key-file packaging/updater/update-key.pub \
    --signature-file "$draft/$1.sig" --file "$draft/$1" >/dev/null \
    || fail "the draft for $tag holds a $1 that isn't signed by the key the app embeds, packaging/updater/update-key.pub, so no installed app could update; make sure the updater's key is the right one (docs/operations/release.md#the-updaters-key); $(replace_updates)"
}
check_signature "$archive"
check_signature "$installer"
# The updater on each platform reads its own entry, so each is compared with
# its own file.
wrong=$(node -e '
  const fs = require("fs");
  const [draft, version, downloads, archive, installer] = process.argv.slice(1);
  const update = (file) => ({
    url: downloads + "/" + file,
    signature: fs.readFileSync(draft + "/" + file + ".sig", "utf8").trim(),
  });
  const expected = { "windows-x86_64": update(installer) };
  for (const arch of ["aarch64", "x86_64"])
    for (const bundle of ["", "-app"]) expected["darwin-" + arch + bundle] = update(archive);
  const read = JSON.parse(fs.readFileSync(draft + "/latest.json", "utf8"));
  const found = read.platforms ?? {};
  const wrong = Object.keys({ ...expected, ...found }).filter((name) =>
    !expected[name] || found[name]?.url !== expected[name].url
      || found[name].signature !== expected[name].signature);
  if (read.version !== version) wrong.unshift("version");
  console.log(wrong.join(", "));
' "$draft" "$version" "https://github.com/$RELEASE_REPOSITORY/releases/download/$tag" "$archive" "$installer" 2>/dev/null) \
  || wrong="its JSON"
[ -z "$wrong" ] \
  || fail "the draft for $tag holds a latest.json that is wrong in $wrong: it must name version $version, and give macOS its $archive and Windows its $installer, each with that file's signature, so installed apps couldn't update; $(replace_updates)"

if ! $publish; then
  echo "The draft for $tag holds every platform's files, each as its checksum file gives it. Run this again with --publish to publish it."
  exit 0
fi
gh release edit "$tag" --repo "$RELEASE_REPOSITORY" --draft=false --latest
echo "Published $tag as the latest release."
