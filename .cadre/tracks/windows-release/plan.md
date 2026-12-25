# Plan: Release Orc Notes for Windows

- Track: `windows-release`
- Spec revision: 2
- Plan revision: 2
- Status: proposed

The track runs on the branch `windows-release`, in its own worktree, and ships as one pull request into `main`. T1.4 follows T1.1, and the branch is pushed once T1.4 is committed, so that `ci-release` can call the scripts. `main` comes into the branch by merge, never rebase. The orchestrator approves each commit group before it is committed, by the digest of its diff.

Rules for every task: write the failing test first, as Given/When/Then with the `gwt-tester` skill and `docs/development/writing-tests.md`; run `orcnotes` and tests only with a temporary `HOME`, `ORCNOTES_DATA_DIR`, and `CLAUDE_CONFIG_DIR`; run only the tests the change affects, one cargo command at a time, plus format, lint, and `scripts/check-names.sh` after `git add`.

## Phase 1: Windows as a released platform

- Phase dependencies: none

### Outcome

A person on Windows installs Orc Notes from one file, and the app, the CLI, and the skill tell them the truth about shortcuts, updates, and Path. The scripts can build, attach, and publish 0.8.0's Windows files, on the owner's PC or a clean GitHub Windows runner, and a release can't be published without all three.

- [x] T1.1 Bring in the preview's source from `origin/transfer/windows-preview-source` as changes of this branch, not a merge: review each file, add the tests that can run off Windows, and leave out what this track replaces. Add `.gitattributes` and check that no committed file changes (FR-002, FR-003). <!-- commit: 9b80089941b910a1390ce9e3e31bdafc9646b76d -->
  - Task dependencies: none
  - Commit group: windows-source
- [x] T1.2 In the core and the CLI: `Delivery::Installer` and its advice, `UPDATES_FROM_INSTALLER`, `NOT_INSTALLED_CLI` on Windows, and the setup prompt, each a function of the delivery passed in; the pinned contract list; and the skill's text (FR-004 to FR-007, FR-015, AC-001). <!-- commit: 039eb237c1b9c0cba968b17eb1eb8e6d125200e3 -->
  - Task dependencies: T1.1
  - Commit group: windows-advice
- [x] T1.3 In the desktop app: the `windows` platform, Ctrl shortcuts and F5, no General group, the Installer row, the CLI found without a shell, and Show in Explorer, with fixtures and layout tests for Windows. Read the Svelte docs through the `svelte` MCP server and run `svelte-autofixer` on every changed component until it reports nothing (FR-008 to FR-011, AC-002, AC-003). <!-- commit: bca83619940a3b89fb3b402fc5b86764800c0d77 -->
  - Task dependencies: T1.2
  - Commit group: windows-app
- [x] T1.4 Release tooling, tested with stand-ins: `build-windows.sh`; `publish-windows.sh`, with the steps it shares with `publish-linux.sh` moved to one file and `publish_linux.rs` passing unchanged; and `publish-release.sh --publish` requiring the Windows files (FR-012 to FR-014, AC-004, AC-005). <!-- commit: be4ff55e743d06ac5fbcdeddb2ceca11907a0fb5 -->
  - Task dependencies: none
  - Commit group: windows-release-scripts
- [x] T1.5 With the `docs-governance` skill: the decision and its Changed notes, ADR 0032 and the notes on older ADRs, and the docs FR-016 names, after an agreement search for Windows, Linux-only, asdf, tray, and package-manager text. Set version 0.8.0. Write the README patch into `.scratch/`, and list what is left to file (FR-001, FR-016 to FR-018). <!-- commit: 45f943890f094c7016294430b5af4c00e2f68b8d -->
  - Task dependencies: T1.2, T1.3, T1.4
  - Commit group: windows-docs-and-version
- [x] T1.6 User Manual Verification <!-- commit: 5dd4a8894819d7430b67679a0813b0b6735b9a1e -->

- Phase completion commit: `5dd4a8894819d7430b67679a0813b0b6735b9a1e`

## Phase 2: Track-level User Manual Verification

### Outcome

Agents verify the track headless, as the owner decided on 2026-12-11: the Windows PC's agent records AC-007 for the pull request's head, `cargo check` for Windows ran on the Mac where a crate allows it (AC-006), and CI's `task check` is green at that head (AC-008). What no agent could check is recorded as not checked.

- [x] T2.1 User Manual Verification <!-- commit: 5dd4a8894819d7430b67679a0813b0b6735b9a1e -->

- Phase completion commit: `5dd4a8894819d7430b67679a0813b0b6735b9a1e`

## Approval

Pending.

<!-- Regular phases declare dependencies explicitly. Regular tasks declare same-phase dependencies explicitly. -->
<!-- Phase User Manual Verification implicitly depends on every sibling task. -->
<!-- Track-level User Manual Verification implicitly depends on every preceding phase. -->
<!-- For a completed task, append a commit marker containing the full hexadecimal SHA. -->

<!-- Commit groups stay within one phase; preserve task evidence and reject cycles after collapsing groups. -->
