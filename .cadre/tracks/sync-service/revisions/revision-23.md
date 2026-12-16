# Revision 23: sync-service

- Source status: in_progress
- Target status: in_progress
- Base commit: ee759e78f31f50e90eedbc50fe2a83a426ddef91
- Previous track revision: 22
- New track revision: 23
- Previous spec revision: 19
- New spec revision: 20
- Previous plan revision: 22
- New plan revision: 23
- Revision commit: pending

## Requested change

The orchestrator asked, after [PR #251](https://github.com/Hexsis-LLC/orc-notes/pull/251) (T6.12) merged as `ee759e78`, for three changes before T6.13:

1. FR-041's text predates the owner's "Settle first" of 2026-12-16. Bring FR-041, and AC-036, up to it, quoting it as `docs/product-decisions.md` does, and add the orchestrator's readings of it, marked as such: a switch also waits for this machine's own writes the old service hasn't sent back (round 2's M-A), and `--abandon-unsent` is a person's way past those, never past a conflict this machine could settle; a machine the old service removed is exempt; "stay listed" covers this machine's own and linked workspaces, through a later snapshot replace; a conflict in a read-only copy goes with the copy; and a pausing `sync disconnect` catches up first. All of it is built and merged in PR #251, so this only brings the spec up to date.
2. [#248](https://github.com/Hexsis-LLC/orc-notes/issues/248)'s fix as a task after T6.12: after a switch to another service, a read-only copy refuses writes in a session that a resume moved onto this machine's old identity, so the databases disagree about the session. The task keeps the owner's "Treat disconnecting as a pause" whole, in which another service is a fresh first connect.
3. Two risks: #245's L2, which ADR 0028's Risks already records (`eac91241`), and #251's L2, that the check before the connect token is used compares addresses.

Out of scope: [#257](https://github.com/Hexsis-LLC/orc-notes/issues/257) stays a separate app issue, and [#242](https://github.com/Hexsis-LLC/orc-notes/issues/242) stays in T7.2. No requirement is dropped, deferred, or narrowed.

## Proposed artifact changes

- `spec.md`: spec revision 20.
  - FR-041's **Another service** bullet keeps its text and gains a last sentence: a session a resume moved onto this machine's identity on the old service stays this machine's there, every database on the new service judging this machine's writes in it as this machine does, with no sync conflict over them, while another service stays a fresh first connect (#248).
  - FR-041 gains a **Settle first** bullet: the owner's decision of 2026-12-16, quoted exactly; the `SYNC_CONFLICT_PENDING` refusal with no flag past a settleable conflict; conflicts from the earlier service having no `sc<N>`, holding nothing, and settled by nothing; and the orchestrator's readings of it, marked as such, citing #251's review: the writes not sent back and `--abandon-unsent` with the typed address, the check before or after the token, the removed machine, "stay listed" in own and linked workspaces through a snapshot replace, a read-only copy's conflict going with the copy, and the pausing `sync disconnect`.
  - AC-036 keeps its text and gains the refusal and its routes past, the removed machine, the conflicts listed after the switch and after a replace, the copy's conflict, the pausing disconnect, and #248's case.
  - **Risks of phases 6 and 7** gain two lines: a client claiming a live machine as its former identity (#245, L2, as ADR 0028 records it), and the pre-token check comparing addresses (#251, L2).
  - A revision line for revision 20.
- `plan.md`: plan revision 23 against spec revision 20.
  - T6.11 and T6.12 are checked, with their commits from execution `2026-12-15T13-11-32-700Z`: T6.11 `8cca4fa186a116be69811ccc3f7b38e85abb7136` and T6.12 `1fe48ab857eae548393cc0a96790de4e8a81aa4d`. Their text is unchanged.
  - T6.17 is new: #248's fix, test first, in a new commit group, `moved-session-switch`, depending on T6.9 (session moves) and T6.12 (another service). It states the outcome and the test, and keeps "Treat disconnecting as a pause" whole, as the next section says.
  - The manual verification becomes T6.18.
  - A revision line for revision 23.
- `learning.md`: the Pattern Seed moves to spec revision 20 and plan revision 23, with a reassessment line. The patterns and their hashes are unchanged.
- `dependency-context.json`: spec revision 20, plan revision 23.
- `state.json`: track revision 23.

## Affected work and provenance

- **Completed tasks:** T6.1 to T6.12 keep their text, dependencies, commit groups and commits; T6.11's and T6.12's commits are on `main`, through PRs #245 and #251.
- **Pending tasks:** T6.13 to T6.16 keep their numbers, text, dependencies and commit groups. T6.17 is added after them, so no pending task is renumbered but the manual verification, which becomes T6.18 and depends on every sibling task, T6.17 included.
- **"Treat disconnecting as a pause" stays whole.** Its "Another service" bullet makes connecting to another service a fresh first connect: it shares every workspace there and drops the writes still unsent to the old service; its Changed notes add forgetting what the machine shared with every service, the new identity counting from 1, and the refusals `SYNC_DELETE_UNSENT`, `SYNC_LINKED_UNSENT` and `SYNC_CONFLICT_PENDING`. T6.17 changes none of that. #248 is about which identity the other databases judge a moved session's writes by, which the decision doesn't settle: today the session names this machine's identity on the old service, which only this machine resolves to itself. T6.17 says so and leaves the design to the builder, who records it in ADR 0028.
- **Execution:** `2026-12-15T13-11-32-700Z` is superseded at a quiescent boundary: T6.12 is completed and no task is running. The next execution keeps its modes, phase approval and sequential scheduling, and goes on with T6.13.

## Review and verification impact

None to readiness, since the track isn't in review. Phase 6's manual verification, now T6.18, also waits for T6.17, and with phase 8's track check verifies FR-041 and AC-036 as revised. The spec change to FR-041's "Settle first" describes what PR #251 built and its reviews checked, so it adds no work beyond T6.17.

## Cascading dependency impact

None in Cadre: no track depends on `sync-service`, and it declares no dependencies.

## Approval

Pending. The orchestrator approves this revision's exact proposal under the owner's standing rules.
