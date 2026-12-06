//! Transitional composition adapter resolving Application material references
//! through the Laboratory-owned material catalogue.

use cultureops_application::{
    MaterialCatalogReference, MaterialCatalogResolution, MaterialCatalogResolver,
    ReferenceResolutionError, ReferenceResolutionStatus,
};
use cultureops_laboratory::{MaterialId, MaterialRegister, MaterialRegisterError};

/// Bridges the Application port to the Laboratory catalogue without leaking
/// Laboratory types into the Application crate.
pub struct CoreMaterialCatalogResolver<'a> {
    catalogue: &'a MaterialRegister,
}

impl<'a> CoreMaterialCatalogResolver<'a> {
    pub fn new(catalogue: &'a MaterialRegister) -> Self {
        Self { catalogue }
    }
}

impl MaterialCatalogResolver for CoreMaterialCatalogResolver<'_> {
    fn resolve(
        &self,
        reference: &MaterialCatalogReference,
    ) -> Result<MaterialCatalogResolution, ReferenceResolutionError> {
        let id = MaterialId::parse(reference.reference().as_str())
            .map_err(|_| ReferenceResolutionError::NotFound)?;
        let status = match self.catalogue.material(&id) {
            Ok(_) => ReferenceResolutionStatus::Found,
            Err(MaterialRegisterError::MaterialNotFound) => ReferenceResolutionStatus::NotFound,
            Err(_) => return Err(ReferenceResolutionError::Unavailable),
        };

        Ok(MaterialCatalogResolution::new(reference.clone(), status))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use cultureops_application::require_resolved_material;
    use cultureops_laboratory::{Material, MaterialCategory, MaterialRegister};

    fn catalogue() -> MaterialRegister {
        MaterialRegister::new(vec![
            Material::new("MAT-AGAR", "Agar", MaterialCategory::CultureMedium).unwrap(),
            Material::new("MAT-GRAIN", "Grain", MaterialCategory::Substrate).unwrap(),
        ])
        .unwrap()
    }

    #[test]
    fn core_adapter_resolves_a_real_laboratory_material_and_preserves_version() {
        let catalogue = catalogue();
        let resolver = CoreMaterialCatalogResolver::new(&catalogue);
        let reference = MaterialCatalogReference::from_versioned("MAT-AGAR", 2).unwrap();

        let resolved = require_resolved_material(&resolver, &reference).unwrap();

        assert_eq!(resolved, reference);
        assert_eq!(resolved.reference().contract_version(), 2);
    }

    #[test]
    fn core_adapter_rejects_a_material_absent_from_the_laboratory_catalogue() {
        let catalogue = catalogue();
        let resolver = CoreMaterialCatalogResolver::new(&catalogue);
        let reference = MaterialCatalogReference::new("MAT-MISSING").unwrap();

        assert_eq!(
            require_resolved_material(&resolver, &reference),
            Err(ReferenceResolutionError::NotFound)
        );
    }

    #[test]
    fn core_adapter_does_not_accept_blank_or_malformed_material_ids() {
        let catalogue = catalogue();
        let resolver = CoreMaterialCatalogResolver::new(&catalogue);
        let reference = MaterialCatalogReference::new("   ").unwrap();

        assert_eq!(
            require_resolved_material(&resolver, &reference),
            Err(ReferenceResolutionError::NotFound)
        );
    }
}
