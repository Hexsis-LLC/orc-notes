# Revision 2: agent-paper-cuts

- Source status: planned
- Target status: planned
- Base commit: a08bc477ff587706aa8d4d1967d312bc6e1fc75d
- Previous track revision: 1
- New track revision: 2
- Previous spec revision: 1
- New spec revision: 2
- Previous plan revision: 1
- New plan revision: 2
- Revision commit: pending

## Requested change

The review of [pull request #416](https://github.com/Hexsis-LLC/orc-notes/pull/416#pullrequestreview-6528534232) found four Medium and three Low faults in revision 1. The orchestrator accepted all seven, gave the answer for each, and asked for a requirement on quoting `--last-words`. Each finding was checked against the code first, and each is right.

## Proposed artifact changes

- **M1** (FR-010, FR-012, AC-010, AC-011): "nothing was changed" is printed only when the command committed nothing. The refusals that commit are listed; `session close` is the only session write among them.
- **M2** (FR-001, AC-001, AC-002, the table): a checklist-only version counts when a log line past the step's mark names the entry. A deadline-only one doesn't need to: it isn't counted as an update of the entry, so `entry_not_updated` still asks about the line. The table has a row for each.
- **M3** (FR-055, FR-056, AC-051, design): a wrong or missing proof advises only `--reload`.
- **M4** (FR-050, AC-050): only reads that refuse `--session` today gain it. The others go on filtering, and a test pins that.
- **L1** (FR-011, AC-010): `CONTEXT_CHECK` is the exception to the one-line repeat.
- **L2** (Additional Information, AC-002, design): named as a known rare case. The fix needs two rules, and older releases would skip the confirmation.
- **L3** (FR-052, AC-051): only what the list prints whole is exempt.
- **New** (FR-058, AC-054): `--last-words` is shown in single quotes everywhere, with the reason.
- `plan.md`: the tests of T1.1, T2.1, T2.2, T6.1, T6.2, and T6.3 follow. No phase, task, dependency, or commit group changes.
- `learning.md`, `dependency-context.json`, `state.json`: revision counters, and the patterns reassessed.

The register's notes for M3 and M4 were corrected in the base commit.

## Affected work and provenance

None. The track is `planned`, with no execution and no completed task.

## Review and verification impact

Agents run every check, as before. The acceptance criteria named above are stricter.

## Cascading dependency impact

None. No track depends on `agent-paper-cuts`, and it declares no Cadre dependency.

## Approval

Pending.
