#!/usr/bin/env bash
# Install every tool .tool-versions pins, through asdf, so a machine with only
# asdf, Git, GitHub CLI, and basic Unix tools can set up, build, and test Orc
# Notes. Checks that GitHub CLI, which asdf doesn't manage, is on PATH. Adds
# each missing asdf plugin at its pinned commit, installs each pinned version,
# adds the Rust components, and checks that every pinned tool's commands
# resolve to asdf's shims. It refuses, and exits 1, whenever something doesn't
# match; it never falls back. Safe to run again. Run it once before `task`
# exists; `task setup` runs it again after that.
set -euo pipefail

fail() {
  echo "$*" >&2
  exit 1
}

for tool in asdf git; do
  command -v "$tool" >/dev/null || fail "$tool is required; see docs/development/setup.md"
done

cd "$(git rev-parse --show-toplevel)"

# The repository of each plugin, so every machine adds it from the same source.
plugin_url() {
  case "$1" in
    rust) echo https://github.com/code-lever/asdf-rust.git ;;
    task) echo https://github.com/particledecay/asdf-task.git ;;
    nodejs) echo https://github.com/asdf-vm/asdf-nodejs.git ;;
    pnpm) echo https://github.com/jonathanmorley/asdf-pnpm.git ;;
    gitleaks) echo https://github.com/jmcvetta/asdf-gitleaks.git ;;
    *) fail "No plugin repository for $1; add it to plugin_url in scripts/bootstrap.sh" ;;
  esac
}

# The commit of each plugin, so every machine runs the same plugin code.
plugin_ref() {
  case "$1" in
    rust) echo 6b521d15017696e8faf1c6bc4be789656e538ea3 ;;
    task) echo 0831b3c2a6383b46a99c225aa8ae76db03cbbd1a ;;
    nodejs) echo 779c8dc84b3bdab38c2c80622d315c2c3267f74b ;;
    pnpm) echo 34bb74c0b9bb66f5d14f8ae7ad38777c81bb3da5 ;;
    gitleaks) echo 0cc0d7ef27a70041f12707aa0c5586a1ed4f1fbe ;;
    *) fail "No plugin commit for $1; add it to plugin_ref in scripts/bootstrap.sh" ;;
  esac
}

# The commands each tool puts on PATH, each of which must resolve to a shim.
tool_commands() {
  case "$1" in
    rust) echo cargo rustc rustup rustfmt cargo-clippy ;;
    task) echo task ;;
    nodejs) echo node npm npx ;;
    pnpm) echo pnpm ;;
    gitleaks) echo gitleaks ;;
    *) fail "No commands listed for $1; add them to tool_commands in scripts/bootstrap.sh" ;;
  esac
}

data="${ASDF_DATA_DIR:-$HOME/.asdf}"
shims="$data/shims"
case ":$PATH:" in
  *":$shims:"*) ;;
  *) fail "$shims isn't on your PATH; put it first on PATH (see docs/development/setup.md)" ;;
esac

# Whether a file is an asdf shim: asdf writes a `# asdf-plugin:` line near the
# top of every shim, so this finds one in any folder, under any spelling.
is_asdf_shim() {
  local line
  for _ in 1 2 3 4 5; do
    IFS= read -r line || return 1
    [[ $line == '# asdf-plugin:'* ]] && return 0
  done <"$1"
  return 1
}

# GitHub CLI is a machine prerequisite, installed outside asdf, so its asdf
# shim, left by the github-cli plugin this script used to add, must not shadow
# it, whether it sits in $shims or in a shims folder an older ASDF_DATA_DIR left
# on PATH.
gh_path=$(command -v gh || true)
gh_fix="install GitHub CLI from https://cli.github.com or with your platform's package manager (see docs/development/setup.md)"
[ -n "$gh_path" ] || fail "gh isn't on your PATH; $gh_fix"
if [ "$gh_path" = "$shims/gh" ] || is_asdf_shim "$gh_path"; then
  # The plugin is removed from the data folder that holds the shim, which may
  # not be the current one.
  case "$gh_path" in
    */shims/gh)
      printf -v gh_data '%q' "${gh_path%/shims/gh}"
      gh_remove="run \`ASDF_DATA_DIR=$gh_data asdf plugin remove github-cli\`"
      ;;
    *) gh_remove="remove $gh_path" ;;
  esac
  fail "gh resolves to asdf's shim $gh_path, but asdf no longer manages GitHub CLI; $gh_remove, then $gh_fix"
fi

# .tool-versions is the source of truth for the Rust version; rustup reads
# rust-toolchain.toml for the components, so the two must name the same one.
version_pattern='^[0-9]+\.[0-9]+\.[0-9]+$'
rust_version=$(awk '$1 == "rust" { print $2 }' .tool-versions)
channel=$(sed -nE "s/^[[:space:]]*channel[[:space:]]*=[[:space:]]*[\"']([^\"']*)[\"'].*$/\1/p" rust-toolchain.toml)
[ -n "$rust_version" ] || fail ".tool-versions has no rust line with a version"
[ -n "$channel" ] || fail "rust-toolchain.toml has no channel = \"<version>\" line"
[[ $rust_version =~ $version_pattern ]] || fail ".tool-versions pins rust '$rust_version', not a version such as 1.100.1"
[[ $channel =~ $version_pattern ]] || fail "rust-toolchain.toml pins channel '$channel', not a version such as 1.100.1"
[ "$rust_version" = "$channel" ] ||
  fail "rust-toolchain.toml pins $channel but .tool-versions pins rust $rust_version; make them match"

# Each line: plugin name, repository URL, and checked-out commit last.
plugins=$(asdf plugin list --urls --refs)
installed_url() { awk -v n="$1" '$1 == n && NF >= 3 { print $2 }' <<<"$plugins"; }
installed_ref() { awk -v n="$1" '$1 == n && NF >= 3 { print $NF }' <<<"$plugins"; }

tools=()
versions=()
# Read .tool-versions on its own descriptor, so installers can't consume it,
# and read a last line that has no newline.
while read -r name version _ <&3 || [ -n "${name:-}" ]; do
  case "$name" in '' | '#'*) continue ;; esac
  [ -n "${version:-}" ] || fail ".tool-versions names $name with no version"
  url=$(plugin_url "$name")
  ref=$(plugin_ref "$name")
  current_url=$(installed_url "$name")
  if [ -z "$current_url" ]; then
    asdf plugin add "$name" "$url"
  elif [ "$current_url" != "$url" ]; then
    fail "asdf's $name plugin comes from $current_url, not $url; run \`asdf plugin remove $name\` and run this again"
  fi
  if [ "$(installed_ref "$name")" != "$ref" ]; then
    asdf plugin update "$name" "$ref"
  fi
  asdf install "$name" "$version"
  tools+=("$name")
  versions+=("$version")
  name=''
done 3<.tool-versions

# rustup reads rust-toolchain.toml here, so the components go to the pinned
# toolchain even when asdf installed it with a minimal profile.
asdf exec rustup component add rustfmt clippy
asdf reshim rust

# Each command must resolve to its asdf shim. Under a tool asdf runs, such as
# `task setup`, asdf puts that tool's own install folder first on PATH, so the
# pinned version's install folder counts as asdf too.
for i in "${!tools[@]}"; do
  tool=${tools[$i]}
  installs="$data/installs/$tool/${versions[$i]}/"
  commands=$(tool_commands "$tool")
  for cmd in $commands; do
    resolved=$(command -v "$cmd" || true)
    case "$resolved" in
      "$shims/$cmd" | "$installs"*) ;;
      *) fail "$cmd resolves to ${resolved:-nothing}, not $shims/$cmd; put $shims first on your PATH (see docs/development/setup.md)" ;;
    esac
  done
done
echo "Every tool in .tool-versions is installed, and asdf's shims come first on PATH."
