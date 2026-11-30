# Revision 3: rename-orc-notes

- Source status: in_progress
- Target status: in_progress
- Base commit: 6d6146919f40a788e6ac4d56f871ec7639754cfd
- Previous track revision: 2
- New track revision: 3
- Previous spec revision: 2
- New spec revision: 3
- Previous plan revision: 2
- New plan revision: 3
- Revision commit: pending

## Requested change

Record in the spec what PR #44's review round 2 changed. The orchestrator asked for it, approving under standing rule 2: it is review remediation within the approved scope, and the owner's intent is unchanged. The two reviews were 6107775555 (CLI, core, data move) and 6107773963 (app, docs, scripts).

- **The data move as a state machine** (`06c128e`):
  - The orchestrator directed a rebuild after two crash windows:
    - a stale in-progress file made the next run delete the real `orcnotes.db`;
    - torn files from an interrupted copy were kept.
  - Every state shows in the file system alone, and there is one commit point: renaming the fsynced, checked copy to `orcnotes.db`.
  - Before the commit, only temporary names exist, and a successor deletes them.
  - After the commit, nothing is deleted, every step can be repeated safely, and the move finishes or refuses with `DATA_FOLDERS_CONFLICT`.
  - Other files are copied under temporary names and renamed in, recursing into folders that exist.
  - The run that finishes the move reports it.
  - Decisions are made under the lock.
  - A claim failure gets advice about the disk.
  - `waiting` refuses a conflict.
  - A failed put-back says how to set the stranger aside.
- **The release-build mark** (`fabc2dc`, worded in `6d61469`): the app moves data only in a release build marked by `scripts/release/build-macos.sh`, which sets `ORCNOTES_RELEASE_BUILD=1` itself, wherever it runs. The owner dropped GitHub CI on 2026-11-30, so releases are built on the owner's Mac with that script, and no CI variable takes part.
- **`task install`** (`b513dc7`) uses the CLI's removal rules.
- **The names check** (`f8ce138`) also catches camelCase names, names split across a line break, and names in file paths.

## Proposed artifact changes

- **spec.md (revision 3):**
  - **FR-004:**
    - the move's eleven steps around one commit point;
    - what a failure before and after the commit does;
    - crash recovery, with ADR 0012's table;
    - conflicts after the commit, with the advice to keep the new one;
    - two `stat` calls once the move is done.
    - Which builds move it: only a release build marked by `scripts/release/build-macos.sh`, wherever the script runs, running from a bundle. A bundle from a plain `tauri build` never does, and a build that may not move still shows the conflict.
  - **FR-005:** the command that completes the move reports it, including one that finishes a move an interrupted run started.
  - **FR-008:** `task install` refuses by the same rules.
  - **FR-012:** camelCase names, names split across lines, and file paths.
  - **NFR-002:** committed-or-untouched after any crash. The measure now also kills the move at each point.
  - **NFR-003:** at most two `stat` calls, and only `task bench`'s absolute targets: reads under 50 ms, writes under 100 ms. The comparison "within 10% of its 0.3.0 numbers" is dropped. Agents wrote it, not the owner, and the orchestrator removed it on 2026-11-30, so it doesn't gate the rename.
  - **AC-005:**
    - failures before and after the commit;
    - kills at each point;
    - an old binary running after a kill;
    - only a release build marked by `scripts/release/build-macos.sh` moves the folder.
- **plan.md (revision 3):** no task, dependency, or commit group changes. The introduction notes revision 3, and the Approval section records it.
- **learning.md:**
  - The memory block is raised to spec and plan revision 3. The pattern hashes are unchanged.
  - Phase 6 records round 2's fixes and two pattern candidates.
- **dependency-context.json:** spec and plan revision 3.
- **state.json:** track revision 3, status `in_progress`.

## Affected work and provenance

- Execution `2026-11-30T06-17-32-071Z` is at a quiescent boundary:
  - no worker runs;
  - every task before T6.3 is complete;
  - T6.3 and Phase 7 are pending.
- It is superseded. A new execution starts with the inherited track approval mode and sequential scheduling.
- Every completed task and phase keeps its commit and evidence. The fixes are already in the tree, and nothing is reverted.

## Review and verification impact

- No Cadre review cycle exists.
- T6.3 and T7.1 are unchanged.
- PR #44's review round 3 covers the fix commits and the data move's state machine in full.

## Cascading dependency impact

- No Cadre track depends on `rename-orc-notes`, and it declares none.
- `release-homebrew` gains nothing to do: its build script, `scripts/release/build-macos.sh`, now also sets `ORCNOTES_RELEASE_BUILD=1`, which this track added.

## Approval

The orchestrator approves this revision under standing rule 2, as remediation of PR #44's review round 2 within the approved scope.
