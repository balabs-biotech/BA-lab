use cultureops_laboratory::{
    Material, MaterialCategory, MaterialId, MaterialLot, MaterialLotId, MaterialLotRegister,
    MaterialLotRegisterError, MaterialRegister,
};

fn materials() -> MaterialRegister {
    MaterialRegister::new(vec![
        Material::new("agar", "Agar", MaterialCategory::CultureMedium).unwrap(),
        Material::new("glucose", "Glucose", MaterialCategory::Reagent).unwrap(),
    ])
    .unwrap()
}

fn lot(id: &str, material: &str, code: &str, quantity: f64) -> MaterialLot {
    MaterialLot::new(id, material, code, 100, Some(500), quantity, "kg").unwrap()
}

#[test]
fn material_lot_preserves_receipt_and_inventory_metadata() {
    let lot = lot("lot-1", "agar", "SUP-2026-001", 2.5);
    assert_eq!(lot.id().as_str(), "lot-1");
    assert_eq!(lot.material_id().as_str(), "agar");
    assert_eq!(lot.lot_code(), "SUP-2026-001");
    assert_eq!(lot.received_at(), 100);
    assert_eq!(lot.expires_at(), Some(500));
    assert_eq!(lot.quantity(), 2.5);
    assert_eq!(lot.unit_code(), "kg");
}

#[test]
fn material_lot_rejects_invalid_identity_code_quantity_unit_and_dates() {
    assert_eq!(
        MaterialLotId::parse(" "),
        Err(MaterialLotRegisterError::InvalidIdentifier)
    );
    assert_eq!(
        MaterialLot::new("lot-1", "agar", " ", 100, None, 1.0, "kg"),
        Err(MaterialLotRegisterError::InvalidLotCode)
    );
    assert_eq!(
        MaterialLot::new("lot-1", "agar", "B-1", 100, None, 0.0, "kg"),
        Err(MaterialLotRegisterError::InvalidQuantity)
    );
    assert_eq!(
        MaterialLot::new("lot-1", "agar", "B-1", 100, None, f64::INFINITY, "kg"),
        Err(MaterialLotRegisterError::InvalidQuantity)
    );
    assert_eq!(
        MaterialLot::new("lot-1", "agar", "B-1", 100, None, 1.0, " "),
        Err(MaterialLotRegisterError::InvalidUnit)
    );
    assert_eq!(
        MaterialLot::new("lot-1", "agar", "B-1", 100, Some(99), 1.0, "kg"),
        Err(MaterialLotRegisterError::ExpiryBeforeReceipt)
    );
}

#[test]
fn material_lot_register_requires_catalogued_material_and_unique_ids() {
    let catalog = materials();
    assert_eq!(
        MaterialLotRegister::new(vec![lot("lot-1", "missing", "B-1", 1.0)], &catalog),
        Err(MaterialLotRegisterError::MaterialNotFound)
    );

    assert_eq!(
        MaterialLotRegister::new(
            vec![
                lot("lot-1", "agar", "B-1", 1.0),
                lot("lot-1", "glucose", "B-2", 2.0),
            ],
            &catalog,
        ),
        Err(MaterialLotRegisterError::DuplicateLotId)
    );
}

#[test]
fn material_lot_register_looks_up_lots_by_id() {
    let register = MaterialLotRegister::new(
        vec![lot("lot-1", "agar", "B-1", 1.0)],
        &materials(),
    )
    .unwrap();
    assert_eq!(
        register
            .lot(&MaterialLotId::parse("lot-1").unwrap())
            .unwrap()
            .lot_code(),
        "B-1"
    );
    assert_eq!(
        register.lot(&MaterialLotId::parse("missing").unwrap()),
        Err(MaterialLotRegisterError::LotNotFound)
    );
    let _ = MaterialId::parse("agar").unwrap();
}
