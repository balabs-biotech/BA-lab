use std::collections::HashMap;

/// Stable identity for a laboratory catalogue material.
#[derive(Clone, Debug, Eq, Hash, PartialEq)]
pub struct MaterialId(String);

impl MaterialId {
    pub fn parse(value: impl Into<String>) -> Result<Self, MaterialRegisterError> {
        let value = value.into();
        if value.trim().is_empty() {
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
        if name.trim().is_empty() {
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
