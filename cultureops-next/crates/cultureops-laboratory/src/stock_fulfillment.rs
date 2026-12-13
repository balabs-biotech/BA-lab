use std::collections::{HashMap, HashSet};

use crate::{
    MaterialLotId, MaterialLotRegister, StockAllocationEventKind, StockAllocationId,
    StockAllocationError, StockAllocationEvent, StockAllocationRegister, StockLedger,
    StockMovement, StockMovementError, StockMovementId, StockMovementKind, StockReservationError,
    StockReservationEvent, StockReservationId, StockReservationRegister,
};

/// Links one production allocation to the physical movement that fulfilled it.
#[derive(Clone, Debug, Eq, Hash, PartialEq)]
pub struct StockConsumptionLink {
    allocation_id: StockAllocationId,
    movement_id: StockMovementId,
}

impl StockConsumptionLink {
    pub fn new(allocation_id: StockAllocationId, movement_id: StockMovementId) -> Self {
        Self {
            allocation_id,
            movement_id,
        }
    }

    pub fn allocation_id(&self) -> &StockAllocationId {
        &self.allocation_id
    }
    pub fn movement_id(&self) -> &StockMovementId {
        &self.movement_id
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum StockFulfillmentError {
    DuplicateMovementLink,
    MovementNotFound(StockMovementId),
    MovementMustBeConsumption,
    AllocationNotFound(StockAllocationId),
    MovementBeforeAllocation,
    AllocationNotActiveAtMovement,
    ReservationNotActiveAtMovement,
    AllocationLotMismatch,
    ConsumptionExceedsAllocation,
    StockCoverageExceeded,
    Stock(StockMovementError),
    Reservation(StockReservationError),
    Allocation(StockAllocationError),
}

/// Validated reconciliation of physical consumption with allocations and reservations.
#[derive(Clone, Debug, PartialEq)]
pub struct StockFulfillmentRegister {
    links: Vec<StockConsumptionLink>,
    consumed_by_allocation: HashMap<StockAllocationId, f64>,
    consumed_by_reservation: HashMap<StockReservationId, f64>,
    consumption_timestamps_by_reservation: HashMap<StockReservationId, Vec<(i64, f64)>>,
}

impl StockFulfillmentRegister {
    pub fn new(
        links: Vec<StockConsumptionLink>,
        lots: &MaterialLotRegister,
        stock: &StockLedger,
        reservations: &StockReservationRegister,
        allocations: &StockAllocationRegister,
    ) -> Result<Self, StockFulfillmentError> {
        let mut linked_movements = HashSet::with_capacity(links.len());
        let mut consumed_by_allocation: HashMap<StockAllocationId, f64> = HashMap::new();
        let mut consumed_by_reservation: HashMap<StockReservationId, f64> = HashMap::new();
        let mut consumption_timestamps_by_reservation: HashMap<
            StockReservationId,
            Vec<(i64, f64)>,
        > = HashMap::new();

        for link in &links {
            if !linked_movements.insert(link.movement_id.clone()) {
                return Err(StockFulfillmentError::DuplicateMovementLink);
            }
            let movement = stock
                .movements()
                .iter()
                .find(|movement| movement.id() == &link.movement_id)
                .ok_or_else(|| StockFulfillmentError::MovementNotFound(link.movement_id.clone()))?;
            if movement.kind() != StockMovementKind::Consumed {
                return Err(StockFulfillmentError::MovementMustBeConsumption);
            }
            let first_allocation = allocations
                .events()
                .iter()
                .find(|event| {
                    event.allocation_id() == &link.allocation_id
                        && event.kind() == StockAllocationEventKind::Allocated
                })
                .ok_or_else(|| {
                    StockFulfillmentError::AllocationNotFound(link.allocation_id.clone())
                })?;
            if movement.occurred_at() < first_allocation.occurred_at() {
                return Err(StockFulfillmentError::MovementBeforeAllocation);
            }
            let state_at_movement = allocations.events().iter().rfind(|event| {
                event.allocation_id() == &link.allocation_id
                    && event.occurred_at() <= movement.occurred_at()
            });
            let Some(allocation_event) = state_at_movement else {
                return Err(StockFulfillmentError::AllocationNotActiveAtMovement);
            };
            if allocation_event.kind() != StockAllocationEventKind::Allocated {
                return Err(StockFulfillmentError::AllocationNotActiveAtMovement);
            }
            let reservation_id = allocation_event.reservation_id();
            let Some((reserved_lot_id, _)) =
                reservations.active_reservation_at(reservation_id, movement.occurred_at())
            else {
                return Err(StockFulfillmentError::ReservationNotActiveAtMovement);
            };
            if reserved_lot_id != *movement.lot_id() || lots.lot(&reserved_lot_id).is_err() {
                return Err(StockFulfillmentError::AllocationLotMismatch);
            }

            let consumed = -movement.quantity_delta();
            let allocation_total = consumed_by_allocation
                .entry(link.allocation_id.clone())
                .or_insert(0.0);
            *allocation_total += consumed;
            if *allocation_total > first_allocation.quantity() + f64::EPSILON {
                return Err(StockFulfillmentError::ConsumptionExceedsAllocation);
            }
            *consumed_by_reservation
                .entry(reservation_id.clone())
                .or_insert(0.0) += consumed;
            consumption_timestamps_by_reservation
                .entry(reservation_id.clone())
                .or_default()
                .push((movement.occurred_at(), consumed));
        }

        Ok(Self {
            links,
            consumed_by_allocation,
            consumed_by_reservation,
            consumption_timestamps_by_reservation,
        })
    }

    pub fn links(&self) -> &[StockConsumptionLink] {
        &self.links
    }

    pub fn consumed_quantity_for_allocation(&self, id: &StockAllocationId) -> f64 {
        self.consumed_by_allocation.get(id).copied().unwrap_or(0.0)
    }

    pub fn remaining_allocated_quantity(
        &self,
        id: &StockAllocationId,
        allocations: &StockAllocationRegister,
    ) -> f64 {
        let Some(event) = allocations
            .events()
            .iter()
            .rfind(|event| event.allocation_id() == id)
        else {
            return 0.0;
        };
        if event.kind() != StockAllocationEventKind::Allocated {
            return 0.0;
        }
        (event.quantity() - self.consumed_quantity_for_allocation(id)).max(0.0)
    }

    pub fn remaining_reserved_quantity(
        &self,
        id: &StockReservationId,
        reservations: &StockReservationRegister,
    ) -> f64 {
        self.remaining_reserved_quantity_at(id, reservations, i64::MAX)
    }

    /// Returns the unfulfilled reservation quantity at a historical checkpoint.
    /// Future consumption movements do not reduce an earlier reservation balance.
    pub fn remaining_reserved_quantity_at(
        &self,
        id: &StockReservationId,
        reservations: &StockReservationRegister,
        as_of: i64,
    ) -> f64 {
        let Some((_, quantity)) = reservations.active_reservation_at(id, as_of) else {
            return 0.0;
        };
        let consumed_by_checkpoint: f64 = self
            .consumption_timestamps_by_reservation
            .get(id)
            .into_iter()
            .flatten()
            .filter(|(occurred_at, _)| *occurred_at <= as_of)
            .map(|(_, quantity)| quantity)
            .sum();
        (quantity - consumed_by_checkpoint).max(0.0)
    }

    pub fn reserved_quantity_for_lot(
        &self,
        lot_id: &MaterialLotId,
        reservations: &StockReservationRegister,
    ) -> f64 {
        let mut ids = HashSet::new();
        reservations
            .events()
            .iter()
            .filter(|event| ids.insert(event.reservation_id().clone()))
            .filter_map(|event| {
                reservations
                    .active_reservation_at(event.reservation_id(), i64::MAX)
                    .filter(|(active_lot, _)| active_lot == lot_id)
                    .map(|_| event.reservation_id().clone())
            })
            .map(|id| self.remaining_reserved_quantity(&id, reservations))
            .sum()
    }

    pub fn available_quantity(
        &self,
        lot_id: &MaterialLotId,
        lots: &MaterialLotRegister,
        stock: &StockLedger,
        reservations: &StockReservationRegister,
    ) -> Result<f64, StockFulfillmentError> {
        Ok(stock
            .balance(lot_id, lots)
            .map_err(StockFulfillmentError::Stock)?
            - self.reserved_quantity_for_lot(lot_id, reservations))
    }
}


impl From<StockMovementError> for StockFulfillmentError {
    fn from(error: StockMovementError) -> Self {
        Self::Stock(error)
    }
}

impl From<StockReservationError> for StockFulfillmentError {
    fn from(error: StockReservationError) -> Self {
        Self::Reservation(error)
    }
}

impl From<StockAllocationError> for StockFulfillmentError {
    fn from(error: StockAllocationError) -> Self {
        Self::Allocation(error)
    }
}

/// Complete stock commitment view, including historical physical coverage.
#[derive(Clone, Debug, PartialEq)]
pub struct StockFulfillmentLedger {
    stock: StockLedger,
    reservations: StockReservationRegister,
    allocations: StockAllocationRegister,
    fulfillment: StockFulfillmentRegister,
}

impl StockFulfillmentLedger {
    pub fn new(
        movements: Vec<StockMovement>,
        reservation_events: Vec<StockReservationEvent>,
        allocation_events: Vec<StockAllocationEvent>,
        links: Vec<StockConsumptionLink>,
        lots: &MaterialLotRegister,
    ) -> Result<Self, StockFulfillmentError> {
        let stock = StockLedger::new(movements, lots)?;
        let reservations =
            StockReservationRegister::new_for_fulfillment(reservation_events, lots, &stock)?;
        let allocations = StockAllocationRegister::new(allocation_events, &reservations)?;
        let fulfillment =
            StockFulfillmentRegister::new(links, lots, &stock, &reservations, &allocations)?;

        let ledger = Self {
            stock,
            reservations,
            allocations,
            fulfillment,
        };
        ledger.validate_reserved_stock_coverage(lots)?;
        Ok(ledger)
    }

    pub fn stock(&self) -> &StockLedger {
        &self.stock
    }

    pub fn reservations(&self) -> &StockReservationRegister {
        &self.reservations
    }

    pub fn allocations(&self) -> &StockAllocationRegister {
        &self.allocations
    }

    pub fn fulfillment(&self) -> &StockFulfillmentRegister {
        &self.fulfillment
    }

    pub fn available_quantity(
        &self,
        lot_id: &MaterialLotId,
        lots: &MaterialLotRegister,
    ) -> Result<f64, StockFulfillmentError> {
        self.fulfillment
            .available_quantity(lot_id, lots, &self.stock, &self.reservations)
    }

    fn validate_reserved_stock_coverage(
        &self,
        lots: &MaterialLotRegister,
    ) -> Result<(), StockFulfillmentError> {
        let mut reservation_ids = HashSet::new();
        for event in self.reservations.events() {
            reservation_ids.insert(event.reservation_id().clone());
        }

        let mut checkpoints: Vec<i64> = self
            .stock
            .movements()
            .iter()
            .map(StockMovement::occurred_at)
            .collect();
        checkpoints.extend(
            self.reservations
                .events()
                .iter()
                .map(|event| event.occurred_at()),
        );
        checkpoints.extend(
            self.allocations
                .events()
                .iter()
                .map(|event| event.occurred_at()),
        );
        checkpoints.sort_unstable();
        checkpoints.dedup();

        for checkpoint in checkpoints {
            let mut held_by_lot: HashMap<MaterialLotId, f64> = HashMap::new();
            for reservation_id in &reservation_ids {
                let Some((lot_id, _)) = self
                    .reservations
                    .active_reservation_at(reservation_id, checkpoint)
                else {
                    continue;
                };
                let remaining = self.fulfillment.remaining_reserved_quantity_at(
                    reservation_id,
                    &self.reservations,
                    checkpoint,
                );
                *held_by_lot.entry(lot_id).or_insert(0.0) += remaining;
            }

            for (lot_id, held_quantity) in held_by_lot {
                let on_hand = self.stock.balance_at(&lot_id, lots, checkpoint)?;
                if held_quantity > on_hand + f64::EPSILON {
                    return Err(StockFulfillmentError::StockCoverageExceeded);
                }
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        Material, MaterialCategory, MaterialLot, MaterialRegister, ProductionOperationId,
        StockAllocationEvent, StockAllocationEventId, StockAllocationEventKind, StockMovement,
        StockReservationEvent, StockReservationEventId, StockReservationEventKind,
    };

    #[test]
    fn fulfillment_reconciles_consumption_against_allocation_and_reservation() {
        let materials = MaterialRegister::new(vec![Material::new(
            "MAT-FUL",
            "Grain",
            MaterialCategory::Substrate,
        )
        .unwrap()])
        .unwrap();
        let lots = MaterialLotRegister::new(
            vec![
                MaterialLot::new("LOT-FUL", "MAT-FUL", "SUPPLIER", 100, None, 10.0, "kg").unwrap(),
            ],
            &materials,
        )
        .unwrap();
        let lot_id = MaterialLotId::parse("LOT-FUL").unwrap();
        let stock = StockLedger::new(
            vec![
                StockMovement::new(
                    "M-CONSUMED",
                    "LOT-FUL",
                    StockMovementKind::Consumed,
                    -3.0,
                    130,
                    None,
                )
                .unwrap(),
                StockMovement::new(
                    "M-CONSUMED-LATER",
                    "LOT-FUL",
                    StockMovementKind::Consumed,
                    -1.0,
                    150,
                    None,
                )
                .unwrap(),
            ],
            &lots,
        )
        .unwrap();
        let reservations = StockReservationRegister::new_for_fulfillment(
            vec![StockReservationEvent::new(
                StockReservationEventId::parse("RE-1").unwrap(),
                StockReservationId::parse("RES-1").unwrap(),
                lot_id.clone(),
                StockReservationEventKind::Reserved,
                5.0,
                110,
            )
            .unwrap()],
            &lots,
            &stock,
        )
        .unwrap();
        let allocations = StockAllocationRegister::new(
            vec![StockAllocationEvent::new(
                StockAllocationEventId::parse("AE-1").unwrap(),
                StockAllocationId::parse("ALLOC-1").unwrap(),
                StockReservationId::parse("RES-1").unwrap(),
                ProductionOperationId::parse("OP-1").unwrap(),
                StockAllocationEventKind::Allocated,
                5.0,
                120,
            )
            .unwrap()],
            &reservations,
        )
        .unwrap();
        let fulfillment = StockFulfillmentRegister::new(
            vec![
                StockConsumptionLink::new(
                    StockAllocationId::parse("ALLOC-1").unwrap(),
                    StockMovementId::parse("M-CONSUMED").unwrap(),
                ),
                StockConsumptionLink::new(
                    StockAllocationId::parse("ALLOC-1").unwrap(),
                    StockMovementId::parse("M-CONSUMED-LATER").unwrap(),
                ),
            ],
            &lots,
            &stock,
            &reservations,
            &allocations,
        )
        .unwrap();

        assert_eq!(
            fulfillment
                .consumed_quantity_for_allocation(&StockAllocationId::parse("ALLOC-1").unwrap()),
            4.0
        );
        assert_eq!(
            fulfillment.remaining_reserved_quantity(
                &StockReservationId::parse("RES-1").unwrap(),
                &reservations
            ),
            1.0
        );
        assert_eq!(
            fulfillment.remaining_reserved_quantity_at(
                &StockReservationId::parse("RES-1").unwrap(),
                &reservations,
                140
            ),
            2.0
        );
        assert_eq!(
            fulfillment
                .available_quantity(&lot_id, &lots, &stock, &reservations)
                .unwrap(),
            5.0
        );
    }

    #[test]
    fn ledger_rejects_reservation_that_loses_physical_coverage_after_unlinked_consumption() {
        let materials = MaterialRegister::new(vec![Material::new(
            "MAT-COVER",
            "Grain",
            MaterialCategory::Substrate,
        )
        .unwrap()])
        .unwrap();
        let lots = MaterialLotRegister::new(
            vec![
                MaterialLot::new("LOT-COVER", "MAT-COVER", "SUPPLIER", 100, None, 10.0, "kg")
                    .unwrap(),
            ],
            &materials,
        )
        .unwrap();

        let result = StockFulfillmentLedger::new(
            vec![StockMovement::new(
                "MOVE-COVER",
                "LOT-COVER",
                StockMovementKind::Consumed,
                -5.0,
                120,
                None,
            )
            .unwrap()],
            vec![StockReservationEvent::new(
                StockReservationEventId::parse("RES-EVENT-COVER").unwrap(),
                StockReservationId::parse("RES-COVER").unwrap(),
                MaterialLotId::parse("LOT-COVER").unwrap(),
                StockReservationEventKind::Reserved,
                8.0,
                110,
            )
            .unwrap()],
            Vec::new(),
            Vec::new(),
            &lots,
        );

        assert_eq!(result, Err(StockFulfillmentError::StockCoverageExceeded));
    }
}
