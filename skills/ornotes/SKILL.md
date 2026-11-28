---
name: ornotes
description: Track every commitment an orchestrator makes (work, questions owed to the user, checks, tests, research, prototypes) in OR Notes with the `ornotes` CLI, so nothing slips. Use at the start of every agent conversation where you coordinate work, after compaction, and whenever you commit to something.
---

# OR Notes

OR Notes keeps track of everything you, the orchestrator, have committed to, so nothing slips. You record it with the `ornotes` CLI; people read it in the OR Notes app.

## When to use OR Notes

Record every commitment as an entry before you act on it: work, a question you owe the user, or something to check, test, research, or prototype. Only the orchestrator writes to OR Notes; record what your subagents did yourself.

## Start or resume a session

Run `ornotes init` once in a repository, then `ornotes session start <name> --harness <harness>` (such as `claude-code`), or `ornotes session resume <name>` to see its unfinished entries, fog items, and recent versions. Name the acting session on every write with `--session <name>` or the `ORNOTES_SESSION` environment variable. When a new agent conversation starts, run `ornotes session list`, look for stale sessions, and ask the user whether to clean them up.

## The baseline

`ornotes init` creates the workspace from the baseline: the workflows `work`, `question` (a question you owe the user), and `check` (something to check, test, research, or prototype), and three workspace instructions. `ornotes instructions` prints each workflow's statuses and transitions.

## Entries, workflows, and transitions

`ornotes entry add <title> --workflow <workflow>` adds an entry, and `ornotes entry status <entry> <status>` moves it along a transition its workflow allows; `ornotes entry transitions <entry>` lists where it can go. Define and reshape workflows, statuses, and transitions with `ornotes workflow`. Every change to an entry writes a version: see `ornotes entry history` and `ornotes entry diff`.

## Links, maps, and fog

Link entries with `ornotes entry link <entry> --part-of|--blocked-by|--related-to <entry>`. Add a fog item with `ornotes fog add <title>` for a known unknown, and turn it into an entry with `ornotes fog promote`. `ornotes map` shows entries nested by "part of", with their fog items.

## Instructions and when to reread them

Read `ornotes instructions` at the start of each agent conversation, after compaction, and whenever the CLI prints instructions you haven't acted on. Instructions come in global, harness, and workspace layers, each with a cadence: `start`, `every:<N>` writes, or `close`.

## References

`ornotes link` builds an `ornotes://` reference to a workspace, session, entry, version, comparison, or filtered view of entries, and `ornotes show <reference>` prints what one names.

## JSON output

Add `--json` to any command to get one JSON object: `{"ok": true, "data", "instructions", "notices"}`, or `{"ok": false, "error": {"code", "message", "details"}, "instructions", "notices"}` on failure. Act on its `instructions`.
