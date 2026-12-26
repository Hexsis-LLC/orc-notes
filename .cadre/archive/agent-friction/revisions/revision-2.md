# Revision 2: agent-friction

- Source status: planned
- Target status: planned
- Base commit: 1c4687654134f1e88d5a4fb316a46d9610db74af
- Previous track revision: 1
- New track revision: 2
- Previous spec revision: 1
- New spec revision: 2
- Previous plan revision: 1
- New plan revision: 2
- Revision commit: pending

## Requested change

The owner answered revision 1's six questions on 2026-12-14, choosing the recommended option each time, and the orchestrator relayed the answers: Q1 "Only if it declares", Q2 "Optional flag", Q3 "Yes, refusal prints", Q4 "Confirm with a note", Q5 "Append + say unchanged", Q6 "No, refusal is enough". The orchestrator asked for Q1 to Q5 in this track as FRs, ACs, and plan tasks, with a register entry dated 2026-12-14 quoting each choice, and with the sync body versions and a schema step at the next free number, gated on sync phase 6 (#206) the way the `wake-triggers-deadlines` track is.

## Proposed artifact changes

- `spec.md`: revision 2. FR-009 is rewritten for Q3: the `CONTEXT_CHECK` refusal prints the standing instructions as plain `session check` does and records the print, so `--have-all` answers it next, and it still names `--reload`. New FR-018 and FR-019 (Q2, Q1: `log add --no-promise`, a declared `log add` through an open checkpoint), FR-020 and FR-021 (Q4: `entry next --still-current --note`), FR-022 and FR-023 (Q5: `entry edit --append --human-note-unchanged`), FR-024 (the schema step, expected 13, after #206's 11 and 12), and FR-025 (body versions of `log.add`, `entry.next` v3, `entry.edit` v2). FR-017, NFR-002, NFR-003, and NFR-004 (now the #206 gate) follow. AC-006 is rewritten; AC-013 to AC-016 are new. "Questions for the owner" becomes "Owner's answers of 2026-12-14", linking the register; the mapping table leaves nothing for the owner; new risks cover the shared schema number with `wake-triggers-deadlines` and the desktop app's version views; a Revisions section is added.
- `plan.md`: revision 2. T1.4 now builds FR-009 as revised. A new Phase 3 "The owner's answers of 2026-12-14" (depends on P1 and P2) has T3.1 the #206 gate, T3.2 the schema and snapshot steps, T3.3 `--no-promise` and the checkpoint exemption, T3.4 `--still-current`, T3.5 `--human-note-unchanged`, T3.6 two-machine replay, T3.7 the desktop version views, T3.8 the skill and docs with ADR 0002 and 0019 notes, T3.9 the pull request, and T3.10 its User Manual Verification, each with a fresh commit group. The track-level verification moves to Phase 4 (T4.1). Phase 3 runs on `feat/reduce-agent-friction-p3` from `main`.
- `learning.md`: the memory block's spec and plan revisions are 2, with the same three pattern hashes; the relevance table covers phase 3; a pending Phase 3 section is added.
- `state.json`: track revision 2; status stays `planned`.
- `dependency-context.json`: spec and plan revisions 2; still no dependencies.
- Outside Cadre, committed with this revise: a register entry in `docs/product-decisions.md`, "Take the recommended options for agent friction", accepted on 2026-12-14, with dated notes on the five decisions it changes.

## Affected work and provenance

No execution has started, so no task is complete, no commit is recorded, and nothing is invalidated or superseded. Phase 1 and Phase 2 keep their task IDs and commit groups; only T1.4's text changes.

## Review and verification impact

None: the track has not reached review. Phase 3 adds its own User Manual Verification, and the track-level verification moves to Phase 4 and depends on every preceding phase.

## Cascading dependency impact

No track depends on this one. `sync-service` phases 6 and 7 replay the changed operation kinds and must accept the new body versions once they land (none, as a Cadre dependency). `wake-triggers-deadlines` also expects schema 13 after #206; whichever starts its schema phase later takes the next number (none, as a Cadre dependency).

## Approval

Pending: the orchestrator approves the exact digest on the owner's behalf, relaying the owner's answers of 2026-12-14.
