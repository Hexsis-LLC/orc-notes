//! The workspace-delete track's release gate (FR-025, AC-014): no release
//! carries `orcnotes workspace delete` before deleting everywhere is built.
//! With the command in the tree, the check requires the `workspace.delete`
//! operation, the sync service's `erase_workspace`, and the receiver's
//! `apply_workspace_delete`, read from stand-in trees.

use release_tools::release_gate;
use std::path::Path;

const COMMAND: &str = "crates/orcnotes/src/cli.rs";
const OPERATION: &str = "crates/orcnotes-core/src/sync/operation.rs";
const ERASE: &str = "crates/orcnotes-sync-server/src/ops.rs";
const RECEIVER: &str = "crates/orcnotes-core/src/sync/receive.rs";

mod given_a_tree_without_the_command {
    use super::*;

    #[test]
    fn when_it_is_checked_then_it_passes() {
        let tree = tree(&[(COMMAND, without_command())]);
        assert!(release_gate::check(tree.path()).is_ok());
    }
}

mod given_a_tree_with_the_command_alone {
    use super::*;

    fn act() -> String {
        let tree = tree(&[(COMMAND, with_command())]);
        release_gate::check(tree.path()).unwrap_err().0
    }

    #[test]
    fn then_it_names_the_missing_operation() {
        assert!(act().contains("the `workspace.delete` operation"));
    }

    #[test]
    fn then_it_names_the_missing_erase() {
        assert!(act().contains("the sync service's `erase_workspace`"));
    }

    #[test]
    fn then_it_names_the_missing_receiver() {
        assert!(act().contains("the receiver's `apply_workspace_delete`"));
    }

    #[test]
    fn then_it_says_the_release_gate_holds() {
        assert!(act().contains("workspace-delete track's release gate"));
    }
}

mod given_a_tree_with_the_command_and_all_three {
    use super::*;

    #[test]
    fn when_it_is_checked_then_it_passes() {
        let tree = tree(&full());
        assert!(release_gate::check(tree.path()).is_ok());
    }
}

mod given_a_tree_with_the_command_and_two_of_the_three {
    use super::*;

    #[test]
    fn when_the_operation_is_missing_then_it_is_refused_naming_only_it() {
        let message = refusal_without(OPERATION);
        assert!(message.contains("`workspace.delete`") && !message.contains("`erase_workspace`"));
    }

    #[test]
    fn when_the_erase_is_missing_then_it_is_refused_naming_only_it() {
        let message = refusal_without(ERASE);
        assert!(message.contains("`erase_workspace`") && !message.contains("`workspace.delete`"));
    }

    #[test]
    fn when_the_receiver_is_missing_then_it_is_refused_naming_only_it() {
        let message = refusal_without(RECEIVER);
        assert!(
            message.contains("`apply_workspace_delete`") && !message.contains("`erase_workspace`")
        );
    }
}

mod given_a_delete_variant_in_another_enum {
    use super::*;

    #[test]
    fn when_it_is_checked_then_it_passes() {
        let cli = format!(
            "{}\npub enum SessionCommand {{\n    Delete {{\n        name: String,\n    }},\n}}\n",
            without_command()
        );
        let tree = tree(&[(COMMAND, cli.as_str())]);
        assert!(release_gate::check(tree.path()).is_ok());
    }
}

mod given_a_tree_without_the_cli {
    use super::*;

    #[test]
    fn when_it_is_checked_then_it_is_refused_as_unable_to_tell() {
        let tree = tree(&[(OPERATION, "pub enum Operation {}\n")]);
        let message = release_gate::check(tree.path()).unwrap_err().0;
        assert!(message.contains("can't tell whether the tree has `orcnotes workspace delete`"));
    }
}

mod given_a_cli_without_the_workspace_enum {
    use super::*;

    #[test]
    fn when_it_is_checked_then_it_is_refused_as_unable_to_tell() {
        let tree = tree(&[(COMMAND, "pub enum Command {\n    Init,\n}\n")]);
        let message = release_gate::check(tree.path()).unwrap_err().0;
        assert!(message.contains("has no `pub enum WorkspaceCommand {`"));
    }
}

mod given_the_command_used_outside_the_enum_it_is_looked_for_in {
    use super::*;

    #[test]
    fn when_it_is_checked_then_it_is_refused() {
        let tree = tree(&[
            (COMMAND, without_command()),
            (
                "crates/orcnotes/src/commands/workspace.rs",
                "WorkspaceCommand::Delete { name } => delete(name, ctx),\n",
            ),
        ]);
        let message = release_gate::check(tree.path()).unwrap_err().0;
        assert!(message.contains("workspace-delete track's release gate holds"));
    }
}

// --- Utilities ---

/// A temporary tree holding `files`, each path relative to its root.
fn tree(files: &[(&str, &str)]) -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    for (path, text) in files {
        write(dir.path(), path, text);
    }
    dir
}

fn write(root: &Path, path: &str, text: &str) {
    let path = root.join(path);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, text).unwrap();
}

fn without_command() -> &'static str {
    "pub enum WorkspaceCommand {\n    /// List every workspace.\n    List,\n    Link {\n        name: String,\n    },\n}\n"
}

fn with_command() -> &'static str {
    "pub enum WorkspaceCommand {\n    /// List every workspace.\n    List,\n    /// Delete a workspace.\n    Delete {\n        /// The workspace's name.\n        name: String,\n    },\n}\n"
}

/// Every marker: the command, the operation, the erase, and the receiver.
fn full() -> Vec<(&'static str, &'static str)> {
    vec![
        (COMMAND, with_command()),
        (
            OPERATION,
            "pub enum Operation {\n    #[serde(rename = \"workspace.delete\")]\n    WorkspaceDelete(Body<WorkspaceDelete>),\n}\n",
        ),
        (ERASE, "pub fn erase_workspace(tx: &Transaction) {}\n"),
        (
            RECEIVER,
            "pub fn apply_workspace_delete(tx: &Transaction) {}\n",
        ),
    ]
}

fn refusal_without(missing: &str) -> String {
    let files: Vec<_> = full()
        .into_iter()
        .filter(|(path, _)| *path != missing)
        .collect();
    let tree = tree(&files);
    release_gate::check(tree.path()).unwrap_err().0
}
