use cultureops_laboratory::{
    ProductionOperation, ProductionOperationError, ProductionOperationEvent,
    ProductionOperationEventId, ProductionOperationId, ProductionOperationRegister,
    ProductionOperationStatus,
};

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
fn lifecycle_derives_current_state_from_append_only_events() {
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
fn lifecycle_rejects_skipping_the_running_state() {
    assert_eq!(
        ProductionOperationRegister::new(
            vec![operation()],
            vec![event("EV-1", ProductionOperationStatus::Completed, 170)],
        ),
        Err(ProductionOperationError::InvalidTransition {
            from: ProductionOperationStatus::Planned,
            to: ProductionOperationStatus::Completed,
        })
    );
}

#[test]
fn lifecycle_rejects_unknown_operations() {
    let unknown = ProductionOperationEvent::new(
        ProductionOperationEventId::parse("EV-1").unwrap(),
        ProductionOperationId::parse("OP-MISSING").unwrap(),
        ProductionOperationStatus::Running,
        110,
        None,
        None,
    )
    .unwrap();

    assert_eq!(
        ProductionOperationRegister::new(vec![operation()], vec![unknown]),
        Err(ProductionOperationError::OperationNotFound(
            ProductionOperationId::parse("OP-MISSING").unwrap()
        ))
    );
}

#[test]
fn lifecycle_rejects_timestamp_regression() {
    assert_eq!(
        ProductionOperationRegister::new(
            vec![operation()],
            vec![
                event("EV-1", ProductionOperationStatus::Running, 130),
                event("EV-2", ProductionOperationStatus::Suspended, 120),
            ],
        ),
        Err(ProductionOperationError::TimestampRegression)
    );
}

#[test]
fn lifecycle_rejects_events_before_operation_creation() {
    assert_eq!(
        ProductionOperationRegister::new(
            vec![operation()],
            vec![event("EV-1", ProductionOperationStatus::Running, 99)],
        ),
        Err(ProductionOperationError::EventBeforeOperationCreation)
    );
}
