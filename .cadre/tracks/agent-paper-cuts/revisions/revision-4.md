# Revision 4: agent-paper-cuts

- Source status: in_progress
- Target status: in_progress
- Base commit: 9f9711c01dcd5a954b8cf7199c27e9f8553aad94
- Previous track revision: 3
- New track revision: 4
- Previous spec revision: 3
- New spec revision: 4
- Previous plan revision: 3
- New plan revision: 4
- Revision commit: pending

## Requested change

Both rounds of the review of [pull request #417](https://github.com/Hexsis-LLC/orc-notes/pull/417) bear on FR-003. Round 1 found that a delayed question was lost when `blocker_finished` took its place, and the fix gave the question a rule of its own. Round 2 found that the spec and the design don't state that rule. The orchestrator accepted both and asked for the rule to be recorded, and nothing else.

## Proposed artifact changes

- **FR-003** and the checkpoint paragraph of `design.md`: the checkpoint after one that raised `blocker_finished` for the entry instead asks about every line past both the step's mark and the last checkpoint that asked.
- **AC-002**: its list of events gains "finish a blocker".
- `plan.md`: revision counters, and the commits of phase 1's completed work. No phase, task, dependency, or commit group changes.
- `learning.md`, `dependency-context.json`, `state.json`: revision counters, and the patterns reassessed.

## Affected work and provenance

Phase 1 is complete and built this rule already, so no work is redone or reverted. The open execution is superseded with its records unchanged, and phase 2 starts in a new one with the same modes.

## Review and verification impact

None. The tests for this rule are in the pull request, and every later check stays as planned.

## Cascading dependency impact

None. No track depends on `agent-paper-cuts`, and it declares no Cadre dependency.

## Approval

Pending.
