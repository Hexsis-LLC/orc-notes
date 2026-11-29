# Incremental Learning: Strict CLI for agents

Never overwrite an earlier phase. Each phase begins by reading the learning of every declared dependency phase. A root phase reads the marked Pattern Seed section below. Parallel sibling phases do not assume or consume each other's learning.

<!-- cadre:pattern-seed:start -->
## Pattern Seed

<!-- cadre:memory:start -->
{"schemaVersion":1,"specRevision":4,"planRevision":6,"patterns":[{"path":"patterns/core-invariant-guards.md","sha256":"7a71457e731df41da27d66271132227620b0f542b8c36d2a9527618e0ead79e2"}]}
<!-- cadre:memory:end -->

Record every applicable pattern as {"path":"patterns/<slug>.md","sha256":"<SHA-256 of exact approved bytes>"} in the patterns array. Keep the human-readable relevance and constraints below synchronized. An empty array means no existing pattern applies, never missing research.

- Spec revision: 4
- Plan revision: 6

| Pattern | Relevance to this track | Constraints to carry forward |
| --- | --- | --- |
| `patterns/core-invariant-guards.md` | Almost every requirement adds a core rule that several commands can break: the finish checks (`ENTRY_BLOCKED`, `ENTRY_HAS_UNFINISHED_CHILDREN`, beside #25's `ENTRY_HOLDS_FOG`) on `entry status`, `entry restore`, and every workflow-level change; the delete refusals; `NOT_IN_ACTING_SESSION` on every entry and fog write; `INSTRUCTIONS_PENDING` and `ENTRIES_OVERDUE` on every session write; `REGROUP_CHANGES_DONE` and `NO_PATH_TO_DONE` on workflow changes; and `NO_CHANGE` on every no-op. | Put each check in `ornotes-core`, not the CLI. Inside the command's transaction, make the change, run the check, then write versions, events, write counts, and pending instructions, so a refusal rolls everything back; refuse before the change only when the rule reads state the change doesn't touch. Find every path that changes the guarded fields, including bulk and workflow-level ones, and call the check on each. Check only operations that can break the rule, so an older violation can't block an unrelated change. Make each refusal say what to do from where the agent stands, and list what blocked it in `error.details` when it covers several items; a deleted session needs `ornotes session restore` first. Test each path Given/When/Then: refused, and nothing changed, including no new version. The guard doesn't repair data that broke the rule before it existed. |

Project guidance also carried forward: `.cadre/guidelines.md` (the core owns every rule, one transaction per command, text and `--json` as public interfaces with semantic versioning, Given/When/Then tests asserting only their names) and its "Delivering through Cadre" notes (real SHA-256 handoff hashes, one product commit per commit group, `task check` on the merged tree after integrating parallel lanes, `git branch -d` after merge, `.cadre/` kept out of formatters).
<!-- cadre:pattern-seed:end -->

## Phase 1: Rebase, decisions, and architecture records

### Inputs read

Pattern Seed (`core-invariant-guards.md`), `.cadre/guidelines.md` as merged by PR #23, issue #26, the approved spec and plan, `docs/product-decisions.md`, `docs/product/overview.md`, `GLOSSARY.md`, ADRs 0002 to 0004.

### Task observations

- T1.1, T1.2 (`894c382`): merged `origin/main` (`f3c1652`) instead of rebasing, so the reconciled track commit `1177617` stays reachable; schema is at version 2 with `log_lines`; eight register entries plus Changed notes.
- T1.3 (`87a8928`): overview and glossary amended; new terms Human note, Acknowledgement, Staleness rule.
- T1.4 to T1.6 (`a1483ea`): ADR 0005 (schema v3) and ADR 0006 (acknowledgement model); Amended notes on ADRs 0002 to 0004.

### Decisions and corrections

- ADR bodies keep their text and gain Amended notes (docs-governance), so ADR 0004's changes live in its note, not its body.
- `docs/development/cli.md`'s non-installed-build notice stays until P8 changes the code; T11.2 amends it.
- Refresh handoff (for T12.4): `.cadre/guidelines.md` says deleting an entry moves its fog to the top level, the update check is skipped silently, and a non-installed build prints a notice; all three change in this track.

### Reusable pattern candidates

None yet.

### Phase completion

- Commit: `a1483ea7cc7f29d9764da48c6f389dd7161d0931`
- Human verification: not claimed; Autonomous phase verification by the agent (task check 555 passed).

## Phase 2: Schema version 3, error codes, and shared plumbing

### Inputs read

Phase 1 learning, ADR 0005, ADR 0006, `crates/ornotes-core/src/{schema,store,version,types,clock,error}.rs`, both crates' `tests/support/mod.rs`.

### Task observations

- T2.2 (`000e636`): 26 codes added after `INSTRUCTION_NOT_FOUND`; variants are the CamelCase of each code (`ErrorCode::NoChange`, `ErrorCode::HumanNoteRequired`, ...).
- T2.1 (`a107fc5`): `MIGRATION_3`; `schema::create_at_version(conn, n)` (doc-hidden) builds fixtures at an older version. The old schema-1 fixture dropped tables from a newest-schema database, which can't undo v3's ALTERs.
- T2.3 (`f153d2b`): `types::Reason::new(text, what)`, `types::HARNESSES` and `validate_harness`, `version::VersionNote { reason, also_changed }` with `write_version_with`, `sweep_workflow_with(.., reason)`, `version::HUMAN_NOTE_FIELD`, `clock::seconds_ago(secs)`, and CLI test support `Env::sql(sql)`.

### Decisions and corrections

- `write_version_with` reads `entries.human_note` itself, stores it on the version row, and reports `human_note` as changed when it differs from the latest version's, so later phases only update `entries.human_note` and call it.
- No clock override in the shipped binary: tests age rows with `clock::seconds_ago` (core) or `Env::sql` (CLI).
- CLI test support already isolates `ORNOTES_DATA_DIR`, `CLAUDE_CONFIG_DIR`, and `PATH` (a temporary `bin` whose `ornotes` links to the built binary), so the `NOT_INSTALLED_CLI` gate (P8) sees tests as the installed CLI.
- `render::describe_changes` will need wording for the new changed fields `human_note` and `touched` (P4, P10).

### Reusable pattern candidates

None yet.

### Phase completion

- Commit: `f153d2b9c54dd3658278a55789855a51709d8097`
- Human verification: not claimed; Autonomous phase verification by the agent (a real v2 database upgraded with backup; task check 571 passed).

## Phase 3: Finish checks

### Inputs read

Pattern Seed, Phase 2 learning, spec FR-020 to FR-023, `entry.rs`, `fog.rs`, the CLI entry commands and tests.

### Task observations

- T3.1 (`94399a9`): `entry::ensure_finish_checks(conn, row)` (pub(crate)) runs the closed-session rule always and, for a live done-group entry, `ENTRY_HOLDS_FOG`, `ENTRY_BLOCKED`, `ENTRY_HAS_UNFINISHED_CHILDREN`; it replaces the paired calls in `set_status`, `set_workflow`, `restore`.
- T3.2 (`0f14289`): `NewEntry.status` is a `String`; a done-group starting status is refused in `entry::insert` (`STATUS_DONE_NOT_ALLOWED`); `--status` required on `entry add` and `fog promote`.
- T3.3 (`b550c63`): `entry::delete(.., &Reason)`; refusal order `ENTRY_UNFINISHED`, `ENTRY_HAS_CHILDREN`, `ENTRY_HAS_DEPENDENTS`, `ENTRY_HOLDS_FOG`; fog no longer moves to the top level on delete.

### Decisions and corrections

- `..Default::default()` on `NewEntry` fills an empty status, which fails at run time with `STATUS_NOT_FOUND`, not at compile time: search for call sites.
- Open item for P4: `ensure_finished_entries_hold_no_fog` must filter `resolution IS NULL`; refusal advice still names `fog remove` and `entry unlink` without `--reason`.
- Not guarded (outside FR-020): linking a finished entry to an unfinished blocker or child afterwards.

### Phase completion

- Commit: `b550c63dea9e62080f710529b320f547bac517ec`, integrated as `1b9c93a`; task check on the merged tree passed (622).

## Phase 8: Skill strictness and notices

### Inputs read

Pattern Seed, Phase 2 learning, ADR 0006, spec FR-005 to FR-009, `main.rs`, `skill.rs`, `output.rs`, `commands/skills.rs`, the skills tests.

### Task observations

- T8.1 (`6c5a8b5`): `skill::ensure_installed_cli` in `main.rs` after parsing.
- T8.2 (`05ed9c6`): `cli::Kind {Read, Write, Skills}` via an exhaustive `Command::kind()` (no wildcard: every new subcommand must be classified); `skill::check`; `ornotes_core::semver`; `Env::new` installs the skill, `Env::without_skill` doesn't.
- T8.3 (`d58680e`): `ornotes_core::skill_ack`; `skills ack`; `Env::new` also acknowledges the skill.
- T8.4 (`ef35b51`): notices on standard output; macOS-only offline test under `sandbox-exec`.

### Decisions and corrections

- `skills install` refuses to overwrite a newer copy; `skills ack` refuses with `SKILL_ACK_REQUIRED` when it refreshed the copy in the same run; a failed refresh is silent on reads.
- New commands in later phases (`instructions ack`, `fog dismiss`, `entry touch`, `entry human-note`, `workspace set`, `session keep`, `transition set`, `instructions pending`) must be added to `Command::kind()`; `instructions ack` is a write (not exempt from the skill gate).

### Reusable pattern candidates

- An exhaustive match with no wildcard to classify every subcommand, so a new command can't skip a gate.

### Phase completion

- Commit: `ef35b510713c94b1f27987acdd206f31a6ec32b9`, integrated as `a527abb`; task check on the merged P3+P8 tree passed (697).

## Phase 6: Session and workspace identity

### Inputs read

Pattern Seed, Phase 2 learning, spec FR-011 to FR-015, `context.rs`, `output.rs`, `session.rs`, `session_work.rs`, `entry.rs`, `fog.rs`, `link.rs`, `detect.rs`, `workspace.rs`.

### Task observations

- T6.1 (`82915a0`): `Context` tracks the acting session; envelope `session` field; `Session: <name>.` is the last text line, after due instructions.
- T6.2 (`d04dc66`): `validate_harness` in `session::start/resume` and `instruction::add/list`; `instruction::applicable` keeps the lenient slug check so old sessions still get their instructions.
- T6.3 (`fb86a01`): `entry::ensure_in_acting_session` (before the change); `fog::{edit, move_to, remove}` take `&Session`; `entry::move_to_session(.., &Reason)`.
- T6.4 (`c2b43f7`): `session::{EventKind (incl. Kept), SessionEvent, record_event, recent_events, events_after, HarnessChange}`; `session_work::resume` returns `Resumption`; `session_work::close` writes the `closed` event last.
- T6.5 (`f122a1f`): `Locator::RepositoryNamed`; `GIT_LAYOUT_INVALID`; `WORKSPACE_NAME_TAKEN` replaces the `-2` suffix.

### Decisions and corrections

- Integration (`e892305`) conflicted with P3 and P8 in `entry.rs`, `fog.rs`, `output.rs`, and tests; resolved with the ownership check before the delete guards, and test fixtures adapted to P3's rules (`mark_deleted` for an unfinished deleted entry).
- Open for main after P4 merges: wire `NOT_IN_ACTING_SESSION` into P4's new `fog dismiss` and `entry human-note set` (AC-062).
- `entry::ensure_closed_session_stays_done` is unreachable on single-entry paths now (the acting session is open and owns the entry) but stays inside `ensure_finish_checks`.

### Phase completion

- Commit: `f122a1f7c6769cc67ba8fbbb2ff1aadc3b9521dc`, integrated as `e892305`; task check on the merged tree passed (816).

## Phase 7: Instruction acknowledgement

### Inputs read

Phase 6 learning, ADR 0006, spec FR-016 to FR-019, `instruction.rs`, `session.rs`, `session_work.rs`, `context.rs`, `commands/instructions.rs`, `commands/session.rs`.

### Task observations

- T7.1 (`566e6dd`): core `instruction::{make_pending, count_write, pending, ensure_none_pending, ack}`; start instructions become pending in `session::start/resume/reopen`; `Context::session_write` and `instructions::change` call `ensure_none_pending` before the work and `count_write` after; `Context::session_ack` runs `instructions ack` with neither.
- T7.2 (`ce86886`): `session_work::close` order `SESSION_CLOSED`, stored pending, `SESSION_NOT_EMPTY`, `instruction::close_due`; a refused close rolls back but still prints close instructions.
- T7.3 (`0850de3`): bare `ornotes instructions` refused `SESSION_REQUIRED` in the CLI view.
- T7.4 (`7cf797c`): soft-deleted instructions (flattened `Option<Removal>`), `instruction_events`, `instructions list --removed`, `init` records `added` events and skips removed ones in `--from`.

### Decisions and corrections

- Test support: `Env::with_session` acknowledges its start instructions; `Env::ack_pending(session)` and `Env::ack_close(session)`; core `support::ack_all`. `Env::write` never acknowledges, so refusal tests stay honest.
- P10 adds `ENTRIES_OVERDUE` after `ensure_none_pending` in both wrappers; `session_ack` skips it.
- Re-acknowledging an acknowledged close instruction gives `INSTRUCTION_NOT_PENDING`.
- Lane A (P4) merges on top of this and will need `ack_pending` in tests that start sessions or make 10+ writes.

### Reusable pattern candidates

- One core helper per write-protocol step (check, work, count), called from every write wrapper, with a separate wrapper for the exempt command.

### Phase completion

- Commit: `7cf797c0c8b80d88ff5c6cdd56dc5380c83f95b5`, integrated by fast-forward; task check passed (899).

## Phase 4: Reasons and history

### Inputs read

Pattern Seed, Phase 3 and Phase 8 learning, spec FR-021, FR-024 to FR-028, FR-045 to FR-049, `entry.rs`, `workflow.rs`, `link.rs`, `fog.rs`, `baseline.rs`, `reference.rs`, `render.rs`, the CLI commands.

### Task observations

- T4.1 (`7123054`): `entry::ChangeNotes{reason, human_note}` with `set_status_with`, `set_workflow_with`, `restore_with`; `Workflow::transition_used` (own-status transition first, else `any`); `transition set`.
- T4.2 (`ea97eee`): baseline marks; `init --from` copies them.
- T4.3 (`c9ad95e`): `reason` on history and `show --version`; `reasons: [{version, reason}]` on `entry diff` and `changes` (a range can hold several reasons).
- T4.4 (`89efd74`): `link::unlink(.., &Reason)`, `link::replace_parent`.
- T4.5 (`b25e1af`): fog rows never deleted; `fog::get_open` refuses a resolved item with `INVALID_INPUT`; `fog_events`; `fog history`; `fog::list_open` for close, entry list, and counts.
- T4.6 (`b3c922e`): `types::HumanNote`, `entry::set_human_note`, `entry::human_note(.., version)`, `has_human_note` on entry views, `Target::HumanNote` reference.
- T4.7, T4.8 (`904de6f`): `entry::ensure_human_note_written`; `EntryEdit::changes_body()` (P5's `--clear-body` must join it); `workflow::HumanNotes::parse`, `workflow::ChangeOptions{human_notes}` with `*_with` variants (P9 adds the reason there).

### Decisions and corrections

- Integration (`e390867`) conflicted in 13 files with P6/P7. Main added the ownership check to `fog dismiss`, `entry::set_human_note`, and `link::replace_parent` (AC-062), passed the entry move's reason to `fog::move_with_entry`, merged `changes`' session and fog event sections, and regenerated pinned shapes after review.
- Test helpers from P4: core `set_status_because`, `set_status_noted`, `add_entry_noted`, `human_note`, `human_notes`; tests that drop, reopen, or enter needs-human must use them.
- Session `fog_count` still counts resolved fog in one path (P7 noted it); P5 or P12 should check it.

### Reusable pattern candidates

- Options struct plus `*_with` variants for workflow-level changes, so later rules add fields instead of changing signatures.

### Phase completion

- Commit: `904de6fd828604fde2b059a8cb366f777ca9e127`, integrated as `e390867`; task check on the merged tree passed (1152).

## Phase 5: No silent success and input validation

### Inputs read

Phase 4 learning (and earlier), spec FR-029 to FR-034, `entry.rs`, `fog.rs`, `instruction.rs`, `session.rs`, `workflow.rs`, the CLI list and filter commands.

### Task observations

- T5.1 (`232acea`): `NO_CHANGE` from inside each core command (entry edit/status/workflow/move, fog edit/move, instructions edit); `entry status` to the current status is now `NO_CHANGE`, not `TRANSITION_NOT_ALLOWED`.
- T5.2 (`206ef25`): blank `--body`, `--body-file`, and `--append` refused; `entry edit --clear-body` joins `EntryEdit::changes_body()`.
- T5.3 (`72e7c7a`): `entry::validate_filter`; `session::filter_row` resolves session filters to ids; a deleted session's name is `SESSION_NOT_FOUND` with `details.deleted`.
- T5.4 (`e76bd45`): `validate_title` (no surrounding whitespace, no control characters, at most 300 characters); `parse_since` refuses zero durations and future times.
- T5.5 (`d74d1b2`): exact `workflow::get`, `Workflow::status`, `session::find`; `*_ignoring_case` finders only for `did_you_mean` and uniqueness.

### Decisions and corrections

- Blank `--append` refused (beyond FR-030, under the principle).
- `fog_count` already counts only open fog; P4's note was stale.
- P9 can reuse the "refuse from inside the command before any version" pattern for workflow no-ops.

### Reusable pattern candidates

- Pair an exact finder with a case-insensitive one used only for hints and uniqueness, never to resolve a name.

### Phase completion

- Commit: `d74d1b288c91646ca897a88b7a64998c4ee49344`, integrated by fast-forward; task check passed (1298).

## Phase 9: Workflow integrity

### Inputs read

Phase 5 learning (and earlier), spec FR-029, FR-035 to FR-037, `workflow.rs`, `entry.rs`, `commands/workflow.rs`.

### Task observations

- T9.1 (`fc371ff`): `entry::ensure_finish_checks_all(conn, rows)` aggregates; `REGROUP_CHANGES_DONE` after the change and after `ensure_closed_sessions_stay_done`; `affected: [{id, title}]` on workflow-level changes; `EntryChange{workflow, affected}`.
- T9.2 (`e008df9`): `Workflow::stranded()`; `ensure_path_to_done(conn, before)` refuses only statuses the change strands; core helper `support::build_workflow`.
- T9.3 (`bc9b7fd`): `ChangeOptions.reason`; `--reason` required on merge, remove/delete with `--move-to`, and move-entries; `NO_CHANGE` for same-name renames, empty `status set`, and move-entries with no live entry.

### Decisions and corrections

- `status set` takes no `--reason` (a regroup can't move or finish entries); it uses `HumanNotesArgs`.
- The `moved` count of move-entries counts live entries only.
- P10 extends `StatusChange::is_empty` and `changes_nothing` with the check-within fields.

### Reusable pattern candidates

- For a guard over a derived graph property, compare before and after so older violations don't block repairs.

### Phase completion

- Commit: `bc9b7fd9a89fe14d45d64146c67b73d41c45bae6`, integrated by fast-forward; task check passed (1391).

## Phase 10: Staleness rules

### Inputs read

Phases 6, 7 and 9 learning (and earlier), ADR 0005, ADR 0006, spec FR-038 to FR-041, `workflow.rs`, `session.rs`, `workspace.rs`, `context.rs`.

### Task observations

- T10.1 (`986c555`): `types::StalenessRule` (seconds, shown as the shortest exact duration); `check_within` on statuses; refusals for rules on done statuses run before the change; `init --from` copies rules.
- T10.2 (`ced82f2`): `ornotes_core::staleness`; `entry list --overdue`; `entry touch --note`; `ensure_none_overdue` after `ensure_none_pending` in both wrappers; `Context::session_write_resolving(entry)` skips the check when the target is overdue.
- T10.3 (`0528425`): `workspace set --idle-after/--clear-idle-after` (a session write); `session keep --reason` (kept event, no write count); `STALE_SESSIONS` in `session::start`/`resume` before any write; `session list` JSON `stale`.

### Decisions and corrections

- Touching an unfinished entry whose status has no rule is allowed (records the note); `session reopen` doesn't meet `STALE_SESSIONS` (spec names start and resume).
- Setting an idle-after rule on an old database makes old open sessions stale at once; the skill (P11) must warn.
- Main merged `origin/main` (PR #30, `install-cli.sh` quick) as `08dc89e`; task check passed (1528).

### Reusable pattern candidates

- A write that can resolve its own blocker passes its target to the wrapper, which skips the guard when the target is one of the blockers.

### Phase completion

- Commit: `0528425013b5847f0f486161c029cdd007d9d58d`, integrated by fast-forward; task check passed (1517); after merging main, 1528.

## Phase 11: Skill text, contract pins, and 0.2.0

### Inputs read

Phases 1 to 10 learning, `writing-for-agents`, spec FR-003, FR-042, FR-043, FR-050, `cli.rs`, the contract tests, `docs/development/cli.md`.

### Task observations

- T11.1 (`d705702`): `skills/ornotes/SKILL.md` rewritten (about 28.5 KB); `crates/ornotes/tests/skill_text.rs` reads top-level commands from `--help` and new codes from `ErrorCode::ALL`.
- T11.2 (`db6b8f3`): `PINNED` already matched; scenario adds `session resume --harness` and `link --human-note`; reference form pinned; `docs/development/cli.md` describes the isolated build, skills install/ack, the gate, notices on stdout.
- T11.3 (`cd645c3`): version 0.2.0; no test hard-codes it.

### Decisions and corrections

- Open for P12: the text renderer prints an empty `sessions:` line for `STALE_SESSIONS` details (items without id/title); JSON is correct.

### Reusable pattern candidates

- Read pinned lists (commands, codes) from the binary in tests, so a new command fails the skill test by itself.

### Phase completion

- Commit: `cd645c397236cdf576625ca4557a422c8c4ed05d`, integrated by fast-forward; task check passed (1534).

## Phase 12: Hardening and dogfood readiness

### Inputs read

Phases 1 to 11 learning, spec FR-003, FR-010, FR-044, NFR-001, NFR-002, `.cadre/patterns/core-invariant-guards.md`, `output.rs`, `session_work.rs`, `scripts/bench-cli.sh`, `docs/development/cli.md`.

### Task observations

- T12.1 (`9953828`): stdout written with `write_all` + `flush`; a failure prints `error: couldn't write the output: <cause>` and exits 1, also after a commit; stderr writes never panic.
- T12.2 (`2e2e960`): `crates/ornotes/tests/strict_loop.rs` (one transcript via `OnceLock`, one claim per Then) and `crates/ornotes/tests/migration.rs` (version-2 fixture through the CLI).
- T12.3 (`fe6d2ed`): the session-write protocol moved into core `session_work::session_write`; missing refused-path checks added; `STALE_SESSIONS` text details fixed; `task bench` reads 7.7 ms, writes 6.7 ms; the bench honours `CARGO_TARGET_DIR` and fails when a timed write didn't take effect.
- T12.4 (`183bec4`): "Upgrade an existing install to 0.2.0" in `docs/development/cli.md`.

### Decisions and corrections

- The skill gate stays in the CLI, before the transaction: the skill is a CLI artifact and the gate refuses before any work; acknowledgement records live in core `skill_ack`.
- Observed while walking the upgrade: a 0.1.x binary run after upgrading rewrites the global skill back to 0.1.0 (the old CLI has no downgrade guard) and is then refused by the schema-3 database. Old binaries must be removed.
- The strict-loop test and the bench depend on the baseline instruction IDs i1 to i3.
- Refresh handoff (for the next Cadre refresh; proposed replacement text kept in the main thread's scratchpad report): `.cadre/guidelines.md` lines on core refusals, deleting entries moving fog, the non-installed build's notice, notices, the update check "skipped silently", the minor-version rule before 1.0, and `task bench`; `.cadre/product.md` lines on sessions, entries, instructions, fog, the CLI, domain terms, and the measured targets; `.cadre/patterns/core-invariant-guards.md` gains this track's guards, the resolving-target exemption, the before/after comparison, and provenance.

### Reusable pattern candidates

- A long command sequence run once through a `OnceLock` transcript, each Then asserting one named step.
- Core-owned write protocol (`session_work::session_write`) that every session-write wrapper calls.

### Phase completion

- Commit: `183bec476cdfbd89666fd4d192860aaa54f843b2`, integrated as `4589b24`; task check on the merged tree passed (1591).

## Phase 13: Track-level User Manual Verification

### Inputs read

All phase learning, the upgrade steps in `docs/development/cli.md`, the orchestrator's report.

### Task observations

- T13.1: the orchestrator installed `e34bc9f` with `task install` and ran AC-064 on its real database: automatic `backup-v2` file, schema 3, 37 entries intact; every new refusal and acknowledgement met in the loop; PASS.

### Decisions and corrections

- Friction filed as `dogfood` issues #31 (`instructions ack` with several IDs), #32 (a read-only session summary, since resume re-arms start instructions), #33 (every-N instructions become a toll under acknowledgement). None blocks the track.

### Phase completion

- Commit: `e34bc9fa7a0a9ac9b8b3d230f681003a4479b617`
- Human verification: not claimed; the orchestrator agent performed the check and reported it.

## Phase 14: Review remediation 1

### Inputs read

All phase learning, `bugs/review-1.md` (round 1 of the PR #27 review, four Mediums), ADRs 0005 and 0006, `entry.rs`, `link.rs`, `workflow.rs`, `staleness.rs`, `version.rs`, `schema.rs`, `instruction.rs`, `commands/instructions.rs`.

### Task observations

- T14.1 (`0f483e6`): `entry workflow` within the entry's own workflow refused `INVALID_INPUT` (points at `entry status`); `REASON_REQUIRED` for a reason-requiring target status; same workflow and status stays `NO_CHANGE`.
- T14.2 (`79e504b`): `link::apply` refuses a finished entry blocked by an unfinished one and an unfinished child under a finished entry (link, replace, add, fog promote); `entry::ensure_reopened_not_under_finished` on reopen paths incl. bulk workflow moves; only entries the change reopened are checked.
- T14.3 (`1989879`): schema 4 adds `entries.checked_at` (backup-v3; set from `updated_at`); `version::write_entry_version` restarts it on entry-level changes only; overdue measured from it.
- T14.4 (`311e08b`): pending instructions can't be removed or edited (`INSTRUCTIONS_PENDING`, sessions with workspaces); global/harness changes with `--session` run through `session_work::session_write`.

### Decisions and corrections

- Every fix was written test-first; the failing-before counts are in the execution handoffs.
- `Store` has no read-only open: a desktop app opening through `Store::open` migrates v3 to v4 itself, and schema-3 builds are refused with `DATABASE_TOO_NEW`; the app must take overdue from `staleness` or `checked_at`.
- The T3 PR tool had no GitHub credential; replies went through `gh`.
- Round 1's twelve Lows are deferred by the orchestrator to one push after round 2 is clean.

### Reusable pattern candidates

- An opt-in "restart the clock" call, defaulting to not restarting, fails safe for a strictness rule.
- Snapshot "finished before" rows ahead of a bulk change so a reopen guard covers only what the change reopened.

### Phase completion

- Commit: `311e08b3979640db407042b8e02e7b0f09866b72`, integrated by fast-forward; task check passed (1656).

## Phase 15: Review remediation 2

### Inputs read

Phase 14 learning, `revisions/revision-2.md` (spec revision 2, plan revision 3), ADR 0006, `instruction.rs`, `session_work.rs`, `schema.rs`.

### Task observations

- T15.1 (`4485deb`): a refused `session close` over unacknowledged close instructions stores them as pending (moment `close`) and returns the refusal as a value (`session_work::CloseAttempt::Refused`), committed before `into_result`; other close refusals roll back fully. `MIGRATION_4` rebuilds `pending_instructions` to allow `close`. Test-first counts are in the execution handoff.

### Decisions and corrections

- Owner's rule-4 decision: store on a refused close, not "refuse edits while any open session hasn't acknowledged", which would freeze close instructions under long-lived sessions.
- The no-row acknowledgement path for close instructions stays, for acknowledging before any close stored them.
- Desktop app: `pending_instructions.moment` can now be `close` (in `session resume`'s `pending_instructions`, `instructions pending`, `instructions ack`); no serialized type changed shape.

### Reusable pattern candidates

- Return a refusal as a value from inside the transaction (a `must_use` enum, `into_result` after commit) when one refusal must persist exactly the rows it needs.

### Phase completion

- Commit: `4485deb575abb5969b2648feeceb25e7bddfeb60`, integrated by fast-forward; task check passed (1693).

## Phase 16: Review remediation 3

### Inputs read

Phase 15 learning, `revisions/revision-3.md` (spec revision 3, plan revision 4), the round 1 and round 3 reviews (6101201941, 6101207078, 6101208011, 6101383530), ADRs 0004 to 0006, `instruction.rs`, `workflow.rs`, `output.rs`, `cli.rs`.

### Task observations

- T16.1 (`d93c2ca`): stored close rows hold only `session close` and edits or removals of the instruction (`ensure_none_pending` skips them; `ensure_none_pending_before_close` covers all rows).
- T16.2 (`a9e9d80`), T16.3 (`bd3f759`), T16.4 (`56e93d9`), T16.5 (`31ea319`), T16.6 (`398a731`), T16.7 (`dfdf5c8`), T16.8 (`c9b5ec4`), T16.9 (`111e4ab`), T16.10 (`da76cb3`), T16.11 (`aa55788`): one commit per round-1 Low, each test-first.
- T16.12 (`d0987b9`): the flaky `output_failure` test used a closed pipe; a read-only file as standard output is deterministic. `io::stdout()` swallows `EBADF`, so `output.rs` writes through its own handle.

### Decisions and corrections

- Rule-4 decision (option (a)): a refused close's stored close rows don't hold the session's other writes, so an agent can do what a close instruction asks before it acknowledges it. The register got a Changed note (`07305d4`).
- `stranded` (an array of status names, `[]` when none) is the one JSON field this phase added: `workflow show` and `ornotes instructions`.
- `--group` misspellings exit 2 as a usage error from clap's value parser, not `INVALID_INPUT`.

### Reusable pattern candidates

- When a refusal stores state, scope what that state holds to what the refusal asked for, or the agent's way out is blocked by its own refusal.

### Phase completion

- Commit: `d0987b9c35541eb2a889f9e605b690ea6b58076b`, integrated by fast-forward; task check passed (1745).

## Phase 17: Review remediation 4, entries, links, and workflows

### Inputs read

Phase 16 learning, `revisions/revision-4.md` (spec revision 4, plan revision 5), reviews 6101547851 and 6101549984, `entry.rs`, `link.rs`, `map.rs`, `workflow.rs`.

### Task observations

- T17.1 (`fe4e119`): `entry unlink` loads with `get` plus `ensure_in_acting_session`, so a deleted entry's link can be removed; `entry link` still refuses a deleted entry.
- T17.2 (`c79b8cf`): `ensure_reopened_not_under_finished` and `ensure_deletable` take the acting session and name a deleted session (`details.deleted_sessions`), advising restore, take over, then reopen or unlink.
- T17.3 (`762e071`): map fog items gain `entry`; dismissed fog off the map goes to its own session's top level.
- T17.4 (`03dade4`): `entry restore --reason` required.
- T17.5 (`fe0c242`): a merge marks each transition redirected into the target when the source status required a reason.
- T17.6 (`c3769bc`): unused or empty `--human-notes` refused.

### Decisions and corrections

- A test that extracts the backticked `ornotes …` commands from a refusal and runs them proves the advice works without copying its wording.
- The advised sequence leaves the restored session restored and closed; nothing asks to delete it again.

### Reusable pattern candidates

- When a guard counts rows that reads hide (deleted sessions), its refusal names the hidden owner and the command that brings it back.

### Phase completion

- Commit: `c3769bc9908378718e2cab18c94f43e833e41f26`, integrated by fast-forward; task check passed (1792 on the phase tree).

## Phase 18: Review remediation 4, sessions, instructions, and output

### Inputs read

Phase 16 learning, `revisions/revision-4.md`, review 6101552819, `session.rs`, `instruction.rs`, `output.rs`, `detect.rs`, ADRs 0002, 0004 and 0006.

### Task observations

- T18.1 (`9278a1a`): `session start` refused while a deleted session holds the name; `session restore --deleted-at` picks among several deleted sessions of one name (`details.deleted`).
- T18.2 (`acfe8fb`): a close instruction is acknowledgeable only while stored pending; close refusals that store nothing say to settle the refusal and close again.
- T18.3 (`a31d084`): a closed standard output can't be detected (the runtime reopens fd 1 on `/dev/null`); documented in `output.rs` and ADR 0004.
- T18.4 (`0cfdaf1`): the text-mode refusal reaches standard error even when the notice write fails.
- T18.5 (`886062e`): a dangling `.git` symlink is refused with `GIT_LAYOUT_INVALID`.

### Decisions and corrections

- The orchestrator accepted the narrower close-acknowledgement rule (only while pending) under rule 2; the register got Changed notes for it and for the restore reason (`ab4f228`).
- A `String` field on the CLI's `Failure` exceeds clippy's `result_large_err`; a `bool` fits.

### Reusable pattern candidates

- A refusal that tells the agent to restore something names an exact handle it can pass back, such as `deleted_at`, so the advice works even when names repeat.

### Phase completion

- Commit: `886062e2023a0bd3a7ada0a06e94de2f6d1aa2a7`, integrated by merge `760804af0f4c2ccda81fa307edf869c9c6c45f9c` with no conflicts; task check passed on the merged tree (1835).

## Phase 20: Review remediation 5

### Inputs read

Phase 17 and 18 learning, `bugs/review-2.md` (review cycle 2, PR #27 review 6101788789), `entry.rs`, `workflow.rs`, `crates/ornotes/tests/deleted_session_guards.rs`.

### Task observations

- T20.1 (`ec6dfe3`): `entry::DeletedSession` carries a deleted session's name, deletion time, and whether another deleted session shares the name. `details.deleted_sessions` items are `{session, deleted_at}`, and the advised restore adds `--deleted-at` when the name is shared. `workflow::ensure_closed_sessions_stay_done` uses the same handle, so the key has one shape.
- T20.2 (`6085b13`): the deleted-session advice ends by hiding the restored session again with `session delete`.

### Decisions and corrections

- Correction: T20.1's checkpoint handoff recorded an all-zero placeholder SHA-256 for `crates/ornotes-core/src/workflow.rs`. Cadre has no event to amend a recorded handoff, so T20.2's handoff records the real hash (`1db9353209a5101c22ce8aebcfcd15b5582d46bee83b2a4f93531ae14a60c11e`, unchanged between the two commits). Compute source hashes before writing a checkpoint, never after.
- Review cycle 2's loop snapshot attributes the cycle 1 findings to the reviewed completed execution, because the runtime refused the superseded execution that did the work as an unverified attempt.

### Reusable pattern candidates

- Advice that restores hidden data to reach something also says how to hide it again, so following it leaves no side effect the agent didn't ask for.

### Phase completion

- Commit: `6085b13261c54f430889feb34f921176b378d5db`, direct in main; task check passed (1844).
