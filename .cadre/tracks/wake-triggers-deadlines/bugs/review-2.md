# Review Bugs: wake-triggers-deadlines @ 2026-12-16

- Review cycle: 2
- Status: approved
- Reviewed commit range: `37f4fa8ff949191d16321eab9519ddc4438f8d2a..a9de926dad4488506e3614d1bd717edbd4491711`

The review covered the whole delivered track against spec revision 2, read at `1c40e3c9`. That commit adds only Cadre bookkeeping after the execution's head, `a9de926d`, and `main` at `0c514734` has the same product tree. The track's product code arrived through PRs #221, #228, #236, #241, #244 and #250, from `bd0a3c45`. The review read:

- parks, wake triggers and their end rules;
- deadlines and the deadline items;
- the retro's overdue time;
- `orcnotes waiting`;
- the sync bodies and replay;
- the schema 13 and 14 steps;
- the app's views and its read-only boundary;
- the skill and docs.

It re-checked both cycle-1 bugs:

- **BUG-001's trigger and revisit cut is fixed.** `retro::overdue_time` (`crates/orcnotes-core/src/retro.rs:628-729`) now judges each piece of a version's span with `park::ParkTimes::is_parked_at` and `counts_from_at`. Probes agreed with `staleness::list_overdue` when the trigger finished first, when the revisit time passed first, when the trigger was deleted, and when the trigger was reopened after its finish.
- **BUG-002 is fixed.** `deadlineNow` and `parkedNow` (`apps/desktop/src/lib/format/time.ts:98-123`) read `deadline_near_at`, which the core gives (`crates/orcnotes-core/src/deadline.rs:162-176`), and the revisit time, against the app's 30-second clock. The fake-timer tests pin both, with no new command or permission.

A probe ran headless against the core, as a temporary test file using temporary `HOME`, `ORCNOTES_DATA_DIR` and `CLAUDE_CONFIG_DIR`, and was removed afterwards. It found one bug, Low.

## BUG-001: the retro restarts an entry's overdue count at versions that aren't a check

- Finding ID: `retro-counts-non-check-versions`
- Severity: Low
- Evidence:
  - `retro::overdue_time` (`crates/orcnotes-core/src/retro.rs:689` and `:710`) counts each version's staleness rule from the version's own time (`from`), as if every version restarted the entry's last check.
  - The live rule counts from `entries.checked_at` (`staleness.rs`, `checkpoint.rs`'s `EntryFacts::kind`). Only `version::write_entry_version` restarts it (`crates/orcnotes-core/src/version.rs:286-300`).
  - This track adds two writes that record a version without a check:
    - `entry deadline set` and `entry deadline clear`: `deadline::write`, `crates/orcnotes-core/src/deadline.rs:297-318`, calls `write_version_with`. Phase 3's learning records this as intended: "A deadline write records a version but doesn't restart the last check."
    - `entry unlink --blocked-by <trigger>`: `link::unlink`, `crates/orcnotes-core/src/link.rs:433-437` and `:448`. It clears the trigger with `park::clear_trigger`, which ends a trigger-only park, and records `["blocked_by","wake_on","park_reason"]` with `write_version_with`.
- Impact: FR-010 extends the parked rule to "the retro's overdue time", and BUG-001 of cycle 1 holds the retro to what the session was held to.
  - **After an unlink**, the entry is overdue at once whenever its last check is older than its rule. `ENTRIES_OVERDUE` then refuses the session's other writes. Its retro reports no overdue time, and doesn't list the entry as still overdue, until a full rule has passed since the unlink.
  - **After a deadline write** on an entry that isn't overdue yet, the retro counts the rule from the deadline write. It misses the span from the last check plus the rule up to that point.
  - Each such write hides at most one rule's length.
- Reproduction (core, temporary data, `doing` checked within 1h):
  - Unlink: add e1 and e2 in `doing`. Park e1 on e2 with `entry::set_next_step_with` and `ParkGiven { wake_on: e2, reason }`, with no revisit time. Move e1's versions and `checked_at` three hours back. Run `link::unlink(e1, BlockedBy, e2, reason)`, and move that version 30 minutes back. `staleness::list_overdue` lists e1 overdue by 7200s, while `retro::report(..).overdue` gives `total_secs` 0 and no ongoing e1.
  - Deadline: add e1 in `doing`, and move its versions and `checked_at` 90 minutes back. Run `deadline::set(e1, "3d")`, and move that version 40 minutes back. `list_overdue` lists e1 overdue by 1800s, while the retro's `total_secs` is 0 and no e1 is ongoing.
- Approved remediation acceptance criteria:
  - The retro's overdue time counts each version's rule from the entry's last check as it stood after that version. A version written by `write_version_with` that isn't a check keeps the previous check's time:
    - a deadline write;
    - a link write, the unlink that clears a trigger included.
  - The park rule is unchanged: `ParkTimes::is_parked_at` and `counts_from_at` take that check time in place of the version's time, so no retro span is counted while parked.
  - How the retro tells such a version from a check is the implementer's choice. Examples are the version's `changed` fields, as `checkpoint.rs` already reads `["deadline_at"]` and `["checklist"]`, or a stored per-version fact. A schema change needs an ADR note.
  - Given/When/Then tests in `crates/orcnotes-core/tests/retro.rs`, written first and seen failing, cover both reproductions. Each test's overdue time and its ongoing flag agree with `staleness::list_overdue`.
  - The existing retro and park tests still pass, Phase 7's `parked_on_another_with_a_revisit_time` ones included.
- Human approval: the orchestrator approves this remediation on the owner's behalf under the owner's standing rules, by naming this proposal's digest in its reply to this review's findings.
