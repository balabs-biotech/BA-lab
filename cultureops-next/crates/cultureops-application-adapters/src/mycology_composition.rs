//! Root composition for Mycology's culture and event aggregates.

use cultureops_application::MaterialCatalogResolver;
use cultureops_mycology::{
    BiologicalCatalog, CultureEvent, CultureRecord, EventId, MycologyCultureRegister,
    MycologyEventLog, MycologyEventLogError,
};

use crate::{build_validated_mycology_culture_register, CultureCompositionError};

/// A validated Mycology aggregate set sharing one biological culture register.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct MycologyComposition {
    cultures: MycologyCultureRegister,
    events: MycologyEventLog,
}

impl MycologyComposition {
    pub fn cultures(&self) -> &MycologyCultureRegister {
        &self.cultures
    }

    pub fn events(&self) -> &MycologyEventLog {
        &self.events
    }

    pub fn event(&self, id: &EventId) -> Result<&CultureEvent, MycologyEventLogError> {
        self.events.event(id)
    }
}

/// Errors raised while constructing the validated Mycology composition root.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum MycologyCompositionError {
    Cultures(CultureCompositionError),
    EventLog(MycologyEventLogError),
}

/// Resolves Laboratory material references, builds Mycology cultures, then validates events.
pub fn build_mycology_composition<R: MaterialCatalogResolver>(
    catalog: BiologicalCatalog,
    cultures: Vec<CultureRecord>,
    events: Vec<CultureEvent>,
    resolver: &R,
) -> Result<MycologyComposition, MycologyCompositionError> {
    let cultures = build_validated_mycology_culture_register(catalog, cultures, resolver)
        .map_err(MycologyCompositionError::Cultures)?;
    let events = MycologyEventLog::new(events, &cultures)
        .map_err(MycologyCompositionError::EventLog)?;

    Ok(MycologyComposition { cultures, events })
}

#[cfg(test)]
mod tests {
    use super::*;
    use cultureops_application::{
        MaterialCatalogReference, MaterialCatalogResolution, MaterialCatalogResolver,
        ReferenceResolutionError, ReferenceResolutionStatus,
    };
    use cultureops_laboratory::{Material, MaterialCategory, MaterialRegister};
    use cultureops_mycology::{
        BiologicalCatalog, CultureEvent, CultureEventKind, CultureId, CultureRecord, EventId,
        MaterialReference, Species, SpeciesId, Strain, StrainId,
    };

    struct CatalogResolver<'a>(&'a MaterialRegister);

    impl MaterialCatalogResolver for CatalogResolver<'_> {
        fn resolve(
            &self,
            reference: &MaterialCatalogReference,
        ) -> Result<MaterialCatalogResolution, ReferenceResolutionError> {
            let id = cultureops_laboratory::MaterialId::parse(reference.reference().as_str())
                .map_err(|_| ReferenceResolutionError::NotFound)?;
            let status = if self.0.material(&id).is_ok() {
                ReferenceResolutionStatus::Found
            } else {
                ReferenceResolutionStatus::NotFound
            };
            Ok(MaterialCatalogResolution::new(reference.clone(), status))
        }
    }

    fn catalog() -> BiologicalCatalog {
        BiologicalCatalog::new(
            vec![Species {
                id: SpeciesId::parse("SP-COMP").unwrap(),
                scientific_name: "Pleurotus ostreatus".into(),
            }],
            vec![Strain {
                id: StrainId::parse("ST-COMP").unwrap(),
                species_id: SpeciesId::parse("SP-COMP").unwrap(),
                designation: "BA-COMP".into(),
            }],
        )
        .unwrap()
    }

    fn culture() -> CultureRecord {
        CultureRecord {
            id: CultureId::parse("CUL-COMP").unwrap(),
            strain_id: StrainId::parse("ST-COMP").unwrap(),
            material_id: MaterialReference::new("MAT-COMP").unwrap(),
            parent_id: None,
            generation: 0,
        }
    }

    fn materials() -> MaterialRegister {
        MaterialRegister::new(vec![Material::new(
            "MAT-COMP",
            "Agar",
            MaterialCategory::CultureMedium,
        )
        .unwrap()])
        .unwrap()
    }

    fn event(id: &str, culture: &str) -> CultureEvent {
        CultureEvent::new(
            EventId::parse(id).unwrap(),
            CultureId::parse(culture).unwrap(),
            CultureEventKind::Created,
            100,
            Some("operator-1".into()),
        )
        .unwrap()
    }

    #[test]
    fn composition_returns_validated_cultures_and_their_event_log() {
        let materials = materials();
        let resolver = CatalogResolver(&materials);
        let composition = build_mycology_composition(
            catalog(),
            vec![culture()],
            vec![event("EV-COMP", "CUL-COMP")],
            &resolver,
        )
        .unwrap();

        assert_eq!(composition.cultures().culture(&CultureId::parse("CUL-COMP").unwrap()).is_ok(), true);
        assert_eq!(composition.events().events().len(), 1);
    }

    #[test]
    fn composition_rejects_an_event_for_an_unknown_culture() {
        let materials = materials();
        let resolver = CatalogResolver(&materials);
        let result = build_mycology_composition(
            catalog(),
            vec![culture()],
            vec![event("EV-UNKNOWN", "CUL-MISSING")],
            &resolver,
        );

        assert!(matches!(
            result,
            Err(MycologyCompositionError::EventLog(
                cultureops_mycology::MycologyEventLogError::CultureNotFound { .. }
            ))
        ));
    }

    #[test]
    fn composition_rejects_duplicate_event_identifiers() {
        let materials = materials();
        let resolver = CatalogResolver(&materials);
        let result = build_mycology_composition(
            catalog(),
            vec![culture()],
            vec![
                event("EV-DUP", "CUL-COMP"),
                event("EV-DUP", "CUL-COMP"),
            ],
            &resolver,
        );

        assert_eq!(
            result,
            Err(MycologyCompositionError::EventLog(
                cultureops_mycology::MycologyEventLogError::DuplicateEventId
            ))
        );
    }
}
