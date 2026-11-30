# Incremental Learning: Sync the owner's machines through a self-hosted service

Never overwrite an earlier phase. Each phase begins by reading the learning of every declared dependency phase. A root phase reads the marked Pattern Seed section below. Parallel sibling phases do not assume or consume each other's learning.

<!-- cadre:pattern-seed:start -->
## Pattern Seed

<!-- cadre:memory:start -->
{"schemaVersion":1,"specRevision":1,"planRevision":1,"patterns":[{"path":"patterns/actionable-refusals.md","sha256":"25492e7b8588c3941d78d1c30646b131978fecbd1fcced38839bb3e045f5b6e6"},{"path":"patterns/core-invariant-guards.md","sha256":"7a71457e731df41da27d66271132227620b0f542b8c36d2a9527618e0ead79e2"},{"path":"patterns/scope-guards-to-the-change.md","sha256":"cc2c8f4eb6a50fcdf79bd9b59d140545563c8a26562f94bbf2d8e65820bb5db3"}]}
<!-- cadre:memory:end -->

Record every applicable pattern as {"path":"patterns/<slug>.md","sha256":"<SHA-256 of exact approved bytes>"} in the patterns array. Keep the human-readable relevance and constraints below synchronized. An empty array means no existing pattern applies, never missing research.

- Spec revision: 1
- Plan revision: 1

| Pattern | Relevance to this track | Constraints to carry forward |
| --- | --- | --- |
| `patterns/actionable-refusals.md` | Phase 1's service refuses to start over its settings, and phases 2 to 5 add CLI refusals: `SYNC_URL_NOT_HTTPS`, `SYNC_TOKEN_INVALID`, `SYNC_SERVICE_UNREACHABLE`, `SYNC_ALREADY_CONNECTED`, `SYNC_MACHINE_REMOVED`, `WORKSPACE_NOT_LINKED`, `MACHINE_UNKNOWN`, `SESSION_ON_OTHER_MACHINE`, `SYNC_CONFLICT_PENDING`, and `SYNC_UPDATE_REQUIRED`. | Name the exact variable or command to run from where the agent or person stands, in backticks; the service's start-up refusals name the variable and a valid value, and the data folder's the `chown` that fixes it. Never let a refusal block the command that clears it: `sync settle`, `sync disconnect`, and `sync connect` must run while `SYNC_CONFLICT_PENDING` or `SYNC_MACHINE_REMOVED` holds writes, and ADR 0006's exemption list gains them. Prove the CLI advice with a test that runs it and retries. |
| `patterns/core-invariant-guards.md` | Phases 4 and 5 re-run the core's rules on replay; every write path, including workflow-level and bulk operations, must check the same rules when an operation is applied as when it was written. | Put replay's checks in the core, inside the replay's transaction, after the change and before its versions, so a conflicting operation rolls back and leaves no version. Cover every path that changes the guarded fields, including `move-entries`, regroup, merge, and status removal. |
| `patterns/scope-guards-to-the-change.md` | Replay must check again only what an operation changes, and holds are judged once by the writer: a rule older data already broke, or a hold on another machine, must not turn a replayed write into a conflict. | Compare before and after for derived properties such as the path to done; check only the rows the operation moved; let settle commands skip the hold they clear; scope persisted conflict rows to the operations they hold together. |

The patterns came from the CLI's tracks. Phase 1 builds a separate service with no core rules, so only `actionable-refusals` applies there, to the service's own start-up refusals and error codes.
<!-- cadre:pattern-seed:end -->
