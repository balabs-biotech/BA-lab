use cultureops_laboratory::{
    Equipment, EquipmentId, EquipmentKind, EquipmentOperation, EquipmentOperationId,
    EquipmentOperationKind, EquipmentOperationRegister, EquipmentOperationRegisterError,
    EquipmentRegister, EquipmentRegisterError, EquipmentServiceSchedule,
    EquipmentServiceScheduleId, EquipmentServiceScheduleRegister,
    EquipmentServiceScheduleRegisterError,
};

fn equipment(id: &str, commissioned_at: i64) -> Equipment {
    Equipment::new(
        EquipmentId::parse(id).unwrap(),
        "Incubateur principal",
        EquipmentKind::Incubator,
        commissioned_at,
    )
    .unwrap()
}

fn operation(
    id: &str,
    equipment_id: &str,
    kind: EquipmentOperationKind,
    at: i64,
) -> EquipmentOperation {
    EquipmentOperation::new(
        EquipmentOperationId::parse(id).unwrap(),
        EquipmentId::parse(equipment_id).unwrap(),
        kind,
        at,
        Some("operator-1".to_owned()),
        None,
    )
    .unwrap()
}

#[test]
fn equipment_register_rejects_duplicate_equipment_ids() {
    assert_eq!(
        EquipmentRegister::new(vec![equipment("EQ-1", 10), equipment("EQ-1", 20)]),
        Err(EquipmentRegisterError::DuplicateEquipmentId)
    );
}

#[test]
fn operation_register_rejects_unknown_equipment() {
    let equipment = EquipmentRegister::new(vec![equipment("EQ-1", 10)]).unwrap();
    let result = EquipmentOperationRegister::new(
        &equipment,
        vec![operation(
            "EV-1",
            "EQ-MISSING",
            EquipmentOperationKind::Calibration,
            20,
        )],
    );
    assert!(matches!(
        result,
        Err(EquipmentOperationRegisterError::EquipmentNotFound(_))
    ));
}

#[test]
fn operation_register_rejects_operations_before_commissioning() {
    let equipment = EquipmentRegister::new(vec![equipment("EQ-1", 10)]).unwrap();
    let result = EquipmentOperationRegister::new(
        &equipment,
        vec![operation(
            "EV-1",
            "EQ-1",
            EquipmentOperationKind::Cleaning,
            9,
        )],
    );
    assert_eq!(
        result,
        Err(EquipmentOperationRegisterError::OperationBeforeCommissioning)
    );
}

#[test]
fn equipment_history_is_chronological_and_keeps_equal_timestamp_order() {
    let equipment = EquipmentRegister::new(vec![equipment("EQ-1", 10)]).unwrap();
    let register = EquipmentOperationRegister::new(
        &equipment,
        vec![
            operation("EV-1", "EQ-1", EquipmentOperationKind::Cleaning, 20),
            operation("EV-2", "EQ-1", EquipmentOperationKind::Calibration, 20),
            operation("EV-3", "EQ-1", EquipmentOperationKind::Use, 30),
        ],
    )
    .unwrap();

    let history = register.for_equipment(&EquipmentId::parse("EQ-1").unwrap());
    assert_eq!(
        history
            .iter()
            .map(|event| event.id().as_str())
            .collect::<Vec<_>>(),
        vec!["EV-1", "EV-2", "EV-3"]
    );
}

#[test]
fn equipment_history_for_unregistered_id_is_empty() {
    let equipment = EquipmentRegister::new(vec![equipment("EQ-1", 10)]).unwrap();
    let register = EquipmentOperationRegister::new(&equipment, Vec::new()).unwrap();

    let history = register.for_equipment(&EquipmentId::parse("EQ-UNKNOWN").unwrap());
    assert!(history.is_empty());
}

#[test]
fn operation_register_rejects_timestamp_regression_for_one_equipment() {
    let equipment = EquipmentRegister::new(vec![equipment("EQ-1", 10)]).unwrap();
    let result = EquipmentOperationRegister::new(
        &equipment,
        vec![
            operation("EV-1", "EQ-1", EquipmentOperationKind::Use, 30),
            operation("EV-2", "EQ-1", EquipmentOperationKind::Cleaning, 29),
        ],
    );

    assert_eq!(
        result,
        Err(EquipmentOperationRegisterError::TimestampRegression)
    );
}

#[test]
fn equipment_operation_register_appends_valid_history_entries() {
    let equipment = EquipmentRegister::new(vec![equipment("EQ-1", 10)]).unwrap();
    let mut register = EquipmentOperationRegister::new(&equipment, Vec::new()).unwrap();

    register
        .append(
            &equipment,
            operation("EV-1", "EQ-1", EquipmentOperationKind::Cleaning, 20),
        )
        .unwrap();

    assert_eq!(register.operations().len(), 1);
    assert_eq!(register.operations()[0].id().as_str(), "EV-1");
}

#[test]
fn equipment_operation_register_rejects_invalid_append_without_mutation() {
    let equipment = EquipmentRegister::new(vec![equipment("EQ-1", 10)]).unwrap();
    let mut register = EquipmentOperationRegister::new(
        &equipment,
        vec![operation("EV-1", "EQ-1", EquipmentOperationKind::Use, 30)],
    )
    .unwrap();

    let result = register.append(
        &equipment,
        operation("EV-2", "EQ-1", EquipmentOperationKind::Cleaning, 29),
    );

    assert_eq!(
        result,
        Err(EquipmentOperationRegisterError::TimestampRegression)
    );
    assert_eq!(register.operations().len(), 1);
    assert_eq!(register.operations()[0].id().as_str(), "EV-1");
}

#[test]
fn operation_register_rejects_duplicate_operation_ids() {
    let equipment = EquipmentRegister::new(vec![equipment("EQ-1", 10)]).unwrap();
    assert_eq!(
        EquipmentOperationRegister::new(
            &equipment,
            vec![
                operation("EV-1", "EQ-1", EquipmentOperationKind::Use, 20),
                operation("EV-1", "EQ-1", EquipmentOperationKind::Cleaning, 30),
            ],
        ),
        Err(EquipmentOperationRegisterError::DuplicateOperationId)
    );
}

#[test]
fn equipment_operation_register_rejects_duplicate_append_without_mutation() {
    let equipment = EquipmentRegister::new(vec![equipment("EQ-1", 10)]).unwrap();
    let mut register = EquipmentOperationRegister::new(
        &equipment,
        vec![operation("EV-1", "EQ-1", EquipmentOperationKind::Use, 20)],
    )
    .unwrap();

    let result = register.append(
        &equipment,
        operation("EV-1", "EQ-1", EquipmentOperationKind::Cleaning, 30),
    );

    assert_eq!(
        result,
        Err(EquipmentOperationRegisterError::DuplicateOperationId)
    );
    assert_eq!(register.operations().len(), 1);
    assert_eq!(register.operations()[0].kind(), EquipmentOperationKind::Use);
}

#[test]
fn equipment_operation_register_rejects_unknown_equipment_append_without_mutation() {
    let equipment = EquipmentRegister::new(vec![equipment("EQ-1", 10)]).unwrap();
    let mut register = EquipmentOperationRegister::new(&equipment, Vec::new()).unwrap();

    let result = register.append(
        &equipment,
        operation("EV-1", "EQ-MISSING", EquipmentOperationKind::Inspection, 20),
    );

    assert!(matches!(
        result,
        Err(EquipmentOperationRegisterError::EquipmentNotFound(_))
    ));
    assert!(register.operations().is_empty());
}

#[test]
fn service_schedule_reports_due_at_its_configured_timestamp() {
    let equipment = EquipmentRegister::new(vec![equipment("EQ-1", 10)]).unwrap();
    let schedule = EquipmentServiceSchedule::new(
        EquipmentServiceScheduleId::parse("SVC-1").unwrap(),
        EquipmentId::parse("EQ-1").unwrap(),
        EquipmentOperationKind::Calibration,
        100,
    )
    .unwrap();
    let register = EquipmentServiceScheduleRegister::new(&equipment, vec![schedule]).unwrap();

    assert!(register.due_at(99).is_empty());
    assert_eq!(register.due_at(100).len(), 1);
    assert_eq!(register.due_at(120).len(), 1);
}

#[test]
fn service_schedule_rejects_unknown_equipment() {
    let equipment = EquipmentRegister::new(vec![equipment("EQ-1", 10)]).unwrap();
    let schedule = EquipmentServiceSchedule::new(
        EquipmentServiceScheduleId::parse("SVC-1").unwrap(),
        EquipmentId::parse("EQ-MISSING").unwrap(),
        EquipmentOperationKind::Maintenance,
        100,
    )
    .unwrap();

    assert!(matches!(
        EquipmentServiceScheduleRegister::new(&equipment, vec![schedule]),
        Err(EquipmentServiceScheduleRegisterError::EquipmentNotFound(_))
    ));
}

#[test]
fn service_schedule_rejects_non_service_operation_kinds() {
    assert_eq!(
        EquipmentServiceSchedule::new(
            EquipmentServiceScheduleId::parse("SVC-1").unwrap(),
            EquipmentId::parse("EQ-1").unwrap(),
            EquipmentOperationKind::Use,
            100,
        ),
        Err(EquipmentServiceScheduleRegisterError::InvalidServiceKind)
    );
}


#[test]
fn due_service_is_cleared_by_a_matching_recorded_operation() {
    let equipment = EquipmentRegister::new(vec![equipment("EQ-1", 10)]).unwrap();
    let schedule = EquipmentServiceSchedule::new(
        EquipmentServiceScheduleId::parse("SVC-1").unwrap(),
        EquipmentId::parse("EQ-1").unwrap(),
        EquipmentOperationKind::Calibration,
        100,
    )
    .unwrap();
    let schedules = EquipmentServiceScheduleRegister::new(&equipment, vec![schedule]).unwrap();
    let operations = EquipmentOperationRegister::new(
        &equipment,
        vec![operation(
            "EV-1",
            "EQ-1",
            EquipmentOperationKind::Calibration,
            110,
        )],
    )
    .unwrap();

    assert!(schedules
        .outstanding_at(120, operations.operations())
        .is_empty());
}

#[test]
fn due_service_remains_outstanding_without_a_matching_operation() {
    let equipment = EquipmentRegister::new(vec![equipment("EQ-1", 10)]).unwrap();
    let schedule = EquipmentServiceSchedule::new(
        EquipmentServiceScheduleId::parse("SVC-1").unwrap(),
        EquipmentId::parse("EQ-1").unwrap(),
        EquipmentOperationKind::Calibration,
        100,
    )
    .unwrap();
    let schedules = EquipmentServiceScheduleRegister::new(&equipment, vec![schedule]).unwrap();
    let operations = EquipmentOperationRegister::new(
        &equipment,
        vec![operation(
            "EV-1",
            "EQ-1",
            EquipmentOperationKind::Cleaning,
            110,
        )],
    )
    .unwrap();

    assert_eq!(
        schedules.outstanding_at(120, operations.operations()).len(),
        1
    );
}


#[test]
fn service_schedule_register_rejects_duplicate_schedule_ids() {
    let equipment = EquipmentRegister::new(vec![equipment("EQ-1", 10)]).unwrap();
    let first = EquipmentServiceSchedule::new(
        EquipmentServiceScheduleId::parse("SVC-1").unwrap(),
        EquipmentId::parse("EQ-1").unwrap(),
        EquipmentOperationKind::Calibration,
        100,
    )
    .unwrap();
    let second = EquipmentServiceSchedule::new(
        EquipmentServiceScheduleId::parse("SVC-1").unwrap(),
        EquipmentId::parse("EQ-1").unwrap(),
        EquipmentOperationKind::Maintenance,
        120,
    )
    .unwrap();

    assert_eq!(
        EquipmentServiceScheduleRegister::new(&equipment, vec![first, second]),
        Err(EquipmentServiceScheduleRegisterError::DuplicateScheduleId)
    );
}

#[test]
fn service_schedule_register_rejects_deadline_before_commissioning() {
    let equipment = EquipmentRegister::new(vec![equipment("EQ-1", 10)]).unwrap();
    let schedule = EquipmentServiceSchedule::new(
        EquipmentServiceScheduleId::parse("SVC-1").unwrap(),
        EquipmentId::parse("EQ-1").unwrap(),
        EquipmentOperationKind::Maintenance,
        9,
    )
    .unwrap();

    assert_eq!(
        EquipmentServiceScheduleRegister::new(&equipment, vec![schedule]),
        Err(EquipmentServiceScheduleRegisterError::DueBeforeCommissioning)
    );
}

#[test]
fn service_schedule_is_not_cleared_by_an_operation_before_its_deadline() {
    let equipment = EquipmentRegister::new(vec![equipment("EQ-1", 10)]).unwrap();
    let schedule = EquipmentServiceSchedule::new(
        EquipmentServiceScheduleId::parse("SVC-1").unwrap(),
        EquipmentId::parse("EQ-1").unwrap(),
        EquipmentOperationKind::Calibration,
        100,
    )
    .unwrap();
    let schedules = EquipmentServiceScheduleRegister::new(&equipment, vec![schedule]).unwrap();
    let operations = EquipmentOperationRegister::new(
        &equipment,
        vec![operation(
            "EV-1",
            "EQ-1",
            EquipmentOperationKind::Calibration,
            90,
        )],
    )
    .unwrap();

    assert_eq!(
        schedules
            .outstanding_at(120, operations.operations())
            .len(),
        1
    );
}


#[test]
fn service_schedule_register_appends_a_valid_deadline() {
    let equipment = EquipmentRegister::new(vec![equipment("EQ-1", 10)]).unwrap();
    let mut schedules = EquipmentServiceScheduleRegister::new(&equipment, Vec::new()).unwrap();
    let schedule = EquipmentServiceSchedule::new(
        EquipmentServiceScheduleId::parse("SVC-1").unwrap(),
        EquipmentId::parse("EQ-1").unwrap(),
        EquipmentOperationKind::Calibration,
        100,
    )
    .unwrap();

    schedules.append(&equipment, schedule).unwrap();

    assert_eq!(schedules.schedules().len(), 1);
    assert_eq!(schedules.schedules()[0].id().as_str(), "SVC-1");
}

#[test]
fn service_schedule_register_rejects_duplicate_append_without_mutation() {
    let equipment = EquipmentRegister::new(vec![equipment("EQ-1", 10)]).unwrap();
    let existing = EquipmentServiceSchedule::new(
        EquipmentServiceScheduleId::parse("SVC-1").unwrap(),
        EquipmentId::parse("EQ-1").unwrap(),
        EquipmentOperationKind::Calibration,
        100,
    )
    .unwrap();
    let mut schedules = EquipmentServiceScheduleRegister::new(&equipment, vec![existing]).unwrap();
    let duplicate = EquipmentServiceSchedule::new(
        EquipmentServiceScheduleId::parse("SVC-1").unwrap(),
        EquipmentId::parse("EQ-1").unwrap(),
        EquipmentOperationKind::Maintenance,
        120,
    )
    .unwrap();

    assert_eq!(
        schedules.append(&equipment, duplicate),
        Err(EquipmentServiceScheduleRegisterError::DuplicateScheduleId)
    );
    assert_eq!(schedules.schedules().len(), 1);
    assert_eq!(
        schedules.schedules()[0].kind(),
        EquipmentOperationKind::Calibration
    );
}

#[test]
fn service_schedule_register_rejects_unknown_equipment_append_without_mutation() {
    let equipment = EquipmentRegister::new(vec![equipment("EQ-1", 10)]).unwrap();
    let mut schedules = EquipmentServiceScheduleRegister::new(&equipment, Vec::new()).unwrap();
    let schedule = EquipmentServiceSchedule::new(
        EquipmentServiceScheduleId::parse("SVC-1").unwrap(),
        EquipmentId::parse("EQ-MISSING").unwrap(),
        EquipmentOperationKind::Maintenance,
        100,
    )
    .unwrap();

    assert!(matches!(
        schedules.append(&equipment, schedule),
        Err(EquipmentServiceScheduleRegisterError::EquipmentNotFound(_))
    ));
    assert!(schedules.schedules().is_empty());
}


#[test]
fn outstanding_service_deadlines_are_ordered_by_due_date() {
    let equipment =
        EquipmentRegister::new(vec![equipment("EQ-1", 10), equipment("EQ-2", 10)]).unwrap();
    let first = EquipmentServiceSchedule::new(
        EquipmentServiceScheduleId::parse("SVC-LATE").unwrap(),
        EquipmentId::parse("EQ-1").unwrap(),
        EquipmentOperationKind::Calibration,
        150,
    )
    .unwrap();
    let second = EquipmentServiceSchedule::new(
        EquipmentServiceScheduleId::parse("SVC-EARLY").unwrap(),
        EquipmentId::parse("EQ-2").unwrap(),
        EquipmentOperationKind::Maintenance,
        100,
    )
    .unwrap();
    let schedules = EquipmentServiceScheduleRegister::new(&equipment, vec![first, second]).unwrap();

    let outstanding = schedules.outstanding_at(200, &[]);

    assert_eq!(
        outstanding
            .iter()
            .map(|schedule| schedule.id().as_str())
            .collect::<Vec<_>>(),
        vec!["SVC-EARLY", "SVC-LATE"]
    );
}

#[test]
fn service_operation_for_another_equipment_does_not_clear_deadline() {
    let equipment =
        EquipmentRegister::new(vec![equipment("EQ-1", 10), equipment("EQ-2", 10)]).unwrap();
    let schedule = EquipmentServiceSchedule::new(
        EquipmentServiceScheduleId::parse("SVC-1").unwrap(),
        EquipmentId::parse("EQ-1").unwrap(),
        EquipmentOperationKind::Calibration,
        100,
    )
    .unwrap();
    let schedules = EquipmentServiceScheduleRegister::new(&equipment, vec![schedule]).unwrap();
    let operations = EquipmentOperationRegister::new(
        &equipment,
        vec![operation(
            "EV-1",
            "EQ-2",
            EquipmentOperationKind::Calibration,
            110,
        )],
    )
    .unwrap();

    assert_eq!(
        schedules
            .outstanding_at(120, operations.operations())
            .len(),
        1
    );
}

#[test]
fn latest_equipment_operation_returns_the_last_recorded_event() {
    let equipment = EquipmentRegister::new(vec![equipment("EQ-1", 10)]).unwrap();
    let register = EquipmentOperationRegister::new(
        &equipment,
        vec![
            operation("EV-1", "EQ-1", EquipmentOperationKind::Cleaning, 20),
            operation("EV-2", "EQ-1", EquipmentOperationKind::Use, 30),
            operation("EV-3", "EQ-1", EquipmentOperationKind::Inspection, 30),
        ],
    )
    .unwrap();

    let latest = register
        .latest_for_equipment(&EquipmentId::parse("EQ-1").unwrap())
        .unwrap();

    assert_eq!(latest.id().as_str(), "EV-3");
}

#[test]
fn latest_service_operation_ignores_later_non_service_events() {
    let equipment = EquipmentRegister::new(vec![equipment("EQ-1", 10)]).unwrap();
    let register = EquipmentOperationRegister::new(
        &equipment,
        vec![
            operation("EV-1", "EQ-1", EquipmentOperationKind::Calibration, 20),
            operation("EV-2", "EQ-1", EquipmentOperationKind::Use, 30),
            operation("EV-3", "EQ-1", EquipmentOperationKind::Maintenance, 40),
            operation("EV-4", "EQ-1", EquipmentOperationKind::Cleaning, 50),
        ],
    )
    .unwrap();

    let latest_service = register
        .latest_service_for_equipment(&EquipmentId::parse("EQ-1").unwrap())
        .unwrap();

    assert_eq!(latest_service.id().as_str(), "EV-3");
}

#[test]
fn latest_equipment_operation_is_none_when_history_is_empty() {
    let equipment = EquipmentRegister::new(vec![equipment("EQ-1", 10)]).unwrap();
    let register = EquipmentOperationRegister::new(&equipment, Vec::new()).unwrap();

    assert!(register
        .latest_for_equipment(&EquipmentId::parse("EQ-1").unwrap())
        .is_none());
}

#[test]
fn equipment_register_appends_a_new_equipment_item() {
    let mut register = EquipmentRegister::new(vec![equipment("EQ-1", 10)]).unwrap();

    register.append(equipment("EQ-2", 20)).unwrap();

    assert_eq!(register.equipment().len(), 2);
    assert_eq!(
        register
            .get(&EquipmentId::parse("EQ-2").unwrap())
            .unwrap()
            .name(),
        "Incubateur principal"
    );
}

#[test]
fn equipment_register_rejects_duplicate_append_without_mutation() {
    let mut register = EquipmentRegister::new(vec![equipment("EQ-1", 10)]).unwrap();

    assert_eq!(
        register.append(equipment("EQ-1", 20)),
        Err(EquipmentRegisterError::DuplicateEquipmentId)
    );
    assert_eq!(register.equipment().len(), 1);
    assert_eq!(register.equipment()[0].commissioned_at(), 10);
}


#[test]
fn equipment_operational_report_combines_latest_activity_and_outstanding_service() {
    let equipment =
        EquipmentRegister::new(vec![equipment("EQ-1", 10), equipment("EQ-2", 10)]).unwrap();
    let operations = EquipmentOperationRegister::new(
        &equipment,
        vec![
            operation("EV-1", "EQ-1", EquipmentOperationKind::Calibration, 20),
            operation("EV-2", "EQ-1", EquipmentOperationKind::Use, 30),
            operation("EV-3", "EQ-2", EquipmentOperationKind::Cleaning, 25),
        ],
    )
    .unwrap();
    let schedules = EquipmentServiceScheduleRegister::new(
        &equipment,
        vec![EquipmentServiceSchedule::new(
            EquipmentServiceScheduleId::parse("SVC-1").unwrap(),
            EquipmentId::parse("EQ-1").unwrap(),
            EquipmentOperationKind::Maintenance,
            28,
        )
        .unwrap()],
    )
    .unwrap();

    let reports = equipment.operational_reports(&operations, &schedules, 35);

    assert_eq!(reports.len(), 2);
    assert_eq!(reports[0].equipment().id().as_str(), "EQ-1");
    assert_eq!(reports[0].latest_operation().unwrap().id().as_str(), "EV-2");
    assert_eq!(reports[0].latest_service().unwrap().id().as_str(), "EV-1");
    assert_eq!(reports[0].outstanding_schedules().len(), 1);
    assert_eq!(reports[1].equipment().id().as_str(), "EQ-2");
    assert_eq!(reports[1].latest_operation().unwrap().id().as_str(), "EV-3");
    assert!(reports[1].latest_service().is_none());
    assert!(reports[1].outstanding_schedules().is_empty());
}

#[test]
fn equipment_operational_report_excludes_service_deadlines_not_yet_due() {
    let equipment = EquipmentRegister::new(vec![equipment("EQ-1", 10)]).unwrap();
    let operations = EquipmentOperationRegister::new(&equipment, Vec::new()).unwrap();
    let schedules = EquipmentServiceScheduleRegister::new(
        &equipment,
        vec![EquipmentServiceSchedule::new(
            EquipmentServiceScheduleId::parse("SVC-1").unwrap(),
            EquipmentId::parse("EQ-1").unwrap(),
            EquipmentOperationKind::Calibration,
            100,
        )
        .unwrap()],
    )
    .unwrap();

    let reports = equipment.operational_reports(&operations, &schedules, 99);

    assert_eq!(reports[0].outstanding_schedules().len(), 0);
}

#[test]
fn equipment_operational_report_ignores_operations_after_snapshot_timestamp() {
    let equipment = EquipmentRegister::new(vec![equipment("EQ-1", 10)]).unwrap();
    let operations = EquipmentOperationRegister::new(
        &equipment,
        vec![
            operation("EV-1", "EQ-1", EquipmentOperationKind::Calibration, 20),
            operation("EV-2", "EQ-1", EquipmentOperationKind::Use, 30),
            operation("EV-3", "EQ-1", EquipmentOperationKind::Maintenance, 40),
        ],
    )
    .unwrap();
    let schedules = EquipmentServiceScheduleRegister::new(&equipment, Vec::new()).unwrap();

    let reports = equipment.operational_reports(&operations, &schedules, 25);

    assert_eq!(reports[0].latest_operation().unwrap().id().as_str(), "EV-1");
    assert_eq!(reports[0].latest_service().unwrap().id().as_str(), "EV-1");
}
