# Incremental Learning: Show where each workspace lives, on every machine

Never overwrite an earlier phase. Each phase begins by reading the learning of every declared dependency phase. A root phase reads the marked Pattern Seed section below. Parallel sibling phases do not assume or consume each other's learning.

<!-- cadre:pattern-seed:start -->
## Pattern Seed

<!-- cadre:memory:start -->
{"schemaVersion":1,"specRevision":1,"planRevision":1,"patterns":[{"path":"patterns/core-invariant-guards.md","sha256":"1ed7607a0d9b093d6b28f9b8899a113d56acf9bb17548465ae78d7b61505468d"}]}
<!-- cadre:memory:end -->

Record every applicable pattern as {"path":"patterns/<slug>.md","sha256":"<SHA-256 of exact approved bytes>"} in the patterns array. Keep the human-readable relevance and constraints below synchronized. An empty array means no existing pattern applies, never missing research.

- Spec revision: 1
- Plan revision: 1

| Pattern | Relevance to this track | Constraints to carry forward |
| --- | --- | --- |
| `patterns/core-invariant-guards.md` | "Every location this machine knows reaches the other machines" is a rule that several paths can break: `init` of either kind, `workspace link`, recording an existing named workspace's folder at `session start` or `resume`, connecting (after each snapshot), and the first write on 0.5.1 of a machine connected before it. | Put the recording in the core and the CLI's shared write path, not in one command, and call it on every path that sets a location. Record in the write's own transaction, after its own operation, so a refused or failed write records nothing. Test each path with Given/When/Then, including that an unconnected machine records nothing. |

The catalogue's actionable-refusals and scope-guards-to-the-change patterns were read and don't apply: the track adds no refusal and no guard over many rows; FR-002 refuses nothing.

### Reference: constraints from `sync-service`

The track declares no Cadre dependency, since `sync-service` is in progress and a dependency would hold this track until it completes. These constraints, read on 2026-12-04, are reference material; reread a source before building on it, and if its hash differs, reassess the constraint and record the change.

| Source | SHA-256 when read |
| --- | --- |
| `.cadre/tracks/sync-service/spec.md` | `fb0d0b75fc25525a9cd161d9e3c16cd54e0814e9fb1848040807c52bcd29f850` |
| `.cadre/tracks/sync-service/learning.md` | `c113e5c2cb2cd1e120141792e4de52bb7b424200a3a884f4c68feaf194c429ae` |

| ID | Constraint |
| --- | --- |
| `relays-without-rules` | The service stores and relays operations and never runs the rules (ADR 0017); it parses every operation with the core's types and refuses an unknown kind, so it must be deployed with `workspace.locate` before any machine sends one. It reads names only from `workspace.create`, `workspace.snapshot`, and a part's `workspace_name`; `workspace.locate` adds nothing it reads. |
| `copies-only-in-phase-3` | Replay writes other machines' operations only into their read-only copies in `sync/machines/<machine>/`, never into the main database (ADR 0019's note of 2026-12-03). A copy stops at an operation it can't apply and starts again only under another version. |
| `snapshot-local-columns` | A snapshot leaves out `repo_root` and `received_at` (`sync::snapshot::LOCAL_COLUMNS`) and replaces a copy's workspace whole, so the location must follow every snapshot in its own operation. |
| `rule-five` | "What belongs to a machine stays on it" (decision of 2026-11-30): FR-010 narrows it for workspace locations alone, recorded in the register. |
<!-- cadre:pattern-seed:end -->

## Phase 1: Locations in the core, the CLI, and sync

### Inputs read

Pending.

### Task observations

Pending.

### Decisions and corrections

Pending.

### Reusable pattern candidates

Pending.

### Phase completion

- Commit: pending
- Human verification: pending

## Phase 2: The Workspaces card

### Inputs read

Pending.

### Task observations

Pending.

### Decisions and corrections

Pending.

### Reusable pattern candidates

Pending.

### Phase completion

- Commit: pending
- Human verification: pending
