//! Shared helpers for the core's integration tests.
#![allow(dead_code)]

use ornotes_core::Store;
use tempfile::TempDir;

/// A store in its own temporary data folder, removed when dropped.
pub struct TestStore {
    pub dir: TempDir,
    pub store: Store,
}

impl TestStore {
    pub fn new() -> TestStore {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::open(dir.path()).unwrap();
        TestStore { dir, store }
    }
}

pub mod git;
