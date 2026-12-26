# Removing old work for good, checked on 2026-12-26

This records the track-level check of `prune-old-work` (T8.1, [its 12 acceptance criteria](../../.cadre/archive/prune-old-work/spec.md#acceptance-criteria)) before a release holds it. The check found one fault, in AC-010, which is fixed. With the fix, all 12 criteria hold, some by the walk, some by tests, and most by both. [Not checked](#not-checked) lists what neither covers.

## What ran on which commit

| Part                                               | Commit                                                              |
| -------------------------------------------------- | ------------------------------------------------------------------- |
| The walk, but for its rerun below                  | `58fba6f3`, `main` with all seven phases                            |
| The rerun of the walk's backup part, after the fix | `86e2a47d`, which holds the fix `6cd397c0` and `main` at `235d21cc` |
| The old service in AC-002                          | `680b683f`, the last `main` before the service could drop anything  |
| The 0.10.0 in AC-011                               | `5d358f1a`, the last `main` before phase 5                          |
| 24 Rust test files and six of the front end's      | `58fba6f3`: 841 and 74 tests, all passed                            |
| The backup tests, core and CLI                     | `86e2a47d`: 74 tests, all passed                                    |

Between `58fba6f3` and `86e2a47d`, only the fix and [#396](https://github.com/Hexsis-LLC/orc-notes/pull/396) came in. #396 changes `orcnotes update` alone, so the rest of the walk didn't run again.

## How the walk ran

Scripts typed commands into the built `orcnotes` on temporary machines, each with its own home, data folder, and checkouts, against a built `orcnotes-sync serve` on loopback. All the work in it was made up. Machines were added and given tokens through the service's web UI. The builds of `main` were release builds with the version set to 0.10.0, the first one that may send full copies.

**Time** moved through a small library that macOS loads into a process as it starts, and that answers its clock calls with a time read from a file. It belongs to the walk and nothing of it ships. Every machine and the service shared the one clock, which only went forward. A new backup file got its own time set to that clock, since the disk uses the real one. The released 0.8.0 was signed again, ad hoc, so that macOS would load the library into it.

## The walk

The machines are `mac`, `box`, `air`, and `old`. `mac` and `box` began on the released 0.8.0.

- **Day 0.** On `mac`, the workspace `shop` held 211 entries, 210 of them finished, and three sessions, one closed. `mac` and `box` each had a part of the linked project `app`. Both connected and read each other.
- **Day 1.** `mac` updated. The update left a backup of its database and one of its copy of `box`.
- **Day 8.** A checkpoint opened, and the next write was refused with `FINISHED_ENTRIES_PENDING`, over 210 entries. A delete that named a parent with a live child and an unfinished entry gave both reasons and deleted nothing. One command then deleted 209 entries, and the refused write worked. `mac` and `box` each deleted a finished entry of its own in `app`.
- **Day 15.** A new session was refused over two stale ones, one open and one closed. A `session delete` without the user's words was refused. After the commands the refusals gave, the new session started.
- **Day 21**, 13 days after the delete, `mac` restored one of the 209.
- **Day 23.** While `box` was still on 0.8.0, nothing was removed, copied, or dropped, and `sync status` said to update `box`. Once `box` updated, each machine removed its own 15-day-old deletes and sent full copies. The service went from 249 operations to 9. A removed entry read "e2 was deleted on 15 October 2026 and has been removed for good". The entry that linked to one of them still named it as deleted, and the restored entry was whole.
- **Day 29.** The sessions deleted on day 15 were due, and waited for the week after the last full copy.
- **Day 30, and half a day.** They went, with the log lines and checkpoints over 30 days old that the retro of day 20 had followed. A line that counts toward an unfinished entry's drift stayed, and so did the checkpoint items about that entry. `log`, `checkpoint list`, `checkpoint show`, and `changes` each said what may be gone or is.
- **Day 31.** `mac`'s two backups, there the day before, had gone.
- **Day 34.** `box` came back after 10 days, and `air` joined as a new machine. 60 reads of `mac`'s work gave the same on both, except for times counted from the moment of the read and which machine was reading. Every table held as many rows. `box` and `mac` still read `app` as one project, each with only its own part removed.
- **Day 54.** `box`'s backups had gone too. A search of every file of all three machines and the service, write-ahead logs included, then found none of the removed text: titles, bodies, notes, log lines, and what the deleted sessions said.
- **Day 55.** `old`, a 0.10.0 from before removal was built, joined and read the copies. It then took a renamed status, a new session with a removed one's name, and the next checkpoint with its settlement. Nothing stopped.

The reason given for the delete is still held for the entry restored on day 21, in its history. That entry was never removed, so this is right.

## The fault

The walk found that a connect which renumbers instructions, and then a write that moves the machine's own instructions to its slot, each make a backup. When the day's look at old backups was due, that write deleted older ones right after it made its own. AC-010 says "Nothing goes right after a new backup". Only a migration counted as the day's look.

`6cd397c0` makes every backup of the database count. Migrating a linked project's copy still doesn't: a copy is made again from the service, so nothing is lost.

The backup part then ran again on `86e2a47d`, on new machines, some of them on a second service:

- A backup made by the update from 0.8.0 stayed at 29.9 days, and went at the first look past 30, on a machine with no service and beside a copy of another machine.
- With a backup 31 days old and the look due, a connect made a second and the next write a third. All three stayed, through one more write too. A day later the look kept only the newest. The two to keep were the first and the newest, and the first was over 30 days old.
- On a machine that went from 0.6.0 to 0.8.0 to `86e2a47d`, the first run on the last deleted nothing, though one backup was 33 days old. It went at the look a day later.

The second case, a connect and then a write, ran once more on `bc647336`, which holds the fixes from the review of [#397](https://github.com/Hexsis-LLC/orc-notes/pull/397), with the same result.

## The criteria, one by one

Test files are in `crates/`: `core` is `orcnotes-core/tests/`, and `cli` is `orcnotes/tests/`.

### AC-001: holds

> A service holding 15,000 made-up changes and a full copy answers the drop, and a new machine then ends with the same work as before it, fetching the copy instead of the changes.

- Test: `cli/replaced.rs`, `given_fifteen_thousand_changes_a_full_copy_replaces`.
- Walk, on a small scale: the drops on day 23, and `air` on day 34, which fetched 10 operations.

### AC-002: holds

> Requests as 0.6.0, 0.7.0, and 0.8.0 make them get the same answers before and after the service change, with real 0.8.0 builds in temporary folders for the last. With one 0.8.0 machine listed, no full copy goes and nothing is dropped.

- By hand: the released 0.6.0, 0.7.0, and 0.8.0 each ran the same commands against the service of `680b683f` and that of `58fba6f3`, and a proxy kept the 24, 42, and 42 requests with their answers. The answers were the same but for two fields: the service's version, and the new `drops_replaced`. Every command gave the same result.
- Walk: day 23, before `box` updated.
- Test: `cli/full_copies.rs`, `given_enough_changes_and_a_machine_on_0_8_0`.

### AC-003: holds

> **Offline for weeks.** A machine that stopped halfway through the old changes returns after the drop and a removal, and ends equal to the writer without starting again. Its own unsent changes arrive. The same holds when what went is log lines and checkpoints, and when the writer opened its next checkpoint after them.

- Tests: `cli/removed_everywhere.rs`, `given_a_machine_that_stopped_partway_through_work_removed_since`, and `cli/old_log_everywhere.rs`, `given_a_machine_that_stopped_partway_through_lines_removed_since`.
- Walk: `box` returned on day 34 after 10 days. It had read everything before it left, so stopping halfway is shown by the tests alone.

### AC-004: holds, by tests alone

> **Service restored** from a backup made before the copy, and from one made between the copy and the drop: both end complete, and removed text, log lines included, is not sent again.

- Tests: `cli/round_stopped.rs`, `given_a_service_restored_from_a_backup`; `cli/removed_everywhere.rs`, `given_a_service_restored_from_a_backup_after_a_removal`; and `cli/old_log_everywhere.rs`, `given_a_service_restored_from_a_backup_after_old_lines_went`.

### AC-005: holds, by tests alone

> **Killed midway**, at each step of removing, copying, sending, asking, emptying, and clearing the space: the next run finishes, and no work is missing.

- Tests: `cli/round_stopped.rs`, `given_a_round_that_is_killed`; `cli/removed_everywhere.rs`, `given_a_removal_that_is_killed`; and `cli/old_log_everywhere.rs`, `given_a_removal_of_old_lines_that_is_killed`.

### AC-006: holds

> **Restored on day 13** while another machine is away: the entry stays on every machine after day 14 and after the other returns. An unfinished entry or a session restored after old log lines went has its drift and its log as when it was deleted.

- Walk: the entry restored on day 21, 13 days after its delete, was whole on day 23, and read the same on `box` and `air` on day 34. `box` was reachable when it was restored.
- Tests: with the other machine away, `cli/removed_everywhere.rs`, `given_deleted_work_on_every_machine`. For the drift and the log, `core/old_log.rs`: `when_the_entry_was_deleted_unfinished_and_is_restored_then_its_drift_is_as_before` and `when_it_is_deleted_and_can_be_restored_then_all_of_it_stays`.

### AC-007: holds

> After a removal and its round, a search of the raw bytes of the database, the service's database, and another machine's copy, write-ahead logs included, finds none of the removed text. Every other entry, version, open fog item, link, and mark reads as before, in a linked project too.

- Walk: the search on day 54, after the backups had gone, in a linked project too. Until then only the backups held any of it, which FR-018 allows for up to 30 days. The entries that stayed read as before on days 23, 34, and 54.
- Tests: `cli/removed_everywhere.rs`, `given_work_deleted_14_days_ago_that_another_machine_holds` and `given_a_linked_project_whose_two_machines_each_deleted_work`; `cli/old_log_everywhere.rs`, `given_an_old_log_that_another_machine_holds` and `given_a_linked_project_with_one_part_whose_log_is_old`. The walk had no open fog and no merge mark, so those rest on the tests.

### AC-008: holds

> The commands each new refusal gives, run in order, clear it. Repeating the refused command then works.

- Walk: `FINISHED_ENTRIES_PENDING` on day 8, by deleting, and `STALE_SESSIONS` and the `session delete` without the user's words on day 15.
- Tests: `cli/finished_hold.rs`, `given_a_session_held_over_212_old_entries` (deleting and keeping) and `given_every_hold_on_one_session`; `cli/stale_sessions.rs`, `given_old_sessions_in_a_workspace_with_no_rule`.

### AC-009: holds

> The 200-entry hold, the 14-day default, the 14 and 30-day removals, the retro limit, and the week between a round and one that only a removal starts are each tested on both sides of the limit. For log lines and checkpoints that is a test on each side of the 30 days and of the last retro, and one for each thing FR-014 keeps.

| Limit                            | Tests on both sides                                                                                                      |
| -------------------------------- | ------------------------------------------------------------------------------------------------------------------------ |
| 200 entries, and their 7 days    | `core/finished_hold.rs`, `given_old_finished_entries_when_a_checkpoint_opens`                                            |
| Stale after 14 days              | `core/stale_sessions.rs`, `given_a_workspace_without_an_idle_after_rule`                                                 |
| 14 days, an entry                | `core/removal.rs`, `given_an_entry_deleted_just_under_14_days_ago` and `given_entries_deleted_14_days_ago`               |
| 14 days, a session               | `core/removal.rs`, `given_a_session_deleted_just_under_14_days_ago` and `given_a_session_deleted_14_days_ago`            |
| 30 days, a line and a checkpoint | `core/old_log.rs`, `given_a_line_covered_by_a_checkpoint_and_a_retro` and `given_a_settled_checkpoint_before_the_latest` |
| The last retro                   | `core/old_log.rs`, `given_a_last_retro_40_days_ago`                                                                      |
| The week                         | `core/full_copy.rs`, `given_deleted_work_due_since_a_round`                                                              |

What FR-014 keeps, each with its test, is in `core/old_log.rs`: `given_an_old_log_in_a_session_that_keeps_it`, `given_old_lines_a_checkpoint_or_an_entry_still_needs`, `given_an_unsettled_old_checkpoint`, and `given_an_old_checkpoint_with_an_item_about_an_entry`.

### AC-010: holds since the fix

> After a daily look the backups kept are the right two, in the data folder and beside each copy, and none is over 30 days old, tested on both sides of the 30 days. Nothing goes right after a new backup, in a machine's first look, in a run that migrated the database, or while a data move is unfinished. These stay: a file, a link, or a folder that isn't recognised as ours, a backup named ahead of the clock, the last whole backup of a damaged database, and the old data folder. A backup that can't be deleted makes no command fail.

- Walk: [the rerun](#the-fault), for the 30 days in both places, a new backup, the first look, and a run that migrated the database.
- Tests: `core/backups.rs` for which two, both sides of the 30 days, an unfinished data move, files that aren't ours, a name ahead of the clock, and a damaged database. `cli/backups.rs` for the copies, the old data folder, a backup that can't be deleted, and the fault, in `given_a_connect_that_backed_the_database_up_beside_a_backup_past_30_days`.

### AC-011: holds

> A 0.10.0 built before phase 5 reads a copy that holds stubs and a removed session, and later changes replay on it without a stop: a renamed status, and a new session with the removed one's name. The same holds for a copy with a gap in a session's checkpoints and one whose items partly stay: the next checkpoint opens and settles on it.

- Walk: day 55, with a build of `5d358f1a`, for all of it. That build shows a removed entry as "(removed) (deleted)" and doesn't say that a checkpoint is gone, as expected of it.
- Test, with today's build reading: `cli/old_log_everywhere.rs`, `given_a_copy_with_a_gap_in_the_checkpoints_and_one_partly_kept`.

### AC-012: holds

> With old log lines or checkpoints gone, every read FR-019 names says so, on the machine whose work it is, on another machine's copy, and in a linked project. With none old enough, none of them says anything new.

- Walk: `log`, `checkpoint list`, `checkpoint show`, and `changes` on day 30, on `air`'s copy of `mac`, and in the linked project on day 34.
- Tests: all of `cli/old_log_reads.rs`, and the app's Log tab in `log.svelte.test.ts`.

## Not checked

- The desktop app wasn't run. Its own tests cover the Log tab, a reference to a removed entry, and the worker that sends copies and removes.
- The walk ran on macOS alone. CI runs the tests on Linux and Windows too.
- The service's nightly backups: its timer didn't follow the walk's clock, so none was made. A nightly backup holds removed text until the service deletes that backup.
- No real data and no deployed service took part, so how long a removal or a copy takes on real ones isn't known from this. Phases 5 and 7 timed made-up databases of 50 and 150 MB (NFR-004), and this check didn't time them again.
- The cases the spec leaves out, under [Left out](../../.cadre/archive/prune-old-work/spec.md#left-out).
