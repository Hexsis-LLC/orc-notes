//! The product's names in one place (rename track FR-002). Code states a
//! name through these constants, and `tests/names.rs` checks that the places
//! that can't read them, such as the app's `tauri.conf.json`, the skill's
//! frontmatter, and the Cargo manifests, agree with them.

/// The product's name, as people read it.
pub const PRODUCT: &str = "OR Notes";

/// The CLI's command.
pub const CLI: &str = "ornotes";

/// The URL scheme of references (ADR 0003).
pub const SCHEME: &str = "ornotes";

/// The app's bundle identifier, which also names its data folder.
pub const IDENTIFIER: &str = "com.exaby73.ornotes";

/// The database's file name inside the data folder.
pub const DATABASE_FILE: &str = "ornotes.db";

/// The environment variable that replaces the data folder.
pub const DATA_DIR_ENV: &str = "ORNOTES_DATA_DIR";

/// The skill's name, which also names the folder it installs into.
pub const SKILL: &str = "ornotes";

/// The GitHub repository, `owner/name`.
pub const REPOSITORY: &str = "exaby73/or-notes";

/// The version the app, the CLI, and the skill share.
pub const VERSION: &str = crate::VERSION;
