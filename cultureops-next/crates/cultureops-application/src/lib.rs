//! Cross-domain application contracts and orchestration.
//!
//! This crate depends on neutral kernel primitives only. It must not import
//! Mycology, Laboratory, Green Tech, storage adapters, or provider SDKs.

mod biological_use_case;
pub use biological_use_case::*;

mod reference_resolution;

pub use reference_resolution::*;

mod link_associations;
pub use link_associations::*;

mod link_resolution;
pub use link_resolution::*;

mod relationship_validation;
pub use relationship_validation::*;

mod use_case_execution;
pub use use_case_execution::*;
