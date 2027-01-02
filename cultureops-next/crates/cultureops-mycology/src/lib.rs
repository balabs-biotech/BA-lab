//! Biological identity primitives owned by the Mycology bounded context.
//!
//! This crate intentionally contains no laboratory catalogue, stock, storage,
//! application, network, or Green Tech dependencies.

use cultureops_kernel::{VersionedReference, VersionedReferenceError};
use std::collections::{HashMap, HashSet};
use std::fmt;

/// Errors raised while parsing biological identity identifiers.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum MycologyIdError {
    InvalidSpeciesId,
    InvalidStrainId,
    InvalidCultureId,
    InvalidEventId,
    InvalidSampleId,
}

macro_rules! biological_id {
    ($name:ident, $error:ident) => {
        #[derive(Clone, Debug, Eq, Hash, PartialEq)]
        pub struct $name(String);

        impl $name {
            /// Creates an opaque biological identifier, rejecting blank values.
            pub fn parse(value: impl Into<String>) -> Result<Self, MycologyIdError> {
                let value = value.into();
                if value.trim().is_empty() || value.chars().any(char::is_control) {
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
biological_id!(CultureId, InvalidCultureId);

/// Compatibility error surface for the Laboratory material reference.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum MaterialReferenceError {
    InvalidIdentifier,
    InvalidVersion,
}

/// Typed Mycology field wrapper around the kernel's neutral reference primitive.
///
/// The wrapper gives the field a domain meaning while the kernel remains
/// unaware of Laboratory material semantics or lookup behavior.
#[derive(Clone, Debug, Eq, Hash, PartialEq)]
pub struct MaterialReference(VersionedReference);

impl MaterialReference {
    pub const CURRENT_VERSION: u16 = VersionedReference::CURRENT_VERSION;

    pub fn new(value: impl Into<String>) -> Result<Self, MaterialReferenceError> {
        Self::from_versioned(value, Self::CURRENT_VERSION)
    }

    pub fn from_versioned(
        value: impl Into<String>,
        contract_version: u16,
    ) -> Result<Self, MaterialReferenceError> {
        VersionedReference::from_versioned(value, contract_version)
            .map(Self)
            .map_err(|error| match error {
                VersionedReferenceError::InvalidIdentifier => {
                    MaterialReferenceError::InvalidIdentifier
                }
                VersionedReferenceError::InvalidVersion => MaterialReferenceError::InvalidVersion,
            })
    }

    pub fn as_str(&self) -> &str {
        self.0.as_str()
    }

    pub fn contract_version(&self) -> u16 {
        self.0.contract_version()
    }
}

/// Errors raised while validating the biological species and strain catalogue.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum MycologyCatalogError {
    InvalidScientificName,
    InvalidStrainDesignation,
    DuplicateSpeciesId,
    DuplicateStrainId,
    SpeciesNotFound {
        strain: StrainId,
        species: SpeciesId,
    },
    SpeciesNotFoundForLookup,
    StrainNotFound,
}

impl fmt::Display for MycologyCatalogError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidScientificName => formatter.write_str("scientific name must not be blank"),
            Self::InvalidStrainDesignation => {
                formatter.write_str("strain designation must not be blank")
            }
            Self::DuplicateSpeciesId => formatter.write_str("species identifiers must be unique"),
            Self::DuplicateStrainId => formatter.write_str("strain identifiers must be unique"),
            Self::SpeciesNotFound { strain, species } => {
                write!(
                    formatter,
                    "species {species} referenced by strain {strain} does not exist"
                )
            }
            Self::SpeciesNotFoundForLookup => {
                formatter.write_str("species was not found in this catalog")
            }
            Self::StrainNotFound => formatter.write_str("strain was not found in this catalog"),
        }
    }
}

impl std::error::Error for MycologyCatalogError {}

/// Validated biological catalogue; input order is preserved for stable output.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct BiologicalCatalog {
    species: Vec<Species>,
    strains: Vec<Strain>,
    species_positions: HashMap<SpeciesId, usize>,
    strain_positions: HashMap<StrainId, usize>,
}

impl BiologicalCatalog {
    pub fn new(species: Vec<Species>, strains: Vec<Strain>) -> Result<Self, MycologyCatalogError> {
        let mut species_positions = HashMap::with_capacity(species.len());
        for (position, item) in species.iter().enumerate() {
            if item.scientific_name.trim().is_empty()
                || item.scientific_name.chars().any(char::is_control)
            {
                return Err(MycologyCatalogError::InvalidScientificName);
            }
            if species_positions
                .insert(item.id.clone(), position)
                .is_some()
            {
                return Err(MycologyCatalogError::DuplicateSpeciesId);
            }
        }

        let mut strain_positions = HashMap::with_capacity(strains.len());
        for (position, item) in strains.iter().enumerate() {
            if item.designation.trim().is_empty() || item.designation.chars().any(char::is_control)
            {
                return Err(MycologyCatalogError::InvalidStrainDesignation);
            }
            if !species_positions.contains_key(&item.species_id) {
                return Err(MycologyCatalogError::SpeciesNotFound {
                    strain: item.id.clone(),
                    species: item.species_id.clone(),
                });
            }
            if strain_positions.insert(item.id.clone(), position).is_some() {
                return Err(MycologyCatalogError::DuplicateStrainId);
            }
        }

        Ok(Self {
            species,
            strains,
            species_positions,
            strain_positions,
        })
    }

    pub fn species(&self) -> &[Species] {
        &self.species
    }
    pub fn strains(&self) -> &[Strain] {
        &self.strains
    }

    pub fn species_by_id(&self, id: &SpeciesId) -> Result<&Species, MycologyCatalogError> {
        self.species_positions
            .get(id)
            .map(|position| &self.species[*position])
            .ok_or(MycologyCatalogError::SpeciesNotFoundForLookup)
    }

    pub fn strain(&self, id: &StrainId) -> Result<&Strain, MycologyCatalogError> {
        self.strain_positions
            .get(id)
            .map(|position| &self.strains[*position])
            .ok_or(MycologyCatalogError::StrainNotFound)
    }
}

/// A culture's biological identity and its parent relationship.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Culture {
    pub id: CultureId,
    pub parent_id: Option<CultureId>,
    pub generation: Option<u32>,
}

/// Validation failures for a biological lineage graph.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum MycologyLineageError {
    DuplicateCultureId,
    MissingParent { child: CultureId, parent: CultureId },
    SelfParent,
    Cycle,
    CultureNotFound,
}

impl fmt::Display for MycologyLineageError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::DuplicateCultureId => formatter.write_str("culture identifiers must be unique"),
            Self::MissingParent { child, parent } => {
                write!(
                    formatter,
                    "parent {parent} for culture {child} does not exist"
                )
            }
            Self::SelfParent => formatter.write_str("a culture cannot be its own parent"),
            Self::Cycle => formatter.write_str("culture lineage cannot contain cycles"),
            Self::CultureNotFound => formatter.write_str("culture was not found in this lineage"),
        }
    }
}

impl std::error::Error for MycologyLineageError {}

/// Validated parent graph for biological cultures, independent of lab materials.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Lineage {
    cultures: Vec<Culture>,
    positions: HashMap<CultureId, usize>,
}

impl Lineage {
    pub fn cultures(&self) -> &[Culture] {
        &self.cultures
    }

    /// Returns ancestors nearest-first, ending at the root.
    pub fn ancestors_of(&self, id: &CultureId) -> Result<Vec<CultureId>, MycologyLineageError> {
        let mut current = self
            .positions
            .get(id)
            .map(|position| &self.cultures[*position])
            .ok_or(MycologyLineageError::CultureNotFound)?;
        let mut ancestors = Vec::new();

        while let Some(parent_id) = current.parent_id.as_ref() {
            ancestors.push(parent_id.clone());
            current = &self.cultures[self.positions[parent_id]];
        }
        Ok(ancestors)
    }

    /// Returns descendants in stable depth-first, input-relative order.
    pub fn descendants_of(&self, id: &CultureId) -> Result<Vec<CultureId>, MycologyLineageError> {
        if !self.positions.contains_key(id) {
            return Err(MycologyLineageError::CultureNotFound);
        }

        let mut descendants = Vec::new();
        let mut pending = Vec::new();
        for culture in self.cultures.iter().rev() {
            if culture.parent_id.as_ref() == Some(id) {
                pending.push(culture.id.clone());
            }
        }

        while let Some(parent_id) = pending.pop() {
            descendants.push(parent_id.clone());
            for culture in self.cultures.iter().rev() {
                if culture.parent_id.as_ref() == Some(&parent_id) {
                    pending.push(culture.id.clone());
                }
            }
        }
        Ok(descendants)
    }

    fn from_iter(
        cultures: impl IntoIterator<Item = Culture>,
    ) -> Result<Self, MycologyLineageError> {
        let cultures: Vec<Culture> = cultures.into_iter().collect();
        let mut positions = HashMap::with_capacity(cultures.len());

        for (position, culture) in cultures.iter().enumerate() {
            if positions.insert(culture.id.clone(), position).is_some() {
                return Err(MycologyLineageError::DuplicateCultureId);
            }
        }

        for culture in &cultures {
            if let Some(parent_id) = culture.parent_id.as_ref() {
                if parent_id == &culture.id {
                    return Err(MycologyLineageError::SelfParent);
                }
                if !positions.contains_key(parent_id) {
                    return Err(MycologyLineageError::MissingParent {
                        child: culture.id.clone(),
                        parent: parent_id.clone(),
                    });
                }
            }
        }

        for culture in &cultures {
            let mut visited = HashSet::new();
            let mut current = culture;
            while let Some(parent_id) = current.parent_id.as_ref() {
                if !visited.insert(current.id.clone()) || visited.contains(parent_id) {
                    return Err(MycologyLineageError::Cycle);
                }
                current = &cultures[positions[parent_id]];
            }
        }

        Ok(Self {
            cultures,
            positions,
        })
    }
}

impl<const N: usize> TryFrom<[Culture; N]> for Lineage {
    type Error = MycologyLineageError;

    fn try_from(cultures: [Culture; N]) -> Result<Self, Self::Error> {
        Self::from_iter(cultures)
    }
}

impl TryFrom<Vec<Culture>> for Lineage {
    type Error = MycologyLineageError;

    fn try_from(cultures: Vec<Culture>) -> Result<Self, Self::Error> {
        Self::from_iter(cultures)
    }
}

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
        assert_eq!(StrainId::parse("\t"), Err(MycologyIdError::InvalidStrainId));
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
            catalog
                .strain(&StrainId::parse("ST-1").unwrap())
                .unwrap()
                .designation,
            "BA-01"
        );
    }

    #[test]
    fn catalog_rejects_duplicate_species_ids() {
        let result = BiologicalCatalog::new(
            vec![
                species("SP-1", "Trichoderma harzianum"),
                species("SP-1", "Trichoderma reesei"),
            ],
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
    fn catalog_rejects_control_characters_in_scientific_names_and_strain_designations() {
        let invalid_name =
            BiologicalCatalog::new(vec![species("SP-1", "Trichoderma\nharzianum")], vec![]);
        assert_eq!(
            invalid_name,
            Err(MycologyCatalogError::InvalidScientificName)
        );

        let invalid_designation = BiologicalCatalog::new(
            vec![species("SP-1", "Trichoderma harzianum")],
            vec![strain("ST-1", "SP-1", "BA-\u{007f}01")],
        );
        assert_eq!(
            invalid_designation,
            Err(MycologyCatalogError::InvalidStrainDesignation)
        );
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
        let catalog =
            BiologicalCatalog::new(vec![species("SP-1", "Trichoderma harzianum")], vec![]).unwrap();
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

#[cfg(test)]
mod lineage_tests {
    use super::*;

    fn culture(id: &str, parent_id: Option<&str>) -> Culture {
        Culture {
            id: CultureId::parse(id).unwrap(),
            parent_id: parent_id.map(|value| CultureId::parse(value).unwrap()),
            generation: None,
        }
    }

    #[test]
    fn lineage_rejects_duplicate_culture_identifiers() {
        assert_eq!(
            Lineage::try_from([culture("C-001", None), culture("C-001", None)]),
            Err(MycologyLineageError::DuplicateCultureId)
        );
    }

    #[test]
    fn lineage_rejects_missing_parents() {
        assert_eq!(
            Lineage::try_from([culture("C-002", Some("C-001"))]),
            Err(MycologyLineageError::MissingParent {
                child: CultureId::parse("C-002").unwrap(),
                parent: CultureId::parse("C-001").unwrap(),
            })
        );
    }

    #[test]
    fn lineage_rejects_self_parenting() {
        assert_eq!(
            Lineage::try_from([culture("C-001", Some("C-001"))]),
            Err(MycologyLineageError::SelfParent)
        );
    }

    #[test]
    fn lineage_rejects_cycles() {
        assert_eq!(
            Lineage::try_from([
                culture("C-001", Some("C-003")),
                culture("C-002", Some("C-001")),
                culture("C-003", Some("C-002")),
            ]),
            Err(MycologyLineageError::Cycle)
        );
    }

    #[test]
    fn lineage_resolves_ancestors_nearest_first() {
        let lineage = Lineage::try_from([
            culture("C-001", None),
            culture("C-002", Some("C-001")),
            culture("C-003", Some("C-002")),
        ])
        .unwrap();
        assert_eq!(
            lineage
                .ancestors_of(&CultureId::parse("C-003").unwrap())
                .unwrap(),
            vec![
                CultureId::parse("C-002").unwrap(),
                CultureId::parse("C-001").unwrap(),
            ]
        );
    }

    #[test]
    fn lineage_resolves_descendants_in_stable_depth_first_order() {
        let lineage = Lineage::try_from([
            culture("ROOT", None),
            culture("SIBLING-B", Some("ROOT")),
            culture("CHILD", Some("SIBLING-B")),
            culture("SIBLING-A", Some("ROOT")),
        ])
        .unwrap();
        assert_eq!(
            lineage
                .descendants_of(&CultureId::parse("ROOT").unwrap())
                .unwrap(),
            vec![
                CultureId::parse("SIBLING-B").unwrap(),
                CultureId::parse("CHILD").unwrap(),
                CultureId::parse("SIBLING-A").unwrap(),
            ]
        );
    }

    #[test]
    fn lineage_rejects_queries_for_unknown_cultures() {
        let lineage = Lineage::try_from([culture("ROOT", None)]).unwrap();
        assert_eq!(
            lineage.ancestors_of(&CultureId::parse("MISSING").unwrap()),
            Err(MycologyLineageError::CultureNotFound)
        );
    }
}

#[cfg(test)]
mod material_reference_tests {
    use super::*;

    #[test]
    fn material_reference_rejects_blank_identifiers() {
        assert_eq!(
            MaterialReference::new("   "),
            Err(MaterialReferenceError::InvalidIdentifier)
        );
    }

    #[test]
    fn material_reference_has_an_explicit_contract_version() {
        let reference = MaterialReference::new("MAT-001").unwrap();
        assert_eq!(reference.contract_version(), 1);
        assert_eq!(reference.as_str(), "MAT-001");
    }

    #[test]
    fn material_reference_preserves_a_received_version() {
        let reference = MaterialReference::from_versioned("MAT-001", 2).unwrap();
        assert_eq!(reference.contract_version(), 2);
        assert_eq!(reference.as_str(), "MAT-001");
    }

    #[test]
    fn material_reference_rejects_version_zero() {
        assert_eq!(
            MaterialReference::from_versioned("MAT-001", 0),
            Err(MaterialReferenceError::InvalidVersion)
        );
    }
}

/// Failures validating a culture register without resolving Laboratory materials.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum MycologyCultureRegisterError {
    DuplicateCultureId,
    StrainNotFound {
        culture: CultureId,
        strain: StrainId,
    },
    InvalidRootGeneration {
        culture: CultureId,
    },
    MissingParent {
        child: CultureId,
        parent: CultureId,
    },
    ParentStrainMismatch {
        child: CultureId,
        parent: CultureId,
    },
    GenerationOverflow {
        parent: CultureId,
    },
    InvalidChildGeneration {
        child: CultureId,
        expected: u32,
        actual: u32,
    },
    SelfParent,
    LineageCycle,
    CultureNotFound,
}

impl fmt::Display for MycologyCultureRegisterError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::DuplicateCultureId => formatter.write_str("culture identifiers must be unique"),
            Self::StrainNotFound { culture, strain } => write!(
                formatter,
                "strain {strain} for culture {culture} does not exist in the biological catalogue"
            ),
            Self::InvalidRootGeneration { culture } => {
                write!(
                    formatter,
                    "root culture {culture} must have generation zero"
                )
            }
            Self::MissingParent { child, parent } => {
                write!(
                    formatter,
                    "parent {parent} for culture {child} does not exist"
                )
            }
            Self::ParentStrainMismatch { child, parent } => {
                write!(
                    formatter,
                    "parent {parent} and child {child} must use the same strain"
                )
            }
            Self::GenerationOverflow { parent } => {
                write!(formatter, "generation overflow for parent {parent}")
            }
            Self::InvalidChildGeneration {
                child,
                expected,
                actual,
            } => {
                write!(
                    formatter,
                    "child {child} generation must be {expected}, got {actual}"
                )
            }
            Self::SelfParent => formatter.write_str("a culture cannot be its own parent"),
            Self::LineageCycle => formatter.write_str("culture lineage cannot contain cycles"),
            Self::CultureNotFound => formatter.write_str("culture was not found in this register"),
        }
    }
}

impl std::error::Error for MycologyCultureRegisterError {}

/// Biological culture register. Material references remain opaque and are never
/// resolved against Laboratory catalogue or stock data here.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct MycologyCultureRegister {
    catalog: BiologicalCatalog,
    cultures: Vec<CultureRecord>,
    culture_positions: HashMap<CultureId, usize>,
}

impl MycologyCultureRegister {
    pub fn new(
        catalog: BiologicalCatalog,
        cultures: Vec<CultureRecord>,
    ) -> Result<Self, MycologyCultureRegisterError> {
        let mut culture_positions = HashMap::with_capacity(cultures.len());
        for (position, culture) in cultures.iter().enumerate() {
            if culture_positions
                .insert(culture.id.clone(), position)
                .is_some()
            {
                return Err(MycologyCultureRegisterError::DuplicateCultureId);
            }
        }

        for culture in &cultures {
            if catalog.strain(&culture.strain_id).is_err() {
                return Err(MycologyCultureRegisterError::StrainNotFound {
                    culture: culture.id.clone(),
                    strain: culture.strain_id.clone(),
                });
            }

            match culture.parent_id.as_ref() {
                None if culture.generation != 0 => {
                    return Err(MycologyCultureRegisterError::InvalidRootGeneration {
                        culture: culture.id.clone(),
                    });
                }
                Some(parent_id) => {
                    let parent_position = culture_positions.get(parent_id).ok_or_else(|| {
                        MycologyCultureRegisterError::MissingParent {
                            child: culture.id.clone(),
                            parent: parent_id.clone(),
                        }
                    })?;
                    let parent = &cultures[*parent_position];
                    if parent.strain_id != culture.strain_id {
                        return Err(MycologyCultureRegisterError::ParentStrainMismatch {
                            child: culture.id.clone(),
                            parent: parent.id.clone(),
                        });
                    }
                    let expected = parent.generation.checked_add(1).ok_or_else(|| {
                        MycologyCultureRegisterError::GenerationOverflow {
                            parent: parent.id.clone(),
                        }
                    })?;
                    if culture.generation != expected {
                        return Err(MycologyCultureRegisterError::InvalidChildGeneration {
                            child: culture.id.clone(),
                            expected,
                            actual: culture.generation,
                        });
                    }
                }
                None => {}
            }
        }

        let lineage = cultures
            .iter()
            .map(|culture| Culture {
                id: culture.id.clone(),
                parent_id: culture.parent_id.clone(),
                generation: Some(culture.generation),
            })
            .collect::<Vec<_>>();
        Lineage::try_from(lineage).map_err(|error| match error {
            MycologyLineageError::SelfParent => MycologyCultureRegisterError::SelfParent,
            MycologyLineageError::Cycle => MycologyCultureRegisterError::LineageCycle,
            MycologyLineageError::DuplicateCultureId => {
                MycologyCultureRegisterError::DuplicateCultureId
            }
            MycologyLineageError::MissingParent { child, parent } => {
                MycologyCultureRegisterError::MissingParent { child, parent }
            }
            MycologyLineageError::CultureNotFound => MycologyCultureRegisterError::CultureNotFound,
        })?;

        Ok(Self {
            catalog,
            cultures,
            culture_positions,
        })
    }

    pub fn catalog(&self) -> &BiologicalCatalog {
        &self.catalog
    }

    pub fn cultures(&self) -> &[CultureRecord] {
        &self.cultures
    }

    pub fn culture(&self, id: &CultureId) -> Result<&CultureRecord, MycologyCultureRegisterError> {
        self.culture_positions
            .get(id)
            .map(|position| &self.cultures[*position])
            .ok_or(MycologyCultureRegisterError::CultureNotFound)
    }
}

/// A biological culture record with an opaque reference to its Laboratory material.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct CultureRecord {
    pub id: CultureId,
    pub strain_id: StrainId,
    pub material_id: MaterialReference,
    pub parent_id: Option<CultureId>,
    pub generation: u32,
}

#[cfg(test)]
mod culture_record_tests {
    use super::*;

    #[test]
    fn culture_record_retains_its_material_reference_without_lab_types() {
        let record = CultureRecord {
            id: CultureId::parse("CUL-MYC-1").unwrap(),
            strain_id: StrainId::parse("STR-MYC-1").unwrap(),
            material_id: MaterialReference::new("MAT-OPAQUE-1").unwrap(),
            parent_id: None,
            generation: 0,
        };

        assert_eq!(record.material_id.as_str(), "MAT-OPAQUE-1");
    }
}

#[cfg(test)]
mod culture_register_tests {
    use super::*;

    fn catalog() -> BiologicalCatalog {
        BiologicalCatalog::new(
            vec![Species {
                id: SpeciesId::parse("SP-REG").unwrap(),
                scientific_name: "Agaricus bisporus".to_owned(),
            }],
            vec![Strain {
                id: StrainId::parse("ST-REG").unwrap(),
                species_id: SpeciesId::parse("SP-REG").unwrap(),
                designation: "BA-REG".to_owned(),
            }],
        )
        .unwrap()
    }

    fn record(id: &str, parent: Option<&str>, generation: u32, material: &str) -> CultureRecord {
        CultureRecord {
            id: CultureId::parse(id).unwrap(),
            strain_id: StrainId::parse("ST-REG").unwrap(),
            material_id: MaterialReference::new(material).unwrap(),
            parent_id: parent.map(|value| CultureId::parse(value).unwrap()),
            generation,
        }
    }

    #[test]
    fn register_accepts_opaque_material_reference_without_resolving_laboratory_catalogue() {
        let register = MycologyCultureRegister::new(
            catalog(),
            vec![record("CUL-REG-1", None, 0, "LAB-MATERIAL-NOT-LOADED")],
        )
        .unwrap();

        assert_eq!(register.cultures().len(), 1);
        assert_eq!(
            register
                .culture(&CultureId::parse("CUL-REG-1").unwrap())
                .unwrap()
                .material_id
                .as_str(),
            "LAB-MATERIAL-NOT-LOADED"
        );
    }

    #[test]
    fn register_rejects_duplicate_culture_ids() {
        let result = MycologyCultureRegister::new(
            catalog(),
            vec![
                record("CUL-DUP", None, 0, "MAT-1"),
                record("CUL-DUP", None, 0, "MAT-2"),
            ],
        );
        assert_eq!(
            result,
            Err(MycologyCultureRegisterError::DuplicateCultureId)
        );
    }

    #[test]
    fn register_rejects_unknown_strains() {
        let mut unknown = record("CUL-UNKNOWN", None, 0, "MAT-1");
        unknown.strain_id = StrainId::parse("ST-MISSING").unwrap();
        let result = MycologyCultureRegister::new(catalog(), vec![unknown]);
        assert_eq!(
            result,
            Err(MycologyCultureRegisterError::StrainNotFound {
                culture: CultureId::parse("CUL-UNKNOWN").unwrap(),
                strain: StrainId::parse("ST-MISSING").unwrap(),
            })
        );
    }

    #[test]
    fn register_rejects_nonzero_root_generation() {
        let result =
            MycologyCultureRegister::new(catalog(), vec![record("CUL-ROOT", None, 2, "MAT-1")]);
        assert_eq!(
            result,
            Err(MycologyCultureRegisterError::InvalidRootGeneration {
                culture: CultureId::parse("CUL-ROOT").unwrap(),
            })
        );
    }

    #[test]
    fn register_rejects_parent_generation_mismatch() {
        let result = MycologyCultureRegister::new(
            catalog(),
            vec![
                record("CUL-PARENT", None, 0, "MAT-1"),
                record("CUL-CHILD", Some("CUL-PARENT"), 3, "MAT-2"),
            ],
        );
        assert_eq!(
            result,
            Err(MycologyCultureRegisterError::InvalidChildGeneration {
                child: CultureId::parse("CUL-CHILD").unwrap(),
                expected: 1,
                actual: 3,
            })
        );
    }

    #[test]
    fn register_preserves_input_order() {
        let register = MycologyCultureRegister::new(
            catalog(),
            vec![
                record("CUL-B", None, 0, "MAT-B"),
                record("CUL-A", None, 0, "MAT-A"),
            ],
        )
        .unwrap();
        assert_eq!(
            register
                .cultures()
                .iter()
                .map(|item| item.id.as_str())
                .collect::<Vec<_>>(),
            vec!["CUL-B", "CUL-A"]
        );
    }
}

/// Stable identifier for a biological culture event.
#[derive(Clone, Debug, Eq, Hash, PartialEq)]
pub struct EventId(String);

impl EventId {
    pub fn parse(value: impl Into<String>) -> Result<Self, MycologyIdError> {
        let value = value.into();
        if value.trim().is_empty() || value.chars().any(char::is_control) {
            return Err(MycologyIdError::InvalidEventId);
        }
        Ok(Self(value))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for EventId {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.0)
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum CultureEventKind {
    Created,
    Transferred,
    Stored,
    StatusChanged,
    SampleCollected,
    NoteRecorded,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum MycologyEventError {
    InvalidActorIdentifier,
}

impl fmt::Display for MycologyEventError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidActorIdentifier => {
                formatter.write_str("actor identifier must not be blank")
            }
        }
    }
}

impl std::error::Error for MycologyEventError {}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct CultureEvent {
    id: EventId,
    culture_id: CultureId,
    kind: CultureEventKind,
    occurred_at: i64,
    actor_id: Option<String>,
}

impl CultureEvent {
    pub fn new(
        id: EventId,
        culture_id: CultureId,
        kind: CultureEventKind,
        occurred_at: i64,
        actor_id: Option<String>,
    ) -> Result<Self, MycologyEventError> {
        if actor_id
            .as_ref()
            .is_some_and(|value| value.trim().is_empty())
        {
            return Err(MycologyEventError::InvalidActorIdentifier);
        }
        Ok(Self {
            id,
            culture_id,
            kind,
            occurred_at,
            actor_id,
        })
    }

    pub fn id(&self) -> &EventId {
        &self.id
    }
    pub fn culture_id(&self) -> &CultureId {
        &self.culture_id
    }
    pub fn kind(&self) -> CultureEventKind {
        self.kind
    }
    pub fn occurred_at(&self) -> i64 {
        self.occurred_at
    }
    pub fn actor_id(&self) -> Option<&str> {
        self.actor_id.as_deref()
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum MycologyEventLogError {
    DuplicateEventId,
    CultureNotFound { event: EventId, culture: CultureId },
    EventNotFound,
}

impl fmt::Display for MycologyEventLogError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::DuplicateEventId => formatter.write_str("event identifiers must be unique"),
            Self::CultureNotFound { event, culture } => {
                write!(
                    formatter,
                    "culture {culture} referenced by event {event} does not exist"
                )
            }
            Self::EventNotFound => formatter.write_str("event was not found in this log"),
        }
    }
}

impl std::error::Error for MycologyEventLogError {}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct MycologyEventLog {
    events: Vec<CultureEvent>,
}

impl MycologyEventLog {
    pub fn new(
        events: Vec<CultureEvent>,
        register: &MycologyCultureRegister,
    ) -> Result<Self, MycologyEventLogError> {
        let mut ids = HashMap::with_capacity(events.len());
        for (position, event) in events.iter().enumerate() {
            if ids.insert(event.id.clone(), position).is_some() {
                return Err(MycologyEventLogError::DuplicateEventId);
            }
            if register.culture(&event.culture_id).is_err() {
                return Err(MycologyEventLogError::CultureNotFound {
                    event: event.id.clone(),
                    culture: event.culture_id.clone(),
                });
            }
        }
        Ok(Self { events })
    }

    pub fn events(&self) -> &[CultureEvent] {
        &self.events
    }

    pub fn event(&self, id: &EventId) -> Result<&CultureEvent, MycologyEventLogError> {
        self.events
            .iter()
            .find(|event| &event.id == id)
            .ok_or(MycologyEventLogError::EventNotFound)
    }

    pub fn for_culture(&self, culture_id: &CultureId) -> Vec<&CultureEvent> {
        let mut timeline = self
            .events
            .iter()
            .filter(|event| &event.culture_id == culture_id)
            .collect::<Vec<_>>();
        timeline.sort_by_key(|event| event.occurred_at);
        timeline
    }
}

#[cfg(test)]
mod culture_event_tests {
    use super::*;

    fn register() -> MycologyCultureRegister {
        let species_id = SpeciesId::parse("SP-EVENT").unwrap();
        let strain_id = StrainId::parse("ST-EVENT").unwrap();
        let catalog = BiologicalCatalog::new(
            vec![Species {
                id: species_id.clone(),
                scientific_name: "Pleurotus ostreatus".to_owned(),
            }],
            vec![Strain {
                id: strain_id.clone(),
                species_id,
                designation: "BA-EVENT".to_owned(),
            }],
        )
        .unwrap();
        let culture = CultureRecord {
            id: CultureId::parse("CUL-EVENT").unwrap(),
            strain_id,
            material_id: MaterialReference::new("LAB-MAT-REF").unwrap(),
            parent_id: None,
            generation: 0,
        };
        MycologyCultureRegister::new(catalog, vec![culture]).unwrap()
    }

    #[test]
    fn event_identifier_rejects_blank_values() {
        assert_eq!(EventId::parse("  "), Err(MycologyIdError::InvalidEventId));
    }

    #[test]
    fn event_log_accepts_known_cultures_and_orders_timeline_chronologically() {
        let register = register();
        let log = MycologyEventLog::new(
            vec![
                CultureEvent::new(
                    EventId::parse("EV-LATE").unwrap(),
                    CultureId::parse("CUL-EVENT").unwrap(),
                    CultureEventKind::Stored,
                    200,
                    None,
                )
                .unwrap(),
                CultureEvent::new(
                    EventId::parse("EV-EARLY").unwrap(),
                    CultureId::parse("CUL-EVENT").unwrap(),
                    CultureEventKind::Created,
                    100,
                    Some("operator-1".to_owned()),
                )
                .unwrap(),
            ],
            &register,
        )
        .unwrap();

        let timeline = log.for_culture(&CultureId::parse("CUL-EVENT").unwrap());
        assert_eq!(timeline.len(), 2);
        assert_eq!(timeline[0].id().as_str(), "EV-EARLY");
        assert_eq!(timeline[1].id().as_str(), "EV-LATE");
    }

    #[test]
    fn event_log_rejects_duplicate_event_ids() {
        let register = register();
        let events = vec![
            CultureEvent::new(
                EventId::parse("EV-DUP").unwrap(),
                CultureId::parse("CUL-EVENT").unwrap(),
                CultureEventKind::Created,
                100,
                None,
            )
            .unwrap(),
            CultureEvent::new(
                EventId::parse("EV-DUP").unwrap(),
                CultureId::parse("CUL-EVENT").unwrap(),
                CultureEventKind::Stored,
                200,
                None,
            )
            .unwrap(),
        ];
        assert_eq!(
            MycologyEventLog::new(events, &register),
            Err(MycologyEventLogError::DuplicateEventId)
        );
    }

    #[test]
    fn event_log_rejects_unknown_culture_references() {
        let register = register();
        let event = CultureEvent::new(
            EventId::parse("EV-UNKNOWN").unwrap(),
            CultureId::parse("CUL-MISSING").unwrap(),
            CultureEventKind::Created,
            100,
            None,
        )
        .unwrap();
        assert_eq!(
            MycologyEventLog::new(vec![event], &register),
            Err(MycologyEventLogError::CultureNotFound {
                event: EventId::parse("EV-UNKNOWN").unwrap(),
                culture: CultureId::parse("CUL-MISSING").unwrap(),
            })
        );
    }

    #[test]
    fn culture_event_rejects_blank_actor_identifiers() {
        assert_eq!(
            CultureEvent::new(
                EventId::parse("EV-ACTOR").unwrap(),
                CultureId::parse("CUL-EVENT").unwrap(),
                CultureEventKind::Created,
                100,
                Some("  ".to_owned()),
            ),
            Err(MycologyEventError::InvalidActorIdentifier)
        );
    }
}

/// Stable identifier for a biological sample or subsample.
#[derive(Clone, Debug, Eq, Hash, PartialEq)]
pub struct SampleId(String);

impl SampleId {
    pub fn parse(value: impl Into<String>) -> Result<Self, MycologyIdError> {
        let value = value.into();
        if value.trim().is_empty() || value.chars().any(char::is_control) {
            return Err(MycologyIdError::InvalidSampleId);
        }
        Ok(Self(value))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for SampleId {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.0)
    }
}

/// Immutable provenance record for a sample taken from a culture.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct SampleRecord {
    id: SampleId,
    culture_id: CultureId,
    parent_sample_id: Option<SampleId>,
    collected_at: i64,
}

impl SampleRecord {
    pub fn new(
        id: SampleId,
        culture_id: CultureId,
        parent_sample_id: Option<SampleId>,
        collected_at: i64,
    ) -> Self {
        Self {
            id,
            culture_id,
            parent_sample_id,
            collected_at,
        }
    }

    pub fn id(&self) -> &SampleId {
        &self.id
    }
    pub fn culture_id(&self) -> &CultureId {
        &self.culture_id
    }
    pub fn parent_sample_id(&self) -> Option<&SampleId> {
        self.parent_sample_id.as_ref()
    }
    pub fn collected_at(&self) -> i64 {
        self.collected_at
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum MycologySampleRegisterError {
    DuplicateSampleId,
    CultureNotFound {
        sample: SampleId,
        culture: CultureId,
    },
    ParentNotFound {
        sample: SampleId,
        parent: SampleId,
    },
    ParentCultureMismatch {
        sample: SampleId,
        parent: SampleId,
    },
    LineageCycle,
    SampleNotFound,
}

impl fmt::Display for MycologySampleRegisterError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::DuplicateSampleId => formatter.write_str("sample identifiers must be unique"),
            Self::CultureNotFound { sample, culture } => {
                write!(
                    formatter,
                    "culture {culture} referenced by sample {sample} does not exist"
                )
            }
            Self::ParentNotFound { sample, parent } => {
                write!(
                    formatter,
                    "parent sample {parent} referenced by {sample} does not exist"
                )
            }
            Self::ParentCultureMismatch { .. } => {
                write!(
                    formatter,
                    "parent and child samples must belong to the same culture"
                )
            }
            Self::LineageCycle => formatter.write_str("sample provenance cannot contain cycles"),
            Self::SampleNotFound => formatter.write_str("sample was not found in this register"),
        }
    }
}

impl std::error::Error for MycologySampleRegisterError {}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct MycologySampleRegister {
    samples: Vec<SampleRecord>,
    positions: HashMap<SampleId, usize>,
}

impl MycologySampleRegister {
    pub fn new(
        samples: Vec<SampleRecord>,
        cultures: &MycologyCultureRegister,
    ) -> Result<Self, MycologySampleRegisterError> {
        let mut positions = HashMap::with_capacity(samples.len());
        for (position, sample) in samples.iter().enumerate() {
            if positions.insert(sample.id.clone(), position).is_some() {
                return Err(MycologySampleRegisterError::DuplicateSampleId);
            }
            if cultures.culture(&sample.culture_id).is_err() {
                return Err(MycologySampleRegisterError::CultureNotFound {
                    sample: sample.id.clone(),
                    culture: sample.culture_id.clone(),
                });
            }
        }

        for sample in &samples {
            if let Some(parent_id) = sample.parent_sample_id.as_ref() {
                let parent_position = positions.get(parent_id).ok_or_else(|| {
                    MycologySampleRegisterError::ParentNotFound {
                        sample: sample.id.clone(),
                        parent: parent_id.clone(),
                    }
                })?;
                let parent = &samples[*parent_position];
                if parent.culture_id != sample.culture_id {
                    return Err(MycologySampleRegisterError::ParentCultureMismatch {
                        sample: sample.id.clone(),
                        parent: parent_id.clone(),
                    });
                }
            }
        }

        for sample in &samples {
            let mut visited = HashSet::new();
            let mut current = sample;
            while let Some(parent_id) = current.parent_sample_id.as_ref() {
                if !visited.insert(current.id.clone()) || visited.contains(parent_id) {
                    return Err(MycologySampleRegisterError::LineageCycle);
                }
                current = &samples[positions[parent_id]];
            }
        }

        Ok(Self { samples, positions })
    }

    pub fn samples(&self) -> &[SampleRecord] {
        &self.samples
    }

    pub fn samples_for_culture(&self, culture_id: &CultureId) -> Vec<&SampleRecord> {
        let mut result = self
            .samples
            .iter()
            .filter(|sample| &sample.culture_id == culture_id)
            .collect::<Vec<_>>();
        result.sort_by_key(|sample| sample.collected_at);
        result
    }

    pub fn sample(&self, id: &SampleId) -> Result<&SampleRecord, MycologySampleRegisterError> {
        self.positions
            .get(id)
            .map(|position| &self.samples[*position])
            .ok_or(MycologySampleRegisterError::SampleNotFound)
    }
}

#[cfg(test)]
mod sample_register_tests {
    use super::*;

    fn culture_register() -> MycologyCultureRegister {
        let species_id = SpeciesId::parse("SP-SAMPLE").unwrap();
        let strain_id = StrainId::parse("ST-SAMPLE").unwrap();
        let catalog = BiologicalCatalog::new(
            vec![Species {
                id: species_id.clone(),
                scientific_name: "Pleurotus ostreatus".to_owned(),
            }],
            vec![Strain {
                id: strain_id.clone(),
                species_id,
                designation: "BA-SAMPLE".to_owned(),
            }],
        )
        .unwrap();
        let cultures = vec![
            CultureRecord {
                id: CultureId::parse("CUL-SAMPLE-A").unwrap(),
                strain_id: strain_id.clone(),
                material_id: MaterialReference::new("MAT-1").unwrap(),
                parent_id: None,
                generation: 0,
            },
            CultureRecord {
                id: CultureId::parse("CUL-SAMPLE-B").unwrap(),
                strain_id,
                material_id: MaterialReference::new("MAT-1").unwrap(),
                parent_id: Some(CultureId::parse("CUL-SAMPLE-A").unwrap()),
                generation: 1,
            },
        ];
        MycologyCultureRegister::new(catalog, cultures).unwrap()
    }

    fn sample(id: &str, culture: &str, parent: Option<&str>, at: i64) -> SampleRecord {
        SampleRecord::new(
            SampleId::parse(id).unwrap(),
            CultureId::parse(culture).unwrap(),
            parent.map(|value| SampleId::parse(value).unwrap()),
            at,
        )
    }

    #[test]
    fn sample_register_accepts_subsamples_from_the_same_culture() {
        let register = MycologySampleRegister::new(
            vec![
                sample("S-ROOT", "CUL-SAMPLE-A", None, 10),
                sample("S-CHILD", "CUL-SAMPLE-A", Some("S-ROOT"), 20),
            ],
            &culture_register(),
        )
        .unwrap();
        assert_eq!(register.samples().len(), 2);
        assert_eq!(
            register
                .sample(&SampleId::parse("S-CHILD").unwrap())
                .unwrap()
                .parent_sample_id(),
            Some(&SampleId::parse("S-ROOT").unwrap())
        );
    }

    #[test]
    fn sample_register_rejects_duplicate_sample_ids() {
        assert_eq!(
            MycologySampleRegister::new(
                vec![
                    sample("S-DUP", "CUL-SAMPLE-A", None, 10),
                    sample("S-DUP", "CUL-SAMPLE-A", None, 20),
                ],
                &culture_register(),
            ),
            Err(MycologySampleRegisterError::DuplicateSampleId)
        );
    }

    #[test]
    fn sample_register_rejects_unknown_cultures() {
        assert_eq!(
            MycologySampleRegister::new(
                vec![sample("S-UNKNOWN", "CUL-MISSING", None, 10)],
                &culture_register(),
            ),
            Err(MycologySampleRegisterError::CultureNotFound {
                sample: SampleId::parse("S-UNKNOWN").unwrap(),
                culture: CultureId::parse("CUL-MISSING").unwrap(),
            })
        );
    }

    #[test]
    fn sample_register_rejects_missing_parent_samples() {
        assert_eq!(
            MycologySampleRegister::new(
                vec![sample("S-CHILD", "CUL-SAMPLE-A", Some("S-MISSING"), 10)],
                &culture_register(),
            ),
            Err(MycologySampleRegisterError::ParentNotFound {
                sample: SampleId::parse("S-CHILD").unwrap(),
                parent: SampleId::parse("S-MISSING").unwrap(),
            })
        );
    }

    #[test]
    fn sample_register_rejects_parent_from_another_culture() {
        assert_eq!(
            MycologySampleRegister::new(
                vec![
                    sample("S-ROOT", "CUL-SAMPLE-A", None, 10),
                    sample("S-CHILD", "CUL-SAMPLE-B", Some("S-ROOT"), 20),
                ],
                &culture_register(),
            ),
            Err(MycologySampleRegisterError::ParentCultureMismatch {
                sample: SampleId::parse("S-CHILD").unwrap(),
                parent: SampleId::parse("S-ROOT").unwrap(),
            })
        );
    }

    #[test]
    fn sample_register_rejects_parent_cycles() {
        assert_eq!(
            MycologySampleRegister::new(
                vec![
                    sample("S-A", "CUL-SAMPLE-A", Some("S-B"), 10),
                    sample("S-B", "CUL-SAMPLE-A", Some("S-A"), 20),
                ],
                &culture_register(),
            ),
            Err(MycologySampleRegisterError::LineageCycle)
        );
    }

    #[test]
    fn samples_for_culture_are_chronological_and_stable_for_ties() {
        let register = MycologySampleRegister::new(
            vec![
                sample("S-2", "CUL-SAMPLE-A", None, 20),
                sample("S-3", "CUL-SAMPLE-A", None, 20),
                sample("S-1", "CUL-SAMPLE-A", None, 10),
            ],
            &culture_register(),
        )
        .unwrap();
        assert_eq!(
            register
                .samples_for_culture(&CultureId::parse("CUL-SAMPLE-A").unwrap())
                .iter()
                .map(|item| item.id().as_str())
                .collect::<Vec<_>>(),
            vec!["S-1", "S-2", "S-3"]
        );
    }
}

#[derive(Clone, Debug, Eq, Hash, PartialEq)]
pub struct ObservationId(String);

impl ObservationId {
    pub fn parse(value: impl Into<String>) -> Result<Self, MycologyObservationError> {
        let value = value.into();
        if value.trim().is_empty() || value.chars().any(char::is_control) {
            return Err(MycologyObservationError::InvalidObservationId);
        }
        Ok(Self(value))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl std::fmt::Display for ObservationId {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(&self.0)
    }
}

#[derive(Clone, Debug, Eq, Hash, PartialEq)]
pub enum ObservationTarget {
    Culture(CultureId),
    Sample(SampleId),
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ObservationKind {
    Morphology,
    Color,
    Odor,
    ContaminationSuspected,
    Note,
    Other,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum MycologyObservationError {
    InvalidObservationId,
    InvalidValue,
    InvalidObserverId,
}

impl std::fmt::Display for MycologyObservationError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::InvalidObservationId => {
                formatter.write_str("observation identifier must not be blank")
            }
            Self::InvalidValue => formatter.write_str("observation value must not be blank"),
            Self::InvalidObserverId => formatter.write_str("observer identifier must not be blank"),
        }
    }
}

impl std::error::Error for MycologyObservationError {}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ObservationRecord {
    id: ObservationId,
    target: ObservationTarget,
    kind: ObservationKind,
    value: String,
    observed_at: i64,
    observer_id: Option<String>,
}

impl ObservationRecord {
    pub fn new(
        id: ObservationId,
        target: ObservationTarget,
        kind: ObservationKind,
        value: impl Into<String>,
        observed_at: i64,
        observer_id: Option<String>,
    ) -> Result<Self, MycologyObservationError> {
        let value = value.into();
        if value.trim().is_empty() {
            return Err(MycologyObservationError::InvalidValue);
        }
        if observer_id
            .as_ref()
            .is_some_and(|value| value.trim().is_empty())
        {
            return Err(MycologyObservationError::InvalidObserverId);
        }
        Ok(Self {
            id,
            target,
            kind,
            value,
            observed_at,
            observer_id,
        })
    }

    pub fn id(&self) -> &ObservationId {
        &self.id
    }
    pub fn target(&self) -> &ObservationTarget {
        &self.target
    }
    pub fn kind(&self) -> ObservationKind {
        self.kind
    }
    pub fn value(&self) -> &str {
        &self.value
    }
    pub fn observed_at(&self) -> i64 {
        self.observed_at
    }
    pub fn observer_id(&self) -> Option<&str> {
        self.observer_id.as_deref()
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum MycologyObservationRegisterError {
    DuplicateObservationId,
    CultureNotFound {
        observation: ObservationId,
        culture: CultureId,
    },
    SampleNotFound {
        observation: ObservationId,
        sample: SampleId,
    },
    ObservationNotFound,
}

impl std::fmt::Display for MycologyObservationRegisterError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::DuplicateObservationId => {
                formatter.write_str("observation identifiers must be unique")
            }
            Self::CultureNotFound {
                observation,
                culture,
            } => write!(
                formatter,
                "culture {culture} referenced by observation {observation} does not exist"
            ),
            Self::SampleNotFound {
                observation,
                sample,
            } => write!(
                formatter,
                "sample {sample} referenced by observation {observation} does not exist"
            ),
            Self::ObservationNotFound => {
                formatter.write_str("observation was not found in this register")
            }
        }
    }
}

impl std::error::Error for MycologyObservationRegisterError {}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct MycologyObservationRegister {
    observations: Vec<ObservationRecord>,
}

impl MycologyObservationRegister {
    pub fn new(
        observations: Vec<ObservationRecord>,
        cultures: &MycologyCultureRegister,
        samples: &MycologySampleRegister,
    ) -> Result<Self, MycologyObservationRegisterError> {
        let mut ids = HashSet::with_capacity(observations.len());
        for observation in &observations {
            if !ids.insert(observation.id.clone()) {
                return Err(MycologyObservationRegisterError::DuplicateObservationId);
            }
            match &observation.target {
                ObservationTarget::Culture(culture_id) => {
                    if cultures.culture(culture_id).is_err() {
                        return Err(MycologyObservationRegisterError::CultureNotFound {
                            observation: observation.id.clone(),
                            culture: culture_id.clone(),
                        });
                    }
                }
                ObservationTarget::Sample(sample_id) => {
                    if samples.sample(sample_id).is_err() {
                        return Err(MycologyObservationRegisterError::SampleNotFound {
                            observation: observation.id.clone(),
                            sample: sample_id.clone(),
                        });
                    }
                }
            }
        }
        Ok(Self { observations })
    }

    pub fn observations(&self) -> &[ObservationRecord] {
        &self.observations
    }

    pub fn for_target(&self, target: &ObservationTarget) -> Vec<&ObservationRecord> {
        let mut result = self
            .observations
            .iter()
            .filter(|observation| &observation.target == target)
            .collect::<Vec<_>>();
        result.sort_by_key(|observation| observation.observed_at);
        result
    }

    pub fn observation(
        &self,
        id: &ObservationId,
    ) -> Result<&ObservationRecord, MycologyObservationRegisterError> {
        self.observations
            .iter()
            .find(|item| &item.id == id)
            .ok_or(MycologyObservationRegisterError::ObservationNotFound)
    }
}

#[cfg(test)]
mod observation_register_tests {
    use super::*;

    fn cultures() -> MycologyCultureRegister {
        let species_id = SpeciesId::parse("SP-OBS").unwrap();
        let strain_id = StrainId::parse("ST-OBS").unwrap();
        let catalog = BiologicalCatalog::new(
            vec![Species {
                id: species_id.clone(),
                scientific_name: "Pleurotus ostreatus".into(),
            }],
            vec![Strain {
                id: strain_id.clone(),
                species_id,
                designation: "PO-OBS".into(),
            }],
        )
        .unwrap();
        MycologyCultureRegister::new(
            catalog,
            vec![CultureRecord {
                id: CultureId::parse("CUL-OBS").unwrap(),
                strain_id,
                material_id: MaterialReference::new("MAT-OPAQUE").unwrap(),
                parent_id: None,
                generation: 0,
            }],
        )
        .unwrap()
    }

    fn observation(id: &str, target: ObservationTarget, value: &str, at: i64) -> ObservationRecord {
        ObservationRecord::new(
            ObservationId::parse(id).unwrap(),
            target,
            ObservationKind::Morphology,
            value,
            at,
            None,
        )
        .unwrap()
    }

    #[test]
    fn observation_register_accepts_culture_and_sample_targets() {
        let cultures = cultures();
        let samples = MycologySampleRegister::new(
            vec![SampleRecord::new(
                SampleId::parse("S-OBS").unwrap(),
                CultureId::parse("CUL-OBS").unwrap(),
                None,
                10,
            )],
            &cultures,
        )
        .unwrap();
        let register = MycologyObservationRegister::new(
            vec![
                observation(
                    "O-C",
                    ObservationTarget::Culture(CultureId::parse("CUL-OBS").unwrap()),
                    "white aerial growth",
                    20,
                ),
                observation(
                    "O-S",
                    ObservationTarget::Sample(SampleId::parse("S-OBS").unwrap()),
                    "dense growth",
                    30,
                ),
            ],
            &cultures,
            &samples,
        )
        .unwrap();
        assert_eq!(register.observations().len(), 2);
    }

    #[test]
    fn observation_register_rejects_duplicate_ids() {
        let cultures = cultures();
        let samples = MycologySampleRegister::new(vec![], &cultures).unwrap();
        let target = ObservationTarget::Culture(CultureId::parse("CUL-OBS").unwrap());
        assert_eq!(
            MycologyObservationRegister::new(
                vec![
                    observation("O-DUP", target.clone(), "white", 1),
                    observation("O-DUP", target, "cream", 2),
                ],
                &cultures,
                &samples
            ),
            Err(MycologyObservationRegisterError::DuplicateObservationId)
        );
    }

    #[test]
    fn observation_rejects_blank_values_and_observer_ids() {
        let target = ObservationTarget::Culture(CultureId::parse("CUL-OBS").unwrap());
        assert_eq!(
            ObservationRecord::new(
                ObservationId::parse("O-1").unwrap(),
                target.clone(),
                ObservationKind::Note,
                " ",
                1,
                None
            ),
            Err(MycologyObservationError::InvalidValue)
        );
        assert_eq!(
            ObservationRecord::new(
                ObservationId::parse("O-1").unwrap(),
                target,
                ObservationKind::Note,
                "valid",
                1,
                Some(" ".into())
            ),
            Err(MycologyObservationError::InvalidObserverId)
        );
    }

    #[test]
    fn observation_register_rejects_unknown_culture() {
        let cultures = cultures();
        let samples = MycologySampleRegister::new(vec![], &cultures).unwrap();
        assert!(matches!(
            MycologyObservationRegister::new(
                vec![observation(
                    "O-X",
                    ObservationTarget::Culture(CultureId::parse("MISSING").unwrap()),
                    "white",
                    1
                )],
                &cultures,
                &samples
            ),
            Err(MycologyObservationRegisterError::CultureNotFound { .. })
        ));
    }

    #[test]
    fn observation_register_rejects_unknown_sample() {
        let cultures = cultures();
        let samples = MycologySampleRegister::new(vec![], &cultures).unwrap();
        assert!(matches!(
            MycologyObservationRegister::new(
                vec![observation(
                    "O-X",
                    ObservationTarget::Sample(SampleId::parse("MISSING").unwrap()),
                    "white",
                    1
                )],
                &cultures,
                &samples
            ),
            Err(MycologyObservationRegisterError::SampleNotFound { .. })
        ));
    }

    #[test]
    fn observations_for_target_are_chronological_and_stable_for_ties() {
        let cultures = cultures();
        let samples = MycologySampleRegister::new(vec![], &cultures).unwrap();
        let target = ObservationTarget::Culture(CultureId::parse("CUL-OBS").unwrap());
        let register = MycologyObservationRegister::new(
            vec![
                observation("O-2", target.clone(), "second", 20),
                observation("O-3", target.clone(), "third", 20),
                observation("O-1", target.clone(), "first", 10),
            ],
            &cultures,
            &samples,
        )
        .unwrap();
        assert_eq!(
            register
                .for_target(&target)
                .iter()
                .map(|item| item.id().as_str())
                .collect::<Vec<_>>(),
            vec!["O-1", "O-2", "O-3"]
        );
    }
}

#[cfg(test)]
mod identifier_control_character_tests {
    use super::*;

    #[test]
    fn biological_identifiers_reject_control_characters() {
        assert_eq!(
            SpeciesId::parse("species\nforged"),
            Err(MycologyIdError::InvalidSpeciesId)
        );
        assert_eq!(
            StrainId::parse("strain\rforged"),
            Err(MycologyIdError::InvalidStrainId)
        );
        assert_eq!(
            CultureId::parse("culture\u{001b}forged"),
            Err(MycologyIdError::InvalidCultureId)
        );
        assert_eq!(
            EventId::parse("event\u{007f}forged"),
            Err(MycologyIdError::InvalidEventId)
        );
        assert_eq!(
            SampleId::parse("sample\nforged"),
            Err(MycologyIdError::InvalidSampleId)
        );
        assert_eq!(
            ObservationId::parse("observation\rforged"),
            Err(MycologyObservationError::InvalidObservationId)
        );
    }
}

mod cultivation;
pub use cultivation::{
    BiologicalStrainReference, CultivationCycle, CultivationCycleError, CultivationCycleId,
    CultivationCycleStatus, CultivationEvent, CultivationEventId, CultivationEventKind,
    CultivationRegister, CultivationRegisterError,
};

mod substrate;
pub use substrate::{SubstrateError, SubstrateId, SubstrateIngredient, SubstrateRecipe};
