use cultureops_core::{
    ApplicationContext, ApplicationTransaction, LocalStorageScope, OrganizationId, RequestId,
    UserId,
};
use cultureops_green_tech::{
    EnvironmentalLocationId, EnvironmentalSensor, EnvironmentalSensorRegister, EnvironmentalSite,
    EnvironmentalSiteRegister, EnvironmentalTelemetry, EnvironmentalTelemetryRegister,
};
use cultureops_storage_sqlite::SqliteLocalStore;
use std::sync::atomic::{AtomicU64, Ordering};

static NEXT_DATABASE: AtomicU64 = AtomicU64::new(0);

fn database_path() -> std::path::PathBuf {
    std::env::temp_dir().join(format!(
        "cultureops-environmental-devices-{}-{}.sqlite",
        std::process::id(),
        NEXT_DATABASE.fetch_add(1, Ordering::Relaxed)
    ))
}

fn scope() -> LocalStorageScope {
    LocalStorageScope::from_context(&ApplicationContext::new(
        UserId::parse("device-user").unwrap(),
        OrganizationId::parse("device-org").unwrap(),
        RequestId::parse("device-store-test").unwrap(),
    ))
}

fn sites() -> EnvironmentalSiteRegister {
    EnvironmentalSiteRegister::new(vec![EnvironmentalSite::new(
        EnvironmentalLocationId::parse("field-device").unwrap(),
        "Device Field",
        36.75,
        3.05,
        Some(120.0),
    )
    .unwrap()])
    .unwrap()
}

#[test]
fn sensor_inventory_and_telemetry_round_trip_through_scoped_sqlite_records() {
    let path = database_path();
    let store = SqliteLocalStore::open(&path).unwrap();
    let sites = sites();
    let sensors = EnvironmentalSensorRegister::new(
        vec![EnvironmentalSensor::new(
            "sensor-temperature-1",
            EnvironmentalLocationId::parse("field-device").unwrap(),
            "temperature_probe",
            vec!["air_temperature".to_owned()],
            1_700_000_000,
            None,
        )
        .unwrap()],
        &sites,
    )
    .unwrap();
    let telemetry = EnvironmentalTelemetryRegister::new(
        vec![EnvironmentalTelemetry::new(
            "telemetry-temperature-1",
            "sensor-temperature-1",
            "air_temperature",
            22.5,
            "degC",
            1_700_000_100,
        )
        .unwrap()],
        &sensors,
    )
    .unwrap();

    let mut write = store.begin_local(&scope()).unwrap();
    write.save_environmental_sensors(&sensors).unwrap();
    write.save_environmental_telemetry(&telemetry).unwrap();
    write.commit().unwrap();

    let read = store.begin_local(&scope()).unwrap();
    let restored_sensors = read.load_environmental_sensors(&sites).unwrap();
    let restored_telemetry = read
        .load_environmental_telemetry(&restored_sensors)
        .unwrap();

    assert_eq!(restored_sensors, sensors);
    assert_eq!(restored_telemetry, telemetry);
    assert_eq!(restored_telemetry.readings()[0].value(), 22.5);

    drop(read);
    drop(store);
    let _ = std::fs::remove_file(path);
}

#[test]
fn sensor_inventory_and_telemetry_are_isolated_between_user_organization_scopes() {
    let path = database_path();
    let store = SqliteLocalStore::open(&path).unwrap();
    let sites = sites();
    let sensors = EnvironmentalSensorRegister::new(
        vec![EnvironmentalSensor::new(
            "sensor-scoped-1",
            EnvironmentalLocationId::parse("field-device").unwrap(),
            "temperature_probe",
            vec!["air_temperature".to_owned()],
            1_700_000_000,
            None,
        )
        .unwrap()],
        &sites,
    )
    .unwrap();
    let telemetry = EnvironmentalTelemetryRegister::new(
        vec![EnvironmentalTelemetry::new(
            "telemetry-scoped-1",
            "sensor-scoped-1",
            "air_temperature",
            21.0,
            "degC",
            1_700_000_100,
        )
        .unwrap()],
        &sensors,
    )
    .unwrap();

    let owner_scope = scope();
    let mut write = store.begin_local(&owner_scope).unwrap();
    write.save_environmental_sensors(&sensors).unwrap();
    write.save_environmental_telemetry(&telemetry).unwrap();
    write.commit().unwrap();

    let other_scope = LocalStorageScope::from_context(&ApplicationContext::new(
        UserId::parse("other-device-user").unwrap(),
        OrganizationId::parse("other-device-org").unwrap(),
        RequestId::parse("other-device-store-test").unwrap(),
    ));
    let read = store.begin_local(&other_scope).unwrap();
    let other_sensors = read.load_environmental_sensors(&sites).unwrap();
    let other_telemetry = read.load_environmental_telemetry(&other_sensors).unwrap();

    assert!(other_sensors.sensors().is_empty());
    assert!(other_telemetry.readings().is_empty());

    drop(read);
    drop(store);
    let _ = std::fs::remove_file(path);
}
