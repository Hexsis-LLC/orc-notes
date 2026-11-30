---
status: accepted
---

# Print text by default and one JSON envelope with `--json`

> Amended on 2026-11-29: `FOG_PARENT_HAS_NO_CHILDREN` is no longer a code, because any entry can now hold fog items ([decision](../product-decisions.md#borrow-wayfinders-map-and-fog-without-its-workflow)).

> Amended on 2026-11-29: `ENTRY_HOLDS_FOG` is a new code, for a change that would finish an entry holding fog items or attach fog to a finished entry ([decision](../product-decisions.md#refuse-to-finish-an-entry-that-holds-fog)).

> Amended on 2026-11-29: for the strict CLI (version 0.2.0), notices print on standard output as `notice:` lines before the output instead of on standard error, and every former notice that could become a refusal or an acknowledgement did; the JSON envelope gains a `session` field, the acting session's name or `null`, and the text of a write that acts in a session ends with `Session: <name>.`; a failed write to standard output exits 1, even after a write committed; and these codes are new: `NOT_INSTALLED_CLI`, `SKILL_MISSING`, `SKILL_REFRESH_FAILED`, `SKILL_NEWER_THAN_CLI`, `SKILL_PROJECT_COPY_OUTDATED`, `SKILL_ACK_REQUIRED`, `HARNESS_UNKNOWN`, `NOT_IN_ACTING_SESSION`, `WORKSPACE_MISMATCH`, `GIT_LAYOUT_INVALID`, `WORKSPACE_NAME_TAKEN`, `INSTRUCTIONS_PENDING`, `INSTRUCTION_NOT_PENDING`, `ENTRY_BLOCKED`, `ENTRY_HAS_UNFINISHED_CHILDREN`, `STATUS_DONE_NOT_ALLOWED`, `ENTRY_UNFINISHED`, `ENTRY_HAS_CHILDREN`, `ENTRY_HAS_DEPENDENTS`, `REASON_REQUIRED`, `HUMAN_NOTE_REQUIRED`, `NO_CHANGE`, `REGROUP_CHANGES_DONE`, `NO_PATH_TO_DONE`, `ENTRIES_OVERDUE`, and `STALE_SESSIONS` ([decision](../product-decisions.md#make-the-cli-as-strict-as-possible-for-agents)). Before 1.0, a breaking change takes the next minor version.

> Amended on 2026-11-29: "a failed write to standard output exits 1" (FR-010) can't cover a closed standard output. Before `main` runs, the Rust runtime reopens a closed descriptor 0, 1, or 2 on `/dev/null`, so the CLI's writes to it succeed: the command succeeds and its output is lost. A read-only standard output, a full device, or a pipe whose reader has gone still fail the write, and the CLI exits 1 with `error: couldn't write the output: <cause>`. Telling a reopened `/dev/null` from one the caller chose was rejected as fragile (PR #27 round 4 review, [decision](../product-decisions.md#make-the-cli-as-strict-as-possible-for-agents)).

> Amended on 2026-11-29: `HUMAN_NOTE_INVALID` is a new code, for a human note that doesn't follow the required shape: the six level-2 headings in order, each with text under it ([decision](../product-decisions.md#add-human-notes-to-entries)).

> Amended on 2026-11-29: in text mode, a refusal still reaches standard error when writing its notices to standard output fails: the CLI prints `error: <message>` and its details, then `error: couldn't write the output: <cause>`, and exits 1 (FR-010, PR #27 round 4 review).

> Amended on 2026-11-29: for next steps, drift, follow-ups, checkpoints, and friction (version 0.3.0), these codes are new, listed between `NOT_INSTALLED_CLI` and `STALE_SESSIONS`: `NEXT_STEP_REQUIRED`, `ENTRY_DRIFTING`, `CHECKPOINT_PENDING`, `CHECKPOINT_ITEM_NOT_PENDING`, `FRICTION_PENDING`, `FRICTION_NOT_PENDING`, `FRICTION_OUTCOME_NOT_ALLOWED`, and `FRICTION_KIND_UNKNOWN`. JSON entry summaries gain `next_step`, `next_by`, `next_step_changed_at`, and `drifting` wherever they carry `has_human_note`; map nodes gain the same four and `rollup` (`{waiting_on_human, open_fog, done, total}`, or null for an entry without children); history's `changed` can name `next_step` and `next_by`; and log lines gain `follow_ups`, an array of entry IDs. The data of the `friction` and `checkpoint` commands uses the field names of the core reads [ADR 0010](0010-tracking-health-schema-version-5.md) lists. In text, a write that opens a checkpoint or makes a friction key pending succeeds and prints it after the command's output, under `Checkpoint c<N> due:` or `Friction due:`, with the command that settles each item or key. Beside `instructions`, the JSON envelope, the error envelope included, gains `friction_due`: the friction keys the command made pending, each `{key, kind, count, threshold, notes, policy: {mode, source}, settle}`, where `notes` holds the notes of the occurrences it counts and `settle` the exact command its effective policy allows, or an empty array when it made none pending; in text, `Friction due:` follows any `Instructions due:`. The envelope also gains `checkpoint`: the checkpoint the command's write opened, `{id, opened_reason, items}`, where `opened_reason` is `cadence` or `run` and each item is `{id, kind, subject, text, settle, alternatives}`, `subject` the entry or fog item it is about (null for a log line or the friction question), `settle` the first way to settle it as one command, the action it asks for where it asks for one (creating a log line's follow-up, updating the entry, giving a new next step, promoting the fog item), and `alternatives` every other way, each one command, such as the outcome that says no action was needed; `checkpoint` is null when the command opened none and in every error envelope. Reads of checkpoint items (`checkpoint show`, `checkpoint settle`, `session resume`, `changes`) carry `settle` and `alternatives` the same way, null and empty once an item is settled, and `CHECKPOINT_PENDING` lists every way for each pending item, the action first. In text, `Checkpoint c<N> due:` follows any `Friction due:`. Checkpoints are numbered within their session, so item IDs (`c<N>.<M>`) are too. The newly required `--next-step` and `--next-by` flags, the always-required `--user-said` on threshold and policy changes, the new refusals, and the new order of refusals ([ADR 0006](0006-acknowledgement-model.md)) make this a breaking change, so the CLI goes to 0.3.0 ([decision](../product-decisions.md#give-every-unfinished-entry-a-next-step)).

> Amended on 2026-11-29: the tracking-health change is complete and ships as 0.3.0, with the codes, envelope fields, and breaking changes of the note above. It also adds the commands `entry next`, `session show`, `friction add|settle|list|show`, `friction policy [set|clear|history]`, and `checkpoint run|settle|show|list`; the global `--for <instruction>`; `--next-step` and `--next-by` on `entry add|edit|status|workflow|restore` and `fog promote`; the follow-up flags (`--follow-up`, `--follow-up-next`, `--follow-up-by`, `--follow-up-workflow`, `--follow-up-status`) on `log add` and `checkpoint settle`; the threshold flags and `--user-said` on `workspace set`; several IDs on `instructions ack`; and the cadence `every:<N>/<duration>`. Its JSON data changes beyond the note above: `workspace show` and `workspace set` gain `settings` (each threshold `{value, default, last_change}`) and `workspace set` `setting_events`; `instructions ack` gains `acknowledgements`, one per ID, and `INSTRUCTION_NOT_PENDING` lists the IDs in `details.not_pending`; `changes` gains `friction` (`{occurrences, policy_events, settlements}`) and `checkpoints` (`{opened, settled}`); the summary of `session resume`, `session show`, and `show` on a session reference gains `checkpoint` and `pending_friction`. The contract tests pin each command, flag, code, and field, and the details of each new refusal. The breaking changes are the newly required `--next-step` and `--next-by` (and `--user-said` on the new threshold and policy changes), the new refusals, the new order of refusals, a session's first write opening a checkpoint that holds its writes until settled, and a baseline without the every-10 instruction for new workspaces ([decision](../product-decisions.md#run-checkpoints-for-the-agent-and-settle-each-item)).

> Amended on 2026-11-29: review cycle 1 of the tracking-health track made the `CHECKPOINT_PENDING` message several lines, which narrows "`CHECKPOINT_PENDING` lists every way for each pending item" in the note above for text. The message is a header with the count of pending items and a pointer to `ornotes checkpoint show --session <name>` for every way, then one line per pending item with its ID, kind, subject, text cut to its first line, and first settle command (the `friction` item's line also gives `recorded`), then what to do once they are settled and which writes still go through. In text, the refusals `CHECKPOINT_PENDING` and `FRICTION_PENDING` print no detail lines after the message, since the message already lists each item or key. JSON is unchanged: `error.details` keeps every item with `settle` and `alternatives`. `checkpoint list`, `show`, and `changes` label a session's first `cadence` checkpoint as opened on the session's first write, or, in a session from before 0.3.0, on its first write since 0.3.0, in text only; JSON keeps `opened_reason` `cadence` ([decision](../product-decisions.md#run-checkpoints-for-the-agent-and-settle-each-item)).

> Amended on 2026-11-30: with the rename to Orc Notes the CLI is `orcnotes`, and these codes are new: `ENV_VAR_RENAMED`, `DATA_MOVE_FAILED`, `DATA_FOLDERS_CONFLICT`, `LEGACY_INSTALL_FOUND`, and `REFERENCE_SCHEME_RENAMED`. Every envelope, success or error, gains `data_moved`: `{from, to, backup}` on the one command that moved the data folder from before the rename, which also prints one `notice:` line, and `null` otherwise ([decision](../product-decisions.md#rename-or-notes-to-orc-notes), [ADR 0012](0012-rename-to-orc-notes.md)).

> Amended on 2026-11-30: the release track adds the command `orcnotes update`, which hands the update to the Orc Notes app the CLI is inside and returns `{handed_off, from, to}`, and `orcnotes update checks on|off`, which returns `{check_for_updates}`; and two codes, listed before `STALE_SESSIONS`: `UPDATES_OFF`, while update checks are off, and `NOT_BUNDLED_CLI`, for a CLI outside an Orc Notes app. `NO_CHANGE` also refuses `orcnotes update` when the app's last check found nothing newer. All are additions ([decision](../product-decisions.md#release-orc-notes-unsigned-through-our-own-homebrew-tap)).

> Amended on 2026-11-30: the Linux release adds the code `UPDATES_FROM_PACKAGE_MANAGER`, listed after `NOT_BUNDLED_CLI`. On Linux, `orcnotes update` and `orcnotes update checks` refuse with it, and its `details.commands` lists the commands that update the package, in order. On Linux, `NOT_INSTALLED_CLI` from the package's CLI, when another `orcnotes` comes first on `PATH`, gives `details.shadowing`, that `orcnotes`'s full path, and `details.commands`, the commands that remove it, in order. Both are additions ([decision](../product-decisions.md#release-orc-notes-for-arch-linux-through-the-aur), [ADR 0014](0014-linux-release.md)).

Agents parse the `ornotes` CLI's output and branch on its exit codes, so its output is a contract that follows semantic versioning. A breaking change needs the owner's approval and a major version.

## Text

Without `--json`, a command prints short, readable text on standard output. Errors print to standard error as `error: <message>`, followed by any details. Notices, such as a refreshed skill, print to standard error as `notice: <text>`. Due instructions follow the command's output on standard output, after a blank line, under the heading `Instructions due:`, one per line as `- [<layer>, <cadence>] <text> (<id>)`, where the layer is `global`, `harness <name>`, or `workspace`.

## JSON

With the global `--json` flag, standard output is exactly one JSON object, and nothing else is printed:

```json
{"ok": true, "data": {}, "instructions": [], "notices": []}
{"ok": false, "error": {"code": "TRANSITION_NOT_ALLOWED", "message": "...", "details": {}}, "instructions": [], "notices": []}
```

- `data` is the command's result object; each command's fields are pinned by tests.
- `instructions` lists the due instructions as `{"id", "layer", "harness", "cadence", "text"}`, with `harness` null outside the harness layer.
- `notices` lists notice strings.
- `error.code` is a stable upper-snake-case code, `error.message` a readable sentence, and `error.details` an object or null.
- Field names are snake_case. Times are RFC 3339 in UTC with milliseconds. Entry and fog IDs are strings such as `"e12"`.

A usage error that clap reports, such as an unknown flag, prints clap's message to standard error and exits 2. When `--json` is among the arguments, it instead prints the error envelope with code `USAGE`.

## Exit codes

| Code | Meaning |
| --- | --- |
| 0 | Success. |
| 1 | A rule refused the command, what it names doesn't exist, or the database couldn't be read or written. `error.code` says which. |
| 2 | A usage error: an unknown command or flag, or an invalid value such as a malformed cadence. |

## Error codes

The initial codes are `USAGE`, `NOT_IN_WORKSPACE`, `WORKSPACE_NOT_FOUND`, `WORKSPACE_NOT_INITIALISED`, `WORKSPACE_EXISTS`, `INVALID_NAME`, `SESSION_REQUIRED`, `SESSION_NOT_FOUND`, `SESSION_EXISTS`, `SESSION_CLOSED`, `SESSION_OPEN`, `SESSION_NOT_EMPTY`, `WORKFLOW_NOT_FOUND`, `WORKFLOW_EXISTS`, `STATUS_NOT_FOUND`, `STATUS_EXISTS`, `TRANSITION_NOT_ALLOWED`, `TRANSITION_EXISTS`, `TRANSITION_NOT_FOUND`, `ENTRY_NOT_FOUND`, `ENTRY_DELETED`, `ENTRY_NOT_DELETED`, `VERSION_NOT_FOUND`, `LINK_SELF`, `LINK_LOOP`, `LINK_EXISTS`, `LINK_NOT_FOUND`, `FOG_NOT_FOUND`, `FOG_PARENT_HAS_NO_CHILDREN`, `INSTRUCTION_NOT_FOUND`, `INVALID_INPUT`, `INVALID_REFERENCE`, `DATABASE_BUSY`, `DATABASE_TOO_NEW`, `STORAGE`, and `IO`. The CLI's contract test pins the list, so adding a code is reviewed.

## Considered Options

- **JSON lines, one object per item.** Rejected: one envelope carries instructions and notices beside the result, so an agent never misses them.
- **A distinct exit code per kind of refusal.** Rejected: agents branch on `error.code`, which says more than a number.

Accepted on 2026-11-29 ([decision](../product-decisions.md#give-agents-a-cli-and-nothing-else), [track](https://github.com/exaby73/or-notes/issues/3)).
