# Revision 2: rename-orc-notes

- Source status: in_progress
- Target status: in_progress
- Base commit: bd5af803c249deeafb58dc00f0e6938ac685bf1c
- Previous track revision: 1
- New track revision: 2
- Previous spec revision: 1
- New spec revision: 2
- Previous plan revision: 1
- New plan revision: 2
- Revision commit: pending

## Requested change

Bring the spec in line with what the owner's rule-5 approvals and PR #44's reviews A (6107259065) and B (6107274513) changed on this branch. The orchestrator asked for it, approving under standing rule 2: it is review remediation within the approved scope, and the owner's intent is unchanged.

- **Rule-5 approvals, 2026-11-30, relayed by the orchestrator.** The CLI resolves the data move after `NOT_INSTALLED_CLI`. Project skill copies get `rm -r`. An old CLI under asdf's Rust gets `asdf exec cargo uninstall` and `asdf reshim rust`.
- **Review A.** The app moves the data only from an installed release build, and otherwise shows a `blocked` state. It also shows a refusal while resolving the folder, and recovers once the refusal clears. The names check matches any case and binary files, and its line rules allow only the text they match. The allowlist is narrowed. The old-link toast shows once per run, says when a copy fails, and can be reached by a screen reader.
- **Review B.** The move's lock moves to the parent folder, and the new folder is claimed with `create_dir`. The move recovers after an interruption, refuses while the old database is in use or changes, reports a failed undo truthfully, and refuses a symbolic-linked old folder. Only an `ornotes` that OR Notes built is named, with advice that works where it is.

## Proposed artifact changes

- **spec.md (revision 2, status approved):**
  - **FR-004:** the move's design as built:
    - the parent-folder lock;
    - the `create_dir` claim;
    - the in-use refusal through `fcntl(F_GETLK)`;
    - the size and modification-time checks;
    - the in-progress file and recovery after an interruption;
    - the scratch copy, `VACUUM INTO` a temporary name, and a rename into place, replacing "SQLite's online backup API";
    - a truthful failed undo;
    - the symbolic-link refusal.

    It also gains which builds move the data, and the app's `blocked` state.
  - **FR-005:** the app shows `DATA_FOLDERS_CONFLICT` in its `blocked` state.
  - **FR-007:** the toast shows for the first old link in a run, says when Copy new link fails, and is announced with where its action is, in a Notifications landmark.
  - **FR-008:**
    - a binary is named only when OR Notes built it, known by its marker;
    - `cargo uninstall` is advised only when cargo's records list the binary and it isn't a symbolic link;
    - asdf advice, `sudo rm`, or `rm` otherwise;
    - `rm -r` for a project copy.
  - **FR-009:** the refusal order is `ENV_VAR_RENAMED`, `NOT_INSTALLED_CLI`, the data-folder refusals, then `LEGACY_INSTALL_FOUND` with the skill gate.
  - **FR-012:** the check's names, its binary scan, line rules that allow only their match, and the narrowed allowlist.
  - **AC-005, AC-006, AC-008, AC-009:** extended to match.
- **plan.md (revision 2, status approved):**
  - No task, dependency, or commit group changes.
  - Completed tasks get `[x]` and full-SHA commit markers from the execution journal, and Phases 1 to 5 their completion commits.
  - The introduction notes revision 2, and the Approval section records the approvals.
- **learning.md:**
  - The memory block is raised to spec and plan revision 2. The three pattern hashes are unchanged.
  - A Phase 6 section records T6.1, the review fixes, T6.2's bench and PR #41's handling, and the correction to Phase 5's names-check rule.
- **dependency-context.json:** spec and plan revision 2.
- **state.json:** track revision 2. The status stays `in_progress`.

## Affected work and provenance

- Execution `2026-11-29T16-47-40-074Z` is at a quiescent boundary:
  - no worker runs;
  - Phases 1 to 5 are complete;
  - T6.1 and T6.2 are complete at `bace875`;
  - T6.3 (manual verification) and Phase 7 are pending.
- It is superseded. A new execution starts for the revised plan, with the inherited track approval mode and sequential scheduling.
- Every completed task and phase keeps its commit and evidence. The review fixes are already in the tree, and nothing is reverted.

## Review and verification impact

- No Cadre review cycle exists.
- T6.3 and T7.1 are unchanged. The orchestrator will word T6.3 to fit the owner testing only Homebrew releases.
- PR #44's review round 2 covers the head this revision lands on.

## Cascading dependency impact

- No Cadre track depends on `rename-orc-notes`, and it declares none.
- `release-homebrew` and `agent-skills` (PR #41) are named in the spec's dependent-track impact. Neither changes: the names they build on are unchanged.

## Approval

The orchestrator approves this revision under standing rule 2, as remediation of PR #44's reviews A and B within the approved scope. The FR-008 and FR-009 changes carry the owner's rule-5 approvals of 2026-11-30.
