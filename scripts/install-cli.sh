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

# Walk PATH in order: ~/.local/bin must come before any other ornotes.
on_path=no
IFS=: read -r -a dirs <<<"$PATH"
for dir in "${dirs[@]}"; do
  if [ "$dir" = "$bin" ]; then
    on_path=yes
    break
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
