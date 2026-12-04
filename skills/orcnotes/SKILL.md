---
name: orcnotes
description: Track every commitment an orchestrator makes (work, questions owed to the user, checks, tests, research, prototypes) in Orc Notes with the `orcnotes` CLI, so nothing slips. Use at the start of every agent conversation where you coordinate work, after compaction, whenever you commit to something, and when the user asks you to check that nothing slipped.
---

# Orc Notes

Orc Notes keeps track of everything you, the orchestrator, have committed to, so nothing slips. You write to it only through the `orcnotes` CLI; people read it in the Orc Notes app. It runs on this machine and keeps one database for all workspaces.

Orc Notes tracks commitments, not documentation. Only the orchestrator writes to it: record what your subagents did yourself.

Orc Notes doesn't rely on you remembering. It recognises what may have slipped and holds your writes until you deal with it: every unfinished entry carries a next step, an entry the log keeps naming without its next step changing is refused writes, promises in the log become follow-up entries, a checkpoint asks about each thing that changed, and repeated friction comes back to you to bring to the user.

## Strict by design

The CLI is built for agents, so it refuses, requires, or records instead of guessing, warning, or forgiving. Every write names its session, required flags have no defaults, a write that would change nothing is refused, and every decision that loses information takes a reason. A refusal changes nothing (no version, event, or write count) and its message says what to do next from where you stand: read it, do that, then run the command again. With `--json`, branch on `error.code` and read `error.details`, which lists every entry, session, instruction, item, or key involved. [The order of refusals](#the-order-of-refusals) says which refusal comes first when several apply, and [Error codes](#error-codes) what to do for each. Every flag of a command: `orcnotes <command> --help`.

## Start of every agent conversation

1. Settle the skill when the CLI asks. A write refused with `SKILL_MISSING` needs `orcnotes skills install`; a write refused with `SKILL_ACK_REQUIRED`, or a `notice:` saying the CLI refreshed the skill, means the text changed: reread this skill, then run `orcnotes skills ack`. A notice saying the CLI restored a copy that is already acknowledged needs nothing.
2. In a repository with no workspace yet, run `orcnotes init` first. `orcnotes session list` says so when there is none (`WORKSPACE_NOT_INITIALISED`), and then there's no session to resume. When it says the user deleted the workspace (`WORKSPACE_DELETED`), don't run `orcnotes init` on your own: ask the user whether to start a new one.
3. Run `orcnotes session list` to see the open sessions, their last activity (an age such as `2h ago`), their unfinished entries and fog, and `stale` beside each session past the workspace's idle-after rule (JSON `stale`). Starting or resuming is refused with `STALE_SESSIONS` until each stale session is closed or kept with `orcnotes session keep <name> --reason <text>`. Ask the user which stale sessions to close (a closed session stays readable).
4. Resume your session with `orcnotes session resume <name>`, or start one with `orcnotes session start <name> --harness <harness>`. The harness is the one you run in: `claude-code`, `codex`, or `t3-code`; any other name is refused with `HARNESS_UNKNOWN`. Resume starts each agent conversation and follows each compaction: it records the resume and makes the `start` instructions pending again. It prints where you stand: unfinished entries with their next steps, those waiting on the human, fog, recent log lines with their follow-ups, recent versions, recent session events, pending instructions, the open checkpoint, and pending friction.
5. Acknowledge each pending instruction: do what it says, then run `orcnotes instructions ack <id>... --session <name> [--note <text>]`, naming one or more. Or carry it out and acknowledge it in one command by adding `--for <id>` to the session write that does what it says ([Instructions](#instructions)). Every session write is refused with `INSTRUCTIONS_PENDING` until each is acknowledged; `orcnotes instructions pending --session <name>` lists them.
6. Read `orcnotes instructions --session <name>` and follow them.
7. Settle what holds your writes: each pending friction key ([Friction](#friction)), then each pending item of the open checkpoint ([Checkpoints](#checkpoints)). Your first session write in a session opens its first checkpoint: the write succeeds and lists the items under `Checkpoint c<N> due:`; settle each before other work.
8. Pass `--session <name>` on every write. The `ORCNOTES_SESSION` environment variable was removed and is never read.
9. As you work, keep each entry's next step current ([Next steps](#next-steps)) and log each decision, approval, and merge with `orcnotes log add <text> --session <name>`; a line that defers, promises, or hands off something creates its follow-up with `--follow-up` ([Session log](#session-log)). Orc Notes is your only log: keep no notes file beside it.
10. After any compaction or lost context, or whenever you're unsure what you still hold, run `orcnotes session check --session <name> --reload` before your next write, or `orcnotes session resume <name>` if you don't recognise where the session stands, without waiting to be told. When a write is refused with `CONTEXT_CHECK`, run `orcnotes session check --session <name>` and answer it honestly ([After compaction](#after-compaction)).

To re-read where you stand mid-conversation, run `orcnotes session show <name>`: a read that prints what resume prints, records nothing, and makes no instruction pending. It reads a closed session too.

## Sessions and workspaces

A **session write** is a write that acts in a session: every entry, fog, workflow, log, `friction add`, and `retro record` write, workspace-instruction changes, workspace friction policy changes, and `orcnotes workspace set`. Each requires `--session <name>` (otherwise `SESSION_REQUIRED`), and its output ends with the line `Session: <name>.` (JSON: the envelope's `session` field), followed, on a machine connected to a sync service, by the `Sync: …` line, which always comes last. `orcnotes checkpoint run`, `orcnotes checkpoint settle`, `orcnotes friction settle`, and `orcnotes instructions ack` name their session with `--session` too, but aren't counted as writes. The `session` subcommands name their session as an argument instead. `--session` is refused with `INVALID_INPUT` where it would be ignored: on the `session` subcommands, on `map --entry`, and on any command that neither acts in a session nor filters by one, such as `entry show` or `workflow list`.

- A session writes only its own entries and fog items. Writing to another session's is refused with `NOT_IN_ACTING_SESSION`, naming the owner. To take an entry over, move it to the acting session: `orcnotes entry move <entry> --to-session <acting session> --reason <text>`.
- `orcnotes session resume <name> --harness <harness>` records a move to another harness (`Harness changed from <old> to <new>.`). A session whose stored harness is outside the set resumes only with `--harness`.
- `orcnotes session reopen`, `orcnotes session delete`, and `orcnotes session restore` take `--reason`. Every lifecycle change (started, resumed, harness changed, closed, reopened, deleted, restored, kept) is a session event; `orcnotes changes --since <point>` lists them under `Session events`.
- A session name stays taken while a deleted session holds it, ignoring case: `orcnotes session start` under it is refused with `SESSION_EXISTS`, naming the deleted session. Restore it with `orcnotes session restore <name> --reason <text>`, or pick another name. A database from before this rule can hold several deleted sessions whose names match ignoring case: `session start` under the name then lists each in `details.deleted_sessions` (`{session, deleted_at, entry_count}`, oldest first, `session` being its stored spelling) and quotes one `orcnotes session restore <stored name> --deleted-at <time> --reason <text>` per session that `--deleted-at` can pick, so run the one you pick. Sessions of one stored name deleted at the same time can't be picked by time: the refusal says so instead of quoting a command, and restoring one of them needs the user. A restore of a name several deleted sessions hold without `--deleted-at` is refused with `INVALID_INPUT`, listing their deletion times. When `--deleted-at` matches more than one, it is refused with `INVALID_INPUT` too, listing them in `details.tied_sessions` with their harness, start time, and entry count: no command picks between them, so tell the user and ask how to go on. A restore refused because a live session holds the name says to close and delete that one, then restore with `--deleted-at`.
- Only the user deletes a workspace: with `orcnotes workspace delete <name>` in their own terminal, typing its name, or in the Orc Notes app under Settings › Workspaces. Never try to delete one yourself, and never look for another way to: the CLI refuses an agent with `HUMAN_ONLY`. When a workspace should go, such as one left over from a test, ask the user. You still create workspaces with `orcnotes init`.
- Every worktree of a repository shares its workspace; `orcnotes workspace show` shows it and `orcnotes workspace list` lists them all. `--workspace <name>` is for work outside any repository (`orcnotes init --workspace <name>` creates one); inside a repository, naming another workspace is refused with `WORKSPACE_MISMATCH`.
- The workspace's tracking thresholds are drift after (3 log lines), friction after (3 occurrences), checkpoint every (10 writes), and the checkpoint minimum interval (20m). `orcnotes workspace show` prints each and whether it is the default. Only the user changes them: `orcnotes workspace set --drift-after <n> | --friction-after <n> | --checkpoint-every <n> | --checkpoint-min-interval <duration> --user-said <the user's words> --session <name>`, or a `--clear-…` form to return one to its default. `--user-said` is required with every threshold flag and records the user's words, quoted, with the change: never change a threshold the user didn't ask you to change. A flag that would change nothing, a threshold set to the value it already has (the default included), cleared while at its default, or an `--idle-after` the workspace already has, is refused with `NO_CHANGE`, naming that flag in `details.flags`, and the whole call writes nothing, even when its other flags would change something: run it again without the flags named. Clearing a value the user set records a change even when that value equals the default.

## The baseline

`orcnotes init` creates the workspace from the baseline. `orcnotes init --empty` starts with nothing, and `orcnotes init --from <workspace>` copies another workspace's workflows (with their reason marks and staleness rules) and workspace instructions. Every status belongs to a status group: to do (`todo`), in progress (`in_progress`), waiting (`waiting`), or done (`done`). An entry is unfinished while its status is outside the done group.

- `work`: `todo` (to do), `doing` (in progress), `waiting` (waiting), `needs-human` (waiting, needs the human), `done` (done), `dropped` (done, requires a reason). Transitions: `todo` to `doing`, `doing` to `waiting`, `waiting` to `doing`, `doing` to `needs-human`, `needs-human` to `doing`, `doing` to `done`, `done` to `doing` (requires a reason), `done` and `dropped` to `todo` (reopening, which `entry reopen` follows), and any status to `dropped`.
- `question`, for a question you owe the user: `open` (to do), `asked` (waiting, needs the human), `answered` (done), `dropped` (done, requires a reason). Transitions: `open` to `asked`, `asked` to `answered`, `open` to `answered`, `asked` to `open`, `answered` and `dropped` to `open` (reopening), and any status to `dropped`.
- `check`, for something to check, test, research, or prototype: `todo` (to do), `doing` (in progress), `done` (done), `dropped` (done, requires a reason). Transitions: `todo` to `doing`, `doing` to `todo`, `doing` to `done`, `done` and `dropped` to `todo` (reopening), and any status to `dropped`.

A workspace from before these reopen transitions gains them when its workflow still matches the baseline it was created from; one you changed is left as it is, and `entry reopen` says which transition to add.

The baseline also adds two workspace instructions: record every commitment first (at session start), and empty the session before closing it (at close). Instruction IDs are numbered across the whole database, so these have other IDs in each workspace: take every ID from `orcnotes instructions pending --session <name>`, never from memory or another workspace. The routine check for anything that slipped is the [checkpoint](#checkpoints), which Orc Notes runs itself. The baseline sets no staleness rules: each rule is yours to declare.

This is only where a workspace starts. Agents reshape workflows as they learn how the user and the project work, so the live workflows can differ from this list: `orcnotes instructions --session <name>` always prints the real ones.

## Entries

- `orcnotes entry add <title> --workflow <workflow> --status <status> --next-step <text> --next-by <owner> --session <name>` adds an entry. `--status` is required and must be outside the done group (`STATUS_DONE_NOT_ALLOWED`): an entry finishes only along a transition. Give the body with `--body <text>` or `--body-file <path>` (`-` reads standard input), and links with `--part-of`, `--blocked-by`, and `--related-to`.
- `orcnotes entry status <entry> <status> [--reason <text>]` moves an entry along a transition; into an unfinished status it needs `--next-step` and `--next-by` too. A move no transition allows is refused with `TRANSITION_NOT_ALLOWED`, listing the allowed statuses; `orcnotes entry transitions <entry>` lists them too, marking those that require a reason.
- `orcnotes entry edit <entry> [--title <title>] [--body <text> | --body-file <path> | --append <text> | --clear-body] [--next-step <text> --next-by <owner>]` rewrites the title, the Markdown body, or the next step. A blank `--body` or `--append` is refused with `INVALID_INPUT`; `--clear-body` empties the body.
- `orcnotes entry workflow <entry> <workflow> --status <status>` moves an entry to another workflow, landing outside the done group, so it needs `--next-step` and `--next-by`; moving a finished entry reopens it and requires `--reason`. Within its own workflow, move it with `entry status`; `entry workflow` to the entry's own workflow is refused with `INVALID_INPUT`. `orcnotes entry move <entry> --to-session <session> --reason <text>` moves it, with its fog items, next step, and drift count, to another session.
- `orcnotes entry show <entry>` shows one, with its next step's age; `orcnotes entry list` lists unfinished entries, most recently changed first, each with `next (<owner>): <text>` under it (`next: none` for one without) and `drifting (<n> log lines since the next step changed)` beside a drifting one. Its filters are `--session`, `--workflow`, `--status`, `--group`, `--needs-human`, `--parent`, `--text`, `--all` (include done), `--deleted`, and `--overdue`. Each filter must name something that exists, or the command is refused. After the entries it lists the open fog of the workspace, or of the `--session` session, under `Open fog:` (the `fog` array in JSON).
- Every change writes a version, which carries its reason. `orcnotes entry history <entry>` lists them, `orcnotes entry show <entry> --version <n>` reads one, and `orcnotes entry diff <entry> <from> [<to>]` compares two. `orcnotes changes --since <point>` lists what changed since a time (`2026-11-29T10:00:00Z`), a duration (`30m`, `2h`, `3d`), or a version (`e12@3`), with fog events, session events, friction (`Friction`), checkpoints (`Checkpoints`), and recorded retros (`Retros`); a future time or a zero duration is refused.
- `orcnotes entry reopen <entry> --reason <text> --next-step <text> --next-by <owner> --session <name>` reopens a finished entry, `dropped` included: it moves along its workflow's transitions to the first unfinished status it can reach, keeps the reason in history, and shows as `reopened` in `entry history` and the retro. Reopen a check that turned out to have failed instead of adding a new entry. An unfinished entry is refused with `NO_CHANGE`; a workflow with no transition out of the finished status is refused with `REOPEN_NOT_ALLOWED`, which gives the `workflow transition add` command that adds one. A status that needs the human takes `--human-note-file <path>` or `--human-note <text>` too.
- To abandon work, move it to `dropped` with a reason. `orcnotes entry delete <entry> --reason <text>` hides a finished entry and keeps its history. It is refused for an unfinished entry (`ENTRY_UNFINISHED`: drop it first), an entry with a live child (`ENTRY_HAS_CHILDREN`; when the child belongs to a deleted session, `details.deleted_sessions` names it with its deletion time: restore the session with the command the refusal gives, take the child over with `entry move` before you delete or unlink it, then hide the session again with `session delete`), an entry an unfinished entry is blocked by (`ENTRY_HAS_DEPENDENTS`), and an entry holding open fog (`ENTRY_HOLDS_FOG`). `orcnotes entry restore <entry> --reason <text>` brings one back; into an unfinished status it needs `--next-step` and `--next-by`.

Names match exactly, including case: a workflow, status, or session name that differs only in case is refused with the usual not-found code, and `details.did_you_mean` names the stored spelling. The transition keyword `any` (`--from any`) matches only in lowercase, and no status can be named `any` in any case (`INVALID_NAME`). Titles take no surrounding whitespace or control characters, and at most 300 characters.

## Next steps

Every unfinished entry carries one **next step**: the concrete action that moves it on, and who takes it. A next step is one line of 1 to 200 characters with no line break, given with `--next-step <text>`; its owner, given with `--next-by <owner>`, is `agent` (you), `subagent` (one you dispatch), or `human` (the user). Give both flags together, or neither.

- **Required.** `entry add`, `fog promote`, and every `entry status`, `entry workflow`, and `entry restore` into an unfinished status take both (`entry add` and `fog promote` exit 2 without them; the others are refused with `NEXT_STEP_REQUIRED`, giving the same command with both flags). Into a done-group status they take neither: finishing clears the next step, and `--next-step` there is refused with `INVALID_INPUT`. Workflow-level changes that move entries keep each entry's next step as it is.
- **Change it** with `orcnotes entry next <entry> --next-step <text> --next-by <owner> --session <name>`, or the same pair on `entry edit`, whenever the plan for the entry changes: you finished the step, you handed it to a subagent or the user, you are waiting on something else, or you learned the step was wrong. Restating the current pair is refused with `NO_CHANGE`; a finished entry is refused with `INVALID_INPUT` (reopen it with `entry reopen`). A change of the next step restarts the entry's staleness clock, so it also resolves an overdue entry.
- **The human's step needs a status that needs the human.** `--next-by human` is accepted only where the entry lands in a status that needs the human (`needs-human`, `asked`), which carries a human note for them; anywhere else it is refused with `HUMAN_STEP_NEEDS_HUMAN_STATUS`, naming those statuses (`details.statuses`). Move the entry there with `entry status <entry> <status> --human-note-file <path> --next-step <text> --next-by human`, or give the step to `agent` or `subagent`. Moving an entry with a human step out of such a status needs a new owner too. An entry from before this rule that breaks it comes back at a checkpoint as `human_step_misplaced`.
- **Park an entry** you are waiting on with `--revisit <when>` on `entry next`, `entry touch`, or `entry status` into an unfinished status: a duration (`3d`, `12h`), an RFC 3339 time, or a date (`2026-12-05`, midnight UTC), which must be in the future (`INVALID_INPUT`). Until then it isn't overdue and raises no `next_step_stale` item; from then its staleness rule counts from the revisit time, and the next checkpoint raises `revisit_due`. `entry next`, `entry touch`, `entry status`, `entry workflow`, or `entry reopen` without `--revisit` clears it, and so does finishing; other writes, `entry edit` included, keep it. So a touch without `--revisit` unparks the entry: give `--revisit` again to keep it parked. `entry show` and `entry list` print `revisit <time>`. Finishing with `--revisit` is refused with `INVALID_INPUT`.
- **An entry with no next step**, from before 0.3.0 or reopened by a workflow-level change, refuses every write whose subject it is with `NEXT_STEP_REQUIRED` until a write gives it one (`entry next`, or the pair on `entry status`, `entry workflow`, `entry restore`, or `entry edit`) or finishes it. The other writes whose subject it is, such as `entry touch`, `entry link`, `entry move`, `fog add --entry`, `fog move --entry`, and `log add --entry`, take no pair: run `orcnotes entry next` first.

## Drift

An entry is **drifting** once the log has named it (`log add --entry`) drift-after times (3 by default) since its next step last changed: you keep talking about it, but its plan hasn't moved. While it drifts, every write whose subject it is is refused with `ENTRY_DRIFTING`, listing the lines that counted in `details.lines`; a refusal naming several drifting entries lists each under `details.entries` instead, with its own `id`, `lines`, and `threshold`. A write's subjects are the entry it names, a `log add --entry` naming it included, and the entry `fog add --entry` or `fog move --entry` attaches fog to; the other entry of `entry link` or `entry unlink` isn't one.

Clear it by deciding what comes next, a new next step: `orcnotes entry next <entry> --next-step <text> --next-by <owner> --session <name>`, or a new pair on the `entry edit`, `entry status`, or `entry workflow` that brings the entry up to date (while a checkpoint is open, only `entry next` gets through for an entry no pending item is about), then run the refused command again. Only a new next step or owner clears drift: repeating the current pair on any of them changes nothing about the drift, and on a drifting entry it is refused with `ENTRY_DRIFTING` like any other write. Finishing a drifting entry also works. A follow-up isn't counted against itself by the line that created it.

## Reasons

A reason is non-blank text, kept in history: on the entry's version, the workflow change, the session or fog event, or the removed instruction.

- Always required: `entry move`, `entry delete`, `entry restore`, `entry unlink`, `entry link --part-of <entry> --replace` (replacing a parent, which is otherwise refused with `LINK_EXISTS`), `fog move`, `fog dismiss`, `session reopen`, `session delete`, `session restore`, `session keep`, `instructions remove`, and the workflow changes that move entries (`workflow status merge`, `workflow status remove --move-to`, `workflow delete --move-to`, `workflow move-entries`). A missing always-required flag is a usage error (exit 2). `entry touch` takes `--note`, kept as the version's reason.
- Required by the state: `entry status <entry> <status> --reason <text>` when the target status or the transition used requires one, and `entry workflow --reason <text>` when it reopens a finished entry or the target status requires one; without it, `REASON_REQUIRED`. The baseline marks every `dropped` status and `work`'s `done` to `doing` (reopening done work). Mark your own with `--requires-reason` on `workflow status add|set` and `workflow transition add|set`, and unmark with `--not-requires-reason`. `workflow show`, `entry transitions`, and `orcnotes instructions` show the marks.

## Finish checks

Finishing an entry means moving it into a done-group status, `dropped` included, by any path: `entry status`, `entry restore` of an entry in a done status, or a workflow change that moves or regroups it. Every path refuses to finish an entry that:

- holds open fog (`ENTRY_HOLDS_FOG`): promote, move, or dismiss each fog item;
- is blocked by an entry that isn't finished or deleted (`ENTRY_BLOCKED`): finish or drop the blocker, or `entry unlink <entry> --blocked-by <blocker> --reason <text>`;
- has a live child that isn't finished (`ENTRY_HAS_UNFINISHED_CHILDREN`): finish or drop each child first.

So drop or finish a map from the leaves up.

The rule holds both ways: a finished entry never has an unfinished blocker or child. `entry link <finished> --blocked-by <unfinished>` is refused with `ENTRY_BLOCKED`, and an unfinished entry put under a finished one (`entry link --part-of`, `--replace`, `entry add --part-of`, `fog promote`) with `ENTRY_HAS_UNFINISHED_CHILDREN`. Reopening, restoring, or moving to another workflow a child or a blocker of a finished entry is refused the same way, naming the finished entry: reopen from the top down, the finished entry first (`entry status <entry> <status> --reason <text> --next-step <text> --next-by <owner>`), or unlink first. When the finished entry belongs to a deleted session, the refusal names that session and when it was deleted in `details.deleted_sessions` (`{session, deleted_at}`): restore it with the `session restore` command the refusal gives, which adds `--deleted-at <time>` when another deleted session shares the name, take the entry over with `entry move <entry> --to-session <acting session> --reason <text>`, then reopen it first or unlink, then hide the session again with `session delete <session> --reason <text>`, so you don't undo another session's delete.

## Checklists

An entry's **checklist** holds what must be done or checked before it finishes, each item ticked with evidence or waived with a reason.

- When a plan or a review gives a list of checks, put the list on the entry as its checklist before you run any of them: `orcnotes entry checklist add <entry> <item>... --session <name>`, or one item per non-blank line of a file with `--from-file <path>` (`-` reads standard input). Items are numbered from 1 in order.
- Tick an item only with what you ran or saw: `orcnotes entry checklist tick <entry> <n> --evidence <text> --session <name>`. Never report a check as passed without ticking it with its evidence.
- Waive items that don't need doing with one reason: `orcnotes entry checklist waive <entry> <n>... --reason <text> --session <name>`.
- Ticking or waiving an item that isn't open is refused with `CHECKLIST_ITEM_NOT_OPEN`, and a number that doesn't exist with `CHECKLIST_ITEM_NOT_FOUND`; either refusal records nothing.
- Finishing an entry with an open item, by any path, is refused with `CHECKLIST_OPEN`, listing them (`details.items`). `entry show` lists the checklist with each item's state and evidence or reason, and `entry list` shows `checklist <ticked+waived>/<total>`. A checkpoint raises `checklist_open` for an unfinished entry with open items, beside its other item.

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

Decide if Orc Notes buys an Apple Developer account.

## Why it needs you

Signing needs an Apple Developer account. The account costs 99 USD each year. I can't buy it, because I can't spend money for the project.

## Options

1. Buy the account. Then I sign each release automatically.
2. Don't sign the app. Then each person must allow the app in System Settings the first time they open it.

## My recommendation

Option 1. An unsigned app looks unsafe to people who try Orc Notes for the first time.

## How to answer

1. To buy the account, enrol at <https://developer.apple.com/programs/enroll/>. Then tell me in the chat: "I bought the Apple Developer account."
2. To leave the app unsigned, tell me in the chat: "Don't sign the app."
```

A poor note, which the CLI refuses: `Blocked on signing, need Apple dev acct + notarytool creds in CI (see body). lmk.` It has none of the headings, uses jargon, points at the body, and gives no options, no recommendation, and no way to answer.

**When a note is required.** Every path that puts an entry into a status that needs the human is refused with `HUMAN_NOTE_REQUIRED` unless the same command writes the note, even when the entry already has one:

- `entry status`, `entry add`, `entry workflow`, `entry restore`, and `fog promote` take `--human-note <text>` or `--human-note-file <path>` (`-` reads standard input);
- `workflow status set --needs-human` on a status that holds entries, `workflow status merge`, `workflow status remove --move-to`, `workflow delete --move-to`, and `workflow move-entries` into such a status take `--human-notes <path>`: a JSON object mapping each affected entry ID to its note, such as `{"e12": "..."}`. The refusal lists the affected entries; the file must cover exactly those, each with a note in the required shape (write each line break as `\n` in the JSON string). A note that doesn't follow the shape is refused with `HUMAN_NOTE_INVALID`, naming each such entry. An empty object is refused with `INVALID_INPUT`, and so is `--human-notes` on a change that puts no entry into a status that needs the human: drop the flag there.

While an entry is in such a status, `entry edit` that changes the body (`--body`, `--body-file`, `--append`, `--clear-body`) needs `--human-note` or `--human-note-file` too; a title-only edit doesn't.

**Other entries.** Use judgement: lean towards a note on larger or more central entries, such as a map's parent or a decision the user will review, and skip small filler or stepping-stone entries. `orcnotes entry human-note set <entry> --file <path>` (or `--text <text>`) writes one at any time.

**When a person asks.** `orcnotes link entry <entry> --human-note` builds the reference `orcnotes://<workspace>/entry/<entry>/human-note`. When a person gives you one, open it with `orcnotes show <reference>`; if it says the person asked for a human note, write it with `orcnotes entry human-note set`.

**Reading notes.** No other view prints a note's text; JSON entries carry `has_human_note`, and history names the changed field `human_note`. Read a note with `orcnotes entry human-note <entry> [--version <n>]`.

## Session log

Each session keeps a log: a chronological, append-only journal whose lines each have their text, time, and session. Log what isn't one entry's state: decisions, approvals, merges, the user's answers, and handoffs. An entry's own progress belongs in the entry, its status, body, and next step.

- `orcnotes log add <text> [--entry <entry>]... --session <name>` writes a line in the acting session; repeat `--entry` for each entry the line is about, naming each once. A deleted entry is refused with `ENTRY_DELETED`, so log a deletion before you run `orcnotes entry delete`. Lines can't be edited or removed: to correct one, log another.
- **Follow-ups.** Every line that defers, promises, or hands off something ("will check CI later", "the user will review it tomorrow", "a subagent picks this up") creates the follow-up in the same command, so the promise becomes an entry instead of a sentence: `orcnotes log add <text> [--entry <entry>]... --follow-up <title> --follow-up-next <text> --follow-up-by <owner> --follow-up-workflow <workflow> --follow-up-status <status> --session <name>`. Repeat `--follow-up`, `--follow-up-next`, and `--follow-up-by` together for each follow-up (the n-th of each go together; differing counts exit 2); `--follow-up-workflow` and an unfinished `--follow-up-status` apply to them all. Each follow-up is an entry in the acting session, with the line's text as its body, related to each entry the line names. Any refusal refuses the whole command, and nothing is written. A follow-up can't take a human note, so `--follow-up-status` naming a status that needs the human (`needs-human`, `asked`) is refused with `INVALID_INPUT`, naming the statuses to use: create it in an unfinished status that doesn't need the human, then move it with `orcnotes entry status <id> <status> --human-note-file <path> --next-step <text> --next-by <owner> --session <name>`. The same holds for `checkpoint settle --outcome follow-up`, which only links the follow-ups to the line's entries, so their drift or missing next step doesn't refuse it. The checkpoint raises every new line without a follow-up, so a promise left in a line comes back to you.
- `orcnotes log` lists the log of the workspace, or of one session with `--session <name>`, newest last, with ages such as `3m ago` (`--json` gives each line's `written_at` time) and each line's follow-ups after it (`→ follow-ups: e14, e15`; JSON `follow_ups`). `--since <point>` lists only lines after a time, duration, or version, as `orcnotes changes` takes, and `--limit <n>` only the most recent n lines (50 by default); `omitted` in JSON says how many it left out.
- `orcnotes session resume <name>` and `orcnotes session show <name>` show the session's 10 most recent lines.

## Checkpoints

A **checkpoint** is Orc Notes asking, item by item, about everything that changed in the session since the last one, so nothing slips without you deciding about it.

- **When one opens.** At the first session write once the session has made checkpoint-every writes (10) since its last checkpoint opened and the minimum interval (20m) has passed since that one was fully settled, and at a session's first session write. The write succeeds, and its output lists the items under `Checkpoint c<N> due:` (the envelope's `checkpoint` in JSON).
- **Check that nothing slipped.** When the user asks you to check that nothing slipped, or you want to yourself, run `orcnotes checkpoint run --session <name>` and settle every item it lists, one by one, then report what each settled as. Never answer from memory or from a list you read: the answer is the settled checkpoint. `checkpoint run` is refused with `CHECKPOINT_PENDING` while a checkpoint is open: settle that one, which is the same check.
- **Holds.** While any item is pending, the session's writes are refused with `CHECKPOINT_PENDING`, listing each item with its first settle command. What still goes through: an `entry` command on a pending item's entry, `entry delete` included, and a `fog` command on a pending item's fog item, so the write that resolves it runs; a write that resolves an overdue entry of the session; `entry next` with a new next step on any entry of the session; `friction add`; and the settle commands. Any other write that carries `--next-step` (`entry edit`, `entry status`, `entry workflow`, `entry restore`, a follow-up) stays held unless its entry is a pending item's subject, and `log add` and `fog add` stay held, even with `--entry` naming a pending item's entry.

Each item has an ID (`c<N>.<M>`), a kind, and a subject. Settle it with the action it asks for, or, where the kind allows, an outcome saying no action was needed:

| Kind | What it means | Settled by |
| --- | --- | --- |
| `overdue` | An unfinished entry past its staleness rule. | Only resolving it: `entry touch --note`, `entry next` (or `entry edit` with a new next step), `entry status`, `entry workflow`, `entry move` to another session, finishing it, or, when you are waiting on something, parking it with `entry touch --note <text> --revisit <when>`. One with no next step, or that drifts, refuses `entry touch`: run `entry next` first, or park it with `entry next --next-step <text> --next-by <owner> --revisit <when>`. |
| `drifting` | A [drifting](#drift) entry. | Only a new next step (`entry next`, or a new pair on `entry edit`, `entry status`, or `entry workflow`), or finishing it. |
| `next_step_missing` | An unfinished entry with no next step. | Only giving it one (`entry next`, or the pair on `entry edit`, `entry status`, or `entry workflow`), or finishing it. |
| `human_step_misplaced` | An unfinished entry whose next step the human takes, in a status that doesn't need the human (from before that rule). | Only moving it to a status that needs the human with a human note, or giving the step to `agent` or `subagent`, or finishing it. |
| `blocker_finished` | An entry blocked by an entry that has finished since; the item names the blocker and when it actually finished, and is raised at a later checkpoint if an earlier kind took the entry's slot. A later edit to the finished blocker doesn't raise it again. | `entry next` with the next step it can take now, or `--outcome still-current --note <why>` when another blocker still holds it. |
| `revisit_due` | A parked entry whose revisit time has passed. | `entry next`, parking it again with `entry touch --note <text> --revisit <when>`, or finishing it. |
| `entry_not_updated` | An entry a new log line named, with no change to the entry since. | Any entry-level change, such as `entry edit --append`, or `--outcome no-update-needed --note <why>`. |
| `next_step_stale` | An entry that changed or was logged about since its next step last changed. | `entry next`, or `--outcome still-current`. Parking it with `entry touch --note <text> --revisit <when>` settles it too, and a parked entry isn't raised again until its revisit time. A change only to the checklist doesn't count. |
| `checklist_open` | An unfinished entry with open checklist items, raised beside the entry's other item. | Ticking or waiving its last open item, or `--outcome still-open --note <why>`. |
| `open_fog` | An open fog item of the session. | `fog promote`, `fog dismiss`, or `fog move --to-session` to another session, or `--outcome still-open --note <why>`. |
| `log_line` | A new log line with no follow-up. | `--outcome follow-up` with the follow-up flags of `log add`, which creates them, or `--outcome no-promise`. |
| `friction` | "Any friction since the last check?" | `--outcome none`, or `--outcome recorded` once you have recorded it with `friction add`; friction the session recorded in the write that opened the checkpoint counts too. |

An entry raises at most one item, the first kind in this order that applies: `overdue`, `drifting`, `next_step_missing`, `human_step_misplaced`, `blocker_finished`, `revisit_due`, `entry_not_updated`, `next_step_stale`; `checklist_open` is raised beside it. A write that resolves an item settles it as `resolved` in the same command; moving an entry to another session with `entry move` resolves its item of any kind. The rest settle with `orcnotes checkpoint settle <item>... --outcome <outcome> [--note <text>] --session <name>`, naming each item; one outcome must suit every item named, or the whole call records nothing (`CHECKPOINT_ITEM_NOT_PENDING` or `INVALID_INPUT`, naming each offending item and the outcomes its kind takes). No command settles a whole checkpoint at once. Settling isn't counted as a write. Each item, in text and JSON, carries `settle`, the first way to settle it as one command (the action, where it asks for one), and `alternatives`, every other way: pick the one that is true, not the quickest.

`orcnotes checkpoint show [c<N>] --session <name>` prints the open checkpoint, or a named one, with each item's state, outcome, and note; `orcnotes checkpoint list --session <name>` lists the session's checkpoints with when each opened, why (`on the session's first write`, `on the cadence`, `by checkpoint run`, or, in a session from before 0.3.0, `on its first write since 0.3.0`; JSON `opened_reason` is `cadence` or `run`), and when it was settled.

## Friction

**Friction** is anything that got in your way. Record each occurrence with `orcnotes friction add <kind> --key <key> [--note <text>] --session <name>` when:

- a command or tool failed and you retried it (`error`);
- a command took far longer than expected (`slow-command`);
- you left a warning unaddressed (`ignored-warning`);
- a shell-quoting or escaping error broke a command (`shell`);
- you worked around a step of the process (`process-gap`);
- a tool or flag you needed didn't exist (`tool-gap`).

Another kind is refused with `FRICTION_KIND_UNKNOWN`. The **key** names the cause, not the instance, so repeats count together: `shell:quote-in-log-text`, not `log-add-failed-at-3pm`. It is 1 to 120 characters of lowercase letters, digits, `-`, `.`, `:`, and `/`, starting with a letter or digit, and keeps the kind it was first recorded with. Reuse a key when the same cause recurs: `orcnotes friction list` lists the workspace's keys with each one's state (JSON `state`: `below_threshold`, `threshold_reached`, or `pending`), and `orcnotes friction show <key>` one key's occurrences and settlements.

A key's count runs across the workspace's sessions since its last settlement. The occurrence that brings it to friction-after (3) makes it pending in your session: the command succeeds and prints `Friction due:` with the occurrences, the effective policy, and the settle command (the envelope's `friction_due` in JSON). While a key is pending, your session's writes are refused with `FRICTION_PENDING`, `friction add` included: settle the key first, then record more.

Settle it the way the user's **friction policy** for its kind says, with `orcnotes friction settle <key> --outcome <outcome> --session <name>`:

| Policy | What you do | Outcome |
| --- | --- | --- |
| `surface` (the default) | Tell the user what keeps happening and propose a fix in a tool or an instruction for yourself. | `--outcome surfaced --note <the proposal you made>` |
| `fix` | Fix it yourself, or file an issue. | `--outcome filed --link <issue, pull request, or commit>` |
| `instruct` | Add an instruction for yourself that prevents it; the same command adds it. | `--outcome instruction --add-instruction <text> --layer global\|harness\|workspace [--harness <harness>] --cadence <cadence>` |

`--outcome dismissed --reason <text>` is accepted under every policy. Any other outcome is refused with `FRICTION_OUTCOME_NOT_ALLOWED`, naming the policy and where it comes from. Settling ends the pending state, restarts the count, and isn't counted as a write.

`orcnotes friction policy` prints each kind's effective policy and its source (the workspace's policy for the kind, the workspace's for every kind, the global one for the kind, the global one for every kind, or the default), and `orcnotes friction policy history` lists every change. Only the user's words change a policy: `orcnotes friction policy set <kind|all> <surface|fix|instruct> --scope global|workspace --user-said <the user's words> [--session <name>]`, or `orcnotes friction policy clear <kind|all> --scope global|workspace --user-said <the user's words> [--session <name>]`. `--user-said` is always required and records the user's words, quoted: never change a policy the user didn't ask you to change. A workspace-scope change needs `--session`; setting the mode a scope already has is refused with `NO_CHANGE`.

## Retros

A **retro** looks back over a session to find what slipped or got in the way, and turns each finding into something that stops it happening again. Run one when a retro instruction comes due, at a session's natural pauses such as after a merge, and when the user asks:

1. `orcnotes retro --session <name>` reports what happened since the session's latest recorded retro, or since it started (`--since <point>` reads from a time, duration, or version instead): the friction it recorded, the CLI's refusals by code and command, context checks, reopened and corrected entries, checkpoint outcomes, instructions added, and the time entries spent overdue and waiting on the human. Each section says `none` when empty.
2. Turn each finding into an instruction (`orcnotes instructions add`), an issue, an entry, or a fix. A finding you can't act on goes to the user.
3. `orcnotes retro record --summary <text> [--instruction <id>]... [--issue <https-url>]... [--entry <entry>]... --session <name>` records it as `r<N>` with links to what it produced, so the next `orcnotes retro` starts from it. Each instruction must apply to the session and each entry belong to it; each issue is an `https://` URL; naming one twice, or a summary over 2,000 characters, is refused with `INVALID_INPUT`. It is a session write and takes `--for <id>`, so it can carry out a retro instruction.

`orcnotes retro list --session <name>` lists the session's retros, newest last, with each one's window, summary, and links.

## After compaction

When a harness compacts your context, or you lose it any other way, the rules in this skill, your standing instructions, and where your session stands are gone from it. Before your next write, run `orcnotes session check --session <name> --reload` to print every standing instruction in full, and `orcnotes session resume <name>` too if you don't recognise where the session stands. Don't wait for the context check, which only catches the times you forget.

- **The context check.** A session that has made 25 session writes, or written for 60 minutes of active time, since its latest start, resume, reopen, or context check has its session writes refused with `CONTEXT_CHECK`, in one line naming `orcnotes session check --session <name>`. Active time counts the time between your writes, with any wait longer than 5 minutes counted as 5 minutes, so waiting on a delegate, the user, or CI never brings it due by itself.
- **Answering it.** `orcnotes session check --session <name>` prints the session's state (its unfinished entries, how many wait on the human, and its open checkpoint), then "You should have N standing instructions in your context:" and each instruction that applies to the session by its ID and first five words. Answer honestly, after reading what it printed, with one of:
  - `--have-all`, when every instruction listed is in your context, in full, not only its first words. It is refused with `CONTEXT_CHECK` unless the plain `session check` printed the list since your last write and the latest start, resume, reopen, or check: print first, then answer;
  - `--missing <id>,<id>...`, which prints those instructions in full, then clears the check;
  - `--reload`, which prints every one in full, then clears the check. Use it whenever your context was compacted since you last read them, or you're unsure.
  If you don't recognise the state it prints, run `orcnotes session resume <name>` as well, which also clears the check. Plain `session check` prints and clears nothing. Answering counts as no write, makes no instruction pending, and is held by nothing but the skill gate, so it goes through a pending instruction, friction, a checkpoint, or an overdue entry. A `--missing` ID no instruction has, or a removed one, is refused with `INSTRUCTION_NOT_FOUND`, and a live one that doesn't apply to the session, such as another harness's, with `INVALID_INPUT`, each listing the IDs that apply. JSON: `{session, state: {unfinished, needs_human, checkpoint}, instructions: [{id, layer, cadence, cue, text}], cleared}`, `text` null unless printed in full.
- **The thresholds.** Only the user's words change them: `orcnotes workspace set --context-check-every <n> | --context-check-after <duration> --user-said <words> --session <name>`, with `--clear-…` forms; `workspace show` prints them, and `session resume` and `session show` print when the check comes due next (`Context check: after 25 writes or 1h of writing.`, JSON `context_check: {writes_since, every, active_secs, after_secs}`).

## Workflows

Reshape workflows with `orcnotes workflow`: `list`, `show`, `create`, `rename`, `delete`, `status add|rename|set|merge|remove`, `transition add|set|remove`, and `move-entries --from <workflow>:<status> --to <workflow>:<status>`. Every change is a session write, moves every affected entry all at once or not at all, gives each a new version, and lists them (JSON `affected`). A status merge keeps every reason mark: a transition redirected onto an existing one keeps the stricter mark, and when the merged status requires a reason and the target doesn't, each transition redirected into the target requires one.

- **Every unfinished status needs a path to done.** A change that would leave an unfinished status with no path, along transitions, to a done-group status is refused with `NO_PATH_TO_DONE`, naming it. Build a new workflow in this order: `workflow create`, then its done status (`workflow status add <workflow> done --group done`), then a transition from any status to it (`workflow transition add <workflow> --from any --to done`), then its other statuses and transitions. A status already stranded before a change doesn't block it; `workflow show` and `orcnotes instructions` list such statuses as stranded (JSON `stranded`), so add a transition from each toward a done status.
- A regroup (`status set --group`) that would change whether any entry is finished is refused with `REGROUP_CHANGES_DONE`, listing those entries: move them with `entry status` first. Changes that move entries run the [finish checks](#finish-checks) on each entry they finish, take `--reason`, and take `--human-notes` when they move entries into a status that needs the human.
- `workflow status add|set` also take `--needs-human`, `--requires-reason`, and `--check-within <duration>`; `status set` takes `--not-needs-human`, `--not-requires-reason`, `--clear-check-within`, and `--position`.

## Staleness rules

You declare when work goes stale: Orc Notes has no built-in threshold for overdue entries or stale sessions, and the CLI enforces the rules you set. (Drift, friction, and checkpoints come with defaults that only the user changes: see [Sessions and workspaces](#sessions-and-workspaces).)

- **Overdue entries.** `orcnotes workflow status set <workflow> <status> --check-within <duration> --session <name>` (such as `2d`) gives a status a rule; `--clear-check-within` clears it. A rule on a done-group status is refused. An entry is overdue when it is live, unfinished, and its status's rule has passed since it was last checked: its latest change to its own title, body, status, workflow, human note, next step, or session, or `entry touch`. Workflow-wide changes (renames, regroups, moves of a status's entries) and links don't restart the clock. `orcnotes entry list --overdue` lists them. While the acting session holds an overdue entry, every other session write is refused with `ENTRIES_OVERDUE`; resolve each with `entry status`, `entry workflow`, `entry move`, `entry next`, or `orcnotes entry touch <entry> --note <text>`, which records where it stands and restarts its clock. An overdue entry with no next step, or one that drifts, refuses `entry touch`: give it a next step with `entry next` first, which restarts its clock too.
- **Stale sessions.** `orcnotes workspace set --idle-after <duration> --session <name>` (such as `7d`) gives the workspace a rule; `--clear-idle-after` clears it. An open session idle past it is stale, and `session start` and `session resume` are refused with `STALE_SESSIONS` until each stale session is closed or kept with `orcnotes session keep <name> --reason <text>`, which restarts its idle clock. The session you resume doesn't count.

Setting an idle-after rule makes every open session already idle past it stale at once, which holds every start and resume. Before you set one on a workspace with old sessions, check `orcnotes session list`, then close or keep each old session with the user's agreement. A new check-within rule likewise makes old entries in that status overdue at once.

## Moving from OR Notes

Orc Notes was called OR Notes, its CLI `ornotes`, and its references started `ornotes://`. Your work moves with you:

- The first `orcnotes` command moves the old data folder into the new one, once, and keeps the old folder, untouched, as a backup. That command prints a `notice:` line naming the new folder and the backup (`data_moved` in JSON, `null` on every other command). Tell the user it moved. If it is refused with `DATA_MOVE_FAILED`, nothing changed; with `DATA_FOLDERS_CONFLICT`, both folders hold a database: ask the user which to keep before you run either command the message gives.
- An environment variable that still starts `ORNOTES_` refuses every command with `ENV_VAR_RENAMED`, and an `ornotes://` reference given to `orcnotes show` with `REFERENCE_SCHEME_RENAMED`; each message gives the exact commands that fix it. Text you stored, such as entry bodies, log lines, and instructions, keeps the old names; update instructions that name `ornotes` commands with `orcnotes instructions edit`.
- An `ornotes` binary on PATH or an `ornotes` skill copy that OR Notes wrote refuses writes with `LEGACY_INSTALL_FOUND`; run the removal command for each item, then retry.

## Workspaces from before 0.3.0

CLI updates never change an existing workspace's workflows or instructions, though the new rules and default thresholds apply to it at once, and the migration invents no next step. So a workspace from before 0.3.0 has unfinished entries with no next step and may still have the baseline's every-10 instruction ("List the unfinished entries and the open fog, and pick up anything that has slipped."), which the checkpoint replaces.

1. Give each unfinished entry a next step. Your first session write in each session opens its first checkpoint, which lists every unfinished entry of the session without one as a `next_step_missing` item, or as an `overdue` item when it is also overdue: settle each with `orcnotes entry next <entry> --next-step <text> --next-by <owner> --session <name>`, or finish it.
2. Find the every-10 instruction with `orcnotes instructions list --layer workspace`, acknowledge it first if it is pending, then remove it: `orcnotes instructions remove <id> --reason "Replaced by the checkpoint in 0.3.0" --session <name>`.

## Workspaces from before 0.2.0

CLI updates never change an existing workspace's workflows or instructions, so a baseline workspace created before 0.2.0 has no reason marks and no staleness rules. Check `orcnotes workflow show <workflow>`, then add the baseline's marks where the statuses exist:

```sh
orcnotes workflow status set work dropped --requires-reason --session <name>
orcnotes workflow status set question dropped --requires-reason --session <name>
orcnotes workflow status set check dropped --requires-reason --session <name>
orcnotes workflow transition set work --from done --to doing --requires-reason --session <name>
```

Then declare the staleness rules that fit the work, such as `orcnotes workflow status set work doing --check-within 2d --session <name>` and `orcnotes workspace set --idle-after 7d --session <name>`, after settling old sessions as [Staleness rules](#staleness-rules) warns.

## Links, maps, and fog

- Link entries with `orcnotes entry link <entry> --part-of <entry>` (one parent), `--blocked-by <entry>`, or `--related-to <entry>`, and remove a link with `orcnotes entry unlink <entry> --reason <text>` and the same flag. `entry unlink` also works on a deleted entry of the acting session, so a link that blocks restoring it can be removed first; `entry link` refuses a deleted entry with `ENTRY_DELETED`. Self-links are refused, and so is any link that would make an entry wait on something that waits on it, over "part of" and "blocked by" together: a parent waits for its children to finish, so a child blocked by its own parent could never finish, nor could the parent. That is refused with `LINK_LOOP`, with the chain in `details.path`; remove one link of the chain first.
- Any entry with children or fog items is a map. `orcnotes map` prints the workspace map, `orcnotes map --session <name>` one session's map, and `orcnotes map --entry <entry>` one entry's map. Each entry with children shows a roll-up over its live descendants after its title: `2 waiting on you · 1 fog · 3/7 done` (JSON `rollup: {waiting_on_human, open_fog, done, total}`, null for an entry without children). Read the roll-ups to see where a map is stuck on the user. The text map doesn't print next steps: only its JSON nodes carry `next_step`, `next_by`, and `drifting`, so read them with `--json` or `entry list`.
- A fog item is a known unknown on a map. `orcnotes fog add <title> --session <name>` adds one at the acting session's top level, and `--entry <entry>` attaches it to one of the session's unfinished entries. It ends in one of two ways: `orcnotes fog promote <fog> --workflow <workflow> --status <status> --next-step <text> --next-by <owner>` turns it into an entry, a child of the entry it was attached to, or `orcnotes fog dismiss <fog> --reason <text>` dismisses it. A dismissed fog item stays, marked as dismissed with its reason, in `fog list`, `map`, `entry show`, and `session resume`; in `map`, one whose entry is deleted or has moved to another session shows with its session's top-level fog, naming that entry (`entry` in JSON). Only open fog holds back finishing an entry or closing a session. `orcnotes fog move <fog> --to-session <session> [--entry <entry>] --reason <text>` moves one, `orcnotes fog edit <fog> --title <title>` retitles it, `orcnotes fog list` lists them, and `orcnotes fog history <fog>` lists its events.

## Closing a session

`orcnotes session close <name>` is refused, in this order: with `INSTRUCTIONS_PENDING` while any instruction is pending; with `FRICTION_PENDING` while a friction key is pending; with `CHECKPOINT_PENDING` while a checkpoint item is pending; with `SESSION_NOT_EMPTY` while the session holds unfinished entries or open fog, listing each (move each entry to another session or finish it, and promote, move, or dismiss each fog item); and with `INSTRUCTIONS_PENDING` while a `close` instruction isn't acknowledged. Each attempt prints the close instructions, but only that last refusal makes them pending in the session, and only a pending instruction can be acknowledged: `instructions ack` on a close instruction before then is refused with `INSTRUCTION_NOT_PENDING`, saying to run `orcnotes session close <name>` first. So settle the earlier refusals, close again, and once the close is refused over the close instructions, do what each says, acknowledge it with `orcnotes instructions ack <id> --session <name>`, then close again. Until you acknowledge each, the session's next close is refused and the instructions can't be edited or removed, but its other writes still work, so you can do what they ask first. `orcnotes session reopen <name> --reason <text>` reopens a closed session (its start instructions become pending), and `orcnotes session delete` and `orcnotes session restore` hide and bring back a closed one.

## Instructions

Instructions come in three layers: global (every session on this machine), harness (every session in one harness), and workspace (this workspace, including the live workflow reference). Each has a cadence: `start` (when a session starts, resumes, or reopens), `every:<N>` (at the Nth session write after you last acknowledged it in the session), `every:<N>/<duration>` (such as `every:10/30m`: at the first session write once at least N writes and the duration have passed since you last acknowledged it there; shown in the unit it was written in). Before an instruction's first acknowledgement in a session, both count from the later of the session's start or reopen and when the instruction was added or its cadence last edited; a resume never restarts the count. It never comes due on the write that acknowledges it with `--for`, `every:1` included, or `close` (when a session closes).

- An instruction that comes due prints under `Instructions due:` (the `instructions` array in JSON) and becomes pending: the write that brought it due succeeded, and the session's next write is refused with `INSTRUCTIONS_PENDING` until you do what it says and acknowledge it. Reads always work.
- `orcnotes instructions ack <id>... --session <name> [--note <text>]` acknowledges one or more pending instructions, each named; if any named one isn't pending, the whole call is refused with `INSTRUCTION_NOT_PENDING`, listing each, and records nothing. Acknowledging isn't counted as a write.
- Any session write takes `--for <id>` (repeat it for several) naming the pending instructions it carries out, such as `orcnotes entry add <title> … --for <id> --session <name>` for "record every commitment first", with `<id>` taken from `orcnotes instructions pending --session <name>`. It passes `INSTRUCTIONS_PENDING` only when it names every pending start and write instruction of the session, and then acknowledges each in the same command, with what it wrote as the evidence; each counts as last due at that write. Naming an instruction that isn't pending refuses it. `checkpoint run`, `checkpoint settle`, `friction settle`, and `instructions ack` aren't counted as writes and refuse `--for`.
- `orcnotes instructions --session <name>` (or `--harness <harness>`) prints every instruction that applies; with neither, it is refused with `SESSION_REQUIRED`. Read it at the start of each agent conversation and after compaction: the examples here and a workspace's real workflows drift apart by design.
- Keep your own instructions current with `orcnotes instructions add <text> --layer global|harness|workspace [--harness <harness>] --cadence <cadence>`, `orcnotes instructions edit <id>`, `orcnotes instructions remove <id> --reason <text>` (kept in history, never due again), and `orcnotes instructions list [--removed]`. Workspace-layer changes are session writes; a global or harness change is one too when you pass `--session`, which records your session as its actor. An instruction pending in any open session can't be edited or removed (`INSTRUCTIONS_PENDING`, naming the sessions): acknowledge it in each first. Workspace instructions are your notes on how this workspace works; global and harness ones hold chores that don't belong in a repository rule.

## The order of refusals

A command meets these checks in order, and the first that fails refuses it, so settle the holds in this order:

1. `ENV_VAR_RENAMED`, for every command: an environment variable still has the old `ORNOTES_` prefix from before the rename to Orc Notes.
2. `NOT_INSTALLED_CLI`: run the installed `orcnotes`.
3. `DATA_MOVE_FAILED` or `DATA_FOLDERS_CONFLICT`, for every command, while the data folder from before the rename can't be moved.
4. `LEGACY_INSTALL_FOUND`, for every write, while an old `ornotes` binary or skill copy is left.
5. The skill gate, for every write: `SKILL_MISSING`, `SKILL_REFRESH_FAILED`, `SKILL_NEWER_THAN_CLI`, `SKILL_PROJECT_COPY_OUTDATED`, then `SKILL_ACK_REQUIRED`.
6. `CONTEXT_CHECK`, for every session write once the session has made context-check-every session writes (25) or written for context-check-after of active time (60 minutes) since its latest start, resume, reopen, or context check ([After compaction](#after-compaction)).
7. `INSTRUCTIONS_PENDING`, for every session write while a start or write instruction is pending in the session, and for `session close` while any is.
8. `FRICTION_PENDING`, while a friction key is pending in the session.
9. `CHECKPOINT_PENDING`, while a checkpoint item is pending in the session.
10. `ENTRIES_OVERDUE`, while the session holds an overdue entry.
11. The command's own rules, including `NEXT_STEP_REQUIRED` and `ENTRY_DRIFTING`.

When the same hold (`CONTEXT_CHECK`, `INSTRUCTIONS_PENDING`, `FRICTION_PENDING`, `CHECKPOINT_PENDING`, or `ENTRIES_OVERDUE`) refuses again in the same session, the refusal is one line, `Refused: ... See <command>.`, with `details.repeated: true`, instead of the full advice again: so after the first refusal in a run of commands, stop and settle the hold rather than reading each repeat. `CONTEXT_CHECK` is one line every time.

A refusal never blocks the only command that clears it:

- `session check` with `--have-all`, `--missing`, or `--reload` clears check 6, and so does `session resume`; check 6 never holds `session check`, `instructions ack`, the settle commands, `checkpoint run`, or the other `session` commands.
- `instructions ack` skips checks 7 to 10; `friction settle` skips checks 8 to 10; `checkpoint settle` and `checkpoint run` skip check 10, and `checkpoint settle` check 9 too (`checkpoint run` is refused with `CHECKPOINT_PENDING` while one is open). None is counted as a write. A pending start or write instruction still holds the three settle commands: acknowledge it first with `orcnotes instructions ack <id>... --session <name>`, settle, then do what it asked, since the open checkpoint or pending friction holds the write that would carry it out. A write with `--for` refused by `FRICTION_PENDING` or `CHECKPOINT_PENDING` takes the same order.
- `friction add` skips check 9, so you can record the friction a checkpoint asks about, but not check 8: settle a pending key before recording more.
- An `entry` command on a pending checkpoint item's entry, `entry delete` included, and a `fog` command on a pending item's fog item skip check 9; `log add` and `fog add` don't, even with `--entry`.
- `entry status`, `entry workflow`, `entry move`, `entry touch`, and `entry next` (or `entry edit` with a new next step) on an overdue entry skip check 10 for it, and check 9 too, so an entry that went overdue after the checkpoint opened can be resolved.
- `entry next`, and any write that gives its subject a new next step, skips `NEXT_STEP_REQUIRED` and `ENTRY_DRIFTING` for that entry; finishing it skips both. Repeating its next step and owner gives none and is held.
- Only `entry next` itself also skips check 9 for its entry, so an entry that started drifting or lost its next step while a checkpoint is open can always be given one. Any other write that carries `--next-step` (`entry edit`, `entry status`, `entry workflow`, `entry restore`, a follow-up) stays held by `CHECKPOINT_PENDING` unless its entry is a pending item's subject: run `entry next` first, settle the checkpoint, then make the other change.
- `skills install` and `skills status` skip the skill gate, and `skills ack` skips `SKILL_ACK_REQUIRED`. `update` and `update checks` skip the skill gate too, and so do `sync connect`, `sync status`, `sync disconnect`, and `sync now`, which `SYNC_MACHINE_REMOVED` never holds either. Reads are never held.

## Updates

Orc Notes updates as one app, with the CLI inside it: the app checks for a newer release at most once a day, and the CLI makes no update request of its own.

- `orcnotes update` hands the update to the Orc Notes app the CLI is inside, which downloads, verifies, and installs it, then asks the user to restart. It prints the version it hands off from and to (`{handed_off, from, to}` in JSON; `to` is null before the app's first check). Tell the user the app is updating; don't restart it yourself.
- `orcnotes update checks on` or `off` turns update checks on or off, the switch the app's Settings shares. Change it only when the user asks.

On Linux the system package manager updates Orc Notes, the app and the CLI together, and nothing checks for updates. `orcnotes update` and `orcnotes update checks` refuse with `UPDATES_FROM_PACKAGE_MANAGER`, and `details.commands` lists the commands that update the package, in order, for the system it runs on: on Arch Linux the `orc-notes-bin` package's, on Debian and Ubuntu the newest `.deb` installed with `sudo apt install`, and on Fedora and RHEL the newest `.rpm` installed with `sudo dnf install`, where on RHEL and its rebuilds the message adds that EPEL and CRB must be enabled first; on Fedora's Atomic variants and other systems, the release page. Only the user can run them, since they install a system package: pass them on as they are, and don't run them yourself.

## Sync

The user can sync their own machines, such as a Mac and a Linux laptop, through a sync service they host themselves. Each machine shows the others' work, read-only and labelled with its machine, on the app's Other machines page; agents change work only on the machine it belongs to. Until a machine connects, nothing about its work leaves it and Orc Notes makes no sync request. A connected machine records what it shares and every write, and sends them to the service: each write sends what's queued right after it commits, within 1.5 seconds.

- `orcnotes sync connect <url> --token <connect-token>` connects this machine, with the one-time connect token the service's web UI shows when the user adds the machine there. Only the user can add a machine; ask them for its address and token. It refuses a plain `http://` address except on `localhost` (`SYNC_URL_NOT_HTTPS`), a token that's used, replaced, more than an hour old, or not a connect token (`SYNC_TOKEN_INVALID`), a service that doesn't answer (`SYNC_SERVICE_UNREACHABLE`; nothing is queued), and a machine that's already connected (`SYNC_ALREADY_CONNECTED`). Connecting shares every workspace this machine has with the service, once, with all its entries, sessions, log, and history, so other machines can follow it; shares this machine's own global and harness instructions and global friction policies, once, for other machines to show read-only (they still apply only here); and first gives some instructions new numbers, once. So on a machine with any of that, run it first without `--share-workspaces`: it's refused with `SYNC_SHARE_UNCONFIRMED`, listing the workspaces in `details.workspaces`, this machine's own in `details.machine`, and every renumbering, old ID to new, in `details.renumbered`. Show the user all three lists in full, and only with their say run it again with `--share-workspaces`.
- `orcnotes sync now` sends everything this machine queued and fetches the other machines' work at once, even within 30 seconds of a failed send, and says how many it sent and received (`data.sent`, `data.received`, `data.waiting`, `data.stopped` for each copy of another machine that is stopped, `data.resent` for what the service had lost and it sent again, and `data.rebuilt` when it fetched the other machines' work again because the service no longer held what this machine had seen). Use it when the user wants another machine's work now, or after the service was down or restored from a backup. It refuses a machine that isn't connected (`SYNC_NOT_CONNECTED`), a service that doesn't answer (`SYNC_SERVICE_UNREACHABLE`; what's queued stays queued), a removed machine (`SYNC_MACHINE_REMOVED`), a token a newer connect replaced (`SYNC_TOKEN_INVALID`), and an operation the service refused that waiting won't change (`SYNC_OPERATION_REFUSED`).
- `orcnotes sync status` shows the service, this machine and its slot, every other machine's status (`live`, `seen`, or `never_connected`), and how many operations are queued. A service that doesn't answer isn't an error: the status says so (`reach.state` is `unreachable`).
- `orcnotes sync disconnect --reason <text>` pauses sync on this machine. It forgets the machine's token, but keeps recording its writes, as the same machine in the same slot, to send when it connects again to the same service; connecting to another service shares every workspace there afresh instead. The status keeps when and why, and says it's paused.
- When the user removes this machine in the web UI, the next `sync status` notices, and every write is then refused with `SYNC_MACHINE_REMOVED` until the machine disconnects or connects again. Reads still work. Disconnecting a removed machine leaves sync rather than pausing it: it records nothing to send, and numbers like a machine that never connected. Connecting it again after the user adds it again in the web UI is a fresh start, as a new machine: it shares every workspace again, and what it wrote in between reaches the service in those snapshots.
- An unreachable service never refuses a write. On a connected machine each write's last line says what became of it: `Sync: sent.`, or `Sync: queued, <N> waiting: <why>.` when the service didn't answer, refused, or this machine is disconnected. The write stands either way, and what's queued goes with a later send. After a send fails, writes skip the network for 30 seconds, so a service that's down slows only one write. In JSON, a write's `sync` is `{state, seq, waiting, reason}`, `state` being `sent`, `queued`, or `off` on a machine that isn't connected. `orcnotes sync status` says how many are queued.
- On a connected machine, new short IDs in a workspace end in this machine's slot (`e71` on the machine in slot 1), so two machines never take the same ID; there are gaps between them, which is fine. Global and harness instructions apply only on this machine, and end in 0; other machines see them read-only. Instructions are numbered per workspace, so in a workspace `i<N>` names its own instruction before a global or harness one. Connecting renumbers the instructions it must and lists each in `renumbered`, and an old ID is then refused with `INSTRUCTION_RENUMBERED`, naming the new one; use the new IDs from then on.
- A workspace made on another machine is linked to its checkout here with `orcnotes workspace link <name>`, run in the checkout. Until it's linked, every command in that checkout is refused with `WORKSPACE_NOT_LINKED`, which names the workspace. A checkout that already has a workspace on this machine keeps it: the link is refused, and which one the checkout keeps is the user's choice.
- `--runs-on <machine>`, with `--next-step` and `--next-by`, says which machine a next step runs on, such as the one a subagent works on. It names a connected machine, or one that never connects, which `orcnotes machine add <name> --reason <text>` names first; any other name is refused with `MACHINE_UNKNOWN`.

None of the `sync` commands, `workspace link`, or `machine add` needs a session, and they take no `--session`.

## References

`orcnotes link` builds an `orcnotes://` reference: `orcnotes link workspace`, `orcnotes link session <name>`, `orcnotes link entry <entry> [--version <n> | --human-note]`, `orcnotes link compare <entry> <from> <to>`, `orcnotes link view` with the `entry list` filters, or `orcnotes link instruction <instruction>`. `orcnotes show <reference>` prints what a reference names, from any folder. Pass references to the user, and open the ones the user gives you.

## JSON output and notices

Add `--json` to any command to get exactly one JSON object on standard output: `{"ok": true, "data": {...}, "instructions": [...], "friction_due": [...], "checkpoint": {...} | null, "notices": [...], "session": "<name>", "data_moved": {...} | null, "sync": {...} | null}`, or `{"ok": false, "error": {"code": "...", "message": "...", "details": ...}, "instructions": [...], "friction_due": [], "checkpoint": null, "notices": [...], "session": ..., "data_moved": ...}` on failure. `session` names the acting session, or is `null`. `data_moved` is `{from, to, backup}` on the one command that moved the data folder from before the rename, and `null` otherwise. `sync` is what became of a write's operation on a sync service (see Sync), and `null` for a command that isn't a write. `friction_due` lists the keys the command made pending, each `{key, kind, count, threshold, notes, policy: {mode, source}, settle}`. `checkpoint` is the checkpoint the command's write opened, `{id, opened_reason, items}`, each item `{id, kind, subject, text, settle, alternatives}`, or null. Exit codes: 0 for success, 1 when a rule refuses the command or what it names doesn't exist, and 2 for a usage error, such as a missing required flag.

In text, a write's output is followed, in this order, by `Instructions due:`, `Friction due:`, and `Checkpoint c<N> due:`, each with the commands that settle what it lists. Act on each.

A notice, such as the one after the CLI refreshes the skill, prints on standard output as a `notice: <text>` line before the command's output (the `notices` array in JSON). Act on it.

## Error codes

What to do for each code the strict CLI and 0.3.0 added:

| Code | What to do |
| --- | --- |
| `NOT_INSTALLED_CLI` | Run the installed `orcnotes`, the first on PATH. When none is on PATH, Orc Notes isn't installed: tell the user to install it as the message says. To try another build, set both `ORCNOTES_DATA_DIR` and `CLAUDE_CONFIG_DIR` to temporary folders. When the package's `orcnotes` on Linux refuses because another `orcnotes` comes first on PATH, tell the user, and with their say run the commands in `details.commands`, in order. Ask the user to run any that starts with `sudo`, since it asks for their password; don't run it yourself. Then retry. |
| `ENV_VAR_RENAMED` | Orc Notes was OR Notes, and its variables lost the `ORNOTES_` prefix: run the `export` and `unset` lines the message gives, which keep each value under its `ORCNOTES_` name, then retry. |
| `DATA_MOVE_FAILED` | The data folder from before the rename couldn't be moved, or the move couldn't finish; nothing was lost, and the message says whether anything changed. Fix the cause the message names, then retry: a move that couldn't finish finishes then. |
| `DATA_FOLDERS_CONFLICT` | Both the old and the new data folder hold a database. Tell the user, and with their say run the command the message gives that sets one aside, then retry. |
| `LEGACY_INSTALL_FOUND` | An `ornotes` binary or skill copy from before the rename is left. Run each removal command in `details.items`, then retry. Reads and the `skills` commands still work. |
| `UPDATES_OFF` | Update checks are off. If the user wants the update, run `orcnotes update checks on`, then `orcnotes update`. |
| `UPDATES_FROM_PACKAGE_MANAGER` | On Linux the system package manager updates Orc Notes. Ask the user to run the commands in `details.commands`, in order; don't run them yourself. Then carry on with your work. |
| `NOT_BUNDLED_CLI` | This `orcnotes` isn't inside the Orc Notes app, such as a build from a checkout, so there's no app to hand the update to. Tell the user: Orc Notes installs with `brew install --cask hexsis-llc/tap/orc-notes`, and a checkout build updates by pulling and running `task install`. |
| `REFERENCE_SCHEME_RENAMED` | References now start `orcnotes://`: run the command the message gives, which is yours with the reference rewritten. |
| `SKILL_MISSING` | Run `orcnotes skills install`, read the skill, then `orcnotes skills ack`. |
| `SKILL_REFRESH_FAILED` | Fix the cause the message names, then retry. |
| `SKILL_NEWER_THAN_CLI` | The skill copy is from a newer CLI, and Orc Notes never downgrades it: tell the user to get the newer CLI as the message says, with `orcnotes update` on macOS or the commands for their Linux system's package, or to remove that copy. |
| `SKILL_PROJECT_COPY_OUTDATED` | Replace or remove the per-project copy in `details.paths`, then retry. |
| `SKILL_ACK_REQUIRED` | Reread this skill, then run `orcnotes skills ack`. |
| `HARNESS_UNKNOWN` | Use `claude-code`, `codex`, or `t3-code`. |
| `NOT_IN_ACTING_SESSION` | Write from the owning session the message names, or take the entry over with `entry move <entry> --to-session <acting session> --reason <text>`. |
| `WORKSPACE_MISMATCH` | Drop `--workspace` inside a repository. |
| `GIT_LAYOUT_INVALID` | The `.git` file or symlink points nowhere: tell the user the worktree needs repair. |
| `WORKSPACE_NAME_TAKEN` | Run `orcnotes init --name <name>` with a name of your choice. |
| `INSTRUCTIONS_PENDING` | Do what each instruction in `details.instructions` says, then `orcnotes instructions ack <id>... --session <name>`, or run the write that does it with `--for <id>` for every pending instruction. When it refuses `checkpoint settle`, `checkpoint run`, or `friction settle`, acknowledge each now, settle, and only then do what each says: the checkpoint or friction holds the writes that would carry them out. |
| `INSTRUCTION_NOT_PENDING` | Nothing was recorded: drop the IDs it lists and check `orcnotes instructions pending --session <name>`. |
| `NEXT_STEP_REQUIRED` | On `entry add`, `entry status`, `entry workflow`, `entry restore`, `entry edit`, or `fog promote`, run the same command again with `--next-step <text> --next-by <owner>` (`agent`, `subagent`, or `human`). Any other command takes no next step: run the `orcnotes entry next <entry> --next-step <text> --next-by <owner> --session <name>` the refusal gives first, then the refused command again. The entry is `details.entry` (with `title` and `session`); a refusal naming several lists each under `details.entries` (`id`, `title`, `session`). |
| `ENTRY_DRIFTING` | The log has named the entry (`details.entry`) `details.threshold` times since its next step changed (`details.lines`); a refusal naming several drifting entries lists each under `details.entries`, with its own `id`, `threshold`, and `lines`. Nothing else is written to it, log lines naming it included, until its next step changes: decide what comes next and run `orcnotes entry next <entry> --next-step <text> --next-by <owner> --session <name>` with a new next step, then the refused command again; or give a new `--next-step` and `--next-by` on the `entry edit`, `entry status`, or `entry workflow` that brings it up to date, or finish it. Repeating the current pair is refused too. |
| `CHECKPOINT_PENDING` | The text lists each pending item on one line with its first settle command; `orcnotes checkpoint show --session <name>`, or `error.details.items` in JSON, gives every way. Settle each, with the action it asks for (a write to its entry or fog item) or `orcnotes checkpoint settle <item>... --outcome <outcome> --session <name>`, then run the command again. A write with `--for`: acknowledge those instructions first with `orcnotes instructions ack <id>... --session <name>`, settle, then run the write again without `--for`, doing what each says. |
| `CHECKPOINT_ITEM_NOT_PENDING` | Name only items still pending in the open checkpoint; nothing was recorded, so settle the listed items again without the others. |
| `FRICTION_PENDING` | Do what each pending key's policy asks, then settle it with the `orcnotes friction settle <key> --outcome <outcome> --session <name>` command listed, or `--outcome dismissed --reason <text>`, then run the command again. A write with `--for`: acknowledge those instructions first, as for `CHECKPOINT_PENDING`. |
| `FRICTION_NOT_PENDING` | The key isn't pending, so there is nothing to settle: record the next occurrence with `orcnotes friction add` when it happens. A key at or over a threshold lowered after its latest occurrence (`threshold_reached`) becomes pending at its next occurrence. |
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
| `NO_CHANGE` | It already is that way and nothing was written: check the current state and move on. For `orcnotes update`, Orc Notes is already the newest release the app found: carry on, and run `orcnotes update` again after the time the refusal gives, when the app has checked again. When it gives no time, the app hasn't checked for over a day: if a newer release matters, ask the user to open Orc Notes or use Settings > Check now, then run `orcnotes update` again. |
| `REGROUP_CHANGES_DONE` | Move the listed entries with `entry status` first, or add a new status instead. |
| `NO_PATH_TO_DONE` | Add a transition toward a done status first (or `--from any --to <done status>`). |
| `ENTRIES_OVERDUE` | Resolve each listed entry: `entry status`, `entry workflow`, `entry move`, `entry next`, or `entry touch --note`; `entry next` first for one with no next step, or that drifts. |
| `SYNC_URL_NOT_HTTPS` | Use the service's `https://` address; ask the user for it. Plain `http://` works only on `localhost`. |
| `SYNC_TOKEN_INVALID` | From `sync connect`: the connect token can't be used; ask the user to make a new connect token for this machine on the service's Machines page, then run the `orcnotes sync connect <url> --token <connect-token>` the message gives with it. From `sync now`: the service no longer knows this machine's token, which a newer connect replaced; ask the user for a new connect token, then run `orcnotes sync disconnect --reason <text>` and `orcnotes sync connect <url> --token <connect-token>`. What's queued stays queued. |
| `SYNC_SERVICE_UNREACHABLE` | Tell the user the service at that address didn't answer, and check the address with them; `<url>/healthz` answers `ok` when it's up. From `sync connect`, nothing changed. From `sync now`, what's queued stays queued, and what was already sent stays sent; run it again once the service answers. |
| `SYNC_SHARE_UNCONFIRMED` | Connecting shares every workspace in `details.workspaces` with the user's sync service, shares this machine's own instructions and policies in `details.machine` for other machines to show read-only, and renumbers every instruction in `details.renumbered`, from its `from` ID to its `to` ID. Show the user all three lists in full, and only with their say run the same `orcnotes sync connect` again with `--share-workspaces`. |
| `SYNC_ALREADY_CONNECTED` | This machine is connected already: `orcnotes sync status` shows where. Only if the user wants it connected again, run `orcnotes sync disconnect --reason <text>`, then connect. |
| `SYNC_NOT_CONNECTED` | `orcnotes sync now` on a machine that isn't connected, or is disconnected. Nothing changed. Ask the user whether to connect it: they add it in their sync service's web UI and give you the connect token, then run `orcnotes sync connect <url> --token <connect-token>`. |
| `SYNC_OPERATION_REFUSED` | `orcnotes sync now`: the sync service refused one of this machine's operations, which waiting won't change; what's queued stays queued, and writes keep trying. `details.service_code` says why. Tell the user: for `UNSUPPORTED_OPERATION`, `UNKNOWN_KIND`, or `INVALID_OPERATION`, the service is older than this Orc Notes and they upgrade it; otherwise give them `orcnotes sync status`'s output to report at https://github.com/Hexsis-LLC/orc-notes/issues. |
| `SYNC_MACHINE_REMOVED` | The user removed this machine from their sync service. Tell them, and ask whether to keep working here without sync, with `orcnotes sync disconnect --reason <text>`, which leaves sync, or to add the machine again in the web UI and connect it with the new token. Then run the write again. |
| `WORKSPACE_NOT_LINKED` | This checkout isn't linked to the synced workspace another machine made for the same repository. Run the `orcnotes workspace link <name>` the message gives, then the command again. |
| `MACHINE_UNKNOWN` | Name a machine this one knows, listed in `details.machines`; for one that never connects, run `orcnotes machine add <name> --reason <text>` first. |
| `INSTRUCTION_RENUMBERED` | Connecting renumbered that instruction. Use the ID in `details.now` from here on. |
| `CHECKLIST_OPEN` | The entry has open checklist items, listed in `details.items`. Tick each with evidence of what you ran or saw (`orcnotes entry checklist tick <entry> <n> --evidence <text> --session <name>`), or waive it with a reason (`orcnotes entry checklist waive <entry> <n>... --reason <text> --session <name>`), then finish it. |
| `CHECKLIST_ITEM_NOT_FOUND` | No item has that number: read the checklist with `orcnotes entry show <entry>` and use its numbers. Nothing was recorded. |
| `CHECKLIST_ITEM_NOT_OPEN` | That item was already ticked or waived; nothing was recorded. Run the command again with only the open items `orcnotes entry show <entry>` lists. |
| `REOPEN_NOT_ALLOWED` | The entry's workflow has no transition from its finished status to an unfinished one. Add one with the `orcnotes workflow transition add` command the refusal gives, then reopen the entry. |
| `HUMAN_STEP_NEEDS_HUMAN_STATUS` | A next step the human takes needs a status that needs the human (`details.statuses`). Move the entry there with the `orcnotes entry status` command the refusal gives, with a human note, or give the step to `agent` or `subagent`. |
| `CONTEXT_CHECK` | The session has written for a while since its last context check, so your context may have been compacted. Run `orcnotes session check --session <name>`, answer honestly with `--have-all`, `--missing <ids>`, or `--reload` ([After compaction](#after-compaction)), then run the command again. |
| `HUMAN_ONLY` | Only the user can do this, such as deleting a workspace. Don't look for another way: ask the user to run the command the message gives in their own terminal, or to use the Orc Notes app, and carry on with other work. |
| `DELETE_NOT_CONFIRMED` | The name typed to confirm a delete wasn't the workspace's, so nothing was deleted. Only the user types it; tell them. |
| `WORKSPACE_DELETED` | The user deleted this checkout's workspace. Don't recreate it on your own: ask the user whether to start a new one, and run `orcnotes init` only if they agree. |
| `WORKSPACE_ON_OTHER_MACHINE` | That workspace belongs to the machine in `details.machine`, and only that machine deletes it. Tell the user. |
| `WORKSPACE_COPY_SOURCE` | Another workspace, listed in `details.copies`, was copied from it, so it can't be deleted yet. Tell the user. |
| `SYNC_DELETE_UNSENT` | A workspace the user deleted hasn't reached the sync service yet, and this step would leave it there for good. Tell the user what the message says, and leave the choice to them: only they can abandon the delete. |
| `STALE_SESSIONS` | Close each listed session, or keep it with `orcnotes session keep <name> --reason <text>`. |

## The skill itself

`orcnotes skills install` writes this skill into Claude Code's global skill folder, `orcnotes skills status` compares the installed copy with the CLI and says whether it is acknowledged (JSON `acknowledged`), and `orcnotes skills remove` deletes it, after which writes are refused until it's installed again. The installed copy ends with a marker naming the CLI version and a hash of the skill's content. The installed CLI, the `orcnotes` on your PATH, refreshes the copy when either differs, then holds every write with `SKILL_ACK_REQUIRED` until you reread it and run `orcnotes skills ack`. Reads, `skills install`, and `skills status` always pass the skill gate; `skills ack` needs a current copy. A build that isn't the installed CLI refuses every command unless both `ORCNOTES_DATA_DIR` and `CLAUDE_CONFIG_DIR` are set.

Orc Notes installs the app and the CLI together. On macOS 13 Ventura or later, `brew install --cask hexsis-llc/tap/orc-notes` puts the app in `/Applications` and `orcnotes` on your PATH. Releases aren't signed by Apple yet, so the user must allow the app once before it or `orcnotes` runs, as https://github.com/Hexsis-LLC/orc-notes#open-it-the-first-time says. On Arch Linux, the `orc-notes-bin` package installs both; until it's on the AUR, it's built from the repository's PKGBUILD with `makepkg -si`. On Debian 12, Ubuntu 22.04, Fedora 41, RHEL 10 with EPEL and CRB, and their newer releases, the `orc-notes` package installs both: a `.deb` installed with `sudo apt install`, or an `.rpm` with `sudo dnf install`, downloaded from the newest GitHub Release. Messages that say how to install Orc Notes give the commands for the system they run on.

Contributors install the CLI from a checkout of Orc Notes with `task install` instead. It installs `orcnotes` into `~/.local/bin`, and refuses unless that folder is on your PATH ahead of any other `orcnotes`.
