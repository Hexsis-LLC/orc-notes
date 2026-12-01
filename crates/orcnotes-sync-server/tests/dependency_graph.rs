//! The sync service stays out of the CLI's, the core's, and the app's
//! dependency graphs (NFR-006, AC-009): none may reach the service or its HTTP
//! server.
//!
//! The graph comes from `Cargo.lock`, the workspace's resolved graph on every
//! platform, read as text. It needs no package cache and no network, so it
//! works on a fresh CI runner, where `cargo metadata --offline` can't resolve
//! other platforms' crates.
//!
//! The lock file also lists a workspace member's dev-dependencies, which
//! never reach what it builds: the CLI's tests start the service in process
//! (sync-service AC-012). So for each workspace member the walk follows only
//! the dependencies its `Cargo.toml` declares outside `[dev-dependencies]`;
//! the lock file's entries for registry crates hold no dev-dependencies.

use std::collections::{HashMap, HashSet};

const LOCK: &str = include_str!("../../../Cargo.lock");

/// Each workspace member's manifest, by package name.
const MEMBERS: &[(&str, &str)] = &[
    ("orcnotes", include_str!("../../orcnotes/Cargo.toml")),
    (
        "orcnotes-core",
        include_str!("../../orcnotes-core/Cargo.toml"),
    ),
    (
        "orcnotes-sync-client",
        include_str!("../../orcnotes-sync-client/Cargo.toml"),
    ),
    ("orcnotes-sync-server", include_str!("../Cargo.toml")),
    (
        "orcnotes-desktop",
        include_str!("../../../apps/desktop/src-tauri/Cargo.toml"),
    ),
    (
        "release-tools",
        include_str!("../../release-tools/Cargo.toml"),
    ),
];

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
    fn then_the_sync_client_reaches_no_server_crate() {
        let reached = reachable_from("orcnotes-sync-client");

        assert!(
            SERVER_ONLY
                .iter()
                .chain(&ASYNC_SERVER)
                .all(|name| !reached.contains(*name)),
            "{reached:?}"
        );
    }

    #[test]
    fn then_the_cli_still_reaches_its_sync_client() {
        // Guards the member reader: a manifest it couldn't read would leave
        // the CLI with no dependencies, and the tests above would pass for
        // the wrong reason.
        assert!(reachable_from("orcnotes").contains("orcnotes-sync-client"));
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
        let built = MEMBERS
            .iter()
            .find(|(name, _)| *name == package.0)
            .map(|(_, manifest)| built_dependencies(manifest));
        queue.extend(
            dependencies
                .iter()
                .map(|entry| resolve(entry))
                .filter(|(name, _)| built.as_ref().is_none_or(|built| built.contains(name))),
        );
    }
    seen.remove(&start);
    seen.into_iter().map(|(name, _)| name).collect()
}

/// The packages a workspace member's manifest depends on outside
/// `[dev-dependencies]`: `[dependencies]`, `[build-dependencies]`, and their
/// `[target.….dependencies]` forms. A `package = "…"` rename names the
/// package it points at.
fn built_dependencies(manifest: &str) -> HashSet<String> {
    let mut names = HashSet::new();
    let mut in_built = false;
    for line in manifest.lines() {
        let line = line.trim();
        if line.starts_with('[') {
            let table = line.trim_matches(['[', ']']);
            in_built = !table.ends_with("dev-dependencies")
                && (table.ends_with("dependencies") || table.ends_with("build-dependencies"));
            continue;
        }
        if !in_built || line.is_empty() || line.starts_with('#') {
            continue;
        }
        let Some((key, value)) = line.split_once('=') else {
            continue;
        };
        let key = key.trim().trim_end_matches(".workspace").to_string();
        let package = value
            .split("package = \"")
            .nth(1)
            .and_then(|rest| rest.split('"').next())
            .map(str::to_string)
            .unwrap_or(key);
        names.insert(package);
    }
    assert!(
        !names.is_empty(),
        "a member with no dependencies: {manifest}"
    );
    names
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
