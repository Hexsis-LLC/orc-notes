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
                ErrorKind::DisplayHelp | ErrorKind::DisplayVersion => {
                    let _ = error.print();
                    ExitCode::SUCCESS
                }
                _ => output::usage_error(&error.render().to_string(), json),
            };
        }
    };
    // Before anything else, so a build that isn't the installed CLI never
    // reads or writes real data (FR-005). `--help` and `--version` return above.
    if let Err(error) = skill::ensure_installed_cli() {
        return output::emit(Err(error.into()), cli.json, &[]);
    }
    let mut ctx = context::Context::new(&cli);
    let mut notices: Vec<String> = Vec::new();
    // `skills install` and `skills status` handle the installed copy themselves.
    if !matches!(cli.command, cli::Command::Skills(_)) {
        notices.extend(skill::refresh());
    }
    let result = commands::run(&cli.command, &mut ctx);
    output::emit(result, cli.json, &notices)
}
