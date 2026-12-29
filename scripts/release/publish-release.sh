#!/usr/bin/env bash
# Check the tag's draft GitHub Release, and publish it as the latest release
# (docs/operations/release.md). The release workflow runs it once an owner
# approves the release; it also runs from the terminal with your own `gh`
# login.
#
#   scripts/release/publish-release.sh <tag>                   check the draft
#   scripts/release/publish-release.sh <tag> --publish         check it, then publish it
#   scripts/release/publish-release.sh <tag> --before-approval check that a run can start on the release
#   scripts/release/publish-release.sh <tag> --before-signing  check that the release can be finished
#   scripts/release/publish-release.sh <tag> --files <folder>...
#                                      check built files as a draft's; never publishes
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
#   update with any of them wrong would leave installed apps unable to update;
# - no newer release is out, since publishing makes this one the latest. It's
#   checked twice, the second time right before publishing, because the runs
#   of two tags may publish side by side.
#
# The scripts that attach the files already refused a dry run's build, a
# changed tree, and another commit than the tag's. A release already
# published is left as it is, so this can be rerun. RELEASE_TOOLS names the
# release-tools command to run in place of `cargo run -p release-tools`.
#
# --before-approval and --before-signing only read. The workflow runs the first
# before an owner is asked, and the second once one has approved, before
# anything is signed. Both refuse a release that couldn't be finished: no
# draft, a draft without notes or with a foreign file, a newer release already
# out, a file whose upload broke off, or only some of the seven files one
# signing makes, which can't be signed again without deleting them.
#
# --before-approval also refuses a published release, and a draft that holds
# any of the release's files: whenever it runs, the builds beside it have
# attached nothing yet, so another build made them. --before-signing does so
# on a run's first attempt alone (GITHUB_RUN_ATTEMPT is 1), since a rerun goes
# on with what the attempt before it attached. Each prints what is left to do,
# one word on standard output:
#
#   sign       sign, attach, and publish
#   publish    the signed files are attached: attach what's missing, and publish
#   published  the release is published; only the tap may be left
#
# --files makes the checks of the files alone, on a build's folders, for the
# workflow's dry run. It never asks GitHub anything. Only there may
# RELEASE_PUBLIC_KEY_FILE name another public key, the dry run's throwaway one.
set -euo pipefail

: "${RELEASE_REPOSITORY:=Hexsis-LLC/orc-notes}"
: "${RELEASE_TOOLS:=}"

fail() {
  echo "publish-release: $*" >&2
  exit 1
}

usage="usage: publish-release.sh <tag> [--publish | --before-approval | --before-signing | --files <folder>...]"
[ $# -ge 1 ] || fail "$usage"
tag=$1
folders=()
# Whether this run's builds can't have been attached or published yet.
new_run=false
case "${2:-}" in
  "") mode=check ;;
  --publish) mode=publish ;;
  --before-approval)
    mode=before-signing
    new_run=true
    ;;
  --before-signing)
    mode=before-signing
    if [ "${GITHUB_RUN_ATTEMPT:-}" = 1 ]; then new_run=true; fi
    ;;
  --files)
    mode=files
    [ $# -ge 3 ] || fail "--files needs the folders that hold the built files; $usage"
    for folder in "${@:3}"; do
      folders+=("$(cd "$folder" 2>/dev/null && pwd)") || fail "$folder isn't a folder; $usage"
    done
    ;;
  *) fail "unknown option $2; $usage" ;;
esac
[ $# -le 2 ] || [ "$mode" = files ] || fail "$usage"
[[ $tag =~ ^v[0-9]+\.[0-9]+\.[0-9]+$ ]] || fail "$tag isn't a release tag, such as v0.8.0; $usage"
version=${tag#v}
cd "$(git -C "$(dirname "${BASH_SOURCE[0]}")" rev-parse --show-toplevel)"
# shellcheck source=scripts/release/newer-version.sh
. scripts/release/newer-version.sh
public_key=packaging/updater/update-key.pub
source="the draft for $tag"
if [ "$mode" = files ]; then
  public_key=${RELEASE_PUBLIC_KEY_FILE:-$public_key}
  source="the build of $tag"
fi

# --- The release's files. ---

archive="Orc.Notes_${version}_universal.app.tar.gz"
mac_files=("$archive" "$archive.sig" latest.json SHA256SUMS)
linux_files=("Orc.Notes_${version}_linux_x86_64.tar.gz" orc-notes_amd64.deb orc-notes.x86_64.rpm SHA256SUMS-linux-x86_64)
installer=orc-notes_x64-setup.exe
windows_files=("$installer" "$installer.sig" SHA256SUMS-windows-x86_64)
files=("${mac_files[@]}" "${linux_files[@]}" "${windows_files[@]}")

# --- GitHub: logged in, public, the tag there, and nothing newer out. ---

state=
assets=
names=
if [ "$mode" != files ]; then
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
fi
if [ "$state" = false ]; then
  if $new_run; then
    fail "$tag is already published, and a published release's files never change, so there is nothing to build or sign; if the Homebrew tap is behind, finish it with \`scripts/release/update-tap.sh $tag --push\`"
  elif [ "$mode" = before-signing ]; then
    echo published
  else
    echo "$tag is already published; nothing to do."
  fi
  exit 0
fi

# Stops when a newer release than this one is published.
refuse_when_a_newer_is_out() {
  local published newest name
  published=$(gh release list --repo "$RELEASE_REPOSITORY" --exclude-drafts --exclude-pre-releases --limit 100 --json tagName --jq '.[].tagName') \
    || fail "can't list $RELEASE_REPOSITORY's releases with \`gh\`; check \`gh auth status\` can reach it"
  newest=$version
  while IFS= read -r name; do
    [[ $name =~ ^v[0-9]+\.[0-9]+\.[0-9]+$ ]] || continue
    if newer_version "${name#v}" "$newest"; then newest=${name#v}; fi
  done <<<"$published"
  [ "$newest" = "$version" ] \
    || fail "v$newest is already published and is newer than $tag, and publishing $tag would make the older one the latest; release its changes as a version after $newest, and delete this draft with \`gh release delete $tag --repo $RELEASE_REPOSITORY --yes\`"
}
if [ "$mode" != files ]; then
  refuse_when_a_newer_is_out
  # Each file's state, uploaded unless its upload broke off, and its name.
  assets=$(gh release view "$tag" --repo "$RELEASE_REPOSITORY" --json assets --jq '.assets[] | .state + " " + .name') \
    || fail "can't list the draft for $tag with \`gh\`; check \`gh auth status\` can reach $RELEASE_REPOSITORY"
  names=$(cut -d ' ' -f 2- <<<"$assets")
fi

# --- The draft holds the release's files, and nothing else. ---

# The release's files the draft holds already.
held=()
for name in "${files[@]}"; do
  if grep -qxF "$name" <<<"$names"; then held+=("$name"); fi
done
# How to have the workflow finish the draft. Only the run that attached files
# goes on with them; a new run starts from a draft without any.
if [ ${#held[@]} -eq 0 ]; then
  by_workflow="run the release workflow with \`gh workflow run release.yml --repo $RELEASE_REPOSITORY --ref $tag\`"
else
  by_workflow="rerun the release run's \`sign and publish\` job with \`gh run rerun <run id> --failed --repo $RELEASE_REPOSITORY\`"
fi
# <file>...
delete_files() {
  echo "\`for file in $*; do gh release delete-asset $tag \"\$file\" --repo $RELEASE_REPOSITORY --yes; done\`"
}
# How to replace the Mac's and the Windows files, always together: one run of
# sign-updates.sh signs both updates, and latest.json, among the Mac's files,
# carries both signatures. Signing again for one platform would leave the
# other's signature in the draft different from the one latest.json gives.
# Given <file>..., it deletes those with them.
replace_updates() {
  local signed=("$@") name delete=""
  if [ "$mode" = files ]; then
    echo "build both and sign them together again with \`scripts/release/sign-updates.sh\`"
    return
  fi
  for name in "${windows_files[@]}" "${mac_files[@]}"; do
    if grep -qxF "$name" <<<"$names"; then signed+=("$name"); fi
  done
  if [ ${#signed[@]} -gt 0 ]; then
    delete="delete those the draft holds with $(delete_files "${signed[@]}"), then "
  fi
  echo "the Mac's and the Windows update are signed together, so replace both platforms' files: ${delete}$by_workflow, or, at the tag, build them with \`scripts/release/build-windows.sh\` and \`scripts/release/build-macos.sh\`, sign once with \`scripts/release/sign-updates.sh target/release-bundle target/release-bundle-windows\`, and attach both with \`scripts/release/publish-windows.sh target/release-bundle-windows $tag\` and \`scripts/release/publish-macos.sh target/release-bundle $tag\`; then run this again"
}
if [ "$mode" != files ]; then
  others=$(grep -vxF -f <(printf '%s\n' "${files[@]}") <<<"$names" || true)
  [ -z "$others" ] \
    || fail "the draft for $tag holds files beyond the release's own: $(tr '\n' ' ' <<<"$others"). Delete each with \`gh release delete-asset $tag <file> --repo $RELEASE_REPOSITORY --yes\`, then run this again"
fi

# --- Every file on the draft arrived whole. ---

# An upload that broke off may leave a file that GitHub lists, but that nobody
# can download. A signed one goes with every other signed file, since signing
# again makes others; a Linux one goes alone.
broken=()
broken_linux=()
for name in ${held[@]+"${held[@]}"}; do
  if grep -qxF "uploaded $name" <<<"$assets"; then continue; fi
  broken+=("$name")
  for linux in "${linux_files[@]}"; do
    if [ "$name" = "$linux" ]; then broken_linux+=("$name"); fi
  done
done
if [ ${#broken[@]} -gt 0 ]; then
  what="the draft for $tag holds ${broken[*]}, whose upload broke off, so nobody could download it"
  if $new_run; then
    fail "$what; another build made the draft's files, and a run publishes only the files it built: delete them all with $(delete_files "${held[@]}") and rerun this run's failed job with \`gh run rerun ${GITHUB_RUN_ID:-<run id>} --failed --repo $RELEASE_REPOSITORY\`, or, to go on with the run that attached them, run \`scripts/release/publish-release.sh $tag\`, which says how"
  elif [ ${#broken[@]} -eq ${#broken_linux[@]} ]; then
    fail "$what; delete it with $(delete_files "${broken_linux[@]}"), then $by_workflow, or, at the tag, attach it again with \`scripts/release/publish-linux.sh target/release-bundle-linux $tag\`, then run this again"
  else
    fail "$what; $(replace_updates ${broken_linux[@]+"${broken_linux[@]}"})"
  fi
fi

# --- Before signing: can this release be finished? ---

if [ "$mode" = before-signing ]; then
  notes=$(gh release view "$tag" --repo "$RELEASE_REPOSITORY" --json body --jq .body) \
    || fail "can't read the draft for $tag's notes with \`gh\`; check \`gh auth status\` can reach $RELEASE_REPOSITORY"
  [[ $notes =~ [^[:space:]] ]] \
    || fail "the draft for $tag has no release notes, and approving the release publishes them; add them with \`gh release edit $tag --repo $RELEASE_REPOSITORY --notes-file <notes>\`, then run this again"
  if $new_run && [ ${#held[@]} -gt 0 ]; then
    fail "the draft for $tag already holds ${held[*]}, which another build made, and a run publishes only the files it built; rerun the run that attached them with \`gh run rerun <run id> --failed --repo $RELEASE_REPOSITORY\`, or publish them from the terminal with \`scripts/release/publish-release.sh $tag --publish\`, or delete them with $(delete_files "${held[@]}") and rerun this run's failed job with \`gh run rerun ${GITHUB_RUN_ID:-<run id>} --failed --repo $RELEASE_REPOSITORY\`"
  fi
  attached=0
  for name in "${mac_files[@]}" "${windows_files[@]}"; do
    if grep -qxF "$name" <<<"$names"; then attached=$((attached + 1)); fi
  done
  case $attached in
    0) echo sign ;;
    7) echo publish ;;
    *) fail "the draft for $tag holds only some of the files one signing makes, and signing again would make others; $(replace_updates)" ;;
  esac
  exit 0
fi

# --- The release has every platform's files. ---

if [ "$mode" = files ]; then
  names=$(for folder in "${folders[@]}"; do (cd "$folder" && ls); done)
fi
# Stops when the release lacks one of <file>..., with <how to add them>.
require_files() {
  local advice=$1 lacking=() name
  shift
  for name in "$@"; do
    grep -qxF "$name" <<<"$names" || lacking+=("$name")
  done
  [ ${#lacking[@]} -eq 0 ] \
    || fail "$source lacks ${lacking[*]}, and every release is published with every platform's files; $advice"
}
require_files "$(replace_updates)" "${mac_files[@]}" "${windows_files[@]}"
require_files "$by_workflow, or, at the tag, build them with \`scripts/release/build-linux.sh\` and attach them with \`scripts/release/publish-linux.sh target/release-bundle-linux $tag\`, which uploads only what's missing, then run this again" \
  "${linux_files[@]}"

# --- Each file is the one its checksum file gives. ---

# In TMPDIR, by name: a Mac's `mktemp -d` alone ignores it.
draft=$(mktemp -d "${TMPDIR:-/tmp}/publish-release.XXXXXX")
trap 'rm -rf "${draft:?}"' EXIT
for name in "${files[@]}"; do
  if [ "$mode" = files ]; then
    for folder in "${folders[@]}"; do
      [ ! -f "$folder/$name" ] || cp "$folder/$name" "$draft/$name"
    done
    continue
  fi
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
      advice="delete both with \`gh release delete-asset $tag $name --repo $RELEASE_REPOSITORY --yes\` and \`gh release delete-asset $tag $sums --repo $RELEASE_REPOSITORY --yes\`, attach them again with \`scripts/release/publish-linux.sh <release out dir> $tag\` or by rerunning the release run's \`sign and publish\` job, then run this again"
    else
      advice=$(replace_updates)
    fi
    fail "$source holds a $name whose digest $actual isn't the one its $sums gives; $advice"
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
  release_tools verify-signature --public-key-file "$public_key" \
    --signature-file "$draft/$1.sig" --file "$draft/$1" >/dev/null \
    || fail "$source holds a $1 that isn't signed by the key the app embeds, $public_key, so no installed app could update; make sure the updater's key is the right one (docs/operations/release.md#the-updaters-key); $(replace_updates)"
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
  || fail "$source holds a latest.json that is wrong in $wrong: it must name version $version, and give macOS its $archive and Windows its $installer, each with that file's signature, so installed apps couldn't update; $(replace_updates)"

case $mode in
  check)
    echo "The draft for $tag holds every platform's files, each as its checksum file gives it. Run this again with --publish to publish it."
    exit 0
    ;;
  files)
    echo "The build of $tag has every platform's files, each as its checksum file gives it and as an installed app would take it. Nothing was published."
    exit 0
    ;;
esac
# Again, since the downloads and checks take a while, and another tag's run may
# have published in the meantime.
refuse_when_a_newer_is_out
gh release edit "$tag" --repo "$RELEASE_REPOSITORY" --draft=false --latest
echo "Published $tag as the latest release."
