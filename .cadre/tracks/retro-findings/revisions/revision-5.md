# Revision 5: retro-findings

- Source status: in_progress
- Target status: in_progress
- Base commit: 4cebd74550f8e0293b54c204dd5cfd8bd58381a6
- Previous track revision: 4
- New track revision: 5
- Previous spec revision: 4
- New spec revision: 5
- Previous plan revision: 4
- New plan revision: 5
- Revision commit: pending

## Requested change

The orchestrator relayed the owner's confirmation of 2026-12-02, "Keep the stricter --have-all rule", and asked that it be recorded as the owner's decision, not the orchestrator's ruling, in the spec, the register, and ADR 0022. FR-130 also states the rule as built: the plain print must come at or after both the latest counted write and the latest start, resume, reopen, or check.

## Proposed artifact changes

- `spec.md`: revision 5. FR-130 attributes print-before-`--have-all` to the owner, quoting them, and states the rule as built; AC-041 says "since the session's latest write".
- `plan.md`: revision 5. Phase 15's tasks and phase carry their commit markers from execution 2026-12-02T06-37-47-435Z; no task changes.
- `learning.md`, `dependency-context.json`: spec and plan revision 5.
- `state.json`: track revision 5.

## Affected work and provenance

Phases 1 to 15 stay complete with their verified commits; the register and ADR 0022 already quote the owner (T15.3). Execution 2026-12-02T06-37-47-435Z is superseded; a new execution starts for the revised graph with the same modes, with only Phase 16 pending.

## Review and verification impact

None beyond revision 4: Phase 16's track-level verification is next.

## Cascading dependency impact

No track depends on `retro-findings`: none.

## Recovery evidence

- Previous execution graph: 557f62631b373280457380c374e8734e936cc79d4fe97703260fa8f37af2cddc
- Previous execution plan commit: 12e0a029cc1a71bba008b4d0a9c44eed46d83c7a

## Approval

Approved by the orchestrator under the owner's standing approval, as relayed on 2026-12-02 ("my approval of the digest is given here under the owner's standing approval").
