# Design: Agent paper cuts

- Track: `agent-paper-cuts`
- Design revision: 3

## Approach

Every rule stays in the core, judged by the machine that writes. A copy keeps the checkpoint an operation carries in `effects`, so raising fewer items is safe for older releases, and nothing new is stored in a synced form (NFR-001).

**Checkpoints (FR-001 to FR-008).** `STALE_SQL` in `checkpoint.rs` serves three uses today: raising the item, resolving it, and saying what a confirmation has to confirm. It splits in two. The narrow rule raises. It finds the version that recorded the step, the first with `written_at >= next_step_changed_at`, and looks for a later version that counts; a checklist-only one counts when `drift::COUNTED` finds a line. Counting to two, as now, would go wrong: an overdue confirmation's own version is `touched`-only and would be left out of the count. The wide rule, today's text, keeps the other two uses. The narrow rule implies the wide one, so every raised item has something to confirm, unless the clock was set back in between (the spec's known rare case).

For `entry_not_updated`, the lines that count depend on when the step was set or confirmed: since the previous checkpoint opened, none; since the one before that, or when that one is missing, those past the step's mark; earlier, those past the previous checkpoint's `opened_log_mark`, as today. The checkpoint after one that raised `blocker_finished` for the entry instead counts every line past both the step's mark and the last checkpoint that asked.

**Refusals (FR-010 to FR-013).** `output.rs` prints the last line in one place that every exit path goes through, after standard output is flushed. It claims that nothing was changed only when told so: `Context::committed()` is false, or the command was refused before it had a context. Commands of kind `Skills`, and a person's delete past its confirmation, never tell it so. The marker is a `sync_state` row, `refused_write:<session global ID>`, written after the refused transaction rolls back, as `context_check::record_refused_print` is.

**Commands (FR-020 to FR-023).** `renamed::command`, `flag`, and `shell_word` build them. No `format!` writes `--session {name}`.

**Proof (FR-051 to FR-056).** The pick is computed, not stored: applicable instructions are ordered by a fixed hash of the session's global ID, the session event the check counts from, and the instruction's global ID, and the first two that FR-052 allows are taken. The event changes with each answered check, so the pick does too.

## Interfaces and data flow

| Change | Where | Form |
| --- | --- | --- |
| Item outcomes | JSON items, app types | `outcomes: [string]`; not in `CheckpointItemEffect`, whose reader refuses unknown fields |
| Last line | Text, standard error | `REFUSED <CODE>: nothing was changed.`, or `REFUSED <CODE>.` after a commit |
| Refused-write notice | `notices` | One string |
| Copies | JSON instructions | `same_as: string or null` |
| Open blockers | `map --json` | `blocked_by_open: [string]` |
| Proof | `session check`, `CONTEXT_CHECK` details | `prove: [id]`, `prove_words: 5`; `--last-words '<id>=<words>'`, repeatable |
| Rules missing | `workflow show`, `instructions` | `no_check_within: [status]` |

## Failure handling

- **Replay.** A refusal other than `CHECKPOINT_ITEM_NOT_PENDING` stops a copy as a conflict, so FR-005, FR-006, FR-023, FR-030, and FR-045 are skipped while `sync::scope::replaying()`. A settle that names several items is dropped whole when one was already resolved, so what resolves an item must never become looser than in older releases; that is why the wide rule stays.
- **Marker.** Failing to write it leaves no notice; failing to clear it shows the notice again. Neither fails the command. `removal.rs` and `deletion.rs` list its key.
- **Stale pick.** An instruction added or removed in another session between the print and the answer can change the pick. The refusal then names the new one, so an agent that has the texts answers again. Text whose accents are stored in another Unicode form can't be matched; `--reload` clears the check.
- **An open checkpoint from before the update.** Its line-raised `next_step_stale` items still settle, by a confirmation.

## Alternatives and decisions

- **Drop `entry_not_updated` after a fresh step**, as the findings proposed. Rejected: one line after the step would then have nothing to catch it (NFR-005).
- **A new `tracked` outcome for log lines.** Rejected: outcomes are in a SQL check, so it needs a schema step.
- **Refuse after several confirmations in a row.** Out: against the owner's answer of 2026-12-14.
- **Store the pick in `sync_state`**, as the findings proposed. Rejected: computing it gives the same pick on every print with nothing to store, clean up, or keep out of a copy.
- **Compare whole words exactly.** Rejected: shells drop quotes and backticks, and an honest agent would fail.
- **Offer `--missing` after a failed proof.** Rejected: it clears the whole check after two instructions are read, straight after the agent showed that its context is gone. The owner's answer was "If it can't, it has to read them again".
- **Let a confirmation settle its item whatever the clock says.** Left out: it needs a change to what a confirmation accepts and to what resolves an item, and older releases replay such a confirmation as a repeat and skip it.
- **Merge two copies of an instruction into one.** Rejected: each has its own number and acknowledgement.

The owner decided the four answers in the register. The rest is engineering, under `CLAUDE.md`'s "Who decides", and is approved with this track.

## Verification approach

AC-002, AC-004, and AC-051 rest on tests that walk every state of a small model in plain Rust, with the expected result computed from the rule's text and not from the code under test; no test library is added. AC-006 replays operations in the form 0.7.0 to 0.11.0 record them, as `tests/replay/pages.rs` does; the other direction rests on the recorded form being unchanged, and on phase 7's run beside a 0.11.0 build. AC-020 walks the refusals and splits each command as a shell does (`support::shell_words`). The rest is ordinary tests.
