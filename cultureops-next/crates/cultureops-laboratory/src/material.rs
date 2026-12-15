use std::collections::HashMap;

/// Stable identity for a laboratory catalogue material.
#[derive(Clone, Debug, Eq, Hash, PartialEq)]
pub struct MaterialId(String);

impl MaterialId {
    pub fn parse(value: impl Into<String>) -> Result<Self, MaterialRegisterError> {
        let value = value.into();
        if value.trim().is_empty() || value.chars().any(char::is_control) {
            return Err(MaterialRegisterError::InvalidIdentifier);
        }
        Ok(Self(value))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

/// Broad functional class of a material used in laboratory work.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum MaterialCategory {
    CultureMedium,
    Substrate,
    Spawn,
    Tissue,
    Reagent,
    Other,
}

/// Catalogue definition. Physical inventory and lot tracking are separate.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Material {
    id: MaterialId,
    name: String,
    category: MaterialCategory,
}

impl Material {
    pub fn new(
        id: impl Into<String>,
        name: impl Into<String>,
        category: MaterialCategory,
    ) -> Result<Self, MaterialRegisterError> {
        let id = MaterialId::parse(id)?;
        let name = name.into();
        if name.trim().is_empty() || name.chars().any(char::is_control) {
            return Err(MaterialRegisterError::InvalidName);
        }
        Ok(Self { id, name, category })
    }

    pub fn id(&self) -> &MaterialId {
        &self.id
    }

    pub fn name(&self) -> &str {
        &self.name
    }

    pub fn category(&self) -> MaterialCategory {
        self.category
    }
}

/// Validation failures for the laboratory material catalogue.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum MaterialRegisterError {
    InvalidIdentifier,
    InvalidName,
    DuplicateMaterialId,
    MaterialNotFound,
}

/// Owns material definitions without depending on Mycology or stock lots.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct MaterialRegister {
    materials: Vec<Material>,
    positions: HashMap<MaterialId, usize>,
}

impl MaterialRegister {
    pub fn new(materials: Vec<Material>) -> Result<Self, MaterialRegisterError> {
        let mut positions = HashMap::with_capacity(materials.len());
        for (position, material) in materials.iter().enumerate() {
            if positions.insert(material.id.clone(), position).is_some() {
                return Err(MaterialRegisterError::DuplicateMaterialId);
            }
        }
        Ok(Self {
            materials,
            positions,
        })
    }

    pub fn materials(&self) -> &[Material] {
        &self.materials
    }

    pub fn material(&self, id: &MaterialId) -> Result<&Material, MaterialRegisterError> {
        self.positions
            .get(id)
            .map(|position| &self.materials[*position])
            .ok_or(MaterialRegisterError::MaterialNotFound)
    }
}

#[cfg(test)]
mod material_register_tests {
    use super::*;

    #[test]
    fn material_definition_preserves_its_laboratory_identity_and_category() {
        let material = Material::new("MAT-AGAR", "Agar", MaterialCategory::CultureMedium).unwrap();

        assert_eq!(material.id().as_str(), "MAT-AGAR");
        assert_eq!(material.name(), "Agar");
        assert_eq!(material.category(), MaterialCategory::CultureMedium);
    }

    #[test]
    fn material_definition_rejects_blank_identity_and_name() {
        assert_eq!(
            Material::new("  ", "Agar", MaterialCategory::CultureMedium),
            Err(MaterialRegisterError::InvalidIdentifier)
        );
        assert_eq!(
            Material::new("MAT-AGAR", "  ", MaterialCategory::CultureMedium),
            Err(MaterialRegisterError::InvalidName)
        );
    }

    #[test]
    fn material_definition_rejects_control_characters_in_identity_and_name() {
        assert_eq!(
            Material::new("MAT-\\nAGAR", "Agar", MaterialCategory::CultureMedium),
            Err(MaterialRegisterError::InvalidIdentifier)
        );
        assert_eq!(
            Material::new("MAT-AGAR", "Agar\\u{007f}", MaterialCategory::CultureMedium),
            Err(MaterialRegisterError::InvalidName)
        );
    }

    #[test]
    fn material_register_rejects_duplicate_ids_and_resolves_exact_ids() {
        let agar = Material::new("MAT-AGAR", "Agar", MaterialCategory::CultureMedium).unwrap();
        let duplicate = MaterialRegister::new(vec![agar.clone(), agar]);
        assert_eq!(duplicate, Err(MaterialRegisterError::DuplicateMaterialId));

        let register = MaterialRegister::new(vec![
            Material::new("MAT-AGAR", "Agar", MaterialCategory::CultureMedium).unwrap(),
            Material::new("MAT-GRAIN", "Grain", MaterialCategory::Substrate).unwrap(),
        ])
        .unwrap();

        assert_eq!(
            register
                .material(&MaterialId::parse("MAT-AGAR").unwrap())
                .unwrap()
                .name(),
            "Agar"
        );
        assert_eq!(
            register.material(&MaterialId::parse("MAT-AGAR ").unwrap()),
            Err(MaterialRegisterError::MaterialNotFound)
        );
        assert_eq!(
            register.material(&MaterialId::parse("MAT-MISSING").unwrap()),
            Err(MaterialRegisterError::MaterialNotFound)
        );
    }
}
