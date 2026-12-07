# Revision 3: workspace-rename

- Source status: planned
- Target status: planned
- Base commit: 17d7438e3cb35c9130f6c67cf3ada3e8f8f620e4
- Previous track revision: 2
- New track revision: 3
- Previous spec revision: 2
- New spec revision: 3
- Previous plan revision: 2
- New plan revision: 3
- Revision commit: pending

## Requested change

On 2026-12-04 the orchestrator relayed review round 1 of PR #107 at `17d7438e`: 1 High, 4 Medium, and 6 Low findings, all to be fixed in this revision.

- **H1:** replay applies a snapshot only at its own schema (`crates/orcnotes/src/operations/mod.rs`, pinned by `tests/replay.rs`), and a snapshot queued at connect keeps its schema, so schema 8 would strand every schema 7 snapshot for good.
- **M1:** a machine removed and added again sends as a new identity, so the service would refuse its rename and hold every later operation. The orchestrator decided, consistent with workspace-delete's FR-015, that the rename refuses locally for a workspace first shared under an earlier identity on the current service.
- **M2:** a `WORKSPACE_RENAMED` refusal lands in the refusal log with no workspace, because `main.rs` keeps only a workspace `workspace::find` returns.
- **M3:** replay checks no `expect` on `main` or in PR #101; that is `sync-service` T5.1 and T5.2.
- **M4:** T1.4 needs T1.3's command, and T1.3's sync line needs T1.4's operation.
- **L1 to L6:**
  - `workspace_renames` as a history table, with an index on the previous name;
  - AC-003's `init` cases;
  - exact advice for every input;
  - FR-017's wording;
  - consistent column names;
  - three gaps: the copy-name check, one front-end path for former names, and delete's view keys and late renames on the service.

## Proposed artifact changes

- `spec.md` revision 3. Requirements are renumbered from FR-009 on, because two were added:
  - **H1:** the goal and scope gain migration on arrival. FR-016 says exactly what stops and when it recovers, in both directions: migration on arrival for older snapshots in plan phase 1, older operations, newer on older, the service, copy tests across the bump, and the release gate. AC-007 and AC-010 are new. The Dependencies state the gate in place of "no release gate". The Dependent-track impact gains migration on arrival for `sync-service`.
  - **M1:** FR-002 gains the earlier-identity refusal. FR-004 defines it with workspace-delete's `identity:` keys, including connections made before the keys existed. FR-013's claim that the local refusals prevent a service refusal is now true. AC-002 covers it, and `sync-service`'s impact notes T3.2 and T3.3 keeping the keys.
  - **M2:** new FR-009, where the refusal log resolves a former name. AC-005 checks the row and the retro.
  - **M3:** FR-011 records `Expect::WorkspaceRename { workspace: Ref }`, and FR-012 checks no `expect` and drops "moot". The `expect` check and the deleted-workspace outcome move to `sync-service`'s impact, and AC-006 changes to match.
  - **L1:** FR-005 makes `workspace_renames` a history table with `op`, `written_on`, `applied_at`, a `history_trigger`, no `gid`, and an index on `(from_name COLLATE NOCASE)`.
  - **L2:** AC-003 runs `init --name old` in another repository and `init --workspace old` outside any repository.
  - **L3:** FR-008 gives exact advice for each input: `--workspace <new>` outside a repository, the command without `--workspace` inside one, `orcnotes://<new>/…`, `--copy-from <new>`, and `orcnotes workspace link <new>`.
  - **L4:** FR-018 says "before the rename to Orc Notes", and passes the names check.
  - **L5:** the columns are `from_name` and `to_name`, matching the JSON's `from` and `to`. Prose uses "former name", and Former name keeps "old name" on its Avoid list.
  - **L6:**
    - FR-014 drops the copy-name check, recommending that clashes be left to `sync-service` phase 4, symmetric with `init`;
    - FR-018 has every name-taking app command, `resolve_reference` included, answer through the core, with one front-end handler;
    - FR-017 has a delete remove every name's stored view;
    - FR-013 keeps an erased workspace unlisted after a late rename.
- `plan.md` revision 3:
  - T1.2 gains the earlier-identity refusal with the `identity:` keys, the history table, and the refusal log's lookup;
  - T1.3 gains the exact advice, the `init` cases, and the refusal log's row, and leaves the sync line to T1.4;
  - T1.4 depends on T1.3 (M4) and records `Expect::WorkspaceRename` without checking it;
  - a new T1.5 (commit group `snapshot-migration`) builds migration on arrival and inverts the pinned test;
  - T1.6, the docs, adds the release gate to `release.md`;
  - T2.1 sets no name for an erased workspace;
  - T2.2 drops the copy-name check, adds the copy tests across the bump, and removes the release gate;
  - T2.3 adds the re-added machine;
  - T3.1 and T3.2 cover every name-taking command and one front-end handler;
  - phase 1's verification barrier moves from T1.6 to T1.7.
- `learning.md`: counters, pattern relevance and constraints (the earlier identity, exact advice, the copy check removed), the snapshot and ownership constraints, and a review round 1 section.
- `dependency-context.json` and `state.json`: counters.

## Affected work and provenance

None. The track is `planned`, and no execution has started.

## Review and verification impact

Phase 1's manual verification now also checks the release gate. Phase 2's checks that the gate has been removed. No completed work is affected.

## Cascading dependency impact

No track declares a dependency on `workspace-rename`. The Dependent-track impact on `workspace-delete` and `sync-service` grows, as described above, and is wired in by whichever track reaches `main` second, or noted for `sync-service` phases 4 and 5. No other track's artifacts change in this revision.

## Approval

Pending. The orchestrator approves review remediation within the spec under the owner's standing rules, and decided M1 itself.
