use std::{future::Future, path::PathBuf};

use relgraph_core::{ChangeSet, Library};

use crate::StoreError;

pub struct LoadedLibrary {
    pub title: String,
    pub library: Library,
}

/// Storage port used by the application worker.
///
/// Implementations validate the expected revision, apply every change inside a
/// single durable transaction, and never expose partial writes. A future
/// SQLite adapter implements this same trait and must pass the conformance
/// tests in this crate; no GPUI or domain code needs to change.
pub trait LibraryBackend: Sized + Send + 'static {
    fn create(path: PathBuf, title: String) -> impl Future<Output = Result<Self, StoreError>> + Send;
    fn open(path: PathBuf) -> impl Future<Output = Result<Self, StoreError>> + Send;
    fn load(&mut self) -> impl Future<Output = Result<LoadedLibrary, StoreError>> + Send;
    fn commit(
        &mut self,
        expected_revision: u64,
        new_revision: u64,
        changes: &ChangeSet,
    ) -> impl Future<Output = Result<(), StoreError>> + Send;
    fn shutdown(self) -> impl Future<Output = Result<(), StoreError>> + Send;
}
