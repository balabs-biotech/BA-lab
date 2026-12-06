use std::collections::HashSet;

use crate::{
    MaterialLotId, MaterialLotRegister, ProductionOperationId, ProductionOperationRegister,
    ProductionOperationStatus,
};

/// Stable identity for one material lot produced by a laboratory operation.
#[derive(Clone, Debug, Eq, Hash, PartialEq)]
pub struct ProductionOutputId(String);

impl ProductionOutputId {
    pub fn parse(value: impl Into<String>) -> Result<Self, ProductionOutputError> {
        let value = value.into();
        if value.trim().is_empty() {
            return Err(ProductionOutputError::InvalidIdentifier);
        }
        Ok(Self(value))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

/// Immutable record that a production operation yielded a specific material lot.
#[derive(Clone, Debug, PartialEq)]
pub struct ProductionOutput {
    id: ProductionOutputId,
    operation_id: ProductionOperationId,
    lot_id: MaterialLotId,
    quantity: f64,
    unit_code: String,
    produced_at: i64,
    note: Option<String>,
}

impl ProductionOutput {
    pub fn new(
        id: ProductionOutputId,
        operation_id: ProductionOperationId,
        lot_id: MaterialLotId,
        quantity: f64,
        unit_code: impl Into<String>,
        produced_at: i64,
        note: Option<String>,
    ) -> Result<Self, ProductionOutputError> {
        let unit_code = unit_code.into();
        if !quantity.is_finite() || quantity <= 0.0 {
            return Err(ProductionOutputError::InvalidQuantity);
        }
        if unit_code.trim().is_empty() {
            return Err(ProductionOutputError::InvalidUnit);
        }
        if note.as_ref().is_some_and(|value| value.trim().is_empty()) {
            return Err(ProductionOutputError::InvalidNote);
        }
        Ok(Self {
            id,
            operation_id,
            lot_id,
            quantity,
            unit_code,
            produced_at,
            note,
        })
    }

    pub fn id(&self) -> &ProductionOutputId {
        &self.id
    }

    pub fn operation_id(&self) -> &ProductionOperationId {
        &self.operation_id
    }

    pub fn lot_id(&self) -> &MaterialLotId {
        &self.lot_id
    }

    pub fn quantity(&self) -> f64 {
        self.quantity
    }

    pub fn unit_code(&self) -> &str {
        &self.unit_code
    }

    pub fn produced_at(&self) -> i64 {
        self.produced_at
    }

    pub fn note(&self) -> Option<&str> {
        self.note.as_deref()
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum ProductionOutputError {
    InvalidIdentifier,
    InvalidQuantity,
    InvalidUnit,
    InvalidNote,
    DuplicateOutputId,
    DuplicateOutputLot,
    OperationNotFound,
    OperationNotRunning,
    LotNotFound,
    OutputBeforeOperationCreation,
    LotReceiptDoesNotMatchProductionTime,
    OutputQuantityDoesNotMatchLot,
    OutputUnitDoesNotMatchLot,
}

/// Validated output records. Each produced lot is linked to exactly one
/// production operation and must agree with the physical lot register.
#[derive(Clone, Debug, PartialEq)]
pub struct ProductionOutputRegister {
    outputs: Vec<ProductionOutput>,
}

impl ProductionOutputRegister {
    pub fn new(
        outputs: Vec<ProductionOutput>,
        operations: &ProductionOperationRegister,
        lots: &MaterialLotRegister,
    ) -> Result<Self, ProductionOutputError> {
        let mut output_ids = HashSet::with_capacity(outputs.len());
        let mut lot_ids = HashSet::with_capacity(outputs.len());

        for output in &outputs {
            if !output_ids.insert(output.id.clone()) {
                return Err(ProductionOutputError::DuplicateOutputId);
            }
            if !lot_ids.insert(output.lot_id.clone()) {
                return Err(ProductionOutputError::DuplicateOutputLot);
            }

            let operation = operations
                .operation(&output.operation_id)
                .map_err(|_| ProductionOutputError::OperationNotFound)?;
            if output.produced_at < operation.created_at() {
                return Err(ProductionOutputError::OutputBeforeOperationCreation);
            }

            let status = operations
                .events_for(&output.operation_id)
                .map_err(|_| ProductionOutputError::OperationNotFound)?
                .into_iter()
                .filter(|event| event.occurred_at() <= output.produced_at)
                .next_back()
                .map(|event| event.status())
                .unwrap_or(ProductionOperationStatus::Planned);
            if status != ProductionOperationStatus::Running
                && status != ProductionOperationStatus::Completed
            {
                return Err(ProductionOutputError::OperationNotRunning);
            }

            let lot = lots
                .lot(&output.lot_id)
                .map_err(|_| ProductionOutputError::LotNotFound)?;
            if lot.received_at() != output.produced_at {
                return Err(ProductionOutputError::LotReceiptDoesNotMatchProductionTime);
            }
            if (lot.quantity() - output.quantity).abs() > f64::EPSILON {
                return Err(ProductionOutputError::OutputQuantityDoesNotMatchLot);
            }
            if lot.unit_code() != output.unit_code {
                return Err(ProductionOutputError::OutputUnitDoesNotMatchLot);
            }
        }

        Ok(Self { outputs })
    }

    pub fn outputs(&self) -> &[ProductionOutput] {
        &self.outputs
    }

    pub fn outputs_for_operation(
        &self,
        operation_id: &ProductionOperationId,
    ) -> Vec<&ProductionOutput> {
        self.outputs
            .iter()
            .filter(|output| &output.operation_id == operation_id)
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        Material, MaterialCategory, MaterialLot, MaterialLotRegister, MaterialRegister,
        ProductionOperation, ProductionOperationEvent, ProductionOperationEventId,
        ProductionOperationId, ProductionOperationStatus,
    };

    fn fixture() -> (
        ProductionOperationRegister,
        MaterialLotRegister,
        ProductionOperationId,
    ) {
        let operation_id = ProductionOperationId::parse("OP-OUTPUT").unwrap();
        let operation = ProductionOperation::new(
            operation_id.clone(),
            "Prepare grain spawn",
            100,
            Some(110),
            Some(160),
        )
        .unwrap();
        let events = vec![
            ProductionOperationEvent::new(
                ProductionOperationEventId::parse("EV-START").unwrap(),
                operation_id.clone(),
                ProductionOperationStatus::Running,
                110,
                None,
                None,
            )
            .unwrap(),
            ProductionOperationEvent::new(
                ProductionOperationEventId::parse("EV-COMPLETE").unwrap(),
                operation_id.clone(),
                ProductionOperationStatus::Completed,
                160,
                None,
                None,
            )
            .unwrap(),
        ];
        let operations = ProductionOperationRegister::new(vec![operation], events).unwrap();
        let materials = MaterialRegister::new(vec![Material::new(
            "MAT-SPAWN",
            "Grain spawn",
            MaterialCategory::Substrate,
        )
        .unwrap()])
        .unwrap();
        let lots = MaterialLotRegister::new(
            vec![MaterialLot::new(
                "LOT-SPAWN-01",
                "MAT-SPAWN",
                "PRODUCTION-OP-OUTPUT",
                140,
                None,
                4.5,
                "kg",
            )
            .unwrap()],
            &materials,
        )
        .unwrap();
        (operations, lots, operation_id)
    }

    fn output(
        operation_id: ProductionOperationId,
        quantity: f64,
        unit: &str,
        produced_at: i64,
    ) -> ProductionOutput {
        ProductionOutput::new(
            ProductionOutputId::parse("OUT-01").unwrap(),
            operation_id,
            MaterialLotId::parse("LOT-SPAWN-01").unwrap(),
            quantity,
            unit,
            produced_at,
            Some("Quality checked".to_owned()),
        )
        .unwrap()
    }

    #[test]
    fn output_register_links_a_running_operation_to_its_exact_produced_lot() {
        let (operations, lots, operation_id) = fixture();
        let register = ProductionOutputRegister::new(
            vec![output(operation_id.clone(), 4.5, "kg", 140)],
            &operations,
            &lots,
        )
        .unwrap();

        assert_eq!(register.outputs().len(), 1);
        assert_eq!(register.outputs()[0].lot_id().as_str(), "LOT-SPAWN-01");
        assert_eq!(register.outputs()[0].quantity(), 4.5);
        assert_eq!(register.outputs_for_operation(&operation_id).len(), 1);
    }

    #[test]
    fn output_register_rejects_duplicate_output_ids_and_duplicate_lots() {
        let (operations, lots, operation_id) = fixture();
        let first = output(operation_id.clone(), 4.5, "kg", 140);
        let mut duplicate_id = first.clone();
        duplicate_id.quantity = 2.0;
        assert_eq!(
            ProductionOutputRegister::new(vec![first.clone(), duplicate_id], &operations, &lots),
            Err(ProductionOutputError::DuplicateOutputId)
        );

        let mut duplicate_lot = first.clone();
        duplicate_lot.id = ProductionOutputId::parse("OUT-02").unwrap();
        assert_eq!(
            ProductionOutputRegister::new(vec![first, duplicate_lot], &operations, &lots),
            Err(ProductionOutputError::DuplicateOutputLot)
        );
    }

    #[test]
    fn output_register_rejects_nonrunning_operations_and_outputs_before_creation() {
        let (operations, lots, operation_id) = fixture();
        assert_eq!(
            ProductionOutputRegister::new(
                vec![output(operation_id.clone(), 4.5, "kg", 95)],
                &operations,
                &lots
            ),
            Err(ProductionOutputError::OutputBeforeOperationCreation)
        );

        let planned = ProductionOperationRegister::new(
            vec![ProductionOperation::new(
                operation_id.clone(),
                "Planned operation",
                100,
                None,
                None,
            )
            .unwrap()],
            vec![],
        )
        .unwrap();
        assert_eq!(
            ProductionOutputRegister::new(
                vec![output(operation_id, 4.5, "kg", 140)],
                &planned,
                &lots
            ),
            Err(ProductionOutputError::OperationNotRunning)
        );
    }

    #[test]
    fn output_register_requires_produced_lot_quantity_unit_and_receipt_time_to_match() {
        let (operations, lots, operation_id) = fixture();
        assert_eq!(
            ProductionOutputRegister::new(
                vec![output(operation_id.clone(), 4.0, "kg", 140)],
                &operations,
                &lots
            ),
            Err(ProductionOutputError::OutputQuantityDoesNotMatchLot)
        );
        assert_eq!(
            ProductionOutputRegister::new(
                vec![output(operation_id.clone(), 4.5, "L", 140)],
                &operations,
                &lots
            ),
            Err(ProductionOutputError::OutputUnitDoesNotMatchLot)
        );
        assert_eq!(
            ProductionOutputRegister::new(
                vec![output(operation_id, 4.5, "kg", 150)],
                &operations,
                &lots
            ),
            Err(ProductionOutputError::LotReceiptDoesNotMatchProductionTime)
        );
    }
}
