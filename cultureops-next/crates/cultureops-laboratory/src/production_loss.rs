use std::collections::{HashMap, HashSet};

use crate::{
    MaterialLotRegister, ProductionInputRegister, ProductionOperationId, ProductionOutputRegister,
    StockAllocationId, StockAllocationRegister, StockLedger, StockMovementId, StockMovementKind,
    StockReservationRegister,
};

/// Stable identity for one recorded production loss.
#[derive(Clone, Debug, Eq, Hash, PartialEq)]
pub struct ProductionLossId(String);

impl ProductionLossId {
    pub fn parse(value: impl Into<String>) -> Result<Self, ProductionLossError> {
        let value = value.into();
        if value.trim().is_empty() {
            return Err(ProductionLossError::InvalidIdentifier);
        }
        Ok(Self(value))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

/// A loss quantity attributed to a physical input consumption.
#[derive(Clone, Debug, PartialEq)]
pub struct ProductionLoss {
    id: ProductionLossId,
    operation_id: ProductionOperationId,
    allocation_id: StockAllocationId,
    movement_id: StockMovementId,
    quantity: f64,
    occurred_at: i64,
    reason: String,
}

impl ProductionLoss {
    pub fn new(
        id: impl Into<String>,
        operation_id: ProductionOperationId,
        allocation_id: StockAllocationId,
        movement_id: StockMovementId,
        quantity: f64,
        occurred_at: i64,
        reason: impl Into<String>,
    ) -> Result<Self, ProductionLossError> {
        let id = ProductionLossId::parse(id)?;
        let reason = reason.into();
        if !quantity.is_finite() || quantity <= 0.0 {
            return Err(ProductionLossError::InvalidQuantity);
        }
        if reason.trim().is_empty() {
            return Err(ProductionLossError::InvalidReason);
        }
        Ok(Self {
            id,
            operation_id,
            allocation_id,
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

    pub fn allocation_id(&self) -> &StockAllocationId {
        &self.allocation_id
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
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum ProductionLossError {
    InvalidIdentifier,
    InvalidQuantity,
    InvalidReason,
    DuplicateLossId,
    InputNotLinkedToOperation,
    MovementNotFound,
    MovementMustBeConsumption,
    LossBeforeConsumption,
    OutputAndLossExceedConsumption,
    UnreconciledConsumption,
    AllocationNotFound,
    AllocationOperationMismatch,
    AllocationNotActiveAtConsumption,
    ReservationNotActiveAtConsumption,
    ReservationLotMismatch,
    ConsumptionExceedsAllocation,
    ConsumptionRegistration(crate::ProductionConsumptionError),
}

/// Validated loss records reconciled against output attribution and source movements.
#[derive(Clone, Debug, PartialEq)]
pub struct ProductionLossRegister {
    losses: Vec<ProductionLoss>,
}

impl ProductionLossRegister {
    pub fn new_with_consumptions(
        losses: Vec<ProductionLoss>,
        outputs: &ProductionOutputRegister,
        inputs: &ProductionInputRegister,
        allocations: &StockAllocationRegister,
        reservations: &StockReservationRegister,
        stock: &StockLedger,
        consumptions: &crate::ProductionConsumptionRegister,
    ) -> Result<Self, ProductionLossError> {
        let register = Self::new(losses, outputs, inputs, allocations, reservations, stock)?;
        consumptions
            .validate_genealogy(inputs, outputs, &register)
            .map_err(ProductionLossError::ConsumptionRegistration)?;
        Ok(register)
    }

    pub fn new(
        losses: Vec<ProductionLoss>,
        outputs: &ProductionOutputRegister,
        inputs: &ProductionInputRegister,
        allocations: &StockAllocationRegister,
        reservations: &StockReservationRegister,
        stock: &StockLedger,
    ) -> Result<Self, ProductionLossError> {
        let mut ids = HashSet::with_capacity(losses.len());
        let mut loss_by_movement: HashMap<StockMovementId, f64> = HashMap::new();

        for loss in &losses {
            if !ids.insert(loss.id.clone()) {
                return Err(ProductionLossError::DuplicateLossId);
            }
            if losses.iter().any(|other| {
                other.movement_id == loss.movement_id
                    && (other.allocation_id != loss.allocation_id
                        || other.operation_id != loss.operation_id)
            }) {
                return Err(ProductionLossError::AllocationOperationMismatch);
            }

            let movement = stock
                .movements()
                .iter()
                .find(|movement| movement.id() == &loss.movement_id)
                .ok_or(ProductionLossError::MovementNotFound)?;
            if movement.kind() != StockMovementKind::Consumed {
                return Err(ProductionLossError::MovementMustBeConsumption);
            }
            if loss.occurred_at < movement.occurred_at() {
                return Err(ProductionLossError::LossBeforeConsumption);
            }

            let first_allocation = allocations
                .events()
                .iter()
                .find(|event| {
                    event.allocation_id() == &loss.allocation_id
                        && event.kind() == crate::StockAllocationEventKind::Allocated
                })
                .ok_or(ProductionLossError::AllocationNotFound)?;
            if first_allocation.operation_id() != &loss.operation_id {
                return Err(ProductionLossError::AllocationOperationMismatch);
            }

            let allocation_at_consumption = allocations.events().iter().rfind(|event| {
                event.allocation_id() == &loss.allocation_id
                    && event.occurred_at() <= movement.occurred_at()
            });
            let Some(allocation_event) = allocation_at_consumption else {
                return Err(ProductionLossError::AllocationNotActiveAtConsumption);
            };
            if allocation_event.kind() != crate::StockAllocationEventKind::Allocated {
                return Err(ProductionLossError::AllocationNotActiveAtConsumption);
            }

            let Some((reserved_lot_id, _)) = reservations
                .active_reservation_at(allocation_event.reservation_id(), movement.occurred_at())
            else {
                return Err(ProductionLossError::ReservationNotActiveAtConsumption);
            };
            if reserved_lot_id != *movement.lot_id() {
                return Err(ProductionLossError::ReservationLotMismatch);
            }

            let mut attributed_to_outputs = 0.0;
            for link in inputs
                .links()
                .iter()
                .filter(|link| link.movement_id() == &loss.movement_id)
            {
                if link.allocation_id() != &loss.allocation_id {
                    return Err(ProductionLossError::AllocationOperationMismatch);
                }
                let output = outputs
                    .outputs()
                    .iter()
                    .find(|output| output.id() == link.output_id())
                    .ok_or(ProductionLossError::InputNotLinkedToOperation)?;
                if output.operation_id() != &loss.operation_id {
                    return Err(ProductionLossError::InputNotLinkedToOperation);
                }
                attributed_to_outputs += link.quantity();
            }

            let total_loss = loss_by_movement
                .entry(loss.movement_id.clone())
                .or_insert(0.0);
            *total_loss += loss.quantity;
            if attributed_to_outputs + *total_loss > -movement.quantity_delta() + f64::EPSILON {
                return Err(ProductionLossError::OutputAndLossExceedConsumption);
            }
        }

        let mut reconciled_movements = HashSet::new();
        for link in inputs.links() {
            reconciled_movements.insert(link.movement_id().clone());
        }
        for loss in &losses {
            reconciled_movements.insert(loss.movement_id.clone());
        }

        let mut consumed_by_allocation: HashMap<
            StockAllocationId,
            (f64, HashSet<StockMovementId>),
        > = HashMap::new();

        for movement_id in reconciled_movements {
            let movement = stock
                .movements()
                .iter()
                .find(|movement| movement.id() == &movement_id)
                .ok_or(ProductionLossError::MovementNotFound)?;
            let output_quantity = inputs.attributed_quantity_for_movement(&movement_id);
            let loss_quantity = loss_by_movement.get(&movement_id).copied().unwrap_or(0.0);
            let accounted_quantity = output_quantity + loss_quantity;
            let consumed_quantity = -movement.quantity_delta();
            let tolerance = 1e-9 * consumed_quantity.abs().max(1.0);

            if accounted_quantity > consumed_quantity + tolerance {
                return Err(ProductionLossError::OutputAndLossExceedConsumption);
            }
            if (accounted_quantity - consumed_quantity).abs() > tolerance {
                return Err(ProductionLossError::UnreconciledConsumption);
            }

            let input_allocation = inputs
                .links()
                .iter()
                .find(|link| link.movement_id() == &movement_id)
                .map(|link| link.allocation_id());
            let loss_allocation = losses
                .iter()
                .find(|loss| loss.movement_id() == &movement_id)
                .map(|loss| &loss.allocation_id);
            let allocation_id = match (input_allocation, loss_allocation) {
                (Some(input_id), Some(loss_id)) if input_id != loss_id => {
                    return Err(ProductionLossError::AllocationOperationMismatch);
                }
                (Some(input_id), _) => input_id,
                (_, Some(loss_id)) => loss_id,
                (None, None) => continue,
            };

            let allocation = allocations
                .events()
                .iter()
                .find(|event| {
                    event.allocation_id() == allocation_id
                        && event.kind() == crate::StockAllocationEventKind::Allocated
                })
                .ok_or(ProductionLossError::AllocationNotFound)?;
            let entry = consumed_by_allocation
                .entry(allocation_id.clone())
                .or_insert_with(|| (0.0, HashSet::new()));
            if entry.1.insert(movement_id) {
                entry.0 += consumed_quantity;
            }
            let allocation_tolerance = 1e-9 * allocation.quantity().abs().max(1.0);
            if entry.0 > allocation.quantity() + allocation_tolerance {
                return Err(ProductionLossError::ConsumptionExceedsAllocation);
            }
        }

        Ok(Self { losses })
    }

    pub fn losses(&self) -> &[ProductionLoss] {
        &self.losses
    }

    pub fn losses_for_operation(
        &self,
        operation_id: &ProductionOperationId,
    ) -> Vec<&ProductionLoss> {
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

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum ProductionYieldError {
    NoInput,
    NoOutput,
    OutputWithoutInputGenealogy,
    IncompatibleUnits,
    LotNotFound,
}

/// Unit-safe production yield. Input quantity is counted once per physical movement.
#[derive(Clone, Debug, PartialEq)]
pub struct ProductionYield {
    operation_id: ProductionOperationId,
    unit_code: String,
    input_quantity: f64,
    output_quantity: f64,
    loss_quantity: f64,
}

impl ProductionYield {
    pub fn calculate(
        operation_id: &ProductionOperationId,
        outputs: &ProductionOutputRegister,
        inputs: &ProductionInputRegister,
        losses: &ProductionLossRegister,
        stock: &StockLedger,
        lots: &MaterialLotRegister,
    ) -> Result<Self, ProductionYieldError> {
        let mut unit_code: Option<String> = None;
        let mut input_quantity = 0.0;
        let mut output_quantity = 0.0;
        let mut seen_movements = HashSet::new();

        for output in outputs
            .outputs()
            .iter()
            .filter(|output| output.operation_id() == operation_id)
        {
            if !inputs
                .links()
                .iter()
                .any(|link| link.output_id() == output.id())
            {
                return Err(ProductionYieldError::OutputWithoutInputGenealogy);
            }
        }

        for link in inputs.links() {
            let Some(output) = outputs
                .outputs()
                .iter()
                .find(|output| output.id() == link.output_id())
            else {
                continue;
            };
            if output.operation_id() != operation_id || !seen_movements.insert(link.movement_id()) {
                continue;
            }
            let movement = stock
                .movements()
                .iter()
                .find(|movement| movement.id() == link.movement_id())
                .ok_or(ProductionYieldError::LotNotFound)?;
            let lot = lots
                .lot(movement.lot_id())
                .map_err(|_| ProductionYieldError::LotNotFound)?;
            Self::add_unit(&mut unit_code, lot.unit_code())?;
            input_quantity += -movement.quantity_delta();
        }
        for loss in losses.losses_for_operation(operation_id) {
            if !seen_movements.insert(loss.movement_id()) {
                continue;
            }
            let movement = stock
                .movements()
                .iter()
                .find(|movement| movement.id() == loss.movement_id())
                .ok_or(ProductionYieldError::LotNotFound)?;
            let lot = lots
                .lot(movement.lot_id())
                .map_err(|_| ProductionYieldError::LotNotFound)?;
            Self::add_unit(&mut unit_code, lot.unit_code())?;
            input_quantity += -movement.quantity_delta();
        }
        if input_quantity <= 0.0 {
            return Err(ProductionYieldError::NoInput);
        }

        for output in outputs
            .outputs()
            .iter()
            .filter(|output| output.operation_id() == operation_id)
        {
            if !inputs
                .links()
                .iter()
                .any(|link| link.output_id() == output.id())
            {
                return Err(ProductionYieldError::OutputWithoutInputGenealogy);
            }
            let lot = lots
                .lot(output.lot_id())
                .map_err(|_| ProductionYieldError::LotNotFound)?;
            Self::add_unit(&mut unit_code, lot.unit_code())?;
            output_quantity += lot.quantity();
        }
        if output_quantity <= 0.0 {
            return Err(ProductionYieldError::NoOutput);
        }

        let mut loss_quantity = 0.0;
        for loss in losses.losses_for_operation(operation_id) {
            let movement = stock
                .movements()
                .iter()
                .find(|movement| movement.id() == loss.movement_id())
                .ok_or(ProductionYieldError::LotNotFound)?;
            let lot = lots
                .lot(movement.lot_id())
                .map_err(|_| ProductionYieldError::LotNotFound)?;
            Self::add_unit(&mut unit_code, lot.unit_code())?;
            loss_quantity += loss.quantity();
        }

        Ok(Self {
            operation_id: operation_id.clone(),
            unit_code: unit_code.ok_or(ProductionYieldError::NoInput)?,
            input_quantity,
            output_quantity,
            loss_quantity,
        })
    }

    fn add_unit(expected: &mut Option<String>, actual: &str) -> Result<(), ProductionYieldError> {
        match expected {
            Some(expected) if expected != actual => Err(ProductionYieldError::IncompatibleUnits),
            Some(_) => Ok(()),
            None => {
                *expected = Some(actual.to_owned());
                Ok(())
            }
        }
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

#[cfg(test)]
mod tests {
    use crate::*;

    struct Fixture {
        inputs: ProductionInputRegister,
        outputs: ProductionOutputRegister,
        stock: StockLedger,
        lots: MaterialLotRegister,
        operation_id: ProductionOperationId,
        movement_id: StockMovementId,
        allocation_id: StockAllocationId,
        allocations: StockAllocationRegister,
        reservations: StockReservationRegister,
    }

    fn fixture(input_unit: &str, output_unit: &str) -> Fixture {
        let operation_id = ProductionOperationId::parse("OP-LOSS").unwrap();
        let operation =
            ProductionOperation::new(operation_id.clone(), "Production batch", 100, None, None)
                .unwrap();
        let operations = ProductionOperationRegister::new(
            vec![operation],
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
        let materials = MaterialRegister::new(vec![
            Material::new("MAT-IN", "Input grain", MaterialCategory::Substrate).unwrap(),
            Material::new("MAT-OUT", "Output spawn", MaterialCategory::Spawn).unwrap(),
        ])
        .unwrap();
        let lots = MaterialLotRegister::new(
            vec![
                MaterialLot::new("LOT-IN", "MAT-IN", "SUP-1", 90, None, 10.0, input_unit).unwrap(),
                MaterialLot::new("LOT-OUT", "MAT-OUT", "PROD-1", 140, None, 2.0, output_unit)
                    .unwrap(),
            ],
            &materials,
        )
        .unwrap();
        let movement_id = StockMovementId::parse("MOVE-IN").unwrap();
        let stock = StockLedger::new(
            vec![StockMovement::new(
                "MOVE-IN",
                "LOT-IN",
                StockMovementKind::Consumed,
                -3.0,
                130,
                None,
            )
            .unwrap()],
            &lots,
        )
        .unwrap();
        let reservation_id = StockReservationId::parse("RES-1").unwrap();
        let reservations = StockReservationRegister::new(
            vec![StockReservationEvent::new(
                StockReservationEventId::parse("RES-EV").unwrap(),
                reservation_id.clone(),
                MaterialLotId::parse("LOT-IN").unwrap(),
                StockReservationEventKind::Reserved,
                5.0,
                115,
            )
            .unwrap()],
            &lots,
            &stock,
        )
        .unwrap();
        let allocation_id = StockAllocationId::parse("ALLOC-1").unwrap();
        let allocations = StockAllocationRegister::new(
            vec![StockAllocationEvent::new(
                StockAllocationEventId::parse("ALLOC-EV").unwrap(),
                allocation_id.clone(),
                reservation_id,
                operation_id.clone(),
                StockAllocationEventKind::Allocated,
                5.0,
                120,
            )
            .unwrap()],
            &reservations,
        )
        .unwrap();
        let output_id = ProductionOutputId::parse("OUT-1").unwrap();
        let outputs = ProductionOutputRegister::new(
            vec![ProductionOutput::new(
                output_id.clone(),
                operation_id.clone(),
                MaterialLotId::parse("LOT-OUT").unwrap(),
                2.0,
                output_unit,
                140,
                None,
            )
            .unwrap()],
            &operations,
            &lots,
        )
        .unwrap();
        let inputs = ProductionInputRegister::new(
            vec![ProductionInputLink::new(
                output_id,
                allocation_id.clone(),
                movement_id.clone(),
                2.0,
            )
            .unwrap()],
            &outputs,
            &allocations,
            &reservations,
            &stock,
            &lots,
        )
        .unwrap();

        Fixture {
            inputs,
            outputs,
            stock,
            lots,
            operation_id,
            movement_id,
            allocation_id,
            allocations,
            reservations,
        }
    }

    #[test]
    fn canonical_consumption_register_rejects_an_allocated_consumption_omitted_from_registry() {
        let f = fixture("kg", "kg");

        assert_eq!(
            ProductionConsumptionRegister::new(
                Vec::new(),
                &f.allocations,
                &f.reservations,
                &f.stock,
            ),
            Err(ProductionConsumptionError::MovementNotRegistered)
        );
    }

    #[test]
    fn production_batch_report_closes_a_completed_operation_with_reconciled_genealogy() {
        let f = fixture("kg", "kg");
        let consumptions = ProductionConsumptionRegister::new(
            vec![ProductionConsumption::new(
                f.operation_id.clone(),
                f.allocation_id.clone(),
                f.movement_id.clone(),
            )],
            &f.allocations,
            &f.reservations,
            &f.stock,
        )
        .unwrap();
        let loss = ProductionLoss::new(
            "LOSS-BATCH",
            f.operation_id.clone(),
            f.allocation_id.clone(),
            f.movement_id.clone(),
            1.0,
            135,
            "Batch loss",
        )
        .unwrap();
        let losses = ProductionLossRegister::new_with_consumptions(
            vec![loss],
            &f.outputs,
            &f.inputs,
            &f.allocations,
            &f.reservations,
            &f.stock,
            &consumptions,
        )
        .unwrap();
        let operations = ProductionOperationRegister::new(
            vec![ProductionOperation::new(
                f.operation_id.clone(),
                "Production batch",
                100,
                None,
                None,
            )
            .unwrap()],
            vec![
                ProductionOperationEvent::new(
                    ProductionOperationEventId::parse("EV-START-BATCH").unwrap(),
                    f.operation_id.clone(),
                    ProductionOperationStatus::Running,
                    110,
                    None,
                    None,
                )
                .unwrap(),
                ProductionOperationEvent::new(
                    ProductionOperationEventId::parse("EV-COMPLETE-BATCH").unwrap(),
                    f.operation_id.clone(),
                    ProductionOperationStatus::Completed,
                    150,
                    None,
                    None,
                )
                .unwrap(),
            ],
        )
        .unwrap();

        let report = ProductionBatchReport::new(ProductionBatchContext {
            operation_id: &f.operation_id,
            operations: &operations,
            consumptions: &consumptions,
            inputs: &f.inputs,
            outputs: &f.outputs,
            losses: &losses,
            stock: &f.stock,
            lots: &f.lots,
        })
        .unwrap();

        assert_eq!(report.operation_id(), &f.operation_id);
        assert_eq!(report.yield_record().input_quantity(), 3.0);
        assert_eq!(report.yield_record().output_quantity(), 2.0);
        assert_eq!(report.yield_record().loss_quantity(), 1.0);
    }

    #[test]
    fn canonical_consumption_register_rejects_unclassified_production_movement() {
        let f = fixture("kg", "kg");
        let inputs = ProductionInputRegister::new(
            Vec::new(),
            &f.outputs,
            &f.allocations,
            &f.reservations,
            &f.stock,
            &f.lots,
        )
        .unwrap();
        let consumptions = ProductionConsumptionRegister::new(
            vec![ProductionConsumption::new(
                f.operation_id.clone(),
                f.allocation_id.clone(),
                f.movement_id.clone(),
            )],
            &f.allocations,
            &f.reservations,
            &f.stock,
        )
        .unwrap();

        assert_eq!(
            ProductionLossRegister::new_with_consumptions(
                Vec::new(),
                &f.outputs,
                &inputs,
                &f.allocations,
                &f.reservations,
                &f.stock,
                &consumptions,
            ),
            Err(ProductionLossError::ConsumptionRegistration(
                ProductionConsumptionError::UnclassifiedConsumption
            ))
        );
    }

    #[test]
    fn production_losses_reconcile_output_and_loss_against_physical_consumption() {
        let f = fixture("kg", "kg");
        let loss = ProductionLoss::new(
            "LOSS-1",
            f.operation_id.clone(),
            f.allocation_id.clone(),
            f.movement_id.clone(),
            1.0,
            135,
            "Substrate discarded during preparation",
        )
        .unwrap();
        let consumptions = ProductionConsumptionRegister::new(
            vec![ProductionConsumption::new(
                f.operation_id.clone(),
                f.allocation_id.clone(),
                f.movement_id.clone(),
            )],
            &f.allocations,
            &f.reservations,
            &f.stock,
        )
        .unwrap();
        let register = ProductionLossRegister::new_with_consumptions(
            vec![loss],
            &f.outputs,
            &f.inputs,
            &f.allocations,
            &f.reservations,
            &f.stock,
            &consumptions,
        )
        .unwrap();
        let yield_record = ProductionYield::calculate(
            &f.operation_id,
            &f.outputs,
            &f.inputs,
            &register,
            &f.stock,
            &f.lots,
        )
        .unwrap();

        assert_eq!(register.losses().len(), 1);
        assert_eq!(yield_record.input_quantity(), 3.0);
        assert_eq!(yield_record.output_quantity(), 2.0);
        assert_eq!(yield_record.loss_quantity(), 1.0);
        assert_eq!(yield_record.unit_code(), "kg");
        assert!((yield_record.percentage() - (2.0 / 3.0 * 100.0)).abs() < 1e-10);
    }

    #[test]
    fn one_physical_movement_cannot_be_assigned_to_multiple_allocations() {
        let f = fixture("kg", "kg");
        let losses = vec![
            ProductionLoss::new(
                "LOSS-1",
                f.operation_id.clone(),
                f.allocation_id.clone(),
                f.movement_id.clone(),
                1.5,
                135,
                "First loss attribution",
            )
            .unwrap(),
            ProductionLoss::new(
                "LOSS-2",
                f.operation_id.clone(),
                StockAllocationId::parse("ALLOC-OTHER").unwrap(),
                f.movement_id.clone(),
                1.5,
                135,
                "Conflicting loss attribution",
            )
            .unwrap(),
        ];

        assert_eq!(
            ProductionLossRegister::new(
                losses,
                &f.outputs,
                &f.inputs,
                &f.allocations,
                &f.reservations,
                &f.stock,
            ),
            Err(ProductionLossError::AllocationOperationMismatch)
        );
    }

    #[test]
    fn production_loss_register_accepts_consumption_fully_lost_without_output_link() {
        let f = fixture("kg", "kg");
        let inputs = ProductionInputRegister::new(
            Vec::new(),
            &f.outputs,
            &f.allocations,
            &f.reservations,
            &f.stock,
            &f.lots,
        )
        .unwrap();
        let loss = ProductionLoss::new(
            "LOSS-ONLY",
            f.operation_id.clone(),
            f.allocation_id.clone(),
            f.movement_id.clone(),
            3.0,
            135,
            "Entire consumed input discarded",
        )
        .unwrap();

        let register = ProductionLossRegister::new(
            vec![loss],
            &f.outputs,
            &inputs,
            &f.allocations,
            &f.reservations,
            &f.stock,
        )
        .unwrap();

        assert_eq!(register.total_loss_for_operation(&f.operation_id), 3.0);
    }

    #[test]
    fn production_loss_register_rejects_unclassified_consumed_quantity() {
        let f = fixture("kg", "kg");
        assert_eq!(
            ProductionLossRegister::new(
                Vec::new(),
                &f.outputs,
                &f.inputs,
                &f.allocations,
                &f.reservations,
                &f.stock,
            ),
            Err(ProductionLossError::UnreconciledConsumption)
        );
    }

    #[test]
    fn production_losses_cannot_make_outputs_and_losses_exceed_consumption() {
        let f = fixture("kg", "kg");
        let loss = ProductionLoss::new(
            "LOSS-1",
            f.operation_id,
            f.allocation_id,
            f.movement_id,
            1.1,
            135,
            "Discarded",
        )
        .unwrap();
        assert_eq!(
            ProductionLossRegister::new(
                vec![loss],
                &f.outputs,
                &f.inputs,
                &f.allocations,
                &f.reservations,
                &f.stock,
            ),
            Err(ProductionLossError::OutputAndLossExceedConsumption)
        );
    }

    #[test]
    fn production_losses_reject_combined_consumption_above_allocation() {
        let f = fixture("kg", "kg");
        let stock = StockLedger::new(
            vec![
                StockMovement::new(
                    "MOVE-IN",
                    "LOT-IN",
                    StockMovementKind::Consumed,
                    -2.5,
                    130,
                    None,
                )
                .unwrap(),
                StockMovement::new(
                    "MOVE-IN-2",
                    "LOT-IN",
                    StockMovementKind::Consumed,
                    -2.5,
                    131,
                    None,
                )
                .unwrap(),
            ],
            &f.lots,
        )
        .unwrap();
        let reservation_id = StockReservationId::parse("RES-1").unwrap();
        let reservations = StockReservationRegister::new(
            vec![StockReservationEvent::new(
                StockReservationEventId::parse("RES-EV").unwrap(),
                reservation_id.clone(),
                MaterialLotId::parse("LOT-IN").unwrap(),
                StockReservationEventKind::Reserved,
                5.0,
                115,
            )
            .unwrap()],
            &f.lots,
            &stock,
        )
        .unwrap();
        let allocations = StockAllocationRegister::new(
            vec![StockAllocationEvent::new(
                StockAllocationEventId::parse("ALLOC-EV").unwrap(),
                f.allocation_id.clone(),
                reservation_id,
                f.operation_id.clone(),
                StockAllocationEventKind::Allocated,
                4.0,
                120,
            )
            .unwrap()],
            &reservations,
        )
        .unwrap();
        let inputs = ProductionInputRegister::new(
            vec![ProductionInputLink::new(
                ProductionOutputId::parse("OUT-1").unwrap(),
                f.allocation_id.clone(),
                StockMovementId::parse("MOVE-IN").unwrap(),
                1.5,
            )
            .unwrap()],
            &f.outputs,
            &allocations,
            &reservations,
            &stock,
            &f.lots,
        )
        .unwrap();
        let losses = vec![
            ProductionLoss::new(
                "LOSS-1",
                f.operation_id.clone(),
                f.allocation_id.clone(),
                StockMovementId::parse("MOVE-IN").unwrap(),
                1.0,
                135,
                "Preparation loss",
            )
            .unwrap(),
            ProductionLoss::new(
                "LOSS-2",
                f.operation_id.clone(),
                f.allocation_id.clone(),
                StockMovementId::parse("MOVE-IN-2").unwrap(),
                2.5,
                136,
                "Entire second consumption discarded",
            )
            .unwrap(),
        ];

        assert_eq!(
            ProductionLossRegister::new(
                losses,
                &f.outputs,
                &inputs,
                &allocations,
                &reservations,
                &stock,
            ),
            Err(ProductionLossError::ConsumptionExceedsAllocation)
        );
    }

    #[test]
    fn production_yield_rejects_output_without_input_genealogy() {
        let f = fixture("kg", "kg");
        let inputs = ProductionInputRegister::new(
            Vec::new(),
            &f.outputs,
            &f.allocations,
            &f.reservations,
            &f.stock,
            &f.lots,
        )
        .unwrap();
        let losses = ProductionLossRegister::new(
            Vec::new(),
            &f.outputs,
            &inputs,
            &f.allocations,
            &f.reservations,
            &f.stock,
        )
        .unwrap();

        assert_eq!(
            ProductionYield::calculate(
                &f.operation_id,
                &f.outputs,
                &inputs,
                &losses,
                &f.stock,
                &f.lots,
            ),
            Err(ProductionYieldError::OutputWithoutInputGenealogy)
        );
    }

    #[test]
    fn production_yield_rejects_incompatible_input_and_output_units() {
        let f = fixture("kg", "L");
        let losses = ProductionLossRegister::new(
            vec![ProductionLoss::new(
                "LOSS-1",
                f.operation_id.clone(),
                f.allocation_id,
                f.movement_id,
                1.0,
                135,
                "Discarded",
            )
            .unwrap()],
            &f.outputs,
            &f.inputs,
            &f.allocations,
            &f.reservations,
            &f.stock,
        )
        .unwrap();
        assert_eq!(
            ProductionYield::calculate(
                &f.operation_id,
                &f.outputs,
                &f.inputs,
                &losses,
                &f.stock,
                &f.lots,
            ),
            Err(ProductionYieldError::IncompatibleUnits)
        );
    }
}
