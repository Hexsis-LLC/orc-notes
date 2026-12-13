# Specification: Reduce agent friction at checkpoints and in everyday writes

- Track: `agent-friction`
- Type: `feature`
- Decides experiment: none
- Revision: 1
- Status: proposed

## Goal and scope

Another orchestrator, on another project with CLI 0.5.0 and 0.5.1, reported seven `dogfood` issues on 2026-12-08 and 2026-12-09, and this project's own orchestrator hit the same ones up to 2026-12-13: [#150](https://github.com/Hexsis-LLC/orc-notes/issues/150), [#151](https://github.com/Hexsis-LLC/orc-notes/issues/151), [#152](https://github.com/Hexsis-LLC/orc-notes/issues/152), [#153](https://github.com/Hexsis-LLC/orc-notes/issues/153), [#154](https://github.com/Hexsis-LLC/orc-notes/issues/154), [#155](https://github.com/Hexsis-LLC/orc-notes/issues/155), and [#157](https://github.com/Hexsis-LLC/orc-notes/issues/157), with the comments on #152 (a busy entry drifting each review round) and on [#204](https://github.com/Hexsis-LLC/orc-notes/issues/204) (each `checkpoint settle` printing every pending item again, so the agent filtered the output and missed whether an item settled).

The goal is fewer round trips and clearer refusals, keeping every guardrail's purpose. The CLI stays strict for agents ([decision](../../../docs/product-decisions.md#make-the-cli-as-strict-as-possible-for-agents)): nothing here lets a write through a hold it is refused by today, settles anything for the agent, or changes a threshold. Each change is an output fix, a clearer refusal, or a command that does in one call what two calls do today, so the orchestrator approves them under standing rule 5 ([decision](../../../docs/product-decisions.md#let-the-orchestrator-approve-routine-changes)). Fixes that would narrow an owner decision are left out of this plan and listed under [Questions for the owner](#questions-for-the-owner) instead.

In scope, by issue:

- **#204 (comment), #150:** `checkpoint settle` prints what it settled and a one-line count of what's left, not the whole list again.
- **#157:** `checkpoint settle <friction item> --outcome recorded` records the friction in the same command.
- **#152:** `log add` with one `--entry` can give that entry a new next step in the same command, and the drift refusal of a `log add` offers it.
- **#151:** the context check's refusal names the one command that clears it on its own (`--reload`) beside the two-step answer.
- **#154:** a move no transition allows names the path of moves that reaches the status and the `workflow transition add` command that makes it one move; the human-step refusal quotes the agent's own next step.
- **#153:** the refusal of a body change on a needs-human entry names how to pass the current human note back unchanged.
- **#155:** `entry list --text` searches next steps, checklist items, and the log lines that name an entry, matches `#<n>` as a number, says where each entry matched, and says when finished entries match too.

Out of scope: letting `log add` through an open checkpoint, declaring a line's promise at write time, clearing drift without a new next step, an append without the human note, changing the baseline workflows (each under [Questions for the owner](#questions-for-the-owner)); #204's own proposal, a notice of the last refused write, which waits for its triage; any threshold or cadence, which only the user's words change; and the desktop app, which none of this touches.

## Functional Requirements

### Checkpoint load

- FR-001 (#204, #150): `orcnotes checkpoint settle` prints one line per item it settled, `Settled <id> as <outcome>.` with its note, and a line per follow-up it added, as today. It then prints one line in place of the remaining list: `The checkpoint c<N> is fully settled.`, or `c<N> has <n> pending item(s); next: <the first pending item's line>. All of them: \`orcnotes checkpoint show --session <name>\`.`, where the first pending item's line is the one `CHECKPOINT_PENDING` gives it. Its JSON is unchanged, `checkpoint` included.
- FR-002 (#157): `orcnotes checkpoint settle <item> --outcome recorded --friction-kind <kind> --friction-key <key> [--friction-note <text>] --session <name>` records each occurrence as `orcnotes friction add <kind> --key <key> [--note <text>]` would, in the order given, then settles the item as `recorded`, in one transaction. The three flags repeat together, the n-th of each going together. `--friction-kind` and `--friction-key` must come in equal numbers, and `--friction-note` either not at all or as many times as they do; otherwise the command exits 2.
- FR-003: `--friction-kind` and `--friction-key` are accepted only with `--outcome recorded`, and only when every item named is a `friction` item; otherwise the command is refused with `INVALID_INPUT`, naming each item that isn't and the outcome it would need. Without them, `--outcome recorded` keeps today's rule: refused unless the session recorded friction since the checkpoint opened.
- FR-004: Each occurrence meets every check `friction add` meets, and the command meets the checks `friction add` meets, skipping `CHECKPOINT_PENDING` as `friction add` does: a kind outside the closed set (`FRICTION_KIND_UNKNOWN`), a key of the wrong shape, a key recorded before under another kind, and a key already pending in the session (`FRICTION_PENDING`) each refuse the whole command, which then records nothing and settles nothing. Each occurrence counts as the session write `friction add` counts. An occurrence that brings its key to the friction-after threshold makes it pending, and the output lists it under `Friction due:` as `friction add` does, after the settle's own lines.
- FR-005: The friction item's `settle` and `alternatives`, in the `Checkpoint c<N> due:` block, in `CHECKPOINT_PENDING`, and in `checkpoint show`, give the one-command form of FR-002 among the ways to settle it, after `--outcome none`.
- FR-006 (#152): `orcnotes log add <text> --entry <entry> --next-step <text> --next-by <owner> --session <name>` writes the line, then gives the entry that next step and owner as `orcnotes entry next` does, in one transaction: a new version whose changed field is the next step, the staleness clock restarted, a revisit time cleared, and the line not counted toward the entry's drift. `--next-step` and `--next-by` come together or not at all (exit 2), and need exactly one `--entry`; with none or several, the command is refused with `INVALID_INPUT`. It takes `--follow-up` and its flags as before.
- FR-007: That command meets every rule `entry next` meets for the entry: a finished entry or one in another session is refused as `entry next` refuses it, `--next-by human` needs a status that needs the human (`HUMAN_STEP_NEEDS_HUMAN_STATUS`), and repeating the entry's current next step and owner gives it no new next step, so `ENTRY_DRIFTING` and `NEXT_STEP_REQUIRED` apply to it as they do to a plain `log add`. A new next step skips both for that entry, and skips `ENTRIES_OVERDUE` for it, as `entry next` does. It meets every hold a plain `log add` meets, `CHECKPOINT_PENDING` included.
- FR-008: `ENTRY_DRIFTING` refusing a `log add` that names one entry gives first the same `log add` command with `--next-step <new step> --next-by <owner>` added, then `orcnotes entry next` as before.
- FR-009 (#151): The `CONTEXT_CHECK` refusal stays one line and names, beside `orcnotes session check --session <name>`, the command that clears the check on its own: `orcnotes session check --session <name> --reload`, which prints every standing instruction in full. `--have-all` keeps its rule, refused until a plain `session check` has printed the list ([decision](../../../docs/product-decisions.md#recover-an-agents-context-after-compaction-in-any-harness)).

### Paper cuts

- FR-010 (#154): When `TRANSITION_NOT_ALLOWED` refuses `entry status <entry> <status>` and the workflow's transitions reach that status from the entry's status through others, the refusal gives the shortest such path as the `orcnotes entry status` commands to run in order, each with the flags its move needs (`--next-step` and `--next-by` into an unfinished status, `--reason` where the status or transition requires one, `--human-note-file` into a status that needs the human). It also gives `orcnotes workflow transition add <workflow> --from <status> --to <status> --session <name>`, which makes it one move from then on, saying that the workflow is the agent's to shape. `details.path` lists the statuses and `details.add_transition` the command. Without a path it gives the `workflow transition add` command after the allowed statuses it lists today. The move itself stays refused.
- FR-011 (#154): `HUMAN_STEP_NEEDS_HUMAN_STATUS` refusing a command that gave `--next-step` quotes that text, shell-quoted, in the `entry status` command its advice gives, in place of `<text>`.
- FR-012 (#153): `HUMAN_NOTE_REQUIRED` refusing a body change of an entry in a status that needs the human also says how to keep the note as it is: `orcnotes entry human-note <entry> > <path>`, then the same `entry edit` with `--human-note-file <path>`. The rule itself is unchanged ([decision](../../../docs/product-decisions.md#add-human-notes-to-entries)).
- FR-013 (#155): `orcnotes entry list --text <text>` matches an entry whose title, body, next step, a checklist item's text, or the text of a log line naming it (`log add --entry`) contains the text, ignoring case as today. A human note is never searched, since agents see one only when they ask for it.
- FR-014: A `--text` of the form `#<n>`, `<n>` being digits, also matches `<n>` standing as a whole number, as in `PR 212`, `pull/212`, and `#212`, but not `2120` or `1212`, besides matching `#<n>` as a substring as today. Any other `--text` matches as a substring only, as today.
- FR-015: With `--text`, each listed entry says where it matched, `matched in: <places>` from `title`, `body`, `next step`, `checklist`, and `log`, in that order (JSON `matched_in`, an array of the same names). Without `--text`, the field is left out.
- FR-016: With `--text` and without `--all`, when finished entries match too, the output ends with `<n> finished entries also match; add --all to list them.`, also when no unfinished entry matches (JSON `finished_matches`, a count, present whenever `--text` is given without `--all`).

### The skill and the docs

- FR-017: The skill describes each change in the section it belongs to: the settle output and the friction form (Checkpoints, Friction), `log add --next-step` (Session log, Drift), `--reload` as the one-command answer (After compaction), adding a transition when the same two moves recur, with `needs-human` to `done` and `answered` to `asked` as examples (Workflows), keeping a human note unchanged (Human notes), and what `--text` searches (Entries). `docs/development/cli.md`, `docs/product/overview.md`, and ADR 0019 (a dated note for each new body version) agree with them.

## Non-Functional Requirements

- NFR-001: With a release build and a workspace of 1,000 entries, reads still average under 50 ms and writes under 100 ms, as `task bench` checks; `entry list --text` over a session with 5,000 log lines averages under 50 ms too.
- NFR-002: The CLI's contract only grows: no existing command, flag, JSON field, or error code changes meaning or goes. The new flags and JSON fields (`--friction-kind`, `--friction-key`, `--friction-note`, `log add`'s `--next-step` and `--next-by`, `matched_in`, `finished_matches`, `details.path`, `details.add_transition`) are pinned in the contract tests. Refusals still change nothing beyond the refusal log's row.
- NFR-003: Sync stays compatible. `checkpoint.settle` gains body version 2, carrying `friction` (each `{friction_kind, key, note}`), and `log.add` body version 2, carrying `next` (`{entry, next_step}`), each written only when its new flags are given; every other write keeps its body version, so machines on an older release go on replaying it. Readers of both versions are kept. Both are a session's work: they sync, belong to the acting session, and their holds are judged once, by the machine that wrote ([decision](../../../docs/product-decisions.md#build-sync-to-the-approved-plan), ADR 0028). The track adds no table and no machine-local row.
- NFR-004: No schema change. If building finds one is needed, it takes the next free number on `main` at that time, after the sync track's 11 and 12 (PR #206), and the spec is revised first.
- NFR-005: Every test and try-out uses temporary `HOME`, `ORCNOTES_DATA_DIR`, and `CLAUDE_CONFIG_DIR`, and sync tests start the service in process. Nothing reads or writes the owner's real data folder, `~/.claude`, or `~/.codex`, and nothing is pointed at `https://orc.ex3.dev`.

## Acceptance Criteria

- AC-001 (FR-001): Given an open checkpoint with three pending items, settling one prints its settled line and `c<N> has 2 pending items; next: …`, and not the other item's lines; settling the last prints `The checkpoint c<N> is fully settled.`. The JSON `checkpoint` still lists every item.
- AC-002 (FR-002 to FR-004): Given an open checkpoint, one `checkpoint settle` of its friction item with `--outcome recorded`, two kind and key pairs, and a note records two occurrences with their keys and note and settles the item as `recorded`; `orcnotes friction show <key>` lists each. With an unknown kind, a pending key, or a `log_line` item among those named, the command is refused and neither records nor settles anything.
- AC-003 (FR-002, FR-004): An occurrence recorded this way that reaches the threshold makes its key pending and prints `Friction due:`, and the session's next write is refused with `FRICTION_PENDING`.
- AC-004 (FR-006, FR-008): Given an entry the log has named twice since its next step changed, with drift-after 3, a `log add --entry` naming it a third time with a new `--next-step` and `--next-by` succeeds, writes the line and a version with the new next step, and leaves the entry with a drift count of 0. Without the flags, the line is refused with `ENTRY_DRIFTING`, and the refusal's first command, run with a real step in place of `<new step>`, succeeds.
- AC-005 (FR-006, FR-007): `log add --next-step` with two `--entry` flags, or with `--next-by human` on an entry in `doing`, is refused and writes no line; with the entry's current next step on a drifting entry it is refused with `ENTRY_DRIFTING`.
- AC-006 (FR-009): A session whose context check is due refuses a write with one line naming both `orcnotes session check --session <name>` and its `--reload` form; running the `--reload` form, then the write again, succeeds.
- AC-007 (FR-010): In the baseline `work` workflow, `entry status <entry> done` on an entry in `needs-human` is refused with `TRANSITION_NOT_ALLOWED` giving the path through `doing` as two commands and the `workflow transition add work --from needs-human --to done` command; running the add command, then the move again, succeeds. Running the path's two commands instead, with real values for the placeholders, also finishes the entry.
- AC-008 (FR-011): `entry next <entry> --next-step "Ask the user about it" --next-by human` on an entry in `doing` is refused with advice that contains `--next-step 'Ask the user about it'`.
- AC-009 (FR-012): `entry edit <entry> --append <text>` on an entry in `needs-human` is refused with `HUMAN_NOTE_REQUIRED`; running the advice's two commands appends the text and leaves the human note as it was.
- AC-010 (FR-013 to FR-016): Given an unfinished entry whose body says `pull/212`, another whose only mention is a log line naming it that says `merged #213`, and a finished entry whose title has `#212`: `entry list --text '#212'` lists the first with `matched in: body` and says 1 finished entry also matches; `--text '#213'` lists the second with `matched in: log`; `--text 21` matches both unfinished entries as a substring; and `--text '#21'` matches the second only, by the substring `#21` in `#213`, and not the first, since `21` doesn't stand as a whole number in `pull/212`.
- AC-011 (NFR-003): On two machines connected to an in-process sync service, a `checkpoint settle` with friction and a `log add --next-step` on one replay on the other with the same occurrences, settlement, line, and next step. A body version 1 `checkpoint.settle` and `log.add` still replay.
- AC-012 (NFR-001, NFR-002, FR-017): `task bench` passes, the contract tests pin the new flags and fields, the skill's tests pass, and the skill names every new flag.

## Dependencies

None. The `sync-service` track's phase 6 (PR #206, open) changes how a linked workspace replays, in the same files this track touches (`checkpoint.rs`, `log.rs`, `friction.rs`, `operations/map.rs`, `sync/operation.rs`). It isn't a Cadre dependency: whichever lands second merges `main` and adapts the replay of the two new body versions.

## Experiment dependencies

None. The project hasn't adopted the experiments contract, and no undecided experiment exists.

## Approach

No design document: each change follows patterns the CLI already has. The combined commands reuse the core functions of the commands they combine inside the one transaction `session_work::session_write` already gives a write, as `log add --follow-up` creates entries in its line's transaction; the drift and overdue skips go through the existing "a write that gives its subject a new next step" path. The two new fields ride on new body versions of existing operation kinds, as `entry.next` and `workspace.set` gained fields in version 2 (ADR 0019), so the operation stays one per command and replay builds the command from it. Output and refusal changes touch text and add details only. The search adds `OR` terms to the one `entry list` query, a `GLOB` for the whole-number form, and a second count query for finished matches.

## Additional Information

### How each issue maps to owner decisions

| Issue | Decisions it touches | In this plan | Left for the owner |
| --- | --- | --- | --- |
| #150 | [Run checkpoints for the agent and settle each item](../../../docs/product-decisions.md#run-checkpoints-for-the-agent-and-settle-each-item) (every session write held until each item is settled, each named), [Turn promises in the log into follow-up entries](../../../docs/product-decisions.md#turn-promises-in-the-log-into-follow-up-entries) (each checkpoint raises every new line without a follow-up) | FR-001's shorter settle output | Q1, Q2 |
| #151 | [Recover an agent's context after compaction, in any harness](../../../docs/product-decisions.md#recover-an-agents-context-after-compaction-in-any-harness) (print first, then `--have-all`; the owner chose "Keep the stricter --have-all rule") | FR-009 | Q3 |
| #152 | [Refuse writes to an entry whose next step has drifted](../../../docs/product-decisions.md#refuse-writes-to-an-entry-whose-next-step-has-drifted) (refused until the same command changes the next step or finishes the entry), and the 2026-12-05 note on [Make the CLI as strict as possible](../../../docs/product-decisions.md#make-the-cli-as-strict-as-possible-for-agents) (a repeat clears no drift) | FR-006 to FR-008: the same command changes the next step | Q4 |
| #153 | [Add human notes to entries](../../../docs/product-decisions.md#add-human-notes-to-entries) (a body edit on a needs-human entry must rewrite the note in the same command) | FR-012 | Q5 |
| #154 | [Let agents define and evolve their own workflows](../../../docs/product-decisions.md#let-agents-define-and-evolve-their-own-workflows) (agents own the transitions; CLI updates never change an existing workspace, narrowed once by "Allow, baseline-only"), [Give every unfinished entry a next step](../../../docs/product-decisions.md#give-every-unfinished-entry-a-next-step) (a human's step needs a needs-human status) | FR-010, FR-011 | Q6 |
| #155 | [Keep the orchestrator's log in Orc Notes](../../../docs/product-decisions.md#keep-the-orchestrators-log-in-or-notes) (the contract only grows), [Add human notes to entries](../../../docs/product-decisions.md#add-human-notes-to-entries) (agents see a note only when they ask) | FR-013 to FR-016 | None |
| #157 | [Track friction and bring it to the user](../../../docs/product-decisions.md#track-friction-and-bring-it-to-the-user), [Run checkpoints for the agent and settle each item](../../../docs/product-decisions.md#run-checkpoints-for-the-agent-and-settle-each-item) | FR-002 to FR-005 | None |

Why #155 missed: `--text` has searched bodies since before 0.5.0, so the entry the agent wanted most likely held the number only in a log line, or was already finished and so left out without `--all`. FR-013 and FR-016 cover both.

### Questions for the owner

Each would narrow or reverse an owner decision, so none is in this plan. An answer that adds one becomes a revision of this track.

- **Q1 (#150): Should `log add` go through while a checkpoint is open?** Today every session write but those that settle an item waits, so a merge or an approval is logged only after a dozen settles. Options: (A) let `log add` through, with the next checkpoint covering lines written meanwhile; (B) let it through only when the line declares its promise in the same command, with `--follow-up` or Q2's `--no-promise`, so it adds no item; (C) keep the hold. Recommendation: B. The log is written as things happen, and nothing a checkpoint would ask about slips, since the line has already answered.
- **Q2 (#150): May a line declare at write time that it promises nothing?** Most checkpoint items were `log_line` items for lines that promised nothing, each settled `no-promise` later. Options: (A) an optional `log add --no-promise`, kept with the line, after which checkpoints raise no `log_line` item for it; (B) require every `log add` to say `--follow-up` or `--no-promise`, and drop the `log_line` item (stricter, and a breaking change); (C) keep raising every line. Recommendation: A, with B worth considering since it is the strictest. Either needs a column on log lines, the next free schema number after 12, and a `log.add` body version.
- **Q3 (#151): Should the context check's refusal count as the print?** Answering takes two commands, `session check` then `--have-all`, though FR-009's `--reload` clears it in one by printing everything. Options: (A) the refusal prints the same list of instructions by ID and first five words, and counts as the print, so `--have-all` works next; (B) a write's output says when the check is one write away, so it doesn't land mid-batch; (C) keep it. Recommendation: A. The agent still sees the list right before it answers, which is what "Keep the stricter --have-all rule" protects.
- **Q4 (#152): May an agent confirm a still-right next step to clear drift?** A long review cycle logs three lines a round under one right next step, and the agent rewords it only to log. FR-006 helps when the step does change. Options: (A) `entry next <entry> --still-current --note <why>` restarts the drift count, written as a version with the note, so the entry drifts again after three more lines; (B) any change to the entry, such as `entry edit --append`, restarts the count; (C) keep it, relying on FR-006 and asking agents to name the round in the step. Recommendation: A. It stays explicit and recorded, and comes back every drift-after lines.
- **Q5 (#153): May progress be appended to a needs-human entry without its human note?** Options: (A) `--append` goes through without the note, while `--body`, `--body-file`, and `--clear-body` still need it; (B) `--append` goes through with `--human-note-unchanged`, kept on the version, saying the agent checked that the note still holds; (C) keep it, with FR-012's way to pass the note back. Recommendation: B. It removes the rewrite and still makes the agent decide about the note.
- **Q6 (#154): Should the baseline workflows gain shortcut transitions?** Candidates: `work` `needs-human` to `done`, `check` `todo` to `done` requiring a reason, and `question` `answered` to `asked`. Options: (A) no change: FR-010 gives the path and the one command that adds a transition, and agents own their workflows; (B) add them for new workspaces only, with a `workspace.create` body version so older machines don't replay an older baseline; (C) B, and add them to existing workspaces whose workflows still match the baseline, as "Allow, baseline-only" did once. Recommendation: A.

### Constraints, risks, and assumptions

- PR #206 will touch the same files; merges with it may need care. Phase branches take `main` by merging, never rebasing.
- Each phase merges through its own pull request with a merge commit, so the commits Cadre records stay reachable.
- The two new body versions are refused by machines on an older release. On a linked workspace that stops that workspace's sync there until the machine updates (ADR 0028), so the release notes say to update every machine.
- FR-012's file form assumes `entry human-note` prints only the note. A notice printed before it, such as after a skill refresh, would go into the file; the test checks the round trip, and the advice says to check the file.

## Dependent-track impact

`sync-service` phase 6 and 7 replay `log.add` and `checkpoint.settle`; their replay code must accept body version 2 once this lands. No other active track changes these commands.

## Approval

Pending: the orchestrator approves on the owner's behalf under the owner's standing rules.
