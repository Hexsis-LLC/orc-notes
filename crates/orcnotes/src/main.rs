//! The `orcnotes` CLI: the only way agents use Orc Notes. Every command prints
//! readable text, or one JSON object with `--json` (ADR 0004).

use orcnotes::{cli, commands, context, output, skill};

use clap::error::ErrorKind;
use clap::{CommandFactory, FromArgMatches};
use std::process::ExitCode;

fn main() -> ExitCode {
    let args: Vec<std::ffi::OsString> = std::env::args_os().collect();
    let json = args.iter().any(|arg| arg == "--json");
    let parsed = cli::Cli::command()
        .try_get_matches_from(&args)
        .and_then(|matches| Ok((cli::Cli::from_arg_matches(&matches)?, matches)))
        .and_then(|(cli, matches)| match cli::usage_error(&cli) {
            Some(error) => Err(error),
            None => Ok((cli, matches)),
        });
    let (cli, matches) = match parsed {
        Ok(parsed) => parsed,
        Err(error) => {
            return match error.kind() {
                ErrorKind::DisplayHelp | ErrorKind::DisplayVersion => match error.print() {
                    Ok(()) => ExitCode::SUCCESS,
                    Err(failure) => output::output_failed(&failure),
                },
                _ => output::usage_error(&error.render().to_string(), json),
            };
        }
    };
    // An environment variable from before the rename, refused before any
    // folder is read, so one meant to isolate a run can't fall through to
    // the real data folder (rename track FR-006).
    if let Err(error) = orcnotes_core::renamed::ensure_no_renamed_variables() {
        return output::emit(Err(error.into()), cli.json, &[], None);
    }
    // Before anything else, so a build that isn't the installed CLI never
    // reads or writes real data (FR-005). `--help` and `--version` return above.
    if let Err(error) = skill::ensure_installed_cli() {
        return output::emit(Err(error.into()), cli.json, &[], None);
    }
    // Only the installed CLI, or a build pointed at other folders, reaches
    // the data folder, so a branch build never moves the real one (rename
    // track FR-004). The command that moves it says so once.
    let (data_moved, mut notices) = match orcnotes_core::store::data_dir_resolving_move() {
        Ok((_, Some(moved))) => {
            let notice = format!(
                "moved your data from before the rename to {}, from {}; the untouched original is at {}",
                moved.to.display(),
                moved.from.display(),
                moved.backup.display()
            );
            (Some(moved), vec![notice])
        }
        Ok((_, None)) => (None, Vec::new()),
        Err(error) => return output::emit(Err(error.into()), cli.json, &[], None),
    };
    let data_moved = data_moved.as_ref();
    // An argument passed and ignored is refused (FR-011).
    if cli.session.is_some()
        && let Some(why) = cli.command.refuses_session()
    {
        let error = orcnotes_core::Error::new(
            orcnotes_core::ErrorCode::InvalidInput,
            format!("--session isn't used here: {why}; run the command without --session"),
        );
        return output::emit(Err(error.into()), cli.json, &notices, data_moved);
    }
    // `--for` only means something to a session write (FR-052).
    if !cli.carry_out.is_empty()
        && let Some(why) = cli.command.refuses_carry_out()
    {
        // The advice names the session the command was given, when it was.
        let why = match &cli.session {
            Some(session) => why.replace("--session <name>", &format!("--session {session}")),
            None => why.to_owned(),
        };
        let error = orcnotes_core::Error::new(
            orcnotes_core::ErrorCode::InvalidInput,
            format!("--for isn't used here: {why}; run the command without --for"),
        );
        return output::emit(Err(error.into()), cli.json, &notices, data_moved);
    }
    let mut cli = cli;
    let mut ctx = context::Context::new(&cli, cli::command_name(&matches));
    let kind = cli.command.kind();
    // A write records what it meant, on a connected machine (sync-service
    // FR-015). Its files and standard input are read once, here, so the
    // operation holds what the command read.
    if orcnotes::operations::map::records(&cli.command) {
        match orcnotes::operations::prepare(&mut cli.command) {
            Ok(prepared) => ctx.record_as(cli.command.clone(), prepared),
            Err(error) => return output::emit(Err(error.into()), cli.json, &notices, data_moved),
        }
    }
    // The `skills` commands handle the installed copy themselves.
    let refresh = match kind {
        cli::Kind::Skills => skill::Refresh::Nothing,
        cli::Kind::Read | cli::Kind::Write => skill::refresh(),
    };
    if kind == cli::Kind::Write
        && let Err(error) = ctx
            .cwd()
            .and_then(|cwd| skill::ensure_no_leftovers(&cwd).map(|()| cwd))
            .and_then(|cwd| skill::check(&refresh, &cwd))
            .and_then(|copy| commands::skills::ensure_acknowledged(&mut ctx, &copy))
    {
        // The refusal stands in for the refresh's notice.
        return output::emit(Err(error.into()), cli.json, &notices, data_moved);
    }
    // A machine the admin removed from the sync service refuses writes
    // until it disconnects or connects again, which `sync` commands do: they
    // aren't writes (sync-service FR-012).
    if kind == cli::Kind::Write
        && let Err(error) = orcnotes_core::sync::settings::Files::default_location()
            .and_then(|files| orcnotes_core::sync::settings::ensure_not_removed(&files))
    {
        return output::emit(Err(error.into()), cli.json, &notices, data_moved);
    }
    let acknowledged = matches!(refresh, skill::Refresh::Refreshed(_))
        && commands::skills::acknowledged(&mut ctx).unwrap_or(false);
    notices.extend(refresh.notice(acknowledged));
    let mut result = commands::run(&cli.command, &mut ctx);
    if let Err(failure) = &mut result
        && failure.error.code == orcnotes_core::ErrorCode::ReferenceSchemeRenamed
    {
        failure.error.message = renamed_reference_advice(&args, &failure.error.message);
    }
    output::emit(result, cli.json, &notices, data_moved)
}

/// A REFERENCE_SCHEME_RENAMED refusal's message ending with the command the
/// agent ran, its old references rewritten, so the advice is one command it
/// can run as given (rename track FR-007).
fn renamed_reference_advice(args: &[std::ffi::OsString], message: &str) -> String {
    let words: Vec<String> = std::iter::once(orcnotes_core::names::CLI.to_owned())
        .chain(args.iter().skip(1).map(|arg| {
            let arg = arg.to_string_lossy();
            let arg = orcnotes_core::renamed::rewritten_reference(&arg).unwrap_or(arg.into_owned());
            if arg
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || "-_./:=@,+%".contains(c))
            {
                arg
            } else {
                orcnotes_core::renamed::shell_quote(&arg)
            }
        }))
        .collect();
    let base = message.split(": use '").next().unwrap_or(message);
    format!("{base}: run `{}`", words.join(" "))
}

#[cfg(test)]
mod tests {
    // The binary's name comes from the Cargo manifest, which can't read
    // `names`; this keeps the two together (rename track FR-002).
    #[test]
    fn given_the_cli_binary_then_its_name_is_the_named_cli() {
        assert_eq!(env!("CARGO_BIN_NAME"), orcnotes_core::names::CLI);
    }
}
