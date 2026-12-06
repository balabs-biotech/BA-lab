use std::collections::HashMap;

use crate::{MaterialId, MaterialRegister};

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
        let id = MaterialLotId::parse(id.as_ref())?;
        let material_id = MaterialId::parse(material_id.as_ref())
            .map_err(|_| MaterialLotRegisterError::InvalidMaterialId)?;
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
