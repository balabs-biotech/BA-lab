use crate::{
    MaterialLotId, MaterialLotRegister, ProductionOperationId, ProductionOperationRegister,
    ProductionOutputId, StockAllocationId, StockAllocationRegister, StockConsumptionLink,
    StockFulfillmentRegister, StockLedger, StockMovementId,
};
use std::collections::{HashMap, HashSet};

/// One produced batch. Its inventory lot is recorded separately in the material
/// lot register; this record adds the production operation that created it.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ProductionOutputRecord {
    id: ProductionOutputId,
    operation_id: ProductionOperationId,
    lot_id: MaterialLotId,
    produced_at: i64,
}

impl ProductionOutputRecord {
    pub fn new(
        id: ProductionOutputId,
        operation_id: ProductionOperationId,
        lot_id: MaterialLotId,
        produced_at: i64,
    ) -> Self {
        Self {
            id,
            operation_id,
            lot_id,
            produced_at,
        }
    }

    pub fn id(&self) -> &ProductionOutputId {
        &self.id
    }

    pub fn operation_id(&self) -> &ProductionOperationId {
        &self.operation_id
    }

    pub fn lot_id(&self) -> &MaterialLotId {
        &self.lot_id
    }

    pub fn produced_at(&self) -> i64 {
        self.produced_at
    }
}

/// Connects a produced batch to one reservation allocation consumed by the
/// operation. Physical source lots are resolved through fulfillment links.
#[derive(Clone, Debug, Eq, Hash, PartialEq)]
pub struct ProductionInputLink {
    output_id: ProductionOutputId,
    allocation_id: StockAllocationId,
    quantity: f64,
}

impl ProductionInputLink {
    pub fn new(
        output_id: ProductionOutputId,
        allocation_id: StockAllocationId,
        quantity: f64,
    ) -> Result<Self, ProductionOutputError> {
        if !quantity.is_finite() || quantity <= 0.0 {
            return Err(ProductionOutputError::InvalidInputQuantity);
        }
        Ok(Self {
            output_id,
            allocation_id,
            quantity,
        })
    }

    pub fn output_id(&self) -> &ProductionOutputId {
        &self.output_id
    }

    pub fn allocation_id(&self) -> &StockAllocationId {
        &self.allocation_id
    }

    pub fn quantity(&self) -> f64 {
        self.quantity
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum ProductionOutputError {
    DuplicateOutputId,
    DuplicateOutputLot,
    DuplicateInputLink,
    OutputNotFound(ProductionOutputId),
    OperationNotFound(ProductionOperationId),
    OutputLotNotFound(MaterialLotId),
    OutputLotTimestampMismatch,
    OutputBeforeOperationCreation,
    AllocationNotFound(StockAllocationId),
    AllocationOperationMismatch,
    AllocationHasNoConsumption(StockAllocationId),
    InvalidInputQuantity,
    InputAttributionExceedsConsumption(StockAllocationId),
    InputConsumedAfterOutput,
}

/// Validated production outputs and their input-allocation genealogy.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ProductionOutputRegister {
    outputs: Vec<ProductionOutputRecord>,
    input_links: Vec<ProductionInputLink>,
    output_positions: HashMap<ProductionOutputId, usize>,
}

impl ProductionOutputRegister {
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        outputs: Vec<ProductionOutputRecord>,
        input_links: Vec<ProductionInputLink>,
        operations: &ProductionOperationRegister,
        lots: &MaterialLotRegister,
        allocations: &StockAllocationRegister,
        fulfillment: &StockFulfillmentRegister,
        stock: &StockLedger,
    ) -> Result<Self, ProductionOutputError> {
        let mut output_positions = HashMap::with_capacity(outputs.len());
        let mut output_lots = HashSet::with_capacity(outputs.len());

        for (position, output) in outputs.iter().enumerate() {
            if output_positions
                .insert(output.id.clone(), position)
                .is_some()
            {
                return Err(ProductionOutputError::DuplicateOutputId);
            }
            if !output_lots.insert(output.lot_id.clone()) {
                return Err(ProductionOutputError::DuplicateOutputLot);
            }

            let operation = operations.operation(&output.operation_id).map_err(|_| {
                ProductionOutputError::OperationNotFound(output.operation_id.clone())
            })?;
            if output.produced_at < operation.created_at() {
                return Err(ProductionOutputError::OutputBeforeOperationCreation);
            }

            let lot = lots
                .lot(&output.lot_id)
                .map_err(|_| ProductionOutputError::OutputLotNotFound(output.lot_id.clone()))?;
            if lot.received_at() != output.produced_at {
                return Err(ProductionOutputError::OutputLotTimestampMismatch);
            }
        }

        let mut unique_links = HashSet::with_capacity(input_links.len());
        let mut attributed_by_allocation: HashMap<StockAllocationId, f64> = HashMap::new();
        for link in &input_links {
            if !unique_links.insert(link.clone()) {
                return Err(ProductionOutputError::DuplicateInputLink);
            }

            let output = output_positions
                .get(&link.output_id)
                .map(|position| &outputs[*position])
                .ok_or_else(|| ProductionOutputError::OutputNotFound(link.output_id.clone()))?;

            let allocation = allocations
                .events()
                .iter()
                .find(|event| event.allocation_id() == &link.allocation_id)
                .ok_or_else(|| {
                    ProductionOutputError::AllocationNotFound(link.allocation_id.clone())
                })?;
            if allocation.operation_id() != &output.operation_id {
                return Err(ProductionOutputError::AllocationOperationMismatch);
            }

            let movement_ids: Vec<&StockMovementId> = fulfillment
                .links()
                .iter()
                .filter(|consumption| consumption.allocation_id() == &link.allocation_id)
                .map(StockConsumptionLink::movement_id)
                .collect();
            if movement_ids.is_empty() {
                return Err(ProductionOutputError::AllocationHasNoConsumption(
                    link.allocation_id.clone(),
                ));
            }

            let attributed = attributed_by_allocation
                .entry(link.allocation_id.clone())
                .or_insert(0.0);
            *attributed += link.quantity;
            if *attributed
                > fulfillment.consumed_quantity_for_allocation(&link.allocation_id) + f64::EPSILON
            {
                return Err(ProductionOutputError::InputAttributionExceedsConsumption(
                    link.allocation_id.clone(),
                ));
            }

            for movement_id in movement_ids {
                let movement = stock
                    .movements()
                    .iter()
                    .find(|movement| movement.id() == movement_id)
                    .expect("fulfillment register only contains validated movement references");
                if movement.occurred_at() > output.produced_at {
                    return Err(ProductionOutputError::InputConsumedAfterOutput);
                }
            }
        }

        Ok(Self {
            outputs,
            input_links,
            output_positions,
        })
    }

    pub fn outputs(&self) -> &[ProductionOutputRecord] {
        &self.outputs
    }

    pub fn input_links(&self) -> &[ProductionInputLink] {
        &self.input_links
    }

    pub fn output(
        &self,
        id: &ProductionOutputId,
    ) -> Result<&ProductionOutputRecord, ProductionOutputError> {
        self.output_positions
            .get(id)
            .map(|position| &self.outputs[*position])
            .ok_or_else(|| ProductionOutputError::OutputNotFound(id.clone()))
    }

    /// Returns distinct physical input lots consumed by the allocations linked
    /// to this output. Quantities remain in the stock ledger's original units.
    pub fn source_lots_for_output(
        &self,
        output_id: &ProductionOutputId,
        fulfillment: &StockFulfillmentRegister,
        stock: &StockLedger,
    ) -> Result<Vec<MaterialLotId>, ProductionOutputError> {
        self.output(output_id)?;
        let mut lot_ids = Vec::new();

        for input in self
            .input_links
            .iter()
            .filter(|link| &link.output_id == output_id)
        {
            for consumption in fulfillment
                .links()
                .iter()
                .filter(|link| link.allocation_id() == &input.allocation_id)
            {
                let movement = stock
                    .movements()
                    .iter()
                    .find(|movement| movement.id() == consumption.movement_id())
                    .expect("validated fulfillment links always resolve to stock movements");
                if !lot_ids.contains(movement.lot_id()) {
                    lot_ids.push(movement.lot_id().clone());
                }
            }
        }

        Ok(lot_ids)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::*;

    fn fixture() -> (
        ProductionOperationRegister,
        MaterialLotRegister,
        StockAllocationRegister,
        StockFulfillmentRegister,
        StockLedger,
    ) {
        let catalog = BiologicalCatalog::new(vec![], vec![]).unwrap();
        let materials = CultureRegister::new(
            catalog,
            vec![
                Material {
                    id: MaterialId::parse("MAT-IN").unwrap(),
                    name: "Grain".into(),
                    category: MaterialCategory::Substrate,
                },
                Material {
                    id: MaterialId::parse("MAT-OUT").unwrap(),
                    name: "Spawn".into(),
                    category: MaterialCategory::Spawn,
                },
            ],
            vec![],
        )
        .unwrap();
        let lots = MaterialLotRegister::new(
            vec![
                MaterialLot::new(
                    MaterialLotId::parse("LOT-IN").unwrap(),
                    MaterialId::parse("MAT-IN").unwrap(),
                    "SUP-1",
                    90,
                    None,
                    10.0,
                    "kg",
                )
                .unwrap(),
                MaterialLot::new(
                    MaterialLotId::parse("LOT-OUT-1").unwrap(),
                    MaterialId::parse("MAT-OUT").unwrap(),
                    "PROD-1",
                    140,
                    None,
                    2.0,
                    "kg",
                )
                .unwrap(),
                MaterialLot::new(
                    MaterialLotId::parse("LOT-OUT-2").unwrap(),
                    MaterialId::parse("MAT-OUT").unwrap(),
                    "PROD-2",
                    150,
                    None,
                    1.0,
                    "kg",
                )
                .unwrap(),
            ],
            &materials,
        )
        .unwrap();
        let operation = ProductionOperation::new(
            ProductionOperationId::parse("OP-1").unwrap(),
            "Production",
            100,
            None,
            None,
        )
        .unwrap();
        let operations = ProductionOperationRegister::new(vec![operation], vec![]).unwrap();
        let stock = StockLedger::new(
            vec![StockMovement::new(
                StockMovementId::parse("MOVE-IN").unwrap(),
                MaterialLotId::parse("LOT-IN").unwrap(),
                StockMovementKind::Consumed,
                -2.0,
                130,
                None,
            )
            .unwrap()],
            &lots,
        )
        .unwrap();
        let reservations = StockReservationRegister::new(
            vec![StockReservationEvent::new(
                StockReservationEventId::parse("RES-EV").unwrap(),
                StockReservationId::parse("RES-1").unwrap(),
                MaterialLotId::parse("LOT-IN").unwrap(),
                StockReservationEventKind::Reserved,
                4.0,
                110,
            )
            .unwrap()],
            &lots,
            &stock,
        )
        .unwrap();
        let allocations = StockAllocationRegister::new(
            vec![StockAllocationEvent::new(
                StockAllocationEventId::parse("ALLOC-EV").unwrap(),
                StockAllocationId::parse("ALLOC-1").unwrap(),
                StockReservationId::parse("RES-1").unwrap(),
                ProductionOperationId::parse("OP-1").unwrap(),
                StockAllocationEventKind::Allocated,
                4.0,
                120,
            )
            .unwrap()],
            &reservations,
        )
        .unwrap();
        let fulfillment = StockFulfillmentRegister::new(
            vec![StockConsumptionLink::new(
                StockAllocationId::parse("ALLOC-1").unwrap(),
                StockMovementId::parse("MOVE-IN").unwrap(),
            )],
            &lots,
            &stock,
            &reservations,
            &allocations,
        )
        .unwrap();

        (operations, lots, allocations, fulfillment, stock)
    }

    #[test]
    fn production_outputs_support_multiple_partial_batches_and_trace_input_lots() {
        let (operations, lots, allocations, fulfillment, stock) = fixture();
        let register = ProductionOutputRegister::new(
            vec![
                ProductionOutputRecord::new(
                    ProductionOutputId::parse("OUT-1").unwrap(),
                    ProductionOperationId::parse("OP-1").unwrap(),
                    MaterialLotId::parse("LOT-OUT-1").unwrap(),
                    140,
                ),
                ProductionOutputRecord::new(
                    ProductionOutputId::parse("OUT-2").unwrap(),
                    ProductionOperationId::parse("OP-1").unwrap(),
                    MaterialLotId::parse("LOT-OUT-2").unwrap(),
                    150,
                ),
            ],
            vec![
                ProductionInputLink::new(
                    ProductionOutputId::parse("OUT-1").unwrap(),
                    StockAllocationId::parse("ALLOC-1").unwrap(),
                    1.0,
                )
                .unwrap(),
                ProductionInputLink::new(
                    ProductionOutputId::parse("OUT-2").unwrap(),
                    StockAllocationId::parse("ALLOC-1").unwrap(),
                    1.0,
                )
                .unwrap(),
            ],
            &operations,
            &lots,
            &allocations,
            &fulfillment,
            &stock,
        )
        .unwrap();

        assert_eq!(register.outputs().len(), 2);
        assert_eq!(
            register
                .source_lots_for_output(
                    &ProductionOutputId::parse("OUT-1").unwrap(),
                    &fulfillment,
                    &stock
                )
                .unwrap(),
            vec![MaterialLotId::parse("LOT-IN").unwrap()]
        );
        assert_eq!(
            register
                .source_lots_for_output(
                    &ProductionOutputId::parse("OUT-2").unwrap(),
                    &fulfillment,
                    &stock
                )
                .unwrap(),
            vec![MaterialLotId::parse("LOT-IN").unwrap()]
        );
    }

    
    #[test]
    fn production_outputs_reject_input_attribution_above_actual_consumption() {
        let (operations, lots, allocations, fulfillment, stock) = fixture();
        let result = ProductionOutputRegister::new(
            vec![
                ProductionOutputRecord::new(
                    ProductionOutputId::parse("OUT-1").unwrap(),
                    ProductionOperationId::parse("OP-1").unwrap(),
                    MaterialLotId::parse("LOT-OUT-1").unwrap(),
                    140,
                ),
                ProductionOutputRecord::new(
                    ProductionOutputId::parse("OUT-2").unwrap(),
                    ProductionOperationId::parse("OP-1").unwrap(),
                    MaterialLotId::parse("LOT-OUT-2").unwrap(),
                    150,
                ),
            ],
            vec![
                ProductionInputLink::new(
                    ProductionOutputId::parse("OUT-1").unwrap(),
                    StockAllocationId::parse("ALLOC-1").unwrap(),
                    1.5,
                )
                .unwrap(),
                ProductionInputLink::new(
                    ProductionOutputId::parse("OUT-2").unwrap(),
                    StockAllocationId::parse("ALLOC-1").unwrap(),
                    1.0,
                )
                .unwrap(),
            ],
            &operations,
            &lots,
            &allocations,
            &fulfillment,
            &stock,
        );

        assert_eq!(
            result,
            Err(ProductionOutputError::InputAttributionExceedsConsumption(
                StockAllocationId::parse("ALLOC-1").unwrap()
            ))
        );
    }

    #[test]
    fn production_outputs_reject_unknown_allocations() {
        let (operations, lots, allocations, fulfillment, stock) = fixture();
        let result = ProductionOutputRegister::new(
            vec![ProductionOutputRecord::new(
                ProductionOutputId::parse("OUT-1").unwrap(),
                ProductionOperationId::parse("OP-1").unwrap(),
                MaterialLotId::parse("LOT-OUT-1").unwrap(),
                140,
            )],
            vec![ProductionInputLink::new(
                ProductionOutputId::parse("OUT-1").unwrap(),
                StockAllocationId::parse("ALLOC-MISSING").unwrap(),
                1.0,
            )
            .unwrap()],
            &operations,
            &lots,
            &allocations,
            &fulfillment,
            &stock,
        );

        assert_eq!(
            result,
            Err(ProductionOutputError::AllocationNotFound(
                StockAllocationId::parse("ALLOC-MISSING").unwrap()
            ))
        );
    }
}
