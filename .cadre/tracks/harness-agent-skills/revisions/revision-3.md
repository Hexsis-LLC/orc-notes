# Revision 3: harness-agent-skills

- Source status: planned
- Target status: planned
- Base commit: 18a338518faa7078284a159e37d9beba2f5db025
- Previous track revision: 2
- New track revision: 3
- Previous spec revision: 2
- New spec revision: 3
- Previous plan revision: 2
- New plan revision: 3
- Revision commit: pending

## Requested change

The first review round of pull request #229, under `docs/agents/review.md`, found no High, six Medium, and four Low findings at `65744e2`. Every Medium must be fixed before merge. This revision fixes all six, and the two Lows that sit in the plan:

- M1: FR-002 made Claude Code's folder serve `grok-build`, so with FR-013 no command but `--all` could remove Claude Code's copy alone.
- M2: a copy without Orc Notes' marker, such as one from `npx skills add -g` in `~/.agents/skills/orcnotes/`, counted as outdated, so the upgrade would overwrite it and `skills remove` or Settings would delete it.
- M3: the skill is about 124 KB, and Antigravity inlines 24,000 bytes, reading at most 800 lines or 45 KiB at a time, while Grok Build's TUI inlines 25,000 tokens, so agents there would read part of it and acknowledge it.
- M4: `CODEX_HOME` and `GROK_HOME` from a developer's shell would reach the real folders in tests and in a build that isn't the installed CLI.
- M5: a dev build of the app, with only `ORCNOTES_DATA_DIR` and `CLAUDE_CONFIG_DIR` moved, would write the real `~/.agents/skills/` from Settings.
- M6: AC-010 needed a run with `HOME` equal to the real account home.
- L1: T1.1 merged `main` before its stop check.
- L2: T2.3 changed agent-visible behaviour in a phase whose outcome said none changed, and left out the skill's built-in harness list.

## Proposed artifact changes

- `spec.md` (revision 3):
  - FR-002 narrows "serves" to FR-001's mapping, and Grok Build is only named as a reader of Claude Code's folder (M1).
  - New FR-007 defines Orc Notes' copy by its marker and refuses a foreign copy without touching it; FR-011 and FR-020 refer to it (M2).
  - New FR-044 has the skill tell agents to read it in parts to its marker line (M3).
  - FR-025 also refuses while `CODEX_HOME` or `GROK_HOME` is outside `HOME`, and adds a debug-only `ORCNOTES_TEST_ACCOUNT_HOME` (M4, M6).
  - New FR-034 isolates `task app:dev` (M5).
  - NFR-006 strips `CODEX_HOME` and `GROK_HOME` in the test support and scripts (M4).
  - AC-010 and AC-013 are rewritten, AC-016 and AC-017 added, and the size note in Additional Information names the split that was weighed and left out.
- `plan.md` (revision 3):
  - T1.1 checks before it merges (L1).
  - Phase 2's outcome and T2.3 cover the built-in harnesses and the skill's list (L2).
  - T2.2, T3.3, T3.4, and T3.5 take FR-007, FR-025, and FR-044.
  - Phase 3's check runs AC-016.
  - A new T4.4 makes `task app:dev` and its doc require a temporary `HOME` (FR-034, AC-017), and phase 4's check is renumbered T4.5.
  - No other task ID, dependency, or commit group changes.
- `learning.md`, `dependency-context.json`, `state.json`: revision counters only.

The two documentation Lows (L3, the register's note forms and links; L4, the research note's Grok Build citations) change no track artifact and go in the pull request's docs.

## Affected work and provenance

None. The track is `planned` with no execution.

## Review and verification impact

The next review round checks these fix commits against `65744e2`. Phase 3's verification adds AC-016 and phase 4's adds AC-017.

## Cascading dependency impact

None. No track depends on `harness-agent-skills`, and it declares no Cadre dependency.

## Approval

Pending.
