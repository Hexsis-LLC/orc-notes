#!/usr/bin/env bash
# Runs the Rust tests of every crate but the desktop app's, which
# scripts/test-desktop.sh runs. With no argument it runs them all. With k/n it
# runs the k-th of n shares: it lists every test, sorts the names, and runs
# every n-th name from the k-th, through `cargo test` with each name passed
# exactly. So the n shares together run each test once, every test runs the
# way plain `cargo test` runs it, and a new test joins a share with no list to
# update. CI runs the shares as parallel jobs
# (docs/development/setup.md#continuous-integration).
set -euo pipefail

# A suite that fails doesn't keep the suites after it from running, so one run
# reports every failing test.
cargo_test=(cargo test --locked --no-fail-fast --workspace --exclude orcnotes-desktop)

if [[ $# -eq 0 ]]; then
  exec "${cargo_test[@]}"
fi

usage="usage: scripts/test-rust.sh [k/n], where 1 <= k <= n"
[[ $# -eq 1 && $1 =~ ^([0-9]+)/([0-9]+)$ ]] || {
  echo "$usage" >&2
  exit 2
}
share=$((10#${BASH_REMATCH[1]}))
shares=$((10#${BASH_REMATCH[2]}))
((share >= 1 && share <= shares)) || {
  echo "$usage" >&2
  exit 2
}
if ((shares == 1)); then
  exec "${cargo_test[@]}"
fi

# Builds every test target, then lists its tests, one "<name>: test" line
# each. A name two targets share lands in one share, which runs it in both.
listing="$(mktemp)"
sorted="$(mktemp)"
trap 'rm -f "$listing" "$sorted"' EXIT
"${cargo_test[@]}" -- --list --format terse >"$listing"
sed -n 's/: test$//p' "$listing" | LC_ALL=C sort -u >"$sorted"

names=()
total=0
while IFS= read -r name; do
  if ((total % shares == share - 1)); then
    names+=("$name")
  fi
  total=$((total + 1))
done <"$sorted"

if ((total == 0)); then
  echo "scripts/test-rust.sh: cargo test listed no tests" >&2
  exit 1
fi
echo "scripts/test-rust.sh: share $share of $shares runs ${#names[@]} of $total tests" >&2
if ((${#names[@]} == 0)); then
  exit 0
fi
"${cargo_test[@]}" -- --exact "${names[@]}"
