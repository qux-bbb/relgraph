//! RelGraph domain model, graph projections, layouts, and geometric helpers.
//!
//! This crate is deliberately independent of GPUI and SurrealDB. It contains
//! the facts and invariants the UI edits, deterministic layout algorithms, and
//! geometry shared by painting and hit-testing.

pub mod date;
pub mod export;
pub mod graph;
pub mod ids;
pub mod layout;
pub mod library;
pub mod model;
pub mod scene;
pub mod viewport;

pub use date::{DateError, PartialDate};
pub use export::{
    EXPORT_FORMAT, EXPORT_VERSION, ExportData, ExportError, ImportedLibrary, LibraryExport, export_json,
    import_json,
};
pub use graph::{EdgeKind, EdgeRef, GraphFilter, GraphProjection, ProjectedEdge};
pub use ids::{FactId, PersonId};
pub use layout::{DEFAULT_LAYOUT_SEED, LayoutEdge, LayoutInput, content_bounds};
pub use library::{
    Applied, ChangeSet, Command, DeleteImpact, DomainError, Library, NewParentLink, NewParentsPartner,
    NewRelationship, ParentInput, PartnerInput, PersonInput, PersonRef, RelationInput, Sibling,
};
pub use model::*;
pub use scene::{EdgeGeometry, GraphGeometry, HitTarget, NodeGeometry};
pub use viewport::{Bounds2, Point, Size2, Viewport};
