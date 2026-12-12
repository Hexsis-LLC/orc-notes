# Incremental Learning: Session overview and registered harnesses

Never overwrite an earlier phase. Each phase begins by reading the learning of every declared dependency phase. A root phase reads the marked Pattern Seed section below. Parallel sibling phases do not assume or consume each other's learning.

<!-- cadre:pattern-seed:start -->
## Pattern Seed

<!-- cadre:memory:start -->
{"schemaVersion":1,"specRevision":1,"planRevision":1,"patterns":[{"path":"patterns/actionable-refusals.md","sha256":"4800e090b4116ccb21e0422830a3fb237203c38ec528437347c90e99b952b9b9"},{"path":"patterns/core-invariant-guards.md","sha256":"1ed7607a0d9b093d6b28f9b8899a113d56acf9bb17548465ae78d7b61505468d"}]}
<!-- cadre:memory:end -->

Record every applicable pattern as {"path":"patterns/<slug>.md","sha256":"<SHA-256 of exact approved bytes>"} in the patterns array. Keep the human-readable relevance and constraints below synchronized. An empty array means no existing pattern applies, never missing research.

- Spec revision: 1
- Plan revision: 1

| Pattern | Relevance to this track | Constraints to carry forward |
| --- | --- | --- |
| `patterns/actionable-refusals.md` | New and changed refusals: `HARNESS_REQUIRED`, `HARNESS_UNKNOWN`'s new advice, `HARNESS_EXISTS`, and every message that names `orcnotes session resume`. | Each advice is an exact backticked command an agent can run as written: `orcnotes session resume <name> --harness <recorded>` and `orcnotes harness add <id> --name <display name>`. A test extracts each advice and runs it in temporary folders, then checks it succeeds. No refusal blocks the command that clears it: `harness add` needs no session and no registered harness. List the new codes in `ErrorCode::ALL` where the skill test reads them. |
| `patterns/core-invariant-guards.md` | "A harness is built in or registered" is a core rule that session start, resume, instruction add and list, and the setup prompt can each break. | Put the check in the core, on every agent-run path. The registration check runs only when the command's `Context` isn't replaying (`Context::is_replaying()`); replay checks the ID's shape only, since the writing machine checked. Test that every refused command leaves nothing changed, with only the refusal log's row written. |

The scope-guards pattern doesn't apply: the track adds no rule over many rows or a derived property.
<!-- cadre:pattern-seed:end -->

## Phase 1: Decisions, the harness registry, and resume requiring a harness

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

## Phase 2: The Overview's prototype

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

## Phase 3: The app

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

## Phase 4: The skill, the docs, and the pull request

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
