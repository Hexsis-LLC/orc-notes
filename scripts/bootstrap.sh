#!/usr/bin/env bash
# Install every tool .tool-versions pins, through asdf, so a machine with only
# asdf, Git, and basic Unix tools can set up, build, and test OR Notes. Adds
# each missing asdf plugin, installs each pinned version, and adds the Rust
# components. Safe to run again: it skips what is already installed. Run it
# once before `task` exists; `task setup` runs it again after that.
set -euo pipefail

for tool in asdf git; do
  if ! command -v "$tool" >/dev/null; then
    echo "$tool is required; see docs/development/setup.md" >&2
    exit 1
  fi
done

cd "$(git rev-parse --show-toplevel)"

# The repository of each plugin, so every machine adds it from the same source.
plugin_url() {
  case "$1" in
    rust) echo https://github.com/code-lever/asdf-rust.git ;;
    task) echo https://github.com/particledecay/asdf-task.git ;;
    nodejs) echo https://github.com/asdf-vm/asdf-nodejs.git ;;
    pnpm) echo https://github.com/jonathanmorley/asdf-pnpm.git ;;
    github-cli) echo https://github.com/bartlomiejdanek/asdf-github-cli.git ;;
    *)
      echo "No plugin repository for $1; add it to plugin_url in scripts/bootstrap.sh" >&2
      return 1
      ;;
  esac
}

# .tool-versions is the source of truth for the Rust version; rustup reads
# rust-toolchain.toml for the components, so the two must name the same one.
rust_version=$(awk '$1 == "rust" { print $2 }' .tool-versions)
channel=$(sed -n 's/^channel = "\(.*\)"$/\1/p' rust-toolchain.toml)
if [ "$rust_version" != "$channel" ]; then
  echo "rust-toolchain.toml pins $channel but .tool-versions pins rust $rust_version; make them match" >&2
  exit 1
fi

# Read .tool-versions on its own descriptor, so installers can't consume it.
while read -r name version _ <&3; do
  case "$name" in '' | '#'*) continue ;; esac
  if ! asdf plugin list 2>/dev/null | grep -qx "$name"; then
    url=$(plugin_url "$name")
    asdf plugin add "$name" "$url"
  fi
  asdf install "$name" "$version"
done 3<.tool-versions

# rustup reads rust-toolchain.toml here, so the components go to the pinned
# toolchain even when asdf installed it with a minimal profile.
asdf exec rustup component add rustfmt clippy
asdf reshim rust

shims="${ASDF_DATA_DIR:-$HOME/.asdf}/shims"
case ":$PATH:" in
  *":$shims:"*) ;;
  *)
    echo "Installed, but $shims isn't on your PATH, so the pinned tools aren't either; see docs/development/setup.md" >&2
    exit 1
    ;;
esac
echo "Every tool in .tool-versions is installed."
