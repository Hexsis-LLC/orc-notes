# Incremental Learning: Remove old work for good

Never overwrite an earlier phase. Each phase begins by reading the learning of every declared dependency phase. A root phase reads the marked Pattern Seed section below. Parallel sibling phases do not assume or consume each other's learning.

<!-- cadre:pattern-seed:start -->
## Pattern Seed

<!-- cadre:memory:start -->
{"schemaVersion":1,"specRevision":1,"planRevision":1,"patterns":[{"path":"patterns/actionable-refusals.md","sha256":"4800e090b4116ccb21e0422830a3fb237203c38ec528437347c90e99b952b9b9"},{"path":"patterns/core-invariant-guards.md","sha256":"1ed7607a0d9b093d6b28f9b8899a113d56acf9bb17548465ae78d7b61505468d"},{"path":"patterns/scope-guards-to-the-change.md","sha256":"cc2c8f4eb6a50fcdf79bd9b59d140545563c8a26562f94bbf2d8e65820bb5db3"}]}
<!-- cadre:memory:end -->

Record every applicable pattern as {"path":"patterns/<slug>.md","sha256":"<SHA-256 of exact approved bytes>"} in the patterns array. Keep the human-readable relevance and constraints below synchronized. An empty array means no existing pattern applies, never missing research.

- Spec revision: 1
- Plan revision: 1

| Pattern | Relevance to this track | Constraints to carry forward |
| --- | --- | --- |
| `patterns/actionable-refusals.md` | `FINISHED_ENTRIES_PENDING` and `ENTRY_REMOVED` are new, and `STALE_SESSIONS`, `session delete`, and all advice to delete a session change. | Give exact commands, and test them by running them. Never hold the command that clears a refusal. Where the user must be asked, say so before the command. Don't advise restoring what was removed for good. |
| `patterns/core-invariant-guards.md` | Deleting many entries, removing for good, and freeing a session's name each change rows that existing rules guard. | Check in the core, inside the transaction, on every path. Test that a refusal changes nothing and writes no version. |
| `patterns/scope-guards-to-the-change.md` | The 200-entry hold, deleting a parent with its children, and stale closed sessions check many rows. | Judge a bulk delete by its end state. Let the clearing commands pass. Test both sides of each limit. |
<!-- cadre:pattern-seed:end -->

## Phase 1: The service can forget replaced changes

Not started.

## Phase 2: Delete many entries, and the 200-entry hold

Not started.

## Phase 3: Stale sessions

Not started.

## Phase 4: Send full copies and drop the rest

Not started.

## Phase 5: Remove for good

Not started.

## Phase 6: Two local backups

Not started.
