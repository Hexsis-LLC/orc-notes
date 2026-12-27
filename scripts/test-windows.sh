#!/usr/bin/env bash
# Runs the core's, the CLI's, and the sync client's Rust tests on Windows, in
# Git Bash, with every folder that could hold the person's own data pointing at
# a temporary one: HOME, USERPROFILE, APPDATA, LOCALAPPDATA, ORCNOTES_DATA_DIR,
# and CLAUDE_CONFIG_DIR, which is inside that HOME. Temporary folders don't protect the registry, so a test
# that could change something outside them never runs on Windows
# (docs/development/setup.md#build-on-windows).
#
#   scripts/test-windows.sh [k/n | <arguments for cargo test>]
#
# With no argument it runs every test, and with arguments for `cargo test`,
# such as `-p orcnotes --test linking`, only those they name, under the same
# protection.
#
# With k/n it runs the k-th of n shares, as CI's parallel jobs do: Cargo starts
# this script in place of each test program, and it runs every n-th of that
# program's tests, each name matched exactly. So the n shares together run each
# test once, and a new test joins a share with no list to update. A share fails
# on a line of a program's list it doesn't recognise, and when it runs no test
# at all, so a change in how Rust lists tests can't leave them out unseen.
# scripts/test-rust.sh passes a share's names to Cargo all at once, which is
# more than a Windows command line holds.
set -euo pipefail

fail() {
  echo "test-windows: $*" >&2
  exit 2
}

# How Cargo starts it for a share: --share k/n <test program> [arguments].
if [ "${1:-}" = --share ]; then
  share=${2%/*}
  shares=${2#*/}
  program=$3
  shift 3
  # Where the whole share counts its tests, which no test needs to see.
  ran=${TEST_WINDOWS_RAN:-/dev/null}
  unset TEST_WINDOWS_RAN
  listing=$("$program" --list --format terse | tr -d '\r')
  # Counts from a place its name sets, so programs with one or two tests don't
  # all give them to the first share.
  name=${program##*[/\\]}
  place=$(cksum <<<"${name%-*}" | cut -d ' ' -f 1)
  names=()
  listed=0
  while IFS= read -r line; do
    [ -n "$line" ] || continue
    [[ $line == *': test' ]] || fail "$name lists something other than a test: $line"
    if ((place % shares == share - 1)); then
      names+=("${line%: test}")
    fi
    place=$((place + 1))
    listed=$((listed + 1))
  done <<<"$listing"
  echo "test-windows: share $share of $shares runs ${#names[@]} of the $listed tests in $name" >&2
  ((${#names[@]} > 0)) || exit 0
  echo "${#names[@]}" >>"$ran"
  exec "$program" "$@" --exact "${names[@]}"
fi

case "$(uname -s)" in
  MINGW* | MSYS*) ;;
  *) fail "this runs only on Windows, in Git Bash; elsewhere run \`task check:rust\`" ;;
esac
cd "$(dirname "${BASH_SOURCE[0]}")/.."

# Windows gives a program's main thread 1 MiB of stack, which the CLI's debug
# build outgrows and its release build comes nowhere near (issue #377). So the
# tests' builds get 8 MiB, as on Linux.
cargo_test=(cargo test --locked --config "target.'cfg(windows)'.rustflags=['-C', 'link-arg=/STACK:8388608']")
crates=(--no-fail-fast -p orcnotes-core -p orcnotes -p orcnotes-sync-client --lib --bins --tests)
sharing=false
if [ $# -eq 0 ]; then
  cargo_test+=("${crates[@]}")
elif [[ $1 =~ ^([0-9]+)/([0-9]+)$ ]]; then
  share=$((10#${BASH_REMATCH[1]}))
  shares=$((10#${BASH_REMATCH[2]}))
  ((share >= 1 && share <= shares && $# == 1)) \
    || fail "usage: scripts/test-windows.sh [k/n], where 1 <= k <= n"
  sharing=true
  cargo_test+=("${crates[@]}" --config "target.'cfg(windows)'.runner=['$(cygpath -m "$BASH")', '$(cygpath -m "$PWD")/scripts/test-windows.sh', '--share', '$share/$shares']")
else
  cargo_test+=("$@")
fi

# The toolchain's own folders, found while HOME is still the real one, so
# Cargo and rustc keep working with it moved.
CARGO_HOME=$(cygpath -m "${CARGO_HOME:-$HOME/.cargo}")
RUSTUP_HOME=$(cygpath -m "${RUSTUP_HOME:-$HOME/.rustup}")
export CARGO_HOME RUSTUP_HOME

temporary=$(mktemp -d)
# Windows can still hold a cache it made in there, which doesn't fail the run.
trap 'rm -rf "$temporary" 2>/dev/null || true' EXIT
mkdir "$temporary"/{home,home/claude,appdata,localappdata,data}
mine=$(cygpath -m "$temporary")
unset CODEX_HOME GROK_HOME
HOME="$mine/home" \
  USERPROFILE="$mine/home" \
  APPDATA="$mine/appdata" \
  LOCALAPPDATA="$mine/localappdata" \
  ORCNOTES_DATA_DIR="$mine/data" \
  CLAUDE_CONFIG_DIR="$mine/home/claude" \
  TEST_WINDOWS_RAN="$mine/ran" \
  "${cargo_test[@]}"
if $sharing && ! [ -s "$temporary/ran" ]; then
  fail "share $share of $shares ran no test"
fi
