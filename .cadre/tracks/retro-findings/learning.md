# Incremental Learning: Retro findings of 2026-12-01

Never overwrite an earlier phase. Each phase begins by reading the learning of every declared dependency phase. A root phase reads the marked Pattern Seed section below. Parallel sibling phases do not assume or consume each other's learning.

<!-- cadre:pattern-seed:start -->
## Pattern Seed

<!-- cadre:memory:start -->
{"schemaVersion":1,"specRevision":1,"planRevision":1,"patterns":[{"path":"patterns/core-invariant-guards.md","sha256":"1ed7607a0d9b093d6b28f9b8899a113d56acf9bb17548465ae78d7b61505468d"},{"path":"patterns/scope-guards-to-the-change.md","sha256":"cc2c8f4eb6a50fcdf79bd9b59d140545563c8a26562f94bbf2d8e65820bb5db3"},{"path":"patterns/actionable-refusals.md","sha256":"4800e090b4116ccb21e0422830a3fb237203c38ec528437347c90e99b952b9b9"}]}
<!-- cadre:memory:end -->

- Spec revision: 1
- Plan revision: 1

| Pattern | Relevance to this track | Constraints to carry forward |
| --- | --- | --- |
| `patterns/core-invariant-guards.md` | The checklist finish check (FR-014), the human-step rule (FR-026, FR-029), and mixed link loops (FR-047) are core rules several commands can break, workflow-level and bulk changes included. | Put each check in the core, inside the command's transaction, after the change and before its versions; call it on every path that changes the guarded fields (`entry::ensure_finish_checks` and `ensure_finish_checks_all` for finishing; every next-step setter; every link path); test that each refused path changed nothing, no version included. |
| `patterns/scope-guards-to-the-change.md` | Data from before 0.4.0 already breaks the human-step rule and may hold mixed loops; the workflow-level guards of FR-029 run over many entries; revisit times change which entries count as overdue. | Compare before and after and check only the entries a change moved or set (FR-030, FR-049); let the command that resolves a hold skip it for its target; the refusal log is the one row a refused command writes, so scope it to the refusal and exclude it from the "changes nothing" comparisons explicitly. |
| `patterns/actionable-refusals.md` | Every new code (`CHECKLIST_OPEN`, `CHECKLIST_ITEM_NOT_FOUND`, `CHECKLIST_ITEM_NOT_OPEN`, `HUMAN_STEP_NEEDS_HUMAN_STATUS`, `REOPEN_NOT_ALLOWED`, `CONTEXT_CHECK`, `INSTRUCTION_BLOCK_EDITED`, `HARNESS_SETTINGS_INVALID`, the extended `LINK_LOOP`, `ENTRY_DELETED` on reopen) and the one-line hold form need advice an agent follows literally. | Exact backticked commands with their `--session`; `details` listing every entry, item, or status involved; never block the command that clears the refusal (tick and waive on a checklist item's entry, `entry next` with a non-human owner, `session resume` under the context check, `skills install` after a hand-edited block is removed); a test that runs each refusal's advice in order and then the original command; the one-line form still names the read that lists the hold. |
<!-- cadre:pattern-seed:end -->
