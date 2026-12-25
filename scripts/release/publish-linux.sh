#!/usr/bin/env bash
# Attach the Linux release files to the tag's GitHub Release, with the `gh`
# login of whoever runs it (docs/operations/release.md, ADR 0014).
#
#   scripts/release/publish-linux.sh <release out dir> <tag> [--check]
#
# It attaches only a clean, real Linux build (not a dry run) of the tag's
# commit on GitHub, into a public repository. It adds
# Orc.Notes_<version>_linux_x86_64.tar.gz, orc-notes_amd64.deb,
# orc-notes.x86_64.rpm, and SHA256SUMS-linux-x86_64 to the tag's release,
# normally still a draft, which scripts/release/publish-release.sh publishes
# only once they're attached (ADRs 0014 and 0020). It never creates a release,
# never replaces or deletes a file, checks each upload byte for byte, and can
# be rerun: scripts/release/attach-files.sh has the steps, which every
# platform shares.
set -euo pipefail

attach_script=publish-linux
attach_system=Linux
attach_platform=linux-x86_64
attach_build=scripts/release/build-linux.sh
attach_names() {
  packages=("Orc.Notes_$1_linux_x86_64.tar.gz" orc-notes_amd64.deb orc-notes.x86_64.rpm)
  sums_name=SHA256SUMS-linux-x86_64
}
# shellcheck source=scripts/release/attach-files.sh
. "$(dirname "$0")/attach-files.sh"
