# Design: Remove old work for good

- Track: `prune-old-work`
- Design revision: 3

## Approach

Reuse what exists: the snapshot a machine sends on connecting, the emptying of an operation in place, and the secure delete of `workspace.delete`. A removal is a local transaction followed by a full copy. Nothing asks another machine to delete anything, so older machines meet no new kind of change (FR-013 to FR-016, NFR-003).

**What each rule rests on**, in `docs/product-decisions.md`:

| Rule | The owner's decision |
| --- | --- |
| Removal after 14 days, everywhere (FR-013, FR-016) | "an entry or a session that an agent deletes stays hidden and restorable for 14 days. After that it's removed for good, on every machine and on the sync service, with its history and its reasons." |
| The service drops what a copy replaces (FR-001, FR-005) | "once a machine has sent a full copy of its work, the service may drop that machine's earlier changes the copy replaces" |
| Old log lines and checkpoints (FR-014) | Asked whether they "should go from a session still in use, the owner chose the recommended \"After 30 days\"", and "none goes that is newer than the session's last retro, so a retro still sees every line it hasn't read." |
| Two local backups (FR-018) | "Two, up to 30 days", on 2026-12-26 |
| A removal alone starts a round once a week at most (FR-015) | "Once a week", on 2026-12-26: "Less data sent. Deleted work can stay on the service and other machines up to a week longer than the 14 days." |
| Sessions go only when the owner says so (NFR-005) | "The agent asks the owner before it deletes a stale session." |
| What is left out | "don't get held up on the 1% of rare cases where things might break. We can fix that when we need to." |

## Interfaces and data flow

1. **Remove and copy in one transaction** (FR-015). Under the write lock, the machine turns due work into stubs and records the round (FR-005): the machine share and a full copy of each workspace it takes in. This happens inside `full_copy::record_due`'s transaction, which judges again under the lock what is due. Splitting the copy keeps its place in the machine's order, so every later change, such as reusing a freed session name, reaches others after it.
2. **Send**, as today.
3. **Ask**: `POST /v1/replaced` with `{copies: [{workspace, first, last}], machine: {first, last}}`, in `machine_seq`s. The service compares labels only, never content (ADR 0017). It deletes that machine's operations below `first` for that label, turns one at a listed machine's cursor into `operation.erased` in place, and finishes the owed checkpoint, all in one transaction.
4. **Empty the outbox** (FR-007). Replaced rows become erased operations with the same `machine_seq` and operation ID, so a restored service can still be filled without gaps.
5. **Clear the unused space** (NFR-002), described [below](#clearing-the-unused-space).

The hello gains one field that says the service can drop. The gate (FR-006) compares each listed machine's version with one constant: 0.10.0, the first release that reads schema 16 copies. A test ties the constant to the schema version, so a schema step fails it until someone reviews the constant.

**A stub** is the entry's own row, so no foreign key breaks and no schema changes.

- It keeps its number, global ID, session, workflow, status, `created_at`, version number, and `deleted_at`. `updated_at` becomes the removal time, which `changes` counts by.
- Its title becomes the fixed text `(removed)`. Every other text, time, and reference on the row is cleared, its parent included: an entry can't be deleted while a child is live, so no entry that stays loses its parent.
- It keeps one version, its latest, emptied: `changed` is `["removed"]`, no reason and no note, and a snapshot of the stub. That version is what marks a stub. It must stay for two reasons. A workflow change writes a version for every entry whose latest snapshot differs, so an entry with none would get a new one at each change, here and where the change replays. And blockers, parks, and deadlines read when an entry finished from its versions.
- Links with an entry that stays are kept, whichever way they're stored. A kept checkpoint item can list the titles of finished blockers, so a removed entry's title there becomes `(removed)` too.

**A removed session** is also its own row, since entries, versions, and friction name it. Its name becomes `(removed)`, which many deleted rows can share because names are unique only among sessions that aren't deleted. Its last `deleted` event stays with no reason and `{"removed":true}` as details, and marks it. `session start` and `session restore` skip marked sessions, which frees the name. Rename it before the stubs' snapshots are taken, because a snapshot holds the session's name. Friction it recorded stays with the workspace.

**Speed.** Four references to log lines and versions have no index, so each deleted row scans a table. The removal makes four partial indexes and drops them in its own transaction, so the schema stays 16 (NFR-003). `remove_rows`, which replaces another machine's copy, does the same. Measured: the removal's statements, run straight in SQLite, went from 1.6 to 0.2 seconds, and reading a new round into a copy of the 165 MB machine from 20 to 6.

**Log marks.** An entry or a checkpoint that marks a removed log line moves its mark to the last earlier line that stays in the workspace, as a workspace delete does today.

**Old log lines and checkpoints** (FR-014) go in the same transaction, in the same statements where one exists.

- **One limit per session:** the earlier of 30 days ago and its last retro's time. Only an open session of this machine's own with a retro and a checkpoint has one.
- **Items first.** An item of a settled checkpoint within the limit, but not the latest one, goes unless it's about an entry that is unfinished, stubs left out. Then a checkpoint with no item left goes. The items that stay are what stops a checkpoint from asking twice about one deadline, revisit time, or finished blocker. Numbers stay unique, because the latest checkpoint always stays.
- **Then lines** within the limit and at or below the latest checkpoint's log mark, so ones a checkpoint has covered, unless a kept item names the line or `drift::COUNTED` still counts it. The drift rule is read, not written again.
- **What tells a reader** (FR-019) is worked out from rows every copy holds: the session's retros, its start, and its close. A checkpoint that lost items has no `friction` item, which every checkpoint opens with, and the numbers missing below the latest one are the checkpoints that went.

**Local marks.** What was kept at the hold, and which closed sessions were kept, are `sync_state` keys on the machine that judges. The hold's reason also goes into the log through the ordinary `log.add`.

### Clearing the unused space

`secure_delete` overwrites deleted rows, but SQLite can leave a piece of an old row in a page it still uses. Measured: up to 3 of 2,000 texts in the machine's own file, and about 1,300 of the texts removed in another machine's copy, which is replaced without `secure_delete` today. `VACUUM` rewrites the file without them: none was left in any run.

- **Owed, then done.** The removal's transaction sets a `sync_state` key, as `checkpoint_owed` does. Replacing a workspace in another machine's copy sets it in that copy, and turns `secure_delete` on. The key is cleared after `VACUUM` and a complete `TRUNCATE` checkpoint.
- **When.** At the end of `sync now` or the app's round, once the service has confirmed and the outbox is emptied, since until then the outbox holds the removed text. That is at most once a day, once a week when only a removal starts the round, and never in an ordinary command. A machine on no service does it right after its removal, in the one write a day that removes.
- **Cost.** It holds the write lock once, and readers go on:

| Made-up file | Removing | Recording the round | Clearing the space |
| --- | --- | --- | --- |
| 86 MB, 482 entries, one session, and 6,000 log lines removed | 1.0 s | 0.5 s | 0.2 s (57 MB of data left in a 100 MB file) |
| 165 MB, 482 entries, one session, and 7,900 log lines removed | 1.4 s | 1.3 s | 0.6 s (121 MB left in a 201 MB file) |
| 86 MB, nothing removed | | | 0.5 s (73 MB of data) |
| 165 MB, nothing removed | | | 1.3 s (139 MB of data) |

  Removing and recording are one transaction, so the longest hold is about 1.5 s at the first size and 2.7 s at the second. Sending and emptying never made another writer wait over 0.5 s.
- **Another process reading:** `VACUUM` works and writes go on (2 ms). Only the checkpoint waits, for its 5 seconds, so the log stays as large as the data until the next try.
- **Another process writing for over 5 seconds:** "database is locked", nothing changes, and it stays owed.
- **Nearly full disk:** it needs free space for the data twice, once in the write-ahead log and once in the temporary folder. With 18 MB free for 57 MB of data it stopped after 0.1 s with "database or disk is full". The file was whole, the next write worked, and it stays owed. Afterwards the file is smaller than before: 100 MB became 57 MB.
- **Killed during it**, at 0.15, 0.3, and 0.45 seconds: the file was whole each time, and it runs again.

## Failure handling

- **Killed:** step 1 is one transaction, so there is either no removal or a removal with its round. Steps 2 to 5 start from what the database says is unsent, unasked, unemptied, or owed, and each can repeat.
- **Restored on day 13 while another machine is away** (AC-006): only the machine whose work it is judges, from its own rows. A copy of another machine's work is never judged, so the machine that was away can't remove it when it returns, and it replays the restore.
- **A machine off for weeks** removes nothing while it's off. Its first round after it returns removes what is due and tells the others. Until that round, its deleted work can still be restored.
- **A machine that can't record a round yet** (closed gate, paused sync, or a lasting refusal) removes nothing, so its database, the service, and the copies always agree.
- **Offline for weeks:** the placeholder keeps the machine's place, and the full copy, later in the order, replaces what it held. If its own position is past the reported one, its copies rebuild from the service. That costs time, not work.
- **Service restored:** the hello says the last `machine_seq` it holds, and the machine sends from there: emptied operations, then the whole copy. It then asks again.
- **Drop reorders instructions:** an early change that defined an instruction goes, and its replacement comes later than another machine's change that names it. FR-004 makes that harmless, which is why the gate needs FR-004 on every machine.
- **An older service** offers no drop, so the machine keeps everything and says so.

## Alternatives and decisions

- **A new operation kind for "remove" or "keep":** rejected. Older machines stop on it, and a copy also stops on an operation it would refuse, as 0.8.0 would refuse keeping a closed session.
- **Removing locally before others can follow:** rejected. A freed name reused early would stop another machine's copy. So one old machine delays removal, and `sync status` names it.
- **A new checkpoint item kind for the hold:** rejected. The kinds are fixed by the schema.
- **The service builds the copy:** rejected in the approved design.
- **Raising the gate for phase 5:** not needed. A 0.10.0 built before phase 5 read a copy with stubs in a trial. It lists them as deleted entries titled `(removed)`, and a renamed status and a new session with the freed name replayed on it without a stop. Its copy can keep traces in unused space until it updates, which the spec leaves out.
- **A stub with no versions**, as revision 1 had it: rejected, for the reasons above.
- **Recording that log lines went**, to say how many: rejected. No row has a place for it that every release reads, and the rule with its time is true without it.
- **Always keeping a session's newest lines**, so a quiet session's log is never empty: rejected. The decision's one exception is what no retro has followed, and the reads say why a log is empty.
- **Keeping a checkpoint whole while one of its items stays:** rejected. A long-lived entry would keep every checkpoint that ever asked about it, with the log lines they name.
- **Incremental vacuum, or only `secure_delete`:** rejected. Neither clears a piece left in a page still in use, and the first needs a rewrite of the file to turn on.
- **Permanent indexes instead of temporary ones:** rejected here, because they need a schema step, which would close the gate until every machine updates again.

## Verification approach

Beyond ordinary tests: fault injection that stops the process at each step (AC-005), real 0.8.0 builds against the new service (AC-002), a raw search of the files' bytes (AC-007), and one timing run on a made-up database of the owner's size (NFR-004). All use temporary folders and a service on the same machine.
