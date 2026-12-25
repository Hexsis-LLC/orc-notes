# Plan: Update Orc Notes from the app on Windows

- Track: `windows-updater`
- Spec revision: 1
- Plan revision: 1
- Status: proposed

One branch and one pull request into `main`, which says "Closes #339". Approval mode: `track`. `main` comes in by merge, never rebase.

Rules for every task: write the failing test first, as Given/When/Then per `docs/development/writing-tests.md`; run `orcnotes` and tests only with every personal folder moved to a temporary one; run only the affected tests, one cargo command at a time, plus format, lint, clippy, and `scripts/check-names.sh` after `git add`. No installer runs on the owner's PC.

## Phase 1: Windows updates itself

- Phase dependencies: none

### Outcome

On Windows, Settings and `orcnotes update` check for, download, and install a release, and the installer never leaves half an install.

- [ ] T1.1 The core and the CLI: `Installer` with an updater and its new advice, the setup prompt, `orcnotes update` and `update checks` on Windows, the hand-off with its captured-output test, `UPDATES_FROM_INSTALLER` removed from the contract, and the skill's text (FR-003, FR-009, AC-002).
  - Task dependencies: none
  - Commit group: updater-cli
- [ ] T1.2 The desktop app: the plugin on Windows, the automatic check, the `downloaded` state and Restart, macOS's rows in Settings, and the sidebar's offer. Use the `svelte` MCP server, and run `svelte-autofixer` until it reports nothing (FR-001, FR-002, NFR-002, NFR-004, AC-001).
  - Task dependencies: T1.1
  - Commit group: updater-app
- [ ] T1.3 The installer's hook file, compiled on the owner's PC but not run there, and `try-windows-installer.sh` with an `orcnotes.exe` running, tested with stand-ins (FR-004, FR-008).
  - Task dependencies: none
  - Commit group: updater-installer
- [ ] T1.4 User Manual Verification

- Phase completion commit: pending

## Phase 2: A release carries the update, and it is proven

- Phase dependencies: P1

### Outcome

A release is signed, checked, and published with its Windows update, the docs say so, and a real update has run on a GitHub Windows runner.

- [ ] T2.1 Release tooling, tested with stand-ins: the `windows-x86_64` entry with the pinned `latest.json`, `sign-updates.sh`, `publish-windows.sh`, `publish-release.sh`, `dry-run.sh`, and `release.yml` (FR-005 to FR-007, NFR-001, NFR-003, AC-003, AC-004).
  - Task dependencies: none
  - Commit group: updater-release
- [ ] T2.2 With the `docs-governance` skill: the register, ADR 0032 and the notes on older ADRs, and the docs FR-009 names, after an agreement search. Write the README patch into `.scratch/` (FR-009).
  - Task dependencies: T2.1
  - Commit group: updater-docs
- [ ] T2.3 Prove AC-005 on a GitHub Windows runner from a trial branch, fix what it finds, record the run, and delete the trial branch (AC-005).
  - Task dependencies: T2.1
  - Commit group: updater-proof
- [ ] T2.4 User Manual Verification

- Phase completion commit: pending

## Phase 3: Track-level User Manual Verification

### Outcome

Agents verify the track headless, as the owner decided on 2026-12-11: the runner's record for AC-005, the Windows-only checks from the owner's PC, and CI's `task check` at the pull request's head (AC-006). What no agent could check is recorded as not checked.

- [ ] T3.1 User Manual Verification

- Phase completion commit: pending

## Approval

Pending.

<!-- Regular phases declare dependencies explicitly. Regular tasks declare same-phase dependencies explicitly. -->
<!-- Phase User Manual Verification implicitly depends on every sibling task. -->
<!-- Track-level User Manual Verification implicitly depends on every preceding phase. -->
<!-- For a completed task, append a commit marker containing the full hexadecimal SHA. -->

<!-- Commit groups stay within one phase; preserve task evidence and reject cycles after collapsing groups. -->
