use std::collections::{HashMap, HashSet};

use crate::{
    MaterialLotRegister, ProductionOperationId, ProductionOutputId, ProductionOutputRegister,
    StockAllocationEventKind, StockAllocationId, StockAllocationRegister, StockLedger,
    StockMovementKind, StockReservationRegister,
};

/// Attributes a consumed stock movement to one produced output.
#[derive(Clone, Debug, PartialEq)]
pub struct ProductionInputLink {
    output_id: ProductionOutputId,
    allocation_id: StockAllocationId,
    movement_id: crate::StockMovementId,
    quantity: f64,
}

impl ProductionInputLink {
    pub fn new(
        output_id: ProductionOutputId,
        allocation_id: StockAllocationId,
        movement_id: crate::StockMovementId,
        quantity: f64,
    ) -> Result<Self, ProductionInputError> {
        if !quantity.is_finite() || quantity <= 0.0 {
            return Err(ProductionInputError::InvalidQuantity);
        }
        Ok(Self {
            output_id,
            allocation_id,
            movement_id,
            quantity,
        })
    }

    pub fn output_id(&self) -> &ProductionOutputId {
        &self.output_id
    }

    pub fn allocation_id(&self) -> &StockAllocationId {
        &self.allocation_id
    }

    pub fn movement_id(&self) -> &crate::StockMovementId {
        &self.movement_id
    }

    pub fn quantity(&self) -> f64 {
        self.quantity
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum ProductionInputError {
    InvalidQuantity,
    DuplicateLink,
    OutputNotFound,
    AllocationNotFound,
    AllocationNotActiveAtConsumption,
    AllocationOperationMismatch,
    MovementNotFound,
    MovementMustBeConsumption,
    ReservationNotActiveAtConsumption,
    ReservationLotMismatch,
    InputConsumedAfterOutput,
    AttributionExceedsConsumption,
    ConsumptionExceedsAllocation,
    MovementLinkedToMultipleAllocations,
}

/// Validated genealogy from physical source-lot consumption to produced lots.
/// The source movement remains the authority for total consumed quantity.
#[derive(Clone, Debug, PartialEq)]
pub struct ProductionInputRegister {
    links: Vec<ProductionInputLink>,
    attributed_by_movement: HashMap<crate::StockMovementId, f64>,
}

impl ProductionInputRegister {
    pub fn new(
        links: Vec<ProductionInputLink>,
        outputs: &ProductionOutputRegister,
        allocations: &StockAllocationRegister,
        reservations: &StockReservationRegister,
        stock: &StockLedger,
        lots: &MaterialLotRegister,
    ) -> Result<Self, ProductionInputError> {
        let mut unique = HashSet::with_capacity(links.len());
        let mut attributed_by_movement: HashMap<crate::StockMovementId, f64> = HashMap::new();
        let mut consumed_by_allocation: HashMap<
            StockAllocationId,
            (f64, HashSet<crate::StockMovementId>),
        > = HashMap::new();
        let mut allocation_by_movement: HashMap<crate::StockMovementId, StockAllocationId> =
            HashMap::new();

        for link in &links {
            if !unique.insert((
                link.output_id.clone(),
                link.allocation_id.clone(),
                link.movement_id.clone(),
            )) {
                return Err(ProductionInputError::DuplicateLink);
            }

            let output = outputs
                .outputs()
                .iter()
                .find(|output| output.id() == &link.output_id)
                .ok_or(ProductionInputError::OutputNotFound)?;

            let movement = stock
                .movements()
                .iter()
                .find(|movement| movement.id() == &link.movement_id)
                .ok_or(ProductionInputError::MovementNotFound)?;
            if movement.kind() != StockMovementKind::Consumed {
                return Err(ProductionInputError::MovementMustBeConsumption);
            }
            if movement.occurred_at() > output.produced_at() {
                return Err(ProductionInputError::InputConsumedAfterOutput);
            }
            lots.lot(movement.lot_id())
                .map_err(|_| ProductionInputError::MovementNotFound)?;

            let first_allocation = allocations
                .events()
                .iter()
                .find(|event| {
                    event.allocation_id() == &link.allocation_id
                        && event.kind() == StockAllocationEventKind::Allocated
                })
                .ok_or(ProductionInputError::AllocationNotFound)?;
            if allocation_by_movement
                .insert(link.movement_id.clone(), link.allocation_id.clone())
                .is_some_and(|allocation_id| allocation_id != link.allocation_id)
            {
                return Err(ProductionInputError::MovementLinkedToMultipleAllocations);
            }
            let allocation_consumption = consumed_by_allocation
                .entry(link.allocation_id.clone())
                .or_insert_with(|| (0.0, HashSet::new()));
            if allocation_consumption.1.insert(link.movement_id.clone()) {
                allocation_consumption.0 += -movement.quantity_delta();
            }
            if allocation_consumption.0 > first_allocation.quantity() + f64::EPSILON {
                return Err(ProductionInputError::ConsumptionExceedsAllocation);
            }
            if first_allocation.operation_id() != output.operation_id() {
                return Err(ProductionInputError::AllocationOperationMismatch);
            }

            let allocation_at_consumption = allocations.events().iter().rfind(|event| {
                event.allocation_id() == &link.allocation_id
                    && event.occurred_at() <= movement.occurred_at()
            });
            let Some(allocation_event) = allocation_at_consumption else {
                return Err(ProductionInputError::AllocationNotActiveAtConsumption);
            };
            if allocation_event.kind() != StockAllocationEventKind::Allocated {
                return Err(ProductionInputError::AllocationNotActiveAtConsumption);
            }

            let Some((reserved_lot_id, _)) = reservations
                .active_reservation_at(allocation_event.reservation_id(), movement.occurred_at())
            else {
                return Err(ProductionInputError::ReservationNotActiveAtConsumption);
            };
            if reserved_lot_id != *movement.lot_id() {
                return Err(ProductionInputError::ReservationLotMismatch);
            }

            let attributed = attributed_by_movement
                .entry(link.movement_id.clone())
                .or_insert(0.0);
            *attributed += link.quantity;
            if *attributed > -movement.quantity_delta() + f64::EPSILON {
                return Err(ProductionInputError::AttributionExceedsConsumption);
            }
        }

        Ok(Self {
            links,
            attributed_by_movement,
        })
    }

    pub fn links(&self) -> &[ProductionInputLink] {
        &self.links
    }

    pub fn attributed_quantity_for_movement(&self, movement_id: &crate::StockMovementId) -> f64 {
        self.attributed_by_movement
            .get(movement_id)
            .copied()
            .unwrap_or(0.0)
    }

    pub fn source_lots_for_output(
        &self,
        output_id: &ProductionOutputId,
        stock: &StockLedger,
    ) -> Vec<crate::MaterialLotId> {
        let mut lot_ids = Vec::new();
        for link in self
            .links
            .iter()
            .filter(|link| &link.output_id == output_id)
        {
            if let Some(movement) = stock
                .movements()
                .iter()
                .find(|movement| movement.id() == &link.movement_id)
            {
                if !lot_ids.contains(movement.lot_id()) {
                    lot_ids.push(movement.lot_id().clone());
                }
            }
        }
        lot_ids
    }

    pub fn inputs_for_operation(
        &self,
        operation_id: &ProductionOperationId,
        outputs: &ProductionOutputRegister,
    ) -> Vec<&ProductionInputLink> {
        self.links
            .iter()
            .filter(|link| {
                outputs.outputs().iter().any(|output| {
                    output.id() == &link.output_id && output.operation_id() == operation_id
                })
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        Material, MaterialCategory, MaterialLot, MaterialLotId, MaterialRegister,
        ProductionOperation, ProductionOperationEvent, ProductionOperationEventId,
        ProductionOperationRegister, ProductionOperationStatus, ProductionOutput,
        ProductionOutputId, StockAllocationEvent, StockAllocationEventId, StockAllocationEventKind,
        StockAllocationId, StockAllocationRegister, StockLedger, StockMovement, StockMovementId,
        StockMovementKind, StockReservationEvent, StockReservationEventId,
        StockReservationEventKind, StockReservationId, StockReservationRegister,
    };

    struct Fixture {
        outputs: ProductionOutputRegister,
        allocations: StockAllocationRegister,
        reservations: StockReservationRegister,
        stock: StockLedger,
        lots: MaterialLotRegister,
        output_id: ProductionOutputId,
        allocation_id: StockAllocationId,
        movement_id: StockMovementId,
    }

    fn fixture() -> Fixture {
        fixture_with_allocation(5.0)
    }

    fn fixture_with_allocation(allocation_quantity: f64) -> Fixture {
        let operation_id = ProductionOperationId::parse("OP-INPUT").unwrap();
        let operation =
            ProductionOperation::new(operation_id.clone(), "Spawn production", 100, None, None)
                .unwrap();
        let lifecycle = vec![ProductionOperationEvent::new(
            ProductionOperationEventId::parse("EV-START").unwrap(),
            operation_id.clone(),
            ProductionOperationStatus::Running,
            110,
            None,
            None,
        )
        .unwrap()];
        let operations = ProductionOperationRegister::new(vec![operation], lifecycle).unwrap();
        let materials = MaterialRegister::new(vec![
            Material::new("MAT-IN", "Grain", MaterialCategory::Substrate).unwrap(),
            Material::new("MAT-OUT", "Spawn", MaterialCategory::Spawn).unwrap(),
        ])
        .unwrap();
        let lots = MaterialLotRegister::new(
            vec![
                MaterialLot::new("LOT-IN", "MAT-IN", "SUP-1", 90, None, 10.0, "kg").unwrap(),
                MaterialLot::new("LOT-OUT", "MAT-OUT", "PROD-1", 140, None, 2.0, "kg").unwrap(),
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
                allocation_quantity,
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
                operation_id,
                MaterialLotId::parse("LOT-OUT").unwrap(),
                2.0,
                "kg",
                140,
                None,
            )
            .unwrap()],
            &operations,
            &lots,
        )
        .unwrap();

        Fixture {
            outputs,
            allocations,
            reservations,
            stock,
            lots,
            output_id,
            allocation_id,
            movement_id,
        }
    }

    fn link(f: &Fixture, quantity: f64) -> ProductionInputLink {
        ProductionInputLink::new(
            f.output_id.clone(),
            f.allocation_id.clone(),
            f.movement_id.clone(),
            quantity,
        )
        .unwrap()
    }

    #[test]
    fn production_input_register_traces_output_to_consumed_source_lot() {
        let f = fixture();
        let register = ProductionInputRegister::new(
            vec![link(&f, 2.5)],
            &f.outputs,
            &f.allocations,
            &f.reservations,
            &f.stock,
            &f.lots,
        )
        .unwrap();

        assert_eq!(register.links().len(), 1);
        assert_eq!(
            register.attributed_quantity_for_movement(&f.movement_id),
            2.5
        );
        assert_eq!(
            register.source_lots_for_output(&f.output_id, &f.stock)[0].as_str(),
            "LOT-IN"
        );
    }

    #[test]
    fn production_input_register_rejects_duplicate_links() {
        let f = fixture();
        assert_eq!(
            ProductionInputRegister::new(
                vec![link(&f, 1.0), link(&f, 1.0)],
                &f.outputs,
                &f.allocations,
                &f.reservations,
                &f.stock,
                &f.lots,
            ),
            Err(ProductionInputError::DuplicateLink)
        );
    }

    #[test]
    fn production_input_register_rejects_physical_consumption_above_allocation() {
        let f = fixture_with_allocation(2.0);
        let result = ProductionInputRegister::new(
            vec![link(&f, 1.0)],
            &f.outputs,
            &f.allocations,
            &f.reservations,
            &f.stock,
            &f.lots,
        );
        assert_eq!(
            result,
            Err(ProductionInputError::ConsumptionExceedsAllocation)
        );
    }

    #[test]
    fn production_input_register_rejects_quantity_exceeding_consumption() {
        let f = fixture();
        let result = ProductionInputRegister::new(
            vec![link(&f, 3.5)],
            &f.outputs,
            &f.allocations,
            &f.reservations,
            &f.stock,
            &f.lots,
        );
        assert_eq!(
            result,
            Err(ProductionInputError::AttributionExceedsConsumption)
        );
    }
}
