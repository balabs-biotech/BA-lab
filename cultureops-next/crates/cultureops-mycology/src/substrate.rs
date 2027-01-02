//! Mycology-owned substrate recipe identity and dry-mass composition rules.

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
            vec![ingredient("MAT-SAWDUST", 80.0), ingredient("MAT-BRAN", 15.0)],
        ).unwrap();

        assert_eq!(recipe.ingredients().len(), 2);
        assert_eq!(recipe.unallocated_dry_mass_percent(), 5.0);
    }

    #[test]
    fn substrate_recipe_rejects_blank_name_and_empty_composition() {
        assert_eq!(
            SubstrateRecipe::new(SubstrateId::parse("SUB-1").unwrap(), " ", vec![ingredient("MAT-A", 100.0)]),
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
