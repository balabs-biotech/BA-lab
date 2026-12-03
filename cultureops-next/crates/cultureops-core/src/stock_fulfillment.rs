use crate::*;
use std::collections::{HashMap, HashSet};

/// A link from one production allocation to the physical stock movement that
/// fulfilled part of that allocation. The fulfilled quantity is derived from
/// the movement, avoiding a second independently editable quantity.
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

/// Failures raised when physical stock movements are reconciled with production
/// allocations and their parent reservations.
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
}

/// Validated, append-only links between allocated quantities and physical
/// consumption movements. Net commitments are derived; source ledgers remain
/// unchanged and retain their gross event history.
#[derive(Clone, Debug, PartialEq)]
pub struct StockFulfillmentRegister {
    links: Vec<StockConsumptionLink>,
    consumed_by_allocation: HashMap<StockAllocationId, f64>,
    consumed_by_reservation: HashMap<StockReservationId, f64>,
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
            if reserved_lot_id != *movement.lot_id() {
                return Err(StockFulfillmentError::AllocationLotMismatch);
            }
            // Resolve the lot explicitly so an invalid reference cannot be
            // hidden by a future change to the stock ledger implementation.
            lots.lot(&reserved_lot_id)
                .map_err(|_| StockFulfillmentError::AllocationLotMismatch)?;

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
        }

        Ok(Self {
            links,
            consumed_by_allocation,
            consumed_by_reservation,
        })
    }

    pub fn links(&self) -> &[StockConsumptionLink] {
        &self.links
    }

    pub fn consumed_quantity_for_allocation(&self, allocation_id: &StockAllocationId) -> f64 {
        self.consumed_by_allocation
            .get(allocation_id)
            .copied()
            .unwrap_or(0.0)
    }

    /// Returns the active allocation's unfulfilled quantity. A released
    /// allocation has no remaining commitment.
    pub fn remaining_allocated_quantity(
        &self,
        allocation_id: &StockAllocationId,
        allocations: &StockAllocationRegister,
    ) -> f64 {
        let Some(last_event) = allocations
            .events()
            .iter()
            .rfind(|event| event.allocation_id() == allocation_id)
        else {
            return 0.0;
        };
        if last_event.kind() != StockAllocationEventKind::Allocated {
            return 0.0;
        }
        (last_event.quantity() - self.consumed_quantity_for_allocation(allocation_id)).max(0.0)
    }

    /// Returns the active reservation's quantity not yet physically consumed
    /// through any allocation. Released reservations have no remaining hold.
    pub fn remaining_reserved_quantity(
        &self,
        reservation_id: &StockReservationId,
        reservations: &StockReservationRegister,
    ) -> f64 {
        let Some((_, quantity)) = reservations.active_reservation_at(reservation_id, i64::MAX)
        else {
            return 0.0;
        };
        (quantity
            - self
                .consumed_by_reservation
                .get(reservation_id)
                .copied()
                .unwrap_or(0.0))
        .max(0.0)
    }

    pub fn reserved_quantity_for_lot(
        &self,
        lot_id: &MaterialLotId,
        reservations: &StockReservationRegister,
    ) -> f64 {
        let mut reservation_ids = HashSet::new();
        reservations
            .events()
            .iter()
            .filter(|event| reservation_ids.insert(event.reservation_id().clone()))
            .filter_map(|event| {
                reservations
                    .active_reservation_at(event.reservation_id(), i64::MAX)
                    .filter(|(active_lot, _)| active_lot == lot_id)
                    .map(|_| event.reservation_id().clone())
            })
            .map(|reservation_id| self.remaining_reserved_quantity(&reservation_id, reservations))
            .sum()
    }

    /// Physical on-hand less the unfulfilled portion of every active
    /// reservation on the lot.
    pub fn available_quantity(
        &self,
        lot_id: &MaterialLotId,
        lots: &MaterialLotRegister,
        stock: &StockLedger,
        reservations: &StockReservationRegister,
    ) -> Result<f64, DomainError> {
        Ok(stock.balance(lot_id, lots)? - self.reserved_quantity_for_lot(lot_id, reservations))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Fixture {
        lots: MaterialLotRegister,
        stock: StockLedger,
        reservations: StockReservationRegister,
        allocations: StockAllocationRegister,
    }

    fn fixture(
        movements: Vec<StockMovement>,
        allocation_events: Vec<StockAllocationEvent>,
    ) -> Fixture {
        let catalog = BiologicalCatalog::new(
            vec![Species {
                id: SpeciesId::parse("SP-FUL").unwrap(),
                scientific_name: "Pleurotus ostreatus".into(),
            }],
            vec![Strain {
                id: StrainId::parse("ST-FUL").unwrap(),
                species_id: SpeciesId::parse("SP-FUL").unwrap(),
                designation: "PO-FUL".into(),
            }],
        )
        .unwrap();
        let cultures = CultureRegister::new(
            catalog,
            vec![Material {
                id: MaterialId::parse("MAT-FUL").unwrap(),
                name: "Grain".into(),
                category: MaterialCategory::Substrate,
            }],
            vec![],
        )
        .unwrap();
        let lots = MaterialLotRegister::new(
            vec![MaterialLot::new(
                MaterialLotId::parse("LOT-FUL").unwrap(),
                MaterialId::parse("MAT-FUL").unwrap(),
                "SUP-FUL",
                100,
                None,
                10.0,
                "kg",
            )
            .unwrap()],
            &cultures,
        )
        .unwrap();
        let stock = StockLedger::new(movements, &lots).unwrap();
        let reservations = StockReservationRegister::new(
            vec![StockReservationEvent::new(
                StockReservationEventId::parse("RE-FUL").unwrap(),
                StockReservationId::parse("RES-FUL").unwrap(),
                MaterialLotId::parse("LOT-FUL").unwrap(),
                StockReservationEventKind::Reserved,
                6.0,
                110,
            )
            .unwrap()],
            &lots,
            &stock,
        )
        .unwrap();
        let allocations = StockAllocationRegister::new(allocation_events, &reservations).unwrap();
        Fixture {
            lots,
            stock,
            reservations,
            allocations,
        }
    }

    fn allocation_event(
        id: &str,
        kind: StockAllocationEventKind,
        quantity: f64,
        at: i64,
    ) -> StockAllocationEvent {
        StockAllocationEvent::new(
            StockAllocationEventId::parse(id).unwrap(),
            StockAllocationId::parse("ALLOC-FUL").unwrap(),
            StockReservationId::parse("RES-FUL").unwrap(),
            ProductionOperationId::parse("OP-FUL").unwrap(),
            kind,
            quantity,
            at,
        )
        .unwrap()
    }

    fn movement(id: &str, kind: StockMovementKind, delta: f64, at: i64) -> StockMovement {
        StockMovement::new(
            StockMovementId::parse(id).unwrap(),
            MaterialLotId::parse("LOT-FUL").unwrap(),
            kind,
            delta,
            at,
            if kind == StockMovementKind::Adjustment {
                Some("Inventory correction".into())
            } else {
                None
            },
        )
        .unwrap()
    }

    #[test]
    fn partial_consumption_reduces_allocation_and_reservation_commitments_once() {
        let fixture = fixture(
            vec![movement("MOVE-1", StockMovementKind::Consumed, -1.5, 130)],
            vec![allocation_event(
                "AE-1",
                StockAllocationEventKind::Allocated,
                4.0,
                120,
            )],
        );

        let fulfillment = StockFulfillmentRegister::new(
            vec![StockConsumptionLink::new(
                StockAllocationId::parse("ALLOC-FUL").unwrap(),
                StockMovementId::parse("MOVE-1").unwrap(),
            )],
            &fixture.lots,
            &fixture.stock,
            &fixture.reservations,
            &fixture.allocations,
        )
        .unwrap();

        let lot_id = MaterialLotId::parse("LOT-FUL").unwrap();
        let operation_id = ProductionOperationId::parse("OP-FUL").unwrap();
        let reservation_id = StockReservationId::parse("RES-FUL").unwrap();
        let allocation_id = StockAllocationId::parse("ALLOC-FUL").unwrap();

        assert!(
            (fulfillment.consumed_quantity_for_allocation(&allocation_id) - 1.5).abs()
                < f64::EPSILON
        );
        assert!(
            (fulfillment.remaining_allocated_quantity(&allocation_id, &fixture.allocations) - 2.5)
                .abs()
                < f64::EPSILON
        );
        assert!(
            (fulfillment.remaining_reserved_quantity(&reservation_id, &fixture.reservations) - 4.5)
                .abs()
                < f64::EPSILON
        );
        assert!(
            (fulfillment
                .available_quantity(
                    &lot_id,
                    &fixture.lots,
                    &fixture.stock,
                    &fixture.reservations
                )
                .unwrap()
                - 4.0)
                .abs()
                < f64::EPSILON
        );
        assert!((fixture.allocations.allocated_quantity(&operation_id) - 4.0).abs() < f64::EPSILON);
    }

    #[test]
    fn one_physical_movement_cannot_fulfill_two_allocations() {
        let fixture = fixture(
            vec![movement("MOVE-1", StockMovementKind::Consumed, -1.0, 130)],
            vec![allocation_event(
                "AE-1",
                StockAllocationEventKind::Allocated,
                4.0,
                120,
            )],
        );
        let link = StockConsumptionLink::new(
            StockAllocationId::parse("ALLOC-FUL").unwrap(),
            StockMovementId::parse("MOVE-1").unwrap(),
        );
        let result = StockFulfillmentRegister::new(
            vec![link.clone(), link],
            &fixture.lots,
            &fixture.stock,
            &fixture.reservations,
            &fixture.allocations,
        );
        assert_eq!(result, Err(StockFulfillmentError::DuplicateMovementLink));
    }

    #[test]
    fn loss_movement_cannot_be_linked_as_production_consumption() {
        let fixture = fixture(
            vec![movement("MOVE-1", StockMovementKind::Lost, -1.0, 130)],
            vec![allocation_event(
                "AE-1",
                StockAllocationEventKind::Allocated,
                4.0,
                120,
            )],
        );
        let result = StockFulfillmentRegister::new(
            vec![StockConsumptionLink::new(
                StockAllocationId::parse("ALLOC-FUL").unwrap(),
                StockMovementId::parse("MOVE-1").unwrap(),
            )],
            &fixture.lots,
            &fixture.stock,
            &fixture.reservations,
            &fixture.allocations,
        );
        assert_eq!(
            result,
            Err(StockFulfillmentError::MovementMustBeConsumption)
        );
    }

    #[test]
    fn integrated_fulfillment_can_consume_stock_held_by_its_reservation() {
        let catalog = BiologicalCatalog::new(
            vec![Species {
                id: SpeciesId::parse("SP-INT").unwrap(),
                scientific_name: "Pleurotus ostreatus".into(),
            }],
            vec![Strain {
                id: StrainId::parse("ST-INT").unwrap(),
                species_id: SpeciesId::parse("SP-INT").unwrap(),
                designation: "PO-INT".into(),
            }],
        )
        .unwrap();
        let cultures = CultureRegister::new(
            catalog,
            vec![Material {
                id: MaterialId::parse("MAT-INT").unwrap(),
                name: "Grain".into(),
                category: MaterialCategory::Substrate,
            }],
            vec![],
        )
        .unwrap();
        let lots = MaterialLotRegister::new(
            vec![MaterialLot::new(
                MaterialLotId::parse("LOT-INT").unwrap(),
                MaterialId::parse("MAT-INT").unwrap(),
                "SUP-INT",
                100,
                None,
                6.0,
                "kg",
            )
            .unwrap()],
            &cultures,
        )
        .unwrap();

        let ledger = StockFulfillmentLedger::new(
            vec![StockMovement::new(
                StockMovementId::parse("MOVE-INT").unwrap(),
                MaterialLotId::parse("LOT-INT").unwrap(),
                StockMovementKind::Consumed,
                -1.5,
                130,
                None,
            )
            .unwrap()],
            vec![StockReservationEvent::new(
                StockReservationEventId::parse("RE-INT").unwrap(),
                StockReservationId::parse("RES-INT").unwrap(),
                MaterialLotId::parse("LOT-INT").unwrap(),
                StockReservationEventKind::Reserved,
                6.0,
                110,
            )
            .unwrap()],
            vec![StockAllocationEvent::new(
                StockAllocationEventId::parse("AE-INT").unwrap(),
                StockAllocationId::parse("ALLOC-INT").unwrap(),
                StockReservationId::parse("RES-INT").unwrap(),
                ProductionOperationId::parse("OP-INT").unwrap(),
                StockAllocationEventKind::Allocated,
                4.0,
                120,
            )
            .unwrap()],
            vec![StockConsumptionLink::new(
                StockAllocationId::parse("ALLOC-INT").unwrap(),
                StockMovementId::parse("MOVE-INT").unwrap(),
            )],
            &lots,
        )
        .unwrap();

        let lot_id = MaterialLotId::parse("LOT-INT").unwrap();
        let reservation_id = StockReservationId::parse("RES-INT").unwrap();
        let allocation_id = StockAllocationId::parse("ALLOC-INT").unwrap();
        assert!(
            (ledger.fulfillment().remaining_allocated_quantity(
                &allocation_id,
                ledger.allocations()
            ) - 2.5)
                .abs()
                < f64::EPSILON
        );
        assert!(
            (ledger.fulfillment().remaining_reserved_quantity(
                &reservation_id,
                ledger.reservations()
            ) - 4.5)
                .abs()
                < f64::EPSILON
        );
        assert!(
            (ledger
                .fulfillment()
                .available_quantity(
                    &lot_id,
                    &lots,
                    ledger.stock(),
                    ledger.reservations()
                )
                .unwrap())
                .abs()
                < f64::EPSILON
        );
    }

    #[test]
    fn released_allocation_cannot_be_fulfilled_by_a_later_movement() {
        let fixture = fixture(
            vec![movement("MOVE-1", StockMovementKind::Consumed, -1.0, 140)],
            vec![
                allocation_event("AE-1", StockAllocationEventKind::Allocated, 4.0, 120),
                allocation_event("AE-2", StockAllocationEventKind::Released, 0.0, 130),
            ],
        );
        let result = StockFulfillmentRegister::new(
            vec![StockConsumptionLink::new(
                StockAllocationId::parse("ALLOC-FUL").unwrap(),
                StockMovementId::parse("MOVE-1").unwrap(),
            )],
            &fixture.lots,
            &fixture.stock,
            &fixture.reservations,
            &fixture.allocations,
        );
        assert_eq!(
            result,
            Err(StockFulfillmentError::AllocationNotActiveAtMovement)
        );
    }
}
