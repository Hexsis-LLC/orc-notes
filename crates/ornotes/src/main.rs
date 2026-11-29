//! The `ornotes` CLI: the only way agents use OR Notes. Every command prints
//! readable text, or one JSON object with `--json` (ADR 0004).

mod cli;
mod commands;
mod context;
mod contract;
mod output;
mod render;
mod skill;

use clap::Parser;
use clap::error::ErrorKind;
use std::process::ExitCode;

fn main() -> ExitCode {
    let args: Vec<std::ffi::OsString> = std::env::args_os().collect();
    let json = args.iter().any(|arg| arg == "--json");
    let cli = match cli::Cli::try_parse_from(&args) {
        Ok(cli) => cli,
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
    // Before anything else, so a build that isn't the installed CLI never
    // reads or writes real data (FR-005). `--help` and `--version` return above.
    if let Err(error) = skill::ensure_installed_cli() {
        return output::emit(Err(error.into()), cli.json, &[]);
    }
    // An argument passed and ignored is refused (FR-011).
    if cli.session.is_some()
        && let Some(why) = cli.command.refuses_session()
    {
        let error = ornotes_core::Error::new(
            ornotes_core::ErrorCode::InvalidInput,
            format!("--session isn't used here: {why}; run the command without --session"),
        );
        return output::emit(Err(error.into()), cli.json, &[]);
    }
    let mut ctx = context::Context::new(&cli);
    let kind = cli.command.kind();
    // The `skills` commands handle the installed copy themselves.
    let refresh = match kind {
        cli::Kind::Skills => skill::Refresh::Nothing,
        cli::Kind::Read | cli::Kind::Write => skill::refresh(),
    };
    if kind == cli::Kind::Write
        && let Err(error) = ctx
            .cwd()
            .and_then(|cwd| skill::check(&refresh, &cwd))
            .and_then(|copy| commands::skills::ensure_acknowledged(&mut ctx, &copy))
    {
        // The refusal stands in for the refresh's notice.
        return output::emit(Err(error.into()), cli.json, &[]);
    }
    let acknowledged = matches!(refresh, skill::Refresh::Refreshed(_))
        && commands::skills::acknowledged(&mut ctx).unwrap_or(false);
    let notices: Vec<String> = refresh.notice(acknowledged).into_iter().collect();
    let result = commands::run(&cli.command, &mut ctx);
    output::emit(result, cli.json, &notices)
}
