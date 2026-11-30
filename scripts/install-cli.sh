#!/usr/bin/env bash
# Install the orcnotes CLI from this checkout into ~/.local/bin, outside asdf's
# per-version folders, so it runs from any folder whatever Rust asdf selects
# there. Refuses, and exits 1, unless ~/.local/bin is on PATH ahead of every
# other orcnotes. The project's `install` task runs this.
set -euo pipefail

fail() {
  echo "$*" >&2
  exit 1
}

root="$HOME/.local"
bin="$root/bin"
asdf_data="${ASDF_DATA_DIR:-$HOME/.asdf}"
shims="$asdf_data/shims"

# Prints the steps that remove every orcnotes installed under an asdf Rust, one
# `cargo uninstall --root` per version that holds one, or nothing when none
# does. The install may sit under a Rust other than the one this checkout pins,
# and the pinned Rust's cargo looks only in its own install folder.
uninstall_steps() {
  local found rust_root
  for found in "$asdf_data"/installs/rust/*/bin/orcnotes; do
    [ -e "$found" ] || continue
    rust_root=${found%/bin/orcnotes}
    printf '`asdf exec cargo uninstall --root %q orcnotes`, ' "$rust_root"
  done
}

# Prints the steps that remove every orcnotes another asdf plugin installed,
# naming each binary and the reshim that then drops the shim, or nothing when
# no plugin holds one.
other_plugin_steps() {
  local found plugin
  for found in "$asdf_data"/installs/*/*/bin/orcnotes; do
    [ -e "$found" ] || continue
    plugin=${found#"$asdf_data"/installs/}
    plugin=${plugin%%/*}
    [ "$plugin" = rust ] && continue
    printf 'remove %q, then run `asdf reshim %q`; ' "$found" "$plugin"
  done
}

# The CLI was `ornotes` before the rename to Orc Notes, and `task install`
# put it here. Remove it first: the new CLI refuses writes while it's left.
# Only a program carrying the skill marker every OR Notes build embeds is the
# old CLI, and the advice follows the CLI's rules: `cargo uninstall` only for
# one cargo's records list that isn't a symbolic link, `rm` otherwise.
old_cli="$bin/ornotes"
if LC_ALL=C grep -qF '<!-- ornotes-skill-version: ' "$old_cli" 2>/dev/null; then
  # Single-quoted, so the command works pasted whatever the path holds.
  closed_quote="'\\''"
  if [ ! -L "$old_cli" ] && grep -qF '"ornotes ' "$root/.crates2.json" 2>/dev/null; then
    remove="cargo uninstall --root '${root//\'/$closed_quote}' ornotes"
  else
    remove="rm '${old_cli//\'/$closed_quote}'"
  fi
  fail "$old_cli is the CLI from before the rename to Orc Notes; remove it with \`$remove\`, then run \`task install\` again"
fi

# Walk PATH in order: ~/.local/bin must come before any other orcnotes.
on_path=no
IFS=: read -r -a dirs <<<"$PATH"
for dir in "${dirs[@]}"; do
  if [ "$dir" = "$bin" ]; then
    on_path=yes
    break
  fi
  if [ -x "$dir/orcnotes" ] && [ "$dir" = "$shims" ]; then
    # An orcnotes installed under asdf's Rust before task install existed: the
    # next `asdf reshim rust`, which the bootstrap runs, restores a removed shim
    # while the binary stays in asdf's install folder, so remove the binary.
    steps=$(uninstall_steps)
    if [ -z "$steps" ]; then
      others=$(other_plugin_steps)
      if [ -n "$others" ]; then
        fail "$dir/orcnotes, an asdf shim, comes before $bin on your PATH, and runs an orcnotes that an asdf plugin other than Rust installed: ${others}then run \`task install\` again"
      fi
      fail "$dir/orcnotes, an asdf shim, comes before $bin on your PATH, and no asdf install holds an orcnotes ($asdf_data/installs/*/*/bin/orcnotes). Run \`asdf reshim rust\`, which removes a stale shim, then \`task install\` again; if the shim stays, run \`asdf which orcnotes\` from this checkout, which prints the path of the orcnotes it runs, and remove the file at that path"
    fi
    fail "$dir/orcnotes, asdf's shim for an orcnotes installed under asdf's Rust, comes before $bin on your PATH. Remove that install, not only the shim, or the next \`task setup\` brings it back: from this checkout, run ${steps}then \`asdf reshim rust\`, then \`task install\` again"
  fi
  if [ -x "$dir/orcnotes" ]; then
    fail "$dir/orcnotes comes before $bin on your PATH; remove it, or put $bin ahead of $dir (see docs/development/setup.md)"
  fi
done
[ "$on_path" = yes ] || fail "$bin isn't on your PATH; add it ahead of any other orcnotes (see docs/development/setup.md)"

cd "$(git rev-parse --show-toplevel)"
cargo install --locked --root "$root" --path crates/orcnotes

resolved=$(command -v orcnotes || true)
[ "$resolved" = "$bin/orcnotes" ] || fail "orcnotes resolves to ${resolved:-nothing}, not $bin/orcnotes"
echo "Installed $(orcnotes --version) at $bin/orcnotes."
