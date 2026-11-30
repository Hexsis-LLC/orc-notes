# Revision 3: desktop-app

- Source status: in_progress
- Target status: in_progress
- Base commit: 9dcf2d70e0aa296833d06d85922cfe18fa9fcbd9
- Previous track revision: 2
- New track revision: 3
- Previous spec revision: 2
- New spec revision: 3
- Previous plan revision: 2
- New plan revision: 3
- Revision commit: pending

## Requested change

The owner decided on 2026-11-29, quoted verbatim: "The offline check doesn't need to exist as long as we are just not doing any network requests, which we aren't. That's fine. We don't have to have strict rules that an HTTP library can't be in the dependencies."

Adding Tauri 2 to the workspace puts `reqwest` and `hyper` into `Cargo.lock`, because `tauri` depends on `reqwest` for Android and iOS. That failed the CLI's test that `Cargo.lock` names no HTTP client crate and blocked T1.1. The requirement becomes: OR Notes makes no network requests, updates aside as the register already says; an HTTP library among the dependencies is allowed.

## Proposed artifact changes

- **spec.md (revision 3):**
  - Goal and scope notes revision 3.
  - NFR-001 replaces "the CLI's existing check that `Cargo.lock` names no HTTP client crate still passes" with a statement that an HTTP library may be among the dependencies, network requests stay forbidden, and that test is removed.
  - AC-026 drops "`Cargo.lock` names no HTTP client crate" and keeps the CSP, capability, and ESLint guards, naming `fetch`, `WebSocket`, and `{@html}`.
  - The matching risk now records the owner's decision.
- **plan.md (revision 3):** T1.1 also removes the CLI's `Cargo.lock` HTTP-client test and adds the Changed note to the register's offline-only decision. Completed tasks T1.3 to T1.8 carry their verified commit markers. No task, dependency, or commit group changes.
- **learning.md, dependency-context.json:** spec and plan revision 3; patterns and dependencies unchanged.
- **state.json:** track revision 3; status stays `in_progress`.

## Affected work and provenance

- Execution `2026-11-28T23-43-24-319Z` stops at a quiescent boundary: no worker runs, and T1.1 is blocked on this decision.
- Completed T1.3 (`788517ab64764a5a16309100df4d62fffeba4ef5`), T1.4 to T1.6 (`5ff4e07ab2b82626820f8e36b1edb6b04e5741b1`), T1.7 (`9dcf2d70e0aa296833d06d85922cfe18fa9fcbd9`), and T1.8 (`182adbf9a3f414fb01cf362379389e80f74aca39`) keep their commits and evidence. No completed work is invalidated or reverted.
- The old execution is superseded, and a new one starts for the revised graph with the inherited Autonomous mode and parallel scheduling.

## Review and verification impact

No review cycle exists. Phase barriers are unchanged. AC-026's automated check is now the CSP, capability, and ESLint tests, without a dependency-graph check.

## Cascading dependency impact

No Cadre track depends on `desktop-app`, and it declares none. Track `strict-cli` is unaffected; it doesn't touch `crates/ornotes/tests/nonfunctional.rs`'s HTTP-client test.

## Approval

The orchestrator approves under standing rule 4, because the revision follows the owner's decision of 2026-11-29.
