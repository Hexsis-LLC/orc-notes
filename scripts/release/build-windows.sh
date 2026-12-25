#!/usr/bin/env bash
# Build the Windows release files, in Git Bash on Windows x86_64: the desktop
# app and the orcnotes CLI in one installer, checked, with its
# SHA256SUMS-windows-x86_64 and a build record (docs/operations/release.md,
# ADR 0032).
#
# It writes to RELEASE_OUT (default target/release-bundle-windows):
#   orc-notes_x64-setup.exe     the installer, whose name never changes, so
#                               the newest release's link doesn't either
#   SHA256SUMS-windows-x86_64   its digest
#   build-info                  the record publish-windows.sh reads
#
# Needs Git Bash, the Visual C++ build tools, and the Rust, Node.js, and pnpm
# versions .tool-versions pins (docs/development/setup.md#build-on-windows).
# It installs nothing itself. Tauri downloads NSIS, which makes the installer,
# into target/.tauri when it isn't there.
#
# A real release needs a clean tree. RELEASE_DRY_RUN=1 builds a dry run
# instead, which may come from a changed tree, and which publish-windows.sh
# refuses. Neither is marked with ORCNOTES_RELEASE_BUILD: the mark lets an app
# move a data folder from before the rename (ADR 0012), which no Windows
# machine has.
#
# It reads the network only for the locked Cargo and pnpm packages and NSIS,
# signs nothing, and publishes nothing.
set -euo pipefail

: "${RELEASE_OUT:=target/release-bundle-windows}"
: "${RELEASE_DRY_RUN:=}"

setup="docs/development/setup.md#build-on-windows"

fail() {
  echo "build-windows: $*" >&2
  exit 1
}

cd "$(git rev-parse --show-toplevel)"

# The output folder is deleted and rebuilt, so it must be a folder under
# target/, never a path that could hold anything else.
case "$RELEASE_OUT" in
  target/?*) ;;
  *) fail "RELEASE_OUT is \"$RELEASE_OUT\"; it must be a folder under target/, such as target/release-bundle-windows, because the build deletes it first" ;;
esac
case "$RELEASE_OUT" in
  *..*) fail "RELEASE_OUT is \"$RELEASE_OUT\"; it must not contain .." ;;
esac

# Only 1 asks for a dry run and only empty for a release.
case "$RELEASE_DRY_RUN" in
  "") dry_run=false ;;
  1) dry_run=true ;;
  *) fail "RELEASE_DRY_RUN is \"$RELEASE_DRY_RUN\"; set it to 1 for a dry run, or unset it (\`unset RELEASE_DRY_RUN\`) for a release" ;;
esac
if ! $dry_run; then
  [ -z "$(git status --porcelain)" ] \
    || fail "the working tree has uncommitted changes; a release is built only from a commit (\`git status\` lists them), or set RELEASE_DRY_RUN=1 for a dry run"
fi

# --- Preflight: refuse before building anything that couldn't ship. ---

system=$(uname -s)
case "$system $(uname -m)" in
  MINGW*" x86_64" | MSYS*" x86_64") ;;
  *) fail "the Windows release builds only in Git Bash on Windows x86_64, not $system $(uname -m)" ;;
esac
for cmd in cargo rustc node pnpm sha256sum od; do
  command -v "$cmd" >/dev/null || fail "\`$cmd\` isn't on PATH; $setup says how to install it"
done
# No asdf pins the tools here, so the versions are checked against its file.
require_pinned() {
  local command=$1 tool=$2 found=$3 pinned
  pinned=$(awk -v tool="$tool" '$1 == tool { print $2 }' .tool-versions)
  [ "$found" = "$pinned" ] \
    || fail "$command is $found, not $pinned, which .tool-versions pins; install $pinned as $setup says"
}
require_pinned rustc rust "$(rustc --version | awk '{ print $2 }')"
node_version=$(node --version)
require_pinned node nodejs "${node_version#v}"
require_pinned pnpm pnpm "$(cd apps/desktop && pnpm --version)"

version=$(cargo run --quiet --locked -p release-tools -- version)
echo "Building Orc Notes $version for Windows x86_64"

release=target/release
app=$release/orcnotes-desktop.exe
cli=$release/orcnotes.exe
nsis_script=$release/nsis/x64/installer.nsi
built_installer="$release/bundle/nsis/Orc Notes_${version}_x64-setup.exe"

# What an earlier build left must not stand for this one's.
rm -rf "$RELEASE_OUT" "$release/bundle/nsis" "$release/nsis"
rm -f "$app" "$cli"
mkdir -p "$RELEASE_OUT/work"

# --- The CLI, as the app's sidecar. ---

# crt-static puts the C runtime inside the CLI, so it runs without the Visual
# C++ runtime, which a new Windows machine lacks. Tauri does so for the app.
RUSTFLAGS="-C target-feature=+crt-static" cargo build --release --locked -p orcnotes --bin orcnotes
[ -f "$cli" ] || fail "the build made no $cli"
reported=$("$cli" --version)
[ "$reported" = "orcnotes $version" ] \
  || fail "the CLI reports \"$reported\", not \"orcnotes $version\""
# Tauri installs an external binary named <name>-<target triple> as <name>,
# beside the app.
cp "$cli" "$RELEASE_OUT/work/orcnotes-x86_64-pc-windows-msvc.exe"

# --- The app and its installer. ---

# Release-only settings, merged over tauri.conf.json and
# tauri.windows.conf.json, so no other build needs the sidecar. Every path is
# relative (to apps/desktop/src-tauri here), so none depends on how Git Bash
# writes a drive.
cat >"$RELEASE_OUT/work/tauri.release.conf.json" <<JSON
{
  "bundle": {
    "externalBin": ["../../../$RELEASE_OUT/work/orcnotes"]
  }
}
JSON
unset ORCNOTES_RELEASE_BUILD
(cd apps/desktop && pnpm install --frozen-lockfile)
if ! (cd apps/desktop && pnpm tauri build --ci --bundles nsis --config "../../$RELEASE_OUT/work/tauri.release.conf.json"); then
  # The app is compiled before the installer step starts.
  [ -f "$app" ] || fail "the app didn't build; the error is above"
  fail "the installer step failed; the error is above. If it couldn't download NSIS, run this again, or put NSIS in target/.tauri/NSIS-3.13 and its plugin in target/.tauri/NSIS-plugins by hand, as $setup says"
fi

# --- Check what was built before anything is written to publish. ---

[ -f "$app" ] || fail "the build made no $app"
# A number in a Windows program's file: <file> <place> <bytes>.
number_at() {
  od -An -t "u$3" -j "$2" -N "$3" "$1" | tr -d '[:space:]'
}
# Where the program's header starts, which byte 60 gives; then the machine it
# is for is 4 bytes in, and whether it's a console (3) or a window (2)
# program is 92 bytes in.
for program in "$app" "$cli"; do
  header=$(number_at "$program" 60 4)
  [ "$(number_at "$program" $((header + 4)) 2)" = $((0x8664)) ] \
    || fail "$program isn't an x86-64 Windows program"
  if grep -aqi 'vcruntime140' "$program"; then
    fail "$program needs the Visual C++ runtime, which a new Windows machine lacks; it must be built with the C runtime inside it (\`-C target-feature=+crt-static\`)"
  fi
done
header=$(number_at "$app" 60 4)
[ "$(number_at "$app" $((header + 92)) 2)" = 2 ] \
  || fail "$app would open a console window beside the app's; apps/desktop/src-tauri/src/main.rs must set windows_subsystem = \"windows\""
[ -f "$built_installer" ] \
  || fail "Tauri made no $built_installer; it made: $(ls "$release/bundle/nsis" 2>/dev/null | tr '\n' ' ')"
grep -qF 'oname=orcnotes.exe' "$nsis_script" \
  || fail "the installer was built without the CLI: $nsis_script doesn't install orcnotes.exe"

# --- The files to publish, and the build record last. ---

rm -rf "$RELEASE_OUT/work"
installer=orc-notes_x64-setup.exe
cp "$built_installer" "$RELEASE_OUT/$installer"
# Written out, because Git Bash's sha256sum marks each file as binary with *.
digest=$(sha256sum "$RELEASE_OUT/$installer" | awk '{ print $1 }')
printf '%s  %s\n' "$digest" "$installer" >"$RELEASE_OUT/SHA256SUMS-windows-x86_64"

commit=$(git rev-parse HEAD)
clean=true
[ -z "$(git status --porcelain)" ] || clean=false
printf 'platform=windows-x86_64\nversion=%s\ncommit=%s\nclean=%s\ndry_run=%s\n' \
  "$version" "$commit" "$clean" "$dry_run" >"$RELEASE_OUT/build-info"

echo "Built Orc Notes $version for Windows into $RELEASE_OUT:"
ls -l "$RELEASE_OUT"
