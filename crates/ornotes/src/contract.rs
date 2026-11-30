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
        "ornotes --json --workspace --session --for --verbose",
        "ornotes init --empty --from --name",
        "ornotes workspace",
        "ornotes workspace list",
        "ornotes workspace show",
        "ornotes workspace set --idle-after --clear-idle-after --drift-after --clear-drift-after --friction-after --clear-friction-after --checkpoint-every --clear-checkpoint-every --checkpoint-min-interval --clear-checkpoint-min-interval --user-said",
        "ornotes session",
        "ornotes session start <name> --harness",
        "ornotes session resume <name> --harness",
        "ornotes session show <name>",
        "ornotes session list --all",
        "ornotes session close <name>",
        "ornotes session reopen <name> --reason",
        "ornotes session delete <name> --reason",
        "ornotes session restore <name> --deleted-at --reason",
        "ornotes session keep <name> --reason",
        "ornotes instructions --harness",
        "ornotes instructions add <text> --layer --harness --cadence",
        "ornotes instructions edit <id> --text --cadence",
        "ornotes instructions remove <id> --reason",
        "ornotes instructions list --layer --harness --removed",
        "ornotes instructions ack <id>... --note",
        "ornotes instructions pending",
        "ornotes workflow",
        "ornotes workflow list",
        "ornotes workflow show <workflow>",
        "ornotes workflow create <name>",
        "ornotes workflow rename <workflow> <new_name>",
        "ornotes workflow delete <workflow> --move-to --human-notes --reason",
        "ornotes workflow status",
        "ornotes workflow status add <workflow> <status> --group --needs-human --requires-reason --check-within --after",
        "ornotes workflow status rename <workflow> <status> <new_name>",
        "ornotes workflow status set <workflow> <status> --group --needs-human --not-needs-human --requires-reason --not-requires-reason --check-within --clear-check-within --position --human-notes",
        "ornotes workflow status merge <workflow> <status> --into --human-notes --reason",
        "ornotes workflow status remove <workflow> <status> --move-to --human-notes --reason",
        "ornotes workflow transition",
        "ornotes workflow transition add <workflow> --from --to --requires-reason",
        "ornotes workflow transition set <workflow> --from --to --requires-reason --not-requires-reason",
        "ornotes workflow transition remove <workflow> --from --to",
        "ornotes workflow move-entries --from --to --human-notes --reason",
        "ornotes entry",
        "ornotes entry add <title> --workflow --status --body --body-file --human-note --human-note-file --next-step --next-by --part-of --blocked-by --related-to",
        "ornotes entry show <entry> --version",
        "ornotes entry list --workflow --status --group --needs-human --parent --text --all --deleted --overdue",
        "ornotes entry edit <entry> --title --body --body-file --append --clear-body --human-note --human-note-file --next-step --next-by",
        "ornotes entry status <entry> <status> --reason --human-note --human-note-file --next-step --next-by",
        "ornotes entry transitions <entry>",
        "ornotes entry workflow <entry> <workflow> --status --reason --human-note --human-note-file --next-step --next-by",
        "ornotes entry move <entry> --to-session --reason",
        "ornotes entry next <entry> --next-step --next-by",
        "ornotes entry touch <entry> --note",
        "ornotes entry history <entry>",
        "ornotes entry diff <entry> <from> <to>",
        "ornotes entry delete <entry> --reason",
        "ornotes entry restore <entry> --reason --human-note --human-note-file --next-step --next-by",
        "ornotes entry human-note <entry> --version",
        "ornotes entry human-note set <entry> --text --file",
        "ornotes entry link <entry> --part-of --blocked-by --related-to --replace --reason",
        "ornotes entry unlink <entry> --part-of --blocked-by --related-to --reason",
        "ornotes fog",
        "ornotes fog add <title> --entry",
        "ornotes fog list --entry",
        "ornotes fog edit <fog> --title",
        "ornotes fog promote <fog> --workflow --status --human-note --human-note-file --next-step --next-by",
        "ornotes fog move <fog> --to-session --entry --reason",
        "ornotes fog dismiss <fog> --reason",
        "ornotes fog history <fog>",
        "ornotes map --entry",
        "ornotes changes --since",
        "ornotes log --since --limit",
        "ornotes log add <text> --entry --follow-up --follow-up-next --follow-up-by --follow-up-workflow --follow-up-status",
        "ornotes friction",
        "ornotes friction add <kind> --key --note",
        "ornotes friction settle <key> --outcome --note --link --add-instruction --layer --harness --cadence --reason",
        "ornotes friction list --pending --kind",
        "ornotes friction show <key>",
        "ornotes friction policy",
        "ornotes friction policy set <kind> <mode> --scope --user-said",
        "ornotes friction policy clear <kind> --scope --user-said",
        "ornotes friction policy history",
        "ornotes checkpoint",
        "ornotes checkpoint show <checkpoint>",
        "ornotes checkpoint list",
        "ornotes checkpoint run",
        "ornotes checkpoint settle <items>... --outcome --note --follow-up --follow-up-next --follow-up-by --follow-up-workflow --follow-up-status",
        "ornotes link",
        "ornotes link workspace",
        "ornotes link session <name>",
        "ornotes link entry <entry> --version --human-note",
        "ornotes link compare <entry> <from> <to>",
        "ornotes link view --workflow --status --group --needs-human --parent --text --all --deleted",
        "ornotes link instruction <instruction>",
        "ornotes show <reference>",
        "ornotes skills",
        "ornotes skills install",
        "ornotes skills status",
        "ornotes skills ack",
        "ornotes skills remove",
    ];
}
