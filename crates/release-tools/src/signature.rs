//! Checks an update's signature the way the app's updater will, before the
//! release publishes it.
//!
//! Tauri writes both keys and signatures as base64 of minisign's text
//! formats: the public key the app embeds is base64 of the `.pub` file, and
//! each `.sig` file holds base64 of the signature file. A release signed with
//! a key that doesn't match the app's public key would leave every installed
//! app unable to update, so the release checks it first.

use crate::{Error, Result};
use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use minisign_verify::{PublicKey, Signature};

fn decode_base64_text(what: &str, value: &str) -> Result<String> {
    let bytes = STANDARD.decode(value.trim()).map_err(|error| {
        Error::new(format!(
            "the {what} isn't base64 as Tauri writes it ({error})"
        ))
    })?;
    String::from_utf8(bytes).map_err(|_| {
        Error::new(format!(
            "the {what} doesn't decode to minisign's text format"
        ))
    })
}

/// Checks that `signature`, the contents of a `.sig` file, signs `data` with
/// the key whose public half is `public_key`, as the app embeds it.
pub fn verify(public_key: &str, signature: &str, data: &[u8]) -> Result<()> {
    let key_text = decode_base64_text("public key", public_key)?;
    let key = PublicKey::decode(&key_text).map_err(|error| {
        Error::new(format!(
            "the public key isn't a minisign public key ({error})"
        ))
    })?;
    let signature_text = decode_base64_text("signature", signature)?;
    let signature = Signature::decode(&signature_text).map_err(|error| {
        Error::new(format!(
            "the signature isn't a minisign signature ({error})"
        ))
    })?;
    key.verify(data, &signature, false).map_err(|error| {
        Error::new(format!(
            "the signature doesn't verify with the app's public key ({error}): sign the release with the private key that matches `UPDATER_PUBLIC_KEY`, or the installed apps can't update"
        ))
    })
}
