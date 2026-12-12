use std::collections::{HashMap, HashSet};

use crate::{
    ProductionOperationId, StockAllocationEventKind, StockAllocationId, StockAllocationRegister,
    StockLedger, StockMovementId, StockMovementKind, StockReservationRegister,
};

/// Assigns one physical stock consumption to exactly one production operation
/// and allocation, independently of its later output or loss attribution.
#[derive(Clone, Debug, PartialEq)]
pub struct ProductionConsumption {
    operation_id: ProductionOperationId,
    allocation_id: StockAllocationId,
    movement_id: StockMovementId,
}

impl ProductionConsumption {
    pub fn new(
        operation_id: ProductionOperationId,
        allocation_id: StockAllocationId,
        movement_id: StockMovementId,
    ) -> Self {
        Self {
            operation_id,
            allocation_id,
            movement_id,
        }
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
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum ProductionConsumptionError {
    DuplicateMovement,
    MovementNotFound,
    MovementMustBeConsumption,
    AllocationNotFound,
    AllocationOperationMismatch,
    AllocationNotActiveAtConsumption,
    ReservationNotActiveAtConsumption,
    ReservationLotMismatch,
    ConsumptionExceedsAllocation,
    MovementNotRegistered,
    AttributionMismatch,
    UnclassifiedConsumption,
}

/// Canonical production ownership of physical stock-consumption movements.
#[derive(Clone, Debug, PartialEq)]
pub struct ProductionConsumptionRegister {
    consumptions: Vec<ProductionConsumption>,
}

impl ProductionConsumptionRegister {
    pub fn new(
        consumptions: Vec<ProductionConsumption>,
        allocations: &StockAllocationRegister,
        reservations: &StockReservationRegister,
        stock: &StockLedger,
    ) -> Result<Self, ProductionConsumptionError> {
        let mut seen_movements = HashSet::with_capacity(consumptions.len());
        let mut consumed_by_allocation: HashMap<
            StockAllocationId,
            (f64, HashSet<StockMovementId>),
        > = HashMap::new();

        for consumption in &consumptions {
            if !seen_movements.insert(consumption.movement_id.clone()) {
                return Err(ProductionConsumptionError::DuplicateMovement);
            }

            let movement = stock
                .movements()
                .iter()
                .find(|movement| movement.id() == &consumption.movement_id)
                .ok_or(ProductionConsumptionError::MovementNotFound)?;
            if movement.kind() != StockMovementKind::Consumed {
                return Err(ProductionConsumptionError::MovementMustBeConsumption);
            }

            let first_allocation = allocations
                .events()
                .iter()
                .find(|event| {
                    event.allocation_id() == &consumption.allocation_id
                        && event.kind() == StockAllocationEventKind::Allocated
                })
                .ok_or(ProductionConsumptionError::AllocationNotFound)?;
            if first_allocation.operation_id() != &consumption.operation_id {
                return Err(ProductionConsumptionError::AllocationOperationMismatch);
            }

            let active_allocation = allocations.events().iter().rfind(|event| {
                event.allocation_id() == &consumption.allocation_id
                    && event.occurred_at() <= movement.occurred_at()
            });
            let Some(active_allocation) = active_allocation else {
                return Err(ProductionConsumptionError::AllocationNotActiveAtConsumption);
            };
            if active_allocation.kind() != StockAllocationEventKind::Allocated {
                return Err(ProductionConsumptionError::AllocationNotActiveAtConsumption);
            }

            let Some((reserved_lot_id, _)) = reservations
                .active_reservation_at(active_allocation.reservation_id(), movement.occurred_at())
            else {
                return Err(ProductionConsumptionError::ReservationNotActiveAtConsumption);
            };
            if reserved_lot_id != *movement.lot_id() {
                return Err(ProductionConsumptionError::ReservationLotMismatch);
            }

            let entry = consumed_by_allocation
                .entry(consumption.allocation_id.clone())
                .or_insert_with(|| (0.0, HashSet::new()));
            if entry.1.insert(consumption.movement_id.clone()) {
                entry.0 += -movement.quantity_delta();
            }
            let tolerance = 1e-9 * first_allocation.quantity().abs().max(1.0);
            if entry.0 > first_allocation.quantity() + tolerance {
                return Err(ProductionConsumptionError::ConsumptionExceedsAllocation);
            }
        }

        // A consumed movement occurring against an active production allocation
        // must be explicitly assigned to that allocation. Otherwise the canonical
        // register could silently omit physical input from production genealogy.
        for movement in stock
            .movements()
            .iter()
            .filter(|movement| movement.kind() == StockMovementKind::Consumed)
        {
            let has_active_production_allocation = allocations.events().iter().any(|event| {
                if event.kind() != StockAllocationEventKind::Allocated
                    || event.occurred_at() > movement.occurred_at()
                {
                    return false;
                }

                let latest_allocation_event = allocations.events().iter().rfind(|candidate| {
                    candidate.allocation_id() == event.allocation_id()
                        && candidate.occurred_at() <= movement.occurred_at()
                });
                if !latest_allocation_event.is_some_and(|latest| {
                    latest.kind() == StockAllocationEventKind::Allocated
                }) {
                    return false;
                }

                reservations
                    .active_reservation_at(event.reservation_id(), movement.occurred_at())
                    .is_some_and(|(lot_id, _)| lot_id == *movement.lot_id())
            });

            if has_active_production_allocation && !seen_movements.contains(movement.id()) {
                return Err(ProductionConsumptionError::MovementNotRegistered);
            }
        }

        Ok(Self { consumptions })
    }

    pub fn consumptions(&self) -> &[ProductionConsumption] {
        &self.consumptions
    }

    pub fn for_movement(&self, movement_id: &StockMovementId) -> Option<&ProductionConsumption> {
        self.consumptions
            .iter()
            .find(|consumption| &consumption.movement_id == movement_id)
    }

    pub fn for_operation(
        &self,
        operation_id: &ProductionOperationId,
    ) -> Vec<&ProductionConsumption> {
        self.consumptions
            .iter()
            .filter(|consumption| &consumption.operation_id == operation_id)
            .collect()
    }

    /// Verifies that a downstream genealogy record uses the canonical owner
    /// of its physical movement.
    pub fn validate_attribution(
        &self,
        movement_id: &StockMovementId,
        operation_id: &ProductionOperationId,
        allocation_id: &StockAllocationId,
    ) -> Result<(), ProductionConsumptionError> {
        let consumption = self
            .for_movement(movement_id)
            .ok_or(ProductionConsumptionError::MovementNotRegistered)?;
        if consumption.operation_id != *operation_id || consumption.allocation_id != *allocation_id
        {
            return Err(ProductionConsumptionError::AttributionMismatch);
        }
        Ok(())
    }

    /// Checks that every output/loss attribution points back to this register
    /// and that no registered production consumption remains unclassified.
    pub fn validate_genealogy(
        &self,
        inputs: &crate::ProductionInputRegister,
        outputs: &crate::ProductionOutputRegister,
        losses: &crate::ProductionLossRegister,
    ) -> Result<(), ProductionConsumptionError> {
        for link in inputs.links() {
            let output = outputs
                .outputs()
                .iter()
                .find(|output| output.id() == link.output_id())
                .ok_or(ProductionConsumptionError::AttributionMismatch)?;
            self.validate_attribution(
                link.movement_id(),
                output.operation_id(),
                link.allocation_id(),
            )?;
        }

        for loss in losses.losses() {
            self.validate_attribution(
                loss.movement_id(),
                loss.operation_id(),
                loss.allocation_id(),
            )?;
        }

        for consumption in &self.consumptions {
            let has_input = inputs
                .links()
                .iter()
                .any(|link| link.movement_id() == &consumption.movement_id);
            let has_loss = losses
                .losses()
                .iter()
                .any(|loss| loss.movement_id() == &consumption.movement_id);
            if !has_input && !has_loss {
                return Err(ProductionConsumptionError::UnclassifiedConsumption);
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use crate::*;

    fn fixture(
        allocation_quantity: f64,
        movement_quantities: &[f64],
    ) -> (
        ProductionOperationId,
        StockAllocationId,
        StockLedger,
        StockAllocationRegister,
        StockReservationRegister,
    ) {
        let operation_id = ProductionOperationId::parse("OP-CONSUMPTION").unwrap();
        let materials = MaterialRegister::new(vec![Material::new(
            "MAT-IN",
            "Input grain",
            MaterialCategory::Substrate,
        )
        .unwrap()])
        .unwrap();
        let lots = MaterialLotRegister::new(
            vec![MaterialLot::new("LOT-IN", "MAT-IN", "SUP-1", 90, None, 20.0, "kg").unwrap()],
            &materials,
        )
        .unwrap();
        let stock = StockLedger::new(
            movement_quantities
                .iter()
                .enumerate()
                .map(|(index, quantity)| {
                    StockMovement::new(
                        format!("MOVE-{index}"),
                        "LOT-IN",
                        StockMovementKind::Consumed,
                        -*quantity,
                        130 + index as i64,
                        None,
                    )
                    .unwrap()
                })
                .collect(),
            &lots,
        )
        .unwrap();
        let reservation_id = StockReservationId::parse("RES-CONSUMPTION").unwrap();
        let reservations = StockReservationRegister::new(
            vec![StockReservationEvent::new(
                StockReservationEventId::parse("RES-EVENT").unwrap(),
                reservation_id.clone(),
                MaterialLotId::parse("LOT-IN").unwrap(),
                StockReservationEventKind::Reserved,
                10.0,
                115,
            )
            .unwrap()],
            &lots,
            &stock,
        )
        .unwrap();
        let allocation_id = StockAllocationId::parse("ALLOC-CONSUMPTION").unwrap();
        let allocations = StockAllocationRegister::new(
            vec![StockAllocationEvent::new(
                StockAllocationEventId::parse("ALLOC-EVENT").unwrap(),
                allocation_id.clone(),
                reservation_id,
                operation_id.clone(),
                StockAllocationEventKind::Allocated,
                allocation_quantity,
                120,
            )
            .unwrap()],
            &reservations,
        )
        .unwrap();
        (
            operation_id,
            allocation_id,
            stock,
            allocations,
            reservations,
        )
    }

    #[test]
    fn register_assigns_physical_consumption_before_output_or_loss_classification() {
        let (operation, allocation, stock, allocations, reservations) = fixture(5.0, &[2.0, 1.0]);
        let records = vec![
            ProductionConsumption::new(
                operation.clone(),
                allocation.clone(),
                StockMovementId::parse("MOVE-0").unwrap(),
            ),
            ProductionConsumption::new(
                operation.clone(),
                allocation,
                StockMovementId::parse("MOVE-1").unwrap(),
            ),
        ];

        let register =
            ProductionConsumptionRegister::new(records, &allocations, &reservations, &stock)
                .unwrap();

        assert_eq!(register.for_operation(&operation).len(), 2);
        assert!(register
            .for_movement(&StockMovementId::parse("MOVE-1").unwrap())
            .is_some());
    }

    #[test]
    fn register_rejects_one_movement_assigned_more_than_once() {
        let (operation, allocation, stock, allocations, reservations) = fixture(5.0, &[2.0]);
        let movement = StockMovementId::parse("MOVE-0").unwrap();
        let records = vec![
            ProductionConsumption::new(operation.clone(), allocation.clone(), movement.clone()),
            ProductionConsumption::new(operation, allocation, movement),
        ];

        assert_eq!(
            ProductionConsumptionRegister::new(records, &allocations, &reservations, &stock),
            Err(ProductionConsumptionError::DuplicateMovement)
        );
    }

    #[test]
    fn register_rejects_physical_consumption_above_allocation() {
        let (operation, allocation, stock, allocations, reservations) = fixture(4.0, &[2.5, 2.5]);
        let records = (0..2)
            .map(|index| {
                ProductionConsumption::new(
                    operation.clone(),
                    allocation.clone(),
                    StockMovementId::parse(format!("MOVE-{index}")).unwrap(),
                )
            })
            .collect();

        assert_eq!(
            ProductionConsumptionRegister::new(records, &allocations, &reservations, &stock),
            Err(ProductionConsumptionError::ConsumptionExceedsAllocation)
        );
    }
}
