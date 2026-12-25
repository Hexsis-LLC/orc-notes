//! scripts/release/install-signer.sh installs Tauri's CLI for the release
//! workflow's signing job, only when each package is the one
//! apps/desktop/pnpm-lock.yaml pins. A folder stands in for the npm registry;
//! nothing reaches the network.
//!
//! Not on Windows: the release workflow runs the script on Ubuntu, and a person
//! on a Mac or on Linux.
#![cfg(not(windows))]

mod support;

use base64::Engine;
use sha2::{Digest, Sha512};
use std::path::PathBuf;
use std::process::Command;
use support::{Run, Sandbox, run, script};

const PACKAGES: [&str; 2] = ["cli", "cli-linux-x64-gnu"];

/// A checkout with the script and a lock that pins both packages of the
/// stand-in registry at 9.8.7.
fn registry() -> Sandbox {
    let sandbox = Sandbox::new();
    sandbox.answer(
        "repo/scripts/release/install-signer.sh",
        &std::fs::read_to_string(script("install-signer.sh")).unwrap(),
    );
    let mut lock = String::from("packages:\n\n");
    for name in PACKAGES {
        sandbox.answer(&format!("{name}/package/tauri.js"), name);
        let folder = sandbox
            .path()
            .join(format!("registry/@tauri-apps/{name}/-"));
        std::fs::create_dir_all(&folder).unwrap();
        let archive = folder.join(format!("{name}-9.8.7.tgz"));
        let made = Command::new("tar")
            .arg("-czf")
            .arg(&archive)
            .arg("-C")
            .arg(sandbox.path().join(name))
            .arg("package")
            .status()
            .unwrap();
        assert!(made.success());
        let digest = base64::engine::general_purpose::STANDARD
            .encode(Sha512::digest(std::fs::read(&archive).unwrap()));
        lock.push_str(&format!(
            "  '@tauri-apps/{name}@9.8.7':\n    resolution: {{integrity: sha512-{digest}}}\n    engines: {{node: '>= 10'}}\n\n"
        ));
    }
    lock.push_str("snapshots:\n\n  '@tauri-apps/cli@9.8.7':\n    optionalDependencies:\n      '@tauri-apps/cli-linux-x64-gnu': 9.8.7\n");
    sandbox.answer("repo/apps/desktop/pnpm-lock.yaml", &lock);
    sandbox
}

fn installed(sandbox: &Sandbox, name: &str) -> PathBuf {
    sandbox
        .path()
        .join(format!("signer/node_modules/@tauri-apps/{name}/tauri.js"))
}

fn install(sandbox: &Sandbox) -> Run {
    let into = sandbox.path().join("signer");
    let mut command = sandbox.command(
        &sandbox
            .path()
            .join("repo/scripts/release/install-signer.sh"),
        &[into.to_str().unwrap()],
    );
    command.env(
        "NPM_REGISTRY",
        format!("file://{}", sandbox.path().join("registry").display()),
    );
    run(command)
}

#[test]
fn given_the_packages_the_lock_pins_when_installing_then_both_are_unpacked() {
    let sandbox = registry();
    let result = install(&sandbox);
    assert!(result.success, "{}", result.stderr);
    for name in PACKAGES {
        assert!(installed(&sandbox, name).is_file(), "{name} is missing");
    }
}

#[test]
fn given_a_package_with_other_bytes_when_installing_then_it_refuses_before_unpacking_it() {
    let sandbox = registry();
    sandbox.answer(
        "registry/@tauri-apps/cli/-/cli-9.8.7.tgz",
        "another package",
    );
    let result = install(&sandbox);
    assert!(
        !result.success && result.stderr.contains("isn't the package"),
        "{}",
        result.stderr
    );
    assert!(!installed(&sandbox, "cli").exists());
}
