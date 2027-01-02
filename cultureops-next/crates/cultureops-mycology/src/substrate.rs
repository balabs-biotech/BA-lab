//! Mycology-owned substrate recipe identity and dry-mass composition rules.

use crate::MaterialReference;
use std::collections::HashSet;
use std::fmt;

/// Stable opaque identifier for a Mycology substrate recipe.
#[derive(Clone, Debug, Eq, Hash, PartialEq)]
pub struct SubstrateId(String);

impl SubstrateId {
    pub fn parse(value: impl Into<String>) -> Result<Self, SubstrateError> {
        let value = value.into();
        if value.trim().is_empty() || value.chars().any(char::is_control) {
            return Err(SubstrateError::InvalidId);
        }
        Ok(Self(value))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

/// Domain validation failures for a substrate recipe.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum SubstrateError {
    InvalidId,
    InvalidName,
    EmptyComposition,
    InvalidIngredientPercentage,
    DuplicateMaterial,
    CompositionExceedsOneHundredPercent,
}

impl fmt::Display for SubstrateError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        let message = match self {
            Self::InvalidId => {
                "substrate identifier must not be blank or contain control characters"
            }
            Self::InvalidName => {
                "substrate recipe name must not be blank or contain control characters"
            }
            Self::EmptyComposition => "substrate recipe must contain at least one material",
            Self::InvalidIngredientPercentage => {
                "ingredient dry-mass percentage must be finite and positive"
            }
            Self::DuplicateMaterial => {
                "substrate recipe cannot list the same material more than once"
            }
            Self::CompositionExceedsOneHundredPercent => {
                "ingredient dry-mass percentages cannot exceed 100 percent in total"
            }
        };
        formatter.write_str(message)
    }
}

impl std::error::Error for SubstrateError {}

/// One material reference and its share of the recipe's dry mass.
#[derive(Clone, Debug, PartialEq)]
pub struct SubstrateIngredient {
    material: MaterialReference,
    dry_mass_percent: f64,
}

impl SubstrateIngredient {
    pub fn new(material: MaterialReference, dry_mass_percent: f64) -> Result<Self, SubstrateError> {
        if !dry_mass_percent.is_finite() || dry_mass_percent <= 0.0 {
            return Err(SubstrateError::InvalidIngredientPercentage);
        }
        Ok(Self {
            material,
            dry_mass_percent,
        })
    }

    pub fn material(&self) -> &MaterialReference {
        &self.material
    }

    pub fn dry_mass_percent(&self) -> f64 {
        self.dry_mass_percent
    }
}

/// A versionable recipe definition. It deliberately does not own inventory,
/// supplier lots, moisture measurements, or Laboratory material master data.
#[derive(Clone, Debug, PartialEq)]
pub struct SubstrateRecipe {
    id: SubstrateId,
    name: String,
    ingredients: Vec<SubstrateIngredient>,
}

impl SubstrateRecipe {
    pub fn new(
        id: SubstrateId,
        name: impl Into<String>,
        ingredients: Vec<SubstrateIngredient>,
    ) -> Result<Self, SubstrateError> {
        let name = name.into();
        if name.trim().is_empty() || name.chars().any(char::is_control) {
            return Err(SubstrateError::InvalidName);
        }
        if ingredients.is_empty() {
            return Err(SubstrateError::EmptyComposition);
        }

        let mut materials = HashSet::with_capacity(ingredients.len());
        let mut total = 0.0;
        for ingredient in &ingredients {
            if !materials.insert(ingredient.material.clone()) {
                return Err(SubstrateError::DuplicateMaterial);
            }
            total += ingredient.dry_mass_percent;
        }
        if total > 100.0 + f64::EPSILON * 16.0 {
            return Err(SubstrateError::CompositionExceedsOneHundredPercent);
        }

        Ok(Self {
            id,
            name,
            ingredients,
        })
    }

    pub fn id(&self) -> &SubstrateId {
        &self.id
    }

    pub fn name(&self) -> &str {
        &self.name
    }

    pub fn ingredients(&self) -> &[SubstrateIngredient] {
        &self.ingredients
    }

    /// Percentage intentionally not allocated in the recipe definition.
    /// This can represent a future addition or an unspecified component;
    /// it is not interpreted as water or moisture.
    pub fn unallocated_dry_mass_percent(&self) -> f64 {
        (100.0
            - self
                .ingredients
                .iter()
                .map(|item| item.dry_mass_percent)
                .sum::<f64>())
        .max(0.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ingredient(reference: &str, percent: f64) -> SubstrateIngredient {
        SubstrateIngredient::new(MaterialReference::new(reference).unwrap(), percent).unwrap()
    }

    #[test]
    fn substrate_recipe_accepts_distinct_materials_with_partial_composition() {
        let recipe = SubstrateRecipe::new(
            SubstrateId::parse("SUB-001").unwrap(),
            "Pleurotus hardwood base",
            vec![
                ingredient("MAT-SAWDUST", 80.0),
                ingredient("MAT-BRAN", 15.0),
            ],
        )
        .unwrap();

        assert_eq!(recipe.ingredients().len(), 2);
        assert_eq!(recipe.unallocated_dry_mass_percent(), 5.0);
    }

    #[test]
    fn substrate_recipe_rejects_blank_name_and_empty_composition() {
        assert_eq!(
            SubstrateRecipe::new(
                SubstrateId::parse("SUB-1").unwrap(),
                " ",
                vec![ingredient("MAT-A", 100.0)]
            ),
            Err(SubstrateError::InvalidName)
        );
        assert_eq!(
            SubstrateRecipe::new(SubstrateId::parse("SUB-1").unwrap(), "Valid", vec![]),
            Err(SubstrateError::EmptyComposition)
        );
    }

    #[test]
    fn substrate_recipe_rejects_duplicate_materials_and_total_above_one_hundred() {
        assert_eq!(
            SubstrateRecipe::new(
                SubstrateId::parse("SUB-1").unwrap(),
                "Valid",
                vec![ingredient("MAT-A", 40.0), ingredient("MAT-A", 10.0)]
            ),
            Err(SubstrateError::DuplicateMaterial)
        );
        assert_eq!(
            SubstrateRecipe::new(
                SubstrateId::parse("SUB-1").unwrap(),
                "Valid",
                vec![ingredient("MAT-A", 60.0), ingredient("MAT-B", 41.0)]
            ),
            Err(SubstrateError::CompositionExceedsOneHundredPercent)
        );
    }

    #[test]
    fn substrate_ingredient_rejects_non_finite_or_non_positive_percentages() {
        for value in [0.0, -1.0, f64::NAN, f64::INFINITY] {
            assert_eq!(
                SubstrateIngredient::new(MaterialReference::new("MAT-A").unwrap(), value),
                Err(SubstrateError::InvalidIngredientPercentage)
            );
        }
    }
}
