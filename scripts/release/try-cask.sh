#!/usr/bin/env bash
# Install a dry run's cask from a throwaway local tap into a temporary app
# folder, check what Homebrew put where, then uninstall it
# (docs/operations/release.md#the-local-dry-run).
#
#   scripts/release/try-cask.sh <release out dir>
#
# It points the cask at the dry run's archive on disk, so it reads no
# release. It installs into a temporary --appdir, never /Applications, and
# never opens the app or runs anything from it. Homebrew has no folder
# option for a cask's `binary` link, so the CLI's link sits in
# $(brew --prefix)/bin until the uninstall;
# it refuses to start when Orc Notes is already installed through Homebrew,
# that link already exists, or the throwaway tap is left from before.
# Whatever happens, including a failure or Ctrl-C, it uninstalls its own
# cask, untrusts it, and untaps on the way out, with Homebrew's autoremove
# off, and fails, naming them, if any formula installed before it began is
# gone at the end.
set -euo pipefail

: "${RELEASE_APP_NAME:=Orc Notes}"
: "${RELEASE_CLI_BIN:=orcnotes}"
tap=orc-release/dry-run
cask_token=orc-notes

# Touch nothing of the machine's Homebrew but this cask: no update, no
# cleanup, and no removal of formulae that nothing depends on.
export HOMEBREW_NO_AUTO_UPDATE=1 HOMEBREW_NO_INSTALL_CLEANUP=1 HOMEBREW_NO_AUTOREMOVE=1 HOMEBREW_NO_ANALYTICS=1 HOMEBREW_NO_ENV_HINTS=1

fail() {
  echo "try-cask: $*" >&2
  exit 1
}

[ $# -eq 1 ] || fail "usage: try-cask.sh <release out dir>"
out=$(cd "$1" && pwd)
cask="$out/$cask_token.rb"
[ -f "$cask" ] || fail "$cask doesn't exist; run scripts/release/dry-run.sh"
archives=("$out"/*_universal.app.tar.gz)
[ -f "${archives[0]}" ] || fail "$out has no universal .app.tar.gz; run scripts/release/dry-run.sh"
archive=${archives[0]}

# --- Refuse before touching Homebrew. ---

if brew list --cask "$cask_token" >/dev/null 2>&1; then
  fail "Orc Notes is already installed through Homebrew; a dry run would replace it, so run it on a Mac without Orc Notes, or \`brew uninstall --cask $cask_token\` first"
fi
link="$(brew --prefix)/bin/$RELEASE_CLI_BIN"
if [ -e "$link" ] || [ -L "$link" ]; then
  fail "$link already exists; a dry run would link its own CLI there, so remove that one first or run on another Mac"
fi
if brew tap | grep -qx "$tap"; then
  fail "the throwaway tap $tap is left from an earlier dry run; remove it with \`brew untap $tap\`, then run this again"
fi

# --- From here on, clean up whatever happens. ---

scratch=$(mktemp -d)
appdir="$scratch/apps"
mkdir -p "$appdir"
installed=false
# Every formula installed now must still be installed at the end: the dry
# run uninstalls only its own cask, and never anything that cascades.
brew list --formula -1 | sort >"$scratch/formulae.before"
cleanup() {
  local status=$?
  trap - EXIT INT TERM
  if $installed || brew list --cask "$tap/$cask_token" >/dev/null 2>&1; then
    brew uninstall --cask --force "$tap/$cask_token" >/dev/null 2>&1 || true
  fi
  # Homebrew keeps a copy of each download; the dry run's goes too.
  local cached
  cached=$(brew --cache --cask "$tap/$cask_token" 2>/dev/null) && rm -f "$cached"
  brew untrust --cask "$tap/$cask_token" >/dev/null 2>&1 || true
  brew untap --force "$tap" >/dev/null 2>&1 || true
  local gone
  gone=$(comm -23 "$scratch/formulae.before" <(brew list --formula -1 | sort) | paste -sd' ' -)
  if [ -n "$gone" ]; then
    echo "try-cask: these formulae were installed before the dry run and aren't now: $gone; reinstall them with \`brew install $gone\`" >&2
    status=1
  fi
  rm -rf "$scratch"
  exit "$status"
}
trap cleanup EXIT
trap 'exit 130' INT
trap 'exit 143' TERM

brew tap-new --no-git "$tap" >/dev/null
tap_dir="$(brew --repository)/Library/Taps/${tap%/*}/homebrew-${tap#*/}"
mkdir -p "$tap_dir/Casks"
tapped="$tap_dir/Casks/$cask_token.rb"
# Style and audit the cask as the tap will hold it, with the release's URL.
cp "$cask" "$tapped"
brew style "$tapped"
# Homebrew 6 loads casks only from trusted taps; the tap is trusted only for
# this one cask, as `brew install --cask hexsis-llc/tap/orc-notes` does.
brew trust --cask "$tap/$cask_token"
brew audit --cask --strict "$tap/$cask_token"
# Then install a copy of the dry run's archive, in this run's own folder, so
# nothing Homebrew does can reach the dry run's files. The audit above can't
# take a file:// URL, which it reads as unversioned.
copy="$scratch/$(basename "$archive")"
cp "$archive" "$copy"
sed "s|^  url \".*\"$|  url \"file://$copy\"|" "$cask" >"$tapped"
installed=true
brew install --cask --appdir="$appdir" "$tap/$cask_token"

app="$appdir/$RELEASE_APP_NAME.app"
[ -d "$app" ] || fail "the cask didn't install $app"
[ -L "$link" ] || fail "the cask didn't link $link"
target=$(readlink "$link")
[ "$target" = "$app/Contents/MacOS/$RELEASE_CLI_BIN" ] \
  || fail "$link points at $target, not into the app bundle"

[ -x "$target" ] || fail "$target, where $link points, isn't an executable"

# Report, without failing, what Gatekeeper says about the quarantined app and
# the CLI's quarantine flag, for docs/operations/install.md. Nothing from the
# quarantined install ever runs: running it would put macOS's block message
# on this Mac's screen. build-macos.sh already ran the CLI from the build,
# which isn't quarantined.
echo "Gatekeeper's assessment of the installed app (an unsigned app is expected to be rejected):"
spctl --assess --type execute -vv "$app" 2>&1 || true
echo "Quarantine on the CLI: $(xattr -p com.apple.quarantine "$target" 2>&1 || true)"

brew uninstall --cask "$tap/$cask_token"
installed=false
[ ! -e "$app" ] || fail "uninstalling left $app"
[ ! -e "$link" ] && [ ! -L "$link" ] || fail "uninstalling left $link"
echo "The cask installed the app into a temporary folder and linked the CLI from inside it, and uninstalled cleanly."
