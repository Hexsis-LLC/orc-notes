# Revision 2: retro-findings

- Source status: in_progress
- Target status: in_progress
- Base commit: 11b990b3d0c529809f4855ba13f5342f819e95cd
- Previous track revision: 1
- New track revision: 2
- Previous spec revision: 1
- New spec revision: 2
- Previous plan revision: 1
- New plan revision: 2
- Revision commit: pending

## Requested change

The orchestrator relayed PR #87's first review round (3 High, 13 Medium, 13 Low findings at e5cb183) under the owner's standing approval: fix the findings through the plan, record the deviations from revision 1 in the spec, and correct AC-013's wording. A correction followed: the owner has decided to remove the harness hooks and `session context` and to redesign the context check, so the hook-only findings wait for that later revision, and the owner answered the symbolic-link question (skip a linked instruction file and report it).

## Proposed artifact changes

- `spec.md`: revision 2. FR-018 and FR-025 are revised to match what was built; FR-044 counts `every:<N>` before its first acknowledgement from the session's start or reopen, never a resume or re-arm (H3); FR-083 says a refresh after a committed command prints a notice and the next write's gate refuses; FR-085 records the block's first-line record of how it was added; AC-013's second example is corrected. New FR-101 (install order, H1), FR-103 (the gate ruling for the block, M5), FR-105 (both Codex files, M8), FR-106 (line endings, M9), FR-107 (`blocker_finished` keying, M10), FR-108 (parking settles stale and overdue items, M11), FR-110 (the blocker's name, L1), FR-111 (checklist-only versions, L2), FR-112 (read-only and hard-linked files, L3), FR-114 (locking, L5), FR-115 (the left-out line, L6), and FR-117 (symbolic links, the owner's answer). New AC-025, AC-027, AC-028, AC-030, AC-031, and AC-032.
- `plan.md`: revision 2. Completed tasks and phases carry their commit markers from execution 2026-12-01T20-52-17-014Z. A new Phase 13, "Review round 1 remediation", holds T13.1 to T13.5 and its manual verification, each task in a fresh commit group; the track-level verification becomes Phase 14 (T14.1).
- `learning.md`: the memory block and seed name spec and plan revision 2; phase history unchanged.
- `dependency-context.json`: spec and plan revision 2; no dependencies.
- `state.json`: track revision 2.

## Affected work and provenance

Phases 1 to 12 stay complete with their verified commits; no completed task is invalidated or reverted. The remediation changes code those phases delivered (skills install, hooks, blocks, instruction cadences, checkpoints, `session context`, the harness binding) by additive commits in Phase 13. The pending track-level verification moves from Phase 13 to Phase 14 unchanged. Execution 2026-12-01T20-52-17-014Z is superseded; a new execution starts for the revised graph with the same modes (track approval, sequential).

## Review and verification impact

The track wasn't ready for review; Phase 13 ends with its own manual verification, and Phase 14's track-level verification, including the real compacted Claude Code and Codex sessions (AC-022), still needs the orchestrator or the owner.

## Cascading dependency impact

No track depends on `retro-findings`. `sync-service` phase 3, `agent-skills` (PR #41), and the desktop app's #40 keep the impact the spec already names: reseed-only.

## Recovery evidence

- Previous execution graph: d097efb1ec14b8a4678d6e4ed5b56f7572224bc362cffb2a75fc795a25c1b785
- Previous execution plan commit: edc4830ebe23c3297c6bc817014f9be5fc14400b

## Approval

Approved by the orchestrator under the owner's standing approval, as relayed on 2026-12-02 ("my approval of any digest is given here under the owner's standing approval, so report the digest and carry on").
