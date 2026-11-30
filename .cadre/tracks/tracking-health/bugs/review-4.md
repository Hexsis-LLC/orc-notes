# Review Bugs: tracking-health @ 2026-11-29

- Review cycle: 4
- Status: approved
- Reviewed commit range: `fec87d03e1650acbba10352982db5c767f317762..eaabca81267c54ef0b2e09bbb713e19355436ba4`

PR #38's separate review round 2 at `1868287` (review 6103944308) covered `f6aca4a..1868287` and found 0 High, 0 Medium, and 1 Low. Main's review of the same range agrees. Review cycle 3's finding is resolved by `e5b8fa2`. The repository's review rule fixes Lows before merge in one push, with no further round.

## BUG-021: The skill's checkpoint "Holds" bullet still describes the wider exemption

- Finding ID: `skill-holds-bullet-stale`
- Severity: Low
- Evidence: `skills/ornotes/SKILL.md:179` ("`entry next`, or any `entry` command that gives an entry a new next step"); review 6103944308.
- Impact: the bullet contradicts FR-043 revision 3, the skill's own lines 79 and 301, `checkpoint::GOES_THROUGH`, ADR 0006, and AC-059: an agent following it would expect `entry edit --next-step` to pass an open checkpoint, and be refused with `CHECKPOINT_PENDING`.
- Approved remediation acceptance criteria: the bullet names `entry next` with a new next step on any entry of the session, and a pending item's own subject, as what goes through; `skill_text.rs` checks the skill names no other write carrying a next step as passing the checkpoint.
- Human approval: not claimed; in-scope remediation under the persisted policy-v2 Autonomous mode, approved by the orchestrator under standing rule 2.
