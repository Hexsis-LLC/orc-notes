# Revision 2: release-deb-rpm

- Source status: in_progress
- Target status: in_progress
- Base commit: 7ed5301449c41ff7031a93a985a908854255cd2e
- Previous track revision: 1
- New track revision: 2
- Previous spec revision: 1
- New spec revision: 2
- Previous plan revision: 1
- New plan revision: 2
- Revision commit: pending

## Requested change

The orchestrator relayed review round 1 of PR #88 at `7ed5301` on 2026-12-02, from two reviewers: 1 High, 2 Medium, and 12 Low findings, to be fixed on the track branch through the plan. One Medium, M1, waits for the owner and isn't part of this revision.

- H1: tests that read the test binary as ELF fail on macOS (Mach-O); gate them to Linux or give them ELF fixtures.
- M2: real RHEL 10 has no `epel-release` in Red Hat's repositories; give it its own commands, and add a sentence to the RHEL-like refusal message saying EPEL and CRB must be enabled.
- L1: count `GLIBC_ABI_*` markers by version and refuse unplaced strong `GLIBC_*` names. L2: the `.rpm` owns `/usr/share/licenses/orc-notes`. L3: `TRY_LINUX_IMAGES` only in a dry run. L4: Fedora Atomic gets the release page. L5 to L8: doc wording and links. L9, L10: two more tests. L11: the container check installs with `apt install`. L12: learning corrections and two doc notes.

## Proposed artifact changes

- `spec.md` revision 2: FR-003 (the `.rpm` owns its licence folder), FR-005 (Fedora Atomic unsupported; `GLIBC_ABI_*` markers and unplaced names), FR-007 (the RHEL-like sentence; Fedora Atomic; `ORCNOTES_TEST_OSTREE_BOOTED`), FR-010 (the advice's own install command; `TRY_LINUX_IMAGES` only in a dry run), FR-011 (RHEL's own commands; Atomic unsupported; `docs/README.md`), NFR-003 (the app's bytes change only by the fixed SvelteKit version), NFR-007 (tests run on the Mac too), AC-006, AC-010, AC-012; Additional Information records the round and the open M1.
- `plan.md` revision 2: Phase 6 gains T6.2 (code findings), T6.3 (doc findings), and T6.4 (a fresh dry run in containers), and the pull-request task becomes T6.5 and its verification T6.6. Completed tasks and phases carry their commit markers.
- `learning.md`: the memory block moves to revision 2 and its seed is reassessed; a review section records the L12 corrections.
- `dependency-context.json`: revisions 2 and 2; its sources and constraints are unchanged.
- `state.json`: track revision 2.

## Affected work and provenance

Phases 1 to 5 and T6.1 are complete and keep their commits. The pending pull-request task, blocked on this review, is renumbered T6.5 and keeps its commit group; its verification becomes T6.6. The superseded execution `2026-12-02T00-04-33-307Z` keeps its evidence, and a new execution runs the revised graph.

## Review and verification impact

The track wasn't ready for review. T6.4 reruns the container check because T6.2 changes the `.rpm` and the check; the qualification record gains a dated section. The orchestrator runs `task check` on the Mac before merging (AC-012).

## Cascading dependency impact

None. `release-arch-linux` (completed) is unaffected; `desktop-layout-linux` and `sync-service` (in progress) don't depend on this track, and the RHEL-like sentence changes only this track's refusal text.

## Approval

The orchestrator approved this revision on 2026-12-02 under the owner's standing approval when it sent the findings ("my approval of any digest is given here under the owner's standing approval").
