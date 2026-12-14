use cultureops_core::{
    ApplicationContext, ApplicationTransaction, LocalStorageScope, OrganizationId, RequestId,
    UserId,
};
use cultureops_green_tech::{
    AgronomicObservation, AgronomicObservationId, AgronomicObservationKind, CropCycle, CropCycleId,
    CultivationOperation, CultivationOperationId, CultivationOperationKind, CultivationPlot,
    CultivationPlotId, CultivationRegister,
};
use cultureops_storage_sqlite::SqliteLocalStore;
use std::sync::atomic::{AtomicU64, Ordering};

static NEXT_DATABASE: AtomicU64 = AtomicU64::new(0);

fn database_path() -> std::path::PathBuf {
    std::env::temp_dir().join(format!(
        "cultureops-cultivation-register-{}-{}.sqlite",
        std::process::id(),
        NEXT_DATABASE.fetch_add(1, Ordering::Relaxed)
    ))
}

fn scope(user: &str, organization: &str) -> LocalStorageScope {
    LocalStorageScope::from_context(&ApplicationContext::new(
        UserId::parse(user).unwrap(),
        OrganizationId::parse(organization).unwrap(),
        RequestId::parse("cultivation-store-test").unwrap(),
    ))
}

fn sample_register() -> CultivationRegister {
    let mut register = CultivationRegister::new();
    let plot_active = CultivationPlotId::parse("plot-active").unwrap();
    let plot_done = CultivationPlotId::parse("plot-done").unwrap();
    register
        .register_plot(CultivationPlot::new(plot_active.clone(), "Greenhouse A", 120.0).unwrap())
        .unwrap();
    register
        .register_plot(CultivationPlot::new(plot_done.clone(), "Field B", 240.0).unwrap())
        .unwrap();

    let active_id = CropCycleId::parse("cycle-active").unwrap();
    register
        .start_cycle(
            CropCycle::new(
                active_id.clone(),
                plot_active,
                "tomato",
                1_700_000_000,
                Some(1_700_100_000),
            )
            .unwrap(),
        )
        .unwrap();
    register
        .record_operation(
            &active_id,
            CultivationOperation::new(
                CultivationOperationId::parse("irrigation-1").unwrap(),
                1_700_010_000,
                CultivationOperationKind::Irrigation,
                Some(12.0),
                Some("L".to_owned()),
                Some("Morning irrigation".to_owned()),
            )
            .unwrap(),
        )
        .unwrap();
    register
        .record_observation(
            &active_id,
            AgronomicObservation::new(
                AgronomicObservationId::parse("observation-1").unwrap(),
                1_700_020_000,
                AgronomicObservationKind::PlantHealth,
                "leaf_condition",
                2.0,
                "score",
                Some("Healthy foliage".to_owned()),
            )
            .unwrap(),
        )
        .unwrap();

    let completed_id = CropCycleId::parse("cycle-completed").unwrap();
    register
        .start_cycle(
            CropCycle::new(
                completed_id.clone(),
                plot_done,
                "pepper",
                1_700_000_000,
                Some(1_700_200_000),
            )
            .unwrap(),
        )
        .unwrap();
    register
        .record_operation(
            &completed_id,
            CultivationOperation::new(
                CultivationOperationId::parse("fertilization-1").unwrap(),
                1_700_050_000,
                CultivationOperationKind::Fertilization,
                Some(2.5),
                Some("kg".to_owned()),
                None,
            )
            .unwrap(),
        )
        .unwrap();
    register
        .record_observation(
            &completed_id,
            AgronomicObservation::new(
                AgronomicObservationId::parse("observation-2").unwrap(),
                1_700_060_000,
                AgronomicObservationKind::Growth,
                "plant_height",
                34.5,
                "cm",
                None,
            )
            .unwrap(),
        )
        .unwrap();
    register
        .complete_cycle(
            &completed_id,
            CultivationOperationId::parse("harvest-1").unwrap(),
            1_700_150_000,
            42.0,
        )
        .unwrap();

    register
}

#[test]
fn cultivation_register_round_trips_and_remains_isolated_by_user_and_organization() {
    let path = database_path();
    let store = SqliteLocalStore::open(&path).unwrap();
    let expected = sample_register();
    let owner_scope = scope("cultivation-owner", "cultivation-org");

    let mut write = store.begin_local(&owner_scope).unwrap();
    write.save_cultivation_register(&expected).unwrap();
    write.commit().unwrap();

    let read = store.begin_local(&owner_scope).unwrap();
    let restored = read.load_cultivation_register().unwrap();
    read.commit().unwrap();

    let active_plot = CultivationPlotId::parse("plot-active").unwrap();
    let completed_plot = CultivationPlotId::parse("plot-done").unwrap();
    assert_eq!(restored.plot(&active_plot).unwrap().name(), "Greenhouse A");
    assert_eq!(
        restored
            .cycle(&CropCycleId::parse("cycle-active").unwrap())
            .unwrap()
            .operations()
            .len(),
        1
    );
    assert_eq!(
        restored
            .cycle(&CropCycleId::parse("cycle-active").unwrap())
            .unwrap()
            .observations()
            .len(),
        1
    );
    assert_eq!(
        restored
            .cycle(&CropCycleId::parse("cycle-completed").unwrap())
            .unwrap()
            .yield_kg(),
        Some(42.0)
    );
    assert_eq!(
        restored
            .production_summary_for_plot(&completed_plot)
            .unwrap()
            .total_harvest_kg(),
        42.0
    );
    assert_eq!(
        restored
            .production_summary_for_plot(&active_plot)
            .unwrap()
            .active_cycles(),
        1
    );

    let other_scope = scope("other-user", "cultivation-org");
    let other_read = store.begin_local(&other_scope).unwrap();
    assert_eq!(
        other_read
            .load_cultivation_register()
            .unwrap()
            .plots()
            .count(),
        0
    );
    other_read.commit().unwrap();

    drop(store);
    let _ = std::fs::remove_file(path);
}
