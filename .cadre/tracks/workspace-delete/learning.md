# Incremental Learning: Let a person delete a workspace

Never overwrite an earlier phase. Each phase begins by reading the learning of every declared dependency phase. A root phase reads the marked Pattern Seed section below. Parallel sibling phases do not assume or consume each other's learning.

<!-- cadre:pattern-seed:start -->
## Pattern Seed

<!-- cadre:memory:start -->
{"schemaVersion":1,"specRevision":18,"planRevision":18,"patterns":[{"path":"patterns/actionable-refusals.md","sha256":"4800e090b4116ccb21e0422830a3fb237203c38ec528437347c90e99b952b9b9"},{"path":"patterns/core-invariant-guards.md","sha256":"1ed7607a0d9b093d6b28f9b8899a113d56acf9bb17548465ae78d7b61505468d"},{"path":"patterns/scope-guards-to-the-change.md","sha256":"cc2c8f4eb6a50fcdf79bd9b59d140545563c8a26562f94bbf2d8e65820bb5db3"}]}
<!-- cadre:memory:end -->

Record every applicable pattern as {"path":"patterns/<slug>.md","sha256":"<SHA-256 of exact approved bytes>"} in the patterns array. Keep the human-readable relevance and constraints below synchronized. An empty array means no existing pattern applies, never missing research.

- Spec revision: 18
- Plan revision: 18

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

### `operation.part` (revision 6)

Reassessed in revision 6: the patterns, their hashes, and their applicability are unchanged. `sync-service` phase 3's re-review (PR #101) adds `operation.part`, which sends an operation over 256 KiB as parts, each carrying the whole's ID (`of`) and a slice of its text ([ADR 0015](../../../docs/adr/0015-sync-operations-and-ids.md)'s note of 2026-12-04, on its branch). Two things follow:
- **Receivers.** A receiver keeps unfinished parts in its copy's `sync_state` under `part:<of>:<n>` keys, which name no workspace, so `workspace.delete` lists the `of` of each part it erased, in `parted`.
- **Machine-level operations.** A machine-level operation's parts name no workspace either, so the deleting machine reassembles them to scrub them, and lists their op IDs in `erased` for the body-blind service.

### A machine-level operation sent in parts (revision 7)

Reassessed in revision 7: the patterns, their hashes, and their applicability are unchanged. The re-review of PR #105 found that revision 6's handling lost such an operation's place in the stream. The service stores only its parts, so it can't replace the whole by its `of`, and a scrubbed whole sent anew would land after a later edit of the same instruction. So the delete rewrites it in place: the scrubbed whole is split again into parts that reuse the original part IDs, any leftover part is erased, and the service and receivers replace stored parts by op ID. A receiver part-way through it drops its earlier slices and pulls again from their first `seq`.

### The earlier-identity check (revision 8)

Reassessed in revision 8: the patterns, their hashes, and their applicability are unchanged. The `workspace-rename` track's review found two gaps in FR-015. Taking the workspace's earliest outbox row overall let a workspace made on another service through, so the check now takes the earliest row among the current service's identities. Machines connected before the `identity:` keys existed, such as the owner's two on 0.4.0, had no record, so the current identity is recorded on the first read of `sync.json`, and an identity with no record counts as the current service's, as `workspace-rename`'s FR-004 says. Whichever track reaches `main` first adds the keys and the recording.

### Review round 1 of PR #110 (revision 9)

Reassessed in revision 9: the patterns, their hashes, and their applicability are unchanged. The review found a friction settlement sent in parts losing its global instruction, a rewrite that could need one more part, carried envelopes moving on a paused machine's later split, session names kept in instruction events' `details`, and identities recorded on reads. The fixes are in phase 2's learning; the spec now says each, and identities are recorded in write transactions and before sending, as the orchestrator decided for both tracks.

### Names, receivers, and resends (revision 10)

Reassessed in revision 10: the patterns, their hashes, and their applicability are unchanged. FR-005 now strips a session name from `details` only when no other workspace's session has it, receivers apply the same rule within their copies, and a recovery resend sends a carried operation again whole under its own op ID rather than splitting it. Revision 9 had to be prepared again after commits landed between its preparing and applying: nothing may be committed between those two steps.

### The review of #135 and #136 (revision 11)

Reassessed in revision 11: the patterns, their hashes, and their applicability are unchanged. The delete never renumbers an unsent row the service might hold, the service checks every scrubbed form it takes, and the receiver applies a delete whether or not its copy held the workspace; phase 2's learning has the detail.

### The pre-upgrade backup (revision 12)

Reassessed in revision 12: the patterns, their hashes, and their applicability are unchanged. The orchestrator chose the preferred fix for M2: the service writes its backup before an upgrade into `backups/`, named among the nightly backups, so it ages out with them, as the owner's "Let them age out" asks; off-site copies of the volume still keep a deleted workspace until the admin removes them.

### Round 2 of #135 and #136 (revision 13)

Reassessed in revision 13: the patterns, their hashes, and their applicability are unchanged. The orchestrator decided the delete never renumbers a row once scrubbed; a split before scrubbing stays only for unsent rows already past the limit as written, which the service can't hold. The delete carries only the current identity's rows, and a receiver retries a failed write to its own database rather than stopping the copy. Phase 2's learning has the detail.

### Round 3 of #135 and #136 (revision 14)

Reassessed in revision 14: the patterns, their hashes, and their applicability are unchanged. A retried delete says why and has a bound, and the copy keeps the name it removed for the retry; phase 2's learning has the detail.

### The re-check of #136 (revision 15)

Reassessed in revision 15: the patterns, their hashes, and their applicability are unchanged. A copy is rebuilt once for a delete its own database refuses, then stops for good; phase 2's learning has the detail.

### Merging main (revision 16)

Reassessed in revision 16: the patterns, their hashes, and their applicability are unchanged. Main's schema 8 table and location keys join FR-006's map; phase 2's learning has the detail.

### Phase 2 complete (revision 17)

Reassessed in revision 17: the patterns, their hashes, and their applicability are unchanged. Phase 2's learning records its manual verification.

### The owner's wording for T4.2 (revision 18)

Reassessed in revision 18: the patterns, their hashes, and their applicability are unchanged. The app says a refusal to the person in its own words, built from the refusal's details, where the CLI's message is written for agents.
<!-- cadre:pattern-seed:end -->

## Phase 1: Decisions, the local delete, the CLI, and the release check

### Inputs read

- The Pattern Seed and its reference constraints; `.cadre/workflow.md`, `product.md`, `guidelines.md`, `tech-stack.md`, and the general, HTML/CSS, JavaScript, and TypeScript styleguides; the full spec and plan (revision 5), through `context_read` for `P1`.
- `docs/product-decisions.md`, `GLOSSARY.md`, `docs/product/overview.md`, `docs/adr/` (0004, 0005, 0007, 0012, 0017, the README), `docs/design/desktop-app.md`, `docs/development/desktop-app.md`, `README.md`, and the docs-governance and domain-modeling skills.

### The wisp (FR-026, AC-016)

Run on 2026-12-04, before T1.1, in a throwaway `git clone` of `origin/main` (`1ba150b`) in `/tmp`, with a dummy track `wisp-dummy` of three phases; the clone was deleted afterwards. Its throwaway Cadre approvals stayed in the clone. Result: **both steps work**.

- **Basing and integrating on a branch other than `main`.** With the canonical checkout on `track/wisp-dummy` (a worktree of the clone), `execution_start` started an execution there, `worktree_create` for `T1.1` branched the task worktree from `track/wisp-dummy`'s HEAD, and `integration` fast-forwarded the task commit back into `track/wisp-dummy`. `worktree_cleanup` and the phase's verification and completion followed.
- **Carrying on from `main` after the merge.** The journal and state were committed on `track/wisp-dummy` as a checkpoint, the branch was merged into `main` with a merge commit, and its worktree removed. From the checkout of `main`, `project_status` read the same execution as valid with `P2` ready; `P2` started, its group completed with a commit on `main`, and its verification and completion were recorded. No new execution was needed. The only warning was a stale `.cadre/tracks.md`, which `tracks_render` regenerates.

So `implement` runs in a checkout of `track/workspace-delete`, and the journal must be committed on that branch before the merge to `main` (FR-026).

### Task observations

- T1.1 (`a9fe401`): the register entry and seven Changed notes, ADR 0023, the glossary, the overview, and notes on ADRs 0004 and 0005.
- T1.2 (`5babf48`): `orcnotes_core::deletion`, re-exported as `workspace::delete`, taking `&mut Store` because it sets `secure_delete` and checkpoints around its `BEGIN IMMEDIATE` transaction. `REMOVE` lists the statements in foreign-key order, after clearing the four session references global rows hold.
  - `workspace::find` turns `WORKSPACE_NOT_INITIALISED` and `WORKSPACE_NOT_FOUND` into `WORKSPACE_DELETED` through the record beside the connection's database (`conn.path()`).
  - `Store::open` finishes an owed checkpoint with a busy timeout of 0, so a command never waits on the app.
  - `tests/workspace_delete.rs` seeds two workspaces across every table with raw SQL through a `Store` (explicit global IDs skip the triggers), and places every table in a map of four kinds, with row groups for the eight mixed tables.
  - NFR-005, timed by hand with the ignored test: the reference workspace (1,000 entries, 10,000 versions, 20 sessions) deletes in 48 ms in release and 69 ms in debug.
- T1.3 (`7801e16`): `Kind::Person`, `orcnotes workspace delete <name>`, `HUMAN_ONLY` before anything is read, the summary and prompt written straight to the terminal, and `DELETE_NOT_CONFIRMED`. `main.rs` logs a `Person` command's refusals with no locator.
  - The tests drive the built CLI through `tests/support/terminal.rs`, a pseudo-terminal from `nix` 0.32.0's `openpty` (MIT, already in `Cargo.lock` through the core), a unix-only dev-dependency with the `term` feature; `Cargo.lock` gains one dependency line.
- T1.4 (`ffe2a8e`): the skill's rule and six rows, and `cli.md`'s Delete a workspace.
- T1.5 (`a207319`): `release-tools release-gate`, run first in both build scripts' preflight; on this tree it refuses, naming all three missing pieces.

### Decisions and corrections

- **The integration branch** `track/workspace-delete` was made from `origin/main` (`1ba150b`) and pushed after `task check` passed. This worktree is the canonical checkout on it. Each commit group goes to `track/workspace-delete` through its own pull request, from a branch at the group's commit; GitHub's merge commit then fast-forwards the canonical branch, keeping every recorded commit reachable.
- **ADR number:** 0023 was free on `origin/main` and every remote branch; PR #101 (`sync-service` phase 3) adds no ADR.

### The agreement search (T1.1, FR-022)

Searched every doc, ADR, the skill, `README.md`, `AGENTS.md`, `GLOSSARY.md`, and `.cadre/` file for workspaces that can't be deleted, the app changing no work, the CLI being only for agents, every consequential change taking a reason, and the service keeping every operation.

| Where | Outcome |
| --- | --- |
| `docs/product-decisions.md` | The new entry, and Changed notes on the six FR-022 names plus "Track an orchestrator's commitments, not documentation" ("Only the orchestrator writes to it"), which the search found. |
| `GLOSSARY.md` | Amended: Orchestrator (writes work; a person may only delete a workspace), Workspace, Outbox, and the new Record of deletions, Read-only copy, Erased operation, and Tombstone. |
| `docs/product/overview.md` | Amended: Workspaces (who deletes one), The desktop app ("changes no session, entry, or instruction" gains the one exception), and Sync (deleting a shared workspace). "Editing work … in the desktop app" stays out of scope. |
| ADR 0004 | Amended (dated note): the command, the `Person` kind, the flag, and the six codes. |
| ADR 0005 ("records why every consequential change happened") | Dated note: deleting a workspace keeps no reason and no history. |
| ADR 0007 ("changes no workspace, session, entry …") | Agrees until plan phase 4 adds the app's Delete; T4.1 amends it. |
| ADR 0017 ("keeps every operation for now") | Agrees until plan phase 2 builds the erase; T2.2 amends it. |
| ADR 0012 ("The CLI is for agents and refuses") | Agrees: the `Person` command refuses agents. |
| `docs/design/desktop-app.md` ("a read-only view for people") and `docs/development/desktop-app.md` (the views test, `task app:dev` safe on real data) | Agree until plan phase 4, whose T4.1 and T4.2 amend them. |
| `README.md` ("a read-only desktop app") | Agrees until a release ships the delete; amended then, straight to `main`, as the owner decided for README changes. |
| `skills/orcnotes/SKILL.md` | T1.4 adds the rule and the codes. |
| `AGENTS.md`, `CLAUDE.md` (line 3, "The app is a read-only view for people") | Agree until plan phase 4 adds the app's Delete; T4.1 amends both. The first search missed this line; the data-safety review found it. |
| `.cadre/product.md`, `guidelines.md` | Need the refresh below. |

### What the next Cadre refresh must change

- `.cadre/product.md`: Scope boundaries, "Workspaces": only a person deletes one, from the CLI at a terminal or from the app, and deleting a shared one deletes it everywhere. The desktop app's bullet: its one change to work is deleting a workspace from Settings › Workspaces. Domain language: Record of deletions, Read-only copy, Erased operation, Tombstone.
- `.cadre/guidelines.md`: Architecture: the `Person` command kind and `HUMAN_ONLY`; the app's Tauri commands gain `workspace_delete_preview` and `workspace_delete`, the second write to the database after connecting; the sync service replaces stored copies by op ID and erases a deleted workspace, still reading no body. Reliability: a delete keeps no backup, uses `secure_delete`, and retries its checkpoint.
- `.cadre/tech-stack.md`: the test-only pseudo-terminal crate T1.3 adds, with its licence.

### Reusable pattern candidates

- **A table map that fails on any new table.** Deleting an aggregate across a growing schema: read `sqlite_master`, require each table, or each group of a mixed table's rows, to be placed in a map of kinds, and seed every group so the test means something. A later schema change fails the test until someone decides where the new table's rows go.
- **A pseudo-terminal test, and dropping the `Command`.** `std::process::Command` keeps its `Stdio` file descriptors until it is dropped. A test that gives a child one end of a pseudo-terminal must drop the command after `spawn`, or reading the master never ends.

### Phase completion

- Commit: `a207319` (T1.5), the phase's last product commit.
- Verification: in track mode, the orchestrator's persisted authorization covers the phase's verification. Evidence:
  - the wisp's result, above;
  - the CLI tests, run against temporary `HOME`, `ORCNOTES_DATA_DIR`, `CLAUDE_CONFIG_DIR`, and `PATH`: `HUMAN_ONLY` from a pipe, with standard input closed, and with `--json`; the typed name deleting it at a pseudo-terminal; `WORKSPACE_DELETED`, then `orcnotes init` making a new workspace;
  - the release check refusing this tree, and the script tests showing a dry run stops at it. `scripts/release/dry-run.sh` itself wasn't run, because it reads the owner's updater key in `~/.orcnotes-release`;
  - `task check` passing before the push.

### Review round: the data-safety review of PRs #103 and #105

On 2026-12-04 the orchestrator relayed a data-safety review: #105 had 0 High, 3 Medium, and 5 Low findings, and #103 had 5 Low. All were fixed, with no new Cadre nodes, following `sync-service`'s review rounds. #103's fixes went to `wd/t1-1-decisions` and were merged up through `wd/t3-1-prototype` into this branch, so the stack keeps every recorded commit.

- **#105 M1, the two-workspace test:** the global groups now hold every global row, so a test checks that every row of every table falls into exactly one group (FR-006), and another compares every table after the delete with the table before it, less the workspace's rows, with only the named columns cleared. Nulling every global session reference now fails it, where before all 32 tests passed.
- **#105 M2, the standard-input guard:** `tests/support/terminal.rs` gains `run_piped_to_terminal`, with standard input a pipe and standard output the pseudo-terminal; piping the name in is refused with `HUMAN_ONLY`, and the workspace stays. Without `!stdin().is_terminal()` both tests fail.
- **#105 M3, a malformed record:** `finish_owed_checkpoints` is best-effort and returns nothing, so the store opens, `init` works, and the lookup degrades to `WORKSPACE_NOT_INITIALISED`, which it already did. A delete leaves a malformed record as it is and reports it unwritten. The store prints nothing: the core has no channel for notices, and the delete's own output names the file.
- **#105 Lows:**
  - the release gate refuses a tree where it can't read `cli.rs` or find `WorkspaceCommand`, and counts any `WorkspaceCommand::Delete` under `crates/orcnotes/src`; `build_linux.rs`'s stand-in repository gains a CLI without the command;
  - a checkpoint error after the commit reports the checkpoint owed;
  - the record's changes hold `deleted-workspaces.json.lock` (`flock`, through the core's existing `nix`). Its test holds the lock, waits until the delete commits, and finds no entry until it lets go; removing the lock fails it. A first version of the mutation only dropped the lock after taking it, which still blocked, so it proved nothing;
  - `WORKSPACE_ON_OTHER_MACHINE`'s `details.machine` is null when unknown, and the message still says "another machine";
  - tests for a trailing space, another case, and a Cyrillic lookalike letter, and for `WORKSPACE_NOT_LINKED` taking precedence over `WORKSPACE_DELETED` for a checkout whose remote a synced workspace shares.
- **#103 Lows:** ADR 0023 says "on a machine the admin removed", as FR-014 and FR-015 do; the glossary's Orchestrator says the one change a person makes is deleting a whole workspace, and Erased operation says a scrubbed operation keeps its change to the machine's global rows; the register says the service keeps scrubbed operations in place, and lists the earlier-identity refusal with its `identity:<machine id>` keys (FR-015) and AC-018's check on this Mac against a loopback service.
- **`AGENTS.md` and `CLAUDE.md`:** line 3, "The app is a read-only view for people", agrees only until plan phase 4. The agreement search above now says so, and revision 6 adds both files to T4.1's amendments.
- Not tested: the checkpoint-error mapping, since SQLite's checkpoint can't be made to fail on demand without a fault-injection seam.

## Phase 3: The app's prototype

### Inputs read

- The Pattern Seed; `docs/design/desktop-app.md` (Settings, Toasts, Visual design); the app's `tokens.css`, `fonts.css`, `SettingsGroup.svelte`, `SettingsRow.svelte`, `ActionButton.svelte`, `SkillManager.svelte`'s Remove… dialog, `Toaster.svelte`, and the Settings page's styles; the `quiet-neutral` prototype's README.

### Task observations

- T3.1 (`4103030`): a static page in `docs/design/prototypes/workspace-delete/`. It takes the app's own tokens and bundled fonts, copies the rules of the Settings group and row, the `danger` action button, the Remove… dialog, and the toasts, and switches between seven states with `?state=`. `shoot.mjs` screenshots each in headless Chromium, in light and dark at 360 and 1200 px: 28 PNGs over `file://`, with nothing served or opened on the desktop.
  - The first screenshots showed two things to fix: a fixed 120 px label column in the dialog's summary wasted width at 360 px, and a per-row `max-content` misaligned the values. A subgrid fixed both.
  - Two labels that aren't paths ("No repository" and "On arch-laptop") left the mono face, and the toast's two sentences went into one wrapping span.

### Decisions and corrections

- The prototype is static HTML on the app's tokens, not the app's components, so plan phase 4 builds the real components to it.
- The destructive button is the app's existing `danger` style, in the text colour, never the accent.

### The owner's review (T3.2, AC-017)

On 2026-12-04 the orchestrator showed the owner the list, the matched dialog, the toasts, and the sync refusal, and the owner answered: "Looks good, build it". There are no change comments, so plan phase 4 builds to the prototype as it stands.

### Reusable pattern candidates

- None beyond phase 1's.

### Phase completion

- Commit: `4103030` (T3.1).
- Human verification: passed. The owner reviewed the prototype on 2026-12-04, relayed by the orchestrator: "Looks good, build it".

## Phase 2: Deleting everywhere

### The gate (T2.1)

`sync-service` phase 3 (PR #101) merged on `main` as `daa4a426` on 2026-12-04, after green CI, relayed by the orchestrator. `origin/main` was merged into `track/workspace-delete` as `088cc49`, without rebasing, after #105 (`286108b`) and revision 8 (#108, `3c26aac`). `GLOSSARY.md` and `docs/product-decisions.md` conflicted only where both sides added text, and both sides were kept. The core's and the CLI's delete, contract, and skill tests pass on the merge.

### Inputs read

- The Pattern Seed, with revisions 6 to 8's notes; phase 1's learning.
- Phase 3's merged code on `daa4a426`:
  - **`orcnotes-core::sync::operation`:** `operation.part` is `OperationPart {of, part, parts, workspace_name, text}`, parts numbered from 1. `workspace_name` is set only for a workspace's snapshot, so the service can show it; a deleted workspace's parts become erased operations, so it goes with them.
  - **`orcnotes-core::sync::outbox::split_oversized`:** splitting happens at send time, to the machine's unsent operations over `SPLIT_OVER` (256 KiB). Each part gets a fresh op ID and the whole's `machine_seq` and the next ones; later unsent rows move up past them, and the whole's row is deleted, so only its parts' texts hold it. A part copies the whole's `workspace`, so a machine-level operation's parts have none. `PART_TEXT` is 192 KiB, leaving about 64 KiB under the limit for each rewritten part: far more than the `scrubbed` marker revision 7 needs, so the rewrite never needs more parts than the original. `resend_from` marks sent rows unsent when the service lost them.
  - **`crates/orcnotes/src/copies.rs`:** a receiver applies each other machine's operations into a separate copy database, `sync/machines/<machine>/`, through `operations::replay`, which records no outbox rows there. So there is no store of received envelopes: FR-011's received operations are the copy's rows and its `part:<of>:<n>` keys. A part short of the last is kept as text under `part:<of>:<n>` in the copy's `sync_state`, and the copy's cursor moves past it; the last part reassembles the whole, refuses one naming another machine, applies it, and deletes the keys. A copy's cursor never moves back except through `reset`; `rebuild_copy` refetches a machine's operations from the start, the pattern revision 7's re-pull adapts. Each copy has its own `apply.lock`.
  - **The service, `store.rs` and `ops.rs`:** `operations (seq, op UNIQUE, machine_id, machine_seq, workspace, kind, envelope, size, received_at)`, unique on `(machine_id, machine_seq)`, indexed on `workspace`. `ops::read` parses the whole envelope to check its kind and body version but stores envelope fields. A separate `workspaces (gid, name)` table keeps each workspace's name from `workspace.create`, a snapshot, or a part, so `erase_workspace` must delete the workspace's row there too (NFR-006). `store_ops` answers a repeat by op ID with its `seq`, and refuses `OP_CONFLICT`, `SEQ_CONFLICT`, and `SEQ_GAP`.
- None of this is a difference that changes the spec's behaviour, so no `revise` is needed; the two notes for the build are the service's `workspaces` row and the copy cursor's rewind for the re-pull.

### Task observations

- T2.1 (`sync-operations`):
  - `WORKSPACE_SHARED`, its contract pin, and its line in `cli.md` are gone. FR-006's map gives the workspace's outbox rows a kind of their own, erased, rather than refused.
  - `orcnotes-core::sync::operation` gains `workspace.delete` and `operation.erased`, a `scrubbed` marker on every body (left out of the JSON when absent), `scrubbed_body_version` (2 for the machine-level kinds and `operation.part`), and `readable_body_version`, which the CLI's replay and the service's `ops::read` now check against.
  - `orcnotes-core::sync::delete` holds the deleting machine's side: the refusals before a shared delete, then, in the delete's transaction, erasing, scrubbing, rewriting a machine-level operation's parts in place, removing the `shared:` keys, and recording the `workspace.delete`. Which `new` IDs to drop is read from the database: the global IDs that exist before the delete removes the workspace's rows and not after.
  - `orcnotes-core::sync::identity` holds the `identity:<machine id>` keys, revision 8's rule, and the recording on first read, which the CLI's context, the app's sync worker, and the delete itself call. `share_all` records the identity on connecting.
  - The CLI's replay applies a scrubbed operation with no acting session: `command_of` resolves none and carries nothing out, and the replay locator answers `NOT_IN_WORKSPACE` for a machine-level write with no session, which global writes already accept.
  - Tests: 9 more in the core's `workspace_delete.rs` (the identity rule's S2, I2, I3, I4 case, a switch, an identity with no record, recording on first read, a removed machine, the copy source, and a shared workspace on a machine that writes to no service), and 24 in the CLI's new `workspace_delete_shared.rs`, against the service in process, through a pseudo-terminal.

### Decisions and corrections

- **`scrubbed_operations`.** FR-009 names `workspace.delete`'s list `scrubbed`, and FR-010 names the body's marker `scrubbed` too. Bodies flatten their arguments, so the two clashed, and a `workspace.delete` couldn't be read back. The list is `scrubbed_operations` in the JSON, `scrubbed` in the code; ADRs 0015 and 0019 say so. The marker keeps its name.
- **Scrubbed envelopes as JSON.** `workspace.delete` carries them as JSON values, each checked with `Envelope::from_json` when it's written; a receiver reads each the same way.
- **`machine.add` takes no `--session`**, so it is never written in a session and never scrubbed in practice; it stays in the scrubbable kinds.
- **Copies of a workspace.** Phase 3 keeps other machines' workspaces in their read-only copies, which `--copy-from` can't name, and stores no received envelopes. So every copy of this machine's workspace has its `workspace.create` in this machine's outbox, which is all `WORKSPACE_COPY_SOURCE` reads.
- **A machine that writes to no service** (never connected, or one that left) still erases a shared workspace's outbox rows and keeps its machine-level writes scrubbed, but records no `workspace.delete`: there's no identity to write it as, and a service it left keeps the workspace, as FR-014 says of a service left by a switch.
- **Two refusals that can't happen while phase 3's sizes hold**, each rolling the delete back with `STORAGE` rather than losing an operation's place: a rewrite that would need more parts than the original, and a `workspace.delete` part over the service's limit (one scrubbed envelope within about 16 KiB of 256 KiB).
- **Not yet covered by a test:** a part left over by a rewrite. Scrubbing a 300 KiB operation removes far less than one 192 KiB part, so no real write leaves one; the path is the same erase every other row takes. T2.6's (T2.4's before revision 16) AC-005 seeds the checkpoint with a `blocker_finished` item that T2.1's test doesn't.
- T2.2 (`service-erase`):
  - `orcnotes-sync-server`'s `store_ops` checks the owner before storing a `workspace.delete`, stores a later operation of a deleted workspace erased, and calls `erase_workspace` on the delete's last part, all in the send's transaction under `secure_delete`. The erased envelope comes from the core's `sync::delete::erased`, shared with the deleting machine.
  - Schema version 3 adds `checkpoint_owed`, the flag FR-012 asks for while the TRUNCATE checkpoint is owed; it's retried after each send that stores a delete and when the service opens its database. The migration backs the database up first, as every one does.
  - The service's `workspaces` row of the workspace goes with the erase, so the overview stops listing it and no row holds its name.
  - The client treats `WORKSPACE_ON_OTHER_MACHINE` as a refusal waiting can't fix, and `sync now` tells the agent to ask the user.
  - NFR-005, timed by hand with the ignored test in release: erasing 11,020 operations of one workspace takes 130 ms.
  - Tests: 17 in the service's new `tests/erase.rs` and one in the client's new `tests/permanent.rs`. `ops.rs`'s `given_no_machine_token_when_a_large_send_comes_then_it_is_refused_as_unauthorised` reset its connection once in a full run and passed three times alone; it doesn't touch this change.

### Review round 1 of PR #110 (T2.1)

On 2026-12-04 the orchestrator relayed the review of #110 at `b1b2427`: 1 High, 4 Medium, and 5 Low, and CI red on Linux. All were fixed on `wd/t2-1-sync-operations`, test first; the spec changes go through revision 9.

- **High, a friction settlement sent in parts:** its parts carry the workspace, so they were all erased and its global instruction left the stream. The delete now rebuilds each complete operation of the workspace sent in parts, and rewrites a friction settlement with a global or harness instruction in place as its scrubbed `instructions.add`, naming no workspace.
- **Medium:**
  - a rewrite that would need one more part (a marker's 70 bytes on two full parts) now fits the original count, each slice growing up to the service's limit less the part's envelope (`sync::delete::fit`, with unit tests at that boundary);
  - the delete splits the machine's unsent operations over the limit in its own transaction, before recording, so a paused machine's later send doesn't move a carried envelope's `machine_seq`;
  - CI: a single argument over 128 KiB is refused on Linux (`E2BIG`), so the tests seed their large writes in process, through `Context::with_store` and `Context::with_cwd`, recording them as the binary does;
  - `instruction_events.details` lists the sessions a removed instruction was pending in, by name. The delete removes the workspace's session names there, locally and in any `machine.snapshot` in the outbox, which is kept scrubbed at a new body version, whole or rewritten in parts. It removes a name only when no session of any other workspace has it: `details` names no workspace, and the delete must never change what belongs to another workspace, so a shared name stays (the orchestrator's correction of the first fix). Sessions of workspaces deleted earlier are gone, so they can't keep a name.
  - **For a later revision:** revision 9, approved before this correction, says a same-named session of another workspace loses its name; the next revision must say it keeps it, and should recommend that new `details` name sessions by global ID, so a later delete removes exactly its own.
- **Low:**
  - an oversized scrubbed envelope in a `workspace.delete`: proposed in revision 9;
  - parts left without the rest that name one of the workspace's sessions are erased and listed;
  - the CLI sends after a person's delete and prints its `Sync:` line, and says when a service this machine left keeps the workspace (`Deleted.left_service`);
  - identities are recorded in the CLI's write transactions, in the delete's, and in the transaction a send opens before sending, never on a read; the app records only through its sends (the orchestrator's decision, for this track and `workspace-rename`);
  - tests isolate each recording path (a write that skips the network; `sync now` with no write; a read records nothing), and a core test seeds a part left over by a rewrite (an operation whose holds take two parts).

### Re-review of PR #110 at `62e57ae`

The orchestrator relayed the re-review: the High, M3, M4, and every Low held; the M1 and M2 fixes each left a Medium.

- **M1's widened part was too large to carry.** `fit` widened a part up to the service's limit, and the `workspace.delete` carrying it then passed the limit and refused. It now cuts even slices of about the whole divided by the part count, each capped so the part fits inside a `workspace.delete` (`DELETE_SHARE` less the part's envelope). An end-to-end core test sends a global instruction in two nearly full parts and checks that every part and delete stays within the limit; the old `fit` fails it.
- **M2's split came before the scrub.** The marker could take an unsent row over the limit after the delete's split, and the next send's split then moved a carried envelope's `machine_seq` (the reviewer's probe: `op-small-11` carried at 11 became 12). The delete now scrubs and rewrites first, then splits, then reads what it carries from the outbox rows as they finally stand. Tests keep the probe, for a global instruction and for a `machine.snapshot` ten bytes under the limit, each with a later small operation and a send's split after the delete; the old order fails both.
- **Lows:** the sequence-number test now queues a later small operation and runs a send's split after the delete; a CLI test covers the line after a leave, removing the machine, letting a write learn it, and disconnecting.

### T2.2 and T2.3 after revisions 9 and 10

- **T2.2 (`8b1d4c4`, `4f8f3e5`):** option 1, which the orchestrator chose. A scrubbed envelope too large to share a `workspace.delete` goes in a share of its own, which the machine and the service accept up to 256 KiB plus 16 KiB (`LONE_DELETE_OVER`); a `workspace.delete` is never split. An unsent row kept whole past `DELETE_SHARE` is split in the delete (`outbox::split_over`). A recovery resend never splits a row a recorded `workspace.delete` carries: it goes again whole under its own op ID, and the service accepts an operation marked scrubbed from its own machine within the same bound, still refusing an unmarked one, or one from another machine, over 256 KiB. The near-limit table (10, 100, 300, 600 bytes under, unsent and sent) is tests. A sent row kept scrubbed near the limit stays in the outbox a little over 256 KiB, carried by the delete.
- **T2.3 (`6c8cdd4`, `fd52e90`, `e514627`):** `orcnotes_core::sync::apply_workspace_delete`, applied into the sending machine's copy in place of replay. Phase 3 keeps no received envelopes, so a copy's rows and its `part:` keys are all a receiver holds of a workspace. A copy keeps each unfinished part's arrival `seq` and body version as JSON in its key; a rewritten part that meets earlier ones drops them and the copy pulls its machine's operations again from the first, rewinding its cursor under its `apply.lock` (adapted from `rebuild_copy`), in `sync now` and the app's worker. A bare-text part from an earlier build, with no `seq`, stops the copy instead. Revision 10: the copy's global instruction events lose the deleted workspace's session names by the deleting machine's rule, judged within the copy. `Env::in_process` in the CLI's test support seeds large writes without a huge argument.
- **Applying a revise:** a commit landing between preparing a revise and applying it makes Cadre refuse the apply, and a fresh prepare gets a new digest. Revision 9 was prepared three times for this; nothing is committed between the two steps now.

### Review of PRs #135 and #136 (at `ad55c1c` and `fd52e90`)

The orchestrator relayed 1 High, 7 Medium, and 6 Low; each was fixed on the PR that owns it, test first, and every new test fails with its fix undone.

- **#135:** the `DELETE_SHARE` split is gone, since the service may hold an unsent row of 240-256 KiB after a send that timed out; such a row stays whole and is carried, replaced by op ID. A row the marker takes past the limit is still split, and its first part keeps its op ID, so a service holding it takes the part as a repeat. The service refuses a scrubbed form naming another machine or workspace, that is itself a delete, is too large, or has another `machine_seq` (`SCRUBBED_REFUSED`), and a delete of a workspace no stored operation names (`WORKSPACE_UNKNOWN`); an owed checkpoint is retried after every send; an operation marked scrubbed past 256 KiB is taken only as a repeat of the stored one. The docs say the pre-upgrade backup and off-site copies keep a deleted workspace. The delete names its writer on #135.
- **#136:** #135's head came in by merge (`57a64da`). The receiver now looks for a received row of the workspace in its own database on the last part whether or not the copy held it, as a copy rebuilt after the erase doesn't, recording it under the own database's name (H1); it blanks the `was` name of copy sources in its own outbox (M3; sent ones keep the name on the body-blind service); it checkpoints both databases, and the record of deletions names the copy whose checkpoint is owed, retried per database (M4). `repull` keeps `REPULL` until the pull finishes and resumes from where the cursor stands (M6). A copy holding a part from before the upgrade is stopped to be rebuilt at the next Sync now, and a delete a machine sent of a workspace its copy doesn't hold is ignored and logged (L5). M5 is `e514627`.
- **M7 waits:** #122's `folder:<gid>` and `located:<gid>` keys go with a delete once `main` with #122 is merged in.


### Round 2 of PRs #135 and #136 (at `9f2a3f9` and `9604141`)

The orchestrator relayed 1 High, 2 Medium, and 5 Low. All were fixed, test first, with every new test checked against its fix undone: #135 at `e6d7116` and `09dcac8`, and #136 at `ea1aa3f` after #135 came in by merge (`fd5dd49`). The spec changes go through revision 13.

- **High, a switch of service:** a delete carried every row of the workspace in the outbox, including rows of the machine's earlier identities, which the new service refuses, so the workspace stayed there. The delete now carries only rows whose machine is the current identity and scrubs the rest locally. The CLI test switches services and checks the new one erases the workspace (AC-011).
- **Medium, renumbering:** the delete never renumbers a row after scrubbing. A carried row whose scrubbed form passes 256 KiB goes alone in a share at its own op ID and `machine_seq`, within 256 + 16 KiB, from its own machine only. The service replaces the operation if it holds it, stores it if its `machine_seq` is the machine's next, and refuses it otherwise. The split before scrubbing stays, but only for unsent rows already past the limit as written: the service can't hold those, and nothing after them has been sent, so renumbering them moves nothing it holds. Without that split, a 300 KiB unsent row couldn't be carried at all. Tests: a send that timed out (the service holds X, not Y), a row never sent, and a row that isn't the next one.
- **Medium, pruning:** backups are ordered by the time they were taken: a nightly backup counts as `<date>T030000Z`. The file just written is never pruned.
- **Lows:**
  - the backup's location in `docs/operations/sync-service.md`;
  - tests for `permanent()`'s `WORKSPACE_UNKNOWN` and `SCRUBBED_REFUSED`;
  - the store's exemption for oversized operations, now limited to a lone delete;
  - on #136, a pull again removes `REPULL` only if it still names where the pull began;
  - "ignored" judged on the copy and the linked workspace together;
  - a failed write to the own database on a delete's last part no longer stops the copy. The copy waits and pulls the delete again (`Outcome::Retry`). A pull again that meets the failure ends there with its markers kept: the marker it sets often equals the one it started from, so cleaning up at the end would have lost the retry, which the first fix did.
- **Mutation gaps closed:** the own database's owed checkpoint, a pull resumed from the cursor, a marker changed during a pull, and the store's check for a stored operation of another workspace.
- **Testing a failed write:** a held write lock fails the whole batch, because the cursor write at the end of `copies::apply` also needs the own database. A trigger that refuses `DELETE` on `workspaces` fails only the delete's write.

### Round 3 of PRs #135 and #136 (at `1519cb2` and `8b3cdd8`)

The orchestrator relayed two Mediums on #136 and two Lows on #135; the owner chose "Fix, light check, merge". All were fixed with every new test checked against its fix undone: #135 at `67d58bb`, #136 at `05a7b30` after #135 came in by merge. The spec changes are revision 14.

- **A permanent own-database failure wedged the copy silently.** `Outcome::Retry` now carries a `Retrying` (`machine`, `seq`, `tries`, `why`), stored in the copy and reported by `apply`, `repull` (which now returns `Pulled`), `sync now`, `sync status`, and the app's log. After five tries the copy stops under the rebuild version, so the next Sync now rebuilds it and tries again rather than waiting for another version of Orc Notes; a success clears the retry. Every attempt counts, and a sync can make two (the page, then its pull again), so five tries pass in a few syncs.
- **The retry lost the copy's name.** The first try commits the copy's removal before the own database fails, so the retry found nothing there and judged the delete ignored, with no copy in the record. The copy's transaction now keeps the name under `delete_pending:<gid>` until the record names it.
- **Testing a failure with nothing linked:** with nothing linked, the own database's only write is blanking copy sources, so a sent `workspace.create` row from another identity, naming the workspace as its source, with a trigger refusing `UPDATE OF envelope` on `sync_outbox`, fails it without touching sends. `init --from` can't name another machine's workspace, since the copies live in their own databases.
- **#135:** a marked operation stored new at the next `machine_seq` must name in its marker a workspace this machine first sent; a test covers the backup just written surviving a same-date nightly run with one kept.
- **AC numbers:** check a criterion's number against the spec before citing it; round 2's "AC-011" was AC-010.

### The re-check of PR #136 (at `05a7b30`)

#135 merged into `track/workspace-delete` and #136 was retargeted there. The re-check found one Medium in round 3's retry bound; the owner chose "Fix it, then merge".

- **A rebuild wiped the try count.** A copy stopped under the rebuild version is deleted and fetched again at the next Sync now, so a database that can never be written stopped, rebuilt, and stopped again at every few syncs, refetching all of history each time. The rebuild now marks the fresh copy with the delete's `seq` (`copy_rebuilt_for`). Tries that run out again at that `seq` stop the copy under `own-database`, saying a rebuild didn't help. Sync now never rebuilds such a copy: it sets it to pull the delete again with one try left, so a fixed database applies it at the next Sync now and a broken one stops it again at once. A success clears the mark.
- **Counting rebuilds in a test:** a rebuild starts the copy's database afresh, so a key written into the copy after the stop shows by its going whether a later sync rebuilt it.
- **Contract:** a `retrying` item's shape is pinned in `sync status`, from a copy holding the state a refused delete leaves, written from the real `Retrying` type.

### Merging main (`5b76cce` and `52b6a9a`)

- **FR-006's map test caught main's new table.** After the merge, `then_every_table_is_in_the_map` failed on `workspace_renames` alone, as designed: a table added later must be placed. Its rows hold former names, so a delete has to remove them; the `folder:`, `located:`, and `location:` keys in `sync_state` hold paths, which no map test reads, so they are named in FR-006 by hand.
- **Main's rebuilding marker and our stops.** Main's resolver skips a copy carrying the `rebuilding` marker; our `rebuild` stop writes `copy_rebuilt_for` before the rebuild, and Sync now retries an `own-database` copy rather than rebuilding it.
- **Read copies read-only.** Listing `retrying` through a read-write open failed main's test of a copy that won't open; it reads through `orcnotes_core::read_only::open` now.
- **Desktop isolation tests** pass only through `scripts/test-desktop.sh`, which points every real-data path nowhere; `cargo test -p orcnotes-desktop` alone fails three of them.

### Phase 2's manual verification (T2.8)

Run on 2026-12-08 on the owner's Mac, at `0f08bd4` (`track/workspace-delete` after #162), with a temporary `HOME`, `ORCNOTES_DATA_DIR`, and `CLAUDE_CONFIG_DIR`. Nothing on the owner's machines, real data, or a real service was touched.

- **The two-machine tests pass,** with the service in process: `tests/workspace_delete_round_trip.rs` (58), `receive_delete.rs`, and `workspace_delete_shared.rs`, all within `task check`.
- **Their end state, every table read,** after AC-005's round trip (machine A deletes `turnip-secret` with some of its operations unsent, B syncs afterwards), scanning every value of every table for the word the workspace's name and work all hold:
  - the service: 10 tables, 7 with rows (`connect_tokens` 2, `events` 5, `machines` 2, `operations` 33, `service` 1, `sqlite_sequence` 1, `workspaces` 1, B's own). Of the workspace's operations, 19 are `operation.erased` and 4 are the `workspace.delete`'s parts, its tombstone. No row holds the workspace's name or work;
  - A: 40 tables, 9 with rows (`friction_policies` 1, `friction_policy_events` 1, `instruction_events` 5, `instructions` 4, `machines` 1, `skill_acks` 1, `sqlite_sequence` 16, `sync_outbox` 31, `sync_state` 4): its machine-level instructions and policies, and an outbox of erased and scrubbed operations. None holds it;
  - B's own database: 40 tables, 10 with rows, its own workspace (`workspaces` 1, its workflows, statuses, and transitions, `instructions` 2, `sync_outbox` 2, `sync_state` 6). None holds it;
  - B's copy of A: 40 tables, 7 with rows (`friction_policies` 1, `friction_policy_events` 1, `instruction_events` 5, `instructions` 4, `machines` 1, `sqlite_sequence` 14, `sync_state` 2, the copy's cursor and as-of time): A's machine-level work only, scrubbed. None holds it;
  - B's record of deletions names `turnip-secret`, with its copy's checkpoint done.
- **The release check passes on this tree:** `cargo run -p release-tools -- release-gate` printed "the workspace-delete release gate passes". The full dry run, `scripts/release/dry-run.sh`, wasn't run, as the orchestrator decided: it builds and installs the app through the owner's Homebrew and touches the release setup, and the plan's check names only the release gate.
- **`task check` passes on this Mac.**

Phase 2's tasks after revision 16 merged as #148 (T2.4, at `574331a`), #149 (T2.5, at `7cd2439`), #158 (T2.6, at `83a2071`), and #162 (T2.7, at `0f08bd4`), each after review and with CI green at its head. The execution started at plan revision 16 (`2026-12-08T03-50-23-929Z`) records each.
