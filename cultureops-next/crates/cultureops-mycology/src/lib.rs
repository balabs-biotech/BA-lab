//! Biological identity primitives owned by the Mycology bounded context.
//!
//! This crate intentionally contains no laboratory catalogue, stock, storage,
//! application, network, or Green Tech dependencies.

use std::fmt;

/// Errors raised while parsing biological identity identifiers.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum MycologyIdError {
    InvalidSpeciesId,
    InvalidStrainId,
}

macro_rules! biological_id {
    ($name:ident, $error:ident) => {
        #[derive(Clone, Debug, Eq, Hash, PartialEq)]
        pub struct $name(String);

        impl $name {
            /// Creates an opaque biological identifier, rejecting blank values.
            pub fn parse(value: impl Into<String>) -> Result<Self, MycologyIdError> {
                let value = value.into();
                if value.trim().is_empty() {
                    return Err(MycologyIdError::$error);
                }
                Ok(Self(value))
            }

            pub fn as_str(&self) -> &str {
                &self.0
            }
        }

        impl fmt::Display for $name {
            fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
                formatter.write_str(&self.0)
            }
        }
    };
}

biological_id!(SpeciesId, InvalidSpeciesId);
biological_id!(StrainId, InvalidStrainId);

/// A recognized biological species.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Species {
    pub id: SpeciesId,
    pub scientific_name: String,
}

/// A biological strain, identified independently of laboratory materials.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Strain {
    pub id: StrainId,
    pub species_id: SpeciesId,
    pub designation: String,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn species_identifier_rejects_blank_values() {
        assert_eq!(
            SpeciesId::parse("  "),
            Err(MycologyIdError::InvalidSpeciesId)
        );
    }

    #[test]
    fn strain_identifier_rejects_blank_values() {
        assert_eq!(
            StrainId::parse("\t"),
            Err(MycologyIdError::InvalidStrainId)
        );
    }

    #[test]
    fn biological_identifiers_preserve_opaque_external_values() {
        let species = SpeciesId::parse("  external|species  ").unwrap();
        let strain = StrainId::parse("strain:provider/42").unwrap();

        assert_eq!(species.as_str(), "  external|species  ");
        assert_eq!(strain.as_str(), "strain:provider/42");
    }

    #[test]
    fn biological_identity_records_keep_species_relationship() {
        let species_id = SpeciesId::parse("SP-001").unwrap();
        let strain = Strain {
            id: StrainId::parse("STR-001").unwrap(),
            species_id: species_id.clone(),
            designation: "BA-01".to_owned(),
        };

        assert_eq!(strain.species_id, species_id);
    }
}


#[cfg(test)]
mod catalog_tests {
    use super::*;

    fn species(id: &str, name: &str) -> Species {
        Species {
            id: SpeciesId::parse(id).unwrap(),
            scientific_name: name.to_owned(),
        }
    }

    fn strain(id: &str, species_id: &str, designation: &str) -> Strain {
        Strain {
            id: StrainId::parse(id).unwrap(),
            species_id: SpeciesId::parse(species_id).unwrap(),
            designation: designation.to_owned(),
        }
    }

    #[test]
    fn catalog_accepts_species_and_linked_strains() {
        let catalog = BiologicalCatalog::new(
            vec![species("SP-1", "Trichoderma harzianum")],
            vec![strain("ST-1", "SP-1", "BA-01")],
        )
        .unwrap();

        assert_eq!(catalog.species().len(), 1);
        assert_eq!(catalog.strains().len(), 1);
        assert_eq!(
            catalog.strain(&StrainId::parse("ST-1").unwrap()).unwrap().designation,
            "BA-01"
        );
    }

    #[test]
    fn catalog_rejects_duplicate_species_ids() {
        let result = BiologicalCatalog::new(
            vec![species("SP-1", "Trichoderma harzianum"), species("SP-1", "Trichoderma reesei")],
            vec![],
        );
        assert_eq!(result, Err(MycologyCatalogError::DuplicateSpeciesId));
    }

    #[test]
    fn catalog_rejects_blank_scientific_names() {
        let result = BiologicalCatalog::new(vec![species("SP-1", "  ")], vec![]);
        assert_eq!(result, Err(MycologyCatalogError::InvalidScientificName));
    }

    #[test]
    fn catalog_rejects_strains_with_unknown_species() {
        let result = BiologicalCatalog::new(vec![], vec![strain("ST-1", "SP-MISSING", "BA-01")]);
        assert_eq!(
            result,
            Err(MycologyCatalogError::SpeciesNotFound {
                strain: StrainId::parse("ST-1").unwrap(),
                species: SpeciesId::parse("SP-MISSING").unwrap(),
            })
        );
    }

    #[test]
    fn catalog_rejects_duplicate_strain_ids() {
        let result = BiologicalCatalog::new(
            vec![species("SP-1", "Trichoderma harzianum")],
            vec![strain("ST-1", "SP-1", "A"), strain("ST-1", "SP-1", "B")],
        );
        assert_eq!(result, Err(MycologyCatalogError::DuplicateStrainId));
    }

    #[test]
    fn catalog_lookup_reports_unknown_ids() {
        let catalog = BiologicalCatalog::new(vec![species("SP-1", "Trichoderma harzianum")], vec![]).unwrap();
        assert_eq!(
            catalog.species_by_id(&SpeciesId::parse("SP-MISSING").unwrap()),
            Err(MycologyCatalogError::SpeciesNotFoundForLookup)
        );
        assert_eq!(
            catalog.strain(&StrainId::parse("ST-MISSING").unwrap()),
            Err(MycologyCatalogError::StrainNotFound)
        );
    }
}
