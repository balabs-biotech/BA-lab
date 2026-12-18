//! Laboratory-backed implementation of the Application material catalogue port.

use cultureops_application::{
    MaterialCatalogReference, MaterialCatalogResolution, MaterialCatalogResolver,
    ReferenceResolutionError, ReferenceResolutionStatus,
};
use cultureops_laboratory::{MaterialId, MaterialRegister, MaterialRegisterError};

/// Resolves opaque Application references against the Laboratory-owned catalogue.
pub struct LaboratoryMaterialCatalogResolver<'a> {
    catalogue: &'a MaterialRegister,
}

impl<'a> LaboratoryMaterialCatalogResolver<'a> {
    pub fn new(catalogue: &'a MaterialRegister) -> Self {
        Self { catalogue }
    }
}

impl MaterialCatalogResolver for LaboratoryMaterialCatalogResolver<'_> {
    fn resolve(
        &self,
        reference: &MaterialCatalogReference,
    ) -> Result<MaterialCatalogResolution, ReferenceResolutionError> {
        let id = MaterialId::parse(reference.reference().as_str())
            .map_err(|_| ReferenceResolutionError::ContractMismatch)?;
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
    use cultureops_laboratory::{Material, MaterialCategory};

    fn catalogue() -> MaterialRegister {
        MaterialRegister::new(vec![
            Material::new("MAT-AGAR", "Agar", MaterialCategory::CultureMedium).unwrap(),
            Material::new("MAT-GRAIN", "Grain", MaterialCategory::Substrate).unwrap(),
        ])
        .unwrap()
    }

    #[test]
    fn resolves_a_real_laboratory_material_and_preserves_contract_version() {
        let catalogue = catalogue();
        let resolver = LaboratoryMaterialCatalogResolver::new(&catalogue);
        let reference = MaterialCatalogReference::from_versioned("MAT-AGAR", 2).unwrap();

        let resolved = require_resolved_material(&resolver, &reference).unwrap();

        assert_eq!(resolved, reference);
        assert_eq!(resolved.reference().contract_version(), 2);
    }

    #[test]
    fn rejects_a_material_absent_from_the_laboratory_catalogue() {
        let catalogue = catalogue();
        let resolver = LaboratoryMaterialCatalogResolver::new(&catalogue);
        let reference = MaterialCatalogReference::new("MAT-MISSING").unwrap();

        assert_eq!(
            require_resolved_material(&resolver, &reference),
            Err(ReferenceResolutionError::NotFound)
        );
    }

    #[test]
    fn does_not_silently_normalize_material_identifiers() {
        let catalogue = catalogue();
        let resolver = LaboratoryMaterialCatalogResolver::new(&catalogue);
        let reference = MaterialCatalogReference::new("MAT-AGAR ").unwrap();

        assert_eq!(
            require_resolved_material(&resolver, &reference),
            Err(ReferenceResolutionError::NotFound)
        );
    }

    #[test]
    fn rejects_malformed_material_identifiers_as_contract_mismatches() {
        let catalogue = catalogue();
        let resolver = LaboratoryMaterialCatalogResolver::new(&catalogue);
        let reference = MaterialCatalogReference::new("MAT-\\nAGAR").unwrap();

        assert_eq!(
            require_resolved_material(&resolver, &reference),
            Err(ReferenceResolutionError::ContractMismatch)
        );
    }
}
