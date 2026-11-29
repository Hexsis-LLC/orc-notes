//! The product's names in one place, for text that names them, such as the
//! setup prompt, so the rename to Orc Notes changes them here. The bundle's
//! name lives in the app's `tauri.conf.json`, and the crate and binary names
//! in the Cargo manifests.

/// The product's name, as people read it.
pub const PRODUCT: &str = "OR Notes";

/// The CLI's command.
pub const CLI: &str = "ornotes";

/// The URL scheme of references (ADR 0003).
pub const SCHEME: &str = "ornotes";

/// The version the app, the CLI, and the skill share.
pub const VERSION: &str = crate::VERSION;
