#!/usr/bin/env bash
# Removes the workspace's own crates from target/, their test binaries
# included, and keeps every dependency Cargo built. CI runs it before it saves
# target/ to its cache: every run builds the workspace's crates again anyway,
# and their test binaries are most of target/, so leaving them out keeps the
# cache small and quick to restore (docs/development/setup.md#continuous-integration).
set -euo pipefail

cd "$(git rev-parse --show-toplevel)"

packages=()
while IFS= read -r package; do
  packages+=(-p "$package")
done < <(cargo tree --locked --workspace --depth 0 --prefix none --format '{p}' | awk 'NF { print $1 }' | LC_ALL=C sort -u)

if ((${#packages[@]} == 0)); then
  echo "scripts/trim-cargo-target.sh: cargo tree listed no workspace crates" >&2
  exit 1
fi
cargo clean --locked "${packages[@]}"
