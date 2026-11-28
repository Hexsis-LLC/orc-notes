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
shims="${ASDF_DATA_DIR:-$HOME/.asdf}/shims"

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
    fail "$dir/ornotes, asdf's shim for an ornotes installed under asdf's Rust, comes before $bin on your PATH. Remove that install, not only the shim, or the next \`task setup\` brings it back: from this checkout, run \`asdf exec cargo uninstall ornotes\`, then \`asdf reshim rust\`, then \`task install\` again"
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
