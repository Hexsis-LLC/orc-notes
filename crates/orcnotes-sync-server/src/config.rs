//! The service's settings, read only from environment variables. Every
//! refusal names the variable and what to set it to.

use std::fmt;
use std::net::{IpAddr, SocketAddr};
use std::path::PathBuf;

pub const ADMIN_SECRET: &str = "ORCNOTES_SYNC_ADMIN_SECRET";
pub const PUBLIC_URL: &str = "ORCNOTES_SYNC_PUBLIC_URL";
pub const DATA_DIR: &str = "ORCNOTES_SYNC_DATA_DIR";
pub const PORT: &str = "ORCNOTES_SYNC_PORT";
pub const BIND: &str = "ORCNOTES_SYNC_BIND";
pub const TRUST_PROXY: &str = "ORCNOTES_SYNC_TRUST_PROXY";
pub const BACKUP_KEEP: &str = "ORCNOTES_SYNC_BACKUP_KEEP";

/// The shortest admin secret the service accepts, in characters. Sign-in
/// never locks, so the secret's entropy is the whole defence against
/// guessing: 64 characters is what `openssl rand -hex 32` makes, 256 bits.
pub const SECRET_MIN_CHARS: usize = 64;
pub const DEFAULT_PORT: u16 = 8080;
pub const DEFAULT_BACKUP_KEEP: usize = 7;

/// The admin secret. Its `Debug` never shows it, and only its SHA-256 digest
/// outlives start-up.
pub struct AdminSecret(String);

impl AdminSecret {
    pub fn expose(&self) -> &str {
        &self.0
    }
}

impl fmt::Debug for AdminSecret {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("AdminSecret(..)")
    }
}

#[derive(Debug)]
pub struct Config {
    pub admin_secret: AdminSecret,
    /// The address machines use, without a trailing slash.
    pub public_url: String,
    pub data_dir: PathBuf,
    pub bind: IpAddr,
    pub port: u16,
    pub trust_proxy: bool,
    pub backup_keep: usize,
}

/// Why the settings were refused. The message is the whole advice.
#[derive(Debug, PartialEq, Eq)]
pub struct ConfigError(pub String);

impl fmt::Display for ConfigError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for ConfigError {}

impl Config {
    /// Reads the settings through `var`, which returns a variable's value.
    pub fn from_env(var: impl Fn(&str) -> Option<String>) -> Result<Config, ConfigError> {
        let secret = var(ADMIN_SECRET).unwrap_or_default();
        if secret.is_empty() {
            return Err(ConfigError(format!(
                "{ADMIN_SECRET} isn't set. Set it to the output of `openssl rand -hex 32`, at least {SECRET_MIN_CHARS} random characters; you sign in to the web UI with it."
            )));
        }
        if secret.trim().is_empty() {
            return Err(ConfigError(format!(
                "{ADMIN_SECRET} is blank. Set it to the output of `openssl rand -hex 32`, at least {SECRET_MIN_CHARS} random characters."
            )));
        }
        if secret.trim() != secret {
            return Err(ConfigError(format!(
                "{ADMIN_SECRET} starts or ends with spaces or line breaks. Set it without them, such as the output of `openssl rand -hex 32`; a sign-in form wouldn't keep them."
            )));
        }
        let chars = secret.chars().count();
        if chars < SECRET_MIN_CHARS {
            return Err(ConfigError(format!(
                "{ADMIN_SECRET} is {chars} characters long; it must be at least {SECRET_MIN_CHARS}, because sign-in never locks and the secret alone keeps guessing out. Set it to the output of `openssl rand -hex 32`, which is 64 random hex characters."
            )));
        }

        let public_url = public_url(var(PUBLIC_URL))?;

        let data_dir = match var(DATA_DIR) {
            Some(dir) if !dir.trim().is_empty() => PathBuf::from(dir),
            _ => {
                return Err(ConfigError(format!(
                    "{DATA_DIR} isn't set. Set it to the folder that holds the service's database and backups, such as `/data` in the image."
                )));
            }
        };

        let port = match var(PORT) {
            None => DEFAULT_PORT,
            Some(text) => match text.trim().parse::<u16>() {
                Ok(port) if port > 0 => port,
                _ => {
                    return Err(ConfigError(format!(
                        "{PORT} is `{text}`; set it to a port number from 1 to 65535, or leave it unset for {DEFAULT_PORT}."
                    )));
                }
            },
        };

        let bind = match var(BIND) {
            None => IpAddr::from([0, 0, 0, 0]),
            Some(text) => text.trim().parse().map_err(|_| {
                ConfigError(format!(
                    "{BIND} is `{text}`; set it to an IP address to listen on, such as `0.0.0.0` or `127.0.0.1`, or leave it unset for `0.0.0.0`."
                ))
            })?,
        };

        let trust_proxy = match var(TRUST_PROXY).as_deref().map(str::trim) {
            None => false,
            Some("true") => true,
            Some("false") => false,
            Some(other) => {
                return Err(ConfigError(format!(
                    "{TRUST_PROXY} is `{other}`; set it to `true` behind a reverse proxy such as Traefik, or `false`."
                )));
            }
        };

        let backup_keep = match var(BACKUP_KEEP) {
            None => DEFAULT_BACKUP_KEEP,
            Some(text) => match text.trim().parse::<usize>() {
                Ok(keep) if keep >= 1 => keep,
                _ => {
                    return Err(ConfigError(format!(
                        "{BACKUP_KEEP} is `{text}`; set it to how many nightly backups to keep, 1 or more, or leave it unset for {DEFAULT_BACKUP_KEEP}."
                    )));
                }
            },
        };

        Ok(Config {
            admin_secret: AdminSecret(secret),
            public_url,
            data_dir,
            bind,
            port,
            trust_proxy,
            backup_keep,
        })
    }
}

/// The address `orcnotes-sync healthcheck` asks for `/healthz`: the port the
/// service listens on, at the address it binds, or the loopback address when
/// it binds every address (`0.0.0.0` or `::`).
pub fn health_address(bind: Option<&str>, port: Option<&str>) -> Result<SocketAddr, ConfigError> {
    let ip = match bind.map(str::trim) {
        None => IpAddr::from([127, 0, 0, 1]),
        Some(text) => match text.parse::<IpAddr>() {
            Ok(IpAddr::V4(ip)) if ip.is_unspecified() => IpAddr::from([127, 0, 0, 1]),
            Ok(IpAddr::V6(ip)) if ip.is_unspecified() => IpAddr::V6(std::net::Ipv6Addr::LOCALHOST),
            Ok(ip) => ip,
            Err(_) => {
                return Err(ConfigError(format!(
                    "{BIND} is `{text}`; set it to an IP address to listen on, such as `0.0.0.0` or `127.0.0.1`, or leave it unset for `0.0.0.0`."
                )));
            }
        },
    };
    let port = match port.map(str::trim) {
        None => DEFAULT_PORT,
        Some(text) => match text.parse::<u16>() {
            Ok(port) if port > 0 => port,
            _ => {
                return Err(ConfigError(format!(
                    "{PORT} is `{text}`; set it to a port number from 1 to 65535, or leave it unset for {DEFAULT_PORT}."
                )));
            }
        },
    };
    Ok(SocketAddr::new(ip, port))
}

/// Checks the public URL: `https://`, or `http://` on a loopback host for
/// trying the service locally. Machines refuse any other plain-HTTP address.
fn public_url(value: Option<String>) -> Result<String, ConfigError> {
    let advice = format!(
        "Set {PUBLIC_URL} to the https:// address your machines use, such as `https://sync.example.com`, or `http://localhost:8080` to try the service on this machine."
    );
    let Some(raw) = value
        .map(|v| v.trim().to_string())
        .filter(|v| !v.is_empty())
    else {
        return Err(ConfigError(format!("{PUBLIC_URL} isn't set. {advice}")));
    };
    let url = raw.trim_end_matches('/').to_string();
    let (scheme, rest) = url.split_once("://").ok_or_else(|| {
        ConfigError(format!(
            "{PUBLIC_URL} is `{raw}`, which isn't a URL. {advice}"
        ))
    })?;
    let authority = rest.split(['/', '?', '#']).next().unwrap_or_default();
    let host = host_of(authority);
    if host.is_empty() || authority.contains('@') || url.contains(char::is_whitespace) {
        return Err(ConfigError(format!(
            "{PUBLIC_URL} is `{raw}`, which isn't a URL. {advice}"
        )));
    }
    match scheme {
        "https" => Ok(url),
        "http" if is_loopback(host) => Ok(url),
        "http" => Err(ConfigError(format!(
            "{PUBLIC_URL} is `{raw}`, a plain http:// address. Machines connect only over HTTPS, except to localhost. {advice}"
        ))),
        _ => Err(ConfigError(format!(
            "{PUBLIC_URL} is `{raw}`, which isn't an http:// or https:// address. {advice}"
        ))),
    }
}

fn host_of(authority: &str) -> &str {
    if let Some(rest) = authority.strip_prefix('[') {
        return rest.split(']').next().unwrap_or_default();
    }
    authority.split(':').next().unwrap_or_default()
}

fn is_loopback(host: &str) -> bool {
    host.eq_ignore_ascii_case("localhost")
        || host
            .parse::<IpAddr>()
            .map(|ip| ip.is_loopback())
            .unwrap_or(false)
}
