# Revision 3: release-homebrew

- Source status: in_progress
- Target status: in_progress
- Base commit: 998c3c3909cb6de93f8973504c66db10519f283b
- Previous track revision: 2
- New track revision: 3
- Previous spec revision: 2
- New spec revision: 3
- Previous plan revision: 2
- New plan revision: 3
- Revision commit: pending

## Requested change

The orchestrator's rulings of 2026-11-30, after the Phase 4 report:

1. Move the update hand-off out of the workspace namespace, so it can never be taken for a workspace reference (`orcnotes://app/update`), and prove a workspace named `update` still opens.
2. Restore the agent's once-per-version acknowledgement of a newer release, which revision 2 dropped from FR-011 without saying so: out of scope for 0.3.0, delivered by the agent-skills track (PR #41); the overview describes 0.3.0 truthfully.
3. Make the dry run prove it removes no formula, after the first run's `brew uninstall` autoremoved three orphaned ones.
4. Correct the placeholder source hash in T2.1's handoff with the next Cadre operation.
5. After the dry run's `--version` run of the quarantined CLI put macOS's block message on the owner's screen: the dry run runs nothing from the quarantined install, and `install.md` gives the working macOS 26 steps, including that Open Anyway appears only right after a blocked open of an app that still exists.
6. Review round 1 of PR #50, remediated within the approved scope under standing rule 2: reviews 6108747569 (scripts: M1 to M3 and 7 Low) and 6108749464 (updater: M4, M5, and 4 Low).

## Proposed artifact changes

- **spec.md (revision 3):** Out of scope gains the once-per-version acknowledgement of a newer release, delivered by the agent-skills track. FR-011 names `orcnotes://app/update` (`names::UPDATE_LINK`), says it sits outside the workspace namespace, and points at that out-of-scope item. FR-006 says the dry run uninstalls only its own cask with autoremove off, fails if any formula is gone, and runs nothing from the quarantined install. FR-003 adds that Open Anyway appears only right after a blocked open of an app that still exists. For the review: FR-004 marks only a real release's build and signs the archive in its own step; FR-006 installs from a copy and deletes the cached download, the bundle, and the archive; FR-007 compares the draft's files byte for byte; FR-008 needs the cask `orc-notes` and its release published with its digest listed; FR-009 gives the key only to the signer; FR-010 keeps the install's state in the app, waits a day after a failed check, records the install's check, and shows a progress bar; FR-011 starts an install in an already open Settings and gives `NO_CHANGE` actionable advice; FR-013 scans merges' changes. Additional Information records revision 3; Dependent-track impact names what the agent-skills track delivers. Approval records revision 3.
- **plan.md (revision 3):** no task, dependency, or commit-group change. Phases 2 to 4's tasks get `[x]` and commit markers, and their phases completion commits, exactly as the execution journal records them (short SHAs, which the runtime requires to match). Completed task titles are unchanged, including T3.3's and T3.4's `orcnotes://update`, which the spec now reads as `orcnotes://app/update`.
- **learning.md:** memory block and seed raised to revision 3 (pattern hash unchanged); a Revision 3 section.
- **dependency-context.json:** spec and plan revision 3.
- **state.json:** track revision 3; status stays `in_progress`.
- **T2.1's handoff source hash:** a revise can't promote an execution journal, so the journal keeps its placeholder of zeros for `docs/product-decisions.md`. This record and the learning give the correct value, the file's SHA-256 at T2.1's commit `580ffa9`: 94997bf7b86d8ec6297949f2420d311b58218a1d18c9dc6c11ed7669056c23cf.

## Affected work and provenance

- Execution `2026-11-30T07-09-31-964Z` is at a quiescent boundary: no worker runs; Phases 1 to 4 are complete; Phase 5 is pending the owner's go. If the runtime supersedes it, a new execution starts for the revised plan with track approval mode and sequential scheduling.
- The product changes for rulings 1 to 3 are already committed (`3ab34ce`, `3ef7013`, `998c3c3`) as fixes within the approved scope; ruling 5's are `4aa3e44`, `a111e3b`, and `c0d087e`; the review's are one commit per finding, from `bc033c7` to `bf6fb72`; no completed task is reverted.

## Review and verification impact

- No Cadre review cycle exists. The separate reviews of PR #50 started at `2555fb4`; these commits come on top of it.
- Phase 5 and the track-level verification are unchanged.

## Cascading dependency impact

- No Cadre track depends on `release-homebrew`, and it declares none.
- `agent-skills` (PR #41): its spec should gain the agent's once-per-version acknowledgement of a newer release, reading `latest_release` from `settings.json`; that is the orchestrator's to raise on #41.
- `rename-orc-notes`: none.

## Approval

The orchestrator approves this revision under standing rule 2, carrying its rulings of 2026-11-30.
