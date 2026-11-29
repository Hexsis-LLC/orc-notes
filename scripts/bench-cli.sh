#!/usr/bin/env bash
# Measure the ornotes CLI against the response-time targets of NFR-004:
# with a release build and a workspace of 1,000 entries, reads average under
# 50 ms and writes under 100 ms, over 100 calls each. Uses a temporary data
# folder and repository, so it never touches real OR Notes data.
# The project's `bench` task runs this. Exits 1 when a target is missed.
set -euo pipefail

cd "$(git rev-parse --show-toplevel)"
cargo build --release --quiet -p ornotes
BIN="$PWD/target/release/ornotes"

WORK="$(mktemp -d)"
trap 'rm -rf "$WORK"' EXIT
export ORNOTES_DATA_DIR="$WORK/data"
export CLAUDE_CONFIG_DIR="$WORK/claude"
export ORNOTES_SESSION=bench
mkdir -p "$WORK/repo/.git"
cd "$WORK/repo"

"$BIN" skills install >/dev/null
"$BIN" skills ack >/dev/null
"$BIN" init >/dev/null
"$BIN" session start bench --harness claude-code >/dev/null

echo "Seeding 1,000 entries..."
for n in $(seq 1 1000); do
  "$BIN" entry add "Seeded entry $n" --workflow work --status todo --body "Body of entry $n." >/dev/null
done

TIMEFORMAT=%R

# Prints the average milliseconds per call of a command run 50 times.
average_ms() {
  local total
  total=$( { time for n in $(seq 1 50); do "$@" "$n" >/dev/null; done; } 2>&1 )
  awk -v total="$total" 'BEGIN { printf "%.1f", total * 1000 / 50 }'
}

list() { "$BIN" entry list --all >/dev/null; }
show() { "$BIN" entry show "e$1"; }
add() { "$BIN" entry add "Timed entry $1" --workflow work --status todo; }
status() { "$BIN" entry status "e$1" doing; }

list_ms=$(average_ms list)
show_ms=$(average_ms show)
add_ms=$(average_ms add)
status_ms=$(average_ms status)

read_ms=$(awk -v a="$list_ms" -v b="$show_ms" 'BEGIN { printf "%.1f", (a + b) / 2 }')
write_ms=$(awk -v a="$add_ms" -v b="$status_ms" 'BEGIN { printf "%.1f", (a + b) / 2 }')

echo "entry list:   ${list_ms} ms"
echo "entry show:   ${show_ms} ms"
echo "entry add:    ${add_ms} ms"
echo "entry status: ${status_ms} ms"
echo "reads average ${read_ms} ms (target under 50 ms); writes average ${write_ms} ms (target under 100 ms)"

awk -v r="$read_ms" -v w="$write_ms" 'BEGIN { exit !(r < 50 && w < 100) }' || {
  echo "A response-time target was missed." >&2
  exit 1
}
