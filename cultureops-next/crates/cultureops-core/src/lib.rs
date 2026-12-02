//! CultureOps domain core.
//!
//! This crate is deliberately independent from UI, network, persistence and
//! Supabase. Domain rules live here; adapters translate external data into
//! these types.

use std::collections::{HashMap, HashSet};
use std::fmt;

/// Stable identifier for a biological culture inside the domain model.
#[derive(Clone, Debug, Eq, Hash, PartialEq)]
pub struct CultureId(String);

impl CultureId {
    /// Creates an identifier, rejecting empty or whitespace-only values.
    pub fn parse(value: impl Into<String>) -> Result<Self, DomainError> {
        let value = value.into();
        if value.trim().is_empty() {
            return Err(DomainError::InvalidIdentifier);
        }
        Ok(Self(value))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for CultureId {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.0)
    }
}

macro_rules! string_id {
    ($name:ident) => {
        #[derive(Clone, Debug, Eq, Hash, PartialEq)]
        pub struct $name(String);

        impl $name {
            pub fn parse(value: impl Into<String>) -> Result<Self, DomainError> {
                let value = value.into();
                if value.trim().is_empty() {
                    return Err(DomainError::InvalidIdentifier);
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

string_id!(SpeciesId);
string_id!(StrainId);

/// Taxonomic identity used by the biological material catalogue.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Species {
    pub id: SpeciesId,
    pub scientific_name: String,
}

/// A strain is always attached to one known species.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Strain {
    pub id: StrainId,
    pub species_id: SpeciesId,
    pub designation: String,
}

/// Validated in-memory catalogue; insertion order is preserved for stable UI/API output.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct BiologicalCatalog {
    species: Vec<Species>,
    strains: Vec<Strain>,
    species_positions: HashMap<SpeciesId, usize>,
    strain_positions: HashMap<StrainId, usize>,
}

impl BiologicalCatalog {
    pub fn new(
        species: Vec<Species>,
        strains: Vec<Strain>,
    ) -> Result<Self, DomainError> {
        let mut species_positions = HashMap::with_capacity(species.len());
        for (position, item) in species.iter().enumerate() {
            if item.scientific_name.trim().is_empty() {
                return Err(DomainError::InvalidScientificName);
            }
            if species_positions.insert(item.id.clone(), position).is_some() {
                return Err(DomainError::DuplicateSpeciesId);
            }
        }

        let mut strain_positions = HashMap::with_capacity(strains.len());
        for (position, item) in strains.iter().enumerate() {
            if item.designation.trim().is_empty() {
                return Err(DomainError::InvalidStrainDesignation);
            }
            if !species_positions.contains_key(&item.species_id) {
                return Err(DomainError::SpeciesNotFound {
                    strain: item.id.clone(),
                    species: item.species_id.clone(),
                });
            }
            if strain_positions.insert(item.id.clone(), position).is_some() {
                return Err(DomainError::DuplicateStrainId);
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

    pub fn species_by_id(&self, id: &SpeciesId) -> Result<&Species, DomainError> {
        self.species_positions
            .get(id)
            .map(|position| &self.species[*position])
            .ok_or(DomainError::SpeciesNotFoundForLookup)
    }

    pub fn strain(&self, id: &StrainId) -> Result<&Strain, DomainError> {
        self.strain_positions
            .get(id)
            .map(|position| &self.strains[*position])
            .ok_or(DomainError::StrainNotFound)
    }
}

/// Minimum biological identity required to validate a lineage.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Culture {
    pub id: CultureId,
    pub parent_id: Option<CultureId>,
    pub generation: Option<u32>,
}

/// Domain failures are explicit and independent of any transport format.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum DomainError {
    InvalidIdentifier,
    DuplicateCultureId,
    MissingParent { child: CultureId, parent: CultureId },
    SelfParent,
    LineageCycle,
    CultureNotFound,
    DuplicateSpeciesId,
    DuplicateStrainId,
    InvalidScientificName,
    InvalidStrainDesignation,
    SpeciesNotFound { strain: StrainId, species: SpeciesId },
    SpeciesNotFoundForLookup,
    StrainNotFound,
}

impl fmt::Display for DomainError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidIdentifier => write!(formatter, "identifier must not be blank"),
            Self::DuplicateCultureId => write!(formatter, "culture identifiers must be unique"),
            Self::MissingParent { child, parent } => {
                write!(formatter, "parent {parent} of culture {child} does not exist")
            }
            Self::SelfParent => write!(formatter, "a culture cannot be its own parent"),
            Self::LineageCycle => write!(formatter, "biological lineage cannot contain a cycle"),
            Self::CultureNotFound => write!(formatter, "culture was not found in this lineage"),
            Self::DuplicateSpeciesId => write!(formatter, "species identifiers must be unique"),
            Self::DuplicateStrainId => write!(formatter, "strain identifiers must be unique"),
            Self::InvalidScientificName => write!(formatter, "scientific name must not be blank"),
            Self::InvalidStrainDesignation => write!(formatter, "strain designation must not be blank"),
            Self::SpeciesNotFound { strain, species } => {
                write!(formatter, "species {species} referenced by strain {strain} does not exist")
            }
            Self::SpeciesNotFoundForLookup => write!(formatter, "species was not found in this catalog"),
            Self::StrainNotFound => write!(formatter, "strain was not found in this catalog"),
        }
    }
}

impl std::error::Error for DomainError {}

/// A validated, deterministic view of a biological parent/child graph.
///
/// Input order is preserved and is used to make descendant traversal stable.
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
    pub fn ancestors_of(&self, id: &CultureId) -> Result<Vec<CultureId>, DomainError> {
        let mut current = self
            .positions
            .get(id)
            .map(|position| &self.cultures[*position])
            .ok_or(DomainError::CultureNotFound)?;
        let mut ancestors = Vec::new();

        while let Some(parent_id) = current.parent_id.as_ref() {
            ancestors.push(parent_id.clone());
            let position = self.positions[parent_id];
            current = &self.cultures[position];
        }

        Ok(ancestors)
    }

    /// Returns descendants in stable depth-first, input-relative order.
    pub fn descendants_of(&self, id: &CultureId) -> Result<Vec<CultureId>, DomainError> {
        if !self.positions.contains_key(id) {
            return Err(DomainError::CultureNotFound);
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
}

impl<const N: usize> TryFrom<[Culture; N]> for Lineage {
    type Error = DomainError;

    fn try_from(cultures: [Culture; N]) -> Result<Self, Self::Error> {
        Self::from_iter(cultures)
    }
}

impl TryFrom<Vec<Culture>> for Lineage {
    type Error = DomainError;

    fn try_from(cultures: Vec<Culture>) -> Result<Self, Self::Error> {
        Self::from_iter(cultures)
    }
}

impl Lineage {
    fn from_iter(cultures: impl IntoIterator<Item = Culture>) -> Result<Self, DomainError> {
        let cultures: Vec<Culture> = cultures.into_iter().collect();
        let mut positions = HashMap::with_capacity(cultures.len());

        for (position, culture) in cultures.iter().enumerate() {
            if positions.insert(culture.id.clone(), position).is_some() {
                return Err(DomainError::DuplicateCultureId);
            }
        }

        for culture in &cultures {
            if let Some(parent_id) = culture.parent_id.as_ref() {
                if parent_id == &culture.id {
                    return Err(DomainError::SelfParent);
                }
                if !positions.contains_key(parent_id) {
                    return Err(DomainError::MissingParent {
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
                    return Err(DomainError::LineageCycle);
                }
                current = &cultures[positions[parent_id]];
            }
        }

        Ok(Self { cultures, positions })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn culture(id: &str, parent_id: Option<&str>) -> Culture {
        Culture {
            id: CultureId::parse(id).unwrap(),
            parent_id: parent_id.map(|value| CultureId::parse(value).unwrap()),
            generation: None,
        }
    }

    #[test]
    fn rejects_blank_culture_identifiers() {
        assert_eq!(CultureId::parse("   "), Err(DomainError::InvalidIdentifier));
    }

    #[test]
    fn rejects_duplicate_culture_identifiers() {
        let result = Lineage::try_from([culture("C-001", None), culture("C-001", None)]);
        assert_eq!(result, Err(DomainError::DuplicateCultureId));
    }

    #[test]
    fn rejects_a_parent_that_is_not_in_the_lineage() {
        let result = Lineage::try_from([culture("C-002", Some("C-001"))]);
        assert_eq!(
            result,
            Err(DomainError::MissingParent {
                child: CultureId::parse("C-002").unwrap(),
                parent: CultureId::parse("C-001").unwrap(),
            })
        );
    }

    #[test]
    fn rejects_a_culture_as_its_own_parent() {
        let result = Lineage::try_from([culture("C-001", Some("C-001"))]);
        assert_eq!(result, Err(DomainError::SelfParent));
    }

    #[test]
    fn rejects_cycles_even_when_every_parent_exists() {
        let result = Lineage::try_from([
            culture("C-001", Some("C-003")),
            culture("C-002", Some("C-001")),
            culture("C-003", Some("C-002")),
        ]);
        assert_eq!(result, Err(DomainError::LineageCycle));
    }

    #[test]
    fn resolves_ancestors_from_parent_to_root() {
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
    fn resolves_descendants_in_stable_input_order() {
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
    fn leaf_cultures_have_no_descendants() {
        let lineage = Lineage::try_from([
            culture("ROOT", None),
            culture("LEAF", Some("ROOT")),
        ])
        .unwrap();

        assert!(lineage
            .descendants_of(&CultureId::parse("LEAF").unwrap())
            .unwrap()
            .is_empty());
    }

    #[test]
    fn reports_unknown_culture_queries() {
        let lineage = Lineage::try_from([culture("ROOT", None)]).unwrap();
        assert_eq!(
            lineage.ancestors_of(&CultureId::parse("MISSING").unwrap()),
            Err(DomainError::CultureNotFound)
        );
    }

    fn species(id: &str, scientific_name: &str) -> Species {
        Species {
            id: SpeciesId::parse(id).unwrap(),
            scientific_name: scientific_name.to_owned(),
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
    fn biological_catalog_accepts_species_and_linked_strains() {
        let catalog = BiologicalCatalog::new(
            vec![species("SP-001", "Trichoderma harzianum")],
            vec![strain("STR-001", "SP-001", "BA-Tri-01")],
        )
        .unwrap();

        assert_eq!(catalog.species().len(), 1);
        assert_eq!(catalog.strains().len(), 1);
        assert_eq!(
            catalog.strain(&StrainId::parse("STR-001").unwrap()).unwrap().designation,
            "BA-Tri-01"
        );
    }

    #[test]
    fn biological_catalog_rejects_duplicate_species_ids() {
        let result = BiologicalCatalog::new(
            vec![
                species("SP-001", "Trichoderma harzianum"),
                species("SP-001", "Trichoderma reesei"),
            ],
            vec![],
        );

        assert_eq!(result, Err(DomainError::DuplicateSpeciesId));
    }

    #[test]
    fn biological_catalog_rejects_blank_scientific_names() {
        let result = BiologicalCatalog::new(vec![species("SP-001", "  ")], vec![]);
        assert_eq!(result, Err(DomainError::InvalidScientificName));
    }

    #[test]
    fn biological_catalog_rejects_strains_with_unknown_species() {
        let result = BiologicalCatalog::new(
            vec![species("SP-001", "Trichoderma harzianum")],
            vec![strain("STR-001", "SP-999", "BA-Tri-01")],
        );

        assert_eq!(
            result,
            Err(DomainError::SpeciesNotFound {
                strain: StrainId::parse("STR-001").unwrap(),
                species: SpeciesId::parse("SP-999").unwrap(),
            })
        );
    }

    #[test]
    fn biological_catalog_rejects_duplicate_strain_ids() {
        let result = BiologicalCatalog::new(
            vec![species("SP-001", "Trichoderma harzianum")],
            vec![
                strain("STR-001", "SP-001", "BA-Tri-01"),
                strain("STR-001", "SP-001", "BA-Tri-02"),
            ],
        );

        assert_eq!(result, Err(DomainError::DuplicateStrainId));
    }

    #[test]
    fn biological_catalog_rejects_blank_strain_designations() {
        let result = BiologicalCatalog::new(
            vec![species("SP-001", "Trichoderma harzianum")],
            vec![strain("STR-001", "SP-001", " ")],
        );

        assert_eq!(result, Err(DomainError::InvalidStrainDesignation));
    }
}
