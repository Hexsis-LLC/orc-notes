# Incremental Learning: Let agents rename a workspace

Never overwrite an earlier phase. Each phase begins by reading the learning of every declared dependency phase. A root phase reads the marked Pattern Seed section below. Parallel sibling phases do not assume or consume each other's learning.

<!-- cadre:pattern-seed:start -->
## Pattern Seed

<!-- cadre:memory:start -->
{"schemaVersion":1,"specRevision":5,"planRevision":6,"patterns":[{"path":"patterns/actionable-refusals.md","sha256":"4800e090b4116ccb21e0422830a3fb237203c38ec528437347c90e99b952b9b9"},{"path":"patterns/core-invariant-guards.md","sha256":"1ed7607a0d9b093d6b28f9b8899a113d56acf9bb17548465ae78d7b61505468d"},{"path":"patterns/scope-guards-to-the-change.md","sha256":"cc2c8f4eb6a50fcdf79bd9b59d140545563c8a26562f94bbf2d8e65820bb5db3"}]}
<!-- cadre:memory:end -->

Record every applicable pattern as {"path":"patterns/<slug>.md","sha256":"<SHA-256 of exact approved bytes>"} in the patterns array. Keep the human-readable relevance and constraints below synchronized. An empty array means no existing pattern applies, never missing research.

- Spec revision: 5
- Plan revision: 6

| Pattern | Relevance to this track | Constraints to carry forward |
| --- | --- | --- |
| `patterns/actionable-refusals.md` | New and changed refusals: `WORKSPACE_RENAMED`, `WORKSPACE_ON_OTHER_MACHINE` (another machine's workspace, or one first shared under an earlier identity), `WORKSPACE_NAME_TAKEN` for a former name, `NO_CHANGE`, and `WORKSPACE_MISMATCH`'s narrower meaning. | `WORKSPACE_RENAMED`'s advice gives the exact command for each input in backticks (`--workspace <new>`, the command without `--workspace` inside a repository, `orcnotes://<new>/…`, `--copy-from <new>`, `orcnotes workspace link <new>`) and `details.now`. The earlier-identity refusal can't be cleared by the agent, so its advice says the user decides, quoting no command. A test extracts that advice and runs it in temporary folders and `PATH`, then checks the command succeeds. `WORKSPACE_NAME_TAKEN` names the workspace on this machine that holds the name, or held it as a former name, so the agent can choose another. List new codes between `NOT_INSTALLED_CLI` and `STALE_SESSIONS` so the skill test reads them. No refusal may block the command that clears it: a rename never needs the old name to be free. |
| `patterns/core-invariant-guards.md` | Unique names and reserved former names are core rules that `init`, `workspace rename`, and replay can each break. | Put the checks in the core. The name checks run on every path, replay included. The ownership checks (another machine's workspace, an earlier identity) are a core function that the rename's command handler calls only when its `Context` isn't replaying (`Context::is_replaying()`). Replay runs the same handler, and sets `received_at` on every workspace it applies. Check uniqueness, ignoring case, against live names and former names on every path that sets a name: `init` (named, `--name`, default), `rename`, and replay of `workspace.rename`. Test that every refused rename leaves nothing changed, with only the refusal log's row written. |
| `patterns/scope-guards-to-the-change.md` | The former-name lookup and reservation must apply only where the name can still mean the renamed workspace. | A live workspace with the name always wins over a former name, and a former name over the record of deletions. A workspace may take back its own former name. The service's name change applies only to the workspace's first sender, and never to an erased workspace. The earlier-identity check counts only identities on the current service. Test both ways: the guard fires on the renamed workspace's former name, and stays quiet on an unrelated name and on the workspace's own former name. |

### Reference: constraints from `sync-service` and `workspace-delete`

The track declares no Cadre dependency: the orchestrator's choice, as for workspace-delete, because it would hold the whole track until `sync-service` completes. Plan phase 2 gates on `sync-service` phase 3 being merged on `main`. These constraints, read on 2026-12-04, are reference material. Before building on one, reread its source. If the hash differs, reassess the constraint and record the change in the phase learning.

| Source | SHA-256 when read |
| --- | --- |
| `.cadre/tracks/sync-service/spec.md` | `e542e3cc5ab9d2e74c56a2d922210d34de047897c235d1115b248f678f576b1c` |
| `.cadre/tracks/sync-service/learning.md` | `b9ee109bb67b7973a8c3a95fd2906a65ef18749094c0ff68857d94b3fba034c4` |
| `.cadre/tracks/workspace-delete/spec.md`, revision 7, on `track/workspace-delete` at `286108b4` | `9676f3d42799940dad114e149254aaa9f49753d7ddece92ce0f1f0c63cec20fc` |
| `.cadre/tracks/workspace-delete/learning.md`, on `track/workspace-delete` at `286108b4` | `e01a438d75e4da15404cc57b3f29c4c18e2b8961f1bf118d66c46d9782c4ff10` |
| `.cadre/tracks/workspace-delete/spec.md`, revision 8, on `wd/revise-8` (PR #108) | `9a85adf0ced137fbd9fd69c71c5275b9a37f4d01db8a8107c6e0be659d5c062c` |
| `.cadre/tracks/workspace-delete/learning.md`, on `wd/revise-8` (PR #108) | `f95a3b0130b7e71637c93c2ecb4c1f0ead5f8e5c59f12ab959b9dcdda6a449c5` |

Workspace-delete's revision 7 has merged into `track/workspace-delete` (`286108b4`), not yet `main`. Its revision 8, in PR #108, counts only the current service's identities in the earlier-identity check and requires the record for older connections, as this track's FR-004 does; both tracks share one check. Its rewrites of `operation.part` operations (its FR-010) apply only to machine-level operations written in a deleted workspace's sessions. A `workspace.rename` is workspace-scoped: a delete turns it into an erased operation whole, sent in parts or not, and never rewrites it.

| ID | Constraint | Source |
| --- | --- | --- |
| `sync-service-relays-without-rules` | The service stores, numbers, and relays operations and never runs the rules (FR-016, ADR 0017). On PR #101 at `558e85a`, it reads a body in one place only: the workspace's name from `workspace.create`, `workspace.snapshot`, and a part's `workspace_name` (`ops::read`), upserted into `workspaces (gid, name)` in `store.rs`. A rename's `to` joins that one place. | `sync-service/spec.md` |
| `sync-envelope-strict` | Each kind carries a body version, and readers for earlier versions are kept. `Envelope::from_json` refuses unknown fields, and the service refuses an unknown kind (`UNKNOWN_KIND`) or a schema outside its range (FR-016, NFR-008, ADR 0019). `workspace.rename` is an addition at version 1. The deploy guide builds the service from a release tag and upgrades it before the machines. The owner's own service redeploys from `main`, which is their setup, not the documented rule, so the notes of the first release with schema 8 say to upgrade the service first. | `sync-service/spec.md` |
| `sync-write-never-refused-offline` | An unreachable service never refuses a write. It commits locally, is queued, and the CLI says `Sync: sent.` or `Sync: queued, …` (NFR-002, FR-017). | `sync-service/spec.md` |
| `sync-replay-checks-again` | The approved design has replay check names resolving, uniqueness, ownership, the workflow graph, finish checks, `HUMAN_NOTE_REQUIRED`, and `expect`, and never judge holds again (FR-019). On `main` and in PR #101, replay checks no `expect` yet; that is `sync-service` T5.1 and T5.2. A replayed rename checks the name's validity and that it is free, and makes no ownership check (spec FR-004, FR-012). | `sync-service/spec.md` |
| `sync-read-only-copies` | Phase 3 applies other machines' operations into a read-only copy per machine (`sync/machines/<machine>/`, `orcnotes::copies`) through `operations::replay`. A copy that can't apply an operation stops, says why, and starts again on another version. Phase 4 folds the copies into the main database (FR-018, FR-019; PR #101 at `558e85a`, `crates/orcnotes/src/copies.rs`). | `sync-service/spec.md`, PR #101 |
| `sync-snapshot-same-schema` | A snapshot applies only at its writer's schema until migration on arrival is built (ADR 0019; `operations/mod.rs`, pinned by `tests/replay.rs`), and a snapshot queued at connect keeps its schema (`sync::outbox::record`). Schema 8 therefore needs migration on arrival in plan phase 1, and copy tests across the bump before the integration branch reaches `main` (spec FR-016, FR-024). | `docs/adr/0019-typed-sync-operations.md`, `sync-service/spec.md` (NFR-008) |
| `sync-pause-and-another-service` | Disconnecting is a pause: a paused machine records writes and sends them on connecting again to the same service. Connecting to another service is a fresh first connect, whose snapshots carry each workspace's current rows (decision "Treat disconnecting as a pause"; `sync-service` T3.2, T3.3). | `sync-service/learning.md` |
| `sync-tests-in-process` | No test touches the real data folders or `~/.claude`. Service tests start the service in process on a random port with a temporary database, and tokens are made at runtime (NFR-001, NFR-009). | `sync-service/spec.md` |
| `delete-other-machine` | A workspace with `received_at` set belongs to its machine and is refused with `WORKSPACE_ON_OTHER_MACHINE`. The service acts only for the machine that first sent the workspace's operations, and a machine refuses a workspace it first shared under an earlier identity, using `identity:<machine id>` keys (FR-012, FR-013, FR-015). The rename shares the code, the keys, and the lookup. Its earlier-identity rule counts only the current service's identities, and recording older connections' identities is required whichever track lands first (spec FR-004). | `workspace-delete/spec.md` |
| `delete-table-map` | FR-006's test fails on any table not placed in its map. Whichever of `track/workspace-delete` and `track/workspace-rename` reaches `main` second must place `workspace_renames` in it. | `workspace-delete/spec.md` |
| `delete-record-and-precedence` | The record of deletions, `deleted-workspaces.json`, gives `WORKSPACE_DELETED` for a recorded name or path, with a live workspace winning (FR-007, FR-008). Former names sit between a live name and the record. | `workspace-delete/spec.md` |
| `delete-erases-outbox` | Deleting a shared workspace turns every outbox row of it into an erased operation, and the service erases every stored one, a queued or sent rename included (FR-010, FR-012). | `workspace-delete/spec.md` |
| `delete-view-key` | The app's remembered view is the `orcnotes.view.<workspace>` key, keyed by name, which a delete removes (FR-019, FR-020). A rename moves it. | `workspace-delete/spec.md`, `workspace-delete/learning.md` |
### Review round 1 of PR #107 (revision 3)

Reassessed in revision 3: the three patterns, their hashes, and their applicability are unchanged. The review found 1 High, 4 Medium, and 6 Low issues, and the constraints gain:
- **Snapshots across a schema bump.** Replay refuses a snapshot from another schema, and queued snapshots keep theirs, so a schema bump strands them for good. Migration on arrival is built in plan phase 1, and copies are proven across the bump before a release (FR-016).
- **A re-added machine.** The service refuses a rename from a machine other than the first sender, which would hold every later operation, so the machine refuses locally for a workspace first shared under an earlier identity, as the orchestrator decided (FR-004).
- **The refusal log's workspace.** `main.rs` keeps a workspace only when `workspace::find` returns one, which a former name doesn't, so the refusal log resolves a former name (FR-009).
- **Replay checks no `expect` yet.** That is `sync-service` T5.1 and T5.2. This track only records `Expect::WorkspaceRename` (FR-011, FR-012).
- **Task order.** The operation needs the CLI's command, so T1.4 depends on T1.3.
- **History table.** `workspace_renames` is a history table with `op`, `written_on`, `applied_at`, and a `history_trigger`, no `gid`, and an index on `from_name`.
### Review round 2 of PR #107 (revision 4)

Reassessed in revision 4: the three patterns, their hashes, and their applicability are unchanged. Workspace-delete is repinned to its revision 7. The review found 1 High, 3 Medium, and 7 Low issues, and the constraints gain:
- **Replay sets `received_at`.** `operations::reconcile` and `sync::snapshot` mark every workspace replay creates or applies as received. So the ownership refusals live on the CLI's write path only, and replay never makes them (spec FR-004, FR-012).
- **The earlier identity, per service.** Look at the earliest outbox row among the current service's identities, not the earliest overall. Otherwise a machine that was on S2, then S1, then re-added to S1, passes the check and the service refuses (spec FR-004).
- **An integration branch.** A note in `release.md` would have frozen releases from `main`, so phases 1 to 3 merge into `track/workspace-rename`, which reaches `main` once AC-010 passes (spec FR-024).
- **The refusal log reads `details.now`** for `WORKSPACE_RENAMED`, so names given as arguments log the right workspace (spec FR-009).
- **The service's name, from every source.** On PR #101 the store takes a name from any machine's create, snapshot, or part, so the first-sender rule covers every source (spec FR-013).
- **A real older snapshot.** A schema 7 snapshot fixture is captured before the schema changes (spec FR-016).
### Review round 3 of PR #107 (revision 5)

Reassessed in revision 5: the three patterns, their hashes, and their applicability are unchanged. Round 3 was a full round, and the owner chose "Fix, light check, merge": the orchestrator checks this revision's diff, and no fourth full round follows. The constraints gain:
- **Replay runs the CLI's handler.** `operations::replay` builds the CLI's `Command` and runs `commands::run` in a replaying `Context`, so the ownership check is skipped by the handler when replaying (`Context::is_replaying()`), and tested both ways (spec FR-004, FR-012).
- **The current identity is the connection's.** It is recorded in the CLI's first write transaction or before a send, never on a read of `sync.json`, which the app also makes (spec FR-004).
- **One shared identity check**, with the per-service rule, replacing an older one if it reached `main` first (spec FR-004).
- **A rename is whole.** `--reason` is capped at 2,000 characters, so a rename is never sent in parts and the service can read it (spec FR-001).
- **A rename is never a delete** in the app: only `WORKSPACE_DELETED` or `WORKSPACE_NOT_FOUND` count (spec FR-017).
<!-- cadre:pattern-seed:end -->

## Phase 1: Decisions, schema 8, the command, and former names

### Inputs read

- The Pattern Seed above: `patterns/actionable-refusals.md`, `patterns/core-invariant-guards.md`, and `patterns/scope-guards-to-the-change.md`, at the hashes in its memory block.
- The `sync-service` and `workspace-delete` reference constraints above, reread for phase 1: `sync-service` phase 3 (PR #101) is on `main` (`daa4a426`), so its copies, `ops::read`, and replay were read as merged.
- Code read before building: `crates/orcnotes-core/src/workspace.rs`, `schema.rs`, `sync/{operation,outbox,scope,settings,snapshot}.rs`, `crates/orcnotes/src/{cli,context,main,expect}.rs`, `operations/{mod,map}.rs`, `commands/{workspace,changes}.rs`, and `crates/orcnotes-sync-client/src/send.rs`.

### Task observations

- **T1.1** (`5f97489c`): the register entry, two Changed notes, ADR 0024, notes on ADRs 0002 to 0005, and Former name in the glossary. The agreement search covered `docs/`, `README.md`, `GLOSSARY.md`, the skill, `AGENTS.md`, and `.cadre/{product,guidelines,tech-stack}.md`. ADR 0002 and ADR 0003 got notes, and the two register entries got Changed notes. `docs/product/overview.md`, the skill, and `.cadre/` agree, so the next refresh needs no `.cadre/` change for this track.
- **T1.2** (`4b18bf8a`): schema 8, `workspace::rename`, `check_rename_owner`, former-name lookups, `init`'s reserved names, and `sync::identity`. The schema 7 snapshot fixture was captured first, from `f48ddf26`. The tests were written after the code in this group (46 tests).
- **T1.3** (`b6c5bd9c`): the command and its output, `show`, `list`, `changes`, exact advice in `main.rs`, and the refusal log from `details.now`. Tests first: 27 tests, 25 seen red.
- **T1.4** (`2bc0206c`): `workspace.rename` v1, its mapping both ways, `Expect::WorkspaceRename`, and the snapshot carrying `workspace_renames`. 15 tests, written after the code.
- **T1.5** (`fccf4758`): `snapshot::migrate`, with a step from 7 to 8, called by replay. Tests first: the fixture tests were seen red.
- **T1.6** (`1ee2beca`): the skill's rename rules, and "Rename a workspace" in `docs/development/cli.md`.
- **Speed (NFR-005):** a rename took 11.4 ms with the release build, against the 100 ms target for writes. That was measured on a 25-entry workspace, because the context check held further writes. The rename's own SQL is two statements whatever the workspace's size. The session-write protocol around it is what `task bench` already bounds.
- **Manual check (AC-013)**, with temporary `HOME`, `ORCNOTES_DATA_DIR`, and `CLAUDE_CONFIG_DIR`, all removed afterwards:
  - a rename printed its two lines and `Session: s1.`;
  - `--workspace repo workspace show` outside a repository was refused with `WORKSPACE_RENAMED`, and its advice, `orcnotes --workspace renamed workspace show`, ran;
  - `--workspace repo init` was refused with `WORKSPACE_NAME_TAKEN`;
  - `workspace show` listed the rename under `Renamed`.

### Decisions and corrections

- **ADR 0024, not 0023:** 0023 is taken on `track/workspace-delete`.
- **Spec FR-008 names `orcnotes reference show`.** The CLI's command is `orcnotes show <reference>`, which the tests and advice use. The behaviour is as specified, so no revise is needed.
- **T1.3 left the rename out of `map::records`** because a recorded command's operation is built even on an unconnected machine. T1.4 put it back, keeping the two commit groups apart as the plan orders them.
- **The rename's JSON carries `written_on`** (null locally) beside FR-003's fields. ADR 0004's note lists it.
- **No step from 6 to 7** (`OLDEST_MIGRATABLE = 7`). Machines first connected at schema 7, and the step would have to repeat schema 7's reopen-transition migration.
- **The `workspace link` advice test moved from T1.3 to T1.4,** because it needs a received workspace renamed by a replayed operation.
- **Test machines in operation tests settle their first checkpoint through the CLI.** `Env`'s core shortcut records no operation, which would make replay raise a checkpoint the writer never recorded.
- **Identity recording,** as the orchestrator ruled for both tracks on 2026-12-04: in `sync::outbox::record_with_op` when the writer carries its service (`scope::Writer.service`, set only from this machine's own connection, live or paused), and in `try_send` before sending, never on a read.
- **Not test-first:** the tests for T1.2 and T1.4 were written after their code, and the PRs say so.
- **The owner's testing rule changed during T1.2** (2026-12-04). From T1.3 on, only the affected tests, lint, and format ran locally, and CI runs the full `task check`.

### Reusable pattern candidates

- **Exact advice built from argv:** a refusal whose fix is "the same command with one value changed" rebuilds the command from the process's arguments, as `REFERENCE_SCHEME_RENAMED` and `WORKSPACE_RENAMED` do, so the advice runs as given.
- **Checks only the writing machine makes** sit outside the core function the command shares with replay, and the handler skips them in a replaying `Context`.

### Phase completion

- Commit: recorded by the phase's completion checkpoint, at `1ee2beca` and its Cadre checkpoint.
- Human verification: the track's approval mode (policy v2) performs phase verification autonomously. The orchestrator reviews each pull request (#111, #119, #120, #121, #123, and T1.6's), and CI's full `task check` must pass on each before it merges.


## Phase 2: Renaming across machines

### Inputs read

- Phase 1's learning above. `sync-service` phase 3 as merged on `main` (`daa4a426`): `crates/orcnotes-sync-server/src/{ops,store}.rs`, `crates/orcnotes-sync-client/src/send.rs`, `crates/orcnotes/src/copies.rs`, and the tests `copies.rs`, `sync_now.rs`, and the server's `ops.rs`. The service's test support, and `apps/desktop/src-tauri/src/commands.rs` (`other_machines`).

### Task observations

- **T2.1** (`04c7503b`):
  - `ops::read` takes a rename's `to`.
  - `store_ops` finds the workspace's first sender in its transaction, so only that machine names it, from every source. Another machine's rename is refused with `WORKSPACE_ON_OTHER_MACHINE` (403), and nothing in the send is stored. The client counts the refusal as permanent.
  - 5 server tests and 1 client test.
- **T2.2** (`a320de7e`): no product code changed. Copies replay through T1.5's migration. 7 tests prove AC-010 against the service in process:
  - a copy takes a rename;
  - a stream that starts with the committed schema 7 snapshot (stored on the service as an older build's machine's) applies, with the schema 8 `machine.add` after it;
  - a copy left as a schema 7 build would leave it (a schema 7 database, stopped by 0.4.0 at the schema 8 operation) is rebuilt by `sync now`.
- **T2.3** (`c268a385`): 11 round-trip tests. They cover the service's name and the other machine's copy; a rename made offline and one made paused, each queued, the old name kept until it is sent, and the new name after; a switch of service whose snapshot carries the new name and its `workspace_renames` row; and a machine removed and added again, refused with `details.earlier_identity`.

### Decisions and corrections

- **The erased-workspace rule (FR-013, FR-017)** needs workspace-delete's erase, which isn't on `main`, so it isn't built. Whichever track lands second wires it in.
- **The app's Other machines page** reads each copy's `workspace::list`, so it shows a copy's new name. Its test belongs to phase 3.
- **A removed machine's unsent first share.** A fresh connect after removal drops the old identity's unsent operations. The service then has no owner but the new identity, and the earlier-identity check, reading the outbox, allows the rename, as the service would. The round-trip tests send the share at once, to test the refusal.
- **A flaky test, left alone.** `crates/orcnotes-sync-server/tests/ops.rs`'s no-token 3 MB send failed once under the full parallel test load, then passed on its own and in its file. It's untouched here.
- **AC-010 passes** on this branch (T2.2), which is what the integration branch's pull request to `main` waits for (FR-016, FR-024).
- **A rename unsent when its machine is removed and added again** (review of phases 1 and 2, L5; not fixed, by decision). The fresh connect under the new identity drops the old identity's unsent operations, the rename among them. Its new snapshot carries the new name, but the service takes a name only from the workspace's first sender, which is still the old identity (`store.rs`'s first-sender rule). So the service keeps showing the old name. `sync-service` phase 4, which decides who owns a workspace after a re-add, must settle this. The spec's Dependent-track impact gets it in the next revise.

### Reusable pattern candidates

- **An older build's machine in tests:** insert its operations on the in-process service with the test SQL hook (`SyncService::execute`), renumbered as that machine's, so a stream can start with a committed fixture from an older schema.

### Phase completion

- Commit: recorded by the phase's completion checkpoint, at `c268a385` and its Cadre checkpoint.
- Human verification: track approval mode (policy v2) performs phase verification autonomously. The orchestrator reviews each pull request (#125, #126, and T2.3's), and CI's full `task check` must pass before each merges.

## Phase 3: The app follows a rename

### Inputs read

- Phase 1's learning. The app's `src-tauri/src/{commands,error}.rs`, its test support (`seeded`, `every_read`), and the front end's `lib/api/{commands,errors,live.svelte,types,testing}.ts`, `lib/nav/{open,deep-links,toasts.svelte}.ts`, `lib/prefs/preferences.svelte.ts`, and `routes/+layout.svelte` and `routes/w/[workspace]/`. Also `docs/design/desktop-app.md`'s Toasts and the command contract.

### Task observations

- **T3.1** (`9e27b4f0`): every app command that names a workspace goes through the core's `find_by_name`, so a former name was already answered with `WORKSPACE_RENAMED` and `details.now`. The only red test was the cards' `former_names`, now on the core's `WorkspaceCard`. 6 tests:
  - every named read is refused for the former name;
  - `details.now` on `workspace` and `resolve_reference`;
  - the new name answers;
  - `former_names` on the cards;
  - the Other machines page shows a copy's new name.

  The boundary pins are unchanged. ADRs 0007 and 0009 got notes.
- **T3.2** (`9b0187a2`): one follower (`lib/nav/renamed.ts`), set by the root layout on the typed client (`setRenameFollower`). It replaces the route under the new name, toasts once per rename as information, and moves the remembered view. `openReference` retries a former name's reference with the new name, and the workspace list's `former_names` move views too. 17 front-end tests, written first.
- **T3.3:** this phase's hands-on check, `task app:dev` with a temporary data folder, would open a window on the owner's desktop, which the builder may not do, so it wasn't run here. AC-014, the owner's track-level check, includes exactly that: A's app following the rename with the toast. The automated tests above stand in for it until then.

### Decisions and corrections

- **The follower is plain TypeScript, not a `.svelte.ts` module.** It holds no reactive state, and the lint rule would otherwise require Svelte's reactive `Set` and `URL`.
- **It reads the current route from `window.location`**, since the app has no base path. The tests set it with `history.replaceState`.
- **No delete toast exists on `main` yet** (workspace-delete's FR-020 isn't there). The rule that a rename is never a delete is held by the follower's toast being information, never an error. Whichever track lands second keeps it.

### Reusable pattern candidates

- **One follower for a cross-cutting refusal,** registered on the typed client by the root layout. This keeps the API layer free of navigation while every command's refusal reaches one handler.

### Phase completion

- Commit: recorded by the phase's completion checkpoint, at `9b0187a2` and its Cadre checkpoint.
- Human verification: track approval mode (policy v2) performs phase verification autonomously. The hands-on app run is left to the owner's AC-014. The orchestrator reviews the pull requests, and CI's full `task check` must pass before each merges.

## Phase 4: The pull request to main

### Inputs read

- Phases 2 and 3's learning above, and `origin/main` at `d9f9642a`: #118, #128, `sync-service`'s revise 6, and a quick.

### Task observations

- **T4.1** (`439d0f8f`): `origin/main` was merged into `track/workspace-rename` by a merge commit.
  - The one conflict was `docs/product-decisions.md`. Both new entries of 2026-12-04 were kept, `main`'s "Run the affected checks before a push and let CI run task check" first.
  - `.cadre/tracks.md` was rendered again with `tracks_render`.
  - The merge changed no code. The rename's tests pass on the merged tree, AC-010's copy tests included.

### Decisions and corrections

- **Correction to T4.1's handoff:** its source record for `docs/product-decisions.md` holds a placeholder SHA-256 of zeros, by mistake. The file's real hash at `439d0f8f` is `03a0032e008244f4bebac0b637aa9a109bae16e2c145d3ada3290cc7140d682b`. A completed checkpoint can't be amended, so this note is the correction. Trust this hash, not the journal's.

## Phase 6: Review remediation 1, machine-qualified rename advice

### Inputs read

- Review cycle 1's `bugs/review-1.md` (issue #190), the Pattern Seed's `actionable-refusals` pattern, and phase 1's learning on the advice built from argv. Also `crates/orcnotes-core/src/reference.rs` (`parse_parts`), `crates/orcnotes/src/holders.rs` (`locate`, `find_in`), and `crates/orcnotes/src/main.rs`.

### Task observations

- **T6.1** (`71382c06`): `reference_renamed` splits a reference's host as `reference::parse` does: the machine before the first `@`, then the workspace up to `/` or `?`. It keeps the machine as written and compares the workspace with the former name, ignoring case. Tests first, seen red:
  - unit tests in `main.rs` over every path with no machine, a machine, and an encoded machine, in other capitals too, plus the references the fix must leave alone;
  - `tests/workspace_rename.rs`, which runs the advice on the renaming machine and on another machine reading its copy.

  A copy's lookup (`holders::find_in`) passes `WORKSPACE_RENAMED` through, so a reference to another machine's renamed workspace reaches the same advice.
- **T6.2 and T7.1:** checked headless against `71382c06`. The full `task check` passed locally.

### Decisions and corrections

- **Only `show <reference>` takes a reference** as an argument, so no `--flag=orcnotes://…` form needs covering.
- **The review was applied on `56589af9`, not on `main`'s head.** Review apply refuses when the product differs from the reviewed head, `b1d17ae8`. `main` then held #196's unrelated test fix in `context_check.rs`. `56589af9`, on `main`'s history, has `b1d17ae8`'s product, so the review commit sits on it, and `origin/main` was merged in by a merge commit before this execution started.

### Reusable pattern candidates

- **Rewrite a reference by parsing it.** Advice that rewrites part of a reference should split it the way the parser does, never by matching a prefix. Otherwise each new reference form, such as the machine qualifier, slips through.

### Phase completion

- Commit: recorded by the phase's completion checkpoint, at `71382c06`.
- Human verification: track approval mode (policy v2) performs phase verification autonomously. The track-level check (T7.1) was approved by the orchestrator on the owner's behalf, and run headless. CI's `task check` on PR #201 must pass before it merges.
