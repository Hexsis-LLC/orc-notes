#!/usr/bin/env bash
# Run a built release-tools in a container that can only read this checkout
# (docs/operations/release.md#security).
#
#   RELEASE_TOOLS_BINARY=<path> scripts/release/release-tools-in-container.sh <arguments>
#
# The release workflow's signing job holds the updater's key, and a token that
# can write to releases, so it runs nothing its own that was built from
# dependencies: another job, with neither, builds release-tools, and this runs
# it with no network, no write access, no privileges, and none of the job's
# environment, so it can only print its answer. The binary and every file it
# reads must be inside the checkout.
set -euo pipefail

# ubuntu:24.04 of the runner that builds release-tools.
image=ubuntu@sha256:541f4bc68ba6724c7bbf055e3f8e9fd1be134f690a5521a22e7904249ed82f09

root=$(git rev-parse --show-toplevel)
exec docker run --rm --network none --read-only --cap-drop ALL \
  --security-opt no-new-privileges --user "$(id -u):$(id -g)" \
  --volume "$root:$root:ro" --workdir "$PWD" \
  "$image" "${RELEASE_TOOLS_BINARY:?names the built release-tools}" "$@"
