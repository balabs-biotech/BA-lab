use cultureops_laboratory::{
    Material, MaterialCategory, MaterialId, MaterialRegister, MaterialRegisterError,
};

fn material(id: &str, name: &str, category: MaterialCategory) -> Material {
    Material::new(id, name, category).unwrap()
}

#[test]
fn material_rejects_blank_identity_and_name() {
    assert_eq!(
        MaterialId::parse(" "),
        Err(MaterialRegisterError::InvalidIdentifier)
    );
    assert_eq!(
        Material::new("m1", " ", MaterialCategory::Reagent),
        Err(MaterialRegisterError::InvalidName)
    );
}

#[test]
fn material_register_rejects_duplicate_ids() {
    let result = MaterialRegister::new(vec![
        material("agar", "Agar", MaterialCategory::CultureMedium),
        material("agar", "Agar powder", MaterialCategory::Reagent),
    ]);
    assert_eq!(result, Err(MaterialRegisterError::DuplicateMaterialId));
}

#[test]
fn material_register_preserves_categories_and_lookup() {
    let register = MaterialRegister::new(vec![
        material("agar", "Agar", MaterialCategory::CultureMedium),
        material("glucose", "Glucose", MaterialCategory::Reagent),
    ])
    .unwrap();
    assert_eq!(register.materials().len(), 2);
    assert_eq!(
        register
            .material(&MaterialId::parse("agar").unwrap())
            .unwrap()
            .name(),
        "Agar"
    );
    assert_eq!(
        register
            .material(&MaterialId::parse("glucose").unwrap())
            .unwrap()
            .category(),
        MaterialCategory::Reagent
    );
    assert_eq!(
        register.material(&MaterialId::parse("missing").unwrap()),
        Err(MaterialRegisterError::MaterialNotFound)
    );
}
