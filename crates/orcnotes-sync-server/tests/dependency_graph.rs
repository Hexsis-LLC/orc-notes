//! The sync service stays out of the CLI's and the app's dependency graphs
//! (NFR-006, AC-009): neither may depend on it or on its HTTP server.

use serde_json::Value;
use std::collections::{HashMap, HashSet};
use std::process::Command;

/// Crates only the service may bring in.
const SERVICE_ONLY: [&str; 2] = ["orcnotes-sync-server", "axum"];

mod given_the_workspace_metadata {
    use super::*;

    #[test]
    fn then_the_cli_depends_on_no_service_crate() {
        let reached = reachable_from("orcnotes");

        assert!(
            SERVICE_ONLY.iter().all(|name| !reached.contains(*name)),
            "{reached:?}"
        );
    }

    #[test]
    fn then_the_desktop_app_depends_on_no_service_crate() {
        let reached = reachable_from("orcnotes-desktop");

        assert!(SERVICE_ONLY.iter().all(|name| !reached.contains(*name)));
    }

    #[test]
    fn then_the_core_depends_on_no_service_crate() {
        let reached = reachable_from("orcnotes-core");

        assert!(SERVICE_ONLY.iter().all(|name| !reached.contains(*name)));
    }
}

/// The names of every package `root` reaches through normal and build
/// dependencies, on every target.
fn reachable_from(root: &str) -> HashSet<String> {
    let output = Command::new(env!("CARGO"))
        .args(["metadata", "--format-version", "1", "--locked", "--offline"])
        .current_dir(env!("CARGO_MANIFEST_DIR"))
        .output()
        .expect("cargo metadata runs");
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let metadata: Value = serde_json::from_slice(&output.stdout).expect("metadata is JSON");

    let names: HashMap<&str, &str> = metadata["packages"]
        .as_array()
        .expect("packages")
        .iter()
        .map(|package| {
            (
                package["id"].as_str().expect("an id"),
                package["name"].as_str().expect("a name"),
            )
        })
        .collect();
    let nodes: HashMap<&str, Vec<&str>> = metadata["resolve"]["nodes"]
        .as_array()
        .expect("nodes")
        .iter()
        .map(|node| {
            let deps = node["deps"]
                .as_array()
                .expect("deps")
                .iter()
                .filter(|dep| {
                    dep["dep_kinds"]
                        .as_array()
                        .expect("dep kinds")
                        .iter()
                        .any(|kind| kind["kind"].is_null() || kind["kind"] == "build")
                })
                .map(|dep| dep["pkg"].as_str().expect("a package id"))
                .collect();
            (node["id"].as_str().expect("an id"), deps)
        })
        .collect();

    let start = names
        .iter()
        .find(|(_, name)| **name == root)
        .map(|(id, _)| *id)
        .unwrap_or_else(|| panic!("{root} is in the workspace"));
    let mut seen = HashSet::new();
    let mut queue = vec![start];
    while let Some(id) = queue.pop() {
        if !seen.insert(id) {
            continue;
        }
        queue.extend(nodes.get(id).into_iter().flatten().copied());
    }
    seen.remove(start);
    seen.into_iter().map(|id| names[id].to_string()).collect()
}
