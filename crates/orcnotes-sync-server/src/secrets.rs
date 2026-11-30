//! Random tokens, their hashes, and comparing secrets in constant time
//! ([ADR 0018](../../../docs/adr/0018-sync-machine-tokens-and-admin-secret.md)).

use sha2::{Digest, Sha256};
use subtle::ConstantTimeEq;

/// The prefix of a one-time connect token.
pub const CONNECT_PREFIX: &str = "ocs_connect_";
/// The prefix of a machine's own token.
pub const MACHINE_PREFIX: &str = "ocs_machine_";

/// 32 random bytes from the operating system, in lowercase hex.
pub fn random_hex() -> String {
    let mut bytes = [0u8; 32];
    getrandom::fill(&mut bytes).expect("the operating system's random source");
    hex(&bytes)
}

/// A new connect token.
pub fn connect_token() -> String {
    format!("{CONNECT_PREFIX}{}", random_hex())
}

/// A new machine token.
pub fn machine_token() -> String {
    format!("{MACHINE_PREFIX}{}", random_hex())
}

/// The SHA-256 of `text`, in lowercase hex: what the service stores in place
/// of a token or a cookie.
pub fn hash(text: &str) -> String {
    hex(&Sha256::digest(text.as_bytes()))
}

/// The SHA-256 of `text` as bytes.
pub fn digest(text: &str) -> [u8; 32] {
    Sha256::digest(text.as_bytes()).into()
}

/// Whether two digests are equal, in constant time.
pub fn digests_equal(a: &[u8; 32], b: &[u8; 32]) -> bool {
    a.ct_eq(b).into()
}

/// Whether two short strings, such as CSRF tokens, are equal. Compares their
/// digests in constant time, so neither their content nor where they differ
/// shows in the timing.
pub fn equal(a: &str, b: &str) -> bool {
    digests_equal(&digest(a), &digest(b))
}

fn hex(bytes: &[u8]) -> String {
    const DIGITS: &[u8; 16] = b"0123456789abcdef";
    let mut out = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        out.push(DIGITS[(byte >> 4) as usize] as char);
        out.push(DIGITS[(byte & 0x0f) as usize] as char);
    }
    out
}
