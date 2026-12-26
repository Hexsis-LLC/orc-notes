# Specification: Tracking health

- Track: `tracking-health`
- Type: `feature`
- Revision: 3
- Status: proposed

## Goal and scope

OR Notes exists so an orchestrator doesn't let its commitments slip. On 2026-11-29 the orchestrator used OR Notes 0.2.0 all day and still let things slip:

- entry bodies went hours out of date;
- promises lived only in session log lines, never as entries;
- asked to "list entries and check nothing slipped", it answered "nothing slipped" while things had slipped;
- it hit the same shell-quoting error several times and never raised it.

The owner's principle, decided the same day: **OR Notes must make the agent recognise these things and bring them to the user, not rely on the agent remembering.** This track builds that recognition into the core and the CLI, deterministically and offline, under the existing principle that the CLI refuses or requires and never warns ([decision](../../../docs/product-decisions.md#make-the-cli-as-strict-as-possible-for-agents)).

It delivers the owner's six decisions of 2026-11-29:

- **D1, next step per entry:** every unfinished entry carries one short next step and who takes it (the agent, a subagent, or the human), required on `entry add` and on every status change into an unfinished status, and shown by `session resume`, `entry list`, and the app (FR-007 to FR-013).
- **D2, drift refusal:** once the log names an entry N times (default 3) after its next step last changed, writes to that entry are refused with `ENTRY_DRIFTING` until its next step changes (FR-014 to FR-017).
- **D3, follow-ups from the log:** `ornotes log add <text> --follow-up <title>` (repeatable) writes the line and creates each follow-up as an entry in the same command, related to the line's entries (FR-018 to FR-021).
- **D4, self-run checkpoint:** OR Notes computes what changed since the session's last checkpoint, makes each flagged item pending, and the agent settles each one; a checkpoint comes due after N writes and at least T minutes, whichever is later, and replaces the baseline's agent-run "list unfinished entries" instruction ([#33](https://github.com/exaby73/or-notes/issues/33)) (FR-032 to FR-041).
- **D5, friction tracking:** `ornotes friction add <kind> --key <key>` records each occurrence; a key that reaches a threshold (default 3) becomes pending and is settled by the user's stored friction policy: surfaced to the user (the default), fixed or filed, or turned into an instruction for the agent itself (FR-022 to FR-031).
- **D6, retiring the interim instructions:** the orchestrator's interim instructions that stand in for this track (global i12, i13, and i15, and workspace i16) can be removed once it ships, following a stated procedure (FR-047).

It also proposes optional scope, which the owner approves or cuts before this spec is approved. Each optional requirement is marked **(Optional O-n)**:

- **O1** `instructions ack` takes several IDs ([#31](https://github.com/exaby73/or-notes/issues/31)) (FR-050).
- **O2** a read-only `session show` that doesn't make start instructions pending again ([#32](https://github.com/exaby73/or-notes/issues/32)) (FR-051).
- **O3** a session write that names a pending instruction with `--for` acknowledges it in the same command ([#34](https://github.com/exaby73/or-notes/issues/34)) (FR-052).
- **O4** the combined cadence of D4 for instructions too, `every:<N>/<duration>` ([#33](https://github.com/exaby73/or-notes/issues/33)) (FR-053).
- **O5** roll-ups in `ornotes map`: each parent shows, for its descendants, the entries waiting on the human, the open fog, and progress (FR-054).

[#36](https://github.com/exaby73/or-notes/issues/36) (`SESSION_EXISTS` advice without `--deleted-at`) is a bounded bug fix outside this track's subject; this spec recommends delivering it as a Cadre quick, not here.

This spec builds on decisions it doesn't reopen: everything in `docs/product-decisions.md`, `docs/product/overview.md`, `GLOSSARY.md`, ADRs 0001 to 0006, and `.cadre/product.md`, `.cadre/tech-stack.md`, and `.cadre/guidelines.md`.

**This is a breaking change.** `entry add`, `entry status` and `entry workflow` into an unfinished status, `entry restore` into an unfinished status, and `fog promote` newly require `--next-step` and `--next-by`; writes gain new refusals. Under ADR 0004 a breaking change before 1.0 takes a minor version: the CLI, the core, and the skill go from 0.2.x to **0.3.0** together, and the skill is rewritten in the same change. The owner's approval of this spec is that approval.

In scope:

- The register, overview, glossary, and ADR changes for D1 to D6 and every approved optional item.
- Schema version 5 and its forward-only migration with a backup.
- The core rules and CLI commands of the functional requirements below, the rewritten skill, the baseline change, and the pinned contract.
- The core read functions the desktop app needs to show next steps, checkpoints, and friction, and the named read-contract changes for track `desktop-app` (FR-048, FR-049). This track doesn't edit `apps/desktop` or the `desktop-app` track.
- A manual dogfood check on the orchestrator's real database, including the interim-instruction retirement of D6.

Out of scope:

- Editing anything in the desktop app, which stays read-only for work.
- Recognising promises or friction from text: no language processing. The CLI enforces the structure (follow-ups, per-item settlement, friction thresholds); the skill and the checkpoint make the agent supply the judgement.
- Recording the CLI's own refusals as friction automatically (see Additional Information).
- Any network access.

Every new guard follows `.cadre/patterns/core-invariant-guards.md` and `.cadre/patterns/scope-guards-to-the-change.md`: it lives in the core, runs on every path that can break its rule, runs inside the command's transaction, a refusal changes nothing, and the command that clears a blocker skips that blocker for its own target. Every new refusal follows `.cadre/patterns/actionable-refusals.md`: exact backticked `ornotes …` commands, every item in `error.details`, and a test that runs the advice.

Conventions used below:

- **Session write**, **finishing**, **reopening**, **reason**, and **note** keep their meaning from track `strict-cli`. An **entry-level change** is a change to an entry's title, body, status, workflow, human note, next step, session, deletion, or restore, or `entry touch`, as ADR 0005 defines the staleness clock.
- A **pending item** is a checkpoint item not yet settled. **Settling** records an outcome for one pending item or one pending friction key.
- A refusal by a rule exits 1 with the named code; a missing always-required flag is a usage error (exit 2).

## Functional Requirements

### Docs and contract

- FR-001: `docs/product-decisions.md` records D1 to D6 as entries dated 2026-11-29: "Give every unfinished entry a next step", "Refuse writes to an entry whose next step has drifted", "Turn promises in the log into follow-up entries", "Run checkpoints for the agent and settle each item", "Track friction and bring it to the user", and the D6 retirement as a Changed note on "Give each session harness-aware instructions". Each approved optional item gets an entry or a Changed note on the decision it changes (O1 and O3 on "Have agents acknowledge due instructions", O2 on "Keep the orchestrator's log in OR Notes", O4 on "Give each session harness-aware instructions", O5 on "Borrow wayfinder's map and fog without its workflow").
- FR-002: An agreement search amends every current doc that contradicts the decisions and adds dated notes to records and ADRs. It covers at least: "Let agents define and evolve their own workflows" and "Enforce the staleness rules agents declare" ("no built-in threshold": D2, D4, and D5 bring defaults the agent can change only on the user's word); "Keep the orchestrator's log in OR Notes" (the resume summary and follow-ups); "Let agents define and evolve their own workflows" ("CLI updates never change an existing workspace": the new defaults apply to existing workspaces, and the baseline's every-10 instruction is removed only by the agent); the overview's Entries, Instructions, Maps and fog ("the routine check that lists unfinished entries"), and CLI sections; and `GLOSSARY.md`, which gains **Next step**, **Drift**, **Follow-up**, **Checkpoint**, **Friction**, and **Friction policy** and amends **Session log** (its _Avoid_ list keeps "checkpoint", now pointing at the new term) and **Cadence**.
- FR-003: ADR 0010 records schema version 5 (FR-006), the drift count, the checkpoint item kinds and their resolution, friction counting and policy resolution, and the read contract for the desktop app (FR-048). ADR 0010 is the next number after the `desktop-app` track's ADRs 0007 to 0009; if that track's numbering changes before this one merges, this ADR takes the next free number. ADR 0006 gets an Amended note and its refusal order and exemptions change as FR-042 and FR-043 say. ADR 0004 gets an Amended note listing the new error codes and JSON fields. ADR 0005 gets a note pointing at ADR 0010. `docs/adr/README.md` lists ADR 0010.
- FR-004: The workspace version in `Cargo.toml` becomes `0.3.0`. The pull request lists every breaking change: newly required flags, new refusals and error codes, the new refusal order, and the baseline change. The `.cadre/` lines this track makes stale (`.cadre/guidelines.md`'s session-write protocol and refusal list, `.cadre/product.md`'s scope list) are written up as a handoff for the next Cadre refresh, because only Cadre changes `.cadre/`.
- FR-005: Every new error code sits in `ErrorCode::ALL` between `NOT_INSTALLED_CLI` and `STALE_SESSIONS`, so `crates/ornotes/tests/skill_text.rs` fails when the skill leaves one out: `NEXT_STEP_REQUIRED`, `ENTRY_DRIFTING`, `CHECKPOINT_PENDING`, `CHECKPOINT_ITEM_NOT_PENDING`, `FRICTION_PENDING`, `FRICTION_NOT_PENDING`, `FRICTION_OUTCOME_NOT_ALLOWED`, and `FRICTION_KIND_UNKNOWN`.

### Schema

- FR-006: Schema version 5 is one forward-only migration after version 4. The core backs up an existing database (`ornotes.db.backup-v4-<time>`) inside the migration's write lock before it runs, a failed backup leaves no file, and every existing row is kept. It adds:
  - `entries`: `next_step` (null or text), `next_by` (null, `agent`, `subagent`, or `human`), `next_step_changed_at` (null or time), and `next_step_log_mark` (the highest log line row when the next step last changed; drift counts lines after it). The next step and its owner are part of the version snapshot, since agents see them.
  - `log_line_follow_ups` (log line, entry): the follow-ups a log line created.
  - `workspaces`: `drift_after`, `friction_after`, `checkpoint_every`, and `checkpoint_min_interval_secs`, each null for the default (3, 3, 10, and 1,200), and `workspace_setting_events` (setting, old and new value, the user's words, acting session, time).
  - `checkpoints` (session, number, opened at, why it opened: `cadence` or `run`, the session's write count and highest log line row when it opened, settled at) and `checkpoint_items` (checkpoint, number, kind, the entry, fog item, or log line it is about, outcome, note, the version, fog event, follow-up entries, or friction occurrences that settled it, settled at).
  - `friction_keys` (workspace, key, kind, created at, the session holding it pending, if any), `friction_occurrences` (key, session, note, recorded at), `friction_settlements` (key, session, outcome, note, link, instruction, reason, the occurrence row it covers up to, settled at), `friction_policies` (scope `global` or `workspace`, workspace, kind or null for every kind, mode `surface`, `fix`, or `instruct`, the user's words, acting session, set at), and `friction_policy_events`.
  - indexes that keep drift counts and checkpoint computation within NFR-001, including one on `log_line_entries(entry_id)`.
  - Migration invents nothing: no next step, checkpoint, checkpoint item, friction, or policy is written for existing data. Existing unfinished entries keep a null next step, which FR-012 and the checkpoint handle.

### Next step (D1)

- FR-007: A next step is one line of non-blank text, at most 200 characters, with no line break or control character, and an owner from the closed set `agent`, `subagent`, `human`. Anything else is refused with `INVALID_INPUT`, naming the rule. Flags give it together: `--next-step <text>` and `--next-by <owner>`; one without the other is a usage error.
- FR-008: `entry add` and `fog promote` require `--next-step` and `--next-by` (usage error without them). `entry status`, `entry workflow`, and `entry restore` into an unfinished status are refused with `NEXT_STEP_REQUIRED` without them, and the refusal gives the same command with both flags. Into a done-group status they take neither: a finished entry's next step is cleared to null in the same version, and passing `--next-step` there is refused with `INVALID_INPUT`.
- FR-009: `ornotes entry next <entry> --next-step <text> --next-by <owner> --session <name>` changes an unfinished entry's next step, and `entry edit` accepts the same pair. Each writes a version whose changed fields include `next_step` and, when it changed, `next_by`; a pair equal to the current one is refused with `NO_CHANGE`; a finished entry is refused with `INVALID_INPUT` (reopen it with `entry status`). Every change of the next step sets `next_step_changed_at` and `next_step_log_mark`, and is an entry-level change that restarts the staleness clock.
- FR-010: Workflow-level changes that move entries (`workflow status merge`, `workflow status remove --move-to`, `workflow delete --move-to`, `workflow move-entries`) and regroups keep each moved entry's next step and drift count as they are, and need no next step, because reshaping a workflow doesn't change the work. When one finishes an entry, its next step is cleared as in FR-008; when one reopens a finished entry, the entry gets no next step and FR-012 applies.
- FR-011: `entry list` prints each unfinished entry's next step and owner under it (`next (agent): <text>`), `session resume` prints them for its unfinished and waiting entries, and `entry show` prints them with `next_step_changed_at` as an age. JSON entry summaries carry `next_step`, `next_by`, `next_step_changed_at`, and `drifting` (FR-014) wherever they carry `has_human_note`.
- FR-012: Every write whose subject is a live unfinished entry with no next step, from data before version 5 or a workflow-level reopen, is refused with `NEXT_STEP_REQUIRED`, naming the entry and giving `ornotes entry next <entry> --next-step <text> --next-by <owner> --session <name>`, except a command that sets its next step or finishes it.
- FR-013: Moving an entry to another session (`entry move`) keeps its next step and drift count.

### Drift refusal (D2)

- FR-014: An entry's drift count is the number of log lines naming it (`log add --entry`) written after its `next_step_log_mark`. A live unfinished entry is **drifting** when its drift count is at least its workspace's `drift_after` (default 3). Lines naming the entry as a follow-up's source count like any line naming it; a follow-up entry created by a line doesn't count that line against itself.
- FR-015: Every write whose subject is a drifting entry is refused with `ENTRY_DRIFTING` unless the same command changes its next step or finishes it. Writes with a subject include `entry edit`, `entry status`, `entry workflow`, `entry touch`, `entry link`, `entry unlink`, `entry move`, `entry human-note set`, `fog add --entry`, and `log add --entry` naming it. The refusal names the entry, its next step, its drift count, the log lines that counted (in `details.lines`), and gives `ornotes entry next <entry> --next-step <text> --next-by <owner> --session <name>`. A command that names several drifting entries lists each.
- FR-016: `ornotes workspace set --drift-after <n> --user-said <text> --session <name>` changes the threshold (n at least 1), and `--clear-drift-after` returns it to the default; both record a workspace setting event with the user's words. `workspace show` prints the effective threshold and whether it is the default.
- FR-017: Drift is computed from stored rows on every check, with no clock and no network, so the same database always gives the same answer.

### Follow-ups from the log (D3)

- FR-018: `ornotes log add <text> [--entry <entry>]... --follow-up <title> --follow-up-next <text> --follow-up-by <owner> [--follow-up <title> --follow-up-next <text> --follow-up-by <owner>]... --follow-up-workflow <workflow> --follow-up-status <status> --session <name>` writes the line and creates one entry per `--follow-up`, all in one transaction. The n-th `--follow-up` takes the n-th `--follow-up-next` and `--follow-up-by`; counts that differ are a usage error that names each count. `--follow-up-workflow` and `--follow-up-status` are required once any `--follow-up` is given and apply to every follow-up; the status must be unfinished.
- FR-019: Each follow-up is created in the acting session as `entry add` would create it, with the line's text as its body, and is linked "related to" each entry the line names. The line records its follow-ups in `log_line_follow_ups`. Any refusal (an invalid title, a done status, a drifting named entry) refuses the whole command, and nothing is written.
- FR-020: `ornotes log` and `session resume` print a line's follow-ups after its text (`→ follow-ups: e14, e15`); JSON log lines carry `follow_ups`, an array of entry IDs, empty when there are none.
- FR-021: The skill says that any log line which defers, promises, or hands off something must create a follow-up with `--follow-up`, and the checkpoint raises every new line without one as a pending item (FR-034), so a promise left in a line is always brought back to the agent.

### Friction tracking (D5)

- FR-022: `ornotes friction add <kind> --key <key> [--note <text>] --session <name>` records one occurrence of friction, a session write. Kinds are a closed set that grows on purpose: `error`, `slow-command`, `ignored-warning`, `shell`, `process-gap`, and `tool-gap`; any other is refused with `FRICTION_KIND_UNKNOWN`, listing the set. A key is 1 to 120 characters of lowercase letters, digits, and `-`, `.`, `:`, or `/`, starting with a letter or digit (`INVALID_INPUT` otherwise), and is unique per workspace. A key keeps the kind it was first recorded with; recording it with another kind is refused with `INVALID_INPUT`, naming the stored kind.
- FR-023: A key's count is the number of its occurrences in the workspace, from any session, since its last settlement. When an occurrence brings the count to the workspace's `friction_after` (default 3), the key becomes pending in the acting session: the command succeeds and prints `Friction due:` with the key, the count, each occurrence's note, the effective policy, and the exact settle command that policy allows. Further occurrences while it is pending add to the count and raise no second pending.
- FR-024: While a friction key is pending in a session, that session's writes are refused with `FRICTION_PENDING`, listing each pending key with its effective policy and the settle command it allows (FR-042 places it in the refusal order, FR-043 lists the exemptions).
- FR-025: `ornotes friction settle <key> --outcome <outcome> --session <name>` settles a pending key, with the outcome's own flags:
  - `surfaced --note <text>`: the agent brought it to the user; the note records the proposal made (fix it in a tool, or add an instruction).
  - `filed --link <url or reference>`: the agent fixed it or filed it, and the link names the issue, pull request, or commit.
  - `instruction --add-instruction <text> --layer global|harness|workspace [--harness <harness>] --cadence <cadence>`: the same command adds the instruction for the agent itself, as `instructions add` would, and records its ID.
  - `dismissed --reason <text>`.
  It records a settlement, ends the pending state, and restarts the key's count. It isn't counted as a write. A key that isn't pending is refused with `FRICTION_NOT_PENDING`, giving its count and threshold.
- FR-026: The effective policy for a key's kind is the first that exists of: the workspace's policy for that kind, the workspace's policy for every kind, the global policy for that kind, the global policy for every kind, and the default `surface`. The policy decides the allowed outcome besides `dismissed`: `surface` allows `surfaced`, `fix` allows `filed`, and `instruct` allows `instruction`. Any other outcome is refused with `FRICTION_OUTCOME_NOT_ALLOWED`, naming the effective policy, where it was set, and the allowed command.
- FR-027: `ornotes friction policy set <kind|all> <surface|fix|instruct> --scope global|workspace --user-said <text> [--session <name>]` and `ornotes friction policy clear <kind|all> --scope global|workspace --user-said <text> [--session <name>]` change a policy. `--user-said` is always required and holds the user's words that asked for it; each change records a policy event with the old and new mode, the words, and the acting session. A workspace-scope change is a session write; a global one is a session write when `--session` is given, as instruction changes are. Setting the mode a scope already has is refused with `NO_CHANGE`.
- FR-028: `ornotes friction policy` prints the effective mode of every kind, with where each comes from; `ornotes friction policy history` lists policy events. `ornotes workspace set --friction-after <n> --user-said <text>` and `--clear-friction-after` change the threshold as FR-016 does for drift.
- FR-029: `ornotes friction list [--pending] [--kind <kind>]` lists the workspace's keys with kind, count since the last settlement, total occurrences, threshold, state (`below threshold` or `pending in <session>`), and the last settlement's outcome. `ornotes friction show <key>` lists its occurrences and settlements. Filters name something that exists or are refused, as every filter is.
- FR-030: `ornotes changes --since <point>` lists friction occurrences, settlements, and policy events under `Friction`, and checkpoint openings and settled items under `Checkpoints`.
- FR-031: The skill tells agents when to record friction: a command or tool that failed and was retried, a command that took far longer than expected, a warning left unaddressed, a shell-quoting or escaping error, a step of the process the agent had to work around, and a missing tool or flag; and to pick a stable key that names the cause, not the instance (for example `shell:quote-in-log-text`), so repeats count together.

### Checkpoint (D4)

- FR-032: A checkpoint is due in a session at the first session write at which both hold: the session has made at least `checkpoint_every` session writes (default 10) since its last checkpoint opened, and at least `checkpoint_min_interval_secs` (default 20 minutes) have passed since its last checkpoint was fully settled. A session with no checkpoint since version 5 is due at its first session write. The write that makes it due succeeds, then the checkpoint opens in the same transaction: it computes its items (FR-034), stores each as pending, and prints them under `Checkpoint c<N> due:` with how to settle each.
- FR-033: `ornotes checkpoint run --session <name>` opens a checkpoint on demand, whatever the cadence, and restarts the cadence. It is the command the skill names for "check nothing slipped". It is refused with `CHECKPOINT_PENDING` while a checkpoint of the session has pending items.
- FR-034: A checkpoint raises these items, at most one per entry, using the first kind in this order that applies to it:
  1. `overdue`: a live unfinished entry of the session past its staleness rule;
  2. `drifting`: an entry of the session that is drifting (FR-014);
  3. `next_step_missing`: a live unfinished entry of the session with no next step;
  4. `entry_not_updated`: a live unfinished entry named by a log line of this session written since the last checkpoint, with no entry-level change after the latest such line;
  5. `next_step_stale`: a live unfinished entry of the session that has a version or a log line naming it after its next step last changed.
  It also raises `open_fog` for each open fog item of the session; `log_line` for each log line the session wrote since the last checkpoint that created no follow-up; and exactly one `friction` item, the question "any friction since the last check?". A first checkpoint after the upgrade raises `log_line` and `entry_not_updated` only for lines written after the migration.
- FR-035: Each item kind is settled one way:
  - `overdue`, `drifting`, and `next_step_missing` only by the write that clears the condition (resolving the overdue entry, changing the next step), which settles the item in the same transaction with outcome `resolved` and the version that did it.
  - `entry_not_updated` by an entry-level change to the entry (`resolved`), or `--outcome no-update-needed --note <text>`.
  - `next_step_stale` by changing the next step (`resolved`), or `--outcome still-current`.
  - `open_fog` by promoting or dismissing the fog item (`resolved`), or `--outcome still-open --note <text>`.
  - `log_line` by `--outcome no-promise`, or `--outcome follow-up` with the follow-up flags of FR-018, which creates the follow-ups as `log add` would and records them on the line and the item.
  - `friction` by `--outcome none`, or `--outcome recorded` once the session has recorded at least one friction occurrence since the checkpoint opened, which the item records.
- FR-036: `ornotes checkpoint settle <item>... --outcome <outcome> [--note <text>] --session <name>` settles one or more items of the session's open checkpoint, each named explicitly by ID (`c<N>.<M>`), with one outcome valid for every item named. No form settles a whole checkpoint or every item at once. An item that isn't pending, or an outcome its kind doesn't take, is refused with `CHECKPOINT_ITEM_NOT_PENDING` or `INVALID_INPUT`, naming each such item and the outcomes its kind takes, and the whole call records nothing. Settling isn't counted as a write.
- FR-037: While a checkpoint of the session has pending items, its session writes are refused with `CHECKPOINT_PENDING`, listing each pending item with the command that settles it, except a write whose subject is the entry or fog item of a pending item, `friction add`, and the exemptions of FR-043. A checkpoint is fully settled when its last item is.
- FR-038: `ornotes checkpoint show [<checkpoint>] --session <name>` prints the open checkpoint, or a named one, with each item's kind, subject, state, outcome, and note; `ornotes checkpoint list --session <name>` lists the session's checkpoints with when each opened, why, and when it was settled. `session resume` prints the open checkpoint's pending items and pending friction keys.
- FR-039: `ornotes workspace set --checkpoint-every <n> --checkpoint-min-interval <duration> --user-said <text> --session <name>` and their `--clear-…` forms change the cadence as FR-016 does for drift (n at least 1, duration above zero).
- FR-040: `session close` is refused with `CHECKPOINT_PENDING` or `FRICTION_PENDING` while either is pending, before its other checks.
- FR-041: The baseline no longer adds the workspace instruction "list unfinished entries and open fog (every 10 writes)"; it keeps "record every commitment first" and "empty the session before closing it". `ornotes init --from` copies whatever the source workspace has.

### Write protocol

- FR-042: The order of refusals in ADR 0006 becomes: 1. `NOT_INSTALLED_CLI`; 2. the skill gate; 3. `INSTRUCTIONS_PENDING`; 4. `FRICTION_PENDING`; 5. `CHECKPOINT_PENDING`; 6. `ENTRIES_OVERDUE`; 7. the command's own rules, including `NEXT_STEP_REQUIRED` and `ENTRY_DRIFTING`. Checks 3 to 6 run inside the command's transaction in `session_work::session_write`, so a refused command changes nothing.
- FR-043: No refusal blocks the only command that clears it. The exemptions, listed in ADR 0006:
  - `friction settle` skips checks 4 to 6, and `friction add` skips check 5;
  - `checkpoint settle` skips checks 5 and 6;
  - a write whose subject is a pending checkpoint item's entry or fog item skips check 5;
  - `entry next`, and any write that gives its subject a new next step, skips `ENTRY_DRIFTING` and `NEXT_STEP_REQUIRED` for that entry and skips check 6 for it, as `entry touch` does;
  - `entry next` itself also skips check 5 for its entry, so an entry that started drifting or lost its next step while a checkpoint is open can always be given one; every other write that carries a next step (`entry edit`, `entry status`, `entry workflow`, `entry restore`, a follow-up) stays held unless its subject is a pending item's entry;
  - finishing a drifting entry, or one with no next step, skips `ENTRY_DRIFTING` and `NEXT_STEP_REQUIRED`;
  - `instructions ack` keeps skipping checks 3 to 6.

### Skill, baseline, and retirement

- FR-044: The skill is rewritten for 0.3.0: next steps and when to change them, drift and how to clear it, follow-ups and the rule that every deferring or promising line uses one, the checkpoint (what it raises, how each kind settles, that "check nothing slipped" means `ornotes checkpoint run` and settling every item, never a bare answer), friction (when to record it, how to pick a key, how each policy settles it, and that only the user's words change a policy or threshold, recorded with `--user-said`), the refusal order, and every new error code with what to do.
- FR-045: The skill's section for workspaces from before 0.3.0 says: give each unfinished entry a next step (the first checkpoint lists them), and remove the baseline's every-10 "list unfinished entries and open fog" instruction with `ornotes instructions remove <id> --reason "Replaced by the checkpoint in 0.3.0" --session <name>`, since CLI updates never change an existing workspace.
- FR-046: `docs/development/cli.md` gains the upgrade steps for an existing install: back up `ornotes.db`, `task install`, `ornotes skills ack`, resume and acknowledge, settle the first checkpoint, and the FR-045 removal.
- FR-047: The D6 retirement is a documented procedure, carried out by the orchestrator in the dogfood check on its real database, not by code: for each interim instruction (global i12, i13, i15; workspace i16), name the mechanism of this track that replaces it, show from the real database that the mechanism has fired at least once (a drift refusal, a follow-up, a settled checkpoint, or a friction settlement), get the user's agreement, then run `ornotes instructions remove <id> --reason "Replaced by <mechanism> in OR Notes 0.3.0" --session <name>`. An instruction with no replacing mechanism stays, and the dogfood record says why.

### Read contract for the desktop app

- FR-048: The core offers, with tests, the reads the desktop app needs to show next steps, checkpoints, and friction read-only, and ADR 0010 names each change to the app's command contract (`docs/design/desktop-app.md` in track `desktop-app`):
  - schema version 5 is the core's version, so `database_status` must read it as `ready`;
  - `EntrySummary` and every map node gain `next_step`, `next_by`, `next_step_changed_at`, and `drifting`; history's `changed` can name `next_step` and `next_by`; a session log line gains `follow_ups`;
  - new reads: `friction::overview(workspace)` (keys with kind, counts, threshold, state, settlements, and the effective policy per kind with its source) and `checkpoint::for_session(session)` (the open checkpoint's items and past checkpoints).
  This track doesn't edit `apps/desktop`; the `desktop-app` track, or a successor, adopts the contract.
- FR-049: The CLI's `--json` output carries the same field names and shapes as those core reads, so the app and the CLI describe next steps, checkpoints, and friction the same way.

### Optional scope

- FR-050 (Optional O1): `ornotes instructions ack <id>... [--note <text>] --session <name>` acknowledges several named pending instructions in one call, recording one acknowledgement per ID with the shared note. If any named ID isn't pending, the whole call is refused with `INSTRUCTION_NOT_PENDING`, listing each such ID, and records nothing. No `--all` form exists.
- FR-051 (Optional O2): `ornotes session show <name>` is a read that prints what `session resume` prints (unfinished entries with next steps, waiting on the human, fog, recent log lines with follow-ups, recent versions, recent events, pending instructions, the open checkpoint, and pending friction) without recording a resume event, changing the harness, or making any instruction pending. The skill says `resume` starts each agent conversation and follows compaction, and `show` is for re-reading.
- FR-052 (Optional O3): every session write accepts `--for <instruction>` (repeatable), naming pending instructions the command carries out. The write passes `INSTRUCTIONS_PENDING` only when every pending start or write instruction of the session is named; it then acknowledges each named one in the same transaction, recording the command and its result (the log line, version, or entry it wrote) as the acknowledgement's evidence. Naming an instruction that isn't pending is refused with `INSTRUCTION_NOT_PENDING`. A refused command acknowledges nothing.
- FR-053 (Optional O4): an instruction cadence `every:<N>/<duration>` (for example `every:10/30m`) is due at the first session write at which both hold: at least N writes since it last came due in the session, and at least the duration since it was last acknowledged there, whether by `instructions ack` or by a write carrying it out with `--for`. Before it first comes due in a session, both count from the later of the session's latest start and the time the instruction was added or its cadence last edited, with the session's write count at that moment. `instructions add` and `instructions edit` accept it, the cadence is shown as written, and `every:<N>` keeps its current meaning.
- FR-054 (Optional O5): `ornotes map` (workspace, session, and entry forms) gives each entry with children a roll-up over its live descendants: the number waiting on the human, the open fog on it and its descendants, and progress as finished over total. Text prints it after the parent's title (`2 waiting on you · 1 fog · 3/7 done`); JSON nodes carry `rollup: {waiting_on_human, open_fog, done, total}`, and an entry without children carries `rollup: null`. Deleted entries and dismissed fog don't count.

## Non-Functional Requirements

- NFR-001: With a release build and a workspace of 1,000 entries and 5,000 log lines, reads still average under 50 ms and writes under 100 ms, including a write that opens a checkpoint and `log add` with two follow-ups. `task bench` measures these and fails above the targets.
- NFR-002: Every rule is offline and deterministic: no check reads the network or depends on anything but the database and the clock, and the offline test covers the new commands.
- NFR-003: A refused command changes nothing: no version, log line, follow-up, checkpoint item settlement, friction occurrence, settlement, policy change, write count, or acknowledgement. Each new refusal has a test that checks this.
- NFR-004: Migration to version 5 backs up first, keeps every row, and is tested against a version-4 fixture holding sessions, entries, versions, fog, instructions, pending instructions, and log lines.
- NFR-005: Every new refusal's advice works as written: a test extracts its backticked commands, runs them in order, and checks the original command then succeeds (the actionable-refusals pattern).
- NFR-006: The CLI's contract only changes as FR-004 lists. Every new command, flag, error code, and JSON field is pinned in the contract tests.
- NFR-007: Every test is Given/When/Then with the `gwt-tester` skill and asserts only what its name says (`docs/development/writing-tests.md`). `task check` passes at every phase barrier.

## Acceptance Criteria

### Docs and schema

- AC-001: The register holds the five D1 to D5 entries and the D6 Changed note, each dated 2026-11-29, and one entry or Changed note per approved optional item; the agreement search's record names every doc that mentions each topic and whether it agrees, was amended, or got a note; every relative link and anchor in a changed doc resolves.
- AC-002: ADR 0010 exists and is listed in `docs/adr/README.md`; ADRs 0004, 0005, and 0006 carry Amended notes dated 2026-11-29; ADR 0006's refusal order and exemptions read as FR-042 and FR-043.
- AC-003: `GLOSSARY.md` defines Next step, Drift, Follow-up, Checkpoint, Friction, and Friction policy, each with an _Avoid_ line.
- AC-004: A new database reaches schema version 5; a version-4 fixture database is backed up to `ornotes.db.backup-v4-<time>`, reaches version 5, keeps every row, and holds no next step, checkpoint, or friction row.
- AC-005: `ornotes --version` prints 0.3.0, and the installed skill's marker names 0.3.0.

### Next step

- AC-006: `entry add` without `--next-step` and `--next-by` exits 2; with both it succeeds, and `entry show --json` returns them with `next_step_changed_at`.
- AC-007: `entry status <e> doing` without the pair is refused with `NEXT_STEP_REQUIRED` and writes no version; the advised command with the pair succeeds.
- AC-008: `entry status <e> done` clears the next step in the same version, and `entry status <e> done --next-step x --next-by agent` is refused with `INVALID_INPUT`.
- AC-009: `entry next` writes a version whose changed fields include `next_step`; the same pair again is refused with `NO_CHANGE`; on a finished entry it is refused with `INVALID_INPUT`.
- AC-010: A next step over 200 characters, blank, or holding a line break, and an owner outside `agent`, `subagent`, `human`, are each refused with `INVALID_INPUT`.
- AC-011: `workflow move-entries` moving an entry with a next step keeps that next step and drift count and needs no next step.
- AC-012: On a migrated database, `entry edit --title` on an unfinished entry with no next step is refused with `NEXT_STEP_REQUIRED`, and following the advice makes the edit succeed.
- AC-013: `entry list` prints `next (<owner>): <text>` under each unfinished entry, `session resume` prints the next steps of its unfinished and waiting entries, and their JSON carries the four fields of FR-011.

### Drift

- AC-014: With the default threshold, after an entry's next step changes, two `log add --entry <e>` lines succeed, the third succeeds, and then `entry edit <e> --append x` is refused with `ENTRY_DRIFTING`, listing the three lines in `details.lines`.
- AC-015: While an entry drifts, `log add --entry <e>`, `entry touch <e>`, and `fog add --entry <e>` are each refused with `ENTRY_DRIFTING` and change nothing.
- AC-016: Following the `ENTRY_DRIFTING` advice (`entry next`) clears the drift, and the refused command then succeeds; finishing a drifting entry succeeds without changing its next step first.
- AC-017: `workspace set --drift-after 5 --user-said "…"` makes the entry stop drifting until five lines name it, records a setting event with the words, and without `--user-said` exits 2.
- AC-018: A drifting entry that is also overdue is cleared by one `entry next`, which isn't refused with `ENTRIES_OVERDUE`.

### Follow-ups

- AC-019: `log add "Will check CI later" --entry e1 --follow-up "Check CI" --follow-up-next "Read the CI run" --follow-up-by agent --follow-up-workflow check --follow-up-status todo` writes one line and one entry related to e1, and `log --json` shows the line's `follow_ups` naming it.
- AC-020: Two `--follow-up` flags with one `--follow-up-next` exit 2, naming the counts; a `--follow-up-status` in the done group is refused with `STATUS_DONE_NOT_ALLOWED`; in both cases no line and no entry is written.
- AC-021: A follow-up named by a later log line doesn't count the line that created it toward its own drift.

### Friction

- AC-022: `friction add shell --key shell:quote-in-log-text` twice succeeds with no pending key; the third prints `Friction due:` with the `surface` policy and `ornotes friction settle shell:quote-in-log-text --outcome surfaced --note <text> --session <name>`.
- AC-023: While the key is pending, `entry add` in that session is refused with `FRICTION_PENDING`, and another session's writes aren't.
- AC-024: Under the default policy, `--outcome filed --link …` is refused with `FRICTION_OUTCOME_NOT_ALLOWED`, naming `surface` and its source; `--outcome surfaced --note …` settles the key, the session's writes work again, and the next occurrence starts the count at 1.
- AC-025: After `friction policy set shell fix --scope workspace --user-said "…"`, the next pending `shell` key accepts `filed --link https://github.com/exaby73/or-notes/issues/40`, and refuses `surfaced`.
- AC-026: Under `instruct`, `friction settle <key> --outcome instruction --add-instruction "Quote log text with single quotes" --layer global --cadence start` adds the instruction and records its ID on the settlement; `instructions list` shows it.
- AC-027: `dismissed --reason …` is accepted under every policy; `friction settle` on a key that isn't pending is refused with `FRICTION_NOT_PENDING`.
- AC-028: `friction policy set` without `--user-said` exits 2; setting the mode a scope already has is refused with `NO_CHANGE`; a workspace policy for a kind wins over a global policy for every kind, and `friction policy` shows each kind's source.
- AC-029: `friction add teleport --key x` is refused with `FRICTION_KIND_UNKNOWN`, listing the six kinds; recording an existing key with another kind is refused with `INVALID_INPUT`, naming its stored kind.
- AC-030: `friction list --pending` lists only pending keys with their session; `friction show <key>` lists occurrences and settlements; `changes --since` lists them under `Friction`.

### Checkpoint

- AC-031: With the defaults and a session whose last checkpoint was settled 25 minutes ago, the tenth session write since it opened opens `c<N>`, prints its items, and succeeds; with the last one settled 5 minutes ago, the tenth write opens none, and the first write after 20 minutes have passed opens one.
- AC-032: Every checkpoint holds exactly one `friction` item; a session with an entry e1 named by a new log line and not changed since, an open fog item, and a log line without a follow-up gets `entry_not_updated` for e1, `open_fog`, and `log_line` items.
- AC-033: An entry that is both drifting and named by a new line gets one item, of kind `drifting`.
- AC-034: While items are pending, `log add` is refused with `CHECKPOINT_PENDING` listing each item and its settle command, and `entry edit` on an entry that is a pending item's subject succeeds and settles its `entry_not_updated` item as `resolved` with that version.
- AC-035: `checkpoint settle c3.1 c3.2 --outcome no-promise` settles two `log_line` items; naming a settled item or an `open_fog` item in that call is refused, records nothing, and names each offending item with the outcomes its kind takes.
- AC-036: `checkpoint settle <friction item> --outcome recorded` is refused with `INVALID_INPUT` until the session records a friction occurrence after the checkpoint opened, then succeeds and records the occurrence.
- AC-037: `checkpoint settle <log_line item> --outcome follow-up` with the follow-up flags creates the follow-up entry, records it on the line and the item, and settles the item.
- AC-038: `drifting`, `overdue`, and `next_step_missing` items refuse every `--outcome` with `INVALID_INPUT`, and are settled as `resolved` by `entry next` or the resolving write.
- AC-039: `checkpoint run` opens a checkpoint at once and is refused with `CHECKPOINT_PENDING` while one is open; no command settles every item of a checkpoint at once.
- AC-040: `session close` with a pending checkpoint item is refused with `CHECKPOINT_PENDING`, and with a pending friction key with `FRICTION_PENDING`.
- AC-041: `session resume` and `checkpoint show` print the open checkpoint's pending items and the pending friction keys; `checkpoint list` lists past checkpoints with their settle times.
- AC-042: A new workspace from `ornotes init` has two baseline instructions, without "list unfinished entries and open fog".
- AC-043: On a migrated database, the first session write opens a checkpoint whose `log_line` and `entry_not_updated` items cover only lines written after the migration, and which raises `next_step_missing` for each unfinished entry of the session.

### Protocol, skill, and contract

- AC-044: For each pair of states of FR-042 (pending instruction, pending friction, pending checkpoint, overdue entry), a session write is refused with the earlier code, and every exemption of FR-043 succeeds in the state it exists for.
- AC-045: For each of `NEXT_STEP_REQUIRED`, `ENTRY_DRIFTING`, `CHECKPOINT_PENDING`, `CHECKPOINT_ITEM_NOT_PENDING`, `FRICTION_PENDING`, `FRICTION_NOT_PENDING`, `FRICTION_OUTCOME_NOT_ALLOWED`, and `FRICTION_KIND_UNKNOWN`, a test runs the refusal's backticked advice in order and then the original command succeeds, or, where the advice is to choose (a kind, an outcome), one listed choice succeeds.
- AC-046: Every new refusal leaves the database as it was: for each new error code, a test compares the contents of every table the refused command could change before and after it, and finds them equal.
- AC-047: `crates/ornotes/tests/skill_text.rs` passes with the new commands from `--help` and the new error codes, and fails when any is removed from the skill; the skill names `ornotes checkpoint run` for "check nothing slipped" and the FR-045 removal command.
- AC-048: The core's `friction::overview` and `checkpoint::for_session` return the fields FR-048 names, with tests; ADR 0010 lists every read-contract change of FR-048; and the CLI's JSON for the same data uses the same field names.
- AC-049: `task bench` passes with the NFR-001 workspace and records the averages; the offline test covers `friction`, `checkpoint`, `entry next`, and `log add --follow-up`.
- AC-050: Manual dogfood check: the orchestrator migrates its real database with the installed 0.3.0, runs a working session in which at least one drift refusal, one follow-up, one fully settled checkpoint, and one friction settlement happen, records the results in the session log, and carries out FR-047 for i12, i13, i15, and i16 with the user's agreement, recording for each whether it was removed and why.

### Optional scope

- AC-051 (Optional O1): `instructions ack i4 i8 --note x` records two acknowledgements with the note; `instructions ack i4 i99` with i99 not pending is refused with `INSTRUCTION_NOT_PENDING`, naming i99, and records nothing.
- AC-052 (Optional O2): `session show <name>` prints the resume summary, records no session event, and leaves `instructions pending` unchanged; `session show` is classified as a read in `Command::kind()`.
- AC-053 (Optional O3): with instruction i9 pending and asking for a log line, `log add "DB is 4 MB" --for i9` writes the line and acknowledges i9 with the line as evidence; with i9 and i4 pending, `log add … --for i9` is refused with `INSTRUCTIONS_PENDING` and writes nothing.
- AC-054 (Optional O4): an instruction with cadence `every:3/10m` doesn't come due on the third write when less than 10 minutes have passed, and comes due on the first write after both hold; `every:3` behaves as before.
- AC-056 (Optional O4): with five session writes made, an instruction added with cadence `every:3/10m` doesn't come due until three more writes and ten minutes after it was added; editing its cadence restarts both from the edit.
- AC-057 (Optional O4): after `instructions ack` of an `every:3/10m` instruction, it doesn't come due again until ten minutes after the acknowledgement, however many writes follow.
- AC-058: with a checkpoint open whose `log_line` item names e1, and e1 then drifting or left without a next step, `ornotes entry next e1 …` goes through the checkpoint hold, and following the refusals' advice from that state settles the item with `--outcome follow-up`.
- AC-059: with a checkpoint open and no pending item about e1, `entry edit e1 --next-step <text> --next-by <owner>` is refused with `CHECKPOINT_PENDING` and changes nothing, while `entry next e1 --next-step <text> --next-by <owner>` goes through.
- AC-055 (Optional O5): for a parent with three children, one waiting on the human, one done, and one holding open fog, `map --json` gives the parent `rollup: {waiting_on_human: 1, open_fog: 1, done: 1, total: 3}`, and an entry without children `rollup: null`.

## Dependencies

None. The `desktop-app` track (in progress, PR [#22](https://github.com/exaby73/or-notes/pull/22)) is not a dependency: this track names its read-contract changes (FR-048) and doesn't edit that track or `apps/desktop`. Whichever of the two merges second resolves the overlap in `ornotes-core` (the app track adds `overview.rs`, `read_only.rs`, `instruction_read.rs`, `note_history.rs`, and `skill.rs`, and ADRs 0007 to 0009) by merging `main`, never rebasing.

## Additional Information

- **Interim instructions.** The orchestrator runs with interim instructions that stand in for this track: global i12, i13, and i15, and workspace i16. Their text isn't in this repository; FR-047's procedure maps each to its replacing mechanism during the dogfood check, on the orchestrator's real database.
- **Choices this spec makes that the owner should see.**
  - Next steps aren't required by workflow-level changes that move entries (FR-010). The alternative, a `--next-steps <path>` file per change as human notes use, would make reshaping workflows costly.
  - A drifting entry refuses `log add --entry` naming it too (FR-015), so the agent can't keep talking about an entry without updating it.
  - A follow-up is related to the line's entries, not part of them (FR-019), so it never blocks finishing them.
  - Checkpoint items are one per entry, the most urgent kind first (FR-034), so one entry doesn't raise five items.
  - Several items can be settled in one call when each is named (FR-036), as #31 proposes for instructions.
  - Some items settle by the write that clears them (`resolved`), and three kinds settle only that way (FR-035).
  - The defaults are 3 log lines for drift, 3 occurrences for friction, and 10 writes and 20 minutes for checkpoints. Changing any threshold or friction policy needs `--user-said` with the user's words, recorded (FR-016, FR-027, FR-039). OR Notes can't verify the words; it records them where the app shows them.
  - Under a policy, only its outcome or `dismissed` is accepted (FR-026): under `fix`, the agent can't surface instead.
  - Friction counts per workspace across its sessions (FR-023), not across workspaces.
  - A pending friction key holds the acting session's writes like a pending instruction (FR-024).
  - Settling friction records the outcome in friction history and `changes`, and writes no log line, so settlement lines don't become checkpoint items.
  - The owner's word "checkpoint" is kept as the term, though the glossary's Session log lists "checkpoint" under _Avoid_ (for the log itself); the glossary will say so.
- **Considered and left out.** Recording the CLI's own refusals (for example repeated usage errors from shell quoting) as friction automatically would catch friction the agent never reports, but it breaks the rule that a refused command changes nothing; it is a candidate for a later decision.
- **Risks.** The new holds can stack: an instruction, a friction key, a checkpoint, an overdue entry, and a drifting entry at once. FR-042's order and FR-043's exemptions are designed so each has a way out, and AC-044 and AC-045 test every combination of holds and every advice. The checkpoint's item count could be high for a busy session; the one-item-per-entry rule and multi-item settling keep it bounded, and the dogfood check (AC-050) measures it.
- **References.** Issues [#31](https://github.com/exaby73/or-notes/issues/31), [#32](https://github.com/exaby73/or-notes/issues/32), [#33](https://github.com/exaby73/or-notes/issues/33), [#34](https://github.com/exaby73/or-notes/issues/34), [#36](https://github.com/exaby73/or-notes/issues/36); ADRs 0004, 0005, 0006; patterns `actionable-refusals`, `core-invariant-guards`, `scope-guards-to-the-change`.

## Dependent-track impact

- **`desktop-app`** (PR #22): its `database_status` must accept schema version 5; its `EntrySummary`, map node, history, and session log types gain the fields of FR-048; it should show next steps, drifting entries, the open checkpoint, and friction (pending keys, policies, settlements) read-only. Until it adopts them, the new fields are additive JSON the app ignores, except the schema version, which the app reports as `DATABASE_TOO_NEW` until it accepts 5. The implementing agent files a GitHub issue naming these changes for the app.
- No other track is active.

## Approval

Pending owner approval.
