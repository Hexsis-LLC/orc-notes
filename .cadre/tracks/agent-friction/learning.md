# Incremental Learning: Reduce agent friction at checkpoints and in everyday writes

Never overwrite an earlier phase. Each phase begins by reading the learning of every declared dependency phase. A root phase reads the marked Pattern Seed section below. Parallel sibling phases do not assume or consume each other's learning.

<!-- cadre:pattern-seed:start -->
## Pattern Seed

<!-- cadre:memory:start -->
{"schemaVersion":1,"specRevision":2,"planRevision":2,"patterns":[{"path":"patterns/actionable-refusals.md","sha256":"4800e090b4116ccb21e0422830a3fb237203c38ec528437347c90e99b952b9b9"},{"path":"patterns/core-invariant-guards.md","sha256":"1ed7607a0d9b093d6b28f9b8899a113d56acf9bb17548465ae78d7b61505468d"},{"path":"patterns/scope-guards-to-the-change.md","sha256":"cc2c8f4eb6a50fcdf79bd9b59d140545563c8a26562f94bbf2d8e65820bb5db3"}]}
<!-- cadre:memory:end -->

Record every applicable pattern as {"path":"patterns/<slug>.md","sha256":"<SHA-256 of exact approved bytes>"} in the patterns array. Keep the human-readable relevance and constraints below synchronized. An empty array means no existing pattern applies, never missing research.

- Spec revision: 2
- Plan revision: 2

| Pattern | Relevance to this track | Constraints to carry forward |
| --- | --- | --- |
| `patterns/actionable-refusals.md` | Most of the track is refusal advice: `ENTRY_DRIFTING` for `log add` (FR-008), `CONTEXT_CHECK`'s `--reload` (FR-009), `TRANSITION_NOT_ALLOWED`'s path and add command (FR-010), `HUMAN_STEP_NEEDS_HUMAN_STATUS` quoting the step (FR-011), `HUMAN_NOTE_REQUIRED`'s way to keep the note (FR-012), the friction item's new alternative (FR-005), and from phase 3 `ENTRY_DRIFTING`'s and the `drifting` item's `--still-current` (FR-021) and `HUMAN_NOTE_REQUIRED`'s `--human-note-unchanged` (FR-023). | Give exact backticked commands from where the agent stands, with `details` listing what's involved (`details.path`, `details.add_transition`). For each new piece of advice, a test extracts the commands and runs them in temporary folders, then checks the refused command, or the move, now succeeds. Never let a refusal block the command that clears it: the combined commands keep every exemption the commands they combine have. |
| `patterns/core-invariant-guards.md` | `log add --next-step` and `checkpoint settle --friction` are new paths into rules the core already guards: the next-step rules (human step, finished entry, acting session) and friction's kind, key, and pending checks. Phase 3's `--still-current` and `--human-note-unchanged` enter the next-step, drift, and human-note rules the same way. | Run those guards in the core inside the command's one transaction, through the same functions `entry next` and `friction add` use, never a copy of their checks in the CLI. Test that each refused combination changes nothing: no line, no occurrence, no settlement, no version, no write counted, only the refusal log's row. |
| `patterns/scope-guards-to-the-change.md` | FR-007's skips: a `log add` that gives its entry a new next step skips `ENTRY_DRIFTING`, `NEXT_STEP_REQUIRED`, and `ENTRIES_OVERDUE` for that entry only. Phase 3: a declared `log add` skips only `CHECKPOINT_PENDING` (FR-019), and `--still-current` skips `ENTRY_DRIFTING`, `ENTRIES_OVERDUE`, and `CHECKPOINT_PENDING` for its entry only (FR-021). | Pass the entry the command resolves to the existing skip path (`session_work::session_write`'s resolving subject, `next_step::is_current`), so a repeat of the current pair gets no skip and every other entry stays checked. Test the boundary both ways. |
<!-- cadre:pattern-seed:end -->

## Phase 1: Checkpoint load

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

## Phase 2: Paper cuts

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

## Phase 3: The owner's answers of 2026-12-14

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
