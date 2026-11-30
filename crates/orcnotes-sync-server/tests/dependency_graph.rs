//! The sync service stays out of the CLI's, the core's, and the app's
//! dependency graphs (NFR-006, AC-009): none may reach the service or its HTTP
//! server.
//!
//! The graph comes from `Cargo.lock`, the workspace's resolved graph on every
//! platform, read as text. It needs no package cache and no network, so it
//! works on a fresh CI runner, where `cargo metadata --offline` can't resolve
//! other platforms' crates. The lock file lists dev-dependencies too, so this
//! is stricter than the normal graph alone.

use std::collections::{HashMap, HashSet};

const LOCK: &str = include_str!("../../../Cargo.lock");

/// Crates only the service brings in: the service, its HTTP server and
/// router, and its templates. A path to any of them from the CLI, the core,
/// or the app means the service has leaked into them.
const SERVER_ONLY: [&str; 5] = [
    "orcnotes-sync-server",
    "axum",
    "axum-core",
    "matchit",
    "askama",
];

/// The async runtime and HTTP stack the service runs on. The desktop app
/// already has them through Tauri, but the CLI and the core must not.
const ASYNC_SERVER: [&str; 2] = ["tokio", "hyper"];

mod given_the_workspaces_lock_file {
    use super::*;

    #[test]
    fn then_the_cli_reaches_no_server_crate() {
        let reached = reachable_from("orcnotes");

        assert!(
            SERVER_ONLY
                .iter()
                .chain(&ASYNC_SERVER)
                .all(|name| !reached.contains(*name)),
            "{reached:?}"
        );
    }

    #[test]
    fn then_the_core_reaches_no_server_crate() {
        let reached = reachable_from("orcnotes-core");

        assert!(
            SERVER_ONLY
                .iter()
                .chain(&ASYNC_SERVER)
                .all(|name| !reached.contains(*name)),
            "{reached:?}"
        );
    }

    #[test]
    fn then_the_desktop_app_reaches_no_service_crate() {
        let reached = reachable_from("orcnotes-desktop");

        assert!(
            SERVER_ONLY.iter().all(|name| !reached.contains(*name)),
            "{reached:?}"
        );
    }

    #[test]
    fn then_the_service_itself_reaches_axum() {
        // Guards the reader: a lock file it couldn't read would find nothing
        // anywhere, and the tests above would pass for the wrong reason.
        assert!(reachable_from("orcnotes-sync-server").contains("axum"));
    }
}

/// A package in the lock file: its name and version.
type Package = (String, String);

/// The names of every package `root` reaches in `Cargo.lock`, `root` left out.
fn reachable_from(root: &str) -> HashSet<String> {
    let packages = parse(LOCK);
    let versions = |name: &str| -> Vec<&String> {
        packages
            .keys()
            .filter(|(n, _)| n == name)
            .map(|(_, v)| v)
            .collect()
    };
    // A dependency is written `name` when one version is locked, or
    // `name version` (with a source after it) when several are.
    let resolve = |entry: &str| -> Package {
        let mut parts = entry.split(' ');
        let name = parts.next().expect("a dependency's name").to_string();
        let version = match parts.next() {
            Some(version) => version.to_string(),
            None => {
                let found = versions(&name);
                assert_eq!(found.len(), 1, "one locked version of {name}");
                found[0].clone()
            }
        };
        (name, version)
    };

    let start = {
        let found = versions(root);
        assert_eq!(found.len(), 1, "{root} is in the lock file once");
        (root.to_string(), found[0].clone())
    };
    let mut seen = HashSet::new();
    let mut queue = vec![start.clone()];
    while let Some(package) = queue.pop() {
        if !seen.insert(package.clone()) {
            continue;
        }
        let dependencies = packages
            .get(&package)
            .unwrap_or_else(|| panic!("{package:?} is in the lock file"));
        queue.extend(dependencies.iter().map(|entry| resolve(entry)));
    }
    seen.remove(&start);
    seen.into_iter().map(|(name, _)| name).collect()
}

/// Each `[[package]]` in `Cargo.lock` with the dependency entries it lists.
fn parse(lock: &str) -> HashMap<Package, Vec<String>> {
    let mut packages = HashMap::new();
    for block in lock.split("[[package]]").skip(1) {
        let field = |key: &str| -> String {
            block
                .lines()
                .find_map(|line| line.strip_prefix(&format!("{key} = \"")))
                .and_then(|rest| rest.strip_suffix('"'))
                .unwrap_or_else(|| panic!("a package's {key}"))
                .to_string()
        };
        let mut dependencies = Vec::new();
        let mut in_list = false;
        for line in block.lines() {
            let line = line.trim();
            if line.starts_with("dependencies = [") {
                in_list = true;
                continue;
            }
            if in_list {
                if line.starts_with(']') {
                    break;
                }
                dependencies.push(line.trim_end_matches(',').trim_matches('"').to_string());
            }
        }
        packages.insert((field("name"), field("version")), dependencies);
    }
    packages
}
