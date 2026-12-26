# Incremental Learning: Wake triggers, deadlines, and the waiting view

Never overwrite an earlier phase. Each phase begins by reading the learning of every declared dependency phase. A root phase reads the marked Pattern Seed section below. Parallel sibling phases do not assume or consume each other's learning.

<!-- cadre:pattern-seed:start -->
## Pattern Seed

<!-- cadre:memory:start -->
{"schemaVersion":1,"specRevision":2,"planRevision":4,"patterns":[{"path":"patterns/actionable-refusals.md","sha256":"4800e090b4116ccb21e0422830a3fb237203c38ec528437347c90e99b952b9b9"},{"path":"patterns/core-invariant-guards.md","sha256":"1ed7607a0d9b093d6b28f9b8899a113d56acf9bb17548465ae78d7b61505468d"},{"path":"patterns/scope-guards-to-the-change.md","sha256":"cc2c8f4eb6a50fcdf79bd9b59d140545563c8a26562f94bbf2d8e65820bb5db3"}]}
<!-- cadre:memory:end -->

Record every applicable pattern as {"path":"patterns/<slug>.md","sha256":"<SHA-256 of exact approved bytes>"} in the patterns array. Keep the human-readable relevance and constraints below synchronized. An empty array means no existing pattern applies, never missing research.

- Spec revision: 2
- Plan revision: 4

| Pattern | Relevance to this track | Constraints to carry forward |
| --- | --- | --- |
| `patterns/actionable-refusals.md` | `WAKE_ON_FINISHED`, `REASON_REQUIRED` on a park, `NO_CHANGE` and `INVALID_INPUT` on `entry deadline`, and the new checkpoint items' `settle` and `alternatives` are all advice an agent follows literally. | Give exact backticked commands that run as given; never let a refusal block the command that clears it (the `--wake-on` link is added in the same write because `entry link` is held by `ENTRIES_OVERDUE`); a test runs each refusal's advice. |
| `patterns/core-invariant-guards.md` | The park, its trigger, and the deadline are core rules several commands can break: `entry next`, `touch`, `status`, `workflow`, `reopen`, `unlink`, finishing by any path, workflow-level changes, and replay. | Check inside the command's transaction after the change and before its versions, on every path that changes the guarded fields, workflow-level and bulk changes included. |
| `patterns/scope-guards-to-the-change.md` | "Parked" is a derived property over an entry and its trigger, read by staleness, checkpoints, `ENTRIES_OVERDUE`, and the retro. | Compare before and after; check only the rows the change moved; let the command that resolves a hold skip it; scope any rows a refusal persists. |
<!-- cadre:pattern-seed:end -->

## Phase 1: Decisions and what waits on the human

### Inputs read

- The Pattern Seed above: `patterns/actionable-refusals.md`, `patterns/core-invariant-guards.md`, and `patterns/scope-guards-to-the-change.md`, at the hashes in its memory block. Only actionable-refusals applied here: the pre-rule note's advice is an exact command, and a CLI test runs it.
- Code read before building: `crates/orcnotes-core/src/{note_shape,entry,session,version,clock}.rs`; `crates/orcnotes/src/{cli,contract,render,context}.rs`, `commands/mod.rs`; the CLI's `tests/support`, `tests/machine_reads.rs`, `tests/contract.rs`, `tests/skill_text.rs`; `scripts/bench-cli.sh`; `skills/orcnotes/SKILL.md`.

### Task observations

- **T1.1** (`58e379a1`): the register entry "Park entries until another entry finishes, and give them deadlines", dated 2026-12-05, quoting the owner on #140 and #102 (2026-12-04), the orchestrator's settled choices, and the owner's answers of 2026-12-14 ("2 days (Recommended)", "Require --reason (Recommended)"); Changed notes on the staleness and checkpoint decisions; Parked, Wake trigger, Park reason, and Deadline in the glossary, Revisit time narrowed. The answers match FR-015 and FR-005 as proposed, so no revise was needed; the spec's Open questions section still lists them.
- **Agreement search** (revisit, deadline, due date, waiting on you, wake, parked, `--asked`, over `docs/`, `GLOSSARY.md`, `README.md`, `skills/`): `docs/product/overview.md` said "v1 has no priority, labels, or due dates", which contradicted the decision, and was amended. Agrees, describing today's behaviour: `docs/product/overview.md`'s revisit, checkpoint, and Waiting on you lines; `docs/design/desktop-app.md`; `docs/development/cli.md`; ADRs 0004, 0007, 0010, 0018, 0020, 0021 and `docs/adr/README.md`; the quiet-neutral and session-overview prototypes; `README.md`; `docs/development/writing-tests.md`; the skill. Phase 4 extends the product docs.
- **T1.2** (`5327f32f`): `waiting::read` and `waiting::waiting_since` (versions by version descending while the snapshot's `needs_human` holds, earliest `written_at`), and `note_shape::section`. 12 core tests. The plan's linked-workspace test needs ADR 0027's linked workspaces, which arrive with #206: it moves to phase 2.
- **T1.3** (`57d622fa`): `orcnotes waiting` (Read, takes `--machine`), text and JSON, `render::owner_suffix` shared with `entry_line`; 13 CLI tests including `--machine` through the in-process service and running the pre-rule note's advice; contract shape and command tree pinned; the skill's `## Waiting on you` section with FR-026's rule and three skill text tests; the bench seeds 50 entries waiting on the human and times `orcnotes waiting`. JSON items carry `owner` beyond FR-025's list, as other reads name a session's machine.
- **T1.4:** run headless with temporary folders (see the journal's verification). The bench must run alone: run beside `cargo test`, the checkpoint-opening write measured 219.5 ms; alone it was 73.7 ms and every target passed.

### For later phases

- Phase 2 adds the linked-workspace test of `waiting::read` once #206 is on `main`.
- Phase 4 adds `parked` and `deadlines` to `waiting::Waiting`, and `deadline_at` and `deadline_state` to `WaitingItem`; the contract shape and the skill section grow with them.
- The CLI prints times as RFC 3339 in UTC, as revisit times are; only the app shows the local time zone (FR-027).

### Review round 1 of #221 (`f1540bf9`)

Round 1 at `c097abcd` found 0 High, 2 Medium, 5 Low; all seven are fixed in `f1540bf9`, a product commit after P1's completion. Earlier tracks fixed PR review findings the same way (session-overview-harness's `5795a445`, `4e828798`), and no Cadre operation was needed: nothing in the spec or plan changes.

- The register entry quotes #102 in full and records the owner's answer of 2026-12-14, "Keep --reason required", with how `--reason` (why the agent parks) differs from the rejected `--asked` (how it asked the person).
- The core waiting-since test now has a later version while the entry still needs the human; returning the newest version's time fails it (checked by mutation). Tests find items by entry ID.
- `has_human_note` is in `waiting_on_human`'s JSON, the contract, and the skill.
- The glossary's Park reason lasts until the park is cleared, and a Wake trigger's park ends when it finishes or is deleted. In the register, "parked", never "deferred", outside the owner's quote. The spec's "deferred" (its goal and scope, and FR-026) means the user's view of what waits, and phase 4's skill text for FR-026 says "parked", since the glossary lists "deferred" under Avoid. The overview says deadlines are being built; T4.3 describes them.
- Plan task markers stay `[ ]` until `execution_finish` renders them, as on earlier tracks.

## Phase 2: Schema step and wake triggers

### Task observations

- **T2.1** (`7ebb5d50`): #206 was on `main` (259d3c97, merged here). Schema 13 was free (sync phase 6 took 11 and 12), so no revise was needed; ADR 0029 records the columns, the two rebuilt tables, the derived park, the body versions (entry.next, entry.touch and entry.status at 3, written only with the new fields) and the replay rechecks.
- **T2.2** (`d9c97465`): `park.rs` derives the park from the revisit time and the trigger's finish (`blocker_finished_at!`, moved there); `counts_from` is the latest of the last check, the passed revisit time, and the trigger's finish. A trigger counts for `blocker_finished` even when the park was written after it finished, which covers a replayed park over a trigger another machine finished first. `trigger` is a SQL keyword: the alias is `is_trigger`.
- **T2.3** (`d4fae501`): replay skips the writer-only checks (`REASON_REQUIRED`, `WAKE_ON_FINISHED`) through `ParkGiven.replaying`; `LINK_SELF`, `ENTRY_NOT_FOUND` and `LINK_LOOP` still apply and become a sync conflict, which `sync settle --redo` (already on `main`) applies once the loop is gone. A body at a version this build doesn't read, in a linked workspace, is logged as a conflict and reported under `ignored` by `sync now`; it doesn't stop the workspace, unlike FR-033's wording, flagged to the orchestrator.
- **T2.4** (`1ab25402`): `REASON_REQUIRED` lives in `park::resolve`, so every writer path refuses a park without a reason, and existing CLI tests that park now pass `--reason`. `entry next`'s advice keeps `--next-step <text> --next-by <owner>` placeholders like the rest of next-step advice. The phase 1 linked-workspace test of `waiting` had already landed in `da055b30`.
- The two groups share `commands/entry.rs`: wake-sync carries only the flag passthrough, wake-cli the output notes, each commit tested alone.
- **T2.5:** headless with temporary folders, in IST: main's binary (schema 12) wrote a database that this branch migrated to 13 with `orcnotes.db.backup-v12-…`, entries unchanged and no park, trigger or deadline invented; park, finish the trigger, `blocker_finished` at the next checkpoint and its advice settled it; `REASON_REQUIRED` and `WAKE_ON_FINISHED` advice run as written. Replay ran on in-process machines only (linked workspace, the box's and the PC's copies), through the tests.

### Review rounds of #228

Three rounds on #228 (round 3 at `e33723ba`: 0 High, 0 Medium, 2 Low) were fixed as product commits after the groups, test first, with no Cadre operation: nothing in the spec or plan changed.

- A park counts from the trigger's version it was written against (`entries.wake_on_version`, and per version `entry_versions.wake_on_version`, both schema 13), so a trigger reopened after it finished doesn't park the entry again, and the retro counts each past park from its own version. The operation names that version by the operation that wrote it (`wake_since`), since rewinds renumber versions; ADR 0029 records both.
- A change into the status the entry is in moves nothing, so a live write refuses to park it there and names `entry next`; replayed after another machine moved the entry there, the write applies its park, next step and reason whenever they change anything (M2, L7).
- `entry next --reason` without a park is refused, except on replay.
- #232's atomic replay unit covers these paths: a replayed park that diverges from its operation leaves no park, row, or undo log (probe at `0480ea50`).

## Phase 3: Deadlines

### Task observations

- **T3.1** (`135362aa`): `deadline.rs` checks ownership and the current next step, then refuses a finished entry. The time is resolved through `revisit::resolve_as` with `Named::Deadline`. A deadline write records a version but doesn't restart the last check. A version that changes only `deadline_at` doesn't count toward `next_step_stale`, as with the checklist (FR-111). ADR 0029 records this since review round 1, L4.
- **T3.2** (`b3d7fcc8`): no replay shortcut is needed for `NO_CHANGE`: `operations::verdict` already applies such a refusal as nothing and logs `noop`. Replay skips only `REASON_REQUIRED` and the future-time check, through `Given.replaying`. `replay.rs`'s instruction cadence went from every:50 to every:100, since the added writes made it due mid-scenario.
- **T3.3** (`c42d9602`): `render::deadline_marker` prints the deadline with how far off it is. `sync settle --redo` carries no new flags, since sync phase 7 hadn't landed.
- The three groups were split by file, with minimal compile pieces in the earlier commits, and each commit was tested alone.
- **T3.4:** headless with temporary folders and stored times moved instead of sleeps. Replay ran on in-process machines only, through the tests. Under heavy machine load, `replay.rs`'s 10s catch-up timing test can flake; it passed when rerun.

### Review round 1 of #236

0 High, 0 Medium, 6 Low, fixed as product commits after the groups, with no Cadre operation:

- A duration past year 9999 in `--revisit` or `--deadline` panicked: `resolve_as` now uses `checked_add` and refuses it.
- A deadline warning is capped at 3650d.
- The finished-entry advice names the acting session.
- Pins cover the new body versions.

#233 (`entry.next` v4, schema 14) and #234 (`session.resume` v2) were merged in; each side's `body_version` arms were kept.

## Phase 4: The whole waiting view

### Task observations

- **T4.1** (`7ca043f4`): `waiting::read` puts each entry in one section: waiting on the human, then parked, then near or passed deadlines. Parked items sort by revisit time, with trigger-only parks last. Parked and deadline items carry `owner`, as waiting items do.
- **T4.2** (`1f4dc107`): blank lines separate the sections, and an empty one reads `<heading> (0): none`. The contract's existing `waiting` fixture has nothing parked or near a deadline, so a second recorded environment pins the item shapes.
- **T4.3** (`7594549f`): the overview uses the glossary's Park reason, Revisit time, Wake trigger, Parked and Deadline. `cli.md`'s try-out steps were unchanged.
- **Bench:** at a load average of 72, the bench missed only "log add opening a checkpoint" (130 ms against 100 ms), a write that doesn't read `waiting.rs`. It passed when rerun.

### `parked_since`, over three review rounds of #241

- How long an entry has been parked counts from the start of its unbroken park, not its identical park. Walking back while the revisit time, trigger and reason stayed equal reset the age on an unlink, or on a re-park with a recomputed `--revisit 3d` (round 1, M).
- A version's park holds at a time only while all of these are true:
  - it has a revisit time or a trigger;
  - its revisit time, if any, is after that time;
  - its trigger, if any, hadn't finished or been deleted by then.
- That matches `ParkTimes::is_parked` and FR-001's "whichever comes first" (round 2, M1). A trigger's end is read per version, as `wake_ended_at!` reads it: the first `done` version after that version's `wake_on_version`, or the trigger's deletion (round 2, M2; the bound is pinned since round 3). It still misses a trigger deleted and since restored, as `wake_ended_at` does.
- The walk also stops at a version whose snapshot is deleted (round 2, L1).
- Tests for the restart cases pass on older code by design, so each was shown to fail by removing the check it guards from the fix.
- #239 changed what versions name in `changed`. The walk reads only snapshots, `written_at` and `wake_on_version`, so it was unaffected.

### Headless verification

- `--machine` was checked against `orcnotes-sync serve` on loopback with a temporary data folder. Connect tokens came from its web form, through a cookie jar and the form's CSRF field.
- `task check` can fail on `orcnotes-sync-client`'s 1.5s budget test by milliseconds, as it did at 7657f7d2 (1.508s); the next run passed.

## Phase 5: The desktop app

### Task observations

- **T5.1** (`ba37652f`): the entry and waiting reads already carried the six park and deadline fields through `EntrySummary`. Only `waiting_since` was new, added in the core's `overview::waiting_on_you` as a `WaitingEntry` that flattens the summary, so copies carry it too. `waiting_on_you` benches at 1.6 ms.
- **T5.2** (`58943b7a`): `WaitedFor.svelte` and `Deadline.svelte` read the app's 30-second clock. The deadline's state comes from the core, which alone knows the workspace's warning; the front end only turns near or later into passed once it passes. The layout suite caught Waiting on you's longer meta line sticking out at narrow widths before the first push.

### Review round 1 of #244

0 High, 0 Medium, 4 Low, fixed at `279e208a` as a product commit after the groups:

- a trigger-only park (e15) in the fixtures, with a component test;
- fake-timer tests for the live deadline and age, shown to fail with `now()` swapped for `Date.now()`;
- Copy link kept on the title's line below 720 px of item width, through a container query, with a layout test;
- the design doc's 30-second tick and fixture names.

### Headless verification

- Under a temporary HOME, Playwright finds no browsers; `PLAYWRIGHT_BROWSERS_PATH` points at the installed ones, only to run them.
- A screenshot script that starts `vite dev` through `pnpm` must stop the whole process group (`detached: true`, then kill `-pid`). Killing only `pnpm` leaves Vite running, and Vite's per-project lock then refuses the next dev server, the layout suite's included.
- The owner reviewed the look on Glass Page from the shots, version 2, and approved it with no comments.

## Phase 6: Track-level verification

### What ran

At `5161febc` (main after #244), all headless with temporary data:

- A CLI walk of AC-001 to AC-009, AC-011 and AC-016: 65 checks. It covers two machines on a loopback sync service, a linked workspace and a read-only copy, with clocks shifted by moving stored times.
- AC-012 through the CLI: data written by the build from before schema 13 (`259d3c97`), then opened by this build.
- AC-011's old-schema snapshot through the CLI: the same old build shares a workspace, and this build reads it as a copy.
- Every step of `task check`, then `task bench`.
- Headless screenshots over the dev fixtures.

No product change was needed.

### Observations

- In a linked workspace and in a machine's own workspace once it syncs, entry numbers aren't 1, 2, 3: each machine numbers from its own block. A script finds an entry by its title, never by a guessed number.
- `--workspace` is refused inside a repository, so a machine's commands on a workspace outside any repository run from a folder outside every repository.
- zsh doesn't split an unquoted `${2:+--workspace $2}` into two words. Write `${2:+--workspace} ${2:-}`.
- `sync settle` takes no `--session`: it acts in the session the conflict holds.
- To order one machine's write after another's, mark its last send failed in `sync_state` (`send_failed_at`, now), so its writes queue until `sync now`, as the suites' `log_queued` does.
- A comparison of two reads must fail when both are empty, or two failed reads pass as equal.
- An upgrade from schema 12 now goes through agent-friction's schema 14 as well. The backup is named `orcnotes.db.backup-v12-<time>`, and every one of the 93 triggers and indexes keeps its SQL.

## Phase 7: Review remediation 1, the retro's overdue time and the app's clock

### Task observations

- **T7.1** (`987f054b`): the retro shares `park::ParkTimes` with checkpoints. `is_parked_at` and `counts_from_at` judge a past moment, and private helpers hold the one rule. The live `is_parked` and `counts_from` keep counting any recorded trigger finish, even one ahead of the local clock. The retro cuts each version span at the revisit time and the trigger's finish, and judges each piece at its start.
- **T7.2** (`a4c13eb0`): the core computes when a deadline turns near (`deadline::near_at`), since it alone knows the workspace's warning. Only the app's reads carry it, as `deadline_near_at`, so the CLI's pinned JSON contract is unchanged. The front end compares it, and a park's revisit time, with its 30-second clock.

### Review round 1 of #250

0 High, 0 Medium, 1 Low. The rewritten `ongoing` flag had a test only for an entry that was never parked. 4b63afdc adds one for the parked case. It passes on the fix, so a mutation that forced the flag to false showed it can fail.

### Records and verification

- Cadre gives each task in a phase its own commit unless they share a commit group. A pull-request task recorded at the last product task's commit is refused, so it records the pull request's head.
- Under a whole-second rule, an entry whose trigger finished exactly one rule ago turns overdue again at the read's own moment. The retro, comparing to the millisecond, calls it ongoing, while `entry list --overdue` lists only an entry more than 0s overdue. A check of both reads stays away from that instant.
- A verification script's own data can add overdue time. An entry added three hours before it finished, under a one-hour rule, is overdue itself. Age the trigger's versions together.

## Phase 8: Track-level verification after review remediation 1

### What ran

At `27a74a2e` (main after #250), all headless with temporary data: Phase 6's CLI walk, upgrade and snapshot scripts, Phase 7's BUG-001 script, BUG-002's fake-timer tests, every step of `task check`, `task bench`, and headless screenshots. The scripts were Phase 6's and Phase 7's, with only their evidence folder changed, and every check passed. No product change was needed.

### Observations

- Phase 6's scripts carried over unchanged. Nothing merged since then changed the schema or the CLI's park, trigger and deadline commands, so a later verification can run them again before writing anything new.
- A summary step that counts `FAIL` lines with `grep -c` exits 1 when there are none. Read a script's own result line, not the exit status of the summary pipeline.

## Phase 9: Review remediation 2, the retro's last check

### Task observations

- **T9.1** (`da3e7b89`): the retro carries an entry's last check across versions that aren't one and passes it to `ParkTimes` in place of the version's time. `retro::checks` tells them apart by their changed fields, with no schema change. A version isn't a check when it names only links, the deadline, and the trigger and reason a removed "blocked by" link clears, names a link or the deadline, and either doesn't name `wake_on` or leaves no trigger. So a deadline write on an entry parked on a trigger isn't a check. A park written by a check adds the trigger's link but names `wake_on` and leaves a trigger, and `entry touch` names `touched`, so both still count as checks.
- A workflow-wide change names the same fields as an entry's own status change, so the retro still counts it as a check, as it did before this track. Telling them apart needs a stored per-version fact, a schema change: #255 tracks it, with the orchestrator's agreement to leave it out of this fix.
- Of the two guard tests, the park cleared with the next step the entry has passes on the code before the fix by design. The park written that way and later unlinked also reproduces the unlink bug, so it fails there too (round 1 of #254, L1): six of the seven tests T9.1 added fail before the fix. Each guard test was shown to fail by removing the condition it guards from `checks`.
- After an unlink, the retro gives the time since the unlink, and `entry list --overdue` gives how long ago the rule ran out, counted from the last check. Review 2's "agree with `staleness::list_overdue`" means the same span the session was held overdue and the same ongoing flag, as the orchestrator read it: FR-010 keeps a parked entry from ever being overdue, the retro's overdue time included, so the held span starts at the unlink.

### Verification

- At the PR's head, headless with temporary data: a CLI script of review 2's deadline and unlink reproductions and a plain link write (8 checks), Phase 7's BUG-001 script (9 checks), BUG-002's fake-timer tests (48) and its desktop tests (2).
- A zsh glob such as `--include=*.rs` inside `$(...)` fails with "no matches found" and leaves the variable empty, so a filtered `cargo test` silently runs the whole crate. Quote the glob.
- Review round 1 of #254 at `ab1a2d10`: 0 High, 0 Medium, 2 Low, fixed at `051336e4` with probe P2's test (a deadline write on a parked entry keeps the trigger and isn't a check). The round also found #256, outside this fix.
- Through the CLI, `ENTRIES_OVERDUE` refuses an unlink once the entry is overdue, so a reproduction of an unlink's effect on the overdue count unlinks before the entry turns overdue.

## Phase 10: Track-level verification after review remediation 2

### What ran

At `0ba4e84c` (main after #254), all headless with temporary data, every check passed and no product change was needed:
- Phase 8's CLI walk, upgrade, snapshot and BUG-001 scripts;
- Phase 9's review-2 script;
- BUG-002's fake-timer tests;
- every step of `task check`, then `task bench`;
- headless screenshots.

The scripts changed only their evidence folder.

### Observations

- Phase 9 changed only the retro, so the earlier scripts carried over again unchanged, and the review-2 script joined them as written.
- The CLI scripts, the Vitest subset and the screenshots ran during `task check`'s app steps and finished half an hour before its bench step. The bench still ran alone and met every target.
