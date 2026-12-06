use crate::{
    Material, MaterialCategory, MaterialLot, MaterialLotId, MaterialLotRegister, MaterialRegister,
    ProductionInputLink, ProductionInputRegister, ProductionOperation, ProductionOperationEvent,
    ProductionOperationEventId, ProductionOperationId, ProductionOperationRegister,
    ProductionOperationStatus, ProductionOutput, ProductionOutputId, ProductionOutputRegister,
    StockAllocationEvent, StockAllocationEventId, StockAllocationEventKind, StockAllocationId,
    StockAllocationRegister, StockLedger, StockMovement, StockMovementId, StockMovementKind,
    StockReservationEvent, StockReservationEventId, StockReservationEventKind, StockReservationId,
    StockReservationRegister,
};

#[cfg(test)]
mod tests {
    use super::*;

    struct Fixture {
        inputs: ProductionInputRegister,
        outputs: ProductionOutputRegister,
        stock: StockLedger,
        lots: MaterialLotRegister,
        operation_id: ProductionOperationId,
        movement_id: StockMovementId,
    }

    fn fixture(input_unit: &str, output_unit: &str) -> Fixture {
        let operation_id = ProductionOperationId::parse("OP-LOSS").unwrap();
        let operation = ProductionOperation::new(
            operation_id.clone(), "Production batch", 100, None, None,
        ).unwrap();
        let operations = ProductionOperationRegister::new(
            vec![operation],
            vec![ProductionOperationEvent::new(
                ProductionOperationEventId::parse("EV-START").unwrap(),
                operation_id.clone(), ProductionOperationStatus::Running, 110, None, None,
            ).unwrap()],
        ).unwrap();
        let materials = MaterialRegister::new(vec![
            Material::new("MAT-IN", "Input grain", MaterialCategory::Substrate).unwrap(),
            Material::new("MAT-OUT", "Output spawn", MaterialCategory::Spawn).unwrap(),
        ]).unwrap();
        let lots = MaterialLotRegister::new(vec![
            MaterialLot::new("LOT-IN", "MAT-IN", "SUP-1", 90, None, 10.0, input_unit).unwrap(),
            MaterialLot::new("LOT-OUT", "MAT-OUT", "PROD-1", 140, None, 2.0, output_unit).unwrap(),
        ], &materials).unwrap();
        let movement_id = StockMovementId::parse("MOVE-IN").unwrap();
        let stock = StockLedger::new(vec![StockMovement::new(
            "MOVE-IN", "LOT-IN", StockMovementKind::Consumed, -3.0, 130, None,
        ).unwrap()], &lots).unwrap();
        let reservation_id = StockReservationId::parse("RES-1").unwrap();
        let reservations = StockReservationRegister::new(vec![StockReservationEvent::new(
            StockReservationEventId::parse("RES-EV").unwrap(),
            reservation_id.clone(), MaterialLotId::parse("LOT-IN").unwrap(),
            StockReservationEventKind::Reserved, 5.0, 115,
        ).unwrap()], &lots, &stock).unwrap();
        let allocation_id = StockAllocationId::parse("ALLOC-1").unwrap();
        let allocations = StockAllocationRegister::new(vec![StockAllocationEvent::new(
            StockAllocationEventId::parse("ALLOC-EV").unwrap(),
            allocation_id.clone(), reservation_id, operation_id.clone(),
            StockAllocationEventKind::Allocated, 5.0, 120,
        ).unwrap()], &reservations).unwrap();
        let output_id = ProductionOutputId::parse("OUT-1").unwrap();
        let outputs = ProductionOutputRegister::new(vec![ProductionOutput::new(
            output_id.clone(), operation_id.clone(), MaterialLotId::parse("LOT-OUT").unwrap(),
            2.0, output_unit, 140, None,
        ).unwrap()], &operations, &lots).unwrap();
        let inputs = ProductionInputRegister::new(vec![ProductionInputLink::new(
            output_id, allocation_id, movement_id.clone(), 2.0,
        ).unwrap()], &outputs, &allocations, &reservations, &stock, &lots).unwrap();

        Fixture { inputs, outputs, stock, lots, operation_id, movement_id }
    }

    #[test]
    fn production_losses_reconcile_output_and_loss_against_physical_consumption() {
        let f = fixture("kg", "kg");
        let loss = ProductionLoss::new(
            "LOSS-1", f.operation_id.clone(), f.movement_id.clone(), 1.0, 135,
            "Substrate discarded during preparation",
        ).unwrap();
        let register = ProductionLossRegister::new(
            vec![loss], &f.outputs, &f.inputs, &f.stock,
        ).unwrap();
        let yield_record = ProductionYield::calculate(
            &f.operation_id, &f.outputs, &f.inputs, &register, &f.stock, &f.lots,
        ).unwrap();

        assert_eq!(register.losses().len(), 1);
        assert_eq!(yield_record.input_quantity(), 3.0);
        assert_eq!(yield_record.output_quantity(), 2.0);
        assert_eq!(yield_record.loss_quantity(), 1.0);
        assert_eq!(yield_record.unit_code(), "kg");
        assert!((yield_record.percentage() - (2.0 / 3.0 * 100.0)).abs() < 1e-10);
    }

    #[test]
    fn production_losses_cannot_make_outputs_and_losses_exceed_consumption() {
        let f = fixture("kg", "kg");
        let loss = ProductionLoss::new(
            "LOSS-1", f.operation_id, f.movement_id, 1.1, 135, "Discarded",
        ).unwrap();
        assert_eq!(
            ProductionLossRegister::new(vec![loss], &f.outputs, &f.inputs, &f.stock),
            Err(ProductionLossError::OutputAndLossExceedConsumption)
        );
    }

    #[test]
    fn production_yield_rejects_incompatible_input_and_output_units() {
        let f = fixture("kg", "L");
        let losses = ProductionLossRegister::new(
            vec![ProductionLoss::new(
                "LOSS-1", f.operation_id.clone(), f.movement_id, 1.0, 135, "Discarded",
            ).unwrap()],
            &f.outputs, &f.inputs, &f.stock,
        ).unwrap();
        assert_eq!(
            ProductionYield::calculate(
                &f.operation_id, &f.outputs, &f.inputs, &losses, &f.stock, &f.lots,
            ),
            Err(ProductionYieldError::IncompatibleUnits)
        );
    }
}
