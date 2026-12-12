//! Concrete adapters for application ports.
//!
//! This crate is the composition boundary between Application contracts and
//! bounded-context implementations. Domain crates remain independent from it,
//! and Application remains independent from every domain crate.

mod biological_reference;
mod material_catalog;
mod laboratory_relationships;
mod mycology_relationships;

pub use biological_reference::MycologyBiologicalReferenceResolver;
pub use material_catalog::LaboratoryMaterialCatalogResolver;
pub use laboratory_relationships::LaboratoryCrossDomainReferenceResolver;
pub use mycology_relationships::MycologyCrossDomainReferenceResolver;
