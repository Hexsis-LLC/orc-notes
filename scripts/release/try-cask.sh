#!/usr/bin/env bash
# Install a dry run's cask from a throwaway local tap, check what Homebrew put
# where, then uninstall it (docs/operations/release.md#dry-runs).
#
#   scripts/release/try-cask.sh <release out dir>
#
# It points the cask at the dry run's archive on disk, so it reads no release.
# Run it only on a disposable machine, such as a CI runner: it installs into
# /Applications and links the CLI into Homebrew's bin folder.
set -euo pipefail

: "${RELEASE_APP_NAME:=Orc Notes}"
: "${RELEASE_CLI_BIN:=orcnotes}"
tap=orc-release/dry-run

fail() {
  echo "try-cask: $*" >&2
  exit 1
}

[ $# -eq 1 ] || fail "usage: try-cask.sh <release out dir>"
out=$(cd "$1" && pwd)
cask="$out/orc-notes.rb"
[ -f "$cask" ] || fail "$cask doesn't exist; run scripts/release/build-macos.sh first"
archive=$(ls "$out"/*_universal.app.tar.gz)

brew tap-new --no-git "$tap" >/dev/null
tap_dir="$(brew --repository)/Library/Taps/${tap%/*}/homebrew-${tap#*/}"
trap 'brew untap --force "$tap" >/dev/null 2>&1 || true; brew untrust "$tap" >/dev/null 2>&1 || true' EXIT
mkdir -p "$tap_dir/Casks"
sed "s|^  url \".*\"$|  url \"file://$archive\"|" "$cask" >"$tap_dir/Casks/orc-notes.rb"

brew style "$tap_dir/Casks/orc-notes.rb"
# Homebrew 6 loads casks only from trusted taps; the tap is trusted only for
# this one cask, as `brew install --cask hexsis-llc/tap/orc-notes` does.
brew trust --cask "$tap/orc-notes"
brew audit --cask --strict "$tap/orc-notes"
brew install --cask "$tap/orc-notes"

app="/Applications/$RELEASE_APP_NAME.app"
link="$(brew --prefix)/bin/$RELEASE_CLI_BIN"
[ -d "$app" ] || fail "the cask didn't install $app"
[ -L "$link" ] || fail "the cask didn't link $link"
target=$(readlink "$link")
[ "$target" = "$app/Contents/MacOS/$RELEASE_CLI_BIN" ] \
  || fail "$link points at $target, not into the app bundle"

# Report, without failing, what Gatekeeper says about the quarantined app and
# whether the quarantined CLI runs, for docs/operations/install.md.
echo "Gatekeeper's assessment of the installed app (an unsigned app is expected to be rejected):"
spctl --assess --type execute -vv "$app" 2>&1 || true
echo "Quarantine on the CLI: $(xattr -p com.apple.quarantine "$app/Contents/MacOS/$RELEASE_CLI_BIN" 2>&1 || true)"
echo "Running the quarantined CLI from Homebrew's link:"
perl -e 'alarm 30; exec @ARGV' "$link" --version 2>&1 || echo "(it didn't run: exit $?)"

brew uninstall --cask "$tap/orc-notes"
[ ! -e "$app" ] || fail "uninstalling left $app"
[ ! -e "$link" ] || fail "uninstalling left $link"
echo "The cask installed the app and linked the CLI from inside it, and uninstalled cleanly."
