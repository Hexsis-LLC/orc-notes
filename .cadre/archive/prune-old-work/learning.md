# Incremental Learning: Remove old work for good

Never overwrite an earlier phase. Each phase begins by reading the learning of every declared dependency phase. A root phase reads the marked Pattern Seed section below. Parallel sibling phases do not assume or consume each other's learning.

<!-- cadre:pattern-seed:start -->
## Pattern Seed

<!-- cadre:memory:start -->
{"schemaVersion":1,"specRevision":4,"planRevision":4,"patterns":[{"path":"patterns/actionable-refusals.md","sha256":"4800e090b4116ccb21e0422830a3fb237203c38ec528437347c90e99b952b9b9"},{"path":"patterns/core-invariant-guards.md","sha256":"1ed7607a0d9b093d6b28f9b8899a113d56acf9bb17548465ae78d7b61505468d"},{"path":"patterns/scope-guards-to-the-change.md","sha256":"cc2c8f4eb6a50fcdf79bd9b59d140545563c8a26562f94bbf2d8e65820bb5db3"}]}
<!-- cadre:memory:end -->

Record every applicable pattern as {"path":"patterns/<slug>.md","sha256":"<SHA-256 of exact approved bytes>"} in the patterns array. Keep the human-readable relevance and constraints below synchronized. An empty array means no existing pattern applies, never missing research.

- Spec revision: 4
- Plan revision: 4

| Pattern | Relevance to this track | Constraints to carry forward |
| --- | --- | --- |
| `patterns/actionable-refusals.md` | `FINISHED_ENTRIES_PENDING` and `ENTRY_REMOVED` are new, and `STALE_SESSIONS`, `session delete`, and all advice to delete a session change. | Give exact commands, and test them by running them. Never hold the command that clears a refusal. Where the user must be asked, say so before the command. Don't advise restoring what was removed for good, and don't let `session start` point at a removed session. `checkpoint show` says that one was removed, and the list it points at says the same. |
| `patterns/core-invariant-guards.md` | Deleting many entries, removing for good, and freeing a session's name each change rows that existing rules guard. | Check in the core, inside the transaction, on every path. Test that a refusal changes nothing and writes no version. What keeps a log line reads the drift and checkpoint rules themselves, so the two can't differ. |
| `patterns/scope-guards-to-the-change.md` | The 200-entry hold, deleting a parent with its children, and stale closed sessions check many rows. | Judge a bulk delete by its end state. Let the clearing commands pass. Test both sides of each limit. |
<!-- cadre:pattern-seed:end -->

## Phase 1: The service can forget replaced changes

Completed. Dropping rows isn't enough: the service also needed `VACUUM`, because secure delete left pieces of old rows in pages still in use. Some kinds a machine share doesn't carry, such as `machine.add`, must never be dropped.

## Phase 2: Delete many entries, and the 200-entry hold

Completed. A bulk delete is judged by its end state, so an entry can't be deleted while a live child or an unfinished entry it blocks stays. Phase 5 relies on that: an entry that stays never has a removed parent.

## Phase 3: Stale sessions

Completed. The user's words travel inside the event's reason, so older machines read the same operation.

## Phase 4: Send full copies and drop the rest

Completed. A round takes in more than the workspace that is due, because an ask that names the machine share drops global changes other workspaces' copies must hold. A copy newer than a machine's schema stops that machine, so the gate is a release, judged at one schema.

## Phase 5: Remove deleted work for good

Completed. Removed text sits in more places than the removed rows: a removed session's name was also in the events of fog that moved out, in instructions' history, and in the refusal log. A search of the raw bytes of every file finds what a list of tables misses. A removal has to wait for a share that is still unsent, or it empties what another machine hasn't read yet. For phase 7: deleting log lines scans four tables without an index.

## Phase 6: Two local backups

Completed. A file's name and age don't say whose backup it is: a database made anew beside older backups would count them as its own and delete the only way back to the old data, so a database now records when it was made. A debug build deletes backups only in a temporary folder, so no trial can reach real ones. For phase 7: the daily removal and the backups' look both follow a committed write, so a read never changes anything.

## Phase 7: Old log lines and settled checkpoints

Completed. Nothing records that a log line or a checkpoint went, so each read says the rule instead, and only when it reaches back to a time from which some may be gone. Age and the last retro don't decide alone: a line that an unfinished entry's drift, a kept checkpoint item, or the next checkpoint still needs stays, or a later count changes without a word. The track's check then found that only a migration counted as the day's look at old backups, and every other backup did not. A rule about an event belongs where the event happens, as `Store::back_up` now does, and not in one of its callers.
