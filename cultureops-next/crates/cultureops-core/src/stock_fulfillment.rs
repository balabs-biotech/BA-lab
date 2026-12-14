use crate::*;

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
    Domain(DomainError),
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

/// Failures while migrating fulfillment links into canonical production consumption.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum ProductionConsumptionMigrationError {
    Domain(DomainError),
    AllocationNotFound(StockAllocationId),
    Laboratory(cultureops_laboratory::ProductionConsumptionError),
}

/// Validated, append-only links between allocated quantities and physical
/// consumption movements. Net commitments are derived; source ledgers remain
/// unchanged and retain their gross event history.
#[derive(Clone, Debug, PartialEq)]
pub struct StockFulfillmentRegister {
    links: Vec<StockConsumptionLink>,
    laboratory: cultureops_laboratory::StockFulfillmentRegister,
}

impl StockFulfillmentRegister {
    pub fn new(
        links: Vec<StockConsumptionLink>,
        lots: &MaterialLotRegister,
        stock: &StockLedger,
        reservations: &StockReservationRegister,
        allocations: &StockAllocationRegister,
    ) -> Result<Self, StockFulfillmentError> {
        let laboratory_links = links
            .iter()
            .map(|link| {
                Ok(cultureops_laboratory::StockConsumptionLink::new(
                    cultureops_laboratory::StockAllocationId::parse(link.allocation_id().as_str())
                        .map_err(|_| DomainError::InvalidIdentifier)?,
                    cultureops_laboratory::StockMovementId::parse(link.movement_id().as_str())
                        .map_err(|_| DomainError::InvalidIdentifier)?,
                ))
            })
            .collect::<Result<Vec<_>, DomainError>>()?;

        let laboratory = cultureops_laboratory::StockFulfillmentRegister::new(
            laboratory_links,
            lots.laboratory_register(),
            &stock.laboratory,
            &reservations.laboratory,
            &allocations.laboratory,
        )
        .map_err(map_laboratory_stock_fulfillment_error)?;

        Ok(Self { links, laboratory })
    }

    pub fn links(&self) -> &[StockConsumptionLink] {
        &self.links
    }

    /// Migrates validated fulfillment links into the canonical production-consumption register.
    /// Operation ownership is taken from the original allocation event; physical movement
    /// validity, timing, reservation ownership and quantity limits are revalidated by Laboratory.
    pub fn to_production_consumptions(
        &self,
        allocations: &StockAllocationRegister,
        reservations: &StockReservationRegister,
        stock: &StockLedger,
    ) -> Result<
        cultureops_laboratory::ProductionConsumptionRegister,
        ProductionConsumptionMigrationError,
    > {
        let consumptions = self
            .links
            .iter()
            .map(|link| {
                let allocation = allocations
                    .events()
                    .iter()
                    .find(|event| {
                        event.allocation_id() == link.allocation_id()
                            && event.kind() == StockAllocationEventKind::Allocated
                    })
                    .ok_or_else(|| {
                        ProductionConsumptionMigrationError::AllocationNotFound(
                            link.allocation_id().clone(),
                        )
                    })?;

                Ok(cultureops_laboratory::ProductionConsumption::new(
                    cultureops_laboratory::ProductionOperationId::parse(
                        allocation.operation_id().as_str(),
                    )
                    .map_err(|_| {
                        ProductionConsumptionMigrationError::Domain(DomainError::InvalidIdentifier)
                    })?,
                    cultureops_laboratory::StockAllocationId::parse(link.allocation_id().as_str())
                        .map_err(|_| {
                            ProductionConsumptionMigrationError::Domain(
                                DomainError::InvalidIdentifier,
                            )
                        })?,
                    cultureops_laboratory::StockMovementId::parse(link.movement_id().as_str())
                        .map_err(|_| {
                            ProductionConsumptionMigrationError::Domain(
                                DomainError::InvalidIdentifier,
                            )
                        })?,
                ))
            })
            .collect::<Result<Vec<_>, ProductionConsumptionMigrationError>>()?;

        cultureops_laboratory::ProductionConsumptionRegister::new(
            consumptions,
            &allocations.laboratory,
            &reservations.laboratory,
            &stock.laboratory,
        )
        .map_err(ProductionConsumptionMigrationError::Laboratory)
    }

    pub fn consumed_quantity_for_allocation(&self, allocation_id: &StockAllocationId) -> f64 {
        let Ok(id) = cultureops_laboratory::StockAllocationId::parse(allocation_id.as_str()) else {
            return 0.0;
        };
        self.laboratory.consumed_quantity_for_allocation(&id)
    }

    pub fn remaining_allocated_quantity(
        &self,
        allocation_id: &StockAllocationId,
        allocations: &StockAllocationRegister,
    ) -> f64 {
        let Ok(id) = cultureops_laboratory::StockAllocationId::parse(allocation_id.as_str()) else {
            return 0.0;
        };
        self.laboratory
            .remaining_allocated_quantity(&id, &allocations.laboratory)
    }

    pub fn remaining_reserved_quantity(
        &self,
        reservation_id: &StockReservationId,
        reservations: &StockReservationRegister,
    ) -> f64 {
        let Ok(id) = cultureops_laboratory::StockReservationId::parse(reservation_id.as_str())
        else {
            return 0.0;
        };
        self.laboratory
            .remaining_reserved_quantity(&id, &reservations.laboratory)
    }

    pub fn remaining_reserved_quantity_at(
        &self,
        reservation_id: &StockReservationId,
        reservations: &StockReservationRegister,
        as_of: i64,
    ) -> f64 {
        let Ok(id) = cultureops_laboratory::StockReservationId::parse(reservation_id.as_str())
        else {
            return 0.0;
        };
        self.laboratory
            .remaining_reserved_quantity_at(&id, &reservations.laboratory, as_of)
    }

    pub fn reserved_quantity_for_lot(
        &self,
        lot_id: &MaterialLotId,
        reservations: &StockReservationRegister,
    ) -> f64 {
        let Ok(id) = cultureops_laboratory::MaterialLotId::parse(lot_id.as_str()) else {
            return 0.0;
        };
        self.laboratory
            .reserved_quantity_for_lot(&id, &reservations.laboratory)
    }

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

impl From<DomainError> for StockFulfillmentError {
    fn from(error: DomainError) -> Self {
        Self::Domain(error)
    }
}

fn map_laboratory_stock_fulfillment_error(
    error: cultureops_laboratory::StockFulfillmentError,
) -> StockFulfillmentError {
    use cultureops_laboratory::StockFulfillmentError as LaboratoryError;

    match error {
        LaboratoryError::DuplicateMovementLink => StockFulfillmentError::DuplicateMovementLink,
        LaboratoryError::MovementNotFound(id) => StockFulfillmentError::MovementNotFound(
            StockMovementId::parse(id.as_str()).unwrap_or_else(|_| {
                // Laboratory identifiers were created from validated Core identifiers.
                unreachable!("validated stock movement identifier changed during adaptation")
            }),
        ),
        LaboratoryError::MovementMustBeConsumption => {
            StockFulfillmentError::MovementMustBeConsumption
        }
        LaboratoryError::AllocationNotFound(id) => StockFulfillmentError::AllocationNotFound(
            StockAllocationId::parse(id.as_str()).unwrap_or_else(|_| {
                unreachable!("validated allocation identifier changed during adaptation")
            }),
        ),
        LaboratoryError::MovementBeforeAllocation => {
            StockFulfillmentError::MovementBeforeAllocation
        }
        LaboratoryError::AllocationNotActiveAtMovement => {
            StockFulfillmentError::AllocationNotActiveAtMovement
        }
        LaboratoryError::ReservationNotActiveAtMovement => {
            StockFulfillmentError::ReservationNotActiveAtMovement
        }
        LaboratoryError::AllocationLotMismatch => StockFulfillmentError::AllocationLotMismatch,
        LaboratoryError::ConsumptionExceedsAllocation => {
            StockFulfillmentError::ConsumptionExceedsAllocation
        }
        LaboratoryError::StockCoverageExceeded => {
            StockFulfillmentError::Domain(DomainError::StockReservationExceedsAvailable)
        }
        LaboratoryError::Stock(error) => {
            StockFulfillmentError::Domain(super::map_laboratory_stock_movement_error(error))
        }
        LaboratoryError::Reservation(error) => {
            StockFulfillmentError::Domain(super::map_laboratory_stock_reservation_error(error))
        }
        LaboratoryError::Allocation(error) => {
            StockFulfillmentError::Domain(super::map_laboratory_stock_allocation_error(error))
        }
    }
}

/// A complete in-memory stock commitment view. It builds reservations and
/// allocations first, then validates physical movements against the net
/// outstanding holds after linked production consumption.
#[derive(Clone, Debug, PartialEq)]
pub struct StockFulfillmentLedger {
    stock: StockLedger,
    reservations: StockReservationRegister,
    allocations: StockAllocationRegister,
    fulfillment: StockFulfillmentRegister,
    laboratory: cultureops_laboratory::StockFulfillmentLedger,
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
        let reservations = reservation_register_for_fulfillment(reservation_events, lots, &stock)?;
        let allocations = StockAllocationRegister::new(allocation_events, &reservations)?;
        let fulfillment =
            StockFulfillmentRegister::new(links, lots, &stock, &reservations, &allocations)?;

        let laboratory = cultureops_laboratory::StockFulfillmentLedger::new(
            stock.laboratory.movements().to_vec(),
            reservations.laboratory.events().to_vec(),
            allocations.laboratory.events().to_vec(),
            fulfillment.laboratory.links().to_vec(),
            lots.laboratory_register(),
        )
        .map_err(map_laboratory_stock_fulfillment_error)?;

        Ok(Self {
            stock,
            reservations,
            allocations,
            fulfillment,
            laboratory,
        })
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

    pub fn laboratory_ledger(&self) -> &cultureops_laboratory::StockFulfillmentLedger {
        &self.laboratory
    }

    pub fn available_quantity(
        &self,
        lot_id: &MaterialLotId,
        lots: &MaterialLotRegister,
    ) -> Result<f64, DomainError> {
        self.fulfillment
            .available_quantity(lot_id, lots, &self.stock, &self.reservations)
    }
}

/// Constructs the reservation state after validating each reservation event
/// at its own timestamp. The integrated ledger performs the later stock
/// coverage check after fulfillment links are known.
fn reservation_register_for_fulfillment(
    mut events: Vec<StockReservationEvent>,
    lots: &MaterialLotRegister,
    stock: &StockLedger,
) -> Result<StockReservationRegister, StockFulfillmentError> {
    let mut laboratory_events = Vec::with_capacity(events.len());
    for event in &events {
        let lot_id =
            cultureops_laboratory::MaterialLotId::parse(event.lot_id().as_str()).map_err(|_| {
                StockFulfillmentError::Domain(DomainError::LinkedMaterialLotNotFound(
                    event.lot_id().clone(),
                ))
            })?;
        if lots.laboratory_register().lot(&lot_id).is_err() {
            return Err(DomainError::LinkedMaterialLotNotFound(event.lot_id().clone()).into());
        }
        laboratory_events.push(
            cultureops_laboratory::StockReservationEvent::new(
                cultureops_laboratory::StockReservationEventId::parse(event.id().as_str())
                    .map_err(|_| DomainError::InvalidIdentifier)?,
                cultureops_laboratory::StockReservationId::parse(event.reservation_id().as_str())
                    .map_err(|_| DomainError::InvalidIdentifier)?,
                lot_id,
                match event.kind() {
                    StockReservationEventKind::Reserved => {
                        cultureops_laboratory::StockReservationEventKind::Reserved
                    }
                    StockReservationEventKind::Released => {
                        cultureops_laboratory::StockReservationEventKind::Released
                    }
                },
                event.quantity(),
                event.occurred_at(),
            )
            .map_err(|error| match error {
                cultureops_laboratory::StockReservationError::InvalidQuantity => {
                    DomainError::InvalidStockReservationQuantity
                }
                _ => DomainError::InvalidIdentifier,
            })?,
        );
    }

    let laboratory = cultureops_laboratory::StockReservationRegister::new_for_fulfillment(
        laboratory_events,
        lots.laboratory_register(),
        &stock.laboratory,
    )
    .map_err(super::map_laboratory_stock_reservation_error)
    .map_err(StockFulfillmentError::Domain)?;

    events.sort_by_key(StockReservationEvent::occurred_at);
    Ok(StockReservationRegister { events, laboratory })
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
        let materials = cultureops_laboratory::MaterialRegister::new(vec![
            cultureops_laboratory::Material::new(
                "MAT-FUL",
                "Pleurotus ostreatus",
                cultureops_laboratory::MaterialCategory::Substrate,
            )
            .unwrap(),
        ])
        .unwrap();
        let lots = MaterialLotRegister::from_catalog(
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
            &materials,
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
    fn fulfillment_migrates_physical_consumptions_with_their_operation_ownership() {
        let fixture = fixture(
            vec![
                movement("MOVE-1", StockMovementKind::Consumed, -1.0, 130),
                movement("MOVE-2", StockMovementKind::Consumed, -0.5, 131),
            ],
            vec![allocation_event(
                "AE-1",
                StockAllocationEventKind::Allocated,
                4.0,
                120,
            )],
        );
        let fulfillment = StockFulfillmentRegister::new(
            vec![
                StockConsumptionLink::new(
                    StockAllocationId::parse("ALLOC-FUL").unwrap(),
                    StockMovementId::parse("MOVE-1").unwrap(),
                ),
                StockConsumptionLink::new(
                    StockAllocationId::parse("ALLOC-FUL").unwrap(),
                    StockMovementId::parse("MOVE-2").unwrap(),
                ),
            ],
            &fixture.lots,
            &fixture.stock,
            &fixture.reservations,
            &fixture.allocations,
        )
        .unwrap();

        let canonical = fulfillment
            .to_production_consumptions(&fixture.allocations, &fixture.reservations, &fixture.stock)
            .unwrap();

        assert_eq!(canonical.consumptions().len(), 2);
        for consumption in canonical.consumptions() {
            assert_eq!(consumption.operation_id().as_str(), "OP-FUL");
            assert_eq!(consumption.allocation_id().as_str(), "ALLOC-FUL");
        }
        assert_eq!(canonical.consumptions()[0].movement_id().as_str(), "MOVE-1");
        assert_eq!(canonical.consumptions()[1].movement_id().as_str(), "MOVE-2");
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
    fn integrated_ledger_preserves_historical_stock_coverage_for_linked_consumption() {
        let materials = cultureops_laboratory::MaterialRegister::new(vec![
            cultureops_laboratory::Material::new(
                "MAT-HIST",
                "Pleurotus ostreatus",
                cultureops_laboratory::MaterialCategory::Substrate,
            )
            .unwrap(),
        ])
        .unwrap();
        let lots = MaterialLotRegister::from_catalog(
            vec![MaterialLot::new(
                MaterialLotId::parse("LOT-HIST").unwrap(),
                MaterialId::parse("MAT-HIST").unwrap(),
                "SUP-HIST",
                100,
                None,
                6.0,
                "kg",
            )
            .unwrap()],
            &materials,
        )
        .unwrap();

        let ledger = StockFulfillmentLedger::new(
            vec![StockMovement::new(
                StockMovementId::parse("MOVE-HIST").unwrap(),
                MaterialLotId::parse("LOT-HIST").unwrap(),
                StockMovementKind::Consumed,
                -1.5,
                130,
                None,
            )
            .unwrap()],
            vec![StockReservationEvent::new(
                StockReservationEventId::parse("RE-HIST").unwrap(),
                StockReservationId::parse("RES-HIST").unwrap(),
                MaterialLotId::parse("LOT-HIST").unwrap(),
                StockReservationEventKind::Reserved,
                6.0,
                110,
            )
            .unwrap()],
            vec![StockAllocationEvent::new(
                StockAllocationEventId::parse("AE-HIST").unwrap(),
                StockAllocationId::parse("ALLOC-HIST").unwrap(),
                StockReservationId::parse("RES-HIST").unwrap(),
                ProductionOperationId::parse("OP-HIST").unwrap(),
                StockAllocationEventKind::Allocated,
                4.0,
                120,
            )
            .unwrap()],
            vec![StockConsumptionLink::new(
                StockAllocationId::parse("ALLOC-HIST").unwrap(),
                StockMovementId::parse("MOVE-HIST").unwrap(),
            )],
            &lots,
        )
        .unwrap();

        let lot_id = MaterialLotId::parse("LOT-HIST").unwrap();
        let reservation_id = StockReservationId::parse("RES-HIST").unwrap();
        assert!(
            (ledger.stock().balance_at(&lot_id, &lots, 125).unwrap() - 6.0).abs() < f64::EPSILON
        );
        assert!(
            (ledger.fulfillment().remaining_reserved_quantity_at(
                &reservation_id,
                ledger.reservations(),
                125
            ) - 6.0)
                .abs()
                < f64::EPSILON
        );
        assert!(
            (ledger.stock().balance_at(&lot_id, &lots, 130).unwrap() - 4.5).abs() < f64::EPSILON
        );
        assert!(
            (ledger.fulfillment().remaining_reserved_quantity_at(
                &reservation_id,
                ledger.reservations(),
                130
            ) - 4.5)
                .abs()
                < f64::EPSILON
        );
    }

    #[test]
    fn integrated_ledger_rejects_unlinked_consumption_of_reserved_stock() {
        let materials = cultureops_laboratory::MaterialRegister::new(vec![
            cultureops_laboratory::Material::new(
                "MAT-UNL",
                "Pleurotus ostreatus",
                cultureops_laboratory::MaterialCategory::Substrate,
            )
            .unwrap(),
        ])
        .unwrap();
        let lots = MaterialLotRegister::from_catalog(
            vec![MaterialLot::new(
                MaterialLotId::parse("LOT-UNL").unwrap(),
                MaterialId::parse("MAT-UNL").unwrap(),
                "SUP-UNL",
                100,
                None,
                6.0,
                "kg",
            )
            .unwrap()],
            &materials,
        )
        .unwrap();

        let result = StockFulfillmentLedger::new(
            vec![StockMovement::new(
                StockMovementId::parse("MOVE-UNL").unwrap(),
                MaterialLotId::parse("LOT-UNL").unwrap(),
                StockMovementKind::Consumed,
                -1.0,
                130,
                None,
            )
            .unwrap()],
            vec![StockReservationEvent::new(
                StockReservationEventId::parse("RE-UNL").unwrap(),
                StockReservationId::parse("RES-UNL").unwrap(),
                MaterialLotId::parse("LOT-UNL").unwrap(),
                StockReservationEventKind::Reserved,
                6.0,
                110,
            )
            .unwrap()],
            vec![],
            vec![],
            &lots,
        );

        assert_eq!(
            result,
            Err(StockFulfillmentError::Domain(
                DomainError::StockReservationExceedsAvailable
            ))
        );
    }

    #[test]
    fn integrated_ledger_rejects_consumption_beyond_the_allocation_total() {
        let materials = cultureops_laboratory::MaterialRegister::new(vec![
            cultureops_laboratory::Material::new(
                "MAT-OVER",
                "Pleurotus ostreatus",
                cultureops_laboratory::MaterialCategory::Substrate,
            )
            .unwrap(),
        ])
        .unwrap();
        let lots = MaterialLotRegister::from_catalog(
            vec![MaterialLot::new(
                MaterialLotId::parse("LOT-OVER").unwrap(),
                MaterialId::parse("MAT-OVER").unwrap(),
                "SUP-OVER",
                100,
                None,
                20.0,
                "kg",
            )
            .unwrap()],
            &materials,
        )
        .unwrap();

        let result = StockFulfillmentLedger::new(
            vec![
                StockMovement::new(
                    StockMovementId::parse("MOVE-OVER-1").unwrap(),
                    MaterialLotId::parse("LOT-OVER").unwrap(),
                    StockMovementKind::Consumed,
                    -3.0,
                    130,
                    None,
                )
                .unwrap(),
                StockMovement::new(
                    StockMovementId::parse("MOVE-OVER-2").unwrap(),
                    MaterialLotId::parse("LOT-OVER").unwrap(),
                    StockMovementKind::Consumed,
                    -2.0,
                    140,
                    None,
                )
                .unwrap(),
            ],
            vec![StockReservationEvent::new(
                StockReservationEventId::parse("RE-OVER").unwrap(),
                StockReservationId::parse("RES-OVER").unwrap(),
                MaterialLotId::parse("LOT-OVER").unwrap(),
                StockReservationEventKind::Reserved,
                6.0,
                110,
            )
            .unwrap()],
            vec![StockAllocationEvent::new(
                StockAllocationEventId::parse("AE-OVER").unwrap(),
                StockAllocationId::parse("ALLOC-OVER").unwrap(),
                StockReservationId::parse("RES-OVER").unwrap(),
                ProductionOperationId::parse("OP-OVER").unwrap(),
                StockAllocationEventKind::Allocated,
                4.0,
                120,
            )
            .unwrap()],
            vec![
                StockConsumptionLink::new(
                    StockAllocationId::parse("ALLOC-OVER").unwrap(),
                    StockMovementId::parse("MOVE-OVER-1").unwrap(),
                ),
                StockConsumptionLink::new(
                    StockAllocationId::parse("ALLOC-OVER").unwrap(),
                    StockMovementId::parse("MOVE-OVER-2").unwrap(),
                ),
            ],
            &lots,
        );

        assert_eq!(
            result,
            Err(StockFulfillmentError::ConsumptionExceedsAllocation)
        );
    }

    #[test]
    fn integrated_fulfillment_can_consume_stock_held_by_its_reservation() {
        let materials = cultureops_laboratory::MaterialRegister::new(vec![
            cultureops_laboratory::Material::new(
                "MAT-INT",
                "Pleurotus ostreatus",
                cultureops_laboratory::MaterialCategory::Substrate,
            )
            .unwrap(),
        ])
        .unwrap();
        let lots = MaterialLotRegister::from_catalog(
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
            &materials,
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
        let laboratory_lot_id = cultureops_laboratory::MaterialLotId::parse("LOT-INT").unwrap();
        let laboratory_reservation_id =
            cultureops_laboratory::StockReservationId::parse("RES-INT").unwrap();

        assert_eq!(
            ledger
                .laboratory_ledger()
                .stock()
                .balance(&laboratory_lot_id, lots.laboratory_register())
                .unwrap(),
            4.5
        );
        assert_eq!(
            ledger
                .laboratory_ledger()
                .fulfillment()
                .remaining_reserved_quantity(
                    &laboratory_reservation_id,
                    ledger.laboratory_ledger().reservations()
                ),
            4.5
        );
        assert!(
            (ledger
                .fulfillment()
                .remaining_allocated_quantity(&allocation_id, ledger.allocations())
                - 2.5)
                .abs()
                < f64::EPSILON
        );
        assert!(
            (ledger
                .fulfillment()
                .remaining_reserved_quantity(&reservation_id, ledger.reservations())
                - 4.5)
                .abs()
                < f64::EPSILON
        );
        assert!(
            (ledger
                .fulfillment()
                .available_quantity(&lot_id, &lots, ledger.stock(), ledger.reservations())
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

    #[test]
    fn historical_reservation_balance_ignores_future_linked_consumption() {
        let fixture = fixture(
            vec![movement(
                "MOVE-FUTURE",
                StockMovementKind::Consumed,
                -1.5,
                130,
            )],
            vec![allocation_event(
                "AE-FUTURE",
                StockAllocationEventKind::Allocated,
                4.0,
                120,
            )],
        );
        let fulfillment = StockFulfillmentRegister::new(
            vec![StockConsumptionLink::new(
                StockAllocationId::parse("ALLOC-FUL").unwrap(),
                StockMovementId::parse("MOVE-FUTURE").unwrap(),
            )],
            &fixture.lots,
            &fixture.stock,
            &fixture.reservations,
            &fixture.allocations,
        )
        .unwrap();
        let reservation_id = StockReservationId::parse("RES-FUL").unwrap();

        assert_eq!(
            fulfillment.remaining_reserved_quantity_at(&reservation_id, &fixture.reservations, 125),
            6.0
        );
        assert_eq!(
            fulfillment.remaining_reserved_quantity_at(&reservation_id, &fixture.reservations, 130),
            4.5
        );
    }
}

#[cfg(test)]
mod error_mapping_tests {
    use super::*;

    #[test]
    fn maps_stock_movement_failures_to_their_domain_error() {
        assert_eq!(
            map_laboratory_stock_fulfillment_error(
                cultureops_laboratory::StockFulfillmentError::Stock(
                    cultureops_laboratory::StockMovementError::BalanceWouldBecomeNegative,
                ),
            ),
            StockFulfillmentError::Domain(DomainError::StockBalanceWouldBecomeNegative),
        );
    }

    #[test]
    fn maps_reservation_failures_to_their_domain_error() {
        assert_eq!(
            map_laboratory_stock_fulfillment_error(
                cultureops_laboratory::StockFulfillmentError::Reservation(
                    cultureops_laboratory::StockReservationError::ExceedsAvailable,
                ),
            ),
            StockFulfillmentError::Domain(DomainError::StockReservationExceedsAvailable),
        );
    }

    #[test]
    fn maps_allocation_failures_to_their_domain_error() {
        assert_eq!(
            map_laboratory_stock_fulfillment_error(
                cultureops_laboratory::StockFulfillmentError::Allocation(
                    cultureops_laboratory::StockAllocationError::OperationMismatch,
                ),
            ),
            StockFulfillmentError::Domain(DomainError::StockAllocationOperationMismatch),
        );
    }
}
