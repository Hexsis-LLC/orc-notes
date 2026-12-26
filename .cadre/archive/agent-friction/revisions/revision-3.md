# Revision 3: agent-friction

- Source status: in_progress
- Target status: in_progress
- Base commit: 4ea6a54f4d92819303d0d10269419e1c93f1aa55
- Previous track revision: 2
- New track revision: 3
- Previous spec revision: 2
- New spec revision: 3
- Previous plan revision: 2
- New plan revision: 3
- Revision commit: pending

## Requested change

Round 1 of the review of #233 (phase 3) found M1: `entry next --still-current` treated a confirmation as a repeat whenever no counted log line named the entry, so a pending `next_step_stale` item raised by versions alone (two `entry edit` calls and no line) stayed pending, and the staleness clock didn't restart. FR-021 promises that the command settles a pending `next_step_stale` item, and its repeat clause contradicted that promise. The fix in ef0add26 makes a confirmation a repeat only when no counted line names the entry and its next step isn't stale. The orchestrator asked for a revise so that FR-021 says what the code does, changing only the repeat clause and any acceptance criterion that quotes it. This corrects the spec and leaves the owner's decision unchanged.

## Proposed artifact changes

- `spec.md`: revision 3.
  - FR-021: a `next_step_stale` item raised by versions alone, without drift, settles too. The command is an exact repeat only when there is nothing to confirm: no counted log line names the entry and its next step isn't stale, with no second version since the step last changed or was confirmed.
  - The Revisions section gains a revision 3 line.
  - No acceptance criterion quotes the clause. AC-014's repeat is a re-run straight after a confirmation, which is still a repeat, so it is unchanged.
- `state.json`: track revision 3. The status stays `in_progress`.
- `learning.md`: the memory block's and the seed's spec and plan revisions become 3. The three pattern hashes and the phase history are unchanged.
- `dependency-context.json`: spec and plan revisions 3. There are still no dependencies.
- `plan.md`: revision 3, naming spec revision 3, as Cadre requires a revised spec's plan to. No task, dependency, commit group or check changes. The commit markers of completed tasks T1.1 to T1.8, T2.1 to T2.7 and T3.1 to T3.8, and the completion commits of P1 and P2, are copied from the execution journal's verified evidence.

## Affected work and provenance

- No completed work is invalidated. T3.4 built `--still-current`, and ef0add26 brings it to the revised FR-021.
- Phases 1 and 2 and tasks T3.1 to T3.8 keep their IDs, commit groups and verified commits.
- T3.9 (the pull request) and T3.10 (its User Manual Verification) are still pending.
- The execution `2026-12-13T18-51-35-823Z` (plan revision 2) becomes the track's last execution and is superseded at this boundary, with its node evidence kept. A new execution for plan revision 3 starts after this revision is committed, in the same approval mode (`track`) and scheduling (`sequential`). T3.9 and T3.10 run in that execution.

## Review and verification impact

The track has not reached review. T3.10 verifies FR-021 as revised, including a `next_step_stale` item raised by versions alone. Round 2 of #233's review covers this revision's commit.

## Cascading dependency impact

None. No track depends on `agent-friction`, and the change concerns one command's repeat rule within this track.

## Approval

Pending: the orchestrator approves the exact digest on the owner's behalf, under the owner's standing rules.
