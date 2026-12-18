use crate::{
    MaterialLotRegister, ProductionConsumptionError, ProductionConsumptionRegister,
    ProductionInputRegister, ProductionLossRegister, ProductionOperationId,
    ProductionOperationRegister, ProductionOperationStatus, ProductionOutputRegister,
    ProductionYield, ProductionYieldError, StockLedger,
};

/// Errors raised while closing a completed production operation.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum ProductionBatchReportError {
    OperationNotCompleted,
    ActivityAfterCompletion,
    ConsumptionGenealogy(ProductionConsumptionError),
    Yield(ProductionYieldError),
}

/// Reconciled production result for one completed operation.
///
/// Construction is the domain boundary for closing a batch: every canonical
/// physical consumption must be classified as output input or loss, and the
/// resulting yield must be calculable from compatible material units.
#[derive(Clone, Debug, PartialEq)]
pub struct ProductionBatchReport {
    operation_id: ProductionOperationId,
    yield_record: ProductionYield,
    outputs: Vec<ProductionBatchOutputTrace>,
}

/// One output lot and its physical source-lot genealogy in a completed batch.
#[derive(Clone, Debug, PartialEq)]
pub struct ProductionBatchOutputTrace {
    output_id: crate::ProductionOutputId,
    lot_id: crate::MaterialLotId,
    quantity: f64,
    unit_code: String,
    source_lots: Vec<crate::MaterialLotId>,
    inputs: Vec<ProductionBatchInputTrace>,
}

/// One physical consumption movement attributed to a produced output lot.
#[derive(Clone, Debug, PartialEq)]
pub struct ProductionBatchInputTrace {
    allocation_id: crate::StockAllocationId,
    movement_id: crate::StockMovementId,
    source_lot_id: crate::MaterialLotId,
    quantity: f64,
    unit_code: String,
}

impl ProductionBatchInputTrace {
    pub fn allocation_id(&self) -> &crate::StockAllocationId {
        &self.allocation_id
    }

    pub fn movement_id(&self) -> &crate::StockMovementId {
        &self.movement_id
    }

    pub fn source_lot_id(&self) -> &crate::MaterialLotId {
        &self.source_lot_id
    }

    pub fn quantity(&self) -> f64 {
        self.quantity
    }

    pub fn unit_code(&self) -> &str {
        &self.unit_code
    }
}

impl ProductionBatchOutputTrace {
    pub fn output_id(&self) -> &crate::ProductionOutputId {
        &self.output_id
    }

    pub fn lot_id(&self) -> &crate::MaterialLotId {
        &self.lot_id
    }

    pub fn quantity(&self) -> f64 {
        self.quantity
    }

    pub fn unit_code(&self) -> &str {
        &self.unit_code
    }

    pub fn source_lots(&self) -> &[crate::MaterialLotId] {
        &self.source_lots
    }

    pub fn inputs(&self) -> &[ProductionBatchInputTrace] {
        &self.inputs
    }
}

/// Complete set of domain registers required to close a production operation.
pub struct ProductionBatchContext<'a> {
    pub operation_id: &'a ProductionOperationId,
    pub operations: &'a ProductionOperationRegister,
    pub consumptions: &'a ProductionConsumptionRegister,
    pub inputs: &'a ProductionInputRegister,
    pub outputs: &'a ProductionOutputRegister,
    pub losses: &'a ProductionLossRegister,
    pub stock: &'a StockLedger,
    pub lots: &'a MaterialLotRegister,
}

impl ProductionBatchReport {
    pub fn new(context: ProductionBatchContext<'_>) -> Result<Self, ProductionBatchReportError> {
        let ProductionBatchContext {
            operation_id,
            operations,
            consumptions,
            inputs,
            outputs,
            losses,
            stock,
            lots,
        } = context;

        let status = operations
            .current_status(operation_id)
            .map_err(|_| ProductionBatchReportError::OperationNotCompleted)?;
        if status != ProductionOperationStatus::Completed {
            return Err(ProductionBatchReportError::OperationNotCompleted);
        }

        let completed_at = operations
            .events_for(operation_id)
            .map_err(|_| ProductionBatchReportError::OperationNotCompleted)?
            .into_iter()
            .rev()
            .find(|event| event.status() == ProductionOperationStatus::Completed)
            .map(|event| event.occurred_at())
            .ok_or(ProductionBatchReportError::OperationNotCompleted)?;

        let consumption_after_completion =
            consumptions
                .for_operation(operation_id)
                .iter()
                .any(|consumption| {
                    stock
                        .movements()
                        .iter()
                        .find(|movement| movement.id() == consumption.movement_id())
                        .is_some_and(|movement| movement.occurred_at() > completed_at)
                });
        let output_after_completion = outputs
            .outputs_for_operation(operation_id)
            .iter()
            .any(|output| output.produced_at() > completed_at);
        let loss_after_completion = losses
            .losses_for_operation(operation_id)
            .iter()
            .any(|loss| loss.occurred_at() > completed_at);

        if consumption_after_completion || output_after_completion || loss_after_completion {
            return Err(ProductionBatchReportError::ActivityAfterCompletion);
        }

        consumptions
            .validate_genealogy(inputs, outputs, losses)
            .map_err(ProductionBatchReportError::ConsumptionGenealogy)?;

        let yield_record =
            ProductionYield::calculate(operation_id, outputs, inputs, losses, stock, lots)
                .map_err(ProductionBatchReportError::Yield)?;

        let output_traces = outputs
            .outputs_for_operation(operation_id)
            .into_iter()
            .map(|output| ProductionBatchOutputTrace {
                output_id: output.id().clone(),
                lot_id: output.lot_id().clone(),
                quantity: output.quantity(),
                unit_code: output.unit_code().to_owned(),
                source_lots: inputs.source_lots_for_output(output.id(), stock),
                inputs: inputs
                    .links()
                    .iter()
                    .filter(|link| link.output_id() == output.id())
                    .map(|link| {
                        let movement = stock
                            .movements()
                            .iter()
                            .find(|movement| movement.id() == link.movement_id())
                            .expect("validated production input links resolve to stock movements");
                        let source_lot = lots
                            .lot(movement.lot_id())
                            .expect("validated production input links resolve to source lots");
                        ProductionBatchInputTrace {
                            allocation_id: link.allocation_id().clone(),
                            movement_id: link.movement_id().clone(),
                            source_lot_id: movement.lot_id().clone(),
                            quantity: link.quantity(),
                            unit_code: source_lot.unit_code().to_owned(),
                        }
                    })
                    .collect(),
            })
            .collect();

        Ok(Self {
            operation_id: operation_id.clone(),
            yield_record,
            outputs: output_traces,
        })
    }

    pub fn operation_id(&self) -> &ProductionOperationId {
        &self.operation_id
    }

    pub fn yield_record(&self) -> &ProductionYield {
        &self.yield_record
    }

    pub fn outputs(&self) -> &[ProductionBatchOutputTrace] {
        &self.outputs
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::*;

    struct Fixture {
        operation_id: ProductionOperationId,
        operations: ProductionOperationRegister,
        consumptions: ProductionConsumptionRegister,
        inputs: ProductionInputRegister,
        outputs: ProductionOutputRegister,
        losses: ProductionLossRegister,
        stock: StockLedger,
        lots: MaterialLotRegister,
    }

    fn completed_batch(output_at: i64, completed_at: i64) -> Fixture {
        let operation_id = ProductionOperationId::parse("OP-BATCH-1").unwrap();
        let operations = ProductionOperationRegister::new(
            vec![ProductionOperation::new(
                operation_id.clone(),
                "Substrate production",
                100,
                None,
                None,
            )
            .unwrap()],
            vec![
                ProductionOperationEvent::new(
                    ProductionOperationEventId::parse("OP-EVENT-START").unwrap(),
                    operation_id.clone(),
                    ProductionOperationStatus::Running,
                    110,
                    None,
                    None,
                )
                .unwrap(),
                ProductionOperationEvent::new(
                    ProductionOperationEventId::parse("OP-EVENT-COMPLETE").unwrap(),
                    operation_id.clone(),
                    ProductionOperationStatus::Completed,
                    completed_at,
                    None,
                    None,
                )
                .unwrap(),
            ],
        )
        .unwrap();

        let materials = MaterialRegister::new(vec![Material::new(
            "MAT-SUBSTRATE",
            "Production substrate",
            MaterialCategory::Substrate,
        )
        .unwrap()])
        .unwrap();
        let lots = MaterialLotRegister::new(
            vec![
                MaterialLot::new(
                    "LOT-INPUT",
                    "MAT-SUBSTRATE",
                    "INPUT-001",
                    90,
                    None,
                    20.0,
                    "kg",
                )
                .unwrap(),
                MaterialLot::new(
                    "LOT-OUTPUT",
                    "MAT-SUBSTRATE",
                    "OUTPUT-001",
                    output_at,
                    None,
                    4.0,
                    "kg",
                )
                .unwrap(),
            ],
            &materials,
        )
        .unwrap();
        let stock = StockLedger::new(
            vec![StockMovement::new(
                "MOVE-CONSUMED",
                "LOT-INPUT",
                StockMovementKind::Consumed,
                -5.0,
                130,
                None,
            )
            .unwrap()],
            &lots,
        )
        .unwrap();

        let reservation_id = StockReservationId::parse("RES-BATCH-1").unwrap();
        let reservations = StockReservationRegister::new_for_fulfillment(
            vec![StockReservationEvent::new(
                StockReservationEventId::parse("RES-EVENT-BATCH-1").unwrap(),
                reservation_id.clone(),
                MaterialLotId::parse("LOT-INPUT").unwrap(),
                StockReservationEventKind::Reserved,
                10.0,
                115,
            )
            .unwrap()],
            &lots,
            &stock,
        )
        .unwrap();
        let allocation_id = StockAllocationId::parse("ALLOC-BATCH-1").unwrap();
        let allocations = StockAllocationRegister::new(
            vec![StockAllocationEvent::new(
                StockAllocationEventId::parse("ALLOC-EVENT-BATCH-1").unwrap(),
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
        let movement_id = StockMovementId::parse("MOVE-CONSUMED").unwrap();
        let consumptions = ProductionConsumptionRegister::new(
            vec![ProductionConsumption::new(
                operation_id.clone(),
                allocation_id.clone(),
                movement_id.clone(),
            )],
            &allocations,
            &reservations,
            &stock,
        )
        .unwrap();

        let output_id = ProductionOutputId::parse("OUTPUT-BATCH-1").unwrap();
        let outputs = ProductionOutputRegister::new(
            vec![ProductionOutput::new(
                output_id.clone(),
                operation_id.clone(),
                MaterialLotId::parse("LOT-OUTPUT").unwrap(),
                4.0,
                "kg",
                output_at,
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
                4.0,
            )
            .unwrap()],
            &outputs,
            &allocations,
            &reservations,
            &stock,
            &lots,
        )
        .unwrap();
        let losses = ProductionLossRegister::new_with_consumptions(
            vec![ProductionLoss::new(
                "LOSS-BATCH-1",
                operation_id.clone(),
                allocation_id,
                movement_id,
                1.0,
                140,
                "Process evaporation",
            )
            .unwrap()],
            &outputs,
            &inputs,
            &allocations,
            &reservations,
            &stock,
            &consumptions,
        )
        .unwrap();

        Fixture {
            operation_id,
            operations,
            consumptions,
            inputs,
            outputs,
            losses,
            stock,
            lots,
        }
    }

    #[test]
    fn completed_batch_reconciles_consumption_output_loss_and_yield() {
        let fixture = completed_batch(150, 160);

        let report = ProductionBatchReport::new(ProductionBatchContext {
            operation_id: &fixture.operation_id,
            operations: &fixture.operations,
            consumptions: &fixture.consumptions,
            inputs: &fixture.inputs,
            outputs: &fixture.outputs,
            losses: &fixture.losses,
            stock: &fixture.stock,
            lots: &fixture.lots,
        })
        .unwrap();

        assert_eq!(report.yield_record().unit_code(), "kg");
        assert!((report.yield_record().input_quantity() - 5.0).abs() < f64::EPSILON);
        assert!((report.yield_record().output_quantity() - 4.0).abs() < f64::EPSILON);
        assert!((report.yield_record().loss_quantity() - 1.0).abs() < f64::EPSILON);
        assert!((report.yield_record().percentage() - 80.0).abs() < f64::EPSILON);

        let output = &report.outputs()[0];
        assert_eq!(output.output_id().as_str(), "OUTPUT-BATCH-1");
        assert_eq!(output.lot_id().as_str(), "LOT-OUTPUT");
        assert!((output.quantity() - 4.0).abs() < f64::EPSILON);
        assert_eq!(output.unit_code(), "kg");
        assert_eq!(
            output
                .source_lots()
                .iter()
                .map(MaterialLotId::as_str)
                .collect::<Vec<_>>(),
            vec!["LOT-INPUT"]
        );

        let input = &output.inputs()[0];
        assert_eq!(input.allocation_id().as_str(), "ALLOC-BATCH-1");
        assert_eq!(input.movement_id().as_str(), "MOVE-CONSUMED");
        assert_eq!(input.source_lot_id().as_str(), "LOT-INPUT");
        assert!((input.quantity() - 4.0).abs() < f64::EPSILON);
        assert_eq!(input.unit_code(), "kg");
    }

    #[test]
    fn completed_batch_rejects_output_recorded_after_completion() {
        let fixture = completed_batch(170, 160);

        let result = ProductionBatchReport::new(ProductionBatchContext {
            operation_id: &fixture.operation_id,
            operations: &fixture.operations,
            consumptions: &fixture.consumptions,
            inputs: &fixture.inputs,
            outputs: &fixture.outputs,
            losses: &fixture.losses,
            stock: &fixture.stock,
            lots: &fixture.lots,
        });

        assert_eq!(
            result,
            Err(ProductionBatchReportError::ActivityAfterCompletion)
        );
    }
}
