# Plan: Let a person delete a workspace

- Track: `workspace-delete`
- Spec revision: 18
- Plan revision: 18
- Status: proposed

The track declares no Cadre dependency. The plan gates on `sync-service` instead. Here "phase N" means a phase of this plan, and "`sync-service` phase N" a phase of that track.

- **Before phase 1:** two steps, outside any execution.
  1. **A Cadre wisp**, in a throwaway `git clone` of the repository in a temporary folder with a dummy track, confirms two things (FR-026). If either fails, stop and report it before anything else. Delete the clone afterwards, and keep only the result for T1.1.
     - Cadre bases an execution on a branch other than `main` and integrates back into it.
     - It can continue, or start again, from a checkout of `main` after the merge.
  2. **The integration branch.** Once this spec and plan are on `main`, create `track/workspace-delete` from `main`, make a checkout of it, and run `implement` there.
- **Now:** phase 1 (the decisions, the local delete, the CLI, and the release check) and phase 3 (the app's prototype) can start.
- **Phase 2 gate:** phase 2 (deleting everywhere) starts only once `sync-service` phase 3 (its relayed operations, sending, stream, and read-only view) is merged on `main`. T2.1 checks that first.
- **Phase 4:** the app's Delete follows phases 2 and 3. It ends with the one pull request from `track/workspace-delete` to `main`. Its final review round, a full round because the change deletes data, runs after phase 4's manual verification (the owner's last check before the merge) and its completion commit. The reviewed head is then the head that merges.
- **Phase 5:** removes the release check from `main` once that pull request has merged.
- **Phase 6:** the owner's track-level check on real machines, after a release (AC-019).
- **The release gate (FR-025):** the owner said "Wait for sync phase 3", so no release may carry the delete before deleting everywhere. Every phase up to phase 4 merges into `track/workspace-delete`, never `main`, and T1.5 adds a release check that refuses a tree with the command but without the operation, the service's erase, and the receiver.

Every question is settled: the owner's answers and the orchestrator's decisions are in the spec, and T1.1 records them in the register.

Rules for every phase:

- Never run the CLI or the app against the owner's real data folder, `~/.claude`, or `~/.codex`. Every try-out uses temporary `HOME`, `ORCNOTES_DATA_DIR`, and `CLAUDE_CONFIG_DIR`, and on Linux the XDG folders too. Sync tests start the service in process with a temporary database and never reach a real deployment.
- Never open anything on the owner's desktop, and never take a screenshot or screen capture of it. Screenshots come from a headless browser over the dev fixtures.
- Read the merged code of `sync-service` phase 3 before building on it. A difference from what the spec assumes that changes behaviour goes to `revise`.
- Every test is Given/When/Then with `gwt-tester`, following `docs/development/writing-tests.md`, and each asserts only what its name says.
- Every Svelte change goes through the `svelte` MCP server's docs, and `svelte-autofixer` runs on each changed component until it reports nothing.
- Each phase ends with `task check` passing on its tree, and every push is chained on it (`task check && git push`).
- Phases 1 to 4 run in a checkout of `track/workspace-delete`, and their pull requests target it, never `main`. `main` comes into that branch by merge, never rebase, at the start of each phase and before T4.4. Resolve a `.cadre/tracks.md` conflict with Cadre's `tracks_render`, never by hand. Stop on a conflict in this track's own `.cadre/` files for an approved Cadre repair (FR-026).

## Phase 1: Decisions, the local delete, the CLI, and the release check

- Phase dependencies: none

### Outcome

The register, glossary, and a new ADR record that:
- only a person deletes a workspace;
- Orc Notes makes no backup of it;
- deleting a shared one erases it everywhere.

`orcnotes workspace delete <name>` works as follows:
- it refuses agents with `HUMAN_ONLY`;
- at a terminal it shows what goes, takes the typed name, and removes every row of the workspace in one transaction with `secure_delete`, clearing the session references that global rows hold;
- another machine's copy is refused with `WORKSPACE_ON_OTHER_MACHINE`.

A checkout of a deleted workspace gets `WORKSPACE_DELETED`. The release check refuses this tree. The skill and `docs/development/cli.md` describe it.

Manual verification:
- the wisp's result is in the learning;
- with temporary folders, the command run from a pipe refuses with `HUMAN_ONLY`, and run at a terminal deletes after the typed name;
- the checkout then gets `WORKSPACE_DELETED`, and `orcnotes init` makes a new workspace;
- `scripts/release/dry-run.sh` (or `dry-run-linux.sh`) on this tree refuses at the release check;
- `task check` passes.

- [x] T1.1 Record the wisp's result in the phase learning, and stop if it reported a failure (FR-026, AC-016). Load the `docs-governance` and `domain-modeling` skills. Then do the docs work: <!-- commit: a9fe4011ebd674ac1e71e29c2e360666f251dbea -->
  - **The register.** Add the entry "Let only a person delete a workspace", quoting the owner's six answers of 2026-12-03 exactly and recording the orchestrator's decisions (the spec's Goal and its Settled section). Add the six dated Changed notes FR-022 names, plus any the agreement search finds. The note on "Build sync to the approved plan" records decision 13's exception, quoting "Erase it there too".
  - **The agreement search.** Run it and record each outcome in the phase learning, with what the next Cadre refresh must change in `.cadre/`.
  - **The glossary.** Update `GLOSSARY.md`'s Workspace and Outbox, and add Erased operation, Tombstone, Record of deletions, and Read-only copy.
  - **The ADRs.** Check `docs/adr/` on `main` for the next free number, write the ADR of FR-023 with its options considered, and list it in `docs/adr/README.md`. Amend ADR 0004 with the command, the `Person` kind, the flag `--abandon-deletes`, the six codes, and where `WORKSPACE_DELETED` takes over (FR-022, FR-023, FR-024, AC-015).
  - Task dependencies: none
  - Commit group: decisions
- [x] T1.2 Test first, in `orcnotes-core`, covering: <!-- commit: 5babf48505d6ad037c4629e3c70bfe4749bbb4c3 -->
  - `workspace::delete` in one `BEGIN IMMEDIATE` transaction, with foreign keys on and `PRAGMA secure_delete = ON`, removing every row FR-005 lists, the refusal log's rows included, with no backup;
  - the temporary `WORKSPACE_SHARED` refusal for a workspace with a `shared:` key or any outbox row, with FR-010's message, which T2.1 removes;
  - setting `instruction_events.session_id`, `instructions.removed_session_id`, and the global rows' `friction_policies.session_id` and `friction_policy_events.session_id` to NULL first;
  - `PRAGMA wal_checkpoint(TRUNCATE)` after the commit, retried within the busy timeout; with a reader holding the log, the one-line notice, `checkpointed: false` in the record of deletions, and a later read-write command completing the checkpoint and marking the entry (FR-005, FR-007);
  - FR-006's table map over every table in `sqlite_master` but SQLite's own `sqlite_%`, in the four kinds:
    - row groups for `instructions`, `instruction_events`, `friction_policies`, `friction_policy_events`, and `instruction_renumbers`;
    - row groups for `refusals` (the workspace's rows owned; NULL or another `workspace_id` machine-local or another workspace's), `sync_outbox` (the workspace's global ID: sync bookkeeping, refused for now by `WORKSPACE_SHARED`; NULL `workspace`: machine-level operations, kept), and `sync_state` (`shared:<service>:<gid>` keys: sync bookkeeping; every other key: machine-local);
    - failing on a table or row group missing from it.

    Two workspaces are seeded across every table, and the test checks four things after deleting one: no owned row left, the nulled references NULL, the global rows otherwise unchanged, and the other workspace's rows the same as before;
  - `WORKSPACE_ON_OTHER_MACHINE` for a workspace with `received_at` set, linked or not (FR-013);
  - `deleted-workspaces.json` written whole through a temporary file, readable only by the user, after the commit (FR-007);
  - `workspace::find` refusing with `WORKSPACE_DELETED` in place of `WORKSPACE_NOT_INITIALISED` for a recorded repository path and of `WORKSPACE_NOT_FOUND` for a recorded name, with a live workspace and `WORKSPACE_NOT_LINKED` taking precedence, and both codes unchanged elsewhere (FR-008).

  Add the six `ErrorCode`s between `NOT_INSTALLED_CLI` and `STALE_SESSIONS`, and the temporary `WORKSPACE_SHARED` after `STALE_SESSIONS` in `ErrorCode::ALL`, outside the range `tests/skill_text.rs` reads, with no skill row. Pin it in `tests/contract.rs` for now. Check that no backup file appears. Time a delete of the reference workspace and record it in the learning (FR-005 to FR-008, FR-013, AC-003, AC-004, NFR-002, NFR-005).
  - Task dependencies: T1.1
  - Commit group: core-delete
- [x] T1.3 Test first, in `crates/orcnotes`: <!-- commit: 7801e16db6f732ce5df27c7f55e3690ec97b1dfc -->
  - `orcnotes workspace delete <name>` with the new `Kind::Person` classified in `Command::kind()`, skipping the skill gate, the session protocol, and the context check, and running after `NOT_INSTALLED_CLI`;
  - `HUMAN_ONLY` with FR-002's exact message and details when standard input or standard output isn't a terminal or `--json` is given, before the workspace is read, with its one refusal-log row naming no session or workspace, and no other change;
  - at a terminal, through a pseudo-terminal test crate whose licence is checked and recorded, FR-003's summary saying it makes no backup, the typed name, `DELETE_NOT_CONFIRMED` for anything else or the end of input, and FR-004's output;
  - `orcnotes init` unchanged without a terminal after a delete, and every command in the deleted workspace's checkout refusing with `WORKSPACE_DELETED`.

  Pin the command, its output, and the codes in the contract tests. Per the `actionable-refusals` pattern, pin `HUMAN_ONLY`'s advice by exact text rather than running it, saying why in the test's comment, and run `WORKSPACE_DELETED`'s `orcnotes init` advice in a test (FR-001 to FR-004, FR-008, AC-001, AC-002, AC-004, NFR-003, NFR-004).
  - Task dependencies: T1.2
  - Commit group: cli-delete
- [x] T1.4 Update `skills/orcnotes/SKILL.md`. Agents never delete a workspace: <!-- commit: ffe2a8ee7824b543b39c9ee8b276b4bad89a0ecb -->
  - on `HUMAN_ONLY`, ask the user and try nothing else;
  - on `WORKSPACE_DELETED`, ask the user before `orcnotes init`;
  - on `SYNC_DELETE_UNSENT`, ask the user.

  Add a row for each of the six codes, and check that the skill text test covers them. Add "Delete a workspace" to `docs/development/cli.md`: the command, the confirmation, and that it can't be undone. It covers what happens on the other machines, and what still holds the data: `orcnotes.db.backup-v<N>-*` and `orcnotes.db.backup-<label>-*` beside the database; on a machine moved from before the rename, the old data folder the move kept, `<old identifier>.backup-<stamp>` (`data_move::backup_path`); and the record of deletions, `deleted-workspaces.json`, with each deleted workspace's name and repository path. The person removes all of these by hand. The doc also names the service's nightly backups. It says a service this machine left keeps the workspace for good (FR-007, FR-024, AC-015).
  - Task dependencies: T1.3
  - Commit group: cli-docs
- [x] T1.5 Test first, after reading `docs/operations/release.md`: the release check in the preflight of `scripts/release/build-macos.sh` and `build-linux.sh`, which their dry runs reach. It reads the tree for FR-025's four exact markers: <!-- commit: a20731925f24515af56c53313b3562c5001f44b3 -->
  - a `Delete` variant inside the `pub enum WorkspaceCommand {` block of `crates/orcnotes/src/cli.rs`, read to its closing `}` at the same indentation, with a test that a `Delete` in another enum doesn't count;
  - `#[serde(rename = "workspace.delete")]` in `crates/orcnotes-core/src/sync/operation.rs`;
  - `fn erase_workspace` in `crates/orcnotes-sync-server/src/`;
  - `fn apply_workspace_delete` in `crates/orcnotes-core/src/sync/`.

  With the command present, it refuses when any of the other three is missing, naming each and building nothing. Test it with stand-in trees and stand-in programs on `PATH`, as the release scripts' tests are, so it reaches nothing:
  - each missing marker refuses;
  - all four, or no command, pass.

  List it in `release.md`'s "What the scripts refuse" (FR-025, AC-014).
  - Task dependencies: T1.3
  - Commit group: release-gate
- [x] T1.6 User Manual Verification <!-- commit: a20731925f24515af56c53313b3562c5001f44b3 -->

- Phase completion commit: `a20731925f24515af56c53313b3562c5001f44b3`

## Phase 2: Deleting everywhere

- Phase dependencies: P1

### Outcome

Deleting a shared workspace:
- turns every outbox row of the workspace, sent or not, into an erased operation;
- records and sends `workspace.delete`.

The service erases every operation of the workspace, keeping erased operations and the tombstone. Every other machine removes its read-only copy and turns its received operations of the workspace into erased operations, whether it was online, offline, or connected for the first time later. An offline or paused machine sends the delete when it next reaches the service.

`SYNC_DELETE_UNSENT` refuses the steps that would drop a queued delete:
- connecting to another service;
- leaving a removed connection;
- connecting fresh under a new identity.

`--abandon-deletes` goes ahead with each. After a delete, nothing in the service's or any machine's database holds the workspace's name or work. The release check passes.

Manual verification:
- the two-machine tests with the service in process pass, and their end state, every table on the service and on each machine, is read in the learning;
- the release check now passes on this tree;
- `task check` passes.

- [x] T2.1 **Gate.** First check that `sync-service` phase 3 (its T3.1 to T3.8: relayed operations, sending, the stream, and the read-only view) is merged on `main`, and merge `main` into `track/workspace-delete`. Until it is, stop and report; build nothing. Then remove the temporary `WORKSPACE_SHARED` refusal, its code from `ErrorCode::ALL`, and its pin in `tests/contract.rs`. Change FR-006's map entry for the workspace's `sync_outbox` rows from refused to erased. Then, test first, in `orcnotes-core`, cover: <!-- commit: 11c03472055a3ccaf78ffe62a0d717348c645d04 -->
  - the `workspace.delete` and `operation.erased` kinds in `Operation`, with their body versions, and a reader that doesn't know them stopping as `sync-service` phase 3 or 4 does (FR-009);
  - `delete` of a shared workspace (one with a `shared:` key or any outbox row), in the delete's transaction:
    - turning **every** outbox row of the workspace, sent or unsent, the sent snapshot included, into an erased operation that keeps `op`, `machine`, `machine_seq`, `workspace`, `seq`, and `sent_at`;
    - recording one `workspace.delete`;
    - deleting its `shared:` keys (FR-010);
  - machine-level operations written in the workspace's sessions (a global or harness instruction's add, edit, or remove, a global friction policy's set or clear, and `machine add`), sent or unsent:
    - each rewritten into FR-010's scrubbed form at a new body version of its kind, keeping its machine-level change, the machine-level rows' IDs in `new`, and the `session` Ref, and dropping all of `carry_out`, all of `effects`, and the IDs of rows made in the session (such as `--for`'s acknowledgements) from `new`;
    - a `friction settle --add-instruction … --layer global` kept as a scrubbed machine-level `instructions.add` with the instruction's global ID and number, and no key, note, outcome, or workspace;
    - their scrubbed envelopes carried in the `workspace.delete`'s `scrubbed`, split into numbered `workspace.delete` parts when they'd pass the 256 KiB limit;
  - operations sent in parts (`operation.part`, `sync-service` phase 3): every part of the workspace's operations becoming an erased operation; a machine-level operation sent in parts reassembled from the outbox and, when it names one of the workspace's sessions, rewritten in place: its scrubbed whole split again into parts that reuse the original parts' op IDs, `machine_seq`s, and `of`, at `operation.part`'s new rewritten body version, carried in `scrubbed`, with any part left over erased and its op ID in `erased`; and the `of` of each in `parted`. First check that `sync-service` phase 3's slice size leaves room for the `scrubbed` marker, so the rewrite never needs more parts than the original; a difference goes to `revise`;
    - ordinary writes kept at the current body version with `scrubbed` left out, so `Envelope::from_json` round-trips them;
    - the whole stream, scrubbed operations included, replaying in stream order into a fresh database;
    - readers of the earlier body versions kept;
  - a `machine.snapshot` checked to carry nothing of the workspace beyond the carve-out, and scrubbed the same way if it does;
  - `WORKSPACE_COPY_SOURCE` for a shared workspace that a live workspace (or a read-only copy) was copied from, by a `workspace.create` in the outbox or among received operations, naming each copy and its machine, and an unshared source deleting;
  - `identity:<machine id>` keys in `sync_state`, written on connecting, written for the current identity on the first read of `sync.json` when it has no record, and kept through a switch of service; and `WORKSPACE_ON_OTHER_MACHINE`, explaining it, for a workspace whose earliest outbox row among those of this machine's identities on the current service isn't the current identity's, with an identity on another service not counting and one with no record counting as the current service's. Cover the S2-I2, S1-I3, S1-I4 case, and a connection from before the keys. If `workspace-rename` reached `main` first, reuse its keys and recording rather than adding them again (FR-015);
  - a workspace never shared recording nothing;
  - a removed machine refusing a shared workspace with `SYNC_MACHINE_REMOVED` and deleting an unshared one (FR-015).

  Revision 9 adds, from review round 1 of PR #110: a friction settlement sent in parts rewritten in place as its `instructions.add`; a rewrite fitted into the original count; the machine's unsent operations over the limit split before the delete records; parts left without the rest erased when they name a session; the workspace's session names removed from global instruction events' `details` and from any `machine.snapshot`; the CLI sending after a person's delete; identities recorded in write transactions and before sending, never on a read; and tests that seed large writes in process, since Linux refuses an argument over 128 KiB.

  Amend ADRs 0015 and 0019: the two kinds, `workspace.delete`'s scrubbed envelopes and parts, the scrubbed body versions, `operation.part`'s rewritten body version, and how replay applies a scrubbed operation (FR-009, FR-010, FR-015, AC-005, AC-007, AC-008, AC-010).
  - Task dependencies: none
  - Commit group: sync-operations
- [x] T2.2 Test first, in `crates/orcnotes-sync-server`, against the service in process. `erase_workspace` stores a `workspace.delete` and, in the same transaction, turns every stored operation of that workspace into an erased operation that keeps `seq`, `received_at`, `op`, `machine`, and `machine_seq`. Cover: <!-- commit: 08078f46 -->
  - erasing only for the machine that first sent the workspace's operations, and refusing a `workspace.delete` from any other with `WORKSPACE_ON_OTHER_MACHINE`, erasing nothing, and the sending machine stopping at it and reporting it in `sync status`;
  - turning every stored `operation.part` of the workspace, and each leftover part the `workspace.delete` lists in `erased` once checked as the sender's own part on envelope fields, into an erased operation;
  - replacing each stored part of a rewritten machine-level operation with the rewritten part of the same op ID, so its `seq`s stay;
  - replacing the stored copy of each operation the `workspace.delete` carries in scrubbed form, by op ID, checking only envelope fields (the sender's `machine`, a stored `op`, and a `workspace` that is none or the deleted one), and keeping a listed friction settlement's scrubbed `instructions.add` rather than erasing it;
  - erasing only on the last part of a split `workspace.delete`;
  - `PRAGMA secure_delete = ON` for the transaction, and a TRUNCATE checkpoint retried after it until one succeeds;
  - keeping the tombstone, and storing and relaying any later operation for the workspace as an erased operation;
  - no `SEQ_GAP`, repeat, or cursor change for any machine afterwards;
  - the web UI no longer listing the workspace, and the erase event holding only its global ID and the count;
  - the service reading only `kind` and `workspace`;
  - a `workspace.delete` holding exactly one scrubbed envelope accepted up to 256 KiB plus 16 KiB, as the orchestrator chose in revision 9, and every other operation still refused over 256 KiB, but for one whose body carries the `scrubbed` marker, resent whole after a restore (revision 10);
  - `resend_from` never splitting a row a recorded `workspace.delete` carries: it goes again whole under its own op ID (revision 10);
  - revision 13: the delete never renumbering a row once scrubbed, and splitting before scrubbing only an unsent row already past the limit as written; a carried row the marker takes past the limit sent whole, alone in its share, and the service taking such a row only as a repeat or at the machine's next `machine_seq` (a send that timed out after storing X, not Y; a row never sent; a row that isn't the next one); carrying only the current identity's rows, so a switch of service still erases the workspace on the new service (AC-010); and pruning backups by the time each was taken, never the one just written;
  - revision 14: storing a marked operation past the limit at the next `machine_seq` only when its marker names a workspace this machine first sent, and a test that the backup just written is never pruned (an upgrade backup at 10:00, then that date's nightly backup, keeping one).

  Time the erase of the reference workspace's operations. Amend ADR 0017, and say in `docs/operations/sync-service.md` that an erase leaves erased operations and the tombstone, that the nightly backups age out as the owner chose ("Let them age out"), and that the admin can delete them sooner by hand (FR-012, AC-005, NFR-005, NFR-006).
  - Task dependencies: T2.1
  - Commit group: service-erase
- [x] T2.3 Test first, on a receiving machine: `orcnotes_core::sync::apply_workspace_delete` applies a `workspace.delete` from the workspace's own machine in one transaction. Cover: <!-- commit: e5146275bd6493461cd9c7769ce0dd29d481b00f -->
  - removing that workspace's every row from the read-only copy where `sync-service` phase 3 keeps the sender's work;
  - turning every received operation of it, in whatever store `sync-service` phase 3 adds, and any of this machine's own outbox rows for it, into erased operations;
  - removing the deleted workspace's session names from the copy's global instruction events' `details` when no other workspace's session in the copy has them, and keeping a shared name (revision 10);
  - replacing each operation the `workspace.delete` carries in scrubbed form, among its received operations and in its read-only share, by op ID, taking only the sender's envelopes;
  - blanking the `was` name of every `CopyFrom` reference to the workspace;
  - removing every unfinished part it holds of an operation the `workspace.delete` names in `parted` (the `part:<of>:<n>` keys in the sender's copy's `sync_state`), and turning any stored part in `erased` into an erased operation;
  - replacing each stored part of a rewritten machine-level operation by op ID, and a reassembled whole kept under its `of` with the whole of the rewritten parts;
  - keeping each unfinished part's arrival `seq`, and, when a rewritten part arrives for an `of` whose held parts are at the earlier version, dropping them and pulling again from the lowest of those `seq`s, applying nothing twice;
  - `PRAGMA secure_delete = ON` for the transaction, and the TRUNCATE checkpoint retried as FR-005 does;
  - a `workspace.delete` from another machine ignored, tested by applying it here directly (AC-008);
  - recording it in `deleted-workspaces.json`, so a checkout linked to it gets `WORKSPACE_DELETED`;
  - ignoring and logging a delete sent by any other machine;
  - an erased operation being a no-op;
  - a delete for a workspace never received, or applied twice, changing nothing;
  - revision 13: a delete judged ignored only when neither the copy nor a linked workspace held it; a failed write to this machine's own database on the last part making the copy wait and pull the delete again rather than stop it, including during a pull again; and a pull again removing its marker only while the marker still names the point it began from;
  - revision 14: a waiting delete's reason in `retrying` from `sync status` and `sync now`, and in the app's log; the copy stopping, saying why, after five tries, to be rebuilt at the next Sync now, and a success before then clearing it; and the copy keeping the removed workspace's name until the record names it, so a retry records the copy's workspace and the copy, linked or not, and isn't judged ignored;
  - revision 15: a copy rebuilt once for a delete that ran out of tries, then stopped under `own-database` when they run out again, never rebuilt after, each Sync now trying the delete once more; and the contract pinning a `retrying` item in `sync status`.

  Add `sync-service` phase 3's tables to FR-006's map (FR-011, FR-013, FR-016, AC-005, AC-007, AC-008).
  - Task dependencies: T2.1
  - Commit group: receive-delete
- [x] T2.4 Merge `main` into `track/workspace-delete` by merge commits (through `52b6a9a5`), which brings schema 8's `workspace_renames` (`workspace-rename`) and the location keys (`workspace-locations`). Then, test first, in `orcnotes-core`: <!-- commit: 574331a0f5a31aa4e361cdd19b7a47aea9a0532d -->
  - FR-006's test seeds a rename of each workspace and maps `workspace_renames` as owned;
  - the local delete removes the workspace's renames in its `secure_delete` transaction, before its sessions, and keeps the other workspace's;
  - `apply_workspace_delete` removes them from the read-only copy and, on the last part, from this machine's own database, and keeps the other workspace's;
  - afterwards the deleted workspace's former name finds no workspace and no rename (FR-006, FR-011, NFR-006, AC-003).
  - Task dependencies: T2.3
  - Commit group: delete-renames
- [x] T2.5 Test first, in `orcnotes-core`: deleting a workspace removes its `folder:<gid>`, `located:<gid>`, and `location:<gid>` keys from `sync_state`, in the local delete and in `apply_workspace_delete` from the read-only copy and this machine's own database, and keeps the other workspace's keys and every other key. FR-006's test seeds each key for both workspaces and maps them as owned (FR-006, FR-011, NFR-006). This is the orchestrator's M7. <!-- commit: 7cd24391e47caec3667a28aecc6da524015b385d -->
  - Task dependencies: T2.4
  - Commit group: delete-locations
- [x] T2.6 Test first, in the core and the CLI, with two or three machines and the service in process: <!-- commit: 83a2071aae277983516c39c4891cb54010747769 -->
  - AC-005's whole round trip, with some of the workspace's operations sent and some not;
  - a delete while the service doesn't answer, and while paused, sent on the next reach or on connecting again to the same service (FR-014, AC-006);
  - a machine offline during the delete catching up, and a machine first connected after it never receiving the workspace's work (FR-016, AC-007);
  - `SYNC_DELETE_UNSENT`, naming the workspaces and the service. `--abandon-deletes` refuses with `HUMAN_ONLY` off a terminal or with `--json`. At a terminal, through the pseudo-terminal crate, it goes ahead once each workspace's name is typed, after saying what stays for good, and a wrong name refuses with `DELETE_NOT_CONFIRMED`. Cover this for:
    - `sync connect` to another service with a `workspace.delete` unsent (FR-014, AC-009);
    - `sync disconnect` of a removed connection, and a fresh connect to the same service under a new identity (FR-015, AC-010);
  - a check over every table on the service and each machine that nothing holds the workspace's name or work (NFR-006). AC-005's seeds go in the workspace's sessions: one of each kind of machine-level operation, a global instruction change made with `--session` that opens a checkpoint with a `blocker_finished` item, one made with `--for`, and a `friction settle --add-instruction … --layer global`. A test checks AC-005's five things:
    - the carve-out is exactly the `session` field, and nothing more;
    - `carry_out`, `effects`, the session's rows in `new`, the checkpoint, its items, and the entry titles are gone;
    - the friction settlement is kept as a scrubbed `instructions.add`;
    - the service and the other machine hold the same scrubbed envelopes;
    - the whole stream replays in stream order into a fresh database;
    - two operations over 256 KiB, each with some parts sent and B holding some unfinished: one of the workspace, every part of which is erased on A and the service; and a global instruction add of about 300 KiB made with `--session`, followed by a small edit, whose parts keep their op IDs and `seq`s everywhere, rewritten to the scrubbed add, any leftover part erased, B's earlier parts and `part:<of>:<n>` keys gone, and the add replaying before the edit (AC-005);
  - a shared copy source refused with `WORKSPACE_COPY_SOURCE` across machines (AC-007);
  - the service refusing a `workspace.delete` from a machine other than the workspace's first sender (AC-008), a re-added machine refusing a workspace it shared under its earlier identity, including one first made on another service, and a switch of service not tripping that check (AC-010).

  Amend ADR 0004 for the flag, and the skill and `docs/development/cli.md`, saying a service this machine left, by a switch or `--abandon-deletes`, keeps the workspace for good (FR-010 to FR-016, FR-024, AC-005 to AC-010, NFR-006).
  - Task dependencies: T2.2, T2.3, T2.4, T2.5
  - Commit group: sync-round-trip
- [x] T2.7 File a follow-up issue in `Hexsis-LLC/orc-notes`, labelled `needs-triage`, asking for an admin erase of a workspace from the sync service's web UI. That would cover a workspace a machine abandoned with `--abandon-deletes`, which nothing in Orc Notes can erase from the old service. Link the issue from `docs/development/cli.md`'s note on `--abandon-deletes` (FR-014). <!-- commit: 0f08bd4f66fca3a019ba6af31bdd8d3778b384aa -->
  - Task dependencies: T2.6
  - Commit group: abandon-follow-up
- [x] T2.8 User Manual Verification <!-- commit: 0f08bd4f66fca3a019ba6af31bdd8d3778b384aa -->

- Phase completion commit: `0f08bd4f66fca3a019ba6af31bdd8d3778b384aa`

## Phase 3: The app's prototype

- Phase dependencies: none

### Outcome

A prototype of Settings › Workspaces and the confirmation dialog, built over the dev fixtures in the app's own components and tokens. Its screenshots come from headless Chromium, in light and dark, at 360 px and full width, and cover:
- the list, with a shared workspace and another machine's labelled, disabled row;
- the empty dialog and the matched dialog;
- a refusal in the dialog;
- the toasts;
- Settings › Sync's `SYNC_DELETE_UNSENT` refusal with its abandon choice.

The owner reviews it, and their comments are recorded for phase 4.

Manual verification:
- the owner reviews the prototype's screenshots and approves it, or asks for changes, which are recorded in the learning (AC-017).

- [x] T3.1 Load `impeccable` and read `docs/design/desktop-app.md`'s Settings, Toasts, and Visual design. Build the prototype in `docs/design/prototypes/workspace-delete/` with a README: <!-- commit: 4103030729e484fdccdbe8f09679594c69f9d5f9 -->
  - use the app's tokens and spacing scale;
  - keep the accent off the destructive button;
  - lay out every width from 360 px.

  Take its screenshots offscreen in headless Chromium and publish them for the owner's review, with a link in the learning (FR-014, FR-018, FR-019, FR-021).
  - Task dependencies: none
  - Commit group: prototype
- [x] T3.2 User Manual Verification <!-- commit: 4103030729e484fdccdbe8f09679594c69f9d5f9 -->

- Phase completion commit: `4103030729e484fdccdbe8f09679594c69f9d5f9`

## Phase 4: Delete in the app, and the pull request to main

- Phase dependencies: P2, P3

### Outcome

Settings › Workspaces lists the workspaces, labelling another machine's. Its Delete… opens the approved dialog:
- it deletes through the core with the typed name, in a read-write store opened for that one write;
- the sync worker then sends the operation.

Settings › Sync shows `SYNC_DELETE_UNSENT` for Connect and Disconnect, with the abandon choice. `workspace_delete_preview`, `workspace_delete`, and the `abandon_deletes` argument are the only additions to ADR 0007's pinned lists. A view of a deleted workspace returns to the workspace list with a toast, whoever deleted it. The design doc and ADR 0007 describe it. The one pull request from `track/workspace-delete` to `main` is open, and merges after this phase's manual verification.

Manual verification (AC-018), the owner's last check before the merge, on this Mac with builds from the integration branch, following AC-018's steps:
- a service started with `ORCNOTES_SYNC_BIND=127.0.0.1`, its own `ORCNOTES_SYNC_PORT`, `ORCNOTES_SYNC_PUBLIC_URL=http://localhost:<port>`, a temporary data folder, and a secret made at runtime, with machines A and B added in its web UI at `localhost`;
- `orcnotes skills install` and `orcnotes skills ack` for each machine's fresh `CLAUDE_CONFIG_DIR`;
- machine A: the app (`task app:dev`, the one app the dev server's fixed port allows) and its CLI, with temporary `HOME`, `ORCNOTES_DATA_DIR`, and `CLAUDE_CONFIG_DIR`;
- machine B: a second CLI with its own temporary folders;
- a workspace made on each, and seen on the other;
- `HUMAN_ONLY` from a pipe;
- a delete at A's terminal leaving B's `orcnotes workspace list`, landing in B's `deleted-workspaces.json`, and leaving the service's web UI;
- B's delete returning A's app to the workspace list;
- a delete from A's app;
- every temporary folder removed afterwards;
- `task check` passes, the layout tests included.

- [x] T4.1 Test first, in `apps/desktop/src-tauri`: <!-- commit: 035bab3f -->
  - `workspace_delete_preview` through the read-only store;
  - `workspace_delete` through `orcnotes_core::workspace::delete`, operations included, in a read-write store opened and closed for that one write. It refuses a wrong `confirm` with `DELETE_NOT_CONFIRMED`, another machine's workspace with `WORKSPACE_ON_OTHER_MACHINE`, a removed machine's shared workspace with `SYNC_MACHINE_REMOVED`, and a database older than the app's schema, and never migrates;
  - `sync_connect` and `sync_disconnect` refusing with `SYNC_DELETE_UNSENT` and going ahead with `abandon_deletes`;
  - the sync worker sending the operation;
  - the two commands and the argument in `AppManifest::commands`, `capabilities/default.json`, and `tests/boundary.rs`'s pinned lists, and the views' store still read-only.

  Make `task app:dev` in `Taskfile.yml` refuse to start unless `ORCNOTES_DATA_DIR` is set, naming the variable and the temporary-folder commands, and stop calling it safe on real data there and in `docs/development/desktop-app.md`'s "Run it". Amend ADR 0007, and line 3 of `AGENTS.md` and `CLAUDE.md` ("The app is a read-only view for people"), with the `writing-for-agents` skill, and add the commands and the argument to `docs/design/desktop-app.md`'s command contract (FR-014, FR-015, FR-017, FR-023, FR-024, AC-011, AC-015).
  - Task dependencies: none
  - Commit group: app-commands
- [x] T4.2 Test first, in the front end: <!-- commit: 65f8a221 -->
  - the typed client functions and fixture answers for both commands and the argument;
  - Settings › Workspaces between Sync and Versions;
  - the dialog: the typed-name field, the button disabled until it matches, Cancel and Escape, the focus trap and its return, refusals in the CLI's words, the toasts, and removing the workspace's `orcnotes.view.<workspace>` key with its storage access wrapped;
  - Settings › Sync's `SYNC_DELETE_UNSENT` refusal and abandon choice for Connect and Disconnect, whose confirmation names each workspace that stays for good and needs each one's name typed;
  - the view test exempting exactly this one Settings button from "no action on work", with every view still checked;
  - the layout tests covering the group and the dialog at every width, with axe-core reporting nothing.

  Follow the approved prototype and the owner's comments, and run `svelte-autofixer` on every changed component. Add the group and the dialog to `docs/design/desktop-app.md`'s Settings (FR-014, FR-015, FR-018, FR-019, AC-009, AC-010, AC-012, NFR-007).
  Revision 18, the owner's wording after the screenshots: Settings › Sync says `SYNC_DELETE_UNSENT` in the app's own words, built from the refusal's details, with `step`, `to`, and `can_send` added to them, covering a switch, a new identity, a removed connection's disconnect, and deletes that can't be sent; and each Settings › Workspaces row, and the dialog's summary, shows the workspace's location as the Workspaces page does, never "No repository". The screenshots of the list and the Sync refusal and abandon are taken again.
  - Task dependencies: T4.1
  - Commit group: app-settings
- [x] T4.3 Test first: when the workspace a view shows disappears, the app goes to the workspace list within the watcher's interval with "The workspace <name> was deleted". This holds whether the app's delete, the CLI in another process, or another machine's delete removed it. A route or `orcnotes://` reference to a deleted workspace does the same, never showing an error screen. Either way the app removes the workspace's `orcnotes.view.<workspace>` key (FR-020, AC-013). <!-- commit: f1602976 -->
  - Task dependencies: T4.1
  - Commit group: app-deleted-view
- [x] T4.4 Merge `main` into `track/workspace-delete`, run `task check`, and run the release dry run, which must pass the release check. Then open the one pull request from `track/workspace-delete` to `main`, with the whole track and this track's Cadre state, journals, and receipts, for review under `docs/agents/review.md`. Earlier rounds may review it as it stands. The final round runs only after T4.5 and phase 4's completion commit are on the branch, so the reviewed head is the head that merges, and it is a full round over the whole track, because the change deletes data. The pull request merges only after that round (FR-025, FR-026). <!-- commit: 8596c255 -->
  - Task dependencies: T4.2, T4.3
  - Commit group: integrate
- [x] T4.5 User Manual Verification <!-- commit: dde79cd1 -->

- Phase completion commit: `dde79cd1`

## Phase 5: Remove the release check

- Phase dependencies: P4

### Outcome

The integration branch's pull request has merged into `main`. The release check, its tests, and its line in `release.md` are gone from `main`, in one pull request, since the markers it guarded are all there.

Manual verification:
- `main` has no release check;
- the release dry run passes;
- `task check` passes.

- [x] T5.1 Check that T4.4's pull request is merged into `main`, and stop until it is. In a checkout of `main`, continue this track's execution, or start a new one through `implement` as the wisp found Cadre allows (FR-026). Remove the release check from `scripts/release/build-macos.sh` and `build-linux.sh`, with its tests and its line in `docs/operations/release.md`'s "What the scripts refuse". Note its removal in the track's ADR. Open one pull request to `main` (FR-025, AC-014). <!-- commit: 8b5ad9b911b45b6211b9f7d6b0043d93047e6f3f -->
  - Task dependencies: none
  - Commit group: remove-release-gate
- [x] T5.2 User Manual Verification <!-- commit: e2437cac6b3ee303c5157fda340e027c05f4a598 -->

- Phase completion commit: `0a8aad11`

## Phase 6: Track-level User Manual Verification

### Outcome

The owner verifies the complete track against the approved specification and acceptance criteria, after a release carries it. With two of their machines on the release and connected to the deployed service, they delete a leftover workspace from a terminal on the machine that made it, and another from the app. Each leaves the other machine's app and the service's web UI (AC-019).

- [x] T6.1 User Manual Verification <!-- commit: 0493fdd46364258b1eb563bc0580954c70da603a -->

- Phase completion commit: `0493fdd46364258b1eb563bc0580954c70da603a`

## Approval

Pending. The orchestrator approves the track under the owner's standing rules. Every question is settled, and T1.1 records the answers in the register.

- Plan revision 2, 2026-12-03: review round 1 of PR #97. See `revisions/revision-2.md`.
- Plan revision 3, 2026-12-03: review round 2 of PR #97. See `revisions/revision-3.md`.
- Plan revision 4, 2026-12-03: review round 3 of PR #97. See `revisions/revision-4.md`.
- Plan revision 5, 2026-12-04: review round 4 of PR #97. See `revisions/revision-5.md`.
- Plan revision 6, 2026-12-04: `operation.part`, from `sync-service` phase 3's re-review. Plan phases 1 and 3 are complete, with their commits. See `revisions/revision-6.md`.
- Plan revision 7, 2026-12-04: a machine-level operation sent in parts is rewritten in place, from the re-review of PR #105. See `revisions/revision-7.md`.
- Plan revision 8, 2026-12-04: FR-015's earlier-identity check counts only the current service's rows, and records identities from before the keys, from the `workspace-rename` track's review. See `revisions/revision-8.md`.
- Plan revision 9, 2026-12-04: review round 1 of PR #110. See `revisions/revision-9.md`.
- Plan revision 10, 2026-12-04: FR-005's same-name rule, receivers stripping names (T2.3), and resending a carried operation (T2.2). See `revisions/revision-10.md`.
- Plan revision 11, 2026-12-04: the review of PRs #135 and #136: T2.2 keeps unsent rows within the limit whole, refuses bad scrubbed forms and unknown workspaces, and retries an owed checkpoint after every send; T2.3 applies a delete its copy never held, blanks copy sources, checkpoints both databases, pulls again safely, and logs an ignored delete. T2.3 is complete. See `revisions/revision-11.md`.
- Plan revision 12, 2026-12-04: T2.2's service writes its pre-upgrade backup among the nightly backups, so it ages out with them. See `revisions/revision-12.md`.
- Plan revision 13, 2026-12-04: round 2 of the review of PRs #135 and #136: T2.2 never renumbers a scrubbed row, carries only the current identity's rows, and prunes backups by time taken; T2.3 retries a failed own-database write and judges an ignored delete on the copy and the link together. See `revisions/revision-13.md`.
- Plan revision 14, 2026-12-04: round 3 of the review of PRs #135 and #136: T2.2 checks a new marked operation's workspace; T2.3 reports and bounds a delete's retries and keeps the removed name for them. See `revisions/revision-14.md`.
- Plan revision 15, 2026-12-05: the re-check of PR #136: T2.3 rebuilds a copy only once for a delete its own database refuses. See `revisions/revision-15.md`.
- Plan revision 16, 2026-12-07: merging `main`: new T2.4 removes a deleted workspace's renames and new T2.5 its location keys, locally and on every other machine; the round trip, the follow-up issue, and the manual verification move to T2.6, T2.7, and T2.8. See `revisions/revision-16.md`.
- Plan revision 17, 2026-12-08: phase 2 is complete: T2.4 to T2.7 with the commits their pull requests merged at, and T2.8's manual verification. See `revisions/revision-17.md`.
- Plan revision 18, 2026-12-08: the owner's wording after T4.2's screenshots: T4.2 says the Sync refusal in the app's own words and shows each workspace's location as the Workspaces page does. See `revisions/revision-18.md`.

<!-- Regular phases declare dependencies explicitly. Regular tasks declare same-phase dependencies explicitly. -->
<!-- Phase User Manual Verification implicitly depends on every sibling task. -->
<!-- Track-level User Manual Verification implicitly depends on every preceding phase. -->
<!-- For a completed task, append a commit marker containing the full hexadecimal SHA. -->

<!-- Commit groups stay within one phase; preserve task evidence and reject cycles after collapsing groups. -->
