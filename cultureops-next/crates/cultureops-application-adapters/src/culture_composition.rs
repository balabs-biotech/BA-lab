//! Composition boundary for validating biological cultures against Laboratory materials.

#[cfg(test)]
mod tests {
    use super::*;
    use cultureops_application::{MaterialCatalogReference, MaterialCatalogResolution, MaterialCatalogResolver, ReferenceResolutionError, ReferenceResolutionStatus};
    use cultureops_laboratory::{Material, MaterialCategory, MaterialRegister};
    use cultureops_mycology::{BiologicalCatalog, CultureId, CultureRecord, MaterialReference, MycologyCultureRegisterError, Species, SpeciesId, Strain, StrainId};

    struct CatalogResolver<'a>(&'a MaterialRegister);

    impl MaterialCatalogResolver for CatalogResolver<'_> {
        fn resolve(&self, reference: &MaterialCatalogReference) -> Result<MaterialCatalogResolution, ReferenceResolutionError> {
            let found = self.0.material(&cultureops_laboratory::MaterialId::parse(reference.reference().as_str()).map_err(|_| ReferenceResolutionError::NotFound)?).is_ok();
            Ok(MaterialCatalogResolution::new(reference.clone(), if found { ReferenceResolutionStatus::Found } else { ReferenceResolutionStatus::NotFound }))
        }
    }

    fn biological_catalog() -> BiologicalCatalog {
        BiologicalCatalog::new(
            vec![Species { id: SpeciesId::parse("SP-1").unwrap(), scientific_name: "Agaricus bisporus".into() }],
            vec![Strain { id: StrainId::parse("ST-1").unwrap(), species_id: SpeciesId::parse("SP-1").unwrap(), designation: "BA-1".into() }],
        ).unwrap()
    }

    fn culture(id: &str, material: &str, parent: Option<&str>, generation: u32) -> CultureRecord {
        CultureRecord {
            id: CultureId::parse(id).unwrap(),
            strain_id: StrainId::parse("ST-1").unwrap(),
            material_id: MaterialReference::new(material).unwrap(),
            parent_id: parent.map(|value| CultureId::parse(value).unwrap()),
            generation,
        }
    }

    fn material_register() -> MaterialRegister {
        MaterialRegister::new(vec![
            Material::new("MAT-AGAR", "Agar", MaterialCategory::CultureMedium).unwrap(),
        ]).unwrap()
    }

    #[test]
    fn composition_validates_material_references_then_builds_biological_register() {
        let materials = material_register();
        let resolver = CatalogResolver(&materials);
        let register = build_validated_mycology_culture_register(
            biological_catalog(),
            vec![culture("CUL-1", "MAT-AGAR", None, 0)],
            &resolver,
        ).unwrap();

        assert_eq!(register.cultures().len(), 1);
        assert_eq!(register.cultures()[0].material_id.as_str(), "MAT-AGAR");
    }

    #[test]
    fn composition_rejects_unknown_material_before_returning_register() {
        let materials = material_register();
        let resolver = CatalogResolver(&materials);
        assert_eq!(
            build_validated_mycology_culture_register(
                biological_catalog(),
                vec![culture("CUL-1", "MAT-MISSING", None, 0)],
                &resolver,
            ),
            Err(CultureCompositionError::MaterialResolution(ReferenceResolutionError::NotFound))
        );
    }

    #[test]
    fn composition_preserves_mycology_validation_errors() {
        let materials = material_register();
        let resolver = CatalogResolver(&materials);
        assert_eq!(
            build_validated_mycology_culture_register(
                biological_catalog(),
                vec![
                    culture("CUL-1", "MAT-AGAR", None, 0),
                    culture("CUL-1", "MAT-AGAR", None, 0),
                ],
                &resolver,
            ),
            Err(CultureCompositionError::BiologicalRegister(MycologyCultureRegisterError::DuplicateCultureId))
        );
    }
}
