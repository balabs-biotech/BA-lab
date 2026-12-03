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

    fn event(
        id: &str,
        status: ProductionOperationStatus,
        at: i64,
    ) -> ProductionOperationEvent {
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

        assert_eq!(
            result,
            Err(ProductionOperationError::TimestampRegression)
        );
    }
}
