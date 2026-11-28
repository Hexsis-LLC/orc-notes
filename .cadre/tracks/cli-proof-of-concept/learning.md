# Incremental Learning: CLI proof of concept

Never overwrite an earlier phase. Each phase begins by reading the learning of every declared dependency phase. A root phase reads the marked Pattern Seed section below. Parallel sibling phases do not assume or consume each other's learning.

<!-- cadre:pattern-seed:start -->
## Pattern Seed

<!-- cadre:memory:start -->
{"schemaVersion":1,"specRevision":1,"planRevision":4,"patterns":[]}
<!-- cadre:memory:end -->

Record every applicable pattern as {"path":"patterns/<slug>.md","sha256":"<SHA-256 of exact approved bytes>"} in the patterns array. Keep the human-readable relevance and constraints below synchronized. An empty array means no existing pattern applies, never missing research.

- Spec revision: 1
- Plan revision: 4

| Pattern | Relevance to this track | Constraints to carry forward |
| --- | --- | --- |
| None | `.cadre/patterns/index.md` lists no patterns: no track has completed yet, so none can apply. | Carry forward the project guidance instead: `.cadre/guidelines.md` (core owns every rule, one transaction per command, text and `--json` as public interfaces, Given/When/Then tests asserting only their names) and its "Delivering through Cadre" notes (real SHA-256 handoff hashes, delete merged branches with `git branch -d`, keep `.cadre/` out of formatters). |

No existing pattern is relevant; this states that explicitly rather than inventing guidance.
<!-- cadre:pattern-seed:end -->

## Phase 1: Scaffold and architecture records

### Inputs read

Pattern Seed (no patterns), `.cadre/guidelines.md`, `.cadre/tech-stack.md`, the approved spec and plan, `docs/development/writing-tests.md`, ADR 0001.

### Task observations

- T1.1, T1.2 (`af4754d`): crates at `crates/ornotes-core` (lib `ornotes_core`) and `crates/ornotes` (bin); toolchain pinned to 1.100.1; `task check` runs fmt, clippy `-D warnings`, and tests.
- T1.3 (`bd6b6f9`): Rust Given/When/Then convention (`given_` module with `setup()`, `when_` module with `act()`, `then_` tests); shared test helpers in `tests/support/`.
- T1.4 to T1.6 (`700b60c`): ADRs 0002 (schema), 0003 (IDs and references), 0004 (output contract).

### Decisions and corrections

- Instruction IDs `i<N>` are machine-wide, not per workspace, because global and harness instructions belong to no workspace (ADR 0003).
- Workflow changes write a version for every entry whose snapshot changed, one generic rule (ADR 0002).
- Version snapshots store names, so history survives renames.

### Reusable pattern candidates

None yet.

### Phase completion

- Commit: `700b60cfedc9c81c8a1ba857f8f5616dbe048694`
- Human verification: not claimed; agent verification under persisted Autonomous mode.

## Phase 2: Core store, workspaces, and sessions

### Inputs read

Phase 1 learning, ADRs 0002 to 0004, the spec's FR-001 to FR-011.

### Task observations

- T2.1, T2.2 (`995216f`): `Store::open(dir)`, `read()` (deferred) and `write()` (`BEGIN IMMEDIATE`, commit only on `Ok`); migration 1 holds every table; backup via `VACUUM INTO` only for an existing database.
- T2.3 (`7557cf4`): `detect::locate(cwd, workspace)` returns `Locator::Repository(root)` or `Locator::Named(name)`; resolution reads `.git` and `commondir` directly.
- T2.4 (`4d6422c`): `workspace::{find, find_by_name, list, init}`; `baseline.rs` is the single source of FR-006; `types.rs` holds `StatusGroup` and the name rules.
- T2.5 (`0207646`): `session::{start, resume, find, acting, list, reopen, delete, restore, record_write}`; `Session` carries unfinished and fog counts.

### Decisions and corrections

- Core functions take `&rusqlite::Connection` (a `Transaction` derefs to it), so the CLI composes one transaction per command.
- `percent-encoding` and `similar` are already declared in the core's `Cargo.toml`, so Phases 3 and 4 add no dependency lines and don't conflict.
- Session close is not in `session.rs`; Phase 3 adds it beside the entry and fog rules (a dead `mark_closed` helper failed clippy).
- Core tests share `tests/support/mod.rs` (`TestStore`, `TestWorkspace` with `write`, `write_err`, `read`) and `tests/support/git.rs`.
- Run `cargo fmt --all` before committing: `task check` stops at the format check.

### Reusable pattern candidates

- One generic "write a version for every entry whose snapshot changed" rule, planned for Phase 3.

### Phase completion

- Commit: `0207646c19e536c8f1cea51dc5847609f8db0414`
- Human verification: not claimed; agent verification under persisted Autonomous mode.

## Phase 4: Core instructions and references

### Inputs read

Phase 2 learning, ADRs 0002 to 0004, the spec's FR-024 to FR-029. Ran as a phase worker in its own worktree, in parallel with Phase 3.

### Task observations

- T4.1, T4.2 (`672ab43`): `instruction::{add, edit, remove, get, list, applicable, due, parse_id}`; `Layer`, `Cadence` (`start`, `close`, `every:<N>`), `Moment` (`Start`, `Write { count }`, `Close`).
- T4.3 (`36b2fe4`): `workflow_reference::workflow_reference` reads the tables directly; `instruction::view` returns `InstructionsView { global, harness, workspace, workflows }`.
- T4.4 (`5b6f8c6`): `reference::{Reference, Target, ViewFilter, parse}` with `Display`; strict percent-encoding.
- Integrated by merge `60c4a1c`.

### Decisions and corrections

- An invalid cadence is `INVALID_INPUT` in the core; the CLI must parse `--cadence` with clap so AC-022's exit code 2 holds.
- The reference parser accepts filters in any order but builds them in ADR 0003's order; `e012` is canonicalised to `e12`.

### Reusable pattern candidates

- Separate `pub mod` blocks in `lib.rs` for parallel phases avoided a merge conflict.

### Phase completion

- Commit: `5b6f8c61fb40da8f997253bbd45545b54eee6d67` (merged as `60c4a1c`)
- Human verification: not claimed; agent verification under persisted Autonomous mode.

## Phase 3: Core workflows, entries, and fog

### Inputs read

Phase 2 learning, ADRs 0002 and 0003, the spec's FR-008, FR-010, and FR-012 to FR-023.

### Task observations

- T3.1 (`c056444`): `version.rs` (whole snapshots; `write_version` writes only on change; `sweep_workflow`) and `workflow.rs` (every workflow change in the caller's transaction, recorded in `workflow_changes`).
- T3.2 (`23fcc42`): `entry.rs` with add, edit, status (refusal details `{entry, from, to, allowed}`), workflow, history, show version, diff, list, changes since.
- T3.3 (`49329eb`): `link.rs`; `NewEntry` gained `parent`, `blocked_by`, `related_to`; `entry::add_in` creates an entry in another session.
- T3.4 (`534205b`): `fog.rs`; a fog item on an entry lives in that entry's session.
- T3.5 (`ae4ed9f`): entry delete, restore, and move to session with attached fog.
- T3.6 (`494f80f`): `session_work::{close, summary}` and `map::map`.

### Decisions and corrections

- "Most recently changed" orders by the newest `entry_versions.id`, because `updated_at` ties at millisecond precision.
- "related to" is stored once and read both ways, so linking writes a version for both entries.
- "part of" replaces an existing parent rather than refusing.
- Closing is in `session_work.rs`, not `session.rs`, because it needs entries and fog.

### Reusable pattern candidates

- Snapshot comparison as the single versioning rule: commands mutate tables, then call `write_version` on touched entries.

### Phase completion

- Commit: `494f80f91bec449a09744ea5392ce41b320fd6d4`
- Human verification: not claimed; agent verification under persisted Autonomous mode.

## Phase 5: CLI foundation and workspace, session, and instruction commands

### Inputs read

Phase 3 and Phase 4 learning, ADR 0004, the spec's FR-011 and FR-030 to FR-032.

### Task observations

- T5.1 (`bf6a824`): the whole clap tree in `cli.rs`, including commands for Phases 6 and 7, whose modules are stubs; `Context::{read, write, session_write}`; `output::{Output, Failure, emit, usage_error}`. This commit also holds the workspace, session, and instructions command code.
- T5.2 (`0890e65`), T5.3 (`3f44d5e`), T5.4 (`b90f0fb`): the integration tests for those commands.

### Decisions and corrections

- `--session` from the flag filters reads; `ORNOTES_SESSION` applies only to writes, so an agent with the variable set still sees every session's entries.
- `session_write` records the write and evaluates `every:<N>` in the same transaction as the change.
- A refused `session close` still returns its `close` instructions (`Failure.instructions`).
- Clap value parsers handle `--cadence`, `--layer`, and `--group`, so malformed values exit 2 (AC-022).
- The baseline's three workspace instructions take IDs `i1` to `i3`, so tests count from `i4` for later ones.

### Reusable pattern candidates

- Landing the full command tree with stub modules first let Phases 6 and 7 edit separate files.

### Phase completion

- Commit: `b90f0fbcd8924a61d1381d09c8e015a0b5da53ba`
- Human verification: not claimed; agent verification under persisted Autonomous mode.

## Phase 6: CLI workflow, entry, fog, map, and reference commands

### Inputs read

Phase 5 learning, ADR 0003, the spec's FR-012 to FR-023 and FR-028 to FR-029.

### Task observations

- T6.1 (`1006e04`): workflow commands; `--from any`; `<workflow>:<status>` targets.
- T6.2 (`24ab881`): entry commands; `--body-file -` reads standard input.
- T6.3 (`a2b28c4`): entry link and unlink (one of `--part-of`, `--blocked-by`, `--related-to`), fog commands, `map` as an indented tree.
- T6.4 (`5e8df5e`): `changes --since`.
- T6.5 (`00d6f67`): `link` checks that what it names exists; `show` resolves the workspace from the reference, so it works from any folder.

### Decisions and corrections

- clap's `propagate_version` broke subcommands with their own `--version` value flag (`entry show`, `link entry`): a debug assertion fires at run time. It is off; the contract tests in Phase 8 should run `Cli::command().debug_assert()`.
- The full AC-007 and AC-008 CLI checks live in `tests/links_fog_map.rs`, once entry and fog commands existed.

### Reusable pattern candidates

None new.

### Phase completion

- Commit: `00d6f676294ab4db05bc5e8bc869a6fa9223430f`
- Human verification: not claimed; agent verification under persisted Autonomous mode.

## Phase 7: Skill install and refresh

### Inputs read

Phase 5 learning, ADR 0004 (notices), the spec's FR-033 to FR-035. Ran as a phase worker in its own worktree, in parallel with Phase 6.

### Task observations

- T7.1 (`5b7b58f`): `skills/ornotes/SKILL.md` (an outline), embedded with `include_str!`; `skill.rs` resolves `CLAUDE_CONFIG_DIR` or `$HOME/.claude`; `skills install` and `skills status` never open the store.
- T7.2 (`5ba6d7a`): `skill::refresh()` runs before every command except `skills`; one read; a missing copy is never created; failures become notices.
- Integrated by merge `9b40a48`.

### Decisions and corrections

- The installed copy ends with `<!-- ornotes-skill-version: X.Y.Z -->`; writes go through a temporary file and a rename.
- Skills tests compare against the embedded file, so Phase 8's content changes don't break them.

### Reusable pattern candidates

None new.

### Phase completion

- Commit: `5ba6d7a` (merged as `9b40a48`)
- Human verification: not claimed; agent verification under persisted Autonomous mode.

## Phase 8: Skill content, contracts, and dogfood readiness

### Inputs read

Phase 6 and Phase 7 learning, ADR 0004, the spec's FR-033, NFR-001 to NFR-005, NFR-008.

### Task observations

- Before P8: `1fc7e0b` removed the stub helper `not_yet`, which became dead code once P7 merged and failed clippy on the merged tree.
- T8.1 (`73d8d29`): the full `SKILL.md`; tests in `crates/ornotes/src/skill.rs` check it names every baseline workflow and status and every top-level command.
- T8.2 (`ae53a9c`): `Cli::command().debug_assert()`, the pinned command tree, pinned JSON data shapes for 48 commands, envelopes, and error codes.
- T8.3 (`a4834e9`): 8 concurrent writers x 25 entries; a failed write leaves nothing; `Cargo.lock` has no HTTP client.
- T8.4 (`81d4de6`): `task bench`; measured reads 5.7 ms and writes 5.3 ms on average with 1,000 entries (targets 50 and 100).
- T8.5 (`f7d45f7`): `docs/development/cli.md`; final `task check` passed with 366 tests. The Cadre refresh changes are in the T8.5 handoff.

### Decisions and corrections

- Always run `task check` on the merged tree after an integration, and gate pushes with `&&`: one push (`9b40a48`) went out with a failing clippy check before `1fc7e0b` fixed it.
- Cadre needs a distinct commit for each commit group, so a check-only group still needs its own product commit.

### Reusable pattern candidates

- JSON shape pinning (`{sorted keys}`, `[first item]`, `_`) over a fixed scenario pins the whole output contract in one table.

### Phase completion

- Commit: `f7d45f7ab961df78c9d1c810c55f3876482c3cdc`
- Human verification: not claimed; agent verification under persisted Autonomous mode.

## Phase 9: Track-level User Manual Verification

### Inputs read

All phase learning above, the spec's AC-032.

### Task observations

- T9.1: the orchestrator agent ran the dogfood check on the real install at `f7d45f7` and everything behaved as the spec says. `cargo install` needed `asdf reshim rust` before `ornotes` was on PATH (#5). Text-output findings are filed as #6 to #9 for later quick changes, outside this track.

### Decisions and corrections

- Recorded as automated verification under the persisted Autonomous mode, performed by the orchestrator agent; no human approval is claimed.

### Reusable pattern candidates

None new.

### Phase completion

- Commit: `f7d45f7ab961df78c9d1c810c55f3876482c3cdc`
- Human verification: not claimed; orchestrator-agent verification under persisted Autonomous mode.

## Review cycle 1

Reviewed `3c93e7d..f7d45f7` against every acceptance criterion. Findings, in `bugs/review-1.md`: `closed-session-stays-done` (Medium), `instructions-one-transaction` (Low), `session-map-cross-session-children` (Low). Phase 10 remediates them; the pattern seed still has no applicable patterns.

## Phase 10: Review remediation 1

### Inputs read

Review cycle 1 (`bugs/review-1.md`), Phase 3 and Phase 5 learning.

### Task observations

- T10.1 (`b515187`): `entry::ensure_closed_session_stays_done` runs after a status change, workflow change, or restore and before its version; `fog::add` refuses an entry whose session is closed.
- T10.2 (`12fa6fd`): instruction commands resolve the workspace, layer, and acting session inside one transaction.
- T10.3 (`73726e6`): a single-session map treats an entry whose parent belongs to another session as top level.

### Decisions and corrections

- Workflow-level changes (regroup, merge) still apply to every entry, including those of closed sessions, because the agent names each target status; only entry-level writes are refused.

### Reusable pattern candidates

- Enforce a session-level invariant with a check after the change and before the version, inside the command's transaction, so a refusal rolls everything back.

### Phase completion

- Commit: `73726e64e35bc0121348ee9e32ac604b557d5028`
- Human verification: not claimed; agent verification under persisted Autonomous mode.

## Phase 11: Track-level User Manual Verification

### Task observations

- T11.1: `task check` passed with 374 tests at `73726e6`, and the AC-032 loop rerun from a `cargo install` of this head into temporary folders succeeded.

### Phase completion

- Commit: `73726e64e35bc0121348ee9e32ac604b557d5028`
- Human verification: not claimed; agent verification under persisted Autonomous mode.

## Review cycle 2

Cadre's own pass over `3c93e7d..73726e6` found the cycle-1 findings resolved. The separate pull-request review of PR #4 at `e5a0756` then found one Medium and four Low findings, recorded in `bugs/review-2.md` with the orchestrator's approval under standing rule 2: `closed-session-stays-done` reopened for workflow-level changes, `worktree-separate-git-dir`, `since-duration-overflow`, `skill-refresh-symlink`, and `session-resume-test-name`. Phase 12 remediates them. Correction to Phase 10: workflow-level changes must also keep closed sessions done.

## Phase 12: Review remediation 2

### Inputs read

Review cycle 2 (`bugs/review-2.md`, from the pull-request review of PR #4), Phase 10 learning.

### Task observations

- T12.1 (`099302e`): `workflow::ensure_closed_sessions_stay_done` after regroup, merge, and remove, and inside `move_rows` before versions; refusal details list the entries and sessions.
- T12.2 (`2a5ea31`): a gitdir without `commondir` is the common Git folder, so separate-git-dir and submodule worktrees share a key.
- T12.3 (`e357e32`): `--since` durations use checked arithmetic; also fixed a `split_at` panic on a multibyte final character.
- T12.4 (`60936cd`): the skill is never written through a symlinked folder or file; refresh reports why in a notice, install exits 1.
- T12.5 (`36e0f25`): the session resume test now has an entry and fog item and asserts their IDs.

### Decisions and corrections

- Correction to Phase 10: workflow-level changes must also keep closed sessions done. Only changes that can move entries between groups are checked, so an older violation can't block a rename.
- A separate-git-dir repository's default workspace name comes from its Git folder (for example `store-git`).

### Reusable pattern candidates

- When guarding an invariant, check every code path that can change the guarded fields, not only the entry-level commands.

### Phase completion

- Commit: `36e0f25f5b44727fa0c245837559dbd7ee7a0b8a`
- Human verification: not claimed; agent verification under persisted Autonomous mode.

## Phase 13: Track-level User Manual Verification

### Task observations

- T13.1: `task check` passed with 394 tests at `36e0f25`, and the AC-032 loop rerun from a `cargo install` of this head into temporary folders succeeded.

### Phase completion

- Commit: `36e0f25f5b44727fa0c245837559dbd7ee7a0b8a`
- Human verification: not claimed; agent verification under persisted Autonomous mode.

## Review cycle 3

Cadre's own pass over `3c93e7d..36e0f25` found every earlier finding resolved. Round 2 of the pull-request review then found one Low finding, recorded in `bugs/review-3.md` with the orchestrator's approval under standing rule 2: `closed-session-deleted-advice`. Phase 14 remediates it.

## Phase 14: Review remediation 3

### Inputs read

Review cycle 3 (`bugs/review-3.md`, from round 2 of the pull-request review of PR #4), Phase 12 learning.

### Task observations

- T14.1 (`2e72859`): the closed-session refusal selects whether each session is deleted, lists `deleted_sessions` in its details, and tells the agent to run `ornotes session restore <session>` first; the refusal itself is unchanged.

### Decisions and corrections

- A refusal's advice must be something the agent can do from where it stands: hidden (deleted) sessions need restoring before reopen or move works.

### Reusable pattern candidates

None new.

### Phase completion

- Commit: `2e7285961fdd399976034b95e1a66d9da8081e6d`
- Human verification: not claimed; agent verification under persisted Autonomous mode.

## Phase 15: Track-level User Manual Verification

### Task observations

- T15.1: `task check` passed with 396 tests at `2e72859`, and the AC-032 loop rerun from a `cargo install` of this head into temporary folders succeeded.

### Phase completion

- Commit: `2e7285961fdd399976034b95e1a66d9da8081e6d`
- Human verification: not claimed; agent verification under persisted Autonomous mode.
