//! Compatibility export for the material catalogue adapter.
//!
//! The implementation now lives in cultureops-application-adapters. This alias
//! preserves existing imports while callers migrate to the composition crate.

pub use cultureops_application_adapters::LaboratoryMaterialCatalogResolver as CoreMaterialCatalogResolver;
