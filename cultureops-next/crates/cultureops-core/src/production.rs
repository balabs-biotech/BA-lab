pub use cultureops_laboratory::{
    ProductionOperation, ProductionOperationError, ProductionOperationEvent,
    ProductionOperationEventId, ProductionOperationId, ProductionOperationStatus,
};

use crate::StockAllocationRegister;

/// Compatibility façade for the Laboratory-owned production lifecycle.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ProductionOperationRegister {
    inner: cultureops_laboratory::ProductionOperationRegister,
}

impl ProductionOperationRegister {
    pub fn new(
        operations: Vec<ProductionOperation>,
        events: Vec<ProductionOperationEvent>,
    ) -> Result<Self, ProductionOperationError> {
        Ok(Self {
            inner: cultureops_laboratory::ProductionOperationRegister::new(operations, events)?,
        })
    }

    pub fn operations(&self) -> &[ProductionOperation] {
        self.inner.operations()
    }

    pub fn events(&self) -> &[ProductionOperationEvent] {
        self.inner.events()
    }

    pub fn operation(
        &self,
        id: &ProductionOperationId,
    ) -> Result<&ProductionOperation, ProductionOperationError> {
        self.inner.operation(id)
    }

    pub fn current_status(
        &self,
        id: &ProductionOperationId,
    ) -> Result<ProductionOperationStatus, ProductionOperationError> {
        self.inner.current_status(id)
    }

    pub fn events_for(
        &self,
        id: &ProductionOperationId,
    ) -> Result<Vec<&ProductionOperationEvent>, ProductionOperationError> {
        self.inner.events_for(id)
    }

    /// Cross-checks stock allocation references at the Core integration boundary.
    pub fn validate_stock_allocations(
        &self,
        allocations: &StockAllocationRegister,
    ) -> Result<(), ProductionOperationError> {
        for event in allocations.events() {
            self.inner.operation(event.operation_id())?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn compatibility_facade_preserves_laboratory_lifecycle_api() {
        let operation = ProductionOperation::new(
            ProductionOperationId::parse("OP-COMPAT").unwrap(),
            "Compatibility test",
            10,
            None,
            None,
        )
        .unwrap();
        let event = ProductionOperationEvent::new(
            ProductionOperationEventId::parse("EV-COMPAT").unwrap(),
            ProductionOperationId::parse("OP-COMPAT").unwrap(),
            ProductionOperationStatus::Running,
            11,
            None,
            None,
        )
        .unwrap();
        let register = ProductionOperationRegister::new(vec![operation], vec![event]).unwrap();

        assert_eq!(
            register
                .current_status(&ProductionOperationId::parse("OP-COMPAT").unwrap())
                .unwrap(),
            ProductionOperationStatus::Running
        );
        assert_eq!(register.events().len(), 1);
    }
}
