//! The product's names in one place (rename track FR-002). Code states a
//! name through these constants, and `tests/names.rs` checks that the places
//! that can't read them, such as the app's `tauri.conf.json`, the skill's
//! frontmatter, and the Cargo manifests, agree with them.

/// The product's name, as people read it.
pub const PRODUCT: &str = "Orc Notes";

/// The CLI's command.
pub const CLI: &str = "orcnotes";

/// The URL scheme of references (ADR 0003).
pub const SCHEME: &str = "orcnotes";

/// The link `orcnotes update` opens to hand an update to the app
/// (release-homebrew FR-011). No workspace's reference can be it: a
/// workspace reference never has an `update` segment.
pub const UPDATE_LINK: &str = "orcnotes://app/update";

/// The app's bundle identifier, which also names its data folder.
pub const IDENTIFIER: &str = "com.hexsis.orcnotes";

/// The database's file name inside the data folder.
pub const DATABASE_FILE: &str = "orcnotes.db";

/// The environment variable that replaces the data folder.
pub const DATA_DIR_ENV: &str = "ORCNOTES_DATA_DIR";

/// The skill's name, which also names the folder it installs into.
pub const SKILL: &str = "orcnotes";

/// The GitHub repository, `owner/name`.
pub const REPOSITORY: &str = "Hexsis-LLC/orc-notes";

/// The version the app, the CLI, and the skill share.
pub const VERSION: &str = crate::VERSION;

/// The names from before the rename, which the code still recognises: an
/// old data folder to move, old references and environment variables to
/// refuse with advice, and old binaries and skill copies left on a machine.
pub mod legacy {
    /// The product's old name.
    pub const PRODUCT: &str = "OR Notes";

    /// The CLI's old command.
    pub const CLI: &str = "ornotes";

    /// The old reference scheme.
    pub const SCHEME: &str = "ornotes";

    /// The old bundle identifier, which named the old data folder.
    pub const IDENTIFIER: &str = "com.exaby73.ornotes";

    /// The old database file's name.
    pub const DATABASE_FILE: &str = "ornotes.db";

    /// The prefix of every old environment variable, such as
    /// `ORNOTES_DATA_DIR`.
    pub const ENV_PREFIX: &str = "ORNOTES_";

    /// The old skill's name and folder.
    pub const SKILL: &str = "ornotes";

    /// The marker an old installed skill copy ends with.
    pub const SKILL_MARKER_PREFIX: &str = "<!-- ornotes-skill-version: ";
}
