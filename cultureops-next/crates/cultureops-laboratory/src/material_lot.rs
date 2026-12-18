use std::collections::HashMap;

use crate::{MaterialId, MaterialRegister};
use cultureops_kernel::VersionedReference;

/// Stable identity for a received physical lot.
#[derive(Clone, Debug, Eq, Hash, PartialEq)]
pub struct MaterialLotId(String);

impl MaterialLotId {
    pub fn parse(value: impl Into<String>) -> Result<Self, MaterialLotRegisterError> {
        let value = value.into();
        if value.trim().is_empty() {
            return Err(MaterialLotRegisterError::InvalidIdentifier);
        }
        Ok(Self(value))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

/// A received quantity of one catalogue material.
#[derive(Clone, Debug, PartialEq)]
pub struct MaterialLot {
    id: MaterialLotId,
    material_id: MaterialId,
    material_contract_version: u16,
    lot_code: String,
    received_at: i64,
    expires_at: Option<i64>,
    quantity: f64,
    unit_code: String,
}

impl MaterialLot {
    pub fn new(
        id: impl AsRef<str>,
        material_id: impl AsRef<str>,
        lot_code: impl Into<String>,
        received_at: i64,
        expires_at: Option<i64>,
        quantity: f64,
        unit_code: impl Into<String>,
    ) -> Result<Self, MaterialLotRegisterError> {
        Self::from_versioned(
            id,
            material_id,
            VersionedReference::CURRENT_VERSION,
            lot_code,
            received_at,
            expires_at,
            quantity,
            unit_code,
        )
    }

    /// Creates a lot with an explicit version of its Laboratory material reference.
    // The constructor mirrors the lot's complete domain data; grouping these fields would obscure the API.
    #[allow(clippy::too_many_arguments)]
    pub fn from_versioned(
        id: impl AsRef<str>,
        material_id: impl AsRef<str>,
        material_contract_version: u16,
        lot_code: impl Into<String>,
        received_at: i64,
        expires_at: Option<i64>,
        quantity: f64,
        unit_code: impl Into<String>,
    ) -> Result<Self, MaterialLotRegisterError> {
        let id = MaterialLotId::parse(id.as_ref())?;
        let material_id = MaterialId::parse(material_id.as_ref())
            .map_err(|_| MaterialLotRegisterError::InvalidMaterialId)?;
        if material_contract_version == 0 {
            return Err(MaterialLotRegisterError::InvalidMaterialContractVersion);
        }
        let lot_code = lot_code.into();
        let unit_code = unit_code.into();
        if lot_code.trim().is_empty() {
            return Err(MaterialLotRegisterError::InvalidLotCode);
        }
        if !quantity.is_finite() || quantity <= 0.0 {
            return Err(MaterialLotRegisterError::InvalidQuantity);
        }
        if unit_code.trim().is_empty() {
            return Err(MaterialLotRegisterError::InvalidUnit);
        }
        if expires_at.is_some_and(|expiry| expiry < received_at) {
            return Err(MaterialLotRegisterError::ExpiryBeforeReceipt);
        }
        Ok(Self {
            id,
            material_id,
            material_contract_version,
            lot_code,
            received_at,
            expires_at,
            quantity,
            unit_code,
        })
    }

    pub fn id(&self) -> &MaterialLotId {
        &self.id
    }

    pub fn material_id(&self) -> &MaterialId {
        &self.material_id
    }

    pub fn material_contract_version(&self) -> u16 {
        self.material_contract_version
    }

    pub fn lot_code(&self) -> &str {
        &self.lot_code
    }

    pub fn received_at(&self) -> i64 {
        self.received_at
    }

    pub fn expires_at(&self) -> Option<i64> {
        self.expires_at
    }

    pub fn quantity(&self) -> f64 {
        self.quantity
    }

    pub fn unit_code(&self) -> &str {
        &self.unit_code
    }
}

/// Validation failures for physical material lots.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum MaterialLotRegisterError {
    InvalidIdentifier,
    InvalidMaterialId,
    InvalidMaterialContractVersion,
    InvalidLotCode,
    InvalidQuantity,
    InvalidUnit,
    ExpiryBeforeReceipt,
    DuplicateLotId,
    MaterialNotFound,
    LotNotFound,
}

/// Owns lots and validates their material references against Laboratory's catalogue.
#[derive(Clone, Debug, PartialEq)]
pub struct MaterialLotRegister {
    lots: Vec<MaterialLot>,
    positions: HashMap<MaterialLotId, usize>,
}

impl MaterialLotRegister {
    pub fn new(
        lots: Vec<MaterialLot>,
        materials: &MaterialRegister,
    ) -> Result<Self, MaterialLotRegisterError> {
        let mut positions = HashMap::with_capacity(lots.len());
        for (position, lot) in lots.iter().enumerate() {
            materials
                .material(&lot.material_id)
                .map_err(|_| MaterialLotRegisterError::MaterialNotFound)?;
            if positions.insert(lot.id.clone(), position).is_some() {
                return Err(MaterialLotRegisterError::DuplicateLotId);
            }
        }
        Ok(Self { lots, positions })
    }

    pub fn lots(&self) -> &[MaterialLot] {
        &self.lots
    }

    pub fn lot(&self, id: &MaterialLotId) -> Result<&MaterialLot, MaterialLotRegisterError> {
        self.positions
            .get(id)
            .map(|position| &self.lots[*position])
            .ok_or(MaterialLotRegisterError::LotNotFound)
    }
}

#[cfg(test)]
mod material_lot_register_tests {
    use super::*;
    use crate::{Material, MaterialCategory};

    fn catalogue() -> MaterialRegister {
        MaterialRegister::new(vec![
            Material::new("MAT-AGAR", "Agar", MaterialCategory::CultureMedium).unwrap(),
            Material::new("MAT-GRAIN", "Grain", MaterialCategory::Substrate).unwrap(),
        ])
        .unwrap()
    }

    fn lot(id: &str, material_id: &str) -> MaterialLot {
        MaterialLot::new(
            id,
            material_id,
            "SUPPLIER-BATCH-01",
            100,
            Some(500),
            2.5,
            "kg",
        )
        .unwrap()
    }

    #[test]
    fn material_lot_preserves_supplier_batch_receipt_expiry_quantity_and_unit() {
        let materials = catalogue();
        let lots = MaterialLotRegister::new(vec![lot("LOT-01", "MAT-AGAR")], &materials).unwrap();
        let found = lots.lot(&MaterialLotId::parse("LOT-01").unwrap()).unwrap();

        assert_eq!(found.id().as_str(), "LOT-01");
        assert_eq!(found.material_id().as_str(), "MAT-AGAR");
        assert_eq!(found.lot_code(), "SUPPLIER-BATCH-01");
        assert_eq!(found.received_at(), 100);
        assert_eq!(found.expires_at(), Some(500));
        assert_eq!(found.quantity(), 2.5);
        assert_eq!(found.unit_code(), "kg");
    }

    #[test]
    fn material_lot_preserves_explicit_material_reference_contract_version() {
        let materials = catalogue();
        let lot = MaterialLot::from_versioned(
            "LOT-V2",
            "MAT-AGAR",
            2,
            "BATCH-V2",
            100,
            Some(500),
            2.5,
            "kg",
        )
        .unwrap();
        let lots = MaterialLotRegister::new(vec![lot], &materials).unwrap();
        let found = lots.lot(&MaterialLotId::parse("LOT-V2").unwrap()).unwrap();

        assert_eq!(found.material_id().as_str(), "MAT-AGAR");
        assert_eq!(found.material_contract_version(), 2);
    }

    #[test]
    fn material_lot_rejects_nonpositive_or_nonfinite_quantity() {
        for quantity in [0.0, -1.0, f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
            assert_eq!(
                MaterialLot::new("LOT-01", "MAT-AGAR", "BATCH-01", 100, None, quantity, "kg"),
                Err(MaterialLotRegisterError::InvalidQuantity)
            );
        }
    }

    #[test]
    fn material_lot_rejects_blank_codes_units_and_expiry_before_receipt() {
        assert_eq!(
            MaterialLot::new("LOT-01", "MAT-AGAR", "  ", 100, None, 1.0, "kg"),
            Err(MaterialLotRegisterError::InvalidLotCode)
        );
        assert_eq!(
            MaterialLot::new("LOT-01", "MAT-AGAR", "BATCH-01", 100, None, 1.0, " "),
            Err(MaterialLotRegisterError::InvalidUnit)
        );
        assert_eq!(
            MaterialLot::new("LOT-01", "MAT-AGAR", "BATCH-01", 100, Some(99), 1.0, "kg"),
            Err(MaterialLotRegisterError::ExpiryBeforeReceipt)
        );
    }

    #[test]
    fn material_lot_register_rejects_unknown_materials_and_duplicate_lot_ids() {
        let materials = catalogue();
        assert_eq!(
            MaterialLotRegister::new(vec![lot("LOT-01", "MAT-MISSING")], &materials),
            Err(MaterialLotRegisterError::MaterialNotFound)
        );
        assert_eq!(
            MaterialLotRegister::new(
                vec![lot("LOT-01", "MAT-AGAR"), lot("LOT-01", "MAT-GRAIN")],
                &materials
            ),
            Err(MaterialLotRegisterError::DuplicateLotId)
        );
        let lots = MaterialLotRegister::new(vec![lot("LOT-01", "MAT-AGAR")], &materials).unwrap();
        assert_eq!(
            lots.lot(&MaterialLotId::parse("LOT-MISSING").unwrap()),
            Err(MaterialLotRegisterError::LotNotFound)
        );
    }
}
