# Review Bugs: workspace-rename @ 2026-12-12

- Review cycle: 1
- Status: approved
- Reviewed commit range: `84f17f593e1cbeff7441a024a8cd4eee71ace698..b1d17ae86367c495981d15ea198b18deff9547f6`

The review of the completed track takes in issue #190, found by the agent-run checks after release 0.6.0 on Omarchy. It is the one finding: a Medium, because the advice it gives can't be followed as written, against FR-008 and the `actionable-refusals` pattern.

## BUG-001: A reference that names a machine gets `WORKSPACE_RENAMED` advice that repeats the refused reference

- Finding ID: `machine-qualified-rename-advice`
- Severity: Medium
- Evidence: `crates/orcnotes/src/main.rs:547` (`renamed_workspace_advice`) rewrites a reference only when the text after `orcnotes://` starts with the former name. A reference that names a machine first, `orcnotes://<machine>@<workspace>/…` (sync-service FR-027), is left as it was. Issue #190.
- Impact: FR-008 requires the exact command for each input that named the former name. For `orcnotes show orcnotes://<machine>@<old>/…` the advice runs the same reference again, which is refused again, so the agent can't follow it. This holds on the machine that renamed the workspace and on every machine reading its copy, for every reference path.
- Reproduction: on a connected machine `mac`, rename `repo` to `renamed`, then run `orcnotes show orcnotes://mac@repo/entry/e1` outside any repository. It is refused with `WORKSPACE_RENAMED`, rightly, and advises `orcnotes show orcnotes://mac@repo/entry/e1`. The same happens on another connected machine reading `mac`'s copy.
- Approved remediation acceptance criteria: the advice for a refused reference names the new name in place of the former one and keeps the machine as written, for every reference form `show` accepts: with and without a machine (an encoded machine name included), the former name in any capitals, and every path (none, a trailing `/`, `/session/<name>`, `/entry/<id>`, `/entry/<id>/version/<n>`, `/entry/<id>/human-note`, `/entry/<id>/compare/<a>..<b>`, `/entries` with or without filters, `/instruction/<id>`). A workspace whose name only starts with the former name, a machine named like the former name, and a machine's global instruction (`orcnotes://<machine>@/instruction/<id>`) are left as they were. Given/When/Then tests, failing before the fix, run the advised command for a machine-qualified reference on the renaming machine and on another machine's copy, and check that it succeeds.
- Human approval: the orchestrator approved this remediation on the owner's behalf under standing rules, in the delegated task for issue #190.
