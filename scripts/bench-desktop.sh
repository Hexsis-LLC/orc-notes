#!/usr/bin/env bash
# Measure the desktop app's read commands against NFR-005's target in the
# desktop-app spec (AC-027): with a release build and the reference workspace
# of 1,000 entries, 10,000 versions, and 20 sessions, each read command
# averages under 50 ms. The orcnotes-desktop example `bench_reads` seeds a
# temporary data folder, so this never touches real Orc Notes data. The
# project's `bench` task runs this. Exits 1 when a target is missed. With
# `--seed <dir>` it only seeds the reference workspace into `dir`, for the
# hand check of the interaction targets.
set -euo pipefail

cd "$(git rev-parse --show-toplevel)"
# The app's crate embeds the built front end, so build it first.
(cd apps/desktop && pnpm install --frozen-lockfile --silent && pnpm --silent build >/dev/null)
cargo run --release --quiet -p orcnotes-desktop --example bench_reads -- "$@"
