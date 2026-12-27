//! Runs the built CLI with a pseudo-terminal as its standard input and,
//! when asked, its standard output, so the tests of commands only a person
//! completes see a terminal (workspace-delete NFR-003). The pseudo-terminal
//! comes from `nix`'s `openpty`, a test-only dependency.

use std::io::{Read, Write};
use std::path::Path;
use std::process::{Command, Stdio};

use super::{Env, built_binary, inherited_variables};

/// What one run at a pseudo-terminal printed.
#[derive(Debug)]
pub struct TerminalRun {
    pub code: i32,
    /// What reached the terminal: the command's output when standard output
    /// is the terminal, and the echo of what was typed, with `\r\n` turned
    /// into `\n`.
    pub terminal: String,
    /// Standard output when it isn't the terminal.
    pub stdout: String,
    pub stderr: String,
}

/// Whether standard output is the terminal too, or a pipe.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Stdout {
    Terminal,
    Pipe,
}

/// Runs `orcnotes args` in `dir` with `env`'s folders, typing `typed` at
/// the pseudo-terminal that is its standard input.
pub fn run_at_terminal(
    env: &Env,
    dir: &Path,
    args: &[&str],
    typed: &[u8],
    stdout: Stdout,
) -> TerminalRun {
    run(env, dir, args, typed, Stdin::Terminal, stdout)
}

/// Runs `orcnotes args` in `dir` with `env`'s folders, its standard output
/// the pseudo-terminal and `piped` written to its standard input, a pipe.
pub fn run_piped_to_terminal(env: &Env, dir: &Path, args: &[&str], piped: &[u8]) -> TerminalRun {
    run(env, dir, args, piped, Stdin::Pipe, Stdout::Terminal)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Stdin {
    Terminal,
    Pipe,
}

fn run(
    env: &Env,
    dir: &Path,
    args: &[&str],
    typed: &[u8],
    stdin: Stdin,
    stdout: Stdout,
) -> TerminalRun {
    let pty = nix::pty::openpty(None, None).unwrap();
    let master = std::fs::File::from(pty.master);
    let mut command = Command::new(built_binary());
    command
        .args(args)
        .current_dir(dir)
        .env("HOME", env.home())
        .env("USERPROFILE", env.home())
        .env("XDG_DATA_HOME", env.app_data())
        .env("CLAUDE_CONFIG_DIR", &env.claude)
        .env("PATH", &env.bin)
        .env("ORCNOTES_DATA_DIR", &env.data)
        .stderr(Stdio::piped());
    match stdin {
        Stdin::Terminal => command.stdin(Stdio::from(pty.slave.try_clone().unwrap())),
        Stdin::Pipe => command.stdin(Stdio::piped()),
    };
    for name in inherited_variables() {
        command.env_remove(name);
    }
    match stdout {
        Stdout::Terminal => command.stdout(Stdio::from(pty.slave.try_clone().unwrap())),
        Stdout::Pipe => command.stdout(Stdio::piped()),
    };
    let mut child = command.spawn().unwrap();
    // The command holds its own copies of the terminal's slave end until it
    // is dropped; only when every copy is closed does reading the master
    // end at the child's exit.
    drop(command);
    drop(pty.slave);
    let mut writer = master.try_clone().unwrap();
    match child.stdin.take() {
        // A command that refuses before reading may close the pipe first.
        Some(mut pipe) => drop(pipe.write_all(typed)),
        None => writer.write_all(typed).unwrap(),
    }
    let mut reader = master;
    let collected = std::thread::spawn(move || {
        let mut out = Vec::new();
        let mut buffer = [0u8; 4096];
        // Ends when the last end of the terminal the child held closes: 0
        // on macOS, an error (EIO) on Linux.
        while let Ok(read) = reader.read(&mut buffer) {
            if read == 0 {
                break;
            }
            out.extend_from_slice(&buffer[..read]);
        }
        out
    });
    let output = child.wait_with_output().unwrap();
    drop(writer);
    let terminal = collected.join().unwrap();
    TerminalRun {
        code: output.status.code().unwrap_or(-1),
        terminal: String::from_utf8_lossy(&terminal).replace("\r\n", "\n"),
        stdout: String::from_utf8_lossy(&output.stdout).into_owned(),
        stderr: String::from_utf8_lossy(&output.stderr).into_owned(),
    }
}
