# Revision 2: desktop-app

- Source status: planned
- Target status: planned
- Base commit: b5c2f8d7e5c18aca6a8e4c2003af145024eb1255
- Previous track revision: 1
- New track revision: 2
- Previous spec revision: 1
- New spec revision: 2
- Previous plan revision: 1
- New plan revision: 2
- Revision commit: pending

## Requested change

Fold in the owner's decisions of 2026-11-29 made after the plan was approved, as relayed by the orchestrator:

1. **Human notes:** in Waiting on you and entry detail, an entry's human note is the main content and the agent's notes sit behind a collapsed "Agent notes" section; the app reads notes through its own read commands; opening `ornotes://<ws>/entry/<e>/human-note` shows the note. The CLI side lands in track `strict-cli` (#26).
2. **Dismissed fog:** the map hides dismissed fog by default, behind a toggle. The app is for people, so experience comes first there, while the CLI shows agents everything.
3. **A local run command,** `task app:dev`: one documented command that works on a fresh machine through asdf and opens the owner's real database read-only, available by the end of Phase 4 at the latest and documented in `docs/development/`.
4. **The design brief:** Phase 4's visual design follows the owner's pick among three prototype treatments (https://glasspage.ai/p/rdvg2g5pc5kd5zexfek4); every UI task loads `impeccable` and follows its design rules and craft floor but not its direction interview; alignment is pedantic (one spacing scale, shared edges and baselines, aligned columns, tabular numerals); fonts are bundled.
5. **Session log:** whether the app shows it is an open owner question, asked at the design pause; out of scope until then.
6. **Instructions in the app, read-only:** a machine-level Instructions screen (global, and harness instructions grouped by harness) and a workspace Instructions tab (the workspace's instructions and the generated workflow reference), each instruction with text, cadence, ID, and copy link. Read-only; pending acknowledgement is a follow-up after `strict-cli`. A Phase 1 docs task records the register entry "Show instructions in the desktop app, read-only" (accepted 2026-11-29) and updates the overview's desktop section.
8. **Register entries (orchestrator, under docs-governance):** T1.8 records three owner decisions accepted on 2026-11-29: "Show instructions in the desktop app, read-only", "Keep the desktop app live, with a manual refresh", and "Design the desktop app functionally, with strict alignment", and updates the overview's desktop section for all three.
7. **Manual refresh:** live updates stay required; a toolbar refresh button and `Cmd+R` re-read everything the current view shows, with brief, quiet feedback, and never replace live updates.

## Proposed artifact changes

- **spec.md (revision 2):**
  - Goal and scope lists the seven changes and the dependency on `strict-cli`.
  - FR-006, FR-010, FR-012, FR-014, FR-015, FR-016, FR-017, FR-019, and FR-022 are amended.
  - New FR-023 to FR-025 cover human notes, FR-026 dismissed fog, FR-027 the manual refresh, and FR-028 to FR-030 instructions and the instruction reference.
  - NFR-001, NFR-002, and NFR-003 are amended. New NFR-012 is the design brief and NFR-013 is `task app:dev`.
  - AC-006 and AC-030 are amended, and AC-031 to AC-041 are new.
  - Dependencies add `strict-cli` as a code dependency (not a declared Cadre one), record that the asdf tooling merged, and renumber this track's ADRs to 0007 to 0009, because `strict-cli` writes 0005 and 0006.
  - Additional Information adds the three register entries and three risks. Dependent-track impact adds the pending-acknowledgement follow-up. Out of scope adds the session log, `strict-cli`'s events and reasons, pending acknowledgements, and instruction writes.
- **plan.md (revision 2):**
  - Phase 1: T1.1 merges rather than rebases and adds `task app:dev`. T1.4 to T1.6 become ADRs 0007 to 0009, and T1.6 adds the human-note route and the instruction reference form. T1.7 covers the new contract reads and `task app:dev`. New T1.8 records three register entries (instructions read-only, live with a manual refresh, functional design with strict alignment) and updates the overview. The barrier becomes T1.9.
  - Phase 2: new T2.1 merges `main` after `strict-cli` and reconciles the contract, and every other Phase 2 task depends on it. The read-only open becomes T2.2 and overview reads T2.3 (adding open fog counts). New T2.4 adds human-note reads and new T2.5 adds instruction reads, the instruction reference, and `ornotes link instruction`. Skill-core becomes T2.6, keeping `strict-cli`'s skill gate. The barrier becomes T2.7.
  - Phase 3: T3.1 adds the human-note, instruction, and workflow-reference commands and fog resolutions. T3.2 to T3.4 follow ADRs 0007 to 0009, and T3.4 adds the human-note and instruction routes. T3.5 adds a Refresh menu item (`Cmd+R`). Manual verification includes AC-041.
  - Phase 4: it starts after the design pick. T4.1 follows the pick with bundled fonts, alignment rules, and an Instructions navigation item. T4.2 adds the `refresh` event. T4.5 adds the dismissed-fog view preference and the Instructions tab's place. New T4.6 builds the manual refresh. The first look becomes T4.7 and asks the session-log question. The barrier becomes T4.8 and waits for Phase 3 to be integrated, so `task app:dev` works on the real database.
  - Phase 6 adds dismissed fog and its toggle (T6.1 to T6.3).
  - Phase 7: T7.2 adds the shared notes component, the human-note route, and the fog toggle; T7.3 adds note versions and diffs; T7.5 leads with human notes and depends on T7.2.
  - Phase 8 is renamed "About, settings, and instructions": T8.2's confirmation mentions the strict CLI, new T8.3 builds the Instructions screen and T8.4 the workspace tab, and the barrier becomes T8.5.
  - Phases 9 and 10 cover the new views and checks.
  - A rule for every phase loads `impeccable` for UI work.
- **learning.md:** the Pattern Seed moves to spec and plan revision 2. The unchanged `core-invariant-guards` pattern (same SHA-256) now names T2.6, T2.2, and T2.5.
- **dependency-context.json:** spec and plan revision 2. Still no track dependencies, with the same graph hash.
- **state.json:** track revision 2; status stays `planned`.

## Affected work and provenance

No task has started: the track is `planned`, with no execution, no completed task, and no commit marker. No work is invalidated, superseded, or reverted. Pending tasks in Phases 1, 2, 4, and 8 are renumbered with their dependency references.

## Review and verification impact

No review cycle exists. Every phase keeps its derived User Manual Verification barrier. Phase 4's barrier also waits for Phase 3 to be integrated (NFR-013), and the first look (T4.7) adds the session-log question. The track-level verification (Phase 10, AC-030) adds human notes, dismissed fog, instructions, the manual refresh, alignment, and `task app:dev`.

## Cascading dependency impact

- No Cadre track depends on `desktop-app`, and it declares no Cadre track dependency, so no track needs a reseed or a change.
- Track `strict-cli` is unchanged. Its spec already names this track as the one that shows human notes and dismissed fog to people. This track renumbers its own ADRs to avoid `strict-cli`'s 0005 and 0006. Both tracks add an Amended note to ADR 0003, which may need a trivial merge.

## Approval

Pending the orchestrator's approval under the owner's standing rules.
