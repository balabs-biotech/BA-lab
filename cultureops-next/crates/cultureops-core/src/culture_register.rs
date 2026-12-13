use super::*;

/// Compatibility façade combining the biological register with Laboratory
/// material lookup for callers that have not yet migrated to application ports.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct CultureRegister {
    catalog: BiologicalCatalog,
    biological: MycologyCultureRegister,
    materials: Vec<Material>,
    material_positions: HashMap<String, usize>,
}

impl CultureRegister {
    /// Compatibility constructor for callers that still provide Laboratory
    /// material definitions alongside biological cultures.
    pub fn new(
        catalog: BiologicalCatalog,
        materials: Vec<Material>,
        cultures: Vec<CultureRecord>,
    ) -> Result<Self, DomainError> {
        let laboratory_catalog =
            material_catalog_compatibility::from_legacy_materials(&materials)?;
        let mut material_positions = HashMap::with_capacity(materials.len());
        for (position, material) in materials.iter().enumerate() {
            material_positions.insert(material.id.as_str().to_owned(), position);
        }

        for culture in &cultures {
            let material_id =
                cultureops_laboratory::MaterialId::parse(culture.material_id.as_str())
                    .map_err(|_| DomainError::InvalidIdentifier)?;
            if laboratory_catalog.material(&material_id).is_err() {
                return Err(DomainError::MaterialNotFoundForCulture {
                    culture: culture.id.clone(),
                    material: MaterialId::parse(culture.material_id.as_str())
                        .map_err(|_| DomainError::InvalidIdentifier)?,
                });
            }
        }

        let mut register = Self::from_biological(catalog, cultures)?;
        register.materials = materials;
        register.material_positions = material_positions;
        Ok(register)
    }

    /// Builds the biological register without requiring a Laboratory catalogue.
    ///
    /// Material references remain opaque in Mycology; resolving them against
    /// physical material definitions is an application/Laboratory concern.
    pub fn from_biological(
        catalog: BiologicalCatalog,
        cultures: Vec<CultureRecord>,
    ) -> Result<Self, DomainError> {
        let biological =
            MycologyCultureRegister::new(catalog.inner.clone(), cultures).map_err(|error| {
                match error {
                    MycologyCultureRegisterError::DuplicateCultureId => {
                        DomainError::DuplicateCultureId
                    }
                    MycologyCultureRegisterError::StrainNotFound { culture, strain } => {
                        DomainError::StrainNotFoundForCulture { culture, strain }
                    }
                    MycologyCultureRegisterError::InvalidRootGeneration { culture } => {
                        DomainError::InvalidRootGeneration { culture }
                    }
                    MycologyCultureRegisterError::MissingParent { child, parent } => {
                        DomainError::MissingParent { child, parent }
                    }
                    MycologyCultureRegisterError::ParentStrainMismatch { child, parent } => {
                        DomainError::ParentStrainMismatch { child, parent }
                    }
                    MycologyCultureRegisterError::GenerationOverflow { parent } => {
                        DomainError::GenerationOverflow { parent }
                    }
                    MycologyCultureRegisterError::InvalidChildGeneration {
                        child,
                        expected,
                        actual,
                    } => DomainError::InvalidChildGeneration {
                        child,
                        expected,
                        actual,
                    },
                    MycologyCultureRegisterError::SelfParent => DomainError::SelfParent,
                    MycologyCultureRegisterError::LineageCycle => DomainError::LineageCycle,
                    MycologyCultureRegisterError::CultureNotFound => DomainError::CultureNotFound,
                }
            })?;

        Ok(Self {
            catalog,
            biological,
            materials: Vec::new(),
            material_positions: HashMap::new(),
        })
    }

    pub(super) fn biological_register(&self) -> &MycologyCultureRegister {
        &self.biological
    }

    pub fn catalog(&self) -> &BiologicalCatalog {
        &self.catalog
    }

    pub fn materials(&self) -> &[Material] {
        &self.materials
    }

    pub fn cultures(&self) -> &[CultureRecord] {
        self.biological.cultures()
    }

    pub fn material(&self, id: &MaterialId) -> Result<&Material, DomainError> {
        self.material_positions
            .get(id.as_str())
            .map(|position| &self.materials[*position])
            .ok_or(DomainError::MaterialNotFound)
    }

    pub fn culture(&self, id: &CultureId) -> Result<&CultureRecord, DomainError> {
        self.biological
            .culture(id)
            .map_err(|_| DomainError::CultureNotFound)
    }
}
