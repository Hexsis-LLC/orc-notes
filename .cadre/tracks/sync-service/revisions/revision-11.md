# Revision 11: sync-service

- Source status: in_progress
- Target status: in_progress
- Base commit: 26fa6a1b3dbeb7010ad3c94487e359da6fdc01ce
- Previous track revision: 10
- New track revision: 11
- Previous spec revision: 8
- New spec revision: 9
- Previous plan revision: 10
- New plan revision: 11
- Revision commit: pending

## Requested change

The orchestrator forwarded the round-1 reviews of PR #206 (3 Medium, 4 Low, all in the spec and docs) and asked for a revise that fixes them, under the owner's standing rules, with no owner decision changed. The register stays as it is on decision 2 ("Build merging now") and on `--abandon-unsent` being the orchestrator's rule. The reviews of PRs #209 to #212 asked for the spec to stay consistent with their code fixes.

1. **FR-050 (#206 M1):** a 0.6.0 machine that owns a workspace another machine links keeps no undo log, so after it upgrades it can't rewind its own writes beneath the other's. Of the two fixes offered, this revision refuses `workspace link` and `workspace merge` with `MACHINE_UPDATE_REQUIRED` unless the owning machine and every linking machine report 0.7.0 or later. The service already holds each machine's version (FR-008), the refusal comes before anything is written, and a test can follow it. Rebuilding each linked workspace by replay on upgrade would need every operation since its snapshot, a whole-workspace replay at upgrade time, and would still leave the 0.6.0 machine's writes diverging until then. AC-020 tests it.
2. **FR-041 (#206 M2, #209 H1):** it covered only a linked workspace another machine first shared. It now covers the machine that first shared it too: `SYNC_LINKED_UNSENT` for any linked workspace, no snapshot of a linked workspace on the same service, links recorded again under the new identity, each workspace keeping its owning machine, and a snapshot of a workspace linked on the machine it reaches applying as nothing. On another service, only the owning machine shares a linked workspace as a snapshot; a linking machine waits for it. AC-036 follows.
3. **FR-038 with ADR 0028 (#206 M3, #210 M2):** the catch-up commits in transactions of at most 50 arrivals, ending early before an operation for a copy, so a catch-up that runs out of budget keeps what it applied; a budget that ends after the service answered starts no 30-second skip. AC-018 pins it.
4. **Lows (#206):** the operations that decide the set of linking machines are named as links, merges, and unlinks in FR-040, FR-045, and T7.3; FR-037 and AC-032 add **Merge** and **Fork** to the glossary in phase 7, as the plan does; NFR-004 states its limits.
5. **Consistency with the code fixes:** FR-019 keeps a split own write whole and numbers it at its last part on every machine (#210 H1, #212 M2), turns a rewind the undo log can't make into a sync conflict (#210 M1), stamps arrivals strictly in order (#211 L1), and labels versions in `entry history` only in linked workspaces (#211 M1); FR-020 holds writes naming a session whose start a conflict holds, checked in the one function every session write shares (#212 H2, M1); FR-039 adds `MACHINE_UPDATE_REQUIRED` and `WORKSPACE_EXISTS` for a same-named workspace (#209 M3); FR-040 drops machines the service no longer lists from the links (#209 L4); and the undo log is recorded by temporary triggers rather than the session extension (#210 L1).

## Proposed artifact changes

- `spec.md`: spec revision 9. FR-019, FR-020, FR-037, FR-038, FR-039, FR-040, FR-041, FR-045, FR-050, NFR-004, AC-018, AC-020, AC-032, AC-036, the phase 6 and 7 risk on the undo log, and one Approval line.
- `plan.md`: plan revision 11 against spec revision 9. T6.1 to T6.6 are marked done with their commits from the execution journal, their text unchanged. T6.7, T7.3, and T7.4 gain the changes above. One Approval line. The graph is unchanged.
- `learning.md`: the Pattern Seed moves to spec revision 9 and plan revision 11, with a reassessment line; the patterns and their hashes are unchanged.
- `dependency-context.json`: spec revision 9 and plan revision 11.
- `state.json`: track revision 11.
- **The execution:** execution `2026-12-12T12-29-34-186Z` is superseded at the quiescent boundary after T6.6, its node evidence unchanged.

## Affected work and provenance

- **Completed tasks:** T6.1 to T6.6 keep their text, dependencies, commit groups, and commits, which they carry from the execution journal. The review fixes for PRs #208 to #212 are fix commits on those PRs' branches, under the commit groups of T6.2 to T6.6, and change no completed task's recorded commit. T6.4's text still says "one transaction per catch-up"; FR-019 governs.
- **Pending:** T6.7 to T6.10 and phases 7 and 8 keep their IDs, dependencies, and commit groups; none had started. `MACHINE_UPDATE_REQUIRED` for `workspace link` is built in T6.7 rather than as a fix to PR #209: phases 6 and 7 ship together as 0.7.0, so no release has a link without it.
- **The next execution** keeps the modes: phase approval and sequential scheduling.

## Review and verification impact

None to readiness: the track isn't in review. T6.10 and phase 8 check the new rules headless, with the other checks.

## Cascading dependency impact

None in Cadre: no track depends on `sync-service`, and it declares no dependencies.

## Approval

Pending. The orchestrator approves this revision's exact proposal under the owner's standing rules.
