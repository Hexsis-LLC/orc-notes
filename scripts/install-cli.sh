#!/usr/bin/env bash
# Install the ornotes CLI from this checkout into ~/.local/bin, outside asdf's
# per-version folders, so it runs from any folder whatever Rust asdf selects
# there. Refuses, and exits 1, unless ~/.local/bin is on PATH ahead of every
# other ornotes. The project's `install` task runs this.
set -euo pipefail

fail() {
  echo "$*" >&2
  exit 1
}

root="$HOME/.local"
bin="$root/bin"
asdf_data="${ASDF_DATA_DIR:-$HOME/.asdf}"
shims="$asdf_data/shims"

# Prints the steps that remove every ornotes installed under an asdf Rust, one
# `cargo uninstall --root` per version that holds one, or nothing when none
# does. The install may sit under a Rust other than the one this checkout pins,
# and the pinned Rust's cargo looks only in its own install folder.
uninstall_steps() {
  local found rust_root
  for found in "$asdf_data"/installs/rust/*/bin/ornotes; do
    [ -e "$found" ] || continue
    rust_root=${found%/bin/ornotes}
    printf '`asdf exec cargo uninstall --root %q ornotes`, ' "$rust_root"
  done
}

# Prints the steps that remove every ornotes another asdf plugin installed,
# naming each binary and the reshim that then drops the shim, or nothing when
# no plugin holds one.
other_plugin_steps() {
  local found plugin
  for found in "$asdf_data"/installs/*/*/bin/ornotes; do
    [ -e "$found" ] || continue
    plugin=${found#"$asdf_data"/installs/}
    plugin=${plugin%%/*}
    [ "$plugin" = rust ] && continue
    printf 'remove %q, then run `asdf reshim %q`; ' "$found" "$plugin"
  done
}

# Walk PATH in order: ~/.local/bin must come before any other ornotes.
on_path=no
IFS=: read -r -a dirs <<<"$PATH"
for dir in "${dirs[@]}"; do
  if [ "$dir" = "$bin" ]; then
    on_path=yes
    break
  fi
  if [ -x "$dir/ornotes" ] && [ "$dir" = "$shims" ]; then
    # An ornotes installed under asdf's Rust before task install existed: the
    # next `asdf reshim rust`, which the bootstrap runs, restores a removed shim
    # while the binary stays in asdf's install folder, so remove the binary.
    steps=$(uninstall_steps)
    if [ -z "$steps" ]; then
      others=$(other_plugin_steps)
      if [ -n "$others" ]; then
        fail "$dir/ornotes, an asdf shim, comes before $bin on your PATH, and runs an ornotes that an asdf plugin other than Rust installed: ${others}then run \`task install\` again"
      fi
      fail "$dir/ornotes, an asdf shim, comes before $bin on your PATH, and no asdf install holds an ornotes ($asdf_data/installs/*/*/bin/ornotes). Run \`asdf reshim rust\`, which removes a stale shim, then \`task install\` again; if the shim stays, run \`asdf which ornotes\` from this checkout, which prints the path of the ornotes it runs, and remove the file at that path"
    fi
    fail "$dir/ornotes, asdf's shim for an ornotes installed under asdf's Rust, comes before $bin on your PATH. Remove that install, not only the shim, or the next \`task setup\` brings it back: from this checkout, run ${steps}then \`asdf reshim rust\`, then \`task install\` again"
  fi
  if [ -x "$dir/ornotes" ]; then
    fail "$dir/ornotes comes before $bin on your PATH; remove it, or put $bin ahead of $dir (see docs/development/setup.md)"
  fi
done
[ "$on_path" = yes ] || fail "$bin isn't on your PATH; add it ahead of any other ornotes (see docs/development/setup.md)"

cd "$(git rev-parse --show-toplevel)"
cargo install --locked --root "$root" --path crates/ornotes

resolved=$(command -v ornotes || true)
[ "$resolved" = "$bin/ornotes" ] || fail "ornotes resolves to ${resolved:-nothing}, not $bin/ornotes"
echo "Installed $(ornotes --version) at $bin/ornotes."
