# Design: Remove old work for good

- Track: `prune-old-work`
- Design revision: 1

## Approach

Reuse what exists: the snapshot a machine sends on connecting, the emptying of an operation in place, and the secure delete of `workspace.delete`. A removal is a local transaction followed by a full copy. Nothing asks another machine to delete anything, so older machines meet no new kind of change (FR-013 to FR-016, NFR-003).

## Interfaces and data flow

1. **Remove and copy in one transaction** (FR-015). Under the write lock, the machine turns due work into stubs and records the workspace's full copy and the machine share with `record_share`. Splitting the copy keeps its place in the machine's order, so every later change, such as reusing a freed session name, reaches others after it.
2. **Send**, as today.
3. **Ask**: `POST /v1/replaced` with `{copies: [{workspace, first, last}], machine: {first, last}}`, in `machine_seq`s. The service compares labels only, never content (ADR 0017). It deletes that machine's operations below `first` for that label, turns one at a listed machine's cursor into `operation.erased` in place, and finishes the owed checkpoint, all in one transaction.
4. **Empty the outbox** (FR-007). Replaced rows become erased operations with the same `machine_seq` and operation ID, so a restored service can still be filled without gaps.

The hello gains one field that says the service can drop. The gate (FR-006) compares each listed machine's version with one constant: the first release that reads this build's copies. A test ties the constant to the schema version, so a schema step fails it until someone reviews the constant.

**A stub** is the entry's own row with its text emptied, so no foreign key breaks and no schema changes. `deleted_at` stays, `updated_at` is the removal time, and it has no versions.

**Local marks.** What was kept at the hold, and which closed sessions were kept, are `sync_state` keys on the machine that judges. The hold's reason also goes into the log through the ordinary `log.add`.

## Failure handling

- **Killed:** steps 2 to 4 start from what the database says is unsent, unasked, or unemptied, and each can repeat.
- **Offline for weeks:** the placeholder keeps the machine's place, and the full copy, later in the order, replaces what it held. If its own position is past the reported one, its copies rebuild from the service. That costs time, not work.
- **Service restored:** the hello says the last `machine_seq` it holds, and the machine sends from there: emptied operations, then the whole copy. It then asks again.
- **Drop reorders instructions:** an early change that defined an instruction goes, and its replacement comes later than another machine's change that names it. FR-004 makes that harmless, which is why the gate needs FR-004 on every machine.
- **An older service** offers no drop, so the machine keeps everything and says so.

## Alternatives and decisions

- **A new operation kind for "remove" or "keep":** rejected. Older machines stop on it, and a copy also stops on an operation it would refuse, as 0.8.0 would refuse keeping a closed session.
- **Removing locally before others can follow:** rejected. A freed name reused early would stop another machine's copy. So one old machine delays removal, and `sync status` names it.
- **A new checkpoint item kind for the hold:** rejected. The kinds are fixed by the schema.
- **The service builds the copy:** rejected in the approved design.
- **Vacuuming after a removal:** not needed. Freed pages are overwritten and reused.

## Verification approach

Beyond ordinary tests: fault injection that stops the process at each step (AC-005), real 0.8.0 builds against the new service (AC-002), a raw search of the files' bytes (AC-007), and one timing run on a made-up database of the owner's size (NFR-004). All use temporary folders and a service on the same machine.
