# Revision 4: agent-friction

- Source status: in_progress
- Target status: in_progress
- Base commit: 1b9a0c1a3e32315d9397028959783e3d7f757acd
- Previous track revision: 3
- New track revision: 4
- Previous spec revision: 3
- New spec revision: 4
- Previous plan revision: 3
- New plan revision: 4
- Revision commit: pending

## Requested change

#228 (wake-triggers-deadlines phase 2) merged to `main` first, as cffc5a37, with schema 13 and `entry.next` body version 3 for the wake trigger and park reason. The owner's decision `thirteen-now-renumber` applies: phase 3 lands second, so it merged `main` in (5f5f5895) and moved its own numbers. Its schema step is now 14 (3f76d27d), `--still-current` now writes `entry.next` version 4 (e9079cce), and `--still-current` now refuses #228's `--wake-on` and `--reason` (1b9a0c1a). The orchestrator asked for a revise now, before round 2 of #233's review, so the spec matches the code:
- FR-020, FR-024 and NFR-004 move to schema 14 and `entry.next` version 4.
- FR-020 adds `--wake-on` and `--reason` to the flags `--still-current` refuses.
- The learning file's record of the numbers is updated, and a revision note is added.
- Nothing else changes.

## Proposed artifact changes

- `spec.md`: revision 3 becomes 4.
  - FR-020: `--still-current` goes with none of `--next-step`, `--next-by`, `--revisit`, and the park flags `--wake-on` and `--reason` (exit 2).
  - FR-024: the step is schema 14, after #228's 13, by `thirteen-now-renumber`. A workspace's schema 13 snapshot is brought to 14, and one that already carries either column is refused.
  - FR-025: `entry.next` gains `still_current` at version 4, after #228's version 3, and its reader reads both. FR-025 also named the version, so it changes with FR-024; nothing else in it changes.
  - NFR-004: records the numbers taken, schema 14 and `entry.next` version 4.
  - The Revisions section gains a revision 4 line.
  - The risk about the shared schema number and T3.4's plan text, which say 13 and version 3, stay as written. They describe what was expected then.
- `plan.md`: revision 4, naming spec revision 4, as Cadre requires a revised spec's plan to. No task, dependency, commit group, check or commit marker changes.
- `learning.md`: the memory block's and the seed's spec and plan revisions become 4. Phase 3 gains a "Renumber after #228" observation that records the merge, the three renumber commits, and the numbers taken: schema 14, `log.add` 3, `entry.next` 4, `entry.edit` 2. The three pattern hashes and the earlier history are unchanged.
- `state.json`: track revision 4. The status stays `in_progress`.
- `dependency-context.json`: spec and plan revisions 4; still no dependencies.

## Affected work and provenance

- No completed work is invalidated. T3.2 and T3.4 built the step and the body version; the merge and the renumber commits move their numbers.
- Phases 1 and 2 and tasks T3.1 to T3.8 keep their IDs, commit groups and verified commits.
- T3.9 (the pull request) and T3.10 (its User Manual Verification) are still pending.
- The execution `2026-12-14T14-07-34-193Z` (plan revision 3) becomes the track's last execution and is superseded at this boundary, with its node evidence kept. A new execution for plan revision 4 starts after this revision is committed, in the same approval mode (`track`) and scheduling (`sequential`). T3.9 and T3.10 run in that execution.

## Review and verification impact

The track has not reached review. Round 2 of #233's review covers the merge, the renumber commits and this revision's commit. T3.10 verifies schema 14 and `entry.next` version 4.

## Cascading dependency impact

None. No track depends on `agent-friction`. The `wake-triggers-deadlines` track keeps its schema 13 and `entry.next` version 3 unchanged, and this track's reader reads them.

## Approval

Pending: the orchestrator approves the exact digest on the owner's behalf, under the owner's standing rules.
