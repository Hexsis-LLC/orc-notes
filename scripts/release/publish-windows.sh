#!/usr/bin/env bash
# Attach the Windows release files to the tag's GitHub Release, with the `gh`
# login of whoever runs it (docs/operations/release.md, ADR 0032).
#
#   scripts/release/publish-windows.sh <release out dir> <tag> [--check]
#
# It attaches only a clean, real Windows build (not a dry run) of the tag's
# commit on GitHub, into a public repository. It adds
# orc-notes_x64-setup.exe, its update signature, and
# SHA256SUMS-windows-x86_64, as build-windows.sh and sign-updates.sh made
# them, to the tag's release, normally still a draft, which
# scripts/release/publish-release.sh publishes only once they're attached. It
# never creates a release, never replaces or deletes a file, checks each
# upload byte for byte, and can be rerun: scripts/release/attach-files.sh has
# the steps, which every platform shares. It needs no Windows: it runs wherever the built files are.
set -euo pipefail

attach_script=publish-windows
attach_system=Windows
attach_platform=windows-x86_64
attach_build="scripts/release/build-windows.sh && scripts/release/sign-updates.sh target/release-bundle target/release-bundle-windows"
attach_names() {
  packages=(orc-notes_x64-setup.exe orc-notes_x64-setup.exe.sig)
  sums_name=SHA256SUMS-windows-x86_64
}
# shellcheck source=scripts/release/attach-files.sh
. "$(dirname "$0")/attach-files.sh"
