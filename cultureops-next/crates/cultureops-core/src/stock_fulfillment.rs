use crate::*;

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
            (fulfillment.available_quantity(
                &lot_id,
                &fixture.lots,
                &fixture.stock,
                &fixture.reservations
            ) - 4.0)
                .abs()
                < f64::EPSILON
        );
        assert!((fixture.allocations.allocated_quantity(&operation_id) - 4.0).abs() < f64::EPSILON);
    }
}
