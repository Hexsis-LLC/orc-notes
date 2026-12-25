#!/usr/bin/env bash
# Attach the Mac's release files to the tag's GitHub Release, with the `gh`
# login of whoever runs it (docs/operations/release.md, ADR 0013).
#
#   scripts/release/publish-macos.sh <release out dir> <tag> [--check]
#
# It attaches only a clean, real Mac build (not a dry run) of the tag's commit
# on GitHub, into a public repository. It adds the app's archive, its update
# signature, latest.json, and SHA256SUMS, as build-macos.sh and
# sign-updates.sh made them, to the tag's release, normally still a draft. It never creates a
# release, never replaces or deletes a file, checks each upload byte for byte,
# and can be rerun: scripts/release/attach-files.sh has the steps, which every
# platform shares.
set -euo pipefail

attach_script=publish-macos
attach_system=macOS
attach_platform=macos-universal
attach_build="scripts/release/build-macos.sh && scripts/release/sign-updates.sh target/release-bundle target/release-bundle-windows"
attach_names() {
  packages=("Orc.Notes_$1_universal.app.tar.gz" "Orc.Notes_$1_universal.app.tar.gz.sig" latest.json)
  sums_name=SHA256SUMS
}
# shellcheck source=scripts/release/attach-files.sh
. "$(dirname "$0")/attach-files.sh"
