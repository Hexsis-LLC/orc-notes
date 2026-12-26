# Revision 2: release-arch-linux

- Source status: in_progress
- Target status: in_progress
- Base commit: 31491ded02d605d5a5a2c1069b4d30efefdef511
- Previous track revision: 1
- New track revision: 2
- Previous spec revision: 1
- New spec revision: 2
- Previous plan revision: 1
- New plan revision: 2
- Revision commit: pending

## Requested change

The orchestrator's ruling of 2026-11-30, after review round 1 of #56 (item 5, `crates/orcnotes-core/src/updates.rs:61`), approved under the owner's standing rule 2 (review remediation within spec):

1. FR-006's update commands become the code's: `cd "$(mktemp -d)"`, `git clone --depth 1 https://github.com/Hexsis-LLC/orc-notes.git`, `cd orc-notes/packaging/aur/orc-notes-bin`, then `makepkg -si`. The approved text named an `orc-notes-pkgbuild` clone folder; a new temporary folder lets the advice work again for every release.
2. Phase 8 gains an ordering rule: the release's `packaging/aur/orc-notes-bin/` PKGBUILD and `.SRCINFO` are on `main` before any build whose refusal sends someone to update from there is released or installed.

## Proposed artifact changes

- `spec.md`: Revision 2; FR-006's while-not-on-the-AUR commands replaced as above; one revision line under Approval.
- `plan.md`: Spec and plan revision 2; T8.1 gains the ordering rule; one revision line under Approval. Completed tasks T1.1 to T3.4 carry their commit markers, and Phases 1 to 3 their completion commits, copied from the execution journal.
- `learning.md`: the Pattern Seed's memory block and revision lines move to spec and plan revision 2. The patterns and their hashes are unchanged. The phase history is unchanged.
- `dependency-context.json`: spec and plan revision 2; no dependencies.
- `state.json`: track revision 2.

## Affected work and provenance

- No completed task changes. Phases 1 to 3 keep their tasks, titles, dependencies, commit groups, and commits (`8d20996`, `20cd437`, `ff8e4af`, `279609b`, `503ffd5`, `f72c0cc`). The code already does what revised FR-006 says (`503ffd5`). The review remediation commits on #56 (`f45dbd5`, `0cf4a43`, `dbf4254`, `288cba7`, `2cbde99`) stay outside the plan as remediation.
- Phase 4's window group is committed on the branch (`565a487`) but not yet recorded in Cadre. It is recorded in the new execution for the revised graph.
- The execution `2026-11-30T11-30-53-940Z` is superseded at a quiescent boundary: no node is running, and P4 and P5 are pending.

## Review and verification impact

None. The track isn't in review. The phase manual-verification barriers and the track-level one are unchanged.

## Cascading dependency impact

None. No track depends on `release-arch-linux`, and it declares no dependencies.

## Approval

Approved by the orchestrator on 2026-11-30 under the owner's standing rule 2 (review remediation within spec), relayed in this thread.
