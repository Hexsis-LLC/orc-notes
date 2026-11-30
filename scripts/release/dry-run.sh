#!/usr/bin/env bash
# Run a release dry run on this Mac: build everything a release would, signed
# with a throwaway key, then install the cask from a throwaway tap into a
# temporary app folder and uninstall it (docs/operations/release.md#the-local-dry-run).
#
#   scripts/release/dry-run.sh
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
trap 'rm -rf "$scratch"' EXIT
key="$scratch/dry-run.key"

(cd apps/desktop && pnpm install --frozen-lockfile >/dev/null && pnpm tauri signer generate --ci --password "" --write-keys "$key" >/dev/null)
: >"$key.password"

env -u TAURI_SIGNING_PRIVATE_KEY -u TAURI_SIGNING_PRIVATE_KEY_PASSWORD \
  RELEASE_DRY_RUN=1 \
  RELEASE_OUT=target/release-dry-run \
  RELEASE_PUBLIC_KEY_FILE="$key.pub" \
  ORCNOTES_UPDATER_KEY_FILE="$key" \
  ORCNOTES_UPDATER_KEY_PASSWORD_FILE="$key.password" \
  scripts/release/build-macos.sh

scripts/release/try-cask.sh target/release-dry-run
echo "Dry run passed: the release's files are in target/release-dry-run, and nothing was published."
