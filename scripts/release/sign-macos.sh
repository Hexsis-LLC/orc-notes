#!/usr/bin/env bash
# Sign the Mac build's update, and write the files that depend on the
# signature: the archive's .sig, latest.json, and SHA256SUMS
# (docs/operations/release.md, ADR 0013).
#
#   scripts/release/sign-macos.sh <release out dir>
#
# <release out dir> is what scripts/release/build-macos.sh wrote. The release
# workflow runs this in its `release` environment, after an owner approves
# it; it also runs by hand. It builds nothing.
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
# A release's signature must verify with the key the app embeds,
# packaging/updater/update-key.pub, and its build must come from a clean tree.
# A dry run's build must use another key, named by RELEASE_PUBLIC_KEY_FILE.
# Both are checked before the owner's files are read.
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
  echo "sign-macos: $*" >&2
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

# --- The build: build-macos.sh's, with its archive. ---

[ $# -eq 1 ] || fail "usage: sign-macos.sh <release out dir>"
[ -d "$1" ] || fail "$1 isn't a folder; build it with \`scripts/release/build-macos.sh\`"
out=$(cd "$1" && pwd)
started_in=$PWD
cd "$(git rev-parse --show-toplevel)"
record="$out/build-info"
[ -f "$record" ] || fail "$out has no build-info, so it isn't a build; build it with \`scripts/release/build-macos.sh\`"
field() {
  sed -n "s/^$1=//p" "$record"
}
[ "$(field platform)" = macos-universal ] \
  || fail "$out isn't a macOS build; build it with \`scripts/release/build-macos.sh\`"
version=$(field version)
asset="Orc.Notes_${version}_universal.app.tar.gz"
[ -f "$out/$asset" ] || fail "$out/$asset is missing; build again with \`scripts/release/build-macos.sh\`"
[ -f "$RELEASE_PUBLIC_KEY_FILE" ] || fail "the update public key $RELEASE_PUBLIC_KEY_FILE doesn't exist"
# An installed app accepts whatever the real key signs, so it signs only a
# build that may be released: never a dry run's, or one of a changed tree.
case "$(field dry_run)" in
  true)
    ! cmp -s "$RELEASE_PUBLIC_KEY_FILE" "$committed_public_key" \
      || fail "$out is a dry run's build, which the updater's key never signs; build the release with \`scripts/release/build-macos.sh\` without RELEASE_DRY_RUN, or sign with a throwaway key and name its public key with RELEASE_PUBLIC_KEY_FILE"
    ;;
  false)
    [ "$(field clean)" = true ] \
      || fail "$out was built from a tree with uncommitted changes, so it isn't signed; commit or discard them, and build again with \`scripts/release/build-macos.sh\`"
    cmp -s "$RELEASE_PUBLIC_KEY_FILE" "$committed_public_key" \
      || fail "RELEASE_PUBLIC_KEY_FILE is $RELEASE_PUBLIC_KEY_FILE, not the key the app embeds, $committed_public_key; unset it, since only a dry run's build may use another key"
    ;;
  *) fail "$record doesn't say whether it's a dry run; build again with \`scripts/release/build-macos.sh\`" ;;
esac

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

# --- Sign, and check the signature before anything is written to publish. ---

tauri() {
  if [ -n "$RELEASE_TAURI" ]; then
    "$RELEASE_TAURI" "$@"
  else
    (cd apps/desktop && pnpm tauri "$@")
  fi
}
rm -f "${out:?}/${asset:?}.sig" "${out:?}/latest.json" "${out:?}/SHA256SUMS"
# The signature is bound to this version.
TAURI_SIGNING_PRIVATE_KEY=$key TAURI_SIGNING_PRIVATE_KEY_PASSWORD=$password \
  tauri signer sign --app-version "$version" "$out/$asset" >/dev/null
unset key password
[ -f "$out/$asset.sig" ] || fail "signing made no $asset.sig"
if ! release_tools verify-signature --public-key-file "$RELEASE_PUBLIC_KEY_FILE" \
  --signature-file "$out/$asset.sig" --file "$out/$asset"; then
  rm -f "${out:?}/${asset:?}.sig"
  fail "the update isn't signed by the private half of $RELEASE_PUBLIC_KEY_FILE, so no installed app could update; sign with the right key (docs/operations/release.md#the-updaters-key)"
fi

# --- The files that depend on the signature. ---

notes="$out/notes.tmp"
trap 'rm -f "${notes:?}"' EXIT
printf 'Orc Notes %s. See https://github.com/%s/releases/tag/v%s\n' \
  "$version" "$RELEASE_REPOSITORY" "$version" >"$notes"
release_tools manifest \
  --url "https://github.com/$RELEASE_REPOSITORY/releases/download/v$version/$asset" \
  --signature-file "$out/$asset.sig" \
  --notes-file "$notes" \
  --pub-date "$(date -u +%Y-%m-%dT%H:%M:%SZ)" >"$out/latest.json"
if command -v shasum >/dev/null; then
  (cd "$out" && shasum -a 256 "$asset" "$asset.sig" latest.json >SHA256SUMS)
else
  (cd "$out" && sha256sum "$asset" "$asset.sig" latest.json >SHA256SUMS)
fi
echo "Signed $asset, and wrote its signature, latest.json, and SHA256SUMS."
