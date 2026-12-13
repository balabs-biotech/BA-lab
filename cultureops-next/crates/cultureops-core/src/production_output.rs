use crate::{
    MaterialLotId, MaterialLotRegister, ProductionLossId, ProductionOperationId,
    ProductionOperationRegister, ProductionOutputId, StockAllocationId, StockAllocationRegister,
    StockFulfillmentRegister, StockLedger, StockMovementId,
};
use std::collections::{HashMap, HashSet};

/// One produced batch. Its inventory lot is recorded separately in the material
/// lot register; this record adds the production operation that created it.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ProductionOutputRecord {
    id: ProductionOutputId,
    operation_id: ProductionOperationId,
    lot_id: MaterialLotId,
    produced_at: i64,
}

impl ProductionOutputRecord {
    pub fn new(
        id: ProductionOutputId,
        operation_id: ProductionOperationId,
        lot_id: MaterialLotId,
        produced_at: i64,
    ) -> Self {
        Self {
            id,
            operation_id,
            lot_id,
            produced_at,
        }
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

    pub fn produced_at(&self) -> i64 {
        self.produced_at
    }
}

/// Attributes a produced batch to a precise physical consumption movement.
/// This preserves exact source-lot genealogy when an allocation spans lots.
#[derive(Clone, Debug, PartialEq)]
pub struct ProductionInputLink {
    output_id: ProductionOutputId,
    movement_id: StockMovementId,
    quantity: f64,
}

impl ProductionInputLink {
    pub fn new(
        output_id: ProductionOutputId,
        movement_id: StockMovementId,
        quantity: f64,
    ) -> Result<Self, ProductionOutputError> {
        if !quantity.is_finite() || quantity <= 0.0 {
            return Err(ProductionOutputError::InvalidInputQuantity);
        }
        Ok(Self {
            output_id,
            movement_id,
            quantity,
        })
    }

    pub fn output_id(&self) -> &ProductionOutputId {
        &self.output_id
    }

    pub fn movement_id(&self) -> &StockMovementId {
        &self.movement_id
    }

    pub fn quantity(&self) -> f64 {
        self.quantity
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum ProductionOutputError {
    DuplicateOutputId,
    DuplicateOutputLot,
    DuplicateInputLink,
    DuplicateLossId,
    OutputNotFound(ProductionOutputId),
    OperationNotFound(ProductionOperationId),
    OutputLotNotFound(MaterialLotId),
    OutputLotTimestampMismatch,
    OutputBeforeOperationCreation,
    ConsumptionNotFound(StockMovementId),
    AllocationNotFound(StockAllocationId),
    AllocationOperationMismatch,
    InvalidInputQuantity,
    InvalidLossQuantity,
    InvalidLossReason,
    LossMigrationInvalidIdentifier,
    LossBeforeConsumption,
    LossAndOutputExceedConsumption(StockMovementId),
    InputAttributionExceedsConsumption(StockMovementId),
    InputConsumedAfterOutput,
    NoProductionYieldInput,
    NoProductionYieldOutput,
    IncompatibleProductionYieldUnits,
}

/// One explicitly recorded process loss, attributed to the exact consumed stock movement.
#[derive(Clone, Debug, PartialEq)]
pub struct ProductionLossRecord {
    id: ProductionLossId,
    operation_id: ProductionOperationId,
    movement_id: StockMovementId,
    quantity: f64,
    occurred_at: i64,
    reason: String,
}

impl ProductionLossRecord {
    pub fn new(
        id: ProductionLossId,
        operation_id: ProductionOperationId,
        movement_id: StockMovementId,
        quantity: f64,
        occurred_at: i64,
        reason: impl Into<String>,
    ) -> Result<Self, ProductionOutputError> {
        let reason = reason.into();
        if !quantity.is_finite() || quantity <= 0.0 {
            return Err(ProductionOutputError::InvalidLossQuantity);
        }
        if reason.trim().is_empty() {
            return Err(ProductionOutputError::InvalidLossReason);
        }
        Ok(Self {
            id,
            operation_id,
            movement_id,
            quantity,
            occurred_at,
            reason,
        })
    }

    pub fn id(&self) -> &ProductionLossId {
        &self.id
    }

    pub fn operation_id(&self) -> &ProductionOperationId {
        &self.operation_id
    }

    pub fn movement_id(&self) -> &StockMovementId {
        &self.movement_id
    }

    pub fn quantity(&self) -> f64 {
        self.quantity
    }

    pub fn occurred_at(&self) -> i64 {
        self.occurred_at
    }

    pub fn reason(&self) -> &str {
        &self.reason
    }

    /// Converts the compatibility record into Laboratory's canonical loss value.
    /// The allocation is supplied by the caller because legacy records only retain
    /// the physical movement, not its allocation identity.
    pub fn to_laboratory(
        &self,
        allocation_id: cultureops_laboratory::StockAllocationId,
    ) -> Result<cultureops_laboratory::ProductionLoss, ProductionOutputError> {
        let movement_id = cultureops_laboratory::StockMovementId::parse(self.movement_id.as_str())
            .map_err(|_| ProductionOutputError::LossMigrationInvalidIdentifier)?;

        cultureops_laboratory::ProductionLoss::new(
            self.id.as_str(),
            self.operation_id.clone(),
            allocation_id,
            movement_id,
            self.quantity,
            self.occurred_at,
            self.reason.clone(),
        )
        .map_err(|error| match error {
            cultureops_laboratory::ProductionLossError::InvalidIdentifier => {
                ProductionOutputError::LossMigrationInvalidIdentifier
            }
            cultureops_laboratory::ProductionLossError::InvalidQuantity => {
                ProductionOutputError::InvalidLossQuantity
            }
            cultureops_laboratory::ProductionLossError::InvalidReason => {
                ProductionOutputError::InvalidLossReason
            }
            _ => ProductionOutputError::LossMigrationInvalidIdentifier,
        })
    }
}

/// Validated loss records. Quantities use the source lot's unit and are never converted.
#[derive(Clone, Debug, PartialEq)]
pub struct ProductionLossRegister {
    losses: Vec<ProductionLossRecord>,
    laboratory_losses: Vec<cultureops_laboratory::ProductionLoss>,
}

impl ProductionLossRegister {
    pub fn new(
        losses: Vec<ProductionLossRecord>,
        outputs: &ProductionOutputRegister,
        operations: &ProductionOperationRegister,
        allocations: &StockAllocationRegister,
        fulfillment: &StockFulfillmentRegister,
        lots: &MaterialLotRegister,
        stock: &StockLedger,
    ) -> Result<Self, ProductionOutputError> {
        let mut ids = HashSet::with_capacity(losses.len());
        let mut losses_by_movement: HashMap<StockMovementId, f64> = HashMap::new();
        let mut laboratory_losses = Vec::with_capacity(losses.len());

        for loss in &losses {
            if !ids.insert(loss.id.clone()) {
                return Err(ProductionOutputError::DuplicateLossId);
            }
            operations
                .operation(&loss.operation_id)
                .map_err(|_| ProductionOutputError::OperationNotFound(loss.operation_id.clone()))?;

            let consumption = fulfillment
                .links()
                .iter()
                .find(|link| link.movement_id() == &loss.movement_id)
                .ok_or_else(|| {
                    ProductionOutputError::ConsumptionNotFound(loss.movement_id.clone())
                })?;
            let allocation = allocations
                .events()
                .iter()
                .find(|event| event.allocation_id() == consumption.allocation_id())
                .ok_or_else(|| {
                    ProductionOutputError::AllocationNotFound(consumption.allocation_id().clone())
                })?;
            if allocation.operation_id() != &loss.operation_id {
                return Err(ProductionOutputError::AllocationOperationMismatch);
            }
            let canonical_allocation_id = cultureops_laboratory::StockAllocationId::parse(
                consumption.allocation_id().as_str(),
            )
            .map_err(|_| ProductionOutputError::LossMigrationInvalidIdentifier)?;
            laboratory_losses.push(loss.to_laboratory(canonical_allocation_id)?);

            let movement = stock
                .movements()
                .iter()
                .find(|movement| movement.id() == &loss.movement_id)
                .expect("fulfillment register only contains validated movement references");
            if loss.occurred_at < movement.occurred_at() {
                return Err(ProductionOutputError::LossBeforeConsumption);
            }
            // Loss quantities use the source lot's unit_code. No conversion or
            // cross-unit aggregation is performed.
            lots.lot(movement.lot_id())
                .map_err(|_| ProductionOutputError::OutputLotNotFound(movement.lot_id().clone()))?;

            let attributed_to_outputs: f64 = outputs
                .input_links()
                .iter()
                .filter(|link| link.movement_id() == &loss.movement_id)
                .map(ProductionInputLink::quantity)
                .sum();
            let total_loss = losses_by_movement
                .entry(loss.movement_id.clone())
                .or_insert(0.0);
            *total_loss += loss.quantity;
            if attributed_to_outputs + *total_loss > -movement.quantity_delta() + f64::EPSILON {
                return Err(ProductionOutputError::LossAndOutputExceedConsumption(
                    loss.movement_id.clone(),
                ));
            }
        }
        Ok(Self {
            losses,
            laboratory_losses,
        })
    }

    /// Canonical Laboratory loss values, preserving their physical allocation genealogy.
    pub fn laboratory_losses(&self) -> &[cultureops_laboratory::ProductionLoss] {
        &self.laboratory_losses
    }

    pub fn losses(&self) -> &[ProductionLossRecord] {
        &self.losses
    }

    pub fn losses_for_operation(
        &self,
        operation_id: &ProductionOperationId,
    ) -> Vec<&ProductionLossRecord> {
        self.losses
            .iter()
            .filter(|loss| &loss.operation_id == operation_id)
            .collect()
    }

    pub fn total_loss_for_operation(&self, operation_id: &ProductionOperationId) -> f64 {
        self.losses_for_operation(operation_id)
            .iter()
            .map(|loss| loss.quantity)
            .sum()
    }
}

/// Errors raised while migrating the complete legacy loss register into Laboratory.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum ProductionLossMigrationError {
    InvalidIdentifier,
    Register(cultureops_laboratory::ProductionLossError),
}

impl ProductionLossRegister {
    /// Migrates all losses and delegates full genealogy and quantity reconciliation
    /// to Laboratory using explicitly supplied canonical registers.
    pub fn to_laboratory(
        &self,
        outputs: &cultureops_laboratory::ProductionOutputRegister,
        inputs: &cultureops_laboratory::ProductionInputRegister,
        allocations: &cultureops_laboratory::StockAllocationRegister,
        reservations: &cultureops_laboratory::StockReservationRegister,
        stock: &cultureops_laboratory::StockLedger,
        consumptions: &cultureops_laboratory::ProductionConsumptionRegister,
    ) -> Result<cultureops_laboratory::ProductionLossRegister, ProductionLossMigrationError> {
        let canonical = cultureops_laboratory::ProductionLossRegister::new_with_consumptions(
            self.laboratory_losses.clone(),
            outputs,
            inputs,
            allocations,
            reservations,
            stock,
            consumptions,
        )
        .map_err(ProductionLossMigrationError::Register)?;
        Ok(canonical)
    }
}

/// A unit-safe production yield summary for one operation. Losses are
/// reported separately; they are not added to the consumed-input denominator.
#[derive(Clone, Debug, PartialEq)]
pub struct ProductionYield {
    operation_id: ProductionOperationId,
    unit_code: String,
    input_quantity: f64,
    output_quantity: f64,
    loss_quantity: f64,
}

impl ProductionYield {
    /// Calculates yield through the canonical Laboratory domain model.
    ///
    /// This adapter keeps Core callers compatible while ensuring the
    /// production-yield rules are owned by the Laboratory bounded context.
    pub fn calculate_laboratory(
        operation_id: &cultureops_laboratory::ProductionOperationId,
        outputs: &cultureops_laboratory::ProductionOutputRegister,
        inputs: &cultureops_laboratory::ProductionInputRegister,
        losses: &cultureops_laboratory::ProductionLossRegister,
        stock: &cultureops_laboratory::StockLedger,
        lots: &cultureops_laboratory::MaterialLotRegister,
    ) -> Result<cultureops_laboratory::ProductionYield, cultureops_laboratory::ProductionYieldError>
    {
        cultureops_laboratory::ProductionYield::calculate(
            operation_id,
            outputs,
            inputs,
            losses,
            stock,
            lots,
        )
    }

    pub fn calculate(
        operation_id: &ProductionOperationId,
        outputs: &ProductionOutputRegister,
        losses: &ProductionLossRegister,
        allocations: &StockAllocationRegister,
        fulfillment: &StockFulfillmentRegister,
        stock: &StockLedger,
        lots: &MaterialLotRegister,
    ) -> Result<Self, ProductionOutputError> {
        let mut unit_code: Option<String> = None;
        let mut input_quantity = 0.0;
        let mut output_quantity = 0.0;
        let mut loss_quantity = 0.0;

        let mut add_quantity = |unit: &str| {
            match unit_code.as_deref() {
                Some(expected) if expected != unit => {
                    Err(ProductionOutputError::IncompatibleProductionYieldUnits)
                }
                None => {
                    unit_code = Some(unit.to_owned());
                    Ok(())
                }
                _ => Ok(()),
            }?;
            Ok::<(), ProductionOutputError>(())
        };

        for link in fulfillment.links() {
            let allocation = allocations
                .events()
                .iter()
                .find(|event| {
                    event.allocation_id() == link.allocation_id()
                        && event.kind() == crate::StockAllocationEventKind::Allocated
                })
                .ok_or_else(|| {
                    ProductionOutputError::AllocationNotFound(link.allocation_id().clone())
                })?;
            if allocation.operation_id() != operation_id {
                continue;
            }
            let movement = stock
                .movements()
                .iter()
                .find(|movement| movement.id() == link.movement_id())
                .ok_or_else(|| {
                    ProductionOutputError::ConsumptionNotFound(link.movement_id().clone())
                })?;
            let lot = lots
                .lot(movement.lot_id())
                .map_err(|_| ProductionOutputError::OutputLotNotFound(movement.lot_id().clone()))?;
            add_quantity(lot.unit_code())?;
            input_quantity += -movement.quantity_delta();
        }

        if input_quantity <= 0.0 {
            return Err(ProductionOutputError::NoProductionYieldInput);
        }

        for output in outputs
            .outputs()
            .iter()
            .filter(|output| output.operation_id() == operation_id)
        {
            let lot = lots
                .lot(output.lot_id())
                .map_err(|_| ProductionOutputError::OutputLotNotFound(output.lot_id().clone()))?;
            add_quantity(lot.unit_code())?;
            output_quantity += lot.quantity();
        }

        if output_quantity <= 0.0 {
            return Err(ProductionOutputError::NoProductionYieldOutput);
        }

        for loss in losses.losses_for_operation(operation_id) {
            let movement = stock
                .movements()
                .iter()
                .find(|movement| movement.id() == loss.movement_id())
                .ok_or_else(|| {
                    ProductionOutputError::ConsumptionNotFound(loss.movement_id().clone())
                })?;
            let lot = lots
                .lot(movement.lot_id())
                .map_err(|_| ProductionOutputError::OutputLotNotFound(movement.lot_id().clone()))?;
            add_quantity(lot.unit_code())?;
            loss_quantity += loss.quantity();
        }

        Ok(Self {
            operation_id: operation_id.clone(),
            unit_code: unit_code.ok_or(ProductionOutputError::NoProductionYieldInput)?,
            input_quantity,
            output_quantity,
            loss_quantity,
        })
    }

    pub fn operation_id(&self) -> &ProductionOperationId {
        &self.operation_id
    }
    pub fn unit_code(&self) -> &str {
        &self.unit_code
    }
    pub fn input_quantity(&self) -> f64 {
        self.input_quantity
    }
    pub fn output_quantity(&self) -> f64 {
        self.output_quantity
    }
    pub fn loss_quantity(&self) -> f64 {
        self.loss_quantity
    }
    pub fn ratio(&self) -> f64 {
        self.output_quantity / self.input_quantity
    }
    pub fn percentage(&self) -> f64 {
        self.ratio() * 100.0
    }
}

/// Validated production outputs and their input-allocation genealogy.
#[derive(Clone, Debug, PartialEq)]
pub struct ProductionOutputRegister {
    outputs: Vec<ProductionOutputRecord>,
    input_links: Vec<ProductionInputLink>,
    output_positions: HashMap<ProductionOutputId, usize>,
}

impl ProductionOutputRegister {
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        outputs: Vec<ProductionOutputRecord>,
        input_links: Vec<ProductionInputLink>,
        operations: &ProductionOperationRegister,
        lots: &MaterialLotRegister,
        allocations: &StockAllocationRegister,
        fulfillment: &StockFulfillmentRegister,
        stock: &StockLedger,
    ) -> Result<Self, ProductionOutputError> {
        let mut output_positions = HashMap::with_capacity(outputs.len());
        let mut output_lots = HashSet::with_capacity(outputs.len());

        for (position, output) in outputs.iter().enumerate() {
            if output_positions
                .insert(output.id.clone(), position)
                .is_some()
            {
                return Err(ProductionOutputError::DuplicateOutputId);
            }
            if !output_lots.insert(output.lot_id.clone()) {
                return Err(ProductionOutputError::DuplicateOutputLot);
            }

            let operation = operations.operation(&output.operation_id).map_err(|_| {
                ProductionOutputError::OperationNotFound(output.operation_id.clone())
            })?;
            if output.produced_at < operation.created_at() {
                return Err(ProductionOutputError::OutputBeforeOperationCreation);
            }

            let lot = lots
                .lot(&output.lot_id)
                .map_err(|_| ProductionOutputError::OutputLotNotFound(output.lot_id.clone()))?;
            if lot.received_at() != output.produced_at {
                return Err(ProductionOutputError::OutputLotTimestampMismatch);
            }
        }

        let mut unique_links = HashSet::with_capacity(input_links.len());
        let mut attributed_by_movement: HashMap<StockMovementId, f64> = HashMap::new();
        for link in &input_links {
            if !unique_links.insert((link.output_id.clone(), link.movement_id.clone())) {
                return Err(ProductionOutputError::DuplicateInputLink);
            }

            let output = output_positions
                .get(&link.output_id)
                .map(|position| &outputs[*position])
                .ok_or_else(|| ProductionOutputError::OutputNotFound(link.output_id.clone()))?;

            let consumption = fulfillment
                .links()
                .iter()
                .find(|consumption| consumption.movement_id() == &link.movement_id)
                .ok_or_else(|| {
                    ProductionOutputError::ConsumptionNotFound(link.movement_id.clone())
                })?;

            let allocation = allocations
                .events()
                .iter()
                .find(|event| event.allocation_id() == consumption.allocation_id())
                .ok_or_else(|| {
                    ProductionOutputError::AllocationNotFound(consumption.allocation_id().clone())
                })?;
            if allocation.operation_id() != &output.operation_id {
                return Err(ProductionOutputError::AllocationOperationMismatch);
            }

            let movement = stock
                .movements()
                .iter()
                .find(|movement| movement.id() == &link.movement_id)
                .expect("fulfillment register only contains validated movement references");
            if movement.occurred_at() > output.produced_at {
                return Err(ProductionOutputError::InputConsumedAfterOutput);
            }

            let attributed = attributed_by_movement
                .entry(link.movement_id.clone())
                .or_insert(0.0);
            *attributed += link.quantity;
            if *attributed > -movement.quantity_delta() + f64::EPSILON {
                return Err(ProductionOutputError::InputAttributionExceedsConsumption(
                    link.movement_id.clone(),
                ));
            }
        }

        Ok(Self {
            outputs,
            input_links,
            output_positions,
        })
    }

    pub fn outputs(&self) -> &[ProductionOutputRecord] {
        &self.outputs
    }

    pub fn input_links(&self) -> &[ProductionInputLink] {
        &self.input_links
    }

    pub fn output(
        &self,
        id: &ProductionOutputId,
    ) -> Result<&ProductionOutputRecord, ProductionOutputError> {
        self.output_positions
            .get(id)
            .map(|position| &self.outputs[*position])
            .ok_or_else(|| ProductionOutputError::OutputNotFound(id.clone()))
    }

    /// Returns distinct physical input lots attributed to this output. The
    /// quantities remain available on each input link in the source unit.
    pub fn source_lots_for_output(
        &self,
        output_id: &ProductionOutputId,
        stock: &StockLedger,
    ) -> Result<Vec<MaterialLotId>, ProductionOutputError> {
        self.output(output_id)?;
        let mut lot_ids = Vec::new();

        for input in self
            .input_links
            .iter()
            .filter(|link| &link.output_id == output_id)
        {
            let movement = stock
                .movements()
                .iter()
                .find(|movement| movement.id() == &input.movement_id)
                .expect("validated production input links always resolve to stock movements");
            if !lot_ids.contains(movement.lot_id()) {
                lot_ids.push(movement.lot_id().clone());
            }
        }

        Ok(lot_ids)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::*;

    pub(super) fn fixture() -> (
        ProductionOperationRegister,
        MaterialLotRegister,
        StockAllocationRegister,
        StockFulfillmentRegister,
        StockLedger,
    ) {
        fixture_with_units("kg", "kg")
    }

    fn fixture_with_units(
        input_unit: &str,
        output_unit: &str,
    ) -> (
        ProductionOperationRegister,
        MaterialLotRegister,
        StockAllocationRegister,
        StockFulfillmentRegister,
        StockLedger,
    ) {
        let materials = cultureops_laboratory::MaterialRegister::new(vec![
            cultureops_laboratory::Material::new(
                "MAT-IN",
                "Grain",
                cultureops_laboratory::MaterialCategory::Substrate,
            )
            .unwrap(),
            cultureops_laboratory::Material::new(
                "MAT-OUT",
                "Spawn",
                cultureops_laboratory::MaterialCategory::Spawn,
            )
            .unwrap(),
        ])
        .unwrap();
        let lots = MaterialLotRegister::from_catalog(
            vec![
                MaterialLot::new(
                    MaterialLotId::parse("LOT-IN").unwrap(),
                    MaterialId::parse("MAT-IN").unwrap(),
                    "SUP-1",
                    90,
                    None,
                    10.0,
                    input_unit,
                )
                .unwrap(),
                MaterialLot::new(
                    MaterialLotId::parse("LOT-OUT-1").unwrap(),
                    MaterialId::parse("MAT-OUT").unwrap(),
                    "PROD-1",
                    140,
                    None,
                    2.0,
                    output_unit,
                )
                .unwrap(),
                MaterialLot::new(
                    MaterialLotId::parse("LOT-OUT-2").unwrap(),
                    MaterialId::parse("MAT-OUT").unwrap(),
                    "PROD-2",
                    150,
                    None,
                    1.0,
                    output_unit,
                )
                .unwrap(),
            ],
            &materials,
        )
        .unwrap();
        let operation = ProductionOperation::new(
            ProductionOperationId::parse("OP-1").unwrap(),
            "Production",
            100,
            None,
            None,
        )
        .unwrap();
        let operations = ProductionOperationRegister::new(vec![operation], vec![]).unwrap();
        let stock = StockLedger::new(
            vec![StockMovement::new(
                StockMovementId::parse("MOVE-IN").unwrap(),
                MaterialLotId::parse("LOT-IN").unwrap(),
                StockMovementKind::Consumed,
                -2.0,
                130,
                None,
            )
            .unwrap()],
            &lots,
        )
        .unwrap();
        let reservations = StockReservationRegister::new(
            vec![StockReservationEvent::new(
                StockReservationEventId::parse("RES-EV").unwrap(),
                StockReservationId::parse("RES-1").unwrap(),
                MaterialLotId::parse("LOT-IN").unwrap(),
                StockReservationEventKind::Reserved,
                4.0,
                110,
            )
            .unwrap()],
            &lots,
            &stock,
        )
        .unwrap();
        let allocations = StockAllocationRegister::new(
            vec![StockAllocationEvent::new(
                StockAllocationEventId::parse("ALLOC-EV").unwrap(),
                StockAllocationId::parse("ALLOC-1").unwrap(),
                StockReservationId::parse("RES-1").unwrap(),
                ProductionOperationId::parse("OP-1").unwrap(),
                StockAllocationEventKind::Allocated,
                4.0,
                120,
            )
            .unwrap()],
            &reservations,
        )
        .unwrap();
        let fulfillment = StockFulfillmentRegister::new(
            vec![StockConsumptionLink::new(
                StockAllocationId::parse("ALLOC-1").unwrap(),
                StockMovementId::parse("MOVE-IN").unwrap(),
            )],
            &lots,
            &stock,
            &reservations,
            &allocations,
        )
        .unwrap();

        (operations, lots, allocations, fulfillment, stock)
    }

    #[test]
    fn production_losses_are_traced_to_source_movements_and_accumulate() {
        let (operations, lots, allocations, fulfillment, stock) = fixture();
        let outputs = ProductionOutputRegister::new(
            vec![ProductionOutputRecord::new(
                ProductionOutputId::parse("OUT-1").unwrap(),
                ProductionOperationId::parse("OP-1").unwrap(),
                MaterialLotId::parse("LOT-OUT-1").unwrap(),
                140,
            )],
            vec![ProductionInputLink::new(
                ProductionOutputId::parse("OUT-1").unwrap(),
                StockMovementId::parse("MOVE-IN").unwrap(),
                1.0,
            )
            .unwrap()],
            &operations,
            &lots,
            &allocations,
            &fulfillment,
            &stock,
        )
        .unwrap();

        let losses = ProductionLossRegister::new(
            vec![ProductionLossRecord::new(
                ProductionLossId::parse("LOSS-1").unwrap(),
                ProductionOperationId::parse("OP-1").unwrap(),
                StockMovementId::parse("MOVE-IN").unwrap(),
                0.5,
                135,
                "Contamination during handling",
            )
            .unwrap()],
            &outputs,
            &operations,
            &allocations,
            &fulfillment,
            &lots,
            &stock,
        )
        .unwrap();

        assert_eq!(
            losses.total_loss_for_operation(&ProductionOperationId::parse("OP-1").unwrap()),
            0.5
        );
        assert_eq!(losses.losses()[0].reason(), "Contamination during handling");
        let canonical = losses.laboratory_losses();
        assert_eq!(canonical.len(), 1);
        assert_eq!(canonical[0].id().as_str(), "LOSS-1");
        assert_eq!(canonical[0].operation_id().as_str(), "OP-1");
        assert_eq!(canonical[0].allocation_id().as_str(), "ALLOC-1");
        assert_eq!(canonical[0].movement_id().as_str(), "MOVE-IN");
        assert!((canonical[0].quantity() - 0.5).abs() < f64::EPSILON);
        assert_eq!(canonical[0].occurred_at(), 135);
        assert_eq!(canonical[0].reason(), "Contamination during handling");
    }

    #[test]
    fn production_losses_cannot_exceed_consumption_after_output_attribution() {
        let (operations, lots, allocations, fulfillment, stock) = fixture();
        let outputs = ProductionOutputRegister::new(
            vec![ProductionOutputRecord::new(
                ProductionOutputId::parse("OUT-1").unwrap(),
                ProductionOperationId::parse("OP-1").unwrap(),
                MaterialLotId::parse("LOT-OUT-1").unwrap(),
                140,
            )],
            vec![ProductionInputLink::new(
                ProductionOutputId::parse("OUT-1").unwrap(),
                StockMovementId::parse("MOVE-IN").unwrap(),
                1.5,
            )
            .unwrap()],
            &operations,
            &lots,
            &allocations,
            &fulfillment,
            &stock,
        )
        .unwrap();

        let result = ProductionLossRegister::new(
            vec![ProductionLossRecord::new(
                ProductionLossId::parse("LOSS-1").unwrap(),
                ProductionOperationId::parse("OP-1").unwrap(),
                StockMovementId::parse("MOVE-IN").unwrap(),
                0.6,
                135,
                "Spillage",
            )
            .unwrap()],
            &outputs,
            &operations,
            &allocations,
            &fulfillment,
            &lots,
            &stock,
        );

        assert_eq!(
            result,
            Err(ProductionOutputError::LossAndOutputExceedConsumption(
                StockMovementId::parse("MOVE-IN").unwrap()
            ))
        );
    }

    #[test]
    fn production_loss_rejects_blank_reason_and_invalid_quantity() {
        assert_eq!(
            ProductionLossRecord::new(
                ProductionLossId::parse("LOSS-1").unwrap(),
                ProductionOperationId::parse("OP-1").unwrap(),
                StockMovementId::parse("MOVE-IN").unwrap(),
                0.0,
                135,
                "Spillage",
            ),
            Err(ProductionOutputError::InvalidLossQuantity)
        );
        assert_eq!(
            ProductionLossRecord::new(
                ProductionLossId::parse("LOSS-1").unwrap(),
                ProductionOperationId::parse("OP-1").unwrap(),
                StockMovementId::parse("MOVE-IN").unwrap(),
                0.5,
                135,
                "  ",
            ),
            Err(ProductionOutputError::InvalidLossReason)
        );
    }

    #[test]
    fn production_yield_reports_inputs_outputs_and_losses_separately() {
        let (operations, lots, allocations, fulfillment, stock) = fixture();
        let outputs = ProductionOutputRegister::new(
            vec![
                ProductionOutputRecord::new(
                    ProductionOutputId::parse("OUT-1").unwrap(),
                    ProductionOperationId::parse("OP-1").unwrap(),
                    MaterialLotId::parse("LOT-OUT-1").unwrap(),
                    140,
                ),
                ProductionOutputRecord::new(
                    ProductionOutputId::parse("OUT-2").unwrap(),
                    ProductionOperationId::parse("OP-1").unwrap(),
                    MaterialLotId::parse("LOT-OUT-2").unwrap(),
                    150,
                ),
            ],
            vec![ProductionInputLink::new(
                ProductionOutputId::parse("OUT-1").unwrap(),
                StockMovementId::parse("MOVE-IN").unwrap(),
                1.5,
            )
            .unwrap()],
            &operations,
            &lots,
            &allocations,
            &fulfillment,
            &stock,
        )
        .unwrap();
        let losses = ProductionLossRegister::new(
            vec![ProductionLossRecord::new(
                ProductionLossId::parse("LOSS-1").unwrap(),
                ProductionOperationId::parse("OP-1").unwrap(),
                StockMovementId::parse("MOVE-IN").unwrap(),
                0.5,
                135,
                "Handling loss",
            )
            .unwrap()],
            &outputs,
            &operations,
            &allocations,
            &fulfillment,
            &lots,
            &stock,
        )
        .unwrap();

        let result = ProductionYield::calculate(
            &ProductionOperationId::parse("OP-1").unwrap(),
            &outputs,
            &losses,
            &allocations,
            &fulfillment,
            &stock,
            &lots,
        )
        .unwrap();

        assert_eq!(result.unit_code(), "kg");
        assert!((result.input_quantity() - 2.0).abs() < f64::EPSILON);
        assert!((result.output_quantity() - 3.0).abs() < f64::EPSILON);
        assert!((result.loss_quantity() - 0.5).abs() < f64::EPSILON);
        assert!((result.percentage() - 150.0).abs() < f64::EPSILON);
    }

    #[test]
    fn production_yield_rejects_incompatible_units_without_conversion() {
        let (operations, lots, allocations, fulfillment, stock) = fixture_with_units("kg", "L");
        let outputs = ProductionOutputRegister::new(
            vec![ProductionOutputRecord::new(
                ProductionOutputId::parse("OUT-1").unwrap(),
                ProductionOperationId::parse("OP-1").unwrap(),
                MaterialLotId::parse("LOT-OUT-1").unwrap(),
                140,
            )],
            vec![],
            &operations,
            &lots,
            &allocations,
            &fulfillment,
            &stock,
        )
        .unwrap();
        let losses = ProductionLossRegister::new(
            vec![],
            &outputs,
            &operations,
            &allocations,
            &fulfillment,
            &lots,
            &stock,
        )
        .unwrap();

        assert_eq!(
            ProductionYield::calculate(
                &ProductionOperationId::parse("OP-1").unwrap(),
                &outputs,
                &losses,
                &allocations,
                &fulfillment,
                &stock,
                &lots
            ),
            Err(ProductionOutputError::IncompatibleProductionYieldUnits)
        );
    }

    #[test]
    fn production_outputs_support_multiple_partial_batches_and_trace_input_lots() {
        let (operations, lots, allocations, fulfillment, stock) = fixture();
        let register = ProductionOutputRegister::new(
            vec![
                ProductionOutputRecord::new(
                    ProductionOutputId::parse("OUT-1").unwrap(),
                    ProductionOperationId::parse("OP-1").unwrap(),
                    MaterialLotId::parse("LOT-OUT-1").unwrap(),
                    140,
                ),
                ProductionOutputRecord::new(
                    ProductionOutputId::parse("OUT-2").unwrap(),
                    ProductionOperationId::parse("OP-1").unwrap(),
                    MaterialLotId::parse("LOT-OUT-2").unwrap(),
                    150,
                ),
            ],
            vec![
                ProductionInputLink::new(
                    ProductionOutputId::parse("OUT-1").unwrap(),
                    StockMovementId::parse("MOVE-IN").unwrap(),
                    1.0,
                )
                .unwrap(),
                ProductionInputLink::new(
                    ProductionOutputId::parse("OUT-2").unwrap(),
                    StockMovementId::parse("MOVE-IN").unwrap(),
                    1.0,
                )
                .unwrap(),
            ],
            &operations,
            &lots,
            &allocations,
            &fulfillment,
            &stock,
        )
        .unwrap();

        assert_eq!(register.outputs().len(), 2);
        assert_eq!(
            register
                .source_lots_for_output(&ProductionOutputId::parse("OUT-1").unwrap(), &stock)
                .unwrap(),
            vec![MaterialLotId::parse("LOT-IN").unwrap()]
        );
        assert_eq!(
            register
                .source_lots_for_output(&ProductionOutputId::parse("OUT-2").unwrap(), &stock)
                .unwrap(),
            vec![MaterialLotId::parse("LOT-IN").unwrap()]
        );
    }

    #[test]
    fn production_outputs_reject_input_attribution_above_actual_consumption() {
        let (operations, lots, allocations, fulfillment, stock) = fixture();
        let result = ProductionOutputRegister::new(
            vec![
                ProductionOutputRecord::new(
                    ProductionOutputId::parse("OUT-1").unwrap(),
                    ProductionOperationId::parse("OP-1").unwrap(),
                    MaterialLotId::parse("LOT-OUT-1").unwrap(),
                    140,
                ),
                ProductionOutputRecord::new(
                    ProductionOutputId::parse("OUT-2").unwrap(),
                    ProductionOperationId::parse("OP-1").unwrap(),
                    MaterialLotId::parse("LOT-OUT-2").unwrap(),
                    150,
                ),
            ],
            vec![
                ProductionInputLink::new(
                    ProductionOutputId::parse("OUT-1").unwrap(),
                    StockMovementId::parse("MOVE-IN").unwrap(),
                    1.5,
                )
                .unwrap(),
                ProductionInputLink::new(
                    ProductionOutputId::parse("OUT-2").unwrap(),
                    StockMovementId::parse("MOVE-IN").unwrap(),
                    1.0,
                )
                .unwrap(),
            ],
            &operations,
            &lots,
            &allocations,
            &fulfillment,
            &stock,
        );

        assert_eq!(
            result,
            Err(ProductionOutputError::InputAttributionExceedsConsumption(
                StockMovementId::parse("MOVE-IN").unwrap()
            ))
        );
    }

    #[test]
    fn production_outputs_reject_unknown_consumption_movements() {
        let (operations, lots, allocations, fulfillment, stock) = fixture();
        let result = ProductionOutputRegister::new(
            vec![ProductionOutputRecord::new(
                ProductionOutputId::parse("OUT-1").unwrap(),
                ProductionOperationId::parse("OP-1").unwrap(),
                MaterialLotId::parse("LOT-OUT-1").unwrap(),
                140,
            )],
            vec![ProductionInputLink::new(
                ProductionOutputId::parse("OUT-1").unwrap(),
                StockMovementId::parse("MOVE-MISSING").unwrap(),
                1.0,
            )
            .unwrap()],
            &operations,
            &lots,
            &allocations,
            &fulfillment,
            &stock,
        );

        assert_eq!(
            result,
            Err(ProductionOutputError::ConsumptionNotFound(
                StockMovementId::parse("MOVE-MISSING").unwrap()
            ))
        );
    }
}

#[cfg(test)]
mod laboratory_migration_contract_tests {
    use super::*;

    #[test]
    fn legacy_register_migrates_output_quantity_unit_and_timestamp() {
        use cultureops_laboratory::{
            Material, MaterialCategory, MaterialLot, MaterialLotRegister, MaterialRegister,
            ProductionOperation, ProductionOperationEvent, ProductionOperationEventId,
            ProductionOperationStatus, StockLedger, StockReservationRegister,
        };

        let (legacy_operations, legacy_lots, legacy_allocations, legacy_fulfillment, legacy_stock) =
            super::tests::fixture();
        let legacy = ProductionOutputRegister::new(
            vec![ProductionOutputRecord::new(
                ProductionOutputId::parse("OUT-1").unwrap(),
                ProductionOperationId::parse("OP-1").unwrap(),
                MaterialLotId::parse("LOT-OUT-1").unwrap(),
                140,
            )],
            vec![],
            &legacy_operations,
            &legacy_lots,
            &legacy_allocations,
            &legacy_fulfillment,
            &legacy_stock,
        )
        .unwrap();

        let materials = MaterialRegister::new(vec![Material::new(
            "MAT-OUT",
            "Spawn",
            MaterialCategory::Spawn,
        )
        .unwrap()])
        .unwrap();
        let lots = MaterialLotRegister::new(
            vec![
                MaterialLot::new("LOT-OUT-1", "MAT-OUT", "BATCH-OUT-1", 140, None, 2.0, "kg")
                    .unwrap(),
            ],
            &materials,
        )
        .unwrap();
        let operation_id = cultureops_laboratory::ProductionOperationId::parse("OP-1").unwrap();
        let operations = cultureops_laboratory::ProductionOperationRegister::new(
            vec![
                ProductionOperation::new(operation_id.clone(), "Production", 100, None, None)
                    .unwrap(),
            ],
            vec![ProductionOperationEvent::new(
                ProductionOperationEventId::parse("EV-START").unwrap(),
                operation_id,
                ProductionOperationStatus::Running,
                120,
                None,
                None,
            )
            .unwrap()],
        )
        .unwrap();
        let stock = StockLedger::new(vec![], &lots).unwrap();
        let reservations = StockReservationRegister::new(vec![], &lots, &stock).unwrap();
        let allocations =
            cultureops_laboratory::StockAllocationRegister::new(vec![], &reservations).unwrap();
        let fulfillment = cultureops_laboratory::StockFulfillmentRegister::new(
            vec![],
            &lots,
            &stock,
            &reservations,
            &allocations,
        )
        .unwrap();

        let (outputs, inputs) = legacy
            .to_laboratory(
                &operations,
                &lots,
                &allocations,
                &reservations,
                &fulfillment,
                &stock,
            )
            .unwrap();

        assert_eq!(outputs.outputs().len(), 1);
        assert_eq!(outputs.outputs()[0].quantity(), 2.0);
        assert_eq!(outputs.outputs()[0].unit_code(), "kg");
        assert_eq!(outputs.outputs()[0].produced_at(), 140);
        assert!(inputs.links().is_empty());
    }
}

/// Errors raised while moving a legacy Core production register into Laboratory.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum ProductionOutputMigrationError {
    InvalidIdentifier,
    Output(cultureops_laboratory::ProductionOutputError),
    Input(cultureops_laboratory::ProductionInputError),
}

impl ProductionOutputRegister {
    /// Rebuilds this compatibility register with Laboratory's canonical contracts.
    ///
    /// All canonical ledgers are supplied explicitly: the adapter never guesses
    /// allocation genealogy or reconstructs stock history from legacy identifiers.
    #[allow(clippy::too_many_arguments)]
    pub fn to_laboratory(
        &self,
        operations: &cultureops_laboratory::ProductionOperationRegister,
        lots: &cultureops_laboratory::MaterialLotRegister,
        allocations: &cultureops_laboratory::StockAllocationRegister,
        reservations: &cultureops_laboratory::StockReservationRegister,
        fulfillment: &cultureops_laboratory::StockFulfillmentRegister,
        stock: &cultureops_laboratory::StockLedger,
    ) -> Result<
        (
            cultureops_laboratory::ProductionOutputRegister,
            cultureops_laboratory::ProductionInputRegister,
        ),
        ProductionOutputMigrationError,
    > {
        use cultureops_laboratory::{
            MaterialLotId as LaboratoryMaterialLotId,
            ProductionInputLink as LaboratoryProductionInputLink,
            ProductionOperationId as LaboratoryProductionOperationId,
            ProductionOutput as LaboratoryProductionOutput,
            ProductionOutputId as LaboratoryProductionOutputId,
            StockAllocationId as LaboratoryStockAllocationId,
            StockMovementId as LaboratoryStockMovementId,
        };

        let mut canonical_outputs = Vec::with_capacity(self.outputs.len());
        for output in &self.outputs {
            let output_id = LaboratoryProductionOutputId::parse(output.id.as_str())
                .map_err(|_| ProductionOutputMigrationError::InvalidIdentifier)?;
            let operation_id = LaboratoryProductionOperationId::parse(output.operation_id.as_str())
                .map_err(|_| ProductionOutputMigrationError::InvalidIdentifier)?;
            let lot_id = LaboratoryMaterialLotId::parse(output.lot_id.as_str())
                .map_err(|_| ProductionOutputMigrationError::InvalidIdentifier)?;
            let lot = lots.lot(&lot_id).map_err(|_| {
                ProductionOutputMigrationError::Output(
                    cultureops_laboratory::ProductionOutputError::LotNotFound,
                )
            })?;
            canonical_outputs.push(
                LaboratoryProductionOutput::new(
                    output_id,
                    operation_id,
                    lot_id,
                    lot.quantity(),
                    lot.unit_code(),
                    output.produced_at,
                    None,
                )
                .map_err(ProductionOutputMigrationError::Output)?,
            );
        }

        let canonical_outputs = cultureops_laboratory::ProductionOutputRegister::new(
            canonical_outputs,
            operations,
            lots,
        )
        .map_err(ProductionOutputMigrationError::Output)?;

        let mut canonical_links = Vec::with_capacity(self.input_links.len());
        for link in &self.input_links {
            let output_id = LaboratoryProductionOutputId::parse(link.output_id.as_str())
                .map_err(|_| ProductionOutputMigrationError::InvalidIdentifier)?;
            let movement_id = LaboratoryStockMovementId::parse(link.movement_id.as_str())
                .map_err(|_| ProductionOutputMigrationError::InvalidIdentifier)?;
            let allocation = fulfillment
                .links()
                .iter()
                .find(|entry| entry.movement_id() == &movement_id)
                .ok_or(ProductionOutputMigrationError::Input(
                    cultureops_laboratory::ProductionInputError::AllocationNotFound,
                ))?;
            let allocation_id =
                LaboratoryStockAllocationId::parse(allocation.allocation_id().as_str())
                    .map_err(|_| ProductionOutputMigrationError::InvalidIdentifier)?;
            canonical_links.push(
                LaboratoryProductionInputLink::new(
                    output_id,
                    allocation_id,
                    movement_id,
                    link.quantity,
                )
                .map_err(ProductionOutputMigrationError::Input)?,
            );
        }

        let canonical_inputs = cultureops_laboratory::ProductionInputRegister::new(
            canonical_links,
            &canonical_outputs,
            allocations,
            reservations,
            stock,
            lots,
        )
        .map_err(ProductionOutputMigrationError::Input)?;

        Ok((canonical_outputs, canonical_inputs))
    }
}

#[cfg(test)]
mod production_loss_register_migration_tests {
    use super::*;

    #[test]
    fn legacy_loss_register_migrates_into_fully_reconciled_laboratory_register() {
        use cultureops_laboratory::{
            Material, MaterialCategory, MaterialLot, MaterialLotRegister, MaterialRegister,
            ProductionConsumption, ProductionConsumptionRegister, ProductionOperation,
            ProductionOperationEvent, ProductionOperationEventId, ProductionOperationRegister,
            ProductionOperationStatus, StockAllocationEvent, StockAllocationEventId,
            StockAllocationEventKind, StockAllocationRegister, StockConsumptionLink,
            StockFulfillmentRegister, StockLedger, StockMovement, StockMovementKind,
            StockReservationEvent, StockReservationEventId, StockReservationEventKind,
            StockReservationRegister,
        };

        let (legacy_operations, legacy_lots, legacy_allocations, legacy_fulfillment, legacy_stock) =
            super::tests::fixture();
        let legacy_outputs = ProductionOutputRegister::new(
            vec![
                ProductionOutputRecord::new(
                    ProductionOutputId::parse("OUT-1").unwrap(),
                    ProductionOperationId::parse("OP-1").unwrap(),
                    MaterialLotId::parse("LOT-OUT-1").unwrap(),
                    140,
                ),
                ProductionOutputRecord::new(
                    ProductionOutputId::parse("OUT-2").unwrap(),
                    ProductionOperationId::parse("OP-1").unwrap(),
                    MaterialLotId::parse("LOT-OUT-2").unwrap(),
                    150,
                ),
            ],
            vec![
                ProductionInputLink::new(
                    ProductionOutputId::parse("OUT-1").unwrap(),
                    StockMovementId::parse("MOVE-IN").unwrap(),
                    0.75,
                )
                .unwrap(),
                ProductionInputLink::new(
                    ProductionOutputId::parse("OUT-2").unwrap(),
                    StockMovementId::parse("MOVE-IN").unwrap(),
                    0.75,
                )
                .unwrap(),
            ],
            &legacy_operations,
            &legacy_lots,
            &legacy_allocations,
            &legacy_fulfillment,
            &legacy_stock,
        )
        .unwrap();
        let legacy_losses = ProductionLossRegister::new(
            vec![ProductionLossRecord::new(
                ProductionLossId::parse("LOSS-1").unwrap(),
                ProductionOperationId::parse("OP-1").unwrap(),
                StockMovementId::parse("MOVE-IN").unwrap(),
                0.5,
                135,
                "Contamination during handling",
            )
            .unwrap()],
            &legacy_outputs,
            &legacy_operations,
            &legacy_allocations,
            &legacy_fulfillment,
            &legacy_lots,
            &legacy_stock,
        )
        .unwrap();

        let materials = MaterialRegister::new(vec![
            Material::new("MAT-IN", "Grain", MaterialCategory::Substrate).unwrap(),
            Material::new("MAT-OUT", "Spawn", MaterialCategory::Spawn).unwrap(),
        ])
        .unwrap();
        let lots = MaterialLotRegister::new(
            vec![
                MaterialLot::new("LOT-IN", "MAT-IN", "SUP-1", 90, None, 10.0, "kg").unwrap(),
                MaterialLot::new("LOT-OUT-1", "MAT-OUT", "PROD-1", 140, None, 2.0, "kg").unwrap(),
                MaterialLot::new("LOT-OUT-2", "MAT-OUT", "PROD-2", 150, None, 1.0, "kg").unwrap(),
            ],
            &materials,
        )
        .unwrap();
        let operation_id = cultureops_laboratory::ProductionOperationId::parse("OP-1").unwrap();
        let operations = ProductionOperationRegister::new(
            vec![
                ProductionOperation::new(operation_id.clone(), "Production", 100, None, None)
                    .unwrap(),
            ],
            vec![ProductionOperationEvent::new(
                ProductionOperationEventId::parse("EV-START").unwrap(),
                operation_id.clone(),
                ProductionOperationStatus::Running,
                110,
                None,
                None,
            )
            .unwrap()],
        )
        .unwrap();
        let stock = StockLedger::new(
            vec![StockMovement::new(
                "MOVE-IN",
                "LOT-IN",
                StockMovementKind::Consumed,
                -2.0,
                130,
                None,
            )
            .unwrap()],
            &lots,
        )
        .unwrap();
        let reservations = StockReservationRegister::new(
            vec![StockReservationEvent::new(
                StockReservationEventId::parse("RES-EV").unwrap(),
                cultureops_laboratory::StockReservationId::parse("RES-1").unwrap(),
                cultureops_laboratory::MaterialLotId::parse("LOT-IN").unwrap(),
                StockReservationEventKind::Reserved,
                4.0,
                115,
            )
            .unwrap()],
            &lots,
            &stock,
        )
        .unwrap();
        let allocations = StockAllocationRegister::new(
            vec![StockAllocationEvent::new(
                StockAllocationEventId::parse("ALLOC-EV").unwrap(),
                cultureops_laboratory::StockAllocationId::parse("ALLOC-1").unwrap(),
                cultureops_laboratory::StockReservationId::parse("RES-1").unwrap(),
                operation_id.clone(),
                StockAllocationEventKind::Allocated,
                4.0,
                120,
            )
            .unwrap()],
            &reservations,
        )
        .unwrap();
        let fulfillment = StockFulfillmentRegister::new(
            vec![StockConsumptionLink::new(
                cultureops_laboratory::StockAllocationId::parse("ALLOC-1").unwrap(),
                cultureops_laboratory::StockMovementId::parse("MOVE-IN").unwrap(),
            )],
            &lots,
            &stock,
            &reservations,
            &allocations,
        )
        .unwrap();
        let (canonical_outputs, canonical_inputs) = legacy_outputs
            .to_laboratory(
                &operations,
                &lots,
                &allocations,
                &reservations,
                &fulfillment,
                &stock,
            )
            .unwrap();

        assert_eq!(canonical_inputs.links().len(), 2);
        assert_eq!(canonical_inputs.links()[0].output_id().as_str(), "OUT-1");
        assert_eq!(canonical_inputs.links()[1].output_id().as_str(), "OUT-2");
        for link in canonical_inputs.links() {
            assert_eq!(link.allocation_id().as_str(), "ALLOC-1");
            assert_eq!(link.movement_id().as_str(), "MOVE-IN");
            assert!((link.quantity() - 0.75).abs() < f64::EPSILON);
        }

        let consumptions = ProductionConsumptionRegister::new(
            vec![ProductionConsumption::new(
                operation_id,
                cultureops_laboratory::StockAllocationId::parse("ALLOC-1").unwrap(),
                cultureops_laboratory::StockMovementId::parse("MOVE-IN").unwrap(),
            )],
            &allocations,
            &reservations,
            &stock,
        )
        .unwrap();

        let canonical_losses = legacy_losses
            .to_laboratory(
                &canonical_outputs,
                &canonical_inputs,
                &allocations,
                &reservations,
                &stock,
                &consumptions,
            )
            .unwrap();

        assert_eq!(canonical_losses.losses().len(), 1);
        assert_eq!(canonical_losses.losses()[0].id().as_str(), "LOSS-1");
        assert_eq!(
            canonical_losses.losses()[0].allocation_id().as_str(),
            "ALLOC-1"
        );
        assert_eq!(
            canonical_losses.losses()[0].movement_id().as_str(),
            "MOVE-IN"
        );
        assert!(
            (canonical_losses.total_loss_for_operation(
                &cultureops_laboratory::ProductionOperationId::parse("OP-1").unwrap()
            ) - 0.5)
                .abs()
                < f64::EPSILON
        );
        let laboratory_materials = cultureops_laboratory::MaterialRegister::new(vec![
            cultureops_laboratory::Material::new(
                "MAT-IN",
                "Grain",
                cultureops_laboratory::MaterialCategory::Substrate,
            )
            .unwrap(),
            cultureops_laboratory::Material::new(
                "MAT-OUT",
                "Spawn",
                cultureops_laboratory::MaterialCategory::Spawn,
            )
            .unwrap(),
        ])
        .unwrap();
        let laboratory_lots = cultureops_laboratory::MaterialLotRegister::new(
            vec![
                cultureops_laboratory::MaterialLot::new(
                    "LOT-IN", "MAT-IN", "SUP-1", 90, None, 10.0, "kg",
                )
                .unwrap(),
                cultureops_laboratory::MaterialLot::new(
                    "LOT-OUT-1",
                    "MAT-OUT",
                    "PROD-1",
                    140,
                    None,
                    2.0,
                    "kg",
                )
                .unwrap(),
                cultureops_laboratory::MaterialLot::new(
                    "LOT-OUT-2",
                    "MAT-OUT",
                    "PROD-2",
                    150,
                    None,
                    1.0,
                    "kg",
                )
                .unwrap(),
            ],
            &laboratory_materials,
        )
        .unwrap();
        let laboratory_stock = cultureops_laboratory::StockLedger::new(
            vec![cultureops_laboratory::StockMovement::new(
                "MOVE-IN",
                "LOT-IN",
                cultureops_laboratory::StockMovementKind::Consumed,
                -2.0,
                130,
                None,
            )
            .unwrap()],
            &laboratory_lots,
        )
        .unwrap();
        let canonical_yield = cultureops_laboratory::ProductionYield::calculate(
            &cultureops_laboratory::ProductionOperationId::parse("OP-1").unwrap(),
            &canonical_outputs,
            &canonical_inputs,
            &canonical_losses,
            &laboratory_stock,
            &laboratory_lots,
        )
        .unwrap();
        assert_eq!(canonical_yield.unit_code(), "kg");
        assert!((canonical_yield.input_quantity() - 2.0).abs() < f64::EPSILON);
        assert!((canonical_yield.output_quantity() - 3.0).abs() < f64::EPSILON);
        assert!((canonical_yield.loss_quantity() - 0.5).abs() < f64::EPSILON);

        let migrated_yield = ProductionYield::calculate_laboratory(
            &cultureops_laboratory::ProductionOperationId::parse("OP-1").unwrap(),
            &canonical_outputs,
            &canonical_inputs,
            &canonical_losses,
            &laboratory_stock,
            &laboratory_lots,
        )
        .unwrap();
        assert_eq!(migrated_yield.unit_code(), "kg");
        assert!((migrated_yield.input_quantity() - 2.0).abs() < f64::EPSILON);
        assert!((migrated_yield.output_quantity() - 3.0).abs() < f64::EPSILON);
        assert!((migrated_yield.loss_quantity() - 0.5).abs() < f64::EPSILON);

        // ProductionYield remains a Core compatibility calculation. Exercise it
        // with the legacy Core registers; the canonical Laboratory migration above
        // is validated independently through canonical_losses.
        let legacy_operation_id = ProductionOperationId::parse("OP-1").unwrap();
        let production_yield = ProductionYield::calculate(
            &legacy_operation_id,
            &legacy_outputs,
            &legacy_losses,
            &legacy_allocations,
            &legacy_fulfillment,
            &legacy_stock,
            &legacy_lots,
        )
        .unwrap();

        assert!((production_yield.input_quantity() - 2.0).abs() < f64::EPSILON);
        assert!((production_yield.output_quantity() - 3.0).abs() < f64::EPSILON);
        assert!((production_yield.loss_quantity() - 0.5).abs() < f64::EPSILON);

        // The legacy compatibility path and canonical Laboratory calculation
        // must remain numerically equivalent while callers migrate.
        assert_eq!(production_yield.unit_code(), migrated_yield.unit_code());
        assert!(
            (production_yield.input_quantity() - migrated_yield.input_quantity()).abs()
                < f64::EPSILON
        );
        assert!(
            (production_yield.output_quantity() - migrated_yield.output_quantity()).abs()
                < f64::EPSILON
        );
        assert!(
            (production_yield.loss_quantity() - migrated_yield.loss_quantity()).abs()
                < f64::EPSILON
        );
        assert!((production_yield.ratio() - migrated_yield.ratio()).abs() < f64::EPSILON);
    }
}

#[cfg(test)]
mod production_loss_migration_record_tests {
    use super::*;

    #[test]
    fn legacy_loss_record_preserves_identity_quantity_timestamp_and_reason_in_laboratory() {
        let legacy = ProductionLossRecord::new(
            ProductionLossId::parse("LOSS-MIG").unwrap(),
            ProductionOperationId::parse("OP-MIG").unwrap(),
            StockMovementId::parse("MOVE-MIG").unwrap(),
            0.75,
            245,
            "Contamination removal",
        )
        .unwrap();
        let allocation = cultureops_laboratory::StockAllocationId::parse("ALLOC-MIG").unwrap();

        let canonical = legacy.to_laboratory(allocation).unwrap();

        assert_eq!(canonical.id().as_str(), "LOSS-MIG");
        assert_eq!(canonical.operation_id().as_str(), "OP-MIG");
        assert_eq!(canonical.allocation_id().as_str(), "ALLOC-MIG");
        assert_eq!(canonical.movement_id().as_str(), "MOVE-MIG");
        assert!((canonical.quantity() - 0.75).abs() < f64::EPSILON);
        assert_eq!(canonical.occurred_at(), 245);
        assert_eq!(canonical.reason(), "Contamination removal");
    }
}
