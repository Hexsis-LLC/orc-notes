# Specification: Remove old work for good

- Track: `prune-old-work`
- Type: `feature`
- Decides experiment: none
- Revision: 4
- Status: proposed

## Goal and scope

Agents clear out finished work, deleted work really goes, and a new machine fetches one full copy of each project instead of every change since the first. The owner found "more than 15,000 entries in the sync service" and wants old work pruned, by agents.

It builds the four owner decisions of 2026-12-25 in `docs/product-decisions.md`: deleted work goes after 14 days, the service forgets what a newer full copy replaces, old log lines and settled checkpoints go after 30 days, and a session is stale after 14 idle days. It also builds the owner's two answers of 2026-12-26: how long a local backup stays (FR-018), and how often a removal alone may send a full copy (FR-015). Rule for choices: the smallest design that is correct in ordinary use and never loses work nobody deleted. [Rare cases](#left-out) become issues.

A **full copy** is the workspace snapshot, with the machine's own share, that a machine already sends when it connects. A **stub** is what stays of a removed entry. A **round** is the full copies a machine records at one time, with its machine share.

**Sizes on 2026-12-25** (owner's Mac, read only): 15,492 changes sent, 20 MB, about 700 more a day. A full copy is about 17 MB in about 100 operations. Of 945 entries, 778 are finished, 454 of them more than 7 days ago; the fullest sessions hold 166 and 145 of those. Three closed sessions have been idle 26 days. No log line is 30 days old yet.

## Functional Requirements

### The service forgets what a full copy replaces

- FR-001: **A new request.** A machine asks the service to drop its changes that its newer full copies replace, giving the `machine_seq` range of each copy. The service checks that every operation in the range is there, is that machine's, and is labelled with that workspace. It then deletes that machine's earlier operations of that workspace, and answers how many. Operations that name no workspace go only when the ask names a newer machine share. Any mismatch is refused and drops nothing. Asking again is safe.
- FR-002: **What the service always keeps:** every other machine's operations, and of the asking machine's own: every `workspace.delete`, every `machine.add`, and any other kind a machine share doesn't carry. An `operation.erased` placeholder with the same operation ID stays at each listed machine's reported position, so no machine starts again from the beginning, and at a workspace's first operation when dropping it would make another machine look like the first to send it. After a drop the service runs `VACUUM`, outside the drop's transaction and before it truncates its write-ahead log.
- FR-003: **Harmless on deploy.** The service says in its hello that it can drop. Everything 0.6.0, 0.7.0, and 0.8.0 send and read stays as it is.
- FR-004: **Reading.** In another machine's copy, an operation that names an instruction not held yet applies without it, and no longer stops the copy. A full copy that replaces a held workspace keeps each change's arrival time, so `changes --since` doesn't show old work as new, and clears leftover parts of older copies.

### Machines send full copies

- FR-005: **When.** `orcnotes sync now` and the app record a round after a removal (FR-013, FR-014), or once a workspace has 2,000 of the machine's own changes since its last copy. A round copies the machine share and:
  - each workspace something was removed from;
  - each with 200 or more changes since its last copy;
  - each whose sessions changed something global since its last copy, since an ask that names the machine share drops those changes too;
  - one made with `init --from` a workspace the round copies.

  At most one round is recorded a day, and one that only a removal starts at most once a week (FR-015). An ordinary write never records one. The ask names the share and the latest copy of every workspace still here, and waits while a workspace delete is unsent. An ask with no answer is sent again. A refused ask gives a new round a day later. A refusal no new round can cure, one that names a workspace gone from this machine, waits until a workspace has 2,000 more changes.
- FR-006: **Only when every machine can read it.** A machine records a round, and asks for the drop, only when the service says it can drop and every other listed machine has reported 0.10.0 or later. 0.10.0 is the first release that reads schema 16 copies; 0.9.0 and older stop at a copy newer than their schema. It reads a copy that holds stubs as well, so phase 5 doesn't raise the gate. Until then nothing changes for anyone. `sync status` and Settings › Sync say "Old changes stay on the service until <machine> updates Orc Notes" and name the way out: update it, or remove it from the service if it's gone.
- FR-007: **Its own sent changes.** Once the service confirms, the machine empties the replaced changes in its outbox at once, and deletes the emptied rows after 30 days. Its latest full copy stays whole. If the service is later restored from a backup, the machine sends what is missing, the copy included, and asks again.

### Agents clear out finished work

- FR-008: **Many at once.** `orcnotes entry delete e12 e13 … --reason <text>` deletes all of them or, on any refusal, none, listing every entry that can't go and why. A parent and its children, or an entry and what it blocks, can go in one command in any order. `orcnotes entry list --finished-for <duration>` lists the session's entries that finished at least that long ago. Each delete is sent as today's `entry.delete`, so older machines read it.
- FR-009: **The hold.** When a checkpoint opens in a session holding 200 or more entries finished more than 7 days ago, writes are refused with `FINISHED_ENTRIES_PENDING` until fewer than 200 are left or the agent keeps them. The refusal gives the count and the exact commands: the list, the delete, and `orcnotes entry keep-finished --reason <text>`. Those commands are never held by it. Keeping adds the reason to the session's log, and asks again only after 100 more. No command changes the 200: only the owner's words do.

### Stale sessions

- FR-010: **The default.** A session is stale after 14 idle days when its workspace has no `--idle-after` rule; a rule replaces the default. `workspace show` says which applies. `--clear-idle-after` goes back to the default.
- FR-011: **Closed sessions count.** `STALE_SESSIONS` also lists closed ones that aren't deleted. For each it says to ask the user whether to delete it, then gives `orcnotes session delete <name> --user-said "<their words>" --reason <text>`, or `orcnotes session keep <name> --reason <text>`, which also serves while the user hasn't answered. A kept closed session isn't raised again unless it's reopened. Open ones are closed or kept as today.
- FR-012: **The user's words.** `session delete` requires `--user-said`, and refuses without it, telling the agent to ask first. The words are kept in the event's reason, so older machines read the same operation. Every refusal that advises `session delete` gives the new form.

### Deleted work goes for good

- FR-013: **After 14 days** a deleted entry becomes a stub: its short ID, its deletion date, its workflow and status, and the internal keys other rows need. Its title, body, notes, next step, park, deadline, versions, reasons, checklist, ended fog, and settled checkpoint items go, and so do its links to other removed entries. A link to an entry that stays is kept, so that entry reads as before.

  A deleted session loses its log, checkpoints, retros, fog, events, and acknowledgements. Its entries become stubs, and its name can be used again. Entries deleted alone and entries of deleted sessions follow the same rule. What was deleted can be restored for at least 14 days, and until the removal runs, which on a machine with a sync service can be up to a week later (FR-015).
- FR-014: **Old log lines and settled checkpoints** go from an open session after 30 days, but only those no newer than its last retro. A line's age counts from when it was written and a checkpoint's from when it was settled, and both are compared with the time the last retro was recorded. A session with no retro keeps them all. So does a closed one, until it's deleted. A deleted one follows FR-013 alone, so a restore brings its whole log back. These stay:
  - the session's latest checkpoint, and any that isn't settled;
  - items about an entry that is unfinished, or was when it was deleted and can still be restored;
  - a log line that a kept item names;
  - a log line that still counts toward such an entry's drift;
  - a log line no checkpoint has covered yet, since the next one still asks what it promised.

  A checkpoint goes once none of its items is left. Drift, the cadences of instructions and checkpoints, friction counts, and a retro's report since the last one read as before.
- FR-015: **Who removes, and when.** Each machine removes only its own work, judged only from its own database. A connected machine does it in `sync now` or the app, once FR-006 allows a round, and records that round in the same transaction. A removal alone, whatever it removes, starts a round at most once a week, counted from the last round of any kind: the owner chose "Once a week" for how often a machine may send a full copy only to remove old work. A round that starts for another reason removes what is due then. A machine on no sync service sends nothing, so it removes once a day, after a session write has committed, and only when something is due. One whose sync is paused waits until it resumes, and one the service refuses for good (FR-005) waits with its round.
- FR-016: **Everywhere.** The full copy takes the work out of the service and the other machines' copies, offline ones when they return. In a linked project each machine removes only its own part. Entries can't link across parts, and a merge mark already stops counting an entry when it's deleted, so a removal needs no check of the other parts.
- FR-017: **What is seen.** `show`, `history`, `restore`, and links to a stub refuse with `ENTRY_REMOVED`: "e12 was deleted on 3 January 2026 and has been removed for good". The app says the same at a reference to it. An entry that stays and links to a stub names it as deleted, as today. `changes` says in one line how many entries were removed. Lists, `--deleted` included, search, and counts leave stubs out. A removed session reads as one that never existed.
- FR-019: **What is seen of an old log.** Nothing records that a log line or a checkpoint went, so the reads say the rule, and only where they reach back to a time from which some may be gone. For a session with a retro that time is the earlier of its last retro and 30 days ago, or 30 days before it was closed; one that started after that time can't have lost any. Another machine's copy is judged the same way, from the copy itself.
  - **The app's Log tab** ends with "Older lines may have been removed. A line goes after 30 days, once a retro has followed it." An empty log says it in place of "This session hasn't logged anything yet."
  - **`log`, `session show`, and `session resume`** say the same with the time, `log --since` too when it starts before then, and their JSON gives the time as `removed_before`.
  - **`retro --since` and `changes --since`** say it of checkpoints when they start before then, with the same field, since their counts can then be too low.
  - **`checkpoint show c3`** says that c3 was removed, not that it never existed. For one of which only some items stay, it says that the others were removed. `checkpoint list` says how many are gone.
  - **`link`** still counts a workspace as holding work when a session in it has a retro, even with no log line left.

### Local backups

- FR-018: **Two at most, none over 30 days.** Orc Notes keeps two of the backups it made of a database, and deletes one that is over 30 days old even when it's one of the two. The owner decided it on 2026-12-26: "Two, up to 30 days". Each machine's copy has its own two.
  - **Which two**, by the time in the name: first the newest made before a schema migration (`v<N>`), the one that lets an older release open the data again. Second the newest with another label or another version, or else the next newest.
  - **When:** in a daily look alone, never right after a new backup. The first look on a machine deletes nothing and only marks the day, and a run that migrated the database doesn't look, so nothing goes in the first run after such an update. The look follows a command's committed write, with or without a sync service, and ends `sync now` and the app's round. It waits while a migration or a data move is unfinished, and skips a copy that is being applied or rebuilt.
  - **What is recognised as a backup of ours**, all of it, or the file stays: a regular file, directly in the data folder or in a copy's folder; a whole name Orc Notes gives (`orcnotes.db.backup-<label>-<time>`, or `ornotes.db.backup-v<N>-<time>` from before the rename), with one of its five labels, a real date, and at most a counter after it; and SQLite content, whose version is the N in a `v<N>` name. Only an unfinished backup may lack that content.
  - **Age:** over 30 days only when both the time in the name and the file's own time are. A backup whose name is ahead of the clock stays, and isn't one of the two.
  - **An unfinished backup** is one whose process ended partway: the file is empty, its header is all zeros, or it's shorter than its header says. It's never one of the two. It goes after 30 days, with the journal SQLite left beside it.
  - **Before the last whole backup goes**, the live database must open and pass SQLite's `quick_check`. If it doesn't, the backup stays.
  - **A backup that can't be deleted**, because it's in use or there's no permission, is logged and tried the next day. No command fails for it.
  - **A database that was replaced.** A new database records when it was made. One without that record, made by an older release, counts as made at the earliest time in its own rows: the first acknowledged skill, workspace or session, leaving out workspaces received from another machine. With no such row it counts as made now. In the data folder, whole backups from before that time stay until the person deletes them, outside the two. Copies' folders are exempt.
  - **The old data folder** that the rename left, `com.exaby73.ornotes.backup-<time>`, stays as it is, as the app promises. The docs say that text from before the rename stays there until the person deletes the folder.

## Non-Functional Requirements

- NFR-001: **Nothing nobody deleted is lost.** Only an agent's delete, older than 14 days, starts a removal of an entry or a session, and only a retro lets an old log line or checkpoint go. Every step is one transaction or can run again.
- NFR-002: Removed text is overwritten in the database, its write-ahead log, and its unused space, on every machine and the service. The machine's own file is clear by the end of the round that removed the text, and another machine's copy by the end of the sync that reads it. When the space can't be cleared then, because the file is busy or the disk is full, the next `sync now` or app round does it.
- NFR-003: No schema change, no new operation kind, and no new operation field.
- NFR-004: On made-up databases of 50 and 150 MB, no step of a removal holds the database for more than 5 seconds: removing and recording the round, sending, emptying, and clearing the space. An ordinary write gets no slower than measurement noise, except the one write a day after which a machine on no sync service removes what is due.
- NFR-005: Only a person deletes a workspace. An agent deletes a session only with the user's words.

## Acceptance Criteria

- AC-001: A service holding 15,000 made-up changes and a full copy answers the drop, and a new machine then ends with the same work as before it, fetching the copy instead of the changes.
- AC-002: Requests as 0.6.0, 0.7.0, and 0.8.0 make them get the same answers before and after the service change, with real 0.8.0 builds in temporary folders for the last. With one 0.8.0 machine listed, no full copy goes and nothing is dropped.
- AC-003: **Offline for weeks.** A machine that stopped halfway through the old changes returns after the drop and a removal, and ends equal to the writer without starting again. Its own unsent changes arrive. The same holds when what went is log lines and checkpoints, and when the writer opened its next checkpoint after them.
- AC-004: **Service restored** from a backup made before the copy, and from one made between the copy and the drop: both end complete, and removed text, log lines included, is not sent again.
- AC-005: **Killed midway**, at each step of removing, copying, sending, asking, emptying, and clearing the space: the next run finishes, and no work is missing.
- AC-006: **Restored on day 13** while another machine is away: the entry stays on every machine after day 14 and after the other returns. An unfinished entry or a session restored after old log lines went has its drift and its log as when it was deleted.
- AC-007: After a removal and its round, a search of the raw bytes of the database, the service's database, and another machine's copy, write-ahead logs included, finds none of the removed text. Every other entry, version, open fog item, link, and mark reads as before, in a linked project too.
- AC-008: The commands each new refusal gives, run in order, clear it. Repeating the refused command then works.
- AC-009: The 200-entry hold, the 14-day default, the 14 and 30-day removals, the retro limit, and the week between a round and one that only a removal starts are each tested on both sides of the limit. For log lines and checkpoints that is a test on each side of the 30 days and of the last retro, and one for each thing FR-014 keeps.
- AC-010: After a daily look the backups kept are the right two, in the data folder and beside each copy, and none is over 30 days old, tested on both sides of the 30 days. Nothing goes right after a new backup, in a machine's first look, in a run that migrated the database, or while a data move is unfinished. These stay: a file, a link, or a folder that isn't recognised as ours, a backup named ahead of the clock, the last whole backup of a damaged database, and the old data folder. A backup that can't be deleted makes no command fail.
- AC-011: A 0.10.0 built before phase 5 reads a copy that holds stubs and a removed session, and later changes replay on it without a stop: a renamed status, and a new session with the removed one's name. The same holds for a copy with a gap in a session's checkpoints and one whose items partly stay: the next checkpoint opens and settles on it.
- AC-012: With old log lines or checkpoints gone, every read FR-019 names says so, on the machine whose work it is, on another machine's copy, and in a linked project. With none old enough, none of them says anything new.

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

None. The owner answered both on 2026-12-26, in the question tool, relayed by the orchestrator:

1. **How long may a local backup keep removed work?** "Two, up to 30 days (Recommended)": the two newest, none older than 30 days. So 30 days after the last backup a machine can have none at all. FR-018 holds the rules.
2. **How often may a machine send a full copy only to remove old work?** "Once a week (Recommended)", over once a day. The option said: "Less data sent. Deleted work can stay on the service and other machines up to a week longer than the 14 days." FR-015 holds the rule, for removed entries, sessions, log lines, and checkpoints alike.

### Left out

Each becomes an issue once this is approved, unless one exists:

- Changes of machines already removed from the service, which stay there ([#161](https://github.com/Hexsis-LLC/orc-notes/issues/161) is the nearest).
- A service restored from a backup over 30 days old. The existing refusal gives the way back: remove the machine, add it, and connect.
- A machine whose clock is far ahead, which would remove deleted work, old log lines, and settled checkpoints early. A clock far ahead can delete old backups early too.
- A machine whose clock was weeks behind when an entry was deleted and is then set right. The 14 days already look over, so the next removal takes the entry with no time left to restore it.
- Work removed while the machine was on another service. When it comes back to the first one, the other machines' copies are cleaned, but that service keeps the removed text in the machine's old changes until that workspace's next full copy there.
- A reminder that can come twice: for an entry that moved out of a session removed since, because the record that it was raised went with that session.
- A machine whose newest full copy the service refuses for good, or whose sync stays paused, which keeps its deleted work and old log lines until that ends.
- A session that never has a retro, which keeps every log line, and a closed one that is never deleted.
- `log --since` and `changes --since` on another machine's copy, which count from when work arrived there. A line or a checkpoint that arrived after the point given, already old, and has gone since isn't mentioned.
- A finished entry whose old checkpoint items went and that is then reopened with the same deadline or blocker: a checkpoint can ask about that once more.
- Text kept only in the log, such as the reason given with `entry keep-finished`, which goes with its line. The skill says to keep what must last in an entry or a doc.
- The outbox of a machine that left its sync service, which keeps the text of changes it had sent.
- The reason given for a merge mark or an adoption, which can quote a removed entry, and a removed session's name in the history of an entry that moved out of it.
- A reference to removed fog, which reads as not found instead of removed.
- A machine on 0.10.0 without phase 5: its copy hides removed work, but can hold traces of it in unused space until it updates and reads the next full copy.
- The same traces after a workspace delete, which clears the file's pages and log but not all its unused space.
- A database so large, or a disk so slow, that clearing the space takes over 5 seconds: above about 500 MB of data on the Mac measured. Another write then fails as busy, once a day at most.
- A setting for the 200, the 14 days, or the 30 days.

## Dependent-track impact

None depends on this track. `sync-service` keeps its requirements, except that the service no longer keeps every operation.

## Approval

Pending.
