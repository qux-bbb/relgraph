//! SurrealDB-backed persistence for RelGraph.
//!
//! `LibraryBackend` is the replaceable storage port; `surreal` contains the
//! first adapter and `worker` serializes all database access off the UI thread.

mod backend;
mod error;
pub mod manifest;
pub mod surreal;
pub mod worker;

pub use backend::{LibraryBackend, LoadedLibrary};
pub use error::StoreError;
pub use surreal::SurrealBackend;
pub use worker::{
    CommitOutcome, OpenedLibrary, StoreClient, StoreEvent, StoreRequest, WorkerError, spawn_surreal_worker,
};
