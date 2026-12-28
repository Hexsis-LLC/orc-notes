# Revision 3: agent-paper-cuts

- Source status: planned
- Target status: planned
- Base commit: 420c07e30740807e5e35028eb91742b9020fe469
- Previous track revision: 2
- New track revision: 3
- Previous spec revision: 2
- New spec revision: 3
- Previous plan revision: 2
- New plan revision: 3
- Revision commit: pending

## Requested change

Round 2 of the review of [pull request #416](https://github.com/Hexsis-LLC/orc-notes/pull/416#pullrequestreview-6528795612) found three Low faults in the text revision 2 added. The orchestrator accepted all three and gave the answer for each.

## Proposed artifact changes

- **Low 1** (Additional Information, the clock set back): once the clock has caught up, a new step settles the item, not a confirmation.
- **Low 2** (FR-056, AC-051): a repeated `CONTEXT_CHECK` refusal offers `--have-all` with the proof and `--reload`, and doesn't name `--missing`. The plain `session check` and the first refusal go on offering it.
- **Low 3** (the table's deadline row): the question comes one checkpoint later when the step was fresh. The other rows revisions 1 and 2 added or changed were checked for the same slip and have none.
- `plan.md`, `learning.md`, `dependency-context.json`, `state.json`: revision counters. No phase, task, dependency, or commit group changes, and `design.md` stays as it is.

## Affected work and provenance

None. The track is `planned`, with no execution and no completed task.

## Review and verification impact

AC-051 gains one case. Agents run every check, as before.

## Cascading dependency impact

None. No track depends on `agent-paper-cuts`, and it declares no Cadre dependency.

## Approval

Pending.
