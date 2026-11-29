---
name: ornotes
description: Track every commitment an orchestrator makes (work, questions owed to the user, checks, tests, research, prototypes) in OR Notes with the `ornotes` CLI, so nothing slips. Use at the start of every agent conversation where you coordinate work, after compaction, and whenever you commit to something.
---

# OR Notes

OR Notes keeps track of everything you, the orchestrator, have committed to, so nothing slips. You write to it only through the `ornotes` CLI; people read it in the OR Notes app. It runs on this machine and keeps one database for all workspaces.

OR Notes tracks commitments, not documentation. Only the orchestrator writes to it: record what your subagents did yourself.

## Strict by design

The CLI is built for agents, so it refuses, requires, or records instead of guessing, warning, or forgiving. Every write names its session, required flags have no defaults, a write that would change nothing is refused, and every decision that loses information takes a reason. A refusal changes nothing (no version, event, or write count) and its message says what to do next from where you stand: read it, do that, then run the command again. With `--json`, branch on `error.code` and read `error.details`, which lists every entry, session, instruction, or fog item involved. [Error codes](#error-codes) lists what to do for each code this strictness added. Every flag of a command: `ornotes <command> --help`.

## Start of every agent conversation

1. Settle the skill when the CLI asks. A write refused with `SKILL_MISSING` needs `ornotes skills install`; a write refused with `SKILL_ACK_REQUIRED`, or a `notice:` saying the CLI refreshed the skill, means the text changed: reread this skill, then run `ornotes skills ack`. A notice saying the CLI restored a copy that is already acknowledged needs nothing.
2. In a repository with no workspace yet, run `ornotes init` first. `ornotes session list` says so when there is none (`WORKSPACE_NOT_INITIALISED`), and then there's no session to resume.
3. Run `ornotes session list` to see the open sessions, their last activity (an age such as `2h ago`), their unfinished entries and fog, and `stale` beside each session past the workspace's idle-after rule (JSON `stale`). Starting or resuming is refused with `STALE_SESSIONS` until each stale session is closed or kept with `ornotes session keep <name> --reason <text>`. Ask the user which stale sessions to close (a closed session stays readable).
4. Resume your session with `ornotes session resume <name>`, or start one with `ornotes session start <name> --harness <harness>`. The harness is the one you run in: `claude-code`, `codex`, or `t3-code`; any other name is refused with `HARNESS_UNKNOWN`. Resuming prints where you stand: unfinished entries, those waiting on the human, fog, recent log lines, recent versions, recent session events, and pending instructions.
5. Acknowledge each pending instruction: do what it says, then run `ornotes instructions ack <id> --session <name> [--note <text>]`. Starting, resuming, and reopening make the `start` instructions pending, and every session write is refused with `INSTRUCTIONS_PENDING` until each one is acknowledged. `ornotes instructions pending --session <name>` lists them.
6. Read `ornotes instructions --session <name>` and follow them.
7. Pass `--session <name>` on every write. The `ORNOTES_SESSION` environment variable was removed and is never read.
8. As you work, log each decision, approval, and merge with `ornotes log add <text> --session <name>` (see [Session log](#session-log)). OR Notes is your only log: keep no checkpoint file beside it.

After compaction, run `ornotes session resume <name>` again, acknowledge its start instructions, and read its summary before you act.

## Sessions and workspaces

A **session write** is a write that acts in a session: every entry, fog, workflow, and log write, workspace-instruction changes, and `ornotes workspace set`. Each requires `--session <name>` (otherwise `SESSION_REQUIRED`), and its output ends with the line `Session: <name>.` (JSON: the envelope's `session` field). The `session` subcommands name their session as an argument instead. `--session` is refused with `INVALID_INPUT` where it would be ignored: on the `session` subcommands, on `map --entry`, and on any command that neither acts in a session nor filters by one, such as `entry show` or `workflow list`.

- A session writes only its own entries and fog items. Writing to another session's is refused with `NOT_IN_ACTING_SESSION`, naming the owner. To take an entry over, move it to the acting session: `ornotes entry move <entry> --to-session <acting session> --reason <text>`.
- `ornotes session resume <name> --harness <harness>` records a move to another harness (`Harness changed from <old> to <new>.`). A session whose stored harness is outside the set resumes only with `--harness`.
- `ornotes session reopen`, `ornotes session delete`, and `ornotes session restore` take `--reason`. Every lifecycle change (started, resumed, harness changed, closed, reopened, deleted, restored, kept) is a session event; `ornotes changes --since <point>` lists them under `Session events`.
- A session name stays taken while a deleted session holds it, ignoring case: `ornotes session start` under it is refused with `SESSION_EXISTS`, naming the deleted session. Restore it with `ornotes session restore <name> --reason <text>`, or pick another name. A database from before this rule can hold several deleted sessions whose names match ignoring case: `session start` under the name then lists each in `details.deleted_sessions` (`{session, deleted_at, entry_count}`, oldest first, `session` being its stored spelling) and quotes one `ornotes session restore <stored name> --deleted-at <time> --reason <text>` per session that `--deleted-at` can pick, so run the one you pick. Sessions of one stored name deleted at the same time can't be picked by time: the refusal says so instead of quoting a command, and restoring one of them needs the user. A restore of a name several deleted sessions hold without `--deleted-at` is refused with `INVALID_INPUT`, listing their deletion times. When `--deleted-at` matches more than one, it is refused with `INVALID_INPUT` too, listing them in `details.tied_sessions` with their harness, start time, and entry count: no command picks between them, so tell the user and ask how to go on. A restore refused because a live session holds the name says to close and delete that one, then restore with `--deleted-at`.
- Every worktree of a repository shares its workspace; `ornotes workspace show` shows it and `ornotes workspace list` lists them all. `--workspace <name>` is for work outside any repository (`ornotes init --workspace <name>` creates one); inside a repository, naming another workspace is refused with `WORKSPACE_MISMATCH`.
- The workspace's tracking thresholds are drift after (3 log lines), friction after (3 occurrences), checkpoint every (10 writes), and the checkpoint minimum interval (20m). `ornotes workspace show` prints each and whether it is the default. Only the user changes them: `ornotes workspace set --drift-after <n> | --friction-after <n> | --checkpoint-every <n> | --checkpoint-min-interval <duration> --user-said <the user's words> --session <name>`, or a `--clear-…` form to return one to its default. `--user-said` is required with every threshold flag and is recorded with the change.

## The baseline

`ornotes init` creates the workspace from the baseline. `ornotes init --empty` starts with nothing, and `ornotes init --from <workspace>` copies another workspace's workflows (with their reason marks and staleness rules) and workspace instructions. Every status belongs to a status group: to do (`todo`), in progress (`in_progress`), waiting (`waiting`), or done (`done`). An entry is unfinished while its status is outside the done group.

- `work`: `todo` (to do), `doing` (in progress), `waiting` (waiting), `needs-human` (waiting, needs the human), `done` (done), `dropped` (done, requires a reason). Transitions: `todo` to `doing`, `doing` to `waiting`, `waiting` to `doing`, `doing` to `needs-human`, `needs-human` to `doing`, `doing` to `done`, `done` to `doing` (requires a reason), and any status to `dropped`.
- `question`, for a question you owe the user: `open` (to do), `asked` (waiting, needs the human), `answered` (done), `dropped` (done, requires a reason). Transitions: `open` to `asked`, `asked` to `answered`, `open` to `answered`, `asked` to `open`, and any status to `dropped`.
- `check`, for something to check, test, research, or prototype: `todo` (to do), `doing` (in progress), `done` (done), `dropped` (done, requires a reason). Transitions: `todo` to `doing`, `doing` to `todo`, `doing` to `done`, and any status to `dropped`.

The baseline also adds three workspace instructions: record every commitment first (at session start), list unfinished entries and open fog (every 10 writes), and empty the session before closing it (at close). It sets no staleness rules: each rule is yours to declare.

This is only where a workspace starts. Agents reshape workflows as they learn how the user and the project work, so the live workflows can differ from this list: `ornotes instructions --session <name>` always prints the real ones.

## Entries

- `ornotes entry add <title> --workflow <workflow> --status <status> --session <name>` adds an entry. `--status` is required and must be outside the done group (`STATUS_DONE_NOT_ALLOWED`): an entry finishes only along a transition. Give the body with `--body <text>` or `--body-file <path>` (`-` reads standard input), and links with `--part-of`, `--blocked-by`, and `--related-to`.
- `ornotes entry status <entry> <status> [--reason <text>]` moves an entry along a transition. A move no transition allows is refused with `TRANSITION_NOT_ALLOWED`, listing the allowed statuses; `ornotes entry transitions <entry>` lists them too, marking those that require a reason.
- `ornotes entry edit <entry> [--title <title>] [--body <text> | --body-file <path> | --append <text> | --clear-body]` rewrites the title or the Markdown body. A blank `--body` or `--append` is refused with `INVALID_INPUT`; `--clear-body` empties the body.
- `ornotes entry workflow <entry> <workflow> --status <status>` moves an entry to another workflow, landing outside the done group; moving a finished entry reopens it and requires `--reason`. Within its own workflow, move it with `entry status`; `entry workflow` to the entry's own workflow is refused with `INVALID_INPUT`. `ornotes entry move <entry> --to-session <session> --reason <text>` moves it, with its fog items, to another session.
- `ornotes entry show <entry>` shows one; `ornotes entry list` lists unfinished entries, most recently changed first, with filters `--session`, `--workflow`, `--status`, `--group`, `--needs-human`, `--parent`, `--text`, `--all` (include done), `--deleted`, and `--overdue`. Each filter must name something that exists, or the command is refused. After the entries it lists the open fog of the workspace, or of the `--session` session, under `Open fog:` (the `fog` array in JSON).
- Every change writes a version, which carries its reason. `ornotes entry history <entry>` lists them, `ornotes entry show <entry> --version <n>` reads one, and `ornotes entry diff <entry> <from> [<to>]` compares two. `ornotes changes --since <point>` lists what changed since a time (`2026-11-29T10:00:00Z`), a duration (`30m`, `2h`, `3d`), or a version (`e12@3`), with fog events and session events; a future time or a zero duration is refused.
- To abandon work, move it to `dropped` with a reason. `ornotes entry delete <entry> --reason <text>` hides a finished entry and keeps its history. It is refused for an unfinished entry (`ENTRY_UNFINISHED`: drop it first), an entry with a live child (`ENTRY_HAS_CHILDREN`; when the child belongs to a deleted session, `details.deleted_sessions` names it with its deletion time: restore the session with the command the refusal gives, take the child over with `entry move` before you delete or unlink it, then hide the session again with `session delete`), an entry an unfinished entry is blocked by (`ENTRY_HAS_DEPENDENTS`), and an entry holding open fog (`ENTRY_HOLDS_FOG`). `ornotes entry restore <entry> --reason <text>` brings one back.

Names match exactly, including case: a workflow, status, or session name that differs only in case is refused with the usual not-found code, and `details.did_you_mean` names the stored spelling. The transition keyword `any` (`--from any`) matches only in lowercase, and no status can be named `any` in any case (`INVALID_NAME`). Titles take no surrounding whitespace or control characters, and at most 300 characters.

## Reasons

A reason is non-blank text, kept in history: on the entry's version, the workflow change, the session or fog event, or the removed instruction.

- Always required: `entry move`, `entry delete`, `entry restore`, `entry unlink`, `entry link --part-of <entry> --replace` (replacing a parent, which is otherwise refused with `LINK_EXISTS`), `fog move`, `fog dismiss`, `session reopen`, `session delete`, `session restore`, `session keep`, `instructions remove`, and the workflow changes that move entries (`workflow status merge`, `workflow status remove --move-to`, `workflow delete --move-to`, `workflow move-entries`). A missing always-required flag is a usage error (exit 2). `entry touch` takes `--note`, kept as the version's reason.
- Required by the state: `entry status <entry> <status> --reason <text>` when the target status or the transition used requires one, and `entry workflow --reason <text>` when it reopens a finished entry or the target status requires one; without it, `REASON_REQUIRED`. The baseline marks every `dropped` status and `work`'s `done` to `doing` (reopening done work). Mark your own with `--requires-reason` on `workflow status add|set` and `workflow transition add|set`, and unmark with `--not-requires-reason`. `workflow show`, `entry transitions`, and `ornotes instructions` show the marks.

## Finish checks

Finishing an entry means moving it into a done-group status, `dropped` included, by any path: `entry status`, `entry restore` of an entry in a done status, or a workflow change that moves or regroups it. Every path refuses to finish an entry that:

- holds open fog (`ENTRY_HOLDS_FOG`): promote, move, or dismiss each fog item;
- is blocked by an entry that isn't finished or deleted (`ENTRY_BLOCKED`): finish or drop the blocker, or `entry unlink <entry> --blocked-by <blocker> --reason <text>`;
- has a live child that isn't finished (`ENTRY_HAS_UNFINISHED_CHILDREN`): finish or drop each child first.

So drop or finish a map from the leaves up.

The rule holds both ways: a finished entry never has an unfinished blocker or child. `entry link <finished> --blocked-by <unfinished>` is refused with `ENTRY_BLOCKED`, and an unfinished entry put under a finished one (`entry link --part-of`, `--replace`, `entry add --part-of`, `fog promote`) with `ENTRY_HAS_UNFINISHED_CHILDREN`. Reopening, restoring, or moving to another workflow a child or a blocker of a finished entry is refused the same way, naming the finished entry: reopen from the top down, the finished entry first (`entry status <entry> <status> --reason <text>`), or unlink first. When the finished entry belongs to a deleted session, the refusal names that session and when it was deleted in `details.deleted_sessions` (`{session, deleted_at}`): restore it with the `session restore` command the refusal gives, which adds `--deleted-at <time>` when another deleted session shares the name, take the entry over with `entry move <entry> --to-session <acting session> --reason <text>`, then reopen it first or unlink, then hide the session again with `session delete <session> --reason <text>`, so you don't undo another session's delete.

## Human notes

A human note is Markdown on an entry, beside your body, written for a person who may know little about the project. Your body stays complete on its own and never relies on the note.

**Style rule.** Write in ASD-STE100 Simplified Technical English, in the style of Matt Pocock's Wait What skill: give context first, so a person who hasn't followed the work understands the rest. Use the glossary's terms (entry, session, workflow, status, fog item). Short sentences, active voice, one idea per sentence, no jargon or abbreviations. The note must say what you need from the person and why you need it from them.

**Required shape.** A human note is Markdown with these level-2 headings, in this order, each with text under it. Other headings and Markdown can go between them.

1. `## What this is`: context first. What the entry is, and what the person must know to follow the rest.
2. `## What I need from you`: the concrete ask. The decision, answer, or action you need.
3. `## Why it needs you`: why you can't do it yourself.
4. `## Options`: a numbered list, with what happens after each option.
5. `## My recommendation`: the option you recommend, and why.
6. `## How to answer`: the exact commands, links, or words the person uses to answer.

Give each section its own heading and paragraphs. The CLI reads the note as CommonMark, as a person sees it rendered. Each required heading must be a top-level `## ` line, not one inside a code block, comment, quote, or list, and not text underlined with `---`. None of these is text under a heading: raw HTML, including comments and `<img>` tags, which the desktop app doesn't render; an image without alt text (`![](x.png)`; an image's alt text does count); a thematic break (`---`); a code block with nothing in it; or whitespace and invisible characters alone. Write the text in Markdown. Every command that writes a note refuses one that doesn't follow this shape with `HUMAN_NOTE_INVALID` and writes nothing. The refusal names the missing, out-of-order, repeated, or empty headings and shows the template. Notes written before this rule stay as they are.

For anything longer than a sentence, write the note in a file and pass `--human-note-file <path>` (or `entry human-note set --file <path>`) rather than `--human-note <text>`: a file keeps the headings and blank lines, where shell quoting easily runs them into one line.

A good note:

```markdown
## What this is

Entry e12 is the work to sign the macOS app. A signed app opens without a security warning. An unsigned app shows a warning, and each person must allow the app in System Settings.

## What I need from you

Decide if OR Notes buys an Apple Developer account.

## Why it needs you

Signing needs an Apple Developer account. The account costs 99 USD each year. I can't buy it, because I can't spend money for the project.

## Options

1. Buy the account. Then I sign each release automatically.
2. Don't sign the app. Then each person must allow the app in System Settings the first time they open it.

## My recommendation

Option 1. An unsigned app looks unsafe to people who try OR Notes for the first time.

## How to answer

1. To buy the account, enrol at <https://developer.apple.com/programs/enroll/>. Then tell me in the chat: "I bought the Apple Developer account."
2. To leave the app unsigned, tell me in the chat: "Don't sign the app."
```

A poor note, which the CLI refuses: `Blocked on signing, need Apple dev acct + notarytool creds in CI (see body). lmk.` It has none of the headings, uses jargon, points at the body, and gives no options, no recommendation, and no way to answer.

**When a note is required.** Every path that puts an entry into a status that needs the human is refused with `HUMAN_NOTE_REQUIRED` unless the same command writes the note, even when the entry already has one:

- `entry status`, `entry add`, `entry workflow`, `entry restore`, and `fog promote` take `--human-note <text>` or `--human-note-file <path>` (`-` reads standard input);
- `workflow status set --needs-human` on a status that holds entries, `workflow status merge`, `workflow status remove --move-to`, `workflow delete --move-to`, and `workflow move-entries` into such a status take `--human-notes <path>`: a JSON object mapping each affected entry ID to its note, such as `{"e12": "..."}`. The refusal lists the affected entries; the file must cover exactly those, each with a note in the required shape (write each line break as `\n` in the JSON string). A note that doesn't follow the shape is refused with `HUMAN_NOTE_INVALID`, naming each such entry. An empty object is refused with `INVALID_INPUT`, and so is `--human-notes` on a change that puts no entry into a status that needs the human: drop the flag there.

While an entry is in such a status, `entry edit` that changes the body (`--body`, `--body-file`, `--append`, `--clear-body`) needs `--human-note` or `--human-note-file` too; a title-only edit doesn't.

**Other entries.** Use judgement: lean towards a note on larger or more central entries, such as a map's parent or a decision the user will review, and skip small filler or stepping-stone entries. `ornotes entry human-note set <entry> --file <path>` (or `--text <text>`) writes one at any time.

**When a person asks.** `ornotes link entry <entry> --human-note` builds the reference `ornotes://<workspace>/entry/<entry>/human-note`. When a person gives you one, open it with `ornotes show <reference>`; if it says the person asked for a human note, write it with `ornotes entry human-note set`.

**Reading notes.** No other view prints a note's text; JSON entries carry `has_human_note`, and history names the changed field `human_note`. Read a note with `ornotes entry human-note <entry> [--version <n>]`.

## Session log

Each session keeps a log: a chronological, append-only journal whose lines each have their text, time, and session. Log what isn't one entry's state: decisions, approvals, merges, the user's answers, and handoffs. An entry's own progress belongs in the entry, its status and body.

- `ornotes log add <text> [--entry <entry>]... --session <name>` writes a line in the acting session; repeat `--entry` for each entry the line is about, naming each once. A deleted entry is refused with `ENTRY_DELETED`, so log a deletion before you run `ornotes entry delete`. Lines can't be edited or removed: to correct one, log another.
- `ornotes log` lists the log of the workspace, or of one session with `--session <name>`, newest last, with ages such as `3m ago` (`--json` gives each line's `written_at` time). `--since <point>` lists only lines after a time, duration, or version, as `ornotes changes` takes, and `--limit <n>` only the most recent n lines (50 by default); `omitted` in JSON says how many it left out.
- `ornotes session resume <name>` shows the session's 10 most recent lines.

## Workflows

Reshape workflows with `ornotes workflow`: `list`, `show`, `create`, `rename`, `delete`, `status add|rename|set|merge|remove`, `transition add|set|remove`, and `move-entries --from <workflow>:<status> --to <workflow>:<status>`. Every change is a session write, moves every affected entry all at once or not at all, gives each a new version, and lists them (JSON `affected`). A status merge keeps every reason mark: a transition redirected onto an existing one keeps the stricter mark, and when the merged status requires a reason and the target doesn't, each transition redirected into the target requires one.

- **Every unfinished status needs a path to done.** A change that would leave an unfinished status with no path, along transitions, to a done-group status is refused with `NO_PATH_TO_DONE`, naming it. Build a new workflow in this order: `workflow create`, then its done status (`workflow status add <workflow> done --group done`), then a transition from any status to it (`workflow transition add <workflow> --from any --to done`), then its other statuses and transitions. A status already stranded before a change doesn't block it; `workflow show` and `ornotes instructions` list such statuses as stranded (JSON `stranded`), so add a transition from each toward a done status.
- A regroup (`status set --group`) that would change whether any entry is finished is refused with `REGROUP_CHANGES_DONE`, listing those entries: move them with `entry status` first. Changes that move entries run the [finish checks](#finish-checks) on each entry they finish, take `--reason`, and take `--human-notes` when they move entries into a status that needs the human.
- `workflow status add|set` also take `--needs-human`, `--requires-reason`, and `--check-within <duration>`; `status set` takes `--not-needs-human`, `--not-requires-reason`, `--clear-check-within`, and `--position`.

## Staleness rules

You declare when work goes stale; OR Notes has no built-in threshold, and the CLI enforces the rules you set.

- **Overdue entries.** `ornotes workflow status set <workflow> <status> --check-within <duration> --session <name>` (such as `2d`) gives a status a rule; `--clear-check-within` clears it. A rule on a done-group status is refused. An entry is overdue when it is live, unfinished, and its status's rule has passed since it was last checked: its latest change to its own title, body, status, workflow, human note, or session, or `entry touch`. Workflow-wide changes (renames, regroups, moves of a status's entries) and links don't restart the clock. `ornotes entry list --overdue` lists them. While the acting session holds an overdue entry, every other session write is refused with `ENTRIES_OVERDUE`; resolve each with `entry status`, `entry workflow`, `entry move`, or `ornotes entry touch <entry> --note <text>`, which records where it stands and restarts its clock.
- **Stale sessions.** `ornotes workspace set --idle-after <duration> --session <name>` (such as `7d`) gives the workspace a rule; `--clear-idle-after` clears it. An open session idle past it is stale, and `session start` and `session resume` are refused with `STALE_SESSIONS` until each stale session is closed or kept with `ornotes session keep <name> --reason <text>`, which restarts its idle clock. The session you resume doesn't count.

Setting an idle-after rule makes every open session already idle past it stale at once, which holds every start and resume. Before you set one on a workspace with old sessions, check `ornotes session list`, then close or keep each old session with the user's agreement. A new check-within rule likewise makes old entries in that status overdue at once.

## Workspaces from before 0.2.0

CLI updates never change an existing workspace, so a baseline workspace created before 0.2.0 has no reason marks and no staleness rules. Check `ornotes workflow show <workflow>`, then add the baseline's marks where the statuses exist:

```sh
ornotes workflow status set work dropped --requires-reason --session <name>
ornotes workflow status set question dropped --requires-reason --session <name>
ornotes workflow status set check dropped --requires-reason --session <name>
ornotes workflow transition set work --from done --to doing --requires-reason --session <name>
```

Then declare the staleness rules that fit the work, such as `ornotes workflow status set work doing --check-within 2d --session <name>` and `ornotes workspace set --idle-after 7d --session <name>`, after settling old sessions as [Staleness rules](#staleness-rules) warns.

## Links, maps, and fog

- Link entries with `ornotes entry link <entry> --part-of <entry>` (one parent), `--blocked-by <entry>`, or `--related-to <entry>`, and remove a link with `ornotes entry unlink <entry> --reason <text>` and the same flag. `entry unlink` also works on a deleted entry of the acting session, so a link that blocks restoring it can be removed first; `entry link` refuses a deleted entry with `ENTRY_DELETED`. Self-links and "part of" or "blocked by" loops are refused.
- Any entry with children or fog items is a map. `ornotes map` prints the workspace map, `ornotes map --session <name>` one session's map, and `ornotes map --entry <entry>` one entry's map.
- A fog item is a known unknown on a map. `ornotes fog add <title> --session <name>` adds one at the acting session's top level, and `--entry <entry>` attaches it to one of the session's unfinished entries. It ends in one of two ways: `ornotes fog promote <fog> --workflow <workflow> --status <status>` turns it into an entry, a child of the entry it was attached to, or `ornotes fog dismiss <fog> --reason <text>` dismisses it. A dismissed fog item stays, marked as dismissed with its reason, in `fog list`, `map`, `entry show`, and `session resume`; in `map`, one whose entry is deleted or has moved to another session shows with its session's top-level fog, naming that entry (`entry` in JSON). Only open fog holds back finishing an entry or closing a session. `ornotes fog move <fog> --to-session <session> [--entry <entry>] --reason <text>` moves one, `ornotes fog edit <fog> --title <title>` retitles it, `ornotes fog list` lists them, and `ornotes fog history <fog>` lists its events.

## Closing a session

`ornotes session close <name>` is refused, in this order: with `INSTRUCTIONS_PENDING` while any instruction is pending; with `SESSION_NOT_EMPTY` while the session holds unfinished entries or open fog, listing each (move each entry to another session or finish it, and promote, move, or dismiss each fog item); and with `INSTRUCTIONS_PENDING` while a `close` instruction isn't acknowledged. Each attempt prints the close instructions, but only that last refusal makes them pending in the session, and only a pending instruction can be acknowledged: `instructions ack` on a close instruction before then is refused with `INSTRUCTION_NOT_PENDING`, saying to run `ornotes session close <name>` first. So settle the earlier refusals, close again, and once the close is refused over the close instructions, do what each says, acknowledge it with `ornotes instructions ack <id> --session <name>`, then close again. Until you acknowledge each, the session's next close is refused and the instructions can't be edited or removed, but its other writes still work, so you can do what they ask first. `ornotes session reopen <name> --reason <text>` reopens a closed session (its start instructions become pending), and `ornotes session delete` and `ornotes session restore` hide and bring back a closed one.

## Instructions

Instructions come in three layers: global (every session on this machine), harness (every session in one harness), and workspace (this workspace, including the live workflow reference). Each has a cadence: `start` (when a session starts, resumes, or reopens), `every:<N>` (every N session writes), or `close` (when a session closes).

- An instruction that comes due prints under `Instructions due:` (the `instructions` array in JSON) and becomes pending: the write that brought it due succeeded, and the session's next write is refused with `INSTRUCTIONS_PENDING` until you do what it says and run `ornotes instructions ack <id> --session <name> [--note <text>]`. Acknowledging isn't counted as a write, and reads always work.
- `ornotes instructions --session <name>` (or `--harness <harness>`) prints every instruction that applies; with neither, it is refused with `SESSION_REQUIRED`. Read it at the start of each agent conversation and after compaction: the examples here and a workspace's real workflows drift apart by design.
- Keep your own instructions current with `ornotes instructions add <text> --layer global|harness|workspace [--harness <harness>] --cadence <cadence>`, `ornotes instructions edit <id>`, `ornotes instructions remove <id> --reason <text>` (kept in history, never due again), and `ornotes instructions list [--removed]`. Workspace-layer changes are session writes; a global or harness change is one too when you pass `--session`, which records your session as its actor. An instruction pending in any open session can't be edited or removed (`INSTRUCTIONS_PENDING`, naming the sessions): acknowledge it in each first. Workspace instructions are your notes on how this workspace works; global and harness ones hold chores that don't belong in a repository rule.

## References

`ornotes link` builds an `ornotes://` reference: `ornotes link workspace`, `ornotes link session <name>`, `ornotes link entry <entry> [--version <n> | --human-note]`, `ornotes link compare <entry> <from> <to>`, or `ornotes link view` with the `entry list` filters. `ornotes show <reference>` prints what a reference names, from any folder. Pass references to the user, and open the ones the user gives you.

## JSON output and notices

Add `--json` to any command to get exactly one JSON object on standard output: `{"ok": true, "data": {...}, "instructions": [...], "notices": [...], "session": "<name>"}`, or `{"ok": false, "error": {"code": "...", "message": "...", "details": ...}, "instructions": [...], "notices": [...], "session": ...}` on failure. `session` names the acting session, or is `null`. Exit codes: 0 for success, 1 when a rule refuses the command or what it names doesn't exist, and 2 for a usage error, such as a missing required flag.

A notice, such as the one after the CLI refreshes the skill, prints on standard output as a `notice: <text>` line before the command's output (the `notices` array in JSON). Act on it.

## Error codes

What to do for each code the strict CLI added:

| Code | What to do |
| --- | --- |
| `NOT_INSTALLED_CLI` | Run the installed `ornotes`, the first on PATH. To try another build, set both `ORNOTES_DATA_DIR` and `CLAUDE_CONFIG_DIR` to temporary folders. |
| `SKILL_MISSING` | Run `ornotes skills install`, read the skill, then `ornotes skills ack`. |
| `SKILL_REFRESH_FAILED` | Fix the cause the message names, then retry. |
| `SKILL_NEWER_THAN_CLI` | The skill copy is from a newer CLI, and OR Notes never downgrades it: tell the user to install the newer CLI. |
| `SKILL_PROJECT_COPY_OUTDATED` | Replace or remove the per-project copy in `details.paths`, then retry. |
| `SKILL_ACK_REQUIRED` | Reread this skill, then run `ornotes skills ack`. |
| `HARNESS_UNKNOWN` | Use `claude-code`, `codex`, or `t3-code`. |
| `NOT_IN_ACTING_SESSION` | Write from the owning session the message names, or take the entry over with `entry move <entry> --to-session <acting session> --reason <text>`. |
| `WORKSPACE_MISMATCH` | Drop `--workspace` inside a repository. |
| `GIT_LAYOUT_INVALID` | The `.git` file or symlink points nowhere: tell the user the worktree needs repair. |
| `WORKSPACE_NAME_TAKEN` | Run `ornotes init --name <name>` with a name of your choice. |
| `INSTRUCTIONS_PENDING` | Do what each instruction in `details.instructions` says, then `ornotes instructions ack <id> --session <name>`. |
| `INSTRUCTION_NOT_PENDING` | Nothing to acknowledge: check `ornotes instructions pending --session <name>`. |
| `NEXT_STEP_REQUIRED` | Run the same command again with `--next-step <text> --next-by <owner>` (`agent`, `subagent`, or `human`), or set the entry's next step first with `ornotes entry next <entry> --next-step <text> --next-by <owner> --session <name>`. |
| `ENTRY_DRIFTING` | The log has named the entry `details.threshold` times since its next step changed (`details.lines`), and nothing else is written to it, log lines naming it included, until its next step changes: decide what comes next and run `ornotes entry next <entry> --next-step <text> --next-by <owner> --session <name>`, then the refused command again; or give `--next-step` and `--next-by` on the `entry edit` that brings it up to date, or finish it. |
| `CHECKPOINT_PENDING` | Settle each pending item listed with the command beside it: a write to its entry or fog item, or `ornotes checkpoint settle <item>... --outcome <outcome> --session <name>`. Then run the command again. |
| `CHECKPOINT_ITEM_NOT_PENDING` | Name only items still pending in the open checkpoint; nothing was recorded, so settle the listed items again without the others. |
| `FRICTION_PENDING` | Settle each pending key listed with the `ornotes friction settle <key> --outcome <outcome> --session <name>` command its policy allows, then run the command again. |
| `FRICTION_NOT_PENDING` | The key hasn't reached its threshold, so there is nothing to settle: record the next occurrence with `ornotes friction add` when it happens. |
| `FRICTION_OUTCOME_NOT_ALLOWED` | Settle the key with the outcome its policy allows, which the refusal names, or `dismissed --reason <text>`. Only the user's words change a policy. |
| `FRICTION_KIND_UNKNOWN` | Use one of the listed kinds: `error`, `slow-command`, `ignored-warning`, `shell`, `process-gap`, or `tool-gap`. |
| `ENTRY_BLOCKED` | Finish or drop each blocker named, or unlink it with a reason. |
| `ENTRY_HAS_UNFINISHED_CHILDREN` | Finish or drop each child named first. |
| `STATUS_DONE_NOT_ALLOWED` | Use a status outside the done group, then finish the entry with `entry status`. |
| `ENTRY_UNFINISHED` | Drop the entry with a reason; delete it only once finished, if at all. |
| `ENTRY_HAS_CHILDREN` | Delete or unlink each live child first. |
| `ENTRY_HAS_DEPENDENTS` | Finish the entries blocked by it, or unlink them with a reason. |
| `REASON_REQUIRED` | Run the command again with `--reason <text>`. |
| `HUMAN_NOTE_REQUIRED` | Run it again with `--human-note-file`, `--human-note`, or `--human-notes <path>` covering every entry listed, each note in the [required shape](#human-notes). |
| `HUMAN_NOTE_INVALID` | Nothing was written. Rewrite the note in the [required shape](#human-notes), fixing each heading the message names, then run the command again. |
| `NO_CHANGE` | It already is that way and nothing was written: check the current state and move on. |
| `REGROUP_CHANGES_DONE` | Move the listed entries with `entry status` first, or add a new status instead. |
| `NO_PATH_TO_DONE` | Add a transition toward a done status first (or `--from any --to <done status>`). |
| `ENTRIES_OVERDUE` | Resolve each listed entry: `entry status`, `entry workflow`, `entry move`, or `entry touch --note`. |
| `STALE_SESSIONS` | Close each listed session, or keep it with `ornotes session keep <name> --reason <text>`. |

## The skill itself

`ornotes skills install` writes this skill into Claude Code's global skill folder, and `ornotes skills status` compares the installed copy with the CLI and says whether it is acknowledged (JSON `acknowledged`). The installed copy ends with a marker naming the CLI version and a hash of the skill's content. The installed CLI, the `ornotes` on your PATH, refreshes the copy when either differs, then holds every write with `SKILL_ACK_REQUIRED` until you reread it and run `ornotes skills ack`. Reads, `skills install`, and `skills status` always pass the skill gate; `skills ack` needs a current copy. A build that isn't the installed CLI refuses every command unless both `ORNOTES_DATA_DIR` and `CLAUDE_CONFIG_DIR` are set.

To install the CLI from a checkout of OR Notes, run `task install`. It installs `ornotes` into `~/.local/bin`, and refuses unless that folder is on your PATH ahead of any other `ornotes`.
