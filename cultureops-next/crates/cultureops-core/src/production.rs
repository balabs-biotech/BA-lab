use crate::{ProductionOperationEventId, ProductionOperationId, StockAllocationRegister};
use std::collections::{HashMap, HashSet};

/// Current lifecycle state of a production operation.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ProductionOperationStatus {
    Planned,
    Running,
    Suspended,
    Completed,
    Cancelled,
}

/// Immutable identity and planning metadata for one production operation.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ProductionOperation {
    id: ProductionOperationId,
    title: String,
    created_at: i64,
    planned_start_at: Option<i64>,
    planned_end_at: Option<i64>,
}

impl ProductionOperation {
    pub fn new(
        id: ProductionOperationId,
        title: impl Into<String>,
        created_at: i64,
        planned_start_at: Option<i64>,
        planned_end_at: Option<i64>,
    ) -> Result<Self, ProductionOperationError> {
        let title = title.into();
        if title.trim().is_empty() {
            return Err(ProductionOperationError::InvalidTitle);
        }
        if matches!((planned_start_at, planned_end_at), (Some(start), Some(end)) if end < start) {
            return Err(ProductionOperationError::InvalidPlannedDateRange);
        }
        Ok(Self {
            id,
            title,
            created_at,
            planned_start_at,
            planned_end_at,
        })
    }

    pub fn id(&self) -> &ProductionOperationId {
        &self.id
    }

    pub fn title(&self) -> &str {
        &self.title
    }

    pub fn created_at(&self) -> i64 {
        self.created_at
    }

    pub fn planned_start_at(&self) -> Option<i64> {
        self.planned_start_at
    }

    pub fn planned_end_at(&self) -> Option<i64> {
        self.planned_end_at
    }
}

/// Append-only lifecycle event for a production operation.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ProductionOperationEvent {
    id: ProductionOperationEventId,
    operation_id: ProductionOperationId,
    status: ProductionOperationStatus,
    occurred_at: i64,
    actor_id: Option<String>,
    note: Option<String>,
}

impl ProductionOperationEvent {
    pub fn new(
        id: ProductionOperationEventId,
        operation_id: ProductionOperationId,
        status: ProductionOperationStatus,
        occurred_at: i64,
        actor_id: Option<String>,
        note: Option<String>,
    ) -> Result<Self, ProductionOperationError> {
        if actor_id
            .as_ref()
            .is_some_and(|value| value.trim().is_empty())
        {
            return Err(ProductionOperationError::InvalidActorIdentifier);
        }
        if note.as_ref().is_some_and(|value| value.trim().is_empty()) {
            return Err(ProductionOperationError::InvalidNote);
        }
        Ok(Self {
            id,
            operation_id,
            status,
            occurred_at,
            actor_id,
            note,
        })
    }

    pub fn id(&self) -> &ProductionOperationEventId {
        &self.id
    }

    pub fn operation_id(&self) -> &ProductionOperationId {
        &self.operation_id
    }

    pub fn status(&self) -> ProductionOperationStatus {
        self.status
    }

    pub fn occurred_at(&self) -> i64 {
        self.occurred_at
    }

    pub fn actor_id(&self) -> Option<&str> {
        self.actor_id.as_deref()
    }

    pub fn note(&self) -> Option<&str> {
        self.note.as_deref()
    }
}

/// Errors produced while validating production operation records and history.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum ProductionOperationError {
    InvalidTitle,
    InvalidPlannedDateRange,
    InvalidActorIdentifier,
    InvalidNote,
    DuplicateOperationId,
    DuplicateEventId,
    OperationNotFound(ProductionOperationId),
    EventBeforeOperationCreation,
    TimestampRegression,
    InvalidTransition {
        from: ProductionOperationStatus,
        to: ProductionOperationStatus,
    },
}

/// Validated production operations with append-only, ordered lifecycle history.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ProductionOperationRegister {
    operations: Vec<ProductionOperation>,
    events: Vec<ProductionOperationEvent>,
    operation_positions: HashMap<ProductionOperationId, usize>,
}

impl ProductionOperationRegister {
    pub fn new(
        operations: Vec<ProductionOperation>,
        events: Vec<ProductionOperationEvent>,
    ) -> Result<Self, ProductionOperationError> {
        let mut operation_positions = HashMap::with_capacity(operations.len());
        for (position, operation) in operations.iter().enumerate() {
            if operation_positions
                .insert(operation.id.clone(), position)
                .is_some()
            {
                return Err(ProductionOperationError::DuplicateOperationId);
            }
        }

        let mut event_ids = HashSet::with_capacity(events.len());
        let mut statuses: HashMap<ProductionOperationId, ProductionOperationStatus> =
            HashMap::new();
        let mut last_timestamps: HashMap<ProductionOperationId, i64> = HashMap::new();

        for event in &events {
            if !event_ids.insert(event.id.clone()) {
                return Err(ProductionOperationError::DuplicateEventId);
            }
            let Some(position) = operation_positions.get(&event.operation_id) else {
                return Err(ProductionOperationError::OperationNotFound(
                    event.operation_id.clone(),
                ));
            };
            let operation = &operations[*position];
            if event.occurred_at < operation.created_at {
                return Err(ProductionOperationError::EventBeforeOperationCreation);
            }
            if last_timestamps
                .get(&event.operation_id)
                .is_some_and(|previous| event.occurred_at < *previous)
            {
                return Err(ProductionOperationError::TimestampRegression);
            }

            let current = statuses
                .get(&event.operation_id)
                .copied()
                .unwrap_or(ProductionOperationStatus::Planned);
            if !Self::transition_allowed(current, event.status) {
                return Err(ProductionOperationError::InvalidTransition {
                    from: current,
                    to: event.status,
                });
            }
            statuses.insert(event.operation_id.clone(), event.status);
            last_timestamps.insert(event.operation_id.clone(), event.occurred_at);
        }

        Ok(Self {
            operations,
            events,
            operation_positions,
        })
    }

    pub fn operations(&self) -> &[ProductionOperation] {
        &self.operations
    }

    pub fn events(&self) -> &[ProductionOperationEvent] {
        &self.events
    }

    pub fn operation(
        &self,
        id: &ProductionOperationId,
    ) -> Result<&ProductionOperation, ProductionOperationError> {
        self.operation_positions
            .get(id)
            .map(|position| &self.operations[*position])
            .ok_or_else(|| ProductionOperationError::OperationNotFound(id.clone()))
    }

    pub fn current_status(
        &self,
        id: &ProductionOperationId,
    ) -> Result<ProductionOperationStatus, ProductionOperationError> {
        self.operation(id)?;
        Ok(self
            .events
            .iter()
            .rfind(|event| &event.operation_id == id)
            .map(|event| event.status)
            .unwrap_or(ProductionOperationStatus::Planned))
    }

    pub fn events_for(
        &self,
        id: &ProductionOperationId,
    ) -> Result<Vec<&ProductionOperationEvent>, ProductionOperationError> {
        self.operation(id)?;
        Ok(self
            .events
            .iter()
            .filter(|event| &event.operation_id == id)
            .collect())
    }

    /// Rejects stock allocations whose production operation has no domain record.
    pub fn validate_stock_allocations(
        &self,
        allocations: &StockAllocationRegister,
    ) -> Result<(), ProductionOperationError> {
        for event in allocations.events() {
            self.operation(event.operation_id())?;
        }
        Ok(())
    }

    fn transition_allowed(from: ProductionOperationStatus, to: ProductionOperationStatus) -> bool {
        matches!(
            (from, to),
            (
                ProductionOperationStatus::Planned,
                ProductionOperationStatus::Running
            ) | (
                ProductionOperationStatus::Planned,
                ProductionOperationStatus::Cancelled
            ) | (
                ProductionOperationStatus::Running,
                ProductionOperationStatus::Suspended
            ) | (
                ProductionOperationStatus::Running,
                ProductionOperationStatus::Completed
            ) | (
                ProductionOperationStatus::Running,
                ProductionOperationStatus::Cancelled
            ) | (
                ProductionOperationStatus::Suspended,
                ProductionOperationStatus::Running
            ) | (
                ProductionOperationStatus::Suspended,
                ProductionOperationStatus::Cancelled
            )
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn operation() -> ProductionOperation {
        ProductionOperation::new(
            ProductionOperationId::parse("OP-100").unwrap(),
            "Préparation du substrat",
            100,
            Some(120),
            Some(180),
        )
        .unwrap()
    }

    fn event(id: &str, status: ProductionOperationStatus, at: i64) -> ProductionOperationEvent {
        ProductionOperationEvent::new(
            ProductionOperationEventId::parse(id).unwrap(),
            ProductionOperationId::parse("OP-100").unwrap(),
            status,
            at,
            Some("operator-1".to_owned()),
            None,
        )
        .unwrap()
    }

    #[test]
    fn operation_lifecycle_derives_current_state_from_append_only_events() {
        let register = ProductionOperationRegister::new(
            vec![operation()],
            vec![
                event("EV-1", ProductionOperationStatus::Running, 110),
                event("EV-2", ProductionOperationStatus::Suspended, 130),
                event("EV-3", ProductionOperationStatus::Running, 140),
                event("EV-4", ProductionOperationStatus::Completed, 170),
            ],
        )
        .unwrap();

        assert_eq!(
            register.current_status(&ProductionOperationId::parse("OP-100").unwrap()),
            Ok(ProductionOperationStatus::Completed)
        );
        assert_eq!(register.events().len(), 4);
    }

    #[test]
    fn operation_lifecycle_rejects_skipping_the_running_state() {
        let result = ProductionOperationRegister::new(
            vec![operation()],
            vec![event("EV-1", ProductionOperationStatus::Completed, 170)],
        );

        assert_eq!(
            result,
            Err(ProductionOperationError::InvalidTransition {
                from: ProductionOperationStatus::Planned,
                to: ProductionOperationStatus::Completed,
            })
        );
    }

    #[test]
    fn operation_lifecycle_rejects_events_for_unknown_operations() {
        let mut unknown = event("EV-1", ProductionOperationStatus::Running, 110);
        unknown.operation_id = ProductionOperationId::parse("OP-MISSING").unwrap();

        let result = ProductionOperationRegister::new(vec![operation()], vec![unknown]);

        assert_eq!(
            result,
            Err(ProductionOperationError::OperationNotFound(
                ProductionOperationId::parse("OP-MISSING").unwrap()
            ))
        );
    }

    #[test]
    fn operation_lifecycle_rejects_timestamp_regression() {
        let result = ProductionOperationRegister::new(
            vec![operation()],
            vec![
                event("EV-1", ProductionOperationStatus::Running, 130),
                event("EV-2", ProductionOperationStatus::Suspended, 120),
            ],
        );

        assert_eq!(result, Err(ProductionOperationError::TimestampRegression));
    }
}
