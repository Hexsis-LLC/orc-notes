# Incremental Learning: Sync the owner's machines through a self-hosted service

Never overwrite an earlier phase. Each phase begins by reading the learning of every declared dependency phase. A root phase reads the marked Pattern Seed section below. Parallel sibling phases do not assume or consume each other's learning.

<!-- cadre:pattern-seed:start -->
## Pattern Seed

<!-- cadre:memory:start -->
{"schemaVersion":1,"specRevision":27,"planRevision":31,"patterns":[{"path":"patterns/actionable-refusals.md","sha256":"002a562644a33f64852e9eb28c9bb6a99a474d0fbd223967ba462d6244f8d4c3"},{"path":"patterns/core-invariant-guards.md","sha256":"1ed7607a0d9b093d6b28f9b8899a113d56acf9bb17548465ae78d7b61505468d"},{"path":"patterns/scope-guards-to-the-change.md","sha256":"cc2c8f4eb6a50fcdf79bd9b59d140545563c8a26562f94bbf2d8e65820bb5db3"}]}
<!-- cadre:memory:end -->

Record every applicable pattern as {"path":"patterns/<slug>.md","sha256":"<SHA-256 of exact approved bytes>"} in the patterns array. Keep the human-readable relevance and constraints below synchronized. An empty array means no existing pattern applies, never missing research.

- Spec revision: 19
- Plan revision: 22

| Pattern | Relevance to this track | Constraints to carry forward |
| --- | --- | --- |
| `patterns/actionable-refusals.md` | Phase 1's service refuses to start over its settings, and phases 2 to 5 add CLI refusals: `SYNC_URL_NOT_HTTPS`, `SYNC_TOKEN_INVALID`, `SYNC_SERVICE_UNREACHABLE`, `SYNC_ALREADY_CONNECTED`, `SYNC_MACHINE_REMOVED`, `SYNC_NOT_CONNECTED`, `WORKSPACE_NOT_LINKED`, `MACHINE_UNKNOWN`, `SESSION_ON_OTHER_MACHINE`, `SYNC_CONFLICT_PENDING`, and `SYNC_UPDATE_REQUIRED`. | Name the exact variable or command to run from where the agent or person stands, in backticks; the service's start-up refusals name the variable and a valid value, and the data folder's the `chown` that fixes it. Never let a refusal block the command that clears it: `sync settle`, `sync disconnect`, and `sync connect` must run while `SYNC_CONFLICT_PENDING` or `SYNC_MACHINE_REMOVED` holds writes, and ADR 0006's exemption list gains them. Prove the CLI advice with a test that runs it and retries. Since refresh `20261130d`: the service's own refusals follow the pattern's rule for scripts, naming the variable, file, or command that fixes them (`chown -R 65532:65532`) and changing nothing themselves; advice only the person can follow is pinned by text rather than run. Since refresh `20261201`: advice that tells a person to install or update Orc Notes, such as phase 4's `SYNC_UPDATE_REQUIRED`, names how they install it on their platform (`orcnotes update` or the cask on macOS, the `orc-notes-bin` commands on Linux), built from the core's `updates::install_advice` or `newest_release_advice`, never `task install`. |
| `patterns/core-invariant-guards.md` | Phases 4 and 5 re-run the core's rules on replay; every write path, including workflow-level and bulk operations, must check the same rules when an operation is applied as when it was written. | Put replay's checks in the core, inside the replay's transaction, after the change and before its versions, so a conflicting operation rolls back and leaves no version. Cover every path that changes the guarded fields, including `move-entries`, regroup, merge, and status removal. |
| `patterns/scope-guards-to-the-change.md` | Replay must check again only what an operation changes, and holds are judged once by the writer: a rule older data already broke, or a hold on another machine, must not turn a replayed write into a conflict. | Compare before and after for derived properties such as the path to done; check only the rows the operation moved; let settle commands skip the hold they clear; scope persisted conflict rows to the operations they hold together. |

Reassessed in revision 2 against refresh `20261130d`'s pattern text: `actionable-refusals` gained rules on ties, commands that aren't commands, advice only the person can follow, and scripts' refusals, and both it and `core-invariant-guards` follow the rename to `orcnotes`; their applicability to this track is unchanged. The patterns came from the CLI's tracks. Phase 1 builds a separate service with no core rules, so only `actionable-refusals` applies there, to the service's own start-up refusals and error codes.

Reassessed in refresh `20261201`: `actionable-refusals` gained the install-advice rule (quick records from PR #69) and the sync service's start-up refusals (this track's phase 1), so its hash moves from `feb5822d…` to `4800e090…`. `orcnotes-sync unlock`, which review round 2 removed, leaves the constraints. `core-invariant-guards` and `scope-guards-to-the-change` are unchanged and still apply from phase 4. The same refresh brings `.cadre/product.md`, `tech-stack.md`, and `guidelines.md` up to date with the sync decisions, the service crate and its dependency boundary, the network uses, and CI, as Phase 1's "What the Cadre refresh must change before phase 2" lists; the spec and plan are unchanged.
Reassessed in revision 4: phase 3 gains three tasks from PR #77's fix round; the patterns, their hashes, and their applicability are unchanged.
Reassessed in revision 5: Sync now (T3.9) adds `orcnotes sync now` and its refusals, `SYNC_NOT_CONNECTED` new among them, which follow `actionable-refusals`; the patterns, their hashes, and their applicability are otherwise unchanged.
Reassessed in revision 6: phases 4 and 5 add `REFERENCE_AMBIGUOUS`, `INSTRUCTION_ON_OTHER_MACHINE`, and the CLI's use of `WORKSPACE_ON_OTHER_MACHINE` (shared with `workspace-rename` and `workspace-delete`), which follow `actionable-refusals`: the advice names the exact `--machine <name>` or qualified reference to use, or the machine to run a write on, and a test follows it. `scope-guards-to-the-change` applies to phase 5: an edit or removal on the owning machine checks only its own sessions' pending instructions, and a received change never refuses a write here, only gives a notice. `core-invariant-guards` applies to phase 5's scope checks, made in the core on every path that adds, edits, or refreshes an instruction. The patterns and their hashes are unchanged.
Reassessed in revision 7: phase 5 moves into 0.5.1 on schema 9; the patterns, their hashes, and their applicability are unchanged.
Reassessed in revision 8: phase 5's dependency moves to P2; the patterns, their hashes, and their applicability are unchanged.
Reassessed in revision 9: FR-030, FR-033, and FR-034 are reworded and FR-034 gains the rule for a machine the sync service no longer lists; `scope-guards-to-the-change` applies to it (only that machine's kept instructions stop applying, and only their pending state goes). The patterns, their hashes, and their applicability are unchanged.
Reassessed in revision 10: phases 6 and 7 are rewritten under the owner's decisions of 2026-12-12. `actionable-refusals` applies to the new codes (`WORKSPACE_AMBIGUOUS`, `SYNC_COPY_STOPPED`, `SYNC_LINKED_UNSENT`, `WORKSPACE_MERGE_CLASH`, `WORKSPACE_MERGED`, `WORKSPACE_UNLINK_UNCONFIRMED`) and to `workspace link`'s reworded refusals (#193): each names the exact command or flag, `--machine`, `--rename-session`, `sync now`, or `workspace merge`, and a test follows it; `sync settle`, `sync show`, and the `sync` commands never wait on the conflict they clear. `core-invariant-guards` applies to replay into the main database and to `workspace.merge`: every rule checked again runs in the core, in the operation's transaction, on every path, merge and rewind included. `scope-guards-to-the-change` applies to replay's checked-again split, to rewinding only the own operations the service ordered after an arriving one, to a merge checking only what its plan relies on, and to an unlink closing only this machine's sessions in the shared workspace. The patterns and their hashes are unchanged.
Reassessed in revision 11: the round-1 review fixes add `MACHINE_UPDATE_REQUIRED`, which follows `actionable-refusals` (it names each machine, its version, and `orcnotes sync now` after updating), and FR-041's refusals for the owning machine; `core-invariant-guards` applies to checking for a pending sync conflict in the one function every session write shares. The patterns and their hashes are unchanged.
Reassessed in revision 12: FR-019's and FR-039's wording follows the review fixes and the orchestrator's answer on a rewind that can't be made; `actionable-refusals` applies to the reworded `WORKSPACE_EXISTS` advice, which a test follows, and to `SYNC_WORKSPACE_STOPPED` (new), which names why and `orcnotes sync rebuild` once a rebuild has failed. The new T6.10 follows the same patterns. The patterns, their hashes, and their applicability are unchanged.
Reassessed in revision 13: `actionable-refusals` applies to `MACHINE_UPDATE_REQUIRED` counting only the machines the sync service lists, so its advice to update a machine always names one that can be, and to `WORKSPACE_NOT_LINKED` on another service naming the machine whose snapshot it waits for. `scope-guards-to-the-change` applies to the first linking machine sharing a linked workspace only when the old service no longer listed its owning machine. The patterns, their hashes, and their applicability are unchanged.
Reassessed in revision 14: `scope-guards-to-the-change` applies to the new service's order deciding a linked workspace's owning machine: a later snapshot of a workspace already shared there applies as nothing, logged, and never replaces it, so a machine's stale read of the old service's machines can't make a second owner. `actionable-refusals` applies to `WORKSPACE_NOT_LINKED` while a machine waits, whose refusal still names the machine it expects and clears with the first snapshot numbered, from whichever machine. The patterns and their hashes are unchanged.
Reassessed in revision 15: `actionable-refusals` applies to `WORKSPACE_NOT_LINKED` on a machine that shared a linked workspace on another service, which clears with `orcnotes sync now` once its catch-up reaches its own snapshot. `scope-guards-to-the-change` applies to the replacement that follows when another machine's snapshot came first: it replaces only that workspace, after a backup, and logs how many of its rows here the snapshot lacks. The patterns and their hashes are unchanged.
Reassessed in revision 16: `scope-guards-to-the-change` still applies to the replacement, which now takes the first snapshot at its place in the order and counts the operations the snapshot's history lacks beside its rows; the backup it names, `orcnotes.db.backup-replace-<time>`, stays local as FR-022 lists. The patterns and their hashes are unchanged.
Reassessed in revision 17: `scope-guards-to-the-change` still applies to the replacement, whose log now counts fact rows with the other rows by global ID, history rows as FR-014 defines them, and checkpoint items it returns to pending. The patterns and their hashes are unchanged.
Reassessed in revision 18: phase 6's schemas are 11 and 12 after `session-overview-harness`'s schema 10; the patterns and their hashes are unchanged.
Reassessed in revision 19: `scope-guards-to-the-change` applies to T6.7, which changes only how a friction key's global ID is made and replayed, leaving every other kind and every earlier operation to replay as before. The patterns and their hashes are unchanged.
Reassessed in revision 20: `core-invariant-guards` applies to T6.8, which keeps the replay's check that it did what its operation recorded and makes its failure change nothing, and `scope-guards-to-the-change` to its leaving every replay that does what it recorded as before. The patterns and their hashes are unchanged.
Reassessed in revision 21: splitting T6.9 changes no pattern's relevance; `actionable-refusals` applies to each new refusal code in T6.9 to T6.13, `core-invariant-guards` to T6.10's stop at an unreadable operation and T6.12's replacement backups, and `scope-guards-to-the-change` to each task leaving the others' behaviour as before. The patterns and their hashes are unchanged.
Reassessed in revision 22: `scope-guards-to-the-change` applies to T7.2's replay of a workspace instruction's edit or removal while it is pending, which drops only the `INSTRUCTIONS_PENDING` check on replay, leaving it for a fresh edit here and every other replay check as before. The patterns and their hashes are unchanged.
Reassessed in revision 23: `actionable-refusals` applies to FR-041's "Settle first" refusals, built in T6.12 (`SYNC_CONFLICT_PENDING` naming each conflict and its settle commands, the stop's remedy, and `--abandon-unsent` asking for the old service's address); `scope-guards-to-the-change` applies to T6.17, which changes only which identity a moved session's writes are judged by after a switch, leaving another service a fresh first connect in every other respect; `core-invariant-guards` applies to that judgement being the same on every database. The patterns and their hashes are unchanged.
Reassessed in revision 24: `scope-guards-to-the-change` applies to T6.18, which changes only how identities resolve after coming back to a service a machine was on before, leaving another service a fresh first connect and an identity the service lists itself; `core-invariant-guards` applies to every database naming the same owning machine and judging each machine's sessions alike. The patterns and their hashes are unchanged.
Reassessed in revision 25: `core-invariant-guards` applies to T6.18 keeping what a machine that waited for another machine's snapshot holds beyond it as a `WORKSPACE_SHARED_FIRST` conflict that every database holds alike, on a first move as on a return; `actionable-refusals` to `SYNC_CONFLICT_PENDING` naming that conflict and its settle commands on the machine's next move; `scope-guards-to-the-change` to leaving every other replacement, its backup and its counts as before. The patterns and their hashes are unchanged.
Reassessed in revision 26: `core-invariant-guards` applies to T6.19 making every database hold what a machine wrote after it left sync as the same `WORKSPACE_SHARED_FIRST` conflict and name the same owning machine; `scope-guards-to-the-change` to raising only what was written since the machine left, and to leaving a pause, a switch of service and a machine that wrote nothing as before; `actionable-refusals` to `WORKSPACE_NOT_LINKED` until the next catch-up, which advises `orcnotes sync now`. The patterns and their hashes are unchanged.

Reassessed in revision 27: the rebuild of shared workspaces from parts. `core-invariant-guards` applies to each part having one writer, to every write being final, and to every member showing the same shared workspace, guarded in the core and checked by phase 12's generated test; `scope-guards-to-the-change` to deleting the first build without touching what 0.6.0 does, and to a clash being told only when its writer hadn't seen the other value; `actionable-refusals` to linking, unlinking, writing to another machine's part, and `WORKSPACE_NOT_LINKED`, each with advice a test follows. What earlier lines here say of sync conflicts, settling, and rewinding describes the first build. The patterns and their hashes are unchanged.
Reassessed in revision 28: `actionable-refusals` applies to T7.2 refusing a rename and a delete in a group, whose advice to unlink first T7.3 tests; `core-invariant-guards` to keeping each part's settings its own until an agent adopts a change, and to every entry of every part showing whatever its workflow; `scope-guards-to-the-change` to keeping `SYNC_MACHINE_REMOVED` as 0.6.0 has it, and to leaving the service unchanged for a rename. The patterns and their hashes are unchanged.
Reassessed in revision 29: `core-invariant-guards` applies to T7.2 recording the counter and the values seen with every name and threshold change, so none reaches T9.2 without them, and to T7.5 never dropping an instruction for its number. The patterns and their hashes are unchanged.
Reassessed in revision 30: phase 7 ships linking first. `actionable-refusals` applies to linking without the owner's words, writing to another machine's entry, and renaming or deleting in a group, each naming the command to run; `core-invariant-guards` to a part's membership and merge marks having one writer; `scope-guards-to-the-change` to leaving unlinked workspaces and the first build as they are. Earlier lines name the phases from 7 on by their numbers before this revision. The patterns and their hashes are unchanged.
Reassessed in refresh `20261226`: `actionable-refusals` gained rules on splitting and quoting advised commands, names that start with `-`, test helpers that fill in flags, and wrapped errors, and its install advice covers `.deb`, `.rpm`, and Windows, so its hash moves from `4800e090…` to `002a5626…`. It still applies to the refusals of the phases left to build. `core-invariant-guards` and `scope-guards-to-the-change` are unchanged and still apply. The same refresh brings `product.md`, `tech-stack.md`, and `guidelines.md` up to date with what shipped to 0.10.0, which changes the execution's decision baseline, so the track needs a revise before its work resumes. The spec and plan are unchanged.
Reassessed in revision 31: a new decision baseline and completion markers only; the patterns, their hashes, and their applicability are unchanged.
<!-- cadre:pattern-seed:end -->

## Phase 1: The decisions and the sync service

### Inputs read

- The Pattern Seed above; `.cadre/workflow.md`, `product.md`, `guidelines.md`, `tech-stack.md`, and the HTML/CSS and general styleguides through `context_read` for `P1`.
- The approved plan, version 4 (`plan-v4.md` in the main checkout's `.scratch/research/sync/`, and its page's protocol, security, web UI, and deployment sections), the register, ADRs 0001 to 0014, `docs/development/setup.md` and `writing-tests.md`, `AGENTS.md`, and `GLOSSARY.md`.

### Task observations

- T1.1: the register gains six entries dated 2026-11-30, quoting the owner exactly as the brief gave them, and dated Changed notes on eleven decisions: the eight the plan names, plus "Organise work into resumable orchestration sessions", "Version every change to an entry", and "Enforce the staleness rules agents declare", which the agreement search found (sessions move only with `session resume --reason`; versions rebuilt in service order and possibly not final; another machine's stale sessions don't hold this one). `GLOSSARY.md` gains a Sync section: Machine, Sync service, Operation, Sync conflict.
- T1.2: the next free ADR numbers on `origin/main` (`6c7306b`) were 0015 to 0018; no other branch on `origin` had taken them. ADRs 0007 and 0011 got dated notes.
- T1.3 to T1.6: `crates/orcnotes-sync-server`, binary `orcnotes-sync`, on axum 0.8.9 (no default features: `form`, `http1`, `json`, `matched-path`, `query`, `tokio`), tokio, askama 0.16.1, futures-util, rusqlite 0.43.0 (bundled), sha2, subtle, getrandom 0.4.3, uuid (`v7`), time, serde, serde_json. Rate limits, cookies, logging, timeouts, and security headers are the crate's own small code rather than governor, axum-extra, tower-http, and tracing, which kept `Cargo.lock`'s additions to 13 packages. Tests use reqwest 0.13.5, already in `Cargo.lock` through the app's updater, as a dev-dependency with no default features.
- T1.7: `deploy/sync/Dockerfile`, `Dockerfile.dockerignore`, and `docker-compose.yml`; `docs/operations/sync-service.md`, listed in `docs/README.md`. `docker compose config` refuses without `ORCNOTES_SYNC_ADMIN_SECRET` and `ORCNOTES_SYNC_PUBLIC_URL`. Docker 29.7.2 was installed, so the image was built once from the repository root with the throwaway tag `orcnotes-sync-check:phase1`: 13.5 MB, user `65532:65532`. Without settings it exits 1 naming `ORCNOTES_SYNC_ADMIN_SECRET`; with a secret made at runtime it started on a fresh volume (so the volume's `/data` is writable by 65532), answered `/healthz` with `ok`, `orcnotes-sync healthcheck` exited 0 inside it, and Docker reported it healthy. The container was stopped (`--rm`, so its anonymous volume went with it) and the image removed; nothing was pushed. Not checked here: Coolify's and Dokploy's builds, Traefik's flushing of the stream, and named-volume ownership on those platforms, which are the manual gate's.

### Licences of the new crates (NFR-006)

Read from each crate's `Cargo.toml` in the registry on 2026-11-30; all are MIT-compatible.

| Crate | Version | Licence |
| --- | --- | --- |
| askama, askama_derive, askama_macros, askama_parser | 0.16.1 | MIT OR Apache-2.0 |
| axum | 0.8.9 | MIT |
| axum-core | 0.5.6 | MIT |
| basic-toml | 0.1.10 | MIT OR Apache-2.0 |
| httpdate | 1.0.3 | MIT OR Apache-2.0 |
| matchit | 0.8.4 | MIT AND BSD-3-Clause |
| ryu | 1.0.23 | Apache-2.0 OR BSL-1.0 |
| serde_path_to_error | 0.1.20 | MIT OR Apache-2.0 |
| serde_urlencoded | 0.7.1 | MIT/Apache-2.0 |
| tokio-macros | 2.7.2 | MIT |

Already in `Cargo.lock` and newly used by the service: tokio 1.54.1 (MIT), futures-util 0.3.34, getrandom 0.4.3, sha2 0.11.2, uuid 1.29.3 (each MIT OR Apache-2.0), subtle 2.6.1 (BSD-3-Clause). The image's bases: `rust:1.100-alpine3.24` (build stage only) and `gcr.io/distroless/static-debian13:nonroot` (Apache-2.0).

### The agreement search

Searched every doc, ADR, dated record, the skill, `README.md`, `AGENTS.md`, and `.cadre/` for the network, offline use, servers, sync, telemetry, hosting, accounts, and the app's read-only boundary.

| Where | Outcome |
| --- | --- |
| `docs/product-decisions.md` | Six new entries; Changed notes on the eleven decisions above. Agreeing with no note: "Show every update setting, built and switched off", "Release Orc Notes for Arch Linux through the AUR" (both about the updater), "Gate writes on a current, acknowledged skill" and "Give every unfinished entry a next step" (offline use still never blocked; an unreachable service never refuses), "Give each session harness-aware instructions" (decision 4 keeps them per machine), "Track an orchestrator's commitments, not documentation", "Make every write explicit". |
| `docs/product/overview.md` | Amended: the network line in Purpose, a new Sync section, and the out-of-scope list. |
| `docs/development/writing-tests.md` | Amended: the network origins Orc Notes may reach include the connected sync service. |
| `GLOSSARY.md` | Amended: the Sync terms. |
| ADR 0007, ADR 0011 | Dated notes. |
| ADR 0006 ("No check reads the network") | Agrees: holds are judged by the writer, and an unreachable service never refuses. |
| ADR 0014 (Linux reaches no network) | Agrees: it's about the updater. |
| ADRs 0002, 0003, 0004, 0005, 0008, 0010 | Agree today; amended in the phase that changes them (2, 2, 2 and 3, 2, 3, 2). |
| `docs/design/desktop-app.md` (only update actions reach the network) | Agrees until phase 2 adds Settings › Sync; phase 2 amends it. |
| `docs/development/cli.md`, `skills/orcnotes/SKILL.md` ("the CLI never reaches the network") | Agree until phase 2 connects the CLI; phase 2 amends both. |
| `README.md` ("nothing about your work leaves your Mac") | Agrees until a release ships sync; amended, straight to `main` as the owner decided for README changes, when phase 2's release ships. |
| `AGENTS.md` (ask before a hosting provider) | Agrees: none is added. |
| `docs/design/prototypes/quiet-neutral/README.md`, `docs/operations/install.md`, `release.md`, ADRs 0012 and 0013 | Agree. |
| `.cadre/product.md`, `tech-stack.md`, `guidelines.md` | Need the refresh below. |

### What the Cadre refresh must change before phase 2

- `.cadre/product.md`: Project context lists `crates/orcnotes-sync-server` and `deploy/sync/`. Outcomes: "its only network traffic is checking for and downloading updates" gains "and, on a machine the owner connects, syncing with the owner's own sync service". Scope: add sync between the owner's own machines through a self-hosted service (track `sync-service`) in scope, and change the out-of-scope line to "Network features beyond updates and opt-in sync between the owner's own machines: accounts, a hosted service, team sharing, telemetry".
- `.cadre/tech-stack.md`: Runtime gains the sync service, a Rust crate run with Docker and Docker Compose. Frameworks and libraries gain axum on tokio, askama, sha2, subtle, getrandom, uuid, and futures-util for the service (and, from phase 2, ureq over rustls for the client). "Only the update check and download may use the network" gains the opt-in sync client. Data and infrastructure: "No servers or cloud services" becomes the owner's self-hosted sync service with its own SQLite database in a Docker volume, deployed from `deploy/sync/docker-compose.yml` on Coolify or Dokploy, built from the repository with no registry, and no hosted service. Tooling: Docker runs and builds the service on the server; it isn't needed for `task check`, so it isn't pinned through asdf.
- `.cadre/guidelines.md`: Architecture: the only network traffic gains opt-in sync; the service stores and relays and never runs the rules (ADR 0017), and stays out of the CLI's and the app's dependency graphs, which `crates/orcnotes-sync-server/tests/dependency_graph.rs` checks. Testing strategy: service tests start it in process on a random port with a temporary database and secrets made at runtime. Security and privacy: workspace data stays on the machine except for opt-in sync to the owner's service; "Orc Notes stores no secrets and asks for none" changes, because the service takes its admin secret from an environment variable and stores only hashes of tokens and cookies, and from phase 2 a machine keeps its token in a 0600 file. Reliability: an unreachable sync service never fails a command. Repository commands: `task check` covers the service crate as a workspace member; building the image with `docker build -f deploy/sync/Dockerfile .` is an optional check.

### Decisions and corrections

- The service doesn't depend on `orcnotes-core` in phase 1: it has no operations yet. Phase 3 adds the dependency for the envelope types (ADR 0017).
- The ops endpoints (`POST`/`GET /v1/ops`, `/v1/cursor`) and `Last-Event-ID` are phase 3's (FR-016), so the stream now sends `hello`, `machines`, and keep-alives only.
- `Option<ConnectInfo<_>>` isn't an extractor in axum 0.8; handlers take `ConnectInfo<SocketAddr>`, and the service always serves with connect info.
- The CSRF token is derived from the session cookie (a SHA-256), so it needs no column of its own.
- `scripts/check-names.allow` gains `.cadre/tracks/sync-service/**`, because the track quotes register titles that keep their old names; `task check` failed on the plan commit without it.
- `Dockerfile.dockerignore` leaves out `rust-toolchain.toml`, so the image's Rust 1.100 builds the binary instead of rustup downloading the pinned 1.100.1 on every build. Docker Hub has no `1.100.1-alpine` tag.

- Review round 1 of PR #68 (two reviews of `aa87abe`), fixed one commit each, each after `task check` passed:
  - a new connect now closes the machine's streams, and a stream looks its token up again once it registers (a test hook, `Options::before_stream_registers`, places a removal or reconnect there); a stream's end records last seen;
  - internal errors reach callers as a fixed message and only the log names them (`LoggedError`);
  - the session fingerprint is random at each start, so nothing stored derives from the secret, and restarting signs browsers out (ADR 0018);
  - a blank or whitespace-padded secret is refused; graceful shutdown has a 5-second deadline (`serve_with_grace`); `healthcheck` dials `ORCNOTES_SYNC_BIND`, mapping `0.0.0.0` and `::` to loopback;
  - *Superseded by round 2 (`07cba87`) and spec revision 2: there is no lockout and no `orcnotes-sync unlock`.* sign-in lockouts are per address only, and starting the service or `orcnotes-sync unlock` lifts them (ADR 0018 records the trade-off). **This departs from the approved spec:** FR-005 and AC-004 still say twenty wrong tries in an hour lock everyone. The orchestrator asked for the change; the spec needs a Cadre revise to match, which the orchestrator can run with the refresh before phase 2;
  - deploy: `.env` files left out of the build context; Coolify's Base Directory is `/deploy/sync` with Compose Location `/docker-compose.yml`, per Coolify's Docker Compose docs ("Coolify runs Docker Compose in the base directory"); `ORCNOTES_SYNC_TRUST_PROXY` defaults to true but can be set; the deploy doc gives backup and restore steps that need no shell in the image, the fixes for a buffered stream, and Dokploy's `traefik.me` domains.
  - The image was built once more through Compose with `--project-directory deploy/sync`, as Coolify runs it: healthy with the default bind and with `ORCNOTES_SYNC_BIND=127.0.0.1`, `healthcheck` and `unlock` exit 0 inside it; containers stopped and the image removed. (*`unlock` was removed in round 2.*)

- Review rounds 2 and 3 of PR #68, and the extra round for access control, fixed one commit each, each after `task check` passed:
  - **No lockout.** The owner answered "No lock" (register note on "Give each machine its own sync token"; ADR 0018). Round 2 removed the lockouts and `orcnotes-sync unlock` (`07cba87`). Sign-in never locks for one address or for everyone.
  - **The secret is the defence:** at least 64 characters after trimming, what `openssl rand -hex 32` makes, 256 bits (`3fcb630`).
  - **Wrong tries leave bounded records:** a count per day in `wrong_sign_ins`, kept 30 days, and no event row; the overview shows the last 7 days (`33b8616`, `cf6e572`).
  - **Rate limits, not locks:** wrong sign-in tries 30 a minute per address in bursts of 10; IPv6 keyed by /64; `X-Forwarded-For` only from a private or loopback peer with `ORCNOTES_SYNC_TRUST_PROXY` on; at most 10,000 keys per limiter, evicting full buckets first, then the fuller half, so spent buckets stay (`fae6aca`, `cf6e572`).
  - **The secret is compared before the limit,** so the right secret always signs in, whoever shares the address; only wrong tries spend it (`7dfff5a`, spec revision 3).
  - **Docker's userland proxy** makes every connection look private, so `ORCNOTES_SYNC_TRUST_PROXY` must be `false` without a reverse proxy in front; documented, not fixed (`8f82ca5`).
  - **Connections:** served with hyper's HTTP/1 and a 30-second header-read timeout, at most 512 at once, through direct `hyper` and `hyper-util` dependencies (both MIT, already in `Cargo.lock`) (`5c9c8a5`).
  - **The image** pins `rust:1.100-alpine3.24` (Rust 1.100.0) and `distroless/static-debian13:nonroot` by digest (`adf544d`); built and run once more, healthy as user 65532, then removed.
  - **The dependency-graph test** reads `Cargo.lock`, not `cargo metadata --offline`, which fails on a fresh CI runner (`421cd0c`); a scratch copy with `axum` in the core and `tokio` in the CLI failed it.
  - **Docs:** a restore brings back revoked tokens, so the guide says to remove those machines and replace those tokens again (`37782ea`; a "restored" marker on the overview is a possible later safeguard); deploy from `main` until a release has `deploy/sync/` (`a33e1dd`); Dokploy's "Turn off Container" for volume backups (`d074adc`); the overview's CLI network line (`6a3570e`).
  - Spec revisions 2 and 3 record these; T1.5's completed text still names the lockouts, since Cadre refuses to change a completed task's text.

- **For phase 2's client:** the service closes a connection idle for 30 seconds, and Traefik keeps idle backend connections for 90 by default, so a send can rarely land on a just-closed pooled connection and get a 502 from Traefik. The client in T2.1 must retry a request that gets a 502, once and at once. Sends are safe to repeat (ADR 0016). A connect isn't: if its retry gets `CONNECT_TOKEN_INVALID`, the first attempt may have spent the token, so `sync connect` must say to make a new connect token rather than report a bad one. Recorded here, not as a plan revision, as the orchestrator asked.

### Reusable pattern candidates

- Start an HTTP service in process on port 0 with a temporary data folder, a shifted clock, and a captured log, and drive it with a real HTTP client (`tests/support/mod.rs`): it tests routing, headers, cookies, streams, and limits together.

### Phase completion

- Commit: pending. Product commits `b742024` (service-core), `775fb2e` (machine-api), `7659230` (web-ui), `2f1b319` (limits), `7ee5456` (deploy), and `1c2e481` (decisions); `task check` passed on that tree. After `origin/main` (`c6c3a91`, PR #61) was merged in, `task check` failed once: `when_it_sends_more_than_its_burst_then_it_is_rate_limited` raced the bucket's refill of 20 a second. `1c39d84` stops the test clock (`ShiftedClock::stop`) in both rate-limit tests and widens the keep-alive test's window; `task check` then passed.
- Human verification: passed, recorded 2026-12-01 against `de70ef7` (PR #68's merge; `crates/` and `deploy/` unchanged through `d8b0765`). The owner deployed build 0.3.1 from `main` on Dokploy at `https://orc.ex3.dev`, behind Dokploy's Traefik with Let's Encrypt, and the orchestrator checked AC-011: `/healthz` 200 in about 0.4 s from the orchestrator's Mac (0.13 s after TLS), HTTP 301 to HTTPS, the security headers, 401 without a token, sign-in, a machine `check` connecting in 0.41 s with slot 1, and `/v1/stream` over HTTP/2 with `hello` and `machines` at 0.45 s and keep-alives at 15.45, 30.45, and 45.45 s, so Traefik doesn't buffer. Not in the relayed report: a five-minute hold and a refusal after removal. The owner waived both on 2026-12-01, through the orchestrator: "Record the deploy check as passed with those two parts waived on your say; the automated tests cover the removal refusal." So T1.8 passed with those two parts waived, not checked against the deployed service; the in-process tests cover the refusal after removal (`crates/orcnotes-sync-server/tests/machines.rs` and `stream_races.rs`, the CLI's `tests/sync_connect.rs`, and the app's `tests/sync.rs`). Cadre refused to record this on T1.8 ("cannot record verification from completed"), so the execution record's verification still reads "recorded passed"; this note and the [decision](../../../docs/product-decisions.md#accept-the-sync-services-deploy-check-with-two-parts-waived) are the record of the waiver.
- **Cloudflare:** a proxied (orange-cloud) record gave an invalid-certificate error until the owner switched it to DNS only. Behind Cloudflare's proxy the rate limits would also count Cloudflare's edge address, since the service reads the last `X-Forwarded-For` hop. Phase 2's guide recommends DNS only, or Full (strict) SSL with the proxy, and phase 2 adds no `CF-Connecting-IP` support (see phase 2's decisions).

## Phase 2: Connecting machines, identity, and the operation catalogue

### Inputs read

- Phase 1's learning above, the Pattern Seed, the spec and plan (revision 3), `plan-v4.md`, ADRs 0002 to 0007, 0010, and 0015 to 0018, `docs/development/writing-tests.md`, `cli.md`, `desktop-app.md`, and the code the phase changes.

### Task observations

- T2.1 (`43a3bdb`): `crates/orcnotes-sync-client`, on ureq 3.5.2 (`rustls-no-provider`, `platform-verifier`, `json`) with rustls 0.23.46 and ring as an explicit dependency, so ureq brings no bundled root certificates. `orcnotes sync connect`, `sync status`, and `sync disconnect --reason` call its `connection` module, which the app shares; the core keeps `sync.json` and the 0600 `sync-token` (`core::sync::settings`) and makes no request. The `sync` commands are `Kind::Skills`, so neither the skill gate nor `SYNC_MACHINE_REMOVED` holds them. A 502 is retried once at once; a connect whose retry is refused says the first try may have used the token.
- T2.2 (`f41577a`): the app's sync worker (`src-tauri/src/sync.rs`) holds the stream on its own thread, reading keep-alives too (`stream::Item::KeepAlive`), so a connect or disconnect is noticed within 15 seconds; reconnect waits 1, 2, 4, 8, 16, then 30 seconds, and a 40-second read limit catches silence. `sync_status` makes no request. Settings › Sync is `SyncSettings.svelte`; the app's Disconnect records a fixed reason rather than asking.
- T2.3 (`9453fca`): schema 6. Global IDs come from insert triggers calling functions every core connection registers (`sync::scope::register`); `Store::write` runs each write in one scope with one time, and the scope records new rows' IDs and numbers, or hands back recorded ones on replay. No insert in the core changed. Short IDs by slot (`numbering.rs`, `instructions.number` through a trigger); machines, `--runs-on`, `machine add`, `workspace link` with `WORKSPACE_NOT_LINKED`, and idle-after setting events.
- T2.4 and T2.5 (`65cb15d`): operations record the command as given, with file inputs, `new`, `refs`, `expect`, and `effects`, in `Context::store_write`; replay parses the words and runs the same command code in the operation's scope (`orcnotes::operations::replay`). The CLI crate is a library too. `tests/replay.rs` replays a recorded day of work touching every write kind into an empty database, and every table but the machine's own matches. Review round 1 replaced the words with typed operations; see below.

### Licences of the new crates (NFR-006)

Read from each crate's `Cargo.toml` in the registry on 2026-12-01; all are MIT-compatible.

| Crate | Version | Licence |
| --- | --- | --- |
| ureq | 3.5.2 | MIT OR Apache-2.0 |
| ureq-proto | 0.7.1 | MIT OR Apache-2.0 |
| utf8-zero | 0.8.1 | MIT OR Apache-2.0 |
| cookie_store (locked, not built) | 0.22.1 | MIT OR Apache-2.0 |
| document-features (locked, not built) | 0.2.12 | MIT OR Apache-2.0 |
| litrs (locked, not built) | 1.1.0 | MIT OR Apache-2.0 |

Already in `Cargo.lock` and newly used: rustls 0.23.46 (Apache-2.0 OR ISC OR MIT), rustls-platform-verifier 0.7.1 (MIT OR Apache-2.0), ring 0.17.14, and uuid 1.29.3 (`v7`) in the core.

### Decisions and corrections

- **Cloudflare, from T1.8:** phase 2 adds no `CF-Connecting-IP` support. The service sits behind the platform's Traefik, so it can't tell Cloudflare's header from one a client made up, and trusting it would let anyone pick the address their rate limit counts. The deploy guide recommends a DNS-only record, or Full (strict) behind the proxy, and says the rate limits then count Cloudflare's edge (`d94261a`). The guide is written for anyone who self-hosts, and deploys from `main` until a release has `deploy/sync/`.
- The dependency-graph test now follows each workspace member's normal dependencies from its `Cargo.toml`, so the CLI and the app can dev-depend on the service for in-process tests (AC-012); a guard checks the CLI still reaches the client.
- A raw rusqlite connection can't insert into a synced table, since the trigger's function isn't registered there; the CLI tests' `env.sql` opens the database through the core.
- Holds are re-judged on replay in phase 2 and checked against `effects`; phase 4 applies `effects` instead (FR-019).
- Operations are recorded only on a connected machine, and a workspace created before connecting has no create operation.
- The existing tests changed only where they pin the schema version (5 to 6), the app's readable range (3 to 6), and the command and code lists; no behaviour test changed.

### Review round 1 (PR #77)

Two reviews of `7b878ff` (standards and spec; logic and security) found 7 Medium and 13 Low issues. The fixes are in `e1e25e8` (typed operations, sharing on connect, and most Lows), `21729a8` (instruction numbers), and `f147750` (the app following the CLI, and the reconnect wait).

- **Typed operations ([ADR 0019](../../../docs/adr/0019-typed-sync-operations.md)):** the envelope and an `Operation` enum with one variant per write kind are in `orcnotes_core::sync::operation`, naming every row by global ID. The CLI maps a parsed command to its operation and back (`operations/map.rs`), so replay never runs the parser and can't run a command outside the catalogue, such as `sync disconnect`. A rename on another machine no longer breaks replay. `tests/replay.rs` checks exactly one operation per write.
- **Share every workspace on connect** (owner decision, 2026-12-01: "Connecting a machine sends a snapshot of every workspace it has."): connecting records one `workspace.snapshot` per workspace not yet shared with that service. `sync connect` refuses with `SYNC_SHARE_UNCONFIRMED`, naming them, until `--share-workspaces` is given, and Settings › Sync lists them and says "Connect and share". FR-014 didn't need a revise: its clause on an existing local workspace staying separate concerns a checkout linking to a workspace made elsewhere.
- **Instruction numbers:** slots alone didn't keep instructions apart, since instructions were numbered across the machine and numbers from before connecting use every last digit. Workspace instructions are now numbered per workspace by slot, global and harness ones end in 0, and connecting renumbers what it must and reports it (`renumbered`). ADRs 0003 and 0015 are amended.
- **The app follows the CLI:** the data-folder watcher reads `sync.json` and `sync-token` each tick and tells the worker when they change.
- **Reconnect waits** start again from one second only after a stream that sent `hello` or stayed up past the silence limit. The new silence test found that ureq reports a read timeout inside an I/O error of kind `Other`, so silence was being reported as a dropped connection; `stream::silence_or` now looks inside.
- The Lows: a failed connect removes the token it stored; an address with user info is refused; `machine add` takes no session, since a machine belongs to no workspace (ADR 0004 note); machine-level writes carry no workspace; `workspace link` links only a workspace received from another machine whose remote matches; `--follow-up-runs-on`; `runs_on` is always printed; contract pins for `machine add`, `workspace link`, and `sync connect`; the Cloudflare section; Slot, Global ID, and Outbox in the glossary; `ActionButton`'s `type`; ADR notes moved to their right place; and each `--reason`'s help says where it's kept.

### Review round 2 (PR #77)

One review of `9b199fc` found 3 Medium and 5 Low issues.

- **Snapshots could be steered** (`bdc98ec`): a crafted column name turned the insert into an upsert of any local row. `snapshot::apply` now checks the snapshot against this machine's own schema first, and `command_of` resolves every `Ref` only within the operation's workspace. The review's `pwned` case is a test.
- **Connecting is all or nothing** (`a2a4361`): the share, the renumbering, and `sync.json` and `sync-token` are written in one transaction, so a failure after the service took the connect token leaves the machine unconnected, and says the token is used up. Chosen over retrying the share on later writes, since a half-connected machine would record operations no other machine can receive.
- **Old instruction numbers** (`a2a4361`): renumbering backs up with `VACUUM INTO`, keeps each move in `instruction_renumbers`, and refuses an old short ID with `INSTRUCTION_RENUMBERED`. A workspace instruction ending in 0 now moves to the next number in its workspace that doesn't end in 0, not one in the slot, so the plan is known before the service gives the slot and can be shown first. The owner allowed the app to renumber on connect, shown first ("Allow it, shown first", 2026-12-01).
- The Lows: `expect` and `effects` typed in the core (`c9d44ae`); unknown fields refused (`7364102`); the wording of decision 4 (`b48ea5a`); a CLI disconnect shown at once (`be8bbb7`); and the app sending exactly what it showed (`a2a4361`).

### Review round 3 (PR #77)

One review of `fa12b1e` found 1 Medium and 4 Low issues; the owner chose to fix them, then hold the full final round.

- **Old global numbers** (`a1263a1`): a renumbered global or harness instruction's old number was refused in every workspace, so a received workspace's own `i1` answered "now i10". The refusal now holds outside any workspace, and in a workspace only when this machine held it when it renumbered and no instruction of the workspace has the number. Replay is never refused, since it names rows by global ID. The cost: in a workspace this machine held, another machine can later number an instruction `i<N>` that was once this machine's global `i<N>`, and then the stale short ID names that instruction.
- **Crash during connect** (`5db0538`): the settings files are now written after the share commits, not inside its transaction, so a crash leaves the machine unconnected rather than connected with nothing shared. A committed share is kept, and connecting again to that service shares nothing twice. A marker checked on open was rejected: a reader, such as the app's watcher, would see a connect's files before its transaction committed.
- **Snapshots** (`a780d7c`): machine rows that no session or entry names are refused, and moving ids past this database's uses `checked_add`.
- **The skill** (`f48557c`): agents show the user both the workspaces and every renumbering before `--share-workspaces`.

### Notes for phase 3

- **The envelope the service sends back:** `Envelope::from_json` refuses any field it doesn't know, by reading the envelope, writing it again, and comparing. The service adds `seq` and `received_at` to each operation it stores. The stream must carry them beside the envelope, as `{seq, received_at, envelope}`, or the receiving side must take them off before `from_json`; sent inline in the envelope, every received operation would be refused.

### Final round (PR #77)

Two reviews of `8bf9983` found 4 Medium and 13 Low issues; the owner chose to fix them all in the PR, then hold one more round.

- **Disconnecting is a pause** (owner decision, 2026-12-02, "A pause"; `8ca1fa4`): a disconnected machine keeps writing as the connection it paused, in its slot, and records every write. `machine_seq` is counted per machine. Connecting again settles the backlog in the share's transaction: kept for the same machine and service; sent as the new machine after a removal and re-add; dropped for another service, which is a fresh first connect. This replaces the open question on writes while disconnected.
- **A machine's own share** (`64f19a0`): connecting records one `machine.snapshot` with the machine's global and harness instructions and global friction policies, under the same confirmation. Receivers keep it in `received_machine_shares`, read-only, and apply none of it.
- **Old global numbers** (`48f0fa6`): a per-workspace `instruction_floor`, carried by the snapshot, keeps every machine numbering a held workspace's instructions above the old global numbers, so an old number always answers with a pointer. This replaces round 3's trade-off.
- **Snapshot checks** (`ff8a2cf`, `0139691`): a table selected by workspace must carry `workspace_id`, friction policies must be the workspace's, and short-ID numbers stay below `NUMBER_CEILING`, 10^12; `number_after` refuses rather than overflows. A renumbering with no backup before it is refused (`282d259`).
- The other Lows: the four refusals' details pinned (`e0dccad`), ADR 0019 on why a snapshot ships rows, with replay refusing another schema's (`5bbcfac`), the glossary (`11ea467`), the deploy guide on `v0.3.2` and certificate renewals (`d677905`, and the README on main in `45c61e9`), ADR 0007's reference and the views test (`ea9d4b2`), the skill's leading command and Settings' button order and divider (in `64f19a0`).

### Fix round (PR #77)

One review of `8bf9983..8a9a2a7` found 3 Medium and 3 Low issues. The owner chose "Merge now, fix first in phase 3" (2026-12-02): the Lows are fixed in the PR (`2f84d46`, `d5b29c7`, `bf591d7`), and the Mediums, none reachable until phase 3 sends anything, are phase 3's first tasks:

- [#82](https://github.com/Hexsis-LLC/orc-notes/issues/82): a workspace created after connecting gets no instruction floor, so another machine can take an old global number there, and on this machine the number points at the global instruction.
- [#83](https://github.com/Hexsis-LLC/orc-notes/issues/83): a removed machine that disconnects is paused, keeps numbering in a slot the service has freed, and a re-add adopts its writes under a new slot. The orchestrator ruled, under decision 12 of "Build sync to the approved plan" (a removed machine's CLI refuses writes): disconnecting a removed connection means leaving, not a pause, and re-adding it is a fresh first connect, with a full snapshot and a new identity.
- [#84](https://github.com/Hexsis-LLC/orc-notes/issues/84): leaving a service for another and coming back keeps the old service's `shared:` and `machine_seq:` keys, so the return shares nothing, loses the dropped writes, and leaves a sequence gap.

### Open questions for later phases

- **Phase 3, the app applying operations:** replay runs command code in the `orcnotes` library. The app either links that library or the replay moves into the core (ADR 0019).
- **Phase 3 or 4, two machines with workspaces of the same name:** workspace names are unique on a machine, so applying another machine's snapshot of `orc-notes` beside a local `orc-notes` conflicts. Whether to rename, merge, or refuse may be the owner's call.
- **Phase 3, another machine's global instruction changes:** replay applies an `instructions.add`, `edit`, or `remove` of a global or harness instruction as this machine's own. Phase 3 must apply them to the sender's share in `received_machine_shares`, read-only, never to this machine's instructions.

### Phase completion

- Product commits `43a3bdb` (cli-connect), `f41577a` (app-connect), `9453fca` (schema-6), `65cb15d` (operations), with `d94261a` (the deploy guide) and `d4629c0` (`skills-lock.json` from `task setup`); `task check` passed before each.
- Human verification: passed, with three parts not checked (two the owner's, one the orchestrator's), recorded 2026-12-03 in execution `2026-12-03T10-25-48-619Z` against `b14956e` (0.4.0's release merge, which holds PR #77's merge `997933d`). Checked: the orchestrator ran `orcnotes sync status` on both of the owner's machines on 2026-12-03, and each showed MacBook Pro (slot 1) and Omarchy (slot 2) Live on 0.4.0, with the service at `https://orc.ex3.dev` on 0.4.0; the owner's screenshot of the Mac app's Settings › Sync showed both machines Live; both machines were connected from the CLI, after the owner approved each one's share lists. **Not checked:** connecting and disconnecting from Settings › Sync, and the web UI's Machines page. Told those parts were left, the owner said "Well, start that. What are we waiting for?", so they are deferred on the owner's instruction to start phase 3, not passed ([decision](../../../docs/product-decisions.md#start-syncs-phase-3-with-two-parts-of-phase-2s-check-not-checked)). The in-process tests cover them meanwhile: the app's `tests/sync.rs` (connect, disconnect, and the stream going Live and off) and the service's `tests/web.rs`. Not in the relayed evidence either, and so not checked: reading the migration's backup and the replay test, which the plan's outcome also names and which is the orchestrator's to read. Phase 3's manual check (T3.10) needs a release on both machines anyway, and carries all three: the owner checks the Settings › Sync buttons and the Machines page, and the orchestrator reads the migration's backup and the replay test.

## Phase 3: A live, read-only view of the other machines

### Inputs read

- Phase 2's learning above, the Pattern Seed, the spec (revision 4) and plan (revision 5), issues #82 to #84, ADRs 0003, 0004, 0007, 0008, 0015 to 0019, `docs/operations/sync-service.md`, `docs/development/writing-tests.md`, `desktop-app.md`, and the code the phase changes.

### Task observations

- T3.1 (`99cdff3a`, #82): the issue's smaller option. `instruction::ensure_current` counts a global renumbering in a workspace only when the workspace existed when it renumbered (`w.created_at <= r.renumbered_at`); a workspace made afterwards has no floor, and an old global number there names whatever instruction holds it. ADR 0003 has a note. The test waits 5 ms before making W2, since stored times have millisecond precision.
- T3.2 (`b519b31a`, #83): disconnecting a connection with `removed_at` keeps no paused connection, so the machine records nothing. A connect after leaving, or of a paused machine the admin removed and added again, is a fresh first connect. `Backlog::Adopt` went. Settings › Sync's exact-share check skips workspaces and the machine share the same service already had, or a re-added machine would be refused after its connect token was spent. The register's "Treat disconnecting as a pause" has a Changed note, and the skill and ADR 0015 follow.
- T3.3 (`a53d716f`, #84): `Backlog::Drop` merged into `Fresh`: every connect but the same machine's return to the same service drops unsent operations and forgets every `shared:` key. **Correction to the issue's fix:** forgetting `machine_seq:` would repeat numbers a service already holds once sends exist (the new outbox test hit the `(machine, machine_seq)` unique index); each identity's count goes back to the highest `machine_seq` it sent instead, so a return as the same identity follows on with no gap and no repeat, and a new identity counts from 1. This also fixed T3.2's first `Fresh`, which no release reached. Stale copies on the first service's other machines: handled, not refused, in T3.6.
- T3.4 (`ba49d7c8`): service schema 2, as the orchestrator approved: `operations` (`seq` AUTOINCREMENT, `op` unique, `machine_id` and `machine_seq` unique together, `workspace`, `kind`, the envelope as sent, `size`, `received_at`), `workspaces (gid, name)`, and `cursor` and `cursor_at` on `machines`. No constraint ties an envelope's text to its row, so `workspace-delete` can erase it in place later. The service depends on `orcnotes-core` for the envelope types; it reads only a workspace's name from a body. The stream relays operations only with `Last-Event-ID` or `?after=`, so 0.4.0's app is unaffected; every answer's `service` gains `last_seq`. The image was built once with the core dependency (it embeds `skills/` and `packaging/` files, which the build context keeps), refused to start without a secret as before, and was removed.
- T3.5 (`a7434e5f`): the CLI sends after a write, up to 100 operations, within 1.5 s (1 s to connect), skipping the network for 30 s after a failure (`sync_state.send_failed_at`). The envelope gains `sync`. **The code came before its tests here**; the tests were then checked red with the send switched off (12 of 16 failed).
- T3.6 (`a50fe4d5`): read-only copies in `sync/machines/<machine>/` (`orcnotes::copies`). The app links the `orcnotes` library for replay (ADR 0019's open question). `scope::with_cursor` stores a copy's cursor in each write transaction of the operation it applies. A machine's own share is mirrored as rows (`snapshot::mirror_machine`), so its later global instruction changes replay in its copy; a newer workspace snapshot removes the held one first (`snapshot::remove_received`). An operation a copy can't apply stops that copy (`copy_stopped`), and this machine's cursor moves on. Clients send `orcnotes-time`; the service keeps each machine's skew in memory only, for the web UI. The worker holds `sync-live.lock` while live.
- T3.7 (`718a2dfb`): one read command, `other_machines`, and one Other machines page, rather than machine-scoped versions of every view; the sidebar offers it only while another machine's work is held. 35 commands.
- T3.8 (`c0a0d6b0`): `copies::catch_up` pages 500 operations at a time. A recorded day of over 40 kinds of write catches up on a second machine in under 10 s, and its copy matches the writer's database table for table.
- T3.9 (`4adf9b65`): `orcnotes::sync_now`, run by `orcnotes sync now` and the app's `sync_now` (36 commands), with `SYNC_NOT_CONNECTED`. A lock file per copy serializes appliers across processes; a four-thread test didn't race without it, so it stands as a guard.

### Decisions and corrections

- Copies, not the main database, hold other machines' work in phase 3; phase 4 folds them in.
- The service's in-memory skew avoids changing what it stores; it's lost on restart until each machine's next request.
- `sync now` sends in a loop until nothing waits or a send fails, so more than 100 queued operations all go.

- **AC-021's pinned lists:** AC-021 says ADR 0007's lists change only by `sync_now`. T3.7 also added `other_machines`, the read command FR-018's views need, so the app has 36 commands. A deviation from AC-021's wording, recorded here rather than in a revise: the command only reads the copies.

### Review round 1 (PR #101)

Two reviews of `558e85a1`. Review B (service, protocol, data): 2 High, 2 Medium, 4 Low. Review A (app, UI, docs): 5 Medium, 8 Low. All fixed in one commit after `task check`:

- **H1, an operation over 256 KiB:** the owner's Mac holds 172 unsent operations, the largest the 0.4.0 connect snapshot at 1,362,632 bytes. At send time the machine splits any unsent operation over 240 KiB into `operation.part` operations, read as plain JSON so 0.4.0's body splits too; later unsent operations and the count move up past them. Receivers keep the parts in the sender's copy and apply the reassembled whole with the last part. Tested with snapshots of 400 KiB and 3 MiB, each caught up whole on a second machine. A refusal waiting can't fix no longer starts the 30-second wait, and `sync now` reports it as `SYNC_OPERATION_REFUSED`.
- **H2:** sends are filled by bytes too (2 MiB less 64 KiB), and a 413 halves the send; twelve 200 KiB entries go in one `sync now` (red with both switched off).
- **M1:** replay removes a received workspace and applies its newer snapshot in one transaction; a broken newer snapshot leaves the copy's old workspace.
- **M2, a service restored from a backup:** a `SEQ_GAP` below what the machine sent marks what it sent from `expected` unsent and resends; before catching up, and before the app's stream opens, a machine checks the service still holds the operation at its cursor (`cursor_op`) and rebuilds its copies when it doesn't. The deploy guide says what a restore does.
- **Lows:** the service authenticates before reading a send; cursors only move forward in SQL except on reset; `sync now` restarts stopped copies so a fixed build goes on; tests for a refusal that isn't the network, 101 queued, and a repeat after a crash.
- **Review A:** other machines' friction policies; `received` counts only other machines' operations; fetch-stage refusals map as the send's do; Settings › Sync speaks plainly, names stopped copies by machine, and shows Syncing…; T2.6's third part (above); the page's formatters, empty lines, and icon; the skill, docs, glossary, and ADR 0015.

### Open questions for later phases

- An operation whose replay writes in more than one transaction could leave a copy half applied if the process dies between them; the copy then stops on the re-applied operation. Phase 4's replay into the main database should apply each operation in one transaction.
- Opening another machine's entry in the full entry views waits for phase 4's single database.
- The README's "Nothing is sent to the service yet" changes on `main` at release, under the owner's README rule.

### Phase completion

- Product commits `99cdff3a`, `b519b31a`, `a53d716f`, `ba49d7c8`, `a7434e5f`, `a50fe4d5`, `718a2dfb`, `c0a0d6b0`, and `4adf9b65`; `task check` passed before each.
- Human verification: pending. T3.10 needs a release on both of the owner's machines; the owner measures a write showing in the other app within a second, a day offline catching up in seconds, the CLI's added time with the service down, and uses Sync now, and decides with the measurements whether phase 4 starts. T2.6's carry-over goes with it: the owner checks Settings › Sync's Connect and Disconnect and the web UI's Machines page, and the orchestrator reads the schema 6 migration's backup and the replay test.

## Phase 4: Every machine's work in the main views and the CLI, read-only

### Inputs read

- The spec (revision 6) and plan (revision 7), phase 3's learning above, issues #113 to #116, ADRs 0003, 0004, 0007, 0008, 0009, 0015, 0019, the `workspace-rename` and `workspace-delete` specs (`WORKSPACE_ON_OTHER_MACHINE`, the owning machine), `workspace-locations`' card (#122), and the code each task changes.

### The agreement search (T4.1)

Searched every doc, ADR, dated record, the skill, `README.md`, and `.cadre/` for text on other machines' work, references, and instructions applying per machine:

- **Amended:** `docs/product/overview.md` (the sync bullets); `GLOSSARY.md` (**Read-only copy**; new **Owning machine** and **Machine-qualified reference**); the register's "Build sync to the approved plan" (decision 4) and "Share every workspace when a machine connects" get Changed notes.
- **Notes added:** ADRs 0003 and 0009 (T4.1), 0004 (T4.3), 0007 and 0008 (T4.4).
- **Agree until phase 5 ships, then amended there:** the skill's sync section and its numbering bullet, GLOSSARY's **Machine share**, ADR 0019's machine share, and ADR 0003's and ADR 0015's 2026-12-01 notes on global numbers ending in 0. They describe today's behaviour: instructions still apply per machine until phase 5.
- **Agree until T4.5 lands, then amended there:** `desktop-app.md`'s `/machines` route and the skill's and overview's "the app on its Other machines page" (review round 1, L9).

### Task observations

- T4.1 (`586a72e`): the register entries, ADR 0025 (0023 and 0024 are taken on the delete and rename branches), the glossary.
- T4.2 (`bf81375`): `orcnotes::holders` is the one resolver. The machine part of a reference is percent-encoded before `@`; `Owner` and `Session.machine` are `None` when the session records no machine, and the reader fills in the machine whose work it reads.
- T4.3 (`39c7688`): `--machine` is a global flag; `Context::read` reads the copy through `ReadOnlyStore`; `WORKSPACE_NOT_FOUND` from a name carries `details.workspace`, which main maps to `WORKSPACE_ON_OTHER_MACHINE` when only a copy holds the name.
- T4.4 (`3b592dc`): `AppState::read_on` reads a copy by global ID; `commands::owned` adds `held_on` and fills owners; the watcher polls each copy.

### Review round 1 (PRs #132, #133, #134)

One High, five Mediums, nine Lows:

- **H1:** `Holdings::read` read each copy's stopped reason through `copies::stopped`, which opened copies with `Store::open`, migrating and backing up an older-schema copy. The holdings now read it through `read_only::open`; `copies::stopped` itself is fixed in #129. Tested with a schema 6 copy.
- **M1 to M5:** `--machine` on every workspace read, with the context refusing a read that would read this machine's work in its place; `link instruction --machine`; `show` and the app refusing a copy-held reference until they read copies; a left-over copy named by its global ID, listed machines winning a name; session and entry text naming the machine.
- **Lows:** here checked first and a copy's `WORKSPACE_RENAMED` counting as holding the name; plain words for a copy that can't be read; `workspace list --all-machines` keeping this machine's own while reading another's; a quoted machine name in the advice; `init --from` advice; the register's Changed notes and the marked edit in the #116 quote; this learning; the docs not claiming the app's main views before T4.5.

### Review round 2 (PRs #132, #133, #134, #137)

- **N1, High:** with #137 alone, the front end linked other machines' cards and groups to this machine's workspace of the same name. T4.5's PR stacks on #137 and they merge together; T4.5 keys every card, group, and sidebar row by workspace and machine.
- **N2:** the `WORKSPACE_ON_OTHER_MACHINE` advice is chosen by `takes_machine()`, so `session check` and the instructions due in a session name the machine to run on.
- **N3:** `other_machines` drops its workspace listing in T4.5, as T4.4 said, rather than in #137: the Other machines page links to each machine's workspaces in the main views, and its instructions' references name the machine.
- **N4, N5, N6:** the workspace command's reference names the machine; the glossary followed the app's views; `not_readable_here` went once nothing used it.
- **Rebuilding copies:** `restart_stopped` writes a `rebuilding` marker while it rebuilds a copy, and the holdings leave such a copy out (FR-026).
- **The pinned `--machine` reads** gained `entry diff`, `fog history`, `friction show`, `friction policy history`, `checkpoint show`, and `retro`.

## Phase 5: Global, harness, and machine instructions across machines

### Inputs read

- The spec (revisions 6 and 7) and plan (revisions 8 and 9), phase 4's learning above, issue #116, ADRs 0002, 0003, 0005, 0007, 0015, 0019, and 0024, and `workspace-rename`'s schema 8 migration on arrival.

### Task observations

- T5.1 (`5b00919`): snapshots migrate on arrival from schema 7 to 8 (`workspace-rename`'s step) and now from 8 to 9; a newer schema is still refused. Fixture snapshots from schema 8 sit beside rename's schema 7 one.
- T5.2 (`79cde3f`): schema 9 adds `instructions.scope_machine` and `owner_machine`. The orchestrator approved storing a machine instruction as `layer = 'global'` with a `scope_machine`, and one harness on one machine as `harness` with it, so the layer's `CHECK` and the triggers stay; only storage sees this, and the model, CLI, app, and operation bodies say `machine` (ADR 0002's note). Numbers move to the machine's slot once, after a backup, with `INSTRUCTION_RENUMBERED` pointers and a fresh machine share.
- T5.3 (`afed316`): the CLI keeps other machines' instructions from their copies, by global ID, when a copy's cursor moved; this machine's global ID and name live in `sync_state`, so machine instructions apply while paused. Replay of a machine-level write with no workspace and no session acts in no workspace, which fixed copies that stopped on a global instruction's add.
- T5.4 (`0f1b274`): the Instructions screen lists the kept instructions in its own groups, each with where it applies and whose it is; the groups read from copies went.

### Review round 1 (PR #142)

- **H1:** a live instruction holding a number, own or kept, wins over a renumbering pointer; acknowledging looks among the session's pending ones first; a reference naming no machine to a number both could mean is refused with `REFERENCE_AMBIGUOUS`; one naming this machine answers with where its own moved.
- **H2:** a copy imports each instruction an operation names that its machine kept from another, from this machine's database or the owner's copy, with its owner, rather than the share carrying kept rows: a share is recorded once, so kept rows in it go stale, and acknowledgements and `--for` need the row as much as holds do. Copies list only their own.
- **L4, L5:** a machine the service no longer lists, and a kept instruction whose update is held back, are kept in `sync_state` (`unlisted_owner:<machine>`, `held_instruction:<gid>`), with no schema change; both stop applying and drop pending state.


## Phase 6: Shared workspaces and two-way sync for session work

### Task observations

- T6.20: 70 checks with built binaries passed on `d4c7bf1c`, in the execution's journal.
- **A service of today refuses the first build's operations.** A development build can link only through a service of its own time, so checking its upgrade needs both builds.
- **Upgrade the service before the machines.** Machines on schema 16 keep their writes queued until it is, and lose none.
- **Leave more than 30 seconds after a failed send ends,** not after the write starts, or the next write skips the network and a timing measures nothing.

### Open questions for later phases

- A service whose history holds `workspace.link`, which only a development build sent, stops every new machine at it.

## Phase 7: Linking, the first version

### Task observations

- T7.1 to T7.3 (`0afe2f6a`, `ea3a0ace`): a membership is one value in `sync_state`, so linking needs no schema step, and a 0.7.0 machine stops at `workspace.group` without losing work. One copy whose links can't be read must leave out its own part only.
- T7.4 (`4c7cb26d`): machines repeat short IDs, so the app keys an item by its machine's workspace and its ID, and a label that names an item by its ID needs its machine too.
- T7.5 (`90f0bae3`): a merge is a mark in one part, and what a list shows is worked out from every part's marks on each read. Whatever reads a list's items also has to follow the marks: links, counts, and blockers.
- T7.6 (`d80fb441`): 39 checks with built binaries, in `docs/qualification/linked-projects-2026-12-25.md`.

### Review round 1 (PR #353)

- **A reference carries its workspace.** Reducing `orcnotes://other/entry/e1` to `e1` read another entry with no notice. A read that takes a reference checks whose workspace it names before it uses the short ID.
- **One part per machine is a rule to enforce,** not only to state: a second clone could join, and a merge there marked the first clone's entry.
- **What says that something ended can be deleted.** A deleted workspace took its record of unlinking with it, so the other part's link stood again. Membership leaves out workspaces recorded as deleted.
- **"Can't be read" isn't "not there":** a delete, a notice, and a count each have to tell the two apart.
- **A script's check has to read the whole answer.** T7.6's first record said a 0.6.0 machine gave no word that a copy had stopped, because its script read `notices` and not `data.stopped`.
