//! `orcnotes-sync`: the Orc Notes sync service.
//!
//! - `orcnotes-sync serve` runs it, with its settings from the environment.
//! - `orcnotes-sync healthcheck` asks the running service on this machine's
//!   port for `/healthz` and exits 0 when it answers `ok`, so the image needs
//!   no curl.

use orcnotes_sync_server::{Options, VERSION, config};
use std::io::{Read, Write};
use std::net::TcpStream;
use std::process::ExitCode;
use std::time::Duration;

const USAGE: &str = "Usage: orcnotes-sync <serve|healthcheck|unlock|--version|--help>

  serve        Run the sync service. Settings come from the environment:
                 ORCNOTES_SYNC_ADMIN_SECRET  required, at least 32 characters
                 ORCNOTES_SYNC_PUBLIC_URL    required, the https:// address machines use
                 ORCNOTES_SYNC_DATA_DIR      required, the folder for its database and backups
                 ORCNOTES_SYNC_PORT          default 8080
                 ORCNOTES_SYNC_BIND          default 0.0.0.0
                 ORCNOTES_SYNC_TRUST_PROXY   true behind a reverse proxy; default false
                 ORCNOTES_SYNC_BACKUP_KEEP   nightly backups to keep; default 7
  healthcheck  Exit 0 when the service on this machine answers /healthz, 1 otherwise.
  unlock       Lift every sign-in lockout, beside the running service. Reads
               ORCNOTES_SYNC_DATA_DIR. In Docker: docker exec <container> /orcnotes-sync unlock";

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args
        .iter()
        .map(String::as_str)
        .collect::<Vec<_>>()
        .as_slice()
    {
        ["serve"] => serve(),
        ["healthcheck"] => healthcheck(),
        ["unlock"] => unlock(),
        ["--version"] | ["-V"] => {
            println!("orcnotes-sync {VERSION}");
            ExitCode::SUCCESS
        }
        ["--help"] | ["-h"] => {
            println!("{USAGE}");
            ExitCode::SUCCESS
        }
        _ => {
            eprintln!("{USAGE}");
            ExitCode::from(2)
        }
    }
}

fn serve() -> ExitCode {
    let config = match config::Config::from_env(|name| std::env::var(name).ok()) {
        Ok(config) => config,
        Err(error) => {
            eprintln!("error: {error}");
            return ExitCode::FAILURE;
        }
    };
    let runtime = match tokio::runtime::Runtime::new() {
        Ok(runtime) => runtime,
        Err(error) => {
            eprintln!("error: couldn't start the async runtime: {error}");
            return ExitCode::FAILURE;
        }
    };
    runtime.block_on(async move {
        let running = match orcnotes_sync_server::start(config, Options::default()).await {
            Ok(running) => running,
            Err(error) => {
                eprintln!("error: {error}");
                return ExitCode::FAILURE;
            }
        };
        let stopper = running.stopper();
        tokio::spawn(async move {
            wait_for_signal().await;
            let _ = stopper.send(true);
        });
        match running.wait().await {
            Ok(()) => ExitCode::SUCCESS,
            Err(error) => {
                eprintln!("error: the service stopped: {error}");
                ExitCode::FAILURE
            }
        }
    })
}

async fn wait_for_signal() {
    #[cfg(unix)]
    {
        use tokio::signal::unix::{SignalKind, signal};
        let mut terminate = match signal(SignalKind::terminate()) {
            Ok(terminate) => terminate,
            Err(_) => {
                let _ = tokio::signal::ctrl_c().await;
                return;
            }
        };
        tokio::select! {
            _ = tokio::signal::ctrl_c() => {}
            _ = terminate.recv() => {}
        }
    }
    #[cfg(not(unix))]
    {
        let _ = tokio::signal::ctrl_c().await;
    }
}

fn unlock() -> ExitCode {
    let Some(dir) = std::env::var(config::DATA_DIR)
        .ok()
        .filter(|dir| !dir.trim().is_empty())
    else {
        eprintln!(
            "error: {} isn't set. Set it to the service's data folder, `/data` in the image.",
            config::DATA_DIR
        );
        return ExitCode::FAILURE;
    };
    match orcnotes_sync_server::unlock(std::path::Path::new(&dir), time::OffsetDateTime::now_utc())
    {
        Ok(lifted) => {
            println!("Lifted {lifted} sign-in lockouts.");
            ExitCode::SUCCESS
        }
        Err(error) => {
            eprintln!("error: {error}");
            ExitCode::FAILURE
        }
    }
}

fn healthcheck() -> ExitCode {
    let addr = match config::health_address(
        std::env::var(config::BIND).ok().as_deref(),
        std::env::var(config::PORT).ok().as_deref(),
    ) {
        Ok(addr) => addr,
        Err(error) => {
            eprintln!("error: {error}");
            return ExitCode::FAILURE;
        }
    };
    let answered = (|| -> std::io::Result<bool> {
        let mut stream = TcpStream::connect_timeout(&addr, Duration::from_secs(3))?;
        stream.set_read_timeout(Some(Duration::from_secs(3)))?;
        stream.set_write_timeout(Some(Duration::from_secs(3)))?;
        stream
            .write_all(b"GET /healthz HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\n\r\n")?;
        let mut answer = Vec::new();
        stream.take(4096).read_to_end(&mut answer)?;
        let answer = String::from_utf8_lossy(&answer);
        Ok(answer.starts_with("HTTP/1.1 200") && answer.trim_end().ends_with("ok"))
    })();
    match answered {
        Ok(true) => ExitCode::SUCCESS,
        Ok(false) => {
            eprintln!("orcnotes-sync at {addr} isn't healthy");
            ExitCode::FAILURE
        }
        Err(error) => {
            eprintln!("orcnotes-sync at {addr} didn't answer: {error}");
            ExitCode::FAILURE
        }
    }
}
