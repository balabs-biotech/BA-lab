//! Concrete adapters for application ports.
//!
//! This crate is the composition boundary between Application contracts and
//! bounded-context implementations. Domain crates remain independent from it,
//! and Application remains independent from every domain crate.

mod biological_reference;\nmod culture_composition;
mod composed_relationships;
mod laboratory_relationships;
mod material_catalog;
mod mycology_relationships;

pub use biological_reference::MycologyBiologicalReferenceResolver;\npub use culture_composition::{build_validated_mycology_culture_register, CultureCompositionError};
pub use composed_relationships::{
    CompositeCrossDomainReferenceResolver, ResolvedCrossDomainLinkValidator,
};
pub use laboratory_relationships::LaboratoryCrossDomainReferenceResolver;
pub use material_catalog::LaboratoryMaterialCatalogResolver;
pub use mycology_relationships::MycologyCrossDomainReferenceResolver;
