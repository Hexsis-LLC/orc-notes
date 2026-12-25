//! The CLI's command and flag tree as text lines, one per command, so the
//! contract test can pin it exactly.

#[cfg(test)]
pub fn command_lines() -> Vec<String> {
    use clap::CommandFactory;

    fn walk(command: &clap::Command, prefix: &str, lines: &mut Vec<String>) {
        let name = if prefix.is_empty() {
            command.get_name().to_owned()
        } else {
            format!("{prefix} {}", command.get_name())
        };
        let mut parts = vec![name.clone()];
        for arg in command.get_arguments() {
            if arg.is_global_set() && !prefix.is_empty() {
                continue;
            }
            match arg.get_long() {
                Some(long) => parts.push(format!("--{long}")),
                // A positional that takes several values, such as the IDs
                // of `instructions ack`, is shown as `<id>...`.
                None if arg.is_positional()
                    && matches!(arg.get_action(), clap::ArgAction::Append) =>
                {
                    parts.push(format!("<{}>...", arg.get_id()))
                }
                None if arg.is_positional() => parts.push(format!("<{}>", arg.get_id())),
                None => {}
            }
        }
        lines.push(parts.join(" "));
        for sub in command.get_subcommands() {
            walk(sub, &name, lines);
        }
    }

    let mut lines = Vec::new();
    walk(&crate::cli::Cli::command(), "", &mut lines);
    lines
}

#[cfg(test)]
mod tests {
    use clap::CommandFactory;

    mod given_the_command_tree {
        use super::*;

        #[test]
        fn then_clap_accepts_its_definition() {
            crate::cli::Cli::command().debug_assert();
        }

        // Agents depend on every command and flag (ADR 0004, NFR-005). This
        // list is pinned exactly so an addition or removal is reviewed and the
        // skill updated, not just appended here. `<id>...` pins a command as
        // taking several IDs, as `instructions ack` and `checkpoint settle`
        // do.
        #[test]
        fn then_its_commands_and_flags_are_exactly_the_contract() {
            assert_eq!(super::super::command_lines(), PINNED);
        }
    }

    const PINNED: &[&str] = &[
        "orcnotes --json --workspace --session --for --machine --verbose",
        "orcnotes init --empty --from --name",
        "orcnotes workspace",
        "orcnotes workspace list --all-machines",
        "orcnotes workspace show",
        "orcnotes workspace delete <name>",
        "orcnotes workspace link <name> --reason --user-said",
        "orcnotes workspace unlink --reason",
        "orcnotes workspace rename <new_name> --reason",
        "orcnotes workspace set --idle-after --clear-idle-after --drift-after --clear-drift-after --friction-after --clear-friction-after --checkpoint-every --clear-checkpoint-every --checkpoint-min-interval --clear-checkpoint-min-interval --context-check-every --clear-context-check-every --context-check-after --clear-context-check-after --deadline-warning --clear-deadline-warning --user-said",
        "orcnotes session",
        "orcnotes session start <name> --harness",
        "orcnotes session resume <name> --harness --reason",
        "orcnotes session show <name>",
        "orcnotes session list --all",
        "orcnotes session close <name>",
        "orcnotes session reopen <name> --reason",
        "orcnotes session delete <name> --reason --user-said",
        "orcnotes session restore <name> --deleted-at --reason",
        "orcnotes session keep <names>... --reason",
        "orcnotes session check --have-all --missing --reload",
        "orcnotes instructions --harness",
        "orcnotes instructions add <text> --layer --harness --cadence",
        "orcnotes instructions edit <id> --text --cadence --any-machine",
        "orcnotes instructions remove <id> --reason",
        "orcnotes instructions list --layer --harness --removed --all-machines",
        "orcnotes instructions ack <id>... --note",
        "orcnotes instructions pending",
        "orcnotes workflow",
        "orcnotes workflow list",
        "orcnotes workflow show <workflow>",
        "orcnotes workflow create <name>",
        "orcnotes workflow rename <workflow> <new_name>",
        "orcnotes workflow delete <workflow> --move-to --human-notes --reason",
        "orcnotes workflow status",
        "orcnotes workflow status add <workflow> <status> --group --needs-human --requires-reason --check-within --after",
        "orcnotes workflow status rename <workflow> <status> <new_name>",
        "orcnotes workflow status set <workflow> <status> --group --needs-human --not-needs-human --requires-reason --not-requires-reason --check-within --clear-check-within --position --human-notes",
        "orcnotes workflow status merge <workflow> <status> --into --human-notes --reason",
        "orcnotes workflow status remove <workflow> <status> --move-to --human-notes --reason",
        "orcnotes workflow transition",
        "orcnotes workflow transition add <workflow> --from --to --requires-reason",
        "orcnotes workflow transition set <workflow> --from --to --requires-reason --not-requires-reason",
        "orcnotes workflow transition remove <workflow> --from --to",
        "orcnotes workflow move-entries --from --to --human-notes --reason",
        "orcnotes entry",
        "orcnotes entry add <title> --workflow --status --body --body-file --human-note --human-note-file --next-step --next-by --runs-on --part-of --blocked-by --related-to --deadline",
        "orcnotes entry show <entry> --version",
        "orcnotes entry list --workflow --status --group --needs-human --parent --text --all --deleted --overdue --finished-for",
        "orcnotes entry edit <entry> --title --body --body-file --append --clear-body --human-note --human-note-file --next-step --next-by --runs-on --human-note-unchanged",
        "orcnotes entry merge <entries>... --into --reason",
        "orcnotes entry unmerge <entries>... --reason",
        "orcnotes entry adopt <entries>... --reason --workflow --status",
        "orcnotes entry status <entry> <status> --reason --human-note --human-note-file --next-step --next-by --runs-on --revisit --wake-on",
        "orcnotes entry transitions <entry>",
        "orcnotes entry workflow <entry> <workflow> --status --reason --human-note --human-note-file --next-step --next-by --runs-on",
        "orcnotes entry move <entry> --to-session --reason",
        "orcnotes entry next <entry> --next-step --next-by --runs-on --revisit --still-current --note --wake-on --reason",
        "orcnotes entry touch <entry> --note --revisit --wake-on",
        "orcnotes entry history <entry>",
        "orcnotes entry diff <entry> <from> <to>",
        "orcnotes entry delete <entries>... --reason",
        "orcnotes entry keep-finished --reason",
        "orcnotes entry restore <entry> --reason --human-note --human-note-file --next-step --next-by --runs-on",
        "orcnotes entry reopen <entry> --reason --human-note --human-note-file --next-step --next-by --runs-on",
        "orcnotes entry human-note <entry> --version",
        "orcnotes entry human-note set <entry> --text --file",
        "orcnotes entry checklist",
        "orcnotes entry checklist add <entry> <texts>... --from-file",
        "orcnotes entry checklist tick <entry> <item> --evidence",
        "orcnotes entry checklist waive <entry> <items>... --reason",
        "orcnotes entry deadline",
        "orcnotes entry deadline set <entry> <when> --reason",
        "orcnotes entry deadline clear <entry> --reason",
        "orcnotes entry link <entry> --part-of --blocked-by --related-to --replace --reason",
        "orcnotes entry unlink <entry> --part-of --blocked-by --related-to --reason",
        "orcnotes fog",
        "orcnotes fog add <title> --entry",
        "orcnotes fog list --entry",
        "orcnotes fog edit <fog> --title",
        "orcnotes fog promote <fog> --workflow --status --human-note --human-note-file --next-step --next-by --runs-on",
        "orcnotes fog move <fog> --to-session --entry --reason",
        "orcnotes fog dismiss <fog> --reason",
        "orcnotes fog history <fog>",
        "orcnotes map --entry",
        "orcnotes changes --since",
        "orcnotes waiting",
        "orcnotes log --since --limit",
        "orcnotes log add <text> --entry --follow-up --follow-up-next --follow-up-by --follow-up-runs-on --follow-up-workflow --follow-up-status --next-step --next-by --runs-on --no-promise",
        "orcnotes friction",
        "orcnotes friction add <kind> --key --note",
        "orcnotes friction settle <key> --outcome --note --link --add-instruction --layer --harness --cadence --reason",
        "orcnotes friction list --pending --kind",
        "orcnotes friction show <key>",
        "orcnotes friction policy",
        "orcnotes friction policy set <kind> <mode> --scope --user-said",
        "orcnotes friction policy clear <kind> --scope --user-said",
        "orcnotes friction policy history",
        "orcnotes retro --since",
        "orcnotes retro record --summary --instruction --issue --entry",
        "orcnotes retro list",
        "orcnotes checkpoint",
        "orcnotes checkpoint show <checkpoint>",
        "orcnotes checkpoint list",
        "orcnotes checkpoint run",
        "orcnotes checkpoint settle <items>... --outcome --note --follow-up --follow-up-next --follow-up-by --follow-up-runs-on --follow-up-workflow --follow-up-status --friction-kind --friction-key --friction-note",
        "orcnotes link",
        "orcnotes link workspace",
        "orcnotes link session <name>",
        "orcnotes link entry <entry> --version --human-note",
        "orcnotes link compare <entry> <from> <to>",
        "orcnotes link view --workflow --status --group --needs-human --parent --text --all --deleted",
        "orcnotes link instruction <instruction>",
        "orcnotes show <reference>",
        "orcnotes skills",
        "orcnotes skills install",
        "orcnotes skills status",
        "orcnotes skills ack",
        "orcnotes skills remove",
        "orcnotes update",
        "orcnotes update checks <state>",
        "orcnotes sync",
        "orcnotes sync connect <url> --token --share-workspaces --abandon-deletes --abandon-unsent",
        "orcnotes sync status",
        "orcnotes sync disconnect --reason --abandon-deletes",
        "orcnotes sync now",
        "orcnotes sync show <id>",
        "orcnotes sync settle <id> --redo --drop --reason",
        "orcnotes sync rebuild <workspace> --reason",
        "orcnotes machine",
        "orcnotes machine add <name> --reason",
        "orcnotes harness",
        "orcnotes harness add <id> --name",
        "orcnotes harness list",
    ];
}
