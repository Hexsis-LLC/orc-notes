#!/usr/bin/env bash
# Sign both platforms' updates, and write the files that depend on the
# signatures: each update's .sig, latest.json, and the checksum files
# (docs/operations/release.md, ADRs 0013 and 0032).
#
#   scripts/release/sign-updates.sh <macOS build> <Windows build>
#
# <macOS build> is what scripts/release/build-macos.sh wrote, and <Windows
# build> what scripts/release/build-windows.sh wrote, both of one commit. An
# installed app reads one latest.json for every platform, so a release's
# updates are signed together; only a dry run may leave <Windows build> out.
# The release workflow runs this in its `release` environment, after an owner
# approves it; it also runs by hand. It builds nothing. It writes to:
#
# - <macOS build>: the archive's .sig, latest.json, and SHA256SUMS;
# - <Windows build>: the installer's .sig, and its digest, added to
#   SHA256SUMS-windows-x86_64.
#
# The updater's private key and its password come from one of two places:
#
# - ORCNOTES_UPDATER_KEY and ORCNOTES_UPDATER_KEY_PASSWORD, the workflow's
#   secrets, when either is set. Both leave this script's environment first
#   thing, and are written to no file;
# - otherwise the owner's files, ORCNOTES_UPDATER_KEY_FILE (default
#   ~/.orcnotes-release/updater.key) and ORCNOTES_UPDATER_KEY_PASSWORD_FILE
#   (default ~/.orcnotes-release/updater.key.password).
#
# Only Tauri's signer gets them, in its environment, never on a command line,
# and nothing prints them. A TAURI_SIGNING_PRIVATE_KEY already in the shell is
# refused, so a stray key can't sign a release.
#
# A release's signatures must verify with the key the app embeds,
# packaging/updater/update-key.pub, and its builds must come from a clean
# tree. A dry run's build must use another key, named by
# RELEASE_PUBLIC_KEY_FILE. Both are checked before the owner's files are read.
#
# RELEASE_TAURI and RELEASE_TOOLS name the Tauri CLI and the release-tools
# command to run in place of the checkout's own, `pnpm tauri` and
# `cargo run -p release-tools`: the workflow's signing job builds neither.
set -euo pipefail

: "${RELEASE_REPOSITORY:=Hexsis-LLC/orc-notes}"
: "${RELEASE_PUBLIC_KEY_FILE:=packaging/updater/update-key.pub}"
: "${RELEASE_TAURI:=}"
: "${RELEASE_TOOLS:=}"
committed_public_key=packaging/updater/update-key.pub

fail() {
  echo "sign-updates: $*" >&2
  exit 1
}

# --- The workflow's secrets, out of the environment before anything runs. ---

[ -z "${TAURI_SIGNING_PRIVATE_KEY:-}" ] && [ -z "${TAURI_SIGNING_PRIVATE_KEY_PASSWORD:-}" ] \
  || fail "TAURI_SIGNING_PRIVATE_KEY or its password is set in this shell; unset both (\`unset TAURI_SIGNING_PRIVATE_KEY TAURI_SIGNING_PRIVATE_KEY_PASSWORD\`) and name the key's file with ORCNOTES_UPDATER_KEY_FILE and ORCNOTES_UPDATER_KEY_PASSWORD_FILE instead"
if [ -n "${ORCNOTES_UPDATER_KEY+set}" ] || [ -n "${ORCNOTES_UPDATER_KEY_PASSWORD+set}" ]; then
  # A secret GitHub doesn't have arrives as an empty value.
  for name in ORCNOTES_UPDATER_KEY ORCNOTES_UPDATER_KEY_PASSWORD; do
    [ -n "${!name:-}" ] \
      || fail "$name is empty; add it to the \`release\` environment's secrets (docs/operations/release.md#the-updaters-key), or unset both to sign with the owner's files"
  done
  key=$ORCNOTES_UPDATER_KEY
  password=$ORCNOTES_UPDATER_KEY_PASSWORD
  from_files=false
else
  from_files=true
fi
unset ORCNOTES_UPDATER_KEY ORCNOTES_UPDATER_KEY_PASSWORD

# --- The builds: build-macos.sh's with its archive, and build-windows.sh's. ---

usage="usage: sign-updates.sh <macOS build> <Windows build>"
[ $# -eq 1 ] || [ $# -eq 2 ] || fail "$usage"
started_in=$PWD
cd "$(git rev-parse --show-toplevel)"
[ -f "$RELEASE_PUBLIC_KEY_FILE" ] || fail "the update public key $RELEASE_PUBLIC_KEY_FILE doesn't exist"

# The folder `$1`, as a full path, from where this was started.
folder() {
  cd "$started_in" && cd "$1" 2>/dev/null && pwd
}
# A field of the build record in the folder `$1`.
field() {
  sed -n "s/^$2=//p" "$1/build-info"
}
# Stops unless the folder `$1` holds a build that may be signed:
# <folder> <platform> <system> <build script>.
check_build() {
  local build=$1 platform=$2 system=$3 script=$4
  [ -f "$build/build-info" ] || fail "$build has no build-info, so it isn't a build; build it with \`$script\`"
  [ "$(field "$build" platform)" = "$platform" ] \
    || fail "$build isn't a $system build; build it with \`$script\`"
  # An installed app accepts whatever the real key signs, so it signs only a
  # build that may be released: never a dry run's, or one of a changed tree.
  case "$(field "$build" dry_run)" in
    true)
      ! cmp -s "$RELEASE_PUBLIC_KEY_FILE" "$committed_public_key" \
        || fail "$build is a dry run's build, which the updater's key never signs; build the release with \`$script\` without RELEASE_DRY_RUN, or sign with a throwaway key and name its public key with RELEASE_PUBLIC_KEY_FILE"
      ;;
    false)
      [ "$(field "$build" clean)" = true ] \
        || fail "$build was built from a tree with uncommitted changes, so it isn't signed; commit or discard them, and build again with \`$script\`"
      cmp -s "$RELEASE_PUBLIC_KEY_FILE" "$committed_public_key" \
        || fail "RELEASE_PUBLIC_KEY_FILE is $RELEASE_PUBLIC_KEY_FILE, not the key the app embeds, $committed_public_key; unset it, since only a dry run's build may use another key"
      ;;
    *) fail "$build/build-info doesn't say whether it's a dry run; build again with \`$script\`" ;;
  esac
}

out=$(folder "$1") || fail "$1 isn't a folder; build it with \`scripts/release/build-macos.sh\`"
check_build "$out" macos-universal macOS scripts/release/build-macos.sh
version=$(field "$out" version)
asset="Orc.Notes_${version}_universal.app.tar.gz"
[ -f "$out/$asset" ] || fail "$out/$asset is missing; build again with \`scripts/release/build-macos.sh\`"

installer=orc-notes_x64-setup.exe
windows_sums=SHA256SUMS-windows-x86_64
windows=
if [ $# -eq 2 ]; then
  windows=$(folder "$2") || fail "$2 isn't a folder; it must be the Windows build, which \`scripts/release/build-windows.sh\` makes on Windows (docs/operations/release.md)"
  check_build "$windows" windows-x86_64 Windows scripts/release/build-windows.sh
  [ -f "$windows/$installer" ] || fail "$windows/$installer is missing; build again with \`scripts/release/build-windows.sh\`"
  for name in version commit dry_run; do
    [ "$(field "$windows" "$name")" = "$(field "$out" "$name")" ] \
      || fail "$windows and $out aren't builds of one release: $name is \"$(field "$windows" "$name")\" in the first and \"$(field "$out" "$name")\" in the second; build both at the tag"
  done
elif [ "$(field "$out" dry_run)" = false ]; then
  fail "a release's updates are signed together, and the Windows build isn't named, so installed Windows apps couldn't update; build it with \`scripts/release/build-windows.sh\` on Windows at the tag, copy its target/release-bundle-windows here, and run \`scripts/release/sign-updates.sh $1 target/release-bundle-windows\` (docs/operations/release.md)"
fi

release_tools() {
  if [ -n "$RELEASE_TOOLS" ]; then
    "$RELEASE_TOOLS" "$@"
  else
    cargo run --quiet --locked -p release-tools -- "$@"
  fi
}
[ "$(release_tools version)" = "$version" ] \
  || fail "$out is version $version, but this checkout is another; check out v$version, then run this again"

# --- By hand, the owner's key files, read only for a build that passed. ---

if $from_files; then
  : "${ORCNOTES_UPDATER_KEY_FILE:=$HOME/.orcnotes-release/updater.key}"
  : "${ORCNOTES_UPDATER_KEY_PASSWORD_FILE:=$HOME/.orcnotes-release/updater.key.password}"
  # Relative to the folder this was started in.
  [[ $ORCNOTES_UPDATER_KEY_FILE = /* ]] || ORCNOTES_UPDATER_KEY_FILE=$started_in/$ORCNOTES_UPDATER_KEY_FILE
  [[ $ORCNOTES_UPDATER_KEY_PASSWORD_FILE = /* ]] || ORCNOTES_UPDATER_KEY_PASSWORD_FILE=$started_in/$ORCNOTES_UPDATER_KEY_PASSWORD_FILE
  [ -f "$ORCNOTES_UPDATER_KEY_FILE" ] && [ -r "$ORCNOTES_UPDATER_KEY_FILE" ] \
    || fail "the updater's private key $ORCNOTES_UPDATER_KEY_FILE doesn't exist or can't be read; restore it from the owner's backup, or set ORCNOTES_UPDATER_KEY_FILE to where it is (docs/operations/release.md#the-updaters-key)"
  [ -f "$ORCNOTES_UPDATER_KEY_PASSWORD_FILE" ] && [ -r "$ORCNOTES_UPDATER_KEY_PASSWORD_FILE" ] \
    || fail "the updater key's password file $ORCNOTES_UPDATER_KEY_PASSWORD_FILE doesn't exist or can't be read; restore it from the owner's backup, or set ORCNOTES_UPDATER_KEY_PASSWORD_FILE to where it is (docs/operations/release.md#the-updaters-key)"
  key=$(cat "$ORCNOTES_UPDATER_KEY_FILE")
  password=$(cat "$ORCNOTES_UPDATER_KEY_PASSWORD_FILE")
fi

# --- Sign, and check the signatures before anything is written to publish. ---

tauri() {
  if [ -n "$RELEASE_TAURI" ]; then
    "$RELEASE_TAURI" "$@"
  else
    (cd apps/desktop && pnpm tauri "$@")
  fi
}
updates=("$out/$asset")
signatures=("$out/$asset.sig")
if [ -n "$windows" ]; then
  updates+=("$windows/$installer")
  signatures+=("$windows/$installer.sig")
fi
rm -f "${signatures[@]}" "${out:?}/latest.json" "${out:?}/SHA256SUMS"
for update in "${updates[@]}"; do
  # The signature is bound to this version.
  TAURI_SIGNING_PRIVATE_KEY=$key TAURI_SIGNING_PRIVATE_KEY_PASSWORD=$password \
    tauri signer sign --app-version "$version" "$update" >/dev/null
done
unset key password
for update in "${updates[@]}"; do
  [ -f "$update.sig" ] || fail "signing made no $update.sig"
  if ! release_tools verify-signature --public-key-file "$RELEASE_PUBLIC_KEY_FILE" \
    --signature-file "$update.sig" --file "$update"; then
    rm -f "${signatures[@]}"
    fail "$update isn't signed by the private half of $RELEASE_PUBLIC_KEY_FILE, so no installed app could update; sign with the right key (docs/operations/release.md#the-updaters-key)"
  fi
done

# --- The files that depend on the signatures. ---

notes="$out/notes.tmp"
trap 'rm -f "${notes:?}"' EXIT
printf 'Orc Notes %s. See https://github.com/%s/releases/tag/v%s\n' \
  "$version" "$RELEASE_REPOSITORY" "$version" >"$notes"
downloads="https://github.com/$RELEASE_REPOSITORY/releases/download/v$version"
manifest=(--url "$downloads/$asset" --signature-file "$out/$asset.sig")
[ -z "$windows" ] \
  || manifest+=(--windows-url "$downloads/$installer" --windows-signature-file "$windows/$installer.sig")
release_tools manifest "${manifest[@]}" \
  --notes-file "$notes" \
  --pub-date "$(date -u +%Y-%m-%dT%H:%M:%SZ)" >"$out/latest.json"
# Each file's digest, two spaces, and its name. Git Bash's sha256sum would
# mark a file as binary with *.
digests() {
  local name
  for name in "$@"; do
    if command -v sha256sum >/dev/null; then
      printf '%s  %s\n' "$(sha256sum "$name" | awk '{ print $1 }')" "$name"
    else
      printf '%s  %s\n' "$(shasum -a 256 "$name" | awk '{ print $1 }')" "$name"
    fi
  done
}
(cd "$out" && digests "$asset" "$asset.sig" latest.json >SHA256SUMS)
echo "Signed $asset, and wrote its signature, latest.json, and SHA256SUMS."
if [ -n "$windows" ]; then
  (cd "$windows" && digests "$installer" "$installer.sig" >"$windows_sums")
  echo "Signed $installer, and wrote its signature and $windows_sums."
fi
