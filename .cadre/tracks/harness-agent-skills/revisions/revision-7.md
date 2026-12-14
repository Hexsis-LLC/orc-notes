# Revision 7: harness-agent-skills

- Source status: planned
- Target status: planned
- Base commit: 9469cb8cce6f34de572f4600bd6747afdfc7f6bf
- Previous track revision: 6
- New track revision: 7
- Previous spec revision: 6
- New spec revision: 7
- Previous plan revision: 6
- New plan revision: 7
- Revision commit: pending

## Requested change

Round 5, the last round of pull request #229's review, covered the fix commit `2403254..9469cb8`. It found no High or Medium, and two Low findings, both next to revision 6's canonical-path rule. As the review guide says, Lows are fixed in one push with no further round.

- Low 1: FR-025 didn't pin down a `..` in the part of a missing path. With `HOME=/tmp/h`, `CLAUDE_CONFIG_DIR=/tmp/h/missing/../../../Users/<me>/.claude` resolved by text to a path that a prefix check passes, and creating it lands in the real `.claude`. A symbolic link inside `HOME` followed by `..` escaped the same way.
- Low 2: FR-003's merging compared canonical paths without FR-025's rule for missing folders, so with the folders not yet created it could fail or list one folder twice.

## Proposed artifact changes

- `spec.md` (revision 7):
  - FR-025 finds a missing folder's nearest existing parent by dropping trailing components of the path as given, never resolving `..` by text first. It refuses a `..` in the dropped components. One function serves the refusal and FR-003's merging.
  - FR-003 compares entries under FR-025's rules.
- `plan.md` (revision 7):
  - T3.4 adds the escaping missing path and the symbolic link followed by `..`.
  - T2.1 adds the merge cases with no folder created yet.
  - No task ID, dependency, or commit group changes.
- `learning.md`, `dependency-context.json`, `state.json`: revision counters only.

## Affected work and provenance

None. The track is `planned`, with no execution.

## Review and verification impact

No further review round: whoever merges diffs this commit against `9469cb8` and checks it changes only what round 5's two Lows named. A later finding becomes a revise in phase 1 (T1.2).

## Cascading dependency impact

None. No track depends on `harness-agent-skills`, and it declares no Cadre dependency.

## Approval

Pending.
