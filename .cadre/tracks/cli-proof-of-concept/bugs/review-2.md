# Review Bugs: cli-proof-of-concept @ 2026-11-29

- Review cycle: 2
- Status: approved
- Reviewed commit range: `3c93e7d6ab55bb42dd1e10a8a1a87a088926aa45..73726e64e35bc0121348ee9e32ac604b557d5028`

Cadre's own cycle-2 pass found the three cycle-1 findings resolved and nothing new. The separate pull-request review of PR #4 at `e5a0756` (https://github.com/exaby73/or-notes/pull/4#pullrequestreview-6100090946, `docs/agents/review.md`) then found the five findings below. The orchestrator approved remediating them under the owner's standing rule 2 (review remediation within spec). They are recorded here as this cycle's findings.

## BUG-004: Workflow changes can leave a closed session holding unfinished entries

- Finding ID: `closed-session-stays-done` (reopened: BUG-001 fixed only the entry-level paths)
- Severity: Medium
- Evidence: `crates/ornotes-core/src/workflow.rs`: `set_status` (regroup), `remove_status --move-to`, `merge_status --into`, and `move_rows` (used by `move_entries` and `delete --move-to`) move entries of closed sessions out of the done group without a check.
- Impact: FR-010 and the decision "Organise work into resumable orchestration sessions": a closed session holds no unfinished entries. After such a change, a closed session shows unfinished work that no agent looks at, and `session close` reports it as already closed.
- Reproduction: `init`; start `s1` and `s2`; in `s1` add `e1` in `check`/`done`; `session close s1`; `--session s2 workflow status set check done --group in_progress`; `session list --all` shows `s1 (closed) 1 unfinished`.
- Approved remediation acceptance criteria: after each workflow change and before versions are written, if any affected entry that isn't deleted sits outside the done group in a closed session, the change is refused with `SESSION_CLOSED`, listing those entries in `details`, and rolled back. A core test covers each path (regroup, remove, merge, move-entries, delete); a regroup that keeps the status in the done group still succeeds.
- Human approval: not claimed; orchestrator-approved under standing rule 2 and authorized by the persisted policy-v2 Autonomous mode.

## BUG-005: A separate-git-dir repository's worktrees get different workspaces

- Finding ID: `worktree-separate-git-dir`
- Severity: Low
- Evidence: `crates/ornotes-core/src/detect.rs` (`resolve_git_file`): a `.git` file whose gitdir has no `commondir` returns the checkout folder, while a linked worktree's `commondir` resolves to the git folder itself when it isn't named `.git`.
- Impact: FR-003: every worktree of one repository shares one workspace. With `git init --separate-git-dir` (and a submodule's linked worktrees), the main checkout and its linked worktrees resolve to different keys.
- Reproduction: `git init --separate-git-dir=$R/store.git main`; commit; `git worktree add ../linked`; `ornotes init` in `main`; `ornotes workspace show` in `linked` fails with `WORKSPACE_NOT_INITIALISED`.
- Approved remediation acceptance criteria: a gitdir with no `commondir` is the common git folder: canonicalise it and return its parent when it's named `.git`, otherwise the folder itself, so both forms resolve to one key. A `detect` test covers the separate-git-dir layout with a linked worktree.
- Human approval: not claimed; orchestrator-approved under standing rule 2 and authorized by the persisted policy-v2 Autonomous mode.

## BUG-006: A huge `--since` duration panics

- Finding ID: `since-duration-overflow`
- Severity: Low
- Evidence: `crates/ornotes-core/src/clock.rs`: `Duration::days/hours/minutes` and `now_utc() - duration` panic on overflow.
- Impact: FR-030 and FR-032: the CLI exits 101 with no JSON envelope.
- Reproduction: `ornotes --json changes --since 99999999d` and `--since 9999999999999999d` panic.
- Approved remediation acceptance criteria: build the duration and subtract it with checked arithmetic; an overflow returns the existing `INVALID_INPUT` "isn't a point in time" error with exit 1. Tests cover both reproductions.
- Human approval: not claimed; orchestrator-approved under standing rule 2 and authorized by the persisted policy-v2 Autonomous mode.

## BUG-007: The skill refresh writes through a symlinked skill folder into a repository

- Finding ID: `skill-refresh-symlink`
- Severity: Low
- Evidence: `crates/ornotes/src/skill.rs` (`refresh`, `write`): no `symlink_metadata` check on the skill folder or `SKILL.md`.
- Impact: NFR-006 and the decision to keep data out of repositories: when `~/.claude/skills/ornotes` links to a checkout's `skills/ornotes`, any command rewrites the tracked `SKILL.md` with the version marker.
- Reproduction: `ln -s $REPO/skills/ornotes $CLAUDE_CONFIG_DIR/skills/ornotes`; `ornotes workspace list`; `git -C $REPO status` shows `M skills/ornotes/SKILL.md`.
- Approved remediation acceptance criteria: if the skill folder or `SKILL.md` is a symlink, the refresh doesn't write and adds a notice saying why; `skills install` refuses to write through a symlink with a clear error. Tests cover a symlinked folder and a symlinked file.
- Human approval: not claimed; orchestrator-approved under standing rule 2 and authorized by the persisted policy-v2 Autonomous mode.

## BUG-008: A session test's name promises more than it asserts

- Finding ID: `session-resume-test-name`
- Severity: Low
- Evidence: `crates/ornotes/tests/session.rs`: `then_it_reports_its_unfinished_entries_fog_and_recent_versions` checks only that three arrays exist, in a Given with no entries or fog.
- Impact: `docs/development/writing-tests.md`: each test asserts only what its name says; this one passes even when resume lists nothing.
- Reproduction: read the test.
- Approved remediation acceptance criteria: give the test a Given with an unfinished entry and a fog item, and assert their IDs appear in `data.unfinished`, `data.fog`, and `data.recent`.
- Human approval: not claimed; orchestrator-approved under standing rule 2 and authorized by the persisted policy-v2 Autonomous mode.
