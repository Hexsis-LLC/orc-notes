# Specification: Wake triggers, deadlines, and the waiting view

- Track: `wake-triggers-deadlines`
- Type: `feature`
- Revision: 2
- Status: proposed

## Goal and scope

An orchestrator that defers work has only one tool today: `entry touch --revisit <when>`. Most deferred entries wait on an event, so agents invent dates. A due date lives only in an entry's title, so nothing warns before it. Nothing lists what is deferred, or how long each item has waited on the human ([#140](https://github.com/Hexsis-LLC/orc-notes/issues/140), [#102](https://github.com/Hexsis-LLC/orc-notes/issues/102)).

The owner decided on 2026-12-05, on #140: "build 1 (a wake trigger: park an entry until another entry finishes, with a date as a fallback), 2 (a deadline separate from revisit, with a warning before it), and 3 (a deferred view, folded into #102's `waiting` command). Skip 4 (waiting on an outside party) and 5 (recording who agreed)." #102's app part, the age of each item in the app's Waiting on you, is in scope too.

So this track builds:

1. **A wake trigger.** An entry is parked until another entry finishes, with an optional revisit time as a fallback. It builds on the "blocked by" link and on `blocker_finished` (retro-findings FR-038, #64), and adds no parallel mechanism: the trigger is one of the entry's blockers.
2. **A deadline,** separate from the revisit time. Revisit is when the agent looks again; a deadline is when the real world needs the entry. Checkpoints, `session resume`, `orcnotes waiting`, and the app's Waiting on you warn before a deadline and when it has passed.
3. **`orcnotes waiting`,** a read listing what waits on the human, each with its age and its human note's "What I need from you", the parked entries, each with its reason, trigger, revisit time, and deadline, and the other entries whose deadline is near or past. The skill tells agents to end every status update with a "Waiting on you" section built from it (#102 part 1).
4. **The app's Waiting on you** shows how long each item has waited and its deadline, and the entry view shows an entry's park and deadline, read-only.

Out of scope: waiting on an outside party (#140 item 4); recording who agreed to a deferral (#140 item 5, and the `--asked` flag the owner turned down on #102); more than one trigger per park; a deadline on a fog item or a session; any write from the app.

## Functional Requirements

### Parking and wake triggers

- FR-001: **Parked** means an unfinished entry is waiting on something by the agent's choice. An entry is parked while its revisit time is in the future, or while its wake trigger names a live entry that hasn't finished. Its park ends at the earlier of the two. A finished entry is never parked.
- FR-002: `--wake-on <entry>` on `entry touch`, `entry next`, and `entry status` into an unfinished status parks the entry until `<entry>` finishes. It takes one entry. It combines with `--revisit <when>`, which then is the fallback. `--revisit` alone keeps its meaning.
- FR-003: The trigger must be a live, unfinished entry of the same workspace, and not the entry itself. A finished or deleted trigger is refused with the new code `WAKE_ON_FINISHED`, which says there is nothing left to wait for and gives the same command with `--revisit <when>` in place of `--wake-on`. An entry that doesn't exist is refused as today (`ENTRY_NOT_FOUND`), and the entry itself with `LINK_SELF`, as `entry link` refuses it.
- FR-004: When the trigger isn't yet a blocker of the entry, the same write adds the "blocked by" link, under every rule `entry link --blocked-by` enforces (`LINK_LOOP` among them), and the output and the version say so. When it is already a blocker, no link is added.
- FR-005: Every park records why. `entry touch` already requires `--note`, which is the reason. `entry next` gains `--reason <text>`, required with `--revisit` or `--wake-on`. `entry status` with `--revisit` or `--wake-on` requires `--reason`. A park without one is refused with `REASON_REQUIRED`, giving the same command with `--reason <text>`. The reason is kept on the version and as the entry's **park reason** until the park is cleared.
- FR-006: The commands that clear a revisit time today clear the whole park, the trigger and the park reason with it: `entry next`, `entry touch`, `entry status`, `entry workflow`, and `entry reopen` without `--revisit` or `--wake-on`, and finishing the entry. Other writes, `entry edit` included, keep it. Finishing with `--wake-on` is refused with `INVALID_INPUT`, as finishing with `--revisit` is.
- FR-007: `entry unlink <entry> --blocked-by <trigger> --reason <text>` also clears the trigger. Its output says so, and says whether the revisit fallback still parks the entry.
- FR-008: When the trigger finishes, or is deleted, the park ends with no write to the parked entry. The parked entry's next checkpoint raises `blocker_finished`, as for any finished blocker. From then, its staleness rule counts from the latest of its last check, its passed revisit time, and when the trigger finished.
- FR-009: When the revisit fallback passes before the trigger finishes, the park ends and the next checkpoint raises `revisit_due`, as today.
- FR-010: A parked entry is never overdue and raises no `next_step_stale` item. This extends the revisit rule of retro-findings FR-034 to wake triggers, in checkpoints, `ENTRIES_OVERDUE`, `entry list --overdue`, and the retro's overdue time.
- FR-011: `entry show` and `entry list` print the park: `parked until <time>`, `parked until e9 finishes`, or `parked until e9 finishes or <time>`, and the park reason on `entry show`. JSON entries carry `revisit_at` (unchanged), `wake_on` (`{entry, title, finished}` or null), `park_reason`, and `parked` (a boolean).

### Deadlines

- FR-012: An entry can carry a **deadline**: the time the real world needs it by. It takes the same forms as a revisit time (a duration, an RFC 3339 time, or a date, read against the write's own time), and must be in the future (`INVALID_INPUT`).
- FR-013: `entry add --deadline <when>` sets one on a new entry. `orcnotes entry deadline set <entry> <when> --session <name>` sets or moves one on an unfinished entry; moving an existing deadline requires `--reason` (`REASON_REQUIRED`). `orcnotes entry deadline clear <entry> --reason <text> --session <name>` clears one (`--reason` is a usage requirement, exit 2). Setting the deadline the entry already has, or clearing an entry with none, is refused with `NO_CHANGE`. A finished entry is refused with `INVALID_INPUT`, naming `entry reopen`. Each is a session write that writes a version, under the usual holds.
- FR-014: A deadline is independent of the park. No command but these two and `entry add` changes it, and finishing keeps it in history. `entry show` prints a finished entry's deadline as met or missed by when it finished.
- FR-015: Each workspace has a **deadline warning** threshold, `2d` by default (see Open questions), shown by `workspace show`. Only the user's words change it: `orcnotes workspace set --deadline-warning <duration> --user-said <words> --session <name>`, or `--clear-deadline-warning`, with the same `NO_CHANGE` rules as the other thresholds.
- FR-016: A deadline is **near** from deadline-warning before it until it passes, and **passed** after it. A checkpoint raises `deadline_near` for an unfinished live entry whose deadline is near, once per deadline value, and `deadline_passed` once its deadline has passed, once per deadline value. Each is raised beside the entry's other item, as `checklist_open` is, whether the entry is parked, waiting on the human, or neither.
- FR-017: `deadline_near` and `deadline_passed` are settled by a write that deals with the deadline, which resolves them in the same command: `entry deadline set` (moving it, with its reason), `entry deadline clear`, or finishing the entry. Otherwise by `checkpoint settle <item> --outcome on-track --note <why>` for `deadline_near`, and `--outcome still-needed --note <what happens now>` for `deadline_passed`. Each item's `settle` and `alternatives` give these as commands.
- FR-018: `session resume` and `session show` print a `Deadlines:` section listing the session's unfinished entries whose deadline is near or passed, soonest first, each with its time and `in 1d` or `passed 3h ago` (JSON `deadlines`).
- FR-019: `entry show` and `entry list` print `deadline <time>`, marked `near` or `passed` when it is. JSON entries carry `deadline_at` and `deadline_state` (`near`, `passed`, `later`, or null without a deadline; for a finished entry `met` or `missed`).

### The waiting view

- FR-020: `orcnotes waiting [--session <name>]` is a read of the workspace, or of one session. It takes `--workspace` and `--machine` as other reads do, reading another machine's read-only copy. A linked workspace ([ADR 0027](../../../docs/adr/0027-shared-workspaces.md)) is read from this machine's own database, with every linked machine's sessions, each named with its machine as other reads name it. It never writes, and no hold refuses it.
- FR-021: Its first section, `Waiting on you (<n>)`, lists every live entry in a status that needs the human, longest waiting first. Each shows its ID, title, session, how long it has waited and since when, its deadline when it has one, and the text of its human note's `## What I need from you` section, read with the same CommonMark parser as `note_shape.rs`. A note without that section, from before the shape rule, shows the command that prints the note instead (`orcnotes entry human-note <entry>`).
- FR-022: An entry has waited since the earliest time from which every one of its versions up to now has had a status that needs the human, computed from its versions in version order by each version's time written (`written_at`), never the time this machine received it, so every machine that holds the entry computes the same time. The core computes it once, for the CLI and the app.
- FR-023: Its second section, `Parked (<n>)`, lists every parked entry that isn't in the first section, soonest park end first. Each shows its ID, title, session, its park reason (`none recorded` for a park from before FR-005), its trigger with whether it has finished, its revisit time, its deadline, its next step and owner, and how long it has been parked.
- FR-024: Its third section, `Deadlines (<n>)`, lists every other unfinished entry whose deadline is near or passed, soonest first.
- FR-025: Each empty section says `none`. JSON: `{waiting_on_human: [{entry, title, session, status, waiting_since, waiting_secs, need, deadline_at, deadline_state}], parked: [{entry, title, session, parked_since, park_reason, revisit_at, wake_on, deadline_at, deadline_state, next_step, next_by}], deadlines: [{entry, title, session, deadline_at, deadline_state, next_step, next_by}]}`, `need` null when the note has no such section.
- FR-026: The skill tells the orchestrator that while any entry waits on the human, every status update, and every reply that reports progress, ends with its own "Waiting on you" section that lists each item in plain words with how long it has waited and what the person must do, never one line at the end and never left out because nothing changed; to build it from `orcnotes waiting`, pasting its list where the harness shows command output rather than retyping it; and to report parked entries and near deadlines from the same output when the user asks what is deferred.

### The desktop app

- FR-027: The app's Waiting on you shows, for each entry, how long it has waited ("Waiting 2 days"), with the exact time on hover and to assistive technology, in the person's local time zone as the app shows every time, and its deadline when it has one, in the accent when near and in the warning style when passed. Ages update live, as the rest of the app does.
- FR-028: The app's entry view shows an unfinished entry's park (until when, or until which entry finishes, linked, and its park reason) and its deadline with its state, and a finished entry's deadline as met or missed. It offers no action on either.
- FR-029: The core's reads for the app carry `waiting_since`, `deadline_at`, `deadline_state`, `parked`, `revisit_at`, `wake_on`, and `park_reason`, for this machine's work, linked workspaces, and other machines' read-only copies. The app's command list and permissions don't change.

### Storage and sync

- FR-030: One schema step adds the entry's wake trigger, park reason, and deadline, the workspace's deadline warning, and the two checkpoint item kinds with their settle outcomes `on-track` and `still-needed`. It takes the next free schema number when the phase that adds it starts: `main` is at schema 10 (registered harnesses, #205), and sync phase 6 (#206) takes 11 and 12, so it is expected to be 13; sync phase 7 also takes a number, and whichever of the two starts later takes the next one. The ADR and the tests name the number taken. The migration backs the database up first, as every migration does, and invents no park, trigger, or deadline. A version's snapshot carries `wake_on`, `park_reason`, and `deadline_at`; versions from before read them as none, so `entry diff` and `changes` report them.
- FR-031: The step adds columns to tables that already sync and adds no table. The wake trigger is a foreign key to `entries`, so workspace snapshots, read-only copies, and the undo log's set-aside of rows that name a rewound row carry it by global ID, as they carry every row reference ([ADR 0028](../../../docs/adr/0028-two-way-replay.md)). Tables rebuilt to widen a CHECK (`checkpoint_items` for the kinds and outcomes, `workspace_setting_events` for the threshold's name) keep every trigger and index they had: the global-ID triggers, the history trigger, and the received-time triggers of sync phase 6. A table the work finds it needs after all is classified in the same change, as a global-ID table or as one of the undo log's local tables (ADR 0015, ADR 0028).
- FR-032: Every new field syncs, each kind at its next body version: `entry.next`, `entry.touch`, and `entry.status` (at 2 on `main`) add `wake_on` (and `entry.next` its `reason`); `entry.add` (at 1) adds `deadline`; `workspace.set` (at 2) adds the deadline warning; and a new kind, `entry.deadline`, at 1, carries a set, move, or clear with its reason. `wake_on` names the trigger as `entry.link` names its blocker. Durations are read against the operation's time on replay, as revisit times are. `entry.unlink` keeps its body: clearing the trigger follows from replaying it. Sync phase 7 (FR-023 of `sync-service`) may move `workspace.set` first; then this track takes the version after it.
- FR-033: A workspace snapshot from the schema before is brought to the new one on arrival, one step, as every earlier step is. A build that doesn't know a body version refuses the operation as today, and stops that workspace's sync at it ([ADR 0028](../../../docs/adr/0028-two-way-replay.md)) until Orc Notes is updated.
- FR-034: **Replay.** Every new write replays through the same rules in the service's order, on every machine that applies it, its own database for a linked workspace and a read-only copy otherwise, keeping the writer's holds as facts (ADR 0028). Replay checks again only what keeps the data whole: the trigger names a live entry of the workspace other than the entry itself, the added "blocked by" link keeps every rule `entry link` keeps (`LINK_LOOP` among them), and `entry.deadline` changes an unfinished entry. A failure there becomes a sync conflict holding its session (`SYNC_CONFLICT_PENDING`), with the same short ID on every machine. The writer alone judges `WAKE_ON_FINISHED`, `REASON_REQUIRED`, `NO_CHANGE`, and that a revisit time or deadline is in the future: a park whose trigger another machine finished or deleted first applies with its park already ended, and the next checkpoint raises `blocker_finished`; a deadline change whose effect is already so applies as nothing.

## Non-Functional Requirements

- NFR-001: Strict CLI, friendly app. Every new refusal and requirement gives a command that runs as given (`patterns/actionable-refusals.md`), and no refusal blocks the command that clears it. Nothing new warns where it could refuse or require.
- NFR-002: Harness-agnostic: every guardrail goes through the CLI and the skill. No harness hook, and nothing written into an instruction file.
- NFR-003: The app stays read-only: no new command writes, and the read-only boundary tests still pass ([ADR 0007](../../../docs/adr/0007-desktop-app-read-only-boundary.md)).
- NFR-004: `task bench` still meets its targets: reads under 50 ms and writes under 100 ms on average against 1,000 entries, with `orcnotes waiting` among the timed reads, and the app's `waiting_on_you` within the desktop bench's budget.
- NFR-005: Replay is deterministic: the same operations give the same park, trigger, deadline, and versions on every machine, whatever order of arrival the service's order allows.
- NFR-006: Every test is Given/When/Then and asserts only what its name says (`docs/development/writing-tests.md`). Tests use temporary `HOME`, `ORCNOTES_DATA_DIR`, and `CLAUDE_CONFIG_DIR`, and never reach the owner's data, `~/.claude`, `~/.codex`, or `https://orc.ex3.dev`.
- NFR-007: The CLI contract only grows, apart from the new requirements of FR-005 (a reason on a park by `entry next` or `entry status`): new commands, flags, JSON fields, and error codes, pinned in the contract tests, and described in the skill in the same change. The new refusals make the next release a minor one; the track sets no version.
- NFR-008: Agents run every check, each phase's and the track's, headless and with test data, and record its evidence where the check lives; the owner runs none ([decision](../../../docs/product-decisions.md#let-agents-run-every-check-headless-never-the-owner)).

## Acceptance Criteria

- AC-001: `entry touch e12 --note "waits for the deploy" --wake-on e9` on an entry not yet blocked by e9 adds the link and parks e12; `entry show e12` prints `parked until e9 finishes` and the reason; `entry list --overdue` leaves e12 out past its staleness rule; a checkpoint raises no `next_step_stale` for it.
- AC-002: Finishing e9 ends e12's park without a version on e12; e12's next checkpoint raises `blocker_finished` naming e9; e12's staleness counts from e9's finish.
- AC-003: With `--wake-on e9 --revisit 2d`, the park ends at the revisit time if e9 hasn't finished, and the next checkpoint raises `revisit_due`.
- AC-004: `--wake-on` naming a finished entry is refused with `WAKE_ON_FINISHED` and its advice runs; a trigger that would make a loop is refused with `LINK_LOOP`; `entry next --revisit 2d` without `--reason` is refused with `REASON_REQUIRED`, and the command it gives runs.
- AC-005: `entry unlink e12 --blocked-by e9 --reason …` clears the trigger and says whether e12 is still parked.
- AC-006: `entry deadline set e12 3d` sets a deadline; moving it without `--reason` is refused with `REASON_REQUIRED`; clearing it needs `--reason`; repeating it is refused with `NO_CHANGE`.
- AC-007: Within the deadline warning, a checkpoint raises `deadline_near` beside the entry's other item, for a parked entry too, and after it `deadline_passed`; each is raised once per deadline value and settles by moving the deadline, finishing, or its outcome with a note.
- AC-008: `workspace set --deadline-warning 1d --user-said "…"` changes the window and `workspace show` prints it; without `--user-said` it exits 2.
- AC-009: `orcnotes waiting` lists an entry waiting on the human with its age and its note's "What I need from you" text, a parked entry with its reason, trigger, revisit time, and deadline, and an entry with a passed deadline; `--json` matches FR-025; `--session` limits it to one session; `--machine` reads another machine's copy.
- AC-010: The app's Waiting on you shows each entry's age and deadline, and the entry view its park and deadline, from the dev fixtures and in component tests, with no new command or permission.
- AC-011: On two machines connected to an in-process sync service, every park, trigger, unlink, deadline change, and deadline-warning change made on one replays to the same state on the other, both in a workspace both machines link and in a read-only copy; a snapshot from the schema before arrives at the new one.
- AC-012: Upgrading a database at the schema before makes a backup, adds no park or deadline, and leaves every entry's state as it was; the rebuilt tables keep every trigger and index they had.
- AC-013: The skill describes every new command, flag, field, item kind, and error code, and the "Waiting on you" section rule; the skill and contract tests pass.
- AC-014: The register holds the owner's decision of 2026-12-05, the glossary defines Wake trigger, Deadline, and Parked, and a new ADR (0029 unless another lands first) records the schema step, the derived park, the sync bodies, and their replay rules.
- AC-015: `task bench` meets its targets with `orcnotes waiting` timed.
- AC-016: In a workspace two machines link, a `--wake-on` whose added link makes a loop with the other machine's link, ordered before it by the service, becomes the same sync conflict on both machines; a park on a trigger the other machine finished first applies with its park ended and raises `blocker_finished` at the next checkpoint; an `entry deadline set` on an entry the other machine finished first becomes a sync conflict.

## Dependencies

No Cadre track dependency. The `sync-service` track is still in progress, and a Cadre dependency would wait for all of it, phase 7 included. Instead:

- Phase 1 changes no schema and no sync operation, and starts at once.
- The phase that adds the schema step and the sync bodies starts only once sync phase 6's pull request ([#206](https://github.com/Hexsis-LLC/orc-notes/pull/206), schemas 11 and 12, ADRs 0027 and 0028) has merged on `main` and `main` has been merged into this track's branch. It takes the next free schema number and body versions then, and records them.

## Additional Information

### Interaction with checkpoints, overdue entries, and the waiting view

| Entry state | Overdue / `ENTRIES_OVERDUE` | `next_step_stale` | Raised when it ends | Deadline items |
| --- | --- | --- | --- | --- |
| Parked until a revisit time | no, until then | no, until then | `revisit_due` | raised as usual |
| Parked until an entry finishes | no, while the trigger is unfinished | no | `blocker_finished` | raised as usual |
| Both | no, until the earlier ends | no | whichever ends it | raised as usual |
| Waiting on the human, not parked | by its status's rule, as today | as today | — | raised as usual |

A park never hides a deadline: `deadline_near` and `deadline_passed` are raised beside any other item, and `orcnotes waiting` shows every near or passed deadline in one of its three sections.

### Settled engineering choices (for the orchestrator's approval)

- The trigger is stored as the parked entry's reference to its trigger entry, and "parked" is derived from it and the trigger's state. Nothing writes to the parked entry when its trigger finishes, so no cross-session write and no operation is needed, and replay stays deterministic.
- `--wake-on` adds the missing "blocked by" link rather than refusing: a trigger is a blocker by definition, and a separate `entry link` is held by `ENTRIES_OVERDUE` on an overdue entry, so the refusal's advice would not run (NFR-001).
- One trigger per park keeps the park's end unambiguous; an entry waiting on two entries parks on one, and `blocker_finished` with `--outcome still-current` covers the other.
- The deadline warning is a workspace threshold changed only on the user's words, like drift and checkpoints, rather than a flag on each deadline the agent would invent.

### Open questions

1. **The deadline warning's default.** This spec proposes `2d`. A shorter window warns too late for work that takes days; a longer one raises the item early in long-running work. The orchestrator may settle it under standing rule 4, or ask the owner.
2. **The park reason (FR-005).** Requiring `--reason` on `entry next --revisit` and `entry status --revisit` is a new requirement on existing flags, under standing rule 5. Without it, the waiting view shows parks with no reason.

### References

- Issues #140 and #102; the owner's comment on #140 of 2026-12-05.
- retro-findings FR-032 to FR-038 and [ADR 0021](../../../docs/adr/0021-schema-version-7-checklists-retros-and-refusal-log.md) (revisit times, `blocker_finished`); [ADR 0019](../../../docs/adr/0019-typed-sync-operations.md) (body versions); [ADR 0024](../../../docs/adr/0024-rename-a-workspace-with-former-names.md) (snapshot migration on arrival); [ADR 0025](../../../docs/adr/0025-read-other-machines-work-and-qualify-references.md) (`--machine` reads).
- Product decisions: "Make the CLI as strict as possible for agents", "Enforce the staleness rules agents declare", "Run checkpoints for the agent and settle each item", "Add human notes to entries", "Keep the desktop app read-only for work", "Build sync to the approved plan".

## Dependent-track impact

- `sync-service` phase 6 (#206) must merge before this track's schema phase, which takes the number after its 11 and 12. Phase 7 takes a schema number and may move `workspace.set`'s body version; whichever starts later takes the next number and version. Phase 7's `--redo` with each command's own flags (its FR-023) covers `--wake-on`, `--reason`, `--deadline`, and `entry deadline`'s flags: if phase 7 lands first, this track's CLI tasks add them; if this track lands first, phase 7 includes them. Plan change for neither track now.
- `retro-findings` (ready for review): its revisit rules and `blocker_finished` are extended, not changed. A remediation there touching `revisit.rs` or `checkpoint.rs` must merge before the wake-trigger phase, or be merged into this branch.
- `workspace-delete` (completed): deleting a workspace removes the new columns with its rows; no change needed.
- `session-overview-harness` (completed): the session Overview's count of what waits on you is unchanged; `orcnotes waiting` takes no `--harness`, which only `session resume` requires. No change needed.

## Revisions

- Revision 2, 2026-12-14: brought into line with `main` after sync phases 1 to 5, registered harnesses (#205), and the coming sync phase 6 (#206). FR-030 takes the next free schema number (expected 13) rather than 10; FR-031 is new, on columns, foreign keys, rebuilt tables' triggers, and classifying any new table; FR-032 takes each kind's next body version; FR-033 brings a snapshot from the schema before; FR-034 is new, on replay in linked workspaces and copies (ADR 0028); FR-020, FR-022, FR-027, and FR-029 cover linked workspaces, times written, and the local time zone; NFR-008 has agents run every check headless; AC-011, AC-012, and AC-014 follow, and AC-016 is new. The dependency gate moves from #142 to #206 and applies only from the schema phase.

## Approval

Pending. The orchestrator approves under the owner's standing rules, in its thread, with this proposal's digest.
