# Review Bugs: cli-proof-of-concept @ 2026-11-29

- Review cycle: 1
- Status: approved
- Reviewed commit range: `3c93e7d6ab55bb42dd1e10a8a1a87a088926aa45..f7d45f7ab961df78c9d1c810c55f3876482c3cdc`

## BUG-001: A closed session can come to hold unfinished entries and fog items

- Finding ID: `closed-session-stays-done`
- Severity: Medium
- Evidence: `crates/ornotes-core/src/entry.rs` (`set_status`, `set_workflow`, `restore`) check only that the entry isn't deleted, not its session; `crates/ornotes-core/src/fog.rs` (`add`) puts a fog item on an entry into that entry's session without checking that the session is open.
- Impact: FR-010 and the decision "Organise work into resumable orchestration sessions" allow a session to close only while it holds no unfinished entries and no fog. A write acting in another session can then move a closed session's entry back out of the done group, or attach fog to it, so `session list --all` shows a closed session with unfinished work that no agent will look at.
- Reproduction: `init`; start `s1` and `s2`; in `s1` add `e1` in `done` and a child `e2` in `done`; `session close s1`; `--session s2 entry status e1 doing` succeeds, and `--session s2 fog add x --entry e1` succeeds; `session list --all` then shows `s1 (closed) 1 unfinished, 1 fog`.
- Approved remediation acceptance criteria: an entry change that would leave an entry of a closed session outside the done group (status change, workflow change, restore) is refused with `SESSION_CLOSED` and changes nothing; adding a fog item to an entry whose session is closed is refused with `SESSION_CLOSED`; moving entries within the done group of a closed session still works; core tests cover each refusal and the allowed case.
- Human approval: not claimed; in-scope remediation authorized by the persisted policy-v2 Autonomous mode.

## BUG-002: Instruction commands run more than one database transaction

- Finding ID: `instructions-one-transaction`
- Severity: Low
- Evidence: `crates/ornotes/src/commands/instructions.rs`: `layer_of` and `current_workspace` each open a read transaction before the write in `write`, and `instructions list` reads the workspace and the list in two transactions.
- Impact: NFR-002 requires at most one transaction per command. The layer read and the change happen in separate transactions, so the command isn't one atomic unit, and a concurrent change between them could make it act on a stale layer.
- Reproduction: read `instructions edit`: `layer_of` (two reads) then `write` (one write), three transactions for one command.
- Approved remediation acceptance criteria: `instructions add`, `edit`, `remove`, and `list` each run in exactly one transaction, resolving the optional workspace, the instruction's layer, and the acting session (for workspace-layer changes) inside it; the existing instruction tests still pass.
- Human approval: not claimed; in-scope remediation authorized by the persisted policy-v2 Autonomous mode.

## BUG-003: A session's map leaves out its entries whose parent is in another session

- Finding ID: `session-map-cross-session-children`
- Severity: Low
- Evidence: `crates/ornotes-core/src/map.rs` (`map`): a session's roots are its entries with no live parent, and children are drawn only under their parent, so an entry of session S whose parent belongs to session T appears in neither S's map nor any root of S.
- Impact: FR-023 says `ornotes map --session` prints that session's map. Links may cross sessions (FR-020), and an entry moved to another session without its parent vanishes from its new session's map.
- Reproduction: in `s1` add `e1` and a child `e2`; `entry move e2 --to-session s2`; `map --session s2` prints `(empty)`.
- Approved remediation acceptance criteria: in a session map, an entry of that session whose parent belongs to another session is a top-level entry of the session's map; the workspace map still shows it under its parent; a core test covers it.
- Human approval: not claimed; in-scope remediation authorized by the persisted policy-v2 Autonomous mode.
