//! Shared helpers for the core's integration tests.
#![allow(dead_code)]

pub mod git;

use ornotes_core::detect::Locator;
use ornotes_core::workspace::{self, InitSource, Workspace};
use ornotes_core::{Error, Result, Store};
use rusqlite::Transaction;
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

/// A store holding one workspace created from the Baseline.
pub struct TestWorkspace {
    pub test: TestStore,
    pub workspace: Workspace,
}

impl TestWorkspace {
    pub fn new() -> TestWorkspace {
        TestWorkspace::with_source(InitSource::Baseline)
    }

    pub fn with_source(source: InitSource) -> TestWorkspace {
        let mut test = TestStore::new();
        let workspace = test
            .store
            .write(|tx| {
                workspace::init(
                    tx,
                    &Locator::Repository("/repos/test".into()),
                    None,
                    &source,
                )
            })
            .unwrap();
        TestWorkspace { test, workspace }
    }

    /// Runs a write that must succeed.
    pub fn write<T>(&mut self, f: impl FnOnce(&Transaction<'_>) -> Result<T>) -> T {
        self.test.store.write(f).unwrap()
    }

    /// Runs a write that must fail, returning its error.
    pub fn write_err<T: std::fmt::Debug>(
        &mut self,
        f: impl FnOnce(&Transaction<'_>) -> Result<T>,
    ) -> Error {
        self.test.store.write(f).unwrap_err()
    }

    /// Runs a read that must succeed.
    pub fn read<T>(&mut self, f: impl FnOnce(&Transaction<'_>) -> Result<T>) -> T {
        self.test.store.read(f).unwrap()
    }
}
