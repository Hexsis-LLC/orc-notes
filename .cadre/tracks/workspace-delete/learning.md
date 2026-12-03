# Incremental Learning: Let a person delete a workspace

Never overwrite an earlier phase. Each phase begins by reading the learning of every declared dependency phase. A root phase reads the marked Pattern Seed section below. Parallel sibling phases do not assume or consume each other's learning.

<!-- cadre:pattern-seed:start -->
## Pattern Seed

<!-- cadre:memory:start -->
{"schemaVersion":1,"specRevision":5,"planRevision":5,"patterns":[{"path":"patterns/actionable-refusals.md","sha256":"4800e090b4116ccb21e0422830a3fb237203c38ec528437347c90e99b952b9b9"},{"path":"patterns/core-invariant-guards.md","sha256":"1ed7607a0d9b093d6b28f9b8899a113d56acf9bb17548465ae78d7b61505468d"},{"path":"patterns/scope-guards-to-the-change.md","sha256":"cc2c8f4eb6a50fcdf79bd9b59d140545563c8a26562f94bbf2d8e65820bb5db3"}]}
<!-- cadre:memory:end -->

Record every applicable pattern as {"path":"patterns/<slug>.md","sha256":"<SHA-256 of exact approved bytes>"} in the patterns array. Keep the human-readable relevance and constraints below synchronized. An empty array means no existing pattern applies, never missing research.

- Spec revision: 5
- Plan revision: 5

| Pattern | Relevance to this track | Constraints to carry forward |
| --- | --- | --- |
| `patterns/actionable-refusals.md` | Six new refusals: `HUMAN_ONLY`, `DELETE_NOT_CONFIRMED`, `WORKSPACE_DELETED`, `WORKSPACE_ON_OTHER_MACHINE`, `WORKSPACE_COPY_SOURCE`, and `SYNC_DELETE_UNSENT` (the owner's "Refuse the switch", with `--abandon-deletes`), and the temporary `WORKSPACE_SHARED` of plan phase 1. | `HUMAN_ONLY`'s advice is for the person only (run the command in their own terminal, or use the app), so pin its exact text and say in the test why it isn't run. Give agents no command that could get around it. Run `WORKSPACE_DELETED`'s `orcnotes init` advice in a test, in temporary folders and `PATH`. `SYNC_DELETE_UNSENT`'s advice names the old service and `--abandon-deletes`, which only the user may choose, so pin it by text. No refusal may block the only command that clears it: the `Person` kind skips the skill gate, the session protocol, and the context check; `SYNC_MACHINE_REMOVED` still holds a shared workspace (FR-015). List the new codes between `NOT_INSTALLED_CLI` and `STALE_SESSIONS` so the skill test reads them. |
| `patterns/core-invariant-guards.md` | `workspace::delete`, its operations, and the `WORKSPACE_ON_OTHER_MACHINE` guard live in the core, shared by the CLI and the app. | Put every check in the core, never the CLI or the app. Refuse before the change when the refusal depends only on state the change doesn't touch (`received_at`, the removed connection). Test every refusal leaves nothing changed. Cover every path that holds workspace rows: FR-006's explicit table map over `sqlite_master` fails on a table it doesn't place, and covers rows with no foreign key (`refusals`), rows keyed by global ID (`sync_outbox`, `sync_state`), and global rows whose session references are set to NULL rather than deleted. |
| `patterns/scope-guards-to-the-change.md` | A delete rewrites outbox rows, and the service and receiving machines rewrite stored operations, for one workspace only. | Turn into erased operations only the deleted workspace's operations, keeping every `machine_seq` and `seq`, and leave every other workspace's and machine's rows alone. A receiving machine applies a delete only from the workspace's own machine. Test both ways: interleaved operations of two workspaces where only one becomes erased operations, with no `SEQ_GAP` afterwards; and a delete sent by another machine, a repeat, and a delete for an unknown workspace, each changing nothing. |

### Reference: the `sync-service` constraints this track designs against

The track declares no Cadre dependency on `sync-service` (the orchestrator's decision: it would hold the whole track until that track completes). Plan phase 2 gates on `sync-service` phase 3 being merged on `main` instead. These constraints, read from the sources below on 2026-12-03, are reference material: before building on one, reread its source, and if the hash differs, reassess it and record the change in the phase learning.

| Source | SHA-256 when read |
| --- | --- |
| `.cadre/tracks/sync-service/learning.md` | `b9ee109bb67b7973a8c3a95fd2906a65ef18749094c0ff68857d94b3fba034c4` |
| `.cadre/tracks/sync-service/spec.md` | `e542e3cc5ab9d2e74c56a2d922210d34de047897c235d1115b248f678f576b1c` |

| ID | Constraint | Source |
| --- | --- | --- |
| `sync-service-relays-without-rules` | The sync service stores, numbers, and relays operations and never runs the rules; it reads only envelopes, checks token, machine, sequence, and sizes, and depends on the core for the envelope types only (FR-016, ADR 0017). The erase reads only an operation's kind and workspace, and the service stays out of the CLI's, the core's, and the app's dependency graphs. | `spec.md` |
| `sync-sequence-and-repeats` | POST /v1/ops refuses a gap in a machine's machine_seq (SEQ_GAP), an unknown v, schema, or kind, and oversized operations, and answers a repeat with the same seq; GET /v1/ops?after=N and the stream's Last-Event-ID resume from a cursor (FR-016). Erased operations keep machine_seq and seq so these checks, repeats, and cursors still work after an erase. | `spec.md` |
| `sync-envelope-strict` | Envelope::from_json refuses any field it doesn't know; the service's seq and received_at travel beside the envelope, as {seq, received_at, envelope}, never inside it (phase 2 learning, notes for phase 3). Each operation kind carries a body version, and a machine stops at an operation it can't read with SYNC_UPDATE_REQUIRED (FR-002, FR-021). The two new kinds are additions under this rule. | `spec.md`, `learning.md` |
| `sync-write-never-refused-offline` | An unreachable service never refuses a write: the write commits locally, is queued in the outbox, and the CLI says Sync: sent. or Sync: queued (NFR-002, FR-017). A delete on an offline machine is local at once and its operations wait. | `spec.md` |
| `sync-pause-and-another-service` | Disconnecting is a pause: a paused machine keeps recording writes and sends them when it connects again to the same service; connecting to another service is a fresh first connect that drops writes still unsent to the old one; a removed machine refuses writes with SYNC_MACHINE_REMOVED, and disconnecting a removed connection means leaving (phase 2 learning, final and fix rounds; issues #83 and #84, phase 3 tasks T3.2 and T3.3). A delete waiting for the old service refuses the switch with `SYNC_DELETE_UNSENT`, as the owner chose ("Refuse the switch"), and so do leaving a removed connection and a fresh connect under a new identity (FR-014, FR-015). | `spec.md`, `learning.md` |
| `sync-read-only-view` | `sync-service` phase 3 applies other machines' operations into a read-only copy per machine, labelled with their machine; agents write only to their own machine's workspaces (FR-018). A workspace from another machine therefore can't be deleted here, and a receiving machine removes the sender's workspace from that copy whole. | `spec.md` |
| `sync-machine-local` | Nothing machine-local ever enters the outbox: settings, the skill copy and acknowledgements, data-move records, schema backups, the app's log and view data, the database files, repo_root, sync.json, sync-token, sync-live.lock, and the sync bookkeeping tables (FR-022). deleted-workspaces.json and the refusal log are machine-local too and never sync. | `spec.md` |
| `sync-share-keys-and-outbox` | Connecting records one workspace.snapshot per workspace not yet shared with that service, marked by a shared:<service>:<gid> key in sync_state, and machine_seq is counted per machine (phase 2 learning, round 1 and final round). A delete removes the workspace's shared: keys and keeps every machine_seq. | `learning.md` |
| `sync-web-ui-names-only` | The web UI shows machines and workspaces by name and count only, never any work (decision 9, FR-008, FR-016); the service logs no bodies, tokens, cookies, or secrets (FR-009). The erase event holds only a global ID and a count. | `spec.md` |
| `sync-tests-in-process` | No test touches the real data folders, ~/.claude, or ~/.local/bin; service tests start the service in process on a random port with a temporary database, and the CLI's and the app's sync are tested against it, never a real deployment; tokens are generated at runtime (NFR-001, NFR-009, guidelines). | `spec.md` |
| `sync-keep-every-operation` | Decision 13: the service keeps every operation for now (Additional Information). This track's register entry records the owner's exception for a deleted workspace ("Erase it there too"). | `spec.md` |
| `sync-sends-repeatable` | Sends are safe to repeat (ADR 0016), and the client retries a send that gets a 502 once, at once, so the service may already hold an operation the machine never saw confirmed (phase 1 learning, for phase 2's client). A delete therefore keeps every unsent operation's machine_seq as an erased operation rather than dropping and renumbering it. | `learning.md` |
| `sync-service-backups` | The service writes a VACUUM INTO backup every night and keeps the newest ORCNOTES_SYNC_BACKUP_KEEP (7 by default), and backs up before a migration (FR-004); a restore brings back what was later removed, as the deploy guide says for revoked tokens (phase 1 learning). An erase changes only the live database; the backups age out, as the owner chose ("Let them age out"). | `spec.md`, `learning.md` |

### Review round 1 of PR #97 (revision 2)

Reassessed in revision 2: the three patterns, their hashes, and their applicability are unchanged; the constraints above gain the explicit table map, nulled global references, and `SYNC_DELETE_UNSENT`. The review found, and this revision fixes, that the first draft would have failed on foreign keys from global rows to the workspace's sessions, left the whole workspace in sent outbox rows, missed tables with no foreign key, dropped a queued delete on a removed machine, left the release check vague and permanent, and left Cadre's behaviour on the integration branch unstated. A read of Cadre's runtime on 2026-12-03 (`targetIdentity`, `previewWorktreeCreate` in `dist/cadre-mcp.mjs`) found that an execution bases on, and integrates into, the branch of the checkout it runs in; the wisp before plan phase 1 confirms it in practice (FR-026).

### Review round 2 of PR #97 (revision 3)

Reassessed in revision 3: the three patterns, their hashes, and their applicability are unchanged. The constraints gain the following:
- the table map's row groups for the five mixed tables, with SQLite's own tables left out;
- the machine-level operations' carve-out, the acting session's ID and name kept as the machine's global history, tested to be exactly that;
- `--abandon-deletes` as a person-only, typed-name confirmation;
- the term "erased operation" in place of "placeholder", which the glossary avoids for fog items.

The data folder the rename kept is named by its old identifier, which `scripts/check-names.sh` forbids in tracked files outside its allowlist, so the track's files name it as `<old identifier>.backup-<stamp>` and cite `data_move::backup_path`.

### Review round 3 of PR #97 (revision 4)

Reassessed in revision 4: the three patterns, their hashes, and their applicability are unchanged. Round 3 was a full round, and the owner chose "Fix, then one more review". The constraints gain:
- **Replay checks holds.** Replay checks that a replayed write raises exactly the holds its operation recorded (`operations::reconcile` in `crates/orcnotes/src/operations/mod.rs`). So a machine-level operation run with `--session` can't simply lose its `effects`: scrubbing it needs a new body version, and replay applies a scrubbed operation with no session and no holds.
- **Copy sources.** A copy's `workspace.create` names its source by global ID, so a shared source is refused.
- **Ownership on the service.** The service erases only for the workspace's first sender, and a machine refuses a workspace it shared under an earlier identity.
- **More row groups.** `refusals`, `sync_outbox`, and `sync_state` join the table map's row groups.
- **Local storage and `app:dev`.** The app's `orcnotes.view.<workspace>` key goes with the workspace, and `task app:dev` refuses without `ORCNOTES_DATA_DIR`.

### Review round 4 of PR #97 (revision 5)

Reassessed in revision 5: the three patterns, their hashes, and their applicability are unchanged. The owner chose "Fix, light check, merge": the orchestrator checks this revision's fixes, and no fifth full round follows. The constraints gain:
- **Replay matches `new` too.** `scope::replay` fails when a replay makes fewer rows than `new` recorded. So a scrubbed operation drops from `new` the rows the session write made in the session, such as `--for`'s acknowledgements, as well as all of `carry_out` and `effects`.
- **The service stays body-blind.** The deleting machine computes the scrubbed envelopes, because only it knows which `new` IDs were session rows. `workspace.delete` carries them, in parts under the 256 KiB limit, and the service replaces stored copies by op ID, checking envelope fields only.
- **A friction settlement's global instruction is kept.** `friction settle --add-instruction --layer global` makes a global instruction from a workspace-scoped operation, so it is kept as a scrubbed `instructions.add`.
- **`shared:` keys hold a time.** Their value is a timestamp, not an identity, so identities are recorded per service in `identity:<machine id>` keys for the earlier-identity check.
- **A TRUNCATE checkpoint can fail while a reader holds the log.** It is retried, and recorded as owed until it succeeds.
<!-- cadre:pattern-seed:end -->

## Phase 1: Decisions, the local delete, the CLI, and the release check

### Inputs read

{{FILES_PATTERNS_DEPENDENCY_PHASE_LEARNING}}

### Task observations

{{OBSERVATIONS_WITH_TASK_AND_COMMIT}}

### Decisions and corrections

{{DECISIONS_AND_CORRECTIONS}}

### Reusable pattern candidates

{{CANDIDATES_OR_NONE}}

### Phase completion

- Commit: {{PHASE_COMPLETION_COMMIT}}
- Human verification: {{APPROVAL_RECORD}}
