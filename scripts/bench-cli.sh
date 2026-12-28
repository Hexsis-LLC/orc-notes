#!/usr/bin/env bash
# Measure the orcnotes CLI against the response-time targets of NFR-001 of
# tracks tracking-health and retro-findings: with a release build and a
# workspace of 1,000 entries, 5,000 log lines, and about 100,000 settled
# checkpoint items, reads, `orcnotes waiting` and `entry list --text` over the
# 5,000 log lines among them (agent-friction NFR-001), average under 50 ms and writes under 100 ms,
# including a write that opens a checkpoint over entries with checklists,
# revisit times, and blockers, and a `log add` with two follow-ups;
# `orcnotes retro` averages under 200 ms, and `orcnotes session check`,
# plain and with `--reload`, under 50 ms. Uses a temporary data folder, Claude Code folder, and
# repository, so it never touches real Orc Notes data or the installed skill,
# and its own HOME and PATH, so nothing installed on the machine affects it.
# Builds into CARGO_TARGET_DIR when set. The project's `bench` task runs
# this. Exits 1 when a target is missed or a timed write didn't take effect.
set -euo pipefail

cd "$(git rev-parse --show-toplevel)"
cargo build --release --quiet -p orcnotes
TARGET="${CARGO_TARGET_DIR:-target}"
case "$TARGET" in
  /*) ;;
  *) TARGET="$PWD/$TARGET" ;;
esac
BIN="$TARGET/release/orcnotes"

WORK="$(mktemp -d)"
trap 'rm -rf "$WORK"' EXIT
export ORCNOTES_DATA_DIR="$WORK/data"
# The machine's own PATH and home can hold the CLI from before the
# rename, which refuses writes; the bench measures the CLI, not the machine.
export HOME="$WORK/home"
export CLAUDE_CONFIG_DIR="$HOME/claude"
unset CODEX_HOME GROK_HOME
export PATH="/usr/bin:/bin"
mkdir -p "$CLAUDE_CONFIG_DIR"
mkdir -p "$WORK/repo/.git"
cd "$WORK/repo"

s() { "$BIN" --session bench "$@"; }

# Settles every pending item of the session's open checkpoint, grouped by
# kind, with the outcome that says nothing needed doing. A next_step_stale
# item takes none, so its entry's next step is confirmed instead. The
# bench's data raises no other item that only a write settles.
settle_all() {
  local kind ids entry
  for entry in $(s checkpoint show | awk '
      /^- c[0-9]+\.[0-9]+ \[/ { k = $3; entry = $4; next }
      /^    pending:/ && k == "[next_step_stale]" { print entry }'); do
    s entry next "$entry" --still-current --note "Bench." >/dev/null
  done
  for kind in log_line friction entry_not_updated open_fog checklist_open; do
    ids=$(s checkpoint show | awk -v kind="[$kind]" '
      /^- c[0-9]+\.[0-9]+ \[/ { id = $2; k = $3; next }
      /^    pending:/ && k == kind { print id }')
    [ -z "$ids" ] && continue
    case "$kind" in
      log_line) set -- --outcome no-promise ;;
      friction) set -- --outcome none ;;
      entry_not_updated) set -- --outcome no-update-needed --note "Bench." ;;
      open_fog | checklist_open) set -- --outcome still-open --note "Bench." ;;
    esac
    # shellcheck disable=SC2086
    s checkpoint settle $ids "$@" >/dev/null
  done
}

"$BIN" skills install --all >/dev/null
"$BIN" skills ack >/dev/null
"$BIN" init >/dev/null
"$BIN" session start bench --harness claude-code >/dev/null
# Acknowledge the baseline's start instruction (i1); the baseline has no
# write instruction, so none comes due while the writes are timed. Open and
# settle the session's first checkpoint (c1), so no checkpoint holds the
# seeding: the next comes due only 20 minutes after it was settled.
s instructions ack i1 >/dev/null
s checkpoint run >/dev/null
settle_all
# The seeding makes thousands of writes without a context check, which would
# hold them after 25; a user who runs such a session raises it.
s workspace set --context-check-every 1000000 --context-check-after 30d --user-said "Bench: no context check while seeding." >/dev/null

echo "Seeding 1,000 entries and 5,000 log lines..."
for n in $(seq 1 1000); do
  s entry add "Seeded entry $n" --workflow work --status todo --next-step "Start it." --next-by agent --body "Body of entry $n." >/dev/null
done
# One line in five names an entry, each entry once, so drift counts read
# real rows and no entry drifts.
for n in $(seq 1 5000); do
  if [ $((n % 5)) -eq 0 ]; then
    s log add "Seeded line $n." --entry "e$((n / 5))" >/dev/null
  else
    s log add "Seeded line $n." >/dev/null
  fi
done
# Raise and settle everything the seeding wrote, so each timed checkpoint
# below covers what a working session would: the lines since the last
# checkpoint, and every entry that changed since its next step was set.
s checkpoint run >/dev/null
settle_all
# Seed settled checkpoint history, as a long-lived database holds: each
# `checkpoint run` raises an open_fog item for each of 1,000 open fog items,
# and the friction question, and each is settled, so every timed write below
# runs against about 100,000 settled items. The fog items are dismissed
# before anything is timed, so no timed checkpoint raises them.
echo "Seeding settled checkpoint history..."
for n in $(seq 1 1000); do
  s fog add "Seeded question $n?" >/dev/null
done
for n in $(seq 1 100); do
  s checkpoint run >/dev/null
  settle_all
done
for n in $(seq 1 1000); do
  s fog dismiss "f$n" --reason "Bench: only the history needed it." >/dev/null
done
settled_items=$(s --json checkpoint list | grep -o '"items":[0-9]*' | awk -F: '{ total += $2 } END { print total }')
echo "Settled checkpoint items: $settled_items"
# Entries with what the checkpoint kinds of retro-findings read: 100 with a
# checklist item, 100 parked until a revisit time, and 100 blocked by
# another, which the timed checkpoint below computes over.
echo "Seeding checklists, revisit times, and blockers..."
for n in $(seq 601 700); do
  s entry checklist add "e$n" "Check entry $n" >/dev/null
  s entry next "e$((n + 100))" --next-step "Wait for it." --next-by agent --revisit 3d --reason "Waits on it." >/dev/null
  s entry link "e$((n + 200))" --blocked-by "e$((n + 300))" >/dev/null
done
# 50 entries waiting on the human, each with a human note, which the timed
# `orcnotes waiting` reads with each one's versions.
echo "Seeding entries waiting on the human..."
cat >"$WORK/note.md" <<'NOTE'
## What this is

A seeded entry.

## What I need from you

An answer.

## Why it needs you

Only a person can give it.

## Options

1. Yes.
2. No.

## My recommendation

Option 1.

## How to answer

Tell me in the chat.
NOTE
for n in $(seq 401 450); do
  s entry status "e$n" doing --next-step "Ask the user." --next-by agent >/dev/null
  s entry status "e$n" needs-human --human-note-file "$WORK/note.md" --next-step "Wait for the answer." --next-by human >/dev/null
done

TIMEFORMAT=%R

# Prints the average milliseconds per call of a command run 50 times. A call
# that fails stops the bench, printing its error, since its time means
# nothing.
average_ms() {
  local total
  total=$( { time for n in $(seq 1 50); do "$@" "$n" >/dev/null 2>"$WORK/error" || echo failed >"$WORK/failed"; done; } 2>&1 )
  if [ -e "$WORK/failed" ]; then
    echo "$1 failed: $(cat "$WORK/error")" >&2
    exit 1
  fi
  awk -v total="$total" 'BEGIN { printf "%.1f", total * 1000 / 50 }'
}

list() { "$BIN" entry list --all >/dev/null; }
show() { "$BIN" entry show "e$1"; }
waiting() { "$BIN" waiting; }
# A text search, which reads every entry's next step, checklist items, and
# the log lines naming it; `#<n>` also matches the number standing alone.
text_search() { "$BIN" entry list --text "#$1"; }
add() { s entry add "Timed entry $1" --workflow work --status todo --next-step "Start it." --next-by agent; }
status() { s entry status "e$1" doing --next-step "Finish it." --next-by agent; }
follow_ups() {
  s log add "Timed line $1 promises two things." --entry "e$((100 + $1))" \
    --follow-up "Timed follow-up $1a" --follow-up-next "Do it." --follow-up-by agent \
    --follow-up "Timed follow-up $1b" --follow-up-next "Do it." --follow-up-by agent \
    --follow-up-workflow work --follow-up-status todo
}

# A retro, a plain context check, which lists every standing instruction,
# and one answered with --reload, which prints each in full and records the
# check.
retro() { s retro; }
check() { s session check; }
reload() { s session check --reload; }

list_ms=$(average_ms list)
show_ms=$(average_ms show)
waiting_ms=$(average_ms waiting)
text_search_ms=$(average_ms text_search)
add_ms=$(average_ms add)
status_ms=$(average_ms status)
follow_ups_ms=$(average_ms follow_ups)
retro_ms=$(average_ms retro)
check_ms=$(average_ms check)
reload_ms=$(average_ms reload)

# A write that opens a checkpoint: with the cadence at every write and one
# second, each timed `log add` opens one. Settling it and waiting the second
# aren't timed. Runs 20 times, since each waits a second. The setting's own
# write opens one too, under the new cadence, which is settled first.
s workspace set --checkpoint-every 1 --checkpoint-min-interval 1s --user-said "Bench: open a checkpoint at every write." >/dev/null
settle_all
cadence_before=$(s checkpoint list | grep -c "(on the cadence)" || true)
opening_total=0
for n in $(seq 1 20); do
  sleep 1.1
  took=$( { time s log add "Timed line opening a checkpoint $n." >/dev/null; } 2>&1 )
  opening_total=$(awk -v a="$opening_total" -v b="$took" 'BEGIN { print a + b }')
  settle_all
done
opening_ms=$(awk -v total="$opening_total" 'BEGIN { printf "%.1f", total * 1000 / 20 }')

# A refused write runs fast, so check that every timed write took effect.
added=$("$BIN" entry list --all | grep -c "Timed entry" || true)
moved=$("$BIN" entry list --all --status doing | grep -c "Seeded entry" || true)
followed=$("$BIN" entry list --all | grep -c "Timed follow-up" || true)
opened=$(( $(s checkpoint list | grep -c "(on the cadence)" || true) - cadence_before ))
if [ "$added" -ne 50 ] || [ "$moved" -ne 50 ] || [ "$followed" -ne 100 ] || [ "$opened" -ne 20 ]; then
  echo "Timed writes failed: $added of 50 entries added, $moved of 50 moved, $followed of 100 follow-ups created, $opened of 20 checkpoints opened." >&2
  exit 1
fi

read_ms=$(awk -v a="$list_ms" -v b="$show_ms" -v c="$waiting_ms" -v d="$text_search_ms" \
  'BEGIN { printf "%.1f", (a + b + c + d) / 4 }')
write_ms=$(awk -v a="$add_ms" -v b="$status_ms" -v c="$follow_ups_ms" -v d="$opening_ms" \
  'BEGIN { printf "%.1f", (a + b + c + d) / 4 }')
slowest_write=$(awk -v a="$add_ms" -v b="$status_ms" -v c="$follow_ups_ms" -v d="$opening_ms" \
  'BEGIN { m = a; if (b > m) m = b; if (c > m) m = c; if (d > m) m = d; print m }')
slowest_read=$(awk -v a="$list_ms" -v b="$show_ms" -v c="$waiting_ms" -v d="$text_search_ms" \
  'BEGIN { m = a; if (b > m) m = b; if (c > m) m = c; if (d > m) m = d; print m }')

echo "entry list:                      ${list_ms} ms"
echo "entry show:                      ${show_ms} ms"
echo "waiting:                         ${waiting_ms} ms"
echo "entry list --text:               ${text_search_ms} ms"
echo "entry add:                       ${add_ms} ms"
echo "entry status:                    ${status_ms} ms"
echo "log add with two follow-ups:     ${follow_ups_ms} ms"
echo "log add opening a checkpoint:    ${opening_ms} ms"
echo "retro:                           ${retro_ms} ms (target under 200 ms)"
echo "session check:                   ${check_ms} ms (target under 50 ms)"
echo "session check --reload:          ${reload_ms} ms (target under 50 ms)"
echo "reads average ${read_ms} ms (target under 50 ms); writes average ${write_ms} ms (target under 100 ms)"

# Each timed operation must meet its target on its own, so a slow new write
# can't hide behind fast ones in the average.
awk -v r="$slowest_read" -v w="$slowest_write" -v t="$retro_ms" -v c="$check_ms" -v l="$reload_ms" \
  'BEGIN { exit !(r < 50 && w < 100 && t < 200 && c < 50 && l < 50) }' || {
  echo "A response-time target was missed." >&2
  exit 1
}
