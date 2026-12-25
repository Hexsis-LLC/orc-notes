# Specification: Remove old work for good

- Track: `prune-old-work`
- Type: `feature`
- Decides experiment: none
- Revision: 1
- Status: proposed

## Goal and scope

Agents clear out finished work, deleted work really goes, and a new machine fetches one full copy of each project instead of every change since the first. The owner found "more than 15,000 entries in the sync service" and wants old work pruned, by agents.

It builds the four owner decisions of 2026-12-25 in `docs/product-decisions.md`: deleted work goes after 14 days, the service forgets what a newer full copy replaces, old log lines and settled checkpoints go after 30 days, and a session is stale after 14 idle days. Rule for choices: the smallest design that is correct in ordinary use and never loses work nobody deleted. [Rare cases](#left-out) become issues.

A **full copy** is the workspace snapshot, with the machine's own share, that a machine already sends when it connects. A **stub** is what stays of a removed entry.

**Sizes on 2026-12-25** (owner's Mac, read only): 15,492 changes sent, 20 MB, about 700 more a day. A full copy is about 17 MB in about 100 operations. Of 945 entries, 778 are finished, 454 of them more than 7 days ago; the fullest sessions hold 166 and 145 of those. Three closed sessions have been idle 26 days. No log line is 30 days old yet.

## Functional Requirements

### The service forgets what a full copy replaces

- FR-001: **A new request.** A machine asks the service to drop its changes that its newer full copies replace, giving the `machine_seq` range of each copy. The service checks that every operation in the range is there, is that machine's, and is labelled with that workspace. It then deletes that machine's earlier operations of that workspace, and answers how many. Operations that name no workspace go only when the ask names a newer machine share. Any mismatch is refused and drops nothing. Asking again is safe.
- FR-002: **What the service always keeps:** every `workspace.delete`, every other machine's operations, and, at each listed machine's reported position, an empty placeholder with the same operation ID, so no machine starts again from the beginning.
- FR-003: **Harmless on deploy.** The service says in its hello that it can drop. Everything 0.6.0, 0.7.0, and 0.8.0 send and read stays as it is.
- FR-004: **Reading.** In another machine's copy, an operation that names an instruction not held yet applies without it, and no longer stops the copy. A full copy that replaces a held workspace keeps each change's arrival time, so `changes --since` doesn't show old work as new, and clears leftover parts of older copies.

### Machines send full copies

- FR-005: **When.** `orcnotes sync now` and the app send a new full copy of a workspace after a removal (FR-013), or after 2,000 changes in it since its last copy, at most once a day for each workspace. An ordinary write never does.
- FR-006: **Only when every machine can read it.** A machine sends one, and asks for the drop, only when the service offers it and every other listed machine reports a version that reads this build's copies. Until then nothing changes for anyone. `sync status` and Settings › Sync say "Old changes stay on the service until <machine> updates Orc Notes" and name the way out: update it, or remove it from the service if it's gone.
- FR-007: **Its own sent changes.** Once the service confirms, the machine empties the replaced changes in its outbox at once, and deletes the emptied rows after 30 days. Its latest full copy stays whole. If the service is later restored from a backup, the machine sends what is missing, the copy included, and asks again.

### Agents clear out finished work

- FR-008: **Many at once.** `orcnotes entry delete e12 e13 … --reason <text>` deletes all of them or, on any refusal, none, listing every entry that can't go and why. A parent and its children, or an entry and what it blocks, can go in one command in any order. `orcnotes entry list --finished-for <duration>` lists the session's entries that finished at least that long ago. Each delete is sent as today's `entry.delete`, so older machines read it.
- FR-009: **The hold.** When a checkpoint opens in a session holding 200 or more entries finished more than 7 days ago, writes are refused with `FINISHED_ENTRIES_PENDING` until fewer than 200 are left or the agent keeps them. The refusal gives the count and the exact commands: the list, the delete, and `orcnotes entry keep-finished --reason <text>`. Those commands are never held by it. Keeping adds the reason to the session's log, and asks again only after 100 more. No command changes the 200: only the owner's words do.

### Stale sessions

- FR-010: **The default.** A session is stale after 14 idle days when its workspace has no `--idle-after` rule; a rule replaces the default. `workspace show` says which applies. `--clear-idle-after` goes back to the default.
- FR-011: **Closed sessions count.** `STALE_SESSIONS` also lists closed ones that aren't deleted. For each it says to ask the user whether to delete it, then gives `orcnotes session delete <name> --user-said "<their words>" --reason <text>`, or `orcnotes session keep <name> --reason <text>`, which also serves while the user hasn't answered. A kept closed session isn't raised again unless it's reopened. Open ones are closed or kept as today.
- FR-012: **The user's words.** `session delete` requires `--user-said`, and refuses without it, telling the agent to ask first. The words are kept in the event's reason, so older machines read the same operation. Every refusal that advises `session delete` gives the new form.

### Deleted work goes for good

- FR-013: **After 14 days** a deleted entry becomes a stub: its short ID, its deletion date, and the internal keys other rows need. Its title, body, notes, versions, reasons, checklist, links, ended fog, and checkpoint items go. A deleted session loses its log, checkpoints, and events, its entries become stubs, and its name can be used again. Entries deleted alone and entries of deleted sessions follow the same rule.
- FR-014: **Old log lines and settled checkpoints** go after 30 days, but only those no newer than the session's last retro. The latest checkpoint stays, as do items about unfinished entries. Drift and instruction cadence count as before.
- FR-015: **Who removes, and when.** Each machine removes only its own work, judged only from its own database. A connected machine does it in `sync now` or the app, once FR-006 allows a full copy, and records that copy in the same transaction. A machine on no sync service does it on its first write of a day. One whose sync is paused waits until it resumes.
- FR-016: **Everywhere.** The full copy takes the work out of the service and the other machines' copies, offline ones when they return. In a linked project each machine removes only its own part, and never an entry it knows another machine's unfinished entry points at.
- FR-017: **What is seen.** `show`, `history`, `restore`, and links to a stub refuse with `ENTRY_REMOVED`: "e12 was deleted on 3 January 2026 and has been removed for good". The app says the same at a reference to it. `changes` says in one line how many entries were removed. Lists, search, and counts leave stubs out.

### Local backups

- FR-018: Orc Notes keeps the two newest backups it made of a database, and deletes any older than 30 days, once a day and after a new backup is complete ([question 1](#open-questions)). This covers names from before the rename and the backups beside copies. It never touches a file it didn't name.

## Non-Functional Requirements

- NFR-001: **Nothing nobody deleted is lost.** Only an agent's delete, older than 14 days, starts a removal of an entry or a session. Every step is one transaction or can run again.
- NFR-002: Removed text is overwritten in the database and its write-ahead log, on every machine and the service, as a workspace delete does today.
- NFR-003: No schema change, no new operation kind, and no new operation field.
- NFR-004: On a made-up database of the owner's size, removing and recording a full copy holds the database for at most 5 seconds, and an ordinary write gets no slower than measurement noise.
- NFR-005: Only a person deletes a workspace. An agent deletes a session only with the user's words.

## Acceptance Criteria

- AC-001: A service holding 15,000 made-up changes and a full copy answers the drop, and a new machine then ends with the same work as before it, fetching the copy instead of the changes.
- AC-002: Requests as 0.6.0, 0.7.0, and 0.8.0 make them get the same answers before and after the service change, with real 0.8.0 builds in temporary folders for the last. With one 0.8.0 machine listed, no full copy goes and nothing is dropped.
- AC-003: **Offline for weeks.** A machine that stopped halfway through the old changes returns after the drop and a removal, and ends equal to the writer without starting again. Its own unsent changes arrive.
- AC-004: **Service restored** from a backup made before the copy, and from one made between the copy and the drop: both end complete, and removed text is not sent again.
- AC-005: **Killed midway**, at each step of removing, copying, sending, asking, and emptying: the next run finishes, and no work is missing.
- AC-006: **Restored on day 13** while another machine is away: the entry stays on every machine after day 14 and after the other returns.
- AC-007: After a removal, a search of the raw bytes of the database, the service's database, and another machine's copy finds none of the removed text. Every other entry, version, open fog item, link, and mark reads as before, in a linked project too.
- AC-008: The commands each new refusal gives, run in order, clear it. Repeating the refused command then works.
- AC-009: The 200-entry hold, the 14-day default, the 14 and 30-day removals, and the retro limit are each tested on both sides of the limit.
- AC-010: The backups kept are the right two, none is over 30 days old, and a file Orc Notes didn't name stays.

## Dependencies

None in Cadre. `sync-service`, whose code this changes, is on `main` but still in progress, so a declared dependency would block this track.

## Experiment dependencies

None. The project has no undecided experiments.

## Approach

See `design.md`.

## Additional Information

- The benefit of FR-001 to FR-007 needs a release, and every machine on it. FR-004 must be in the first release that sends copies, or an earlier one.
- Until agents delete, the full copy is about as many bytes as the changes it replaces. The gain is about 100 operations instead of 15,492, and applying a copy is about 7 times faster (ADR 0016).

### Open questions

1. **How long may a local backup keep removed work?** (a) Keep the newest two, and none over 30 days old: *recommended, and planned*. Removed text is then gone everywhere at most 30 days later. (b) Keep the newest two whatever their age, as the design says. Then the text can stay for months, but there is always a backup.

### Left out

Each becomes an issue once this is approved, unless one exists:

- Changes of machines already removed from the service, which stay there ([#161](https://github.com/Hexsis-LLC/orc-notes/issues/161) is the nearest).
- A service restored from a backup over 30 days old. The existing refusal gives the way back: remove the machine, add it, and connect.
- A machine whose clock is far ahead, which would remove deleted work early.
- A setting for the 200, the 14 days, or the 30 days.

## Dependent-track impact

None depends on this track. `sync-service` keeps its requirements, except that the service no longer keeps every operation.

## Approval

Pending.
