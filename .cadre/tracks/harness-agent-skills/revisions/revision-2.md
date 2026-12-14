# Revision 2: harness-agent-skills

- Source status: planned
- Target status: planned
- Base commit: 362367133bbeff1f8d9d2d360f278012585203d5
- Previous track revision: 1
- New track revision: 2
- Previous spec revision: 1
- New spec revision: 2
- Previous plan revision: 1
- New plan revision: 2
- Revision commit: pending

## Requested change

On 2026-12-14 the owner answered the spec's questions Q1 to Q11, choosing "Accept all ★ (Recommended)", so each takes its recommended option (a). Pull request #229 recorded the answers in `docs/product-decisions.md` as "Install the Orc Notes skill for each managed harness", with dated notes on the entries they narrow or confirm (commit `3623671`). The spec and the plan still describe the answers as pending and give phase 1 the job of recording them; this revision says they are decided.

## Proposed artifact changes

- `spec.md` (revision 2): the scope paragraph says the owner answered every question, accepting each recommendation, linking the register entry; the section "Open questions for the owner" becomes "Questions and the owner's answers", opening with the owner's words, and each "Recommended: (a)" becomes "Decided: (a), as recommended". No requirement, acceptance criterion, or scope changes, since every requirement was already written to the recommended answers.
- `plan.md` (revision 2): the opening paragraph says the answers are recorded; phase 1 is renamed "Start conditions and the decisions", its outcome says the register entry still stands, and T1.2 checks that the entry and its notes still match the spec, routing the track through revise if a later entry changes them, in place of recording the answers. Task IDs, dependencies, commit groups, and every other phase are unchanged.
- `learning.md`, `dependency-context.json`, `state.json`: revision counters only.

## Affected work and provenance

None. The track is `planned` with no execution, so no task, commit, or handoff is affected.

## Review and verification impact

None. Phase 1's User Manual Verification still checks the touched docs' links, the agreement search, Prettier, and the names check.

## Cascading dependency impact

None. No track depends on `harness-agent-skills`, and it declares no Cadre dependency.

## Approval

Pending.
