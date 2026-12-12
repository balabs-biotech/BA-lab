use cultureops_laboratory::{
    Equipment, EquipmentId, EquipmentKind, EquipmentOperation, EquipmentOperationId,
    EquipmentOperationKind, EquipmentOperationRegister, EquipmentRegister,
    EquipmentRegisterError, EquipmentOperationRegisterError,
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

fn operation(\n    id: &str,\n    equipment_id: &str,\n    kind: EquipmentOperationKind,\n    at: i64,\n) -> EquipmentOperation {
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
        vec![operation(\n            "EV-1",\n            "EQ-MISSING",\n            EquipmentOperationKind::Calibration,\n            20,\n        )],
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
        vec![operation(\n            "EV-1",\n            "EQ-1",\n            EquipmentOperationKind::Cleaning,\n            9,\n        )],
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

    let history = register\n        .for_equipment(&EquipmentId::parse("EQ-1").unwrap())\n        .unwrap();
    assert_eq!(
        history\n            .iter()\n            .map(|event| event.id().as_str())\n            .collect::<Vec<_>>(),
        vec!["EV-1", "EV-2", "EV-3"]
    );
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
