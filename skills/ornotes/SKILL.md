---
name: ornotes
description: Track every commitment an orchestrator makes (work, questions owed to the user, checks, tests, research, prototypes) in OR Notes with the `ornotes` CLI, so nothing slips. Use at the start of every agent conversation where you coordinate work, after compaction, and whenever you commit to something.
---

# OR Notes

OR Notes keeps track of everything you, the orchestrator, have committed to, so nothing slips. You write to it only through the `ornotes` CLI; people read it in the OR Notes app. It runs on this machine and keeps one database for all workspaces.

OR Notes tracks commitments, not documentation. Only the orchestrator writes to it: record what your subagents did yourself.

## When to use OR Notes

- Record every commitment as an entry before you act on it: a piece of work, a question you owe the user, or something to check, test, research, or prototype.
- Move each entry's status as the work moves, so the workspace always shows what is unfinished.
- Check often. List unfinished entries and open fog (`ornotes entry list` shows both) and pick up anything that has slipped. Nothing marks work as stale for you: decide what stale means for this work.

## Start of every agent conversation

1. In a repository with no workspace yet, run `ornotes init` first. `ornotes session list` says so when there is none (`WORKSPACE_NOT_INITIALISED`), and then there's no session to resume.
2. Run `ornotes session list` to see the open sessions, their last activity (as an age such as `2h ago`), and their unfinished entries and fog. Look for stale sessions and ask the user whether to clean them up (close them, which keeps them readable).
3. Resume your session with `ornotes session resume <name>`, or start one with `ornotes session start <name> --harness <harness>`. Use the harness you run in: `claude-code`, `codex`, or `t3-code`. Resuming prints where you stand: unfinished entries, those waiting on the human, fog, the most recent session log lines, and recent versions.
4. Read `ornotes instructions --session <name>` and follow them.
5. Name the acting session on every write with `--session <name>`.
6. As you work, log each decision, approval, and merge with `ornotes log add <text>` (see [Session log](#session-log)). OR Notes is your only log: keep no checkpoint file beside it.

After compaction, run `ornotes session resume <name>` again and read its summary before you act, then reread `ornotes instructions`.

Every worktree of a repository shares its workspace; `ornotes workspace show` shows it and `ornotes workspace list` lists them all. Outside a repository, name a workspace with `--workspace <name>` on every command (`ornotes init --workspace <name>` creates it).

## The baseline

`ornotes init` creates the workspace from the baseline. `ornotes init --empty` starts with nothing, and `ornotes init --from <workspace>` copies another workspace's workflows and workspace instructions. Every status belongs to a status group: to do (`todo`), in progress (`in_progress`), waiting (`waiting`), or done (`done`). An entry is unfinished while its status is outside the done group.

- `work`: `todo` (to do), `doing` (in progress), `waiting` (waiting), `needs-human` (waiting, needs the human), `done` (done), `dropped` (done). Transitions: `todo` to `doing`, `doing` to `waiting`, `waiting` to `doing`, `doing` to `needs-human`, `needs-human` to `doing`, `doing` to `done`, `done` to `doing`, and any status to `dropped`.
- `question`, for a question you owe the user: `open` (to do), `asked` (waiting, needs the human), `answered` (done), `dropped` (done). Transitions: `open` to `asked`, `asked` to `answered`, `open` to `answered`, `asked` to `open`, and any status to `dropped`.
- `check`, for something to check, test, research, or prototype: `todo` (to do), `doing` (in progress), `done` (done), `dropped` (done). Transitions: `todo` to `doing`, `doing` to `todo`, `doing` to `done`, and any status to `dropped`.

The baseline also adds three workspace instructions: record every commitment first (at session start), list unfinished entries and open fog (every 10 writes), and empty the session before closing it (at close).

This is only where a workspace starts. Agents reshape workflows as they learn how the user and the project work, so the live workflows can differ from this list: `ornotes instructions` always prints the real ones.

## Entries

- `ornotes entry add <title> --workflow <workflow> [--status <status>] [--body <text> | --body-file <path>]` adds an entry in the acting session; it starts in the workflow's first status unless you give one. `--body-file -` reads the body from standard input. Add links at the same time with `--part-of`, `--blocked-by`, and `--related-to`.
- `ornotes entry status <entry> <status>` moves an entry along a transition. A move no transition allows is refused with `TRANSITION_NOT_ALLOWED`, and the refusal lists the allowed statuses; `ornotes entry transitions <entry>` lists them too.
- `ornotes entry edit <entry> [--title <title>] [--body <text> | --body-file <path>] [--append <text>]` rewrites the title or the Markdown body, or appends to it.
- `ornotes entry workflow <entry> <workflow> --status <status>` moves an entry to another workflow, and `ornotes entry move <entry> --to-session <session>` moves it, with its fog items, to another session.
- `ornotes entry show <entry>` shows one; `ornotes entry list` lists unfinished entries, most recently changed first, with filters `--session`, `--workflow`, `--status`, `--group`, `--needs-human`, `--parent`, `--text`, `--all` (include done), and `--deleted`. After the entries it lists the open fog items of the workspace, or of the `--session` session, under `Open fog:` (the `fog` array in JSON); the entry filters don't narrow it.
- Every change writes a version. `ornotes entry history <entry>` lists them, `ornotes entry show <entry> --version <n>` reads one, and `ornotes entry diff <entry> <from> [<to>]` compares two. `ornotes changes --since <point>` lists what changed since a time (`2026-11-29T10:00:00Z`), a duration (`30m`, `2h`, `3d`), or a version (`e12@3`).
- `ornotes entry delete <entry>` hides an entry and keeps its history; `ornotes entry restore <entry>` brings it back. To abandon work, move it to `dropped` instead.

## Session log

Each session keeps a log: a chronological, append-only journal whose lines each have their text, time, and session. Log what isn't one entry's state: decisions, approvals, merges, the user's answers, and handoffs. An entry's own progress belongs in the entry, its status and body.

- `ornotes log add <text> [--entry <entry>]...` writes a line in the acting session; repeat `--entry` for each entry the line is about, naming each once. A deleted entry is refused with `ENTRY_DELETED`, so log a deletion before you run `ornotes entry delete`. It counts as a write for instruction cadences. Lines can't be edited or removed: to correct one, log another.
- `ornotes log` lists the log of the workspace, or of one session with `--session <name>`, newest last, with ages such as `3m ago` (`--json` gives each line's `written_at` time). `--since <point>` lists only lines after a time, duration, or version, as `ornotes changes` takes, and `--limit <n>` only the most recent n lines (50 by default). When the limit leaves lines out, it says how many (`omitted` in JSON).
- `ornotes session resume <name>` shows the session's 10 most recent lines.

## Workflows

Reshape workflows with `ornotes workflow`: `list`, `show`, `create`, `rename`, `delete --move-to <workflow>:<status>`, `status add <workflow> <status> --group <group> [--needs-human] [--after <status>]`, `status rename`, `status set` (`--group`, `--needs-human`, `--not-needs-human`, `--position`), `status merge --into <status>`, `status remove --move-to <status>`, `transition add|remove <workflow> --from <status|any> --to <status>`, and `move-entries --from <workflow>:<status> --to <workflow>:<status>`. Each change moves every affected entry all at once or not at all, and gives each one a new version.

## Links, maps, and fog

- Link entries with `ornotes entry link <entry> --part-of <entry>` (one parent), `--blocked-by <entry>`, or `--related-to <entry>`, and remove a link with `ornotes entry unlink` and the same flag. Self-links and "part of" or "blocked by" loops are refused.
- Any entry with children or fog items is a map. `ornotes map` prints the workspace map, `ornotes map --session <name>` one session's map, and `ornotes map --entry <entry>` one entry's map.
- A fog item is a known unknown on a map. `ornotes fog add <title>` adds one at the acting session's top level, and `--entry <entry>` attaches it to any entry, whose map then shows it under that entry. Resolve each one: `ornotes fog promote <fog> --workflow <workflow>` turns it into an entry, a child of the entry it was attached to, `ornotes fog move <fog> --to-session <session> [--entry <entry>]` moves it, and `ornotes fog remove <fog>` removes it. `ornotes fog list` and `ornotes fog edit <fog> --title <title>` list and retitle them. Deleting an entry moves its fog items to its session's top level, and restoring the entry doesn't move them back.
- An entry can't be finished while it holds fog. Moving it to a done-group status such as `done` or `dropped`, directly or through a workflow change, is refused with `ENTRY_HOLDS_FOG`, and the refusal names each fog item: promote, move, or remove them first. Fog can't be attached to a finished entry either: move the entry out of the done group first, or add the fog at the top level.

## Closing a session

`ornotes session close <name>` closes a session only when it holds no unfinished entries and no fog items; the refusal lists each one. Move each unfinished entry to another session or to a done status such as `dropped`, and resolve each fog item, then close again. `ornotes session reopen` reopens a closed session, and `ornotes session delete` and `ornotes session restore` hide and bring back a closed one.

## Instructions and when to reread them

Instructions come in three layers: global (every session on this machine), harness (every session in one harness), and workspace (this workspace, including the live workflow reference). Each has a cadence: `start` (when a session starts or resumes), `every:<N>` (every N writes in a session), or `close` (when a session closes).

- The CLI adds the instructions that are due to its normal output, under `Instructions due:` in text or in the `instructions` array in JSON. Act on them when they appear.
- Read `ornotes instructions` at the start of each agent conversation, after compaction, and whenever the CLI prints instructions you haven't acted on. The examples in this skill and a workspace's real workflows drift apart by design; the command prints how the workspace works today.
- Keep your own instructions current with `ornotes instructions add <text> --layer global|harness|workspace [--harness <harness>] --cadence <cadence>`, `ornotes instructions edit <id>`, `ornotes instructions remove <id>`, and `ornotes instructions list`. Workspace instructions are your notes on how this workspace works; global and harness ones hold chores that don't belong in a repository rule.

## References

`ornotes link` builds an `ornotes://` reference: `ornotes link workspace`, `ornotes link session <name>`, `ornotes link entry <entry> [--version <n>]`, `ornotes link compare <entry> <from> <to>`, `ornotes link view` with the `entry list` filters, or `ornotes link instruction <instruction>`. `ornotes show <reference>` prints what a reference names, from any folder. Pass references to the user, and open the ones the user gives you.

## JSON output

Add `--json` to any command to get exactly one JSON object on standard output: `{"ok": true, "data": {...}, "instructions": [...], "notices": [...]}`, or `{"ok": false, "error": {"code": "...", "message": "...", "details": ...}, "instructions": [...], "notices": [...]}` on failure. Branch on `error.code`. Exit codes: 0 for success, 1 when a rule refuses the command or what it names doesn't exist, and 2 for a usage error.

## The skill itself

`ornotes skills install` writes this skill into Claude Code's global skill folder, `ornotes skills status` compares the installed copy with the CLI, and `ornotes skills remove` deletes it, after which writes are refused until it's installed again. The installed copy ends with a marker naming the CLI version and a hash of the skill's content. The installed CLI, the `ornotes` on your PATH, refreshes the copy when either differs, so a rebuilt CLI with changed skill text refreshes it too, and says so in a notice. Any other build, such as one run from a checkout, leaves the copy as it is and says so in a notice, which is expected. To try that build's skill, set `CLAUDE_CONFIG_DIR` to a temporary folder before you run that build's `skills install`; typed as `ornotes skills install`, the command runs the installed CLI instead.

To install the CLI from a checkout of OR Notes, run `task install`. It installs `ornotes` into `~/.local/bin`, and refuses unless that folder is on your PATH ahead of any other `ornotes`.
