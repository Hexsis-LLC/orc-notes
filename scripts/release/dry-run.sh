#!/usr/bin/env bash
# Run a release dry run on this Mac: build everything a release would, signed
# with a throwaway key, then install the cask from a throwaway tap into a
# temporary app folder and uninstall it (docs/operations/release.md#the-local-dry-run).
# It never opens the app, and deletes the bundle it built when it's done.
#
#   scripts/release/dry-run.sh
#
# It builds nothing for Windows, so its latest.json has no Windows entry.
#
# It needs no key, token, or login, publishes nothing, never opens the app,
# and never reads the owner's updater key. The throwaway key lives in a
# temporary folder that is deleted on the way out. The release's files stay
# in target/release-dry-run for a look.
set -euo pipefail

fail() {
  echo "dry-run: $*" >&2
  exit 1
}

cd "$(git rev-parse --show-toplevel)"
command -v pnpm >/dev/null || fail "\`pnpm\` isn't on PATH; run scripts/bootstrap.sh"
command -v brew >/dev/null || fail "\`brew\` isn't on PATH; the dry run installs the cask with Homebrew (https://brew.sh)"

scratch=$(mktemp -d)
# A dry run's build is unmarked, so its bundle can't move real data even if
# it's opened; still, nothing it built is kept to be opened: the bundle and
# the archive go on the way out, and only the release's other files stay.
bundle="target/universal-apple-darwin/release/bundle/macos"
out=target/release-dry-run
trap 'rm -rf "$scratch" "$bundle" "$out"/*_universal.app.tar.gz' EXIT
key="$scratch/dry-run.key"

(cd apps/desktop && pnpm install --frozen-lockfile >/dev/null && pnpm tauri signer generate --ci --password "" --write-keys "$key" >/dev/null)
: >"$key.password"

env -u TAURI_SIGNING_PRIVATE_KEY -u TAURI_SIGNING_PRIVATE_KEY_PASSWORD \
  -u ORCNOTES_UPDATER_KEY -u ORCNOTES_UPDATER_KEY_PASSWORD \
  RELEASE_DRY_RUN=1 \
  RELEASE_OUT="$out" \
  RELEASE_PUBLIC_KEY_FILE="$key.pub" \
  scripts/release/build-macos.sh
env -u TAURI_SIGNING_PRIVATE_KEY -u TAURI_SIGNING_PRIVATE_KEY_PASSWORD \
  -u ORCNOTES_UPDATER_KEY -u ORCNOTES_UPDATER_KEY_PASSWORD \
  RELEASE_PUBLIC_KEY_FILE="$key.pub" \
  ORCNOTES_UPDATER_KEY_FILE="$key" \
  ORCNOTES_UPDATER_KEY_PASSWORD_FILE="$key.password" \
  scripts/release/sign-updates.sh "$out"

scripts/release/try-cask.sh "$out"
echo "Dry run passed: nothing was published, and the release's files but the archive are in $out."
