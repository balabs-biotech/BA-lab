use super::*;

/// Converts the transitional Core material definitions into Laboratory's
/// canonical catalogue without making the Mycology register responsible for it.
pub(super) fn from_legacy_materials(
    materials: &[Material],
) -> Result<cultureops_laboratory::MaterialRegister, DomainError> {
    let converted = materials
        .iter()
        .map(|material| {
            cultureops_laboratory::Material::new(
                material.id.as_str(),
                material.name.clone(),
                match material.category {
                    MaterialCategory::CultureMedium => {
                        cultureops_laboratory::MaterialCategory::CultureMedium
                    }
                    MaterialCategory::Substrate => {
                        cultureops_laboratory::MaterialCategory::Substrate
                    }
                    MaterialCategory::Spawn => cultureops_laboratory::MaterialCategory::Spawn,
                    MaterialCategory::Tissue => cultureops_laboratory::MaterialCategory::Tissue,
                    MaterialCategory::Reagent => cultureops_laboratory::MaterialCategory::Reagent,
                    MaterialCategory::Other => cultureops_laboratory::MaterialCategory::Other,
                },
            )
            .map_err(map_material_register_error)
        })
        .collect::<Result<Vec<_>, _>>()?;

    cultureops_laboratory::MaterialRegister::new(converted).map_err(map_material_register_error)
}

fn map_material_register_error(error: cultureops_laboratory::MaterialRegisterError) -> DomainError {
    match error {
        cultureops_laboratory::MaterialRegisterError::InvalidIdentifier => {
            DomainError::InvalidIdentifier
        }
        cultureops_laboratory::MaterialRegisterError::InvalidName => {
            DomainError::InvalidMaterialName
        }
        cultureops_laboratory::MaterialRegisterError::DuplicateMaterialId => {
            DomainError::DuplicateMaterialId
        }
        cultureops_laboratory::MaterialRegisterError::MaterialNotFound => {
            DomainError::MaterialNotFound
        }
    }
}
