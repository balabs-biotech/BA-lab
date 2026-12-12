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

        consumptions
            .validate_genealogy(inputs, outputs, losses)
            .map_err(ProductionBatchReportError::ConsumptionGenealogy)?;

        let yield_record =
            ProductionYield::calculate(operation_id, outputs, inputs, losses, stock, lots)
                .map_err(ProductionBatchReportError::Yield)?;

        Ok(Self {
            operation_id: operation_id.clone(),
            yield_record,
        })
    }

    pub fn operation_id(&self) -> &ProductionOperationId {
        &self.operation_id
    }

    pub fn yield_record(&self) -> &ProductionYield {
        &self.yield_record
    }
}
