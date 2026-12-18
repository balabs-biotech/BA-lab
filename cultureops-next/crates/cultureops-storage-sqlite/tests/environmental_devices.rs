use cultureops_application_adapters::upsert_environmental_device_state;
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

#[test]
fn sensor_and_telemetry_upserts_replace_existing_revisions_by_stable_id() {
    let path = database_path();
    let store = SqliteLocalStore::open(&path).unwrap();
    let sites = sites();
    let original_sensors = EnvironmentalSensorRegister::new(
        vec![EnvironmentalSensor::new(
            "sensor-revision-1",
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
    let original_telemetry = EnvironmentalTelemetryRegister::new(
        vec![EnvironmentalTelemetry::new(
            "telemetry-revision-1",
            "sensor-revision-1",
            "air_temperature",
            20.0,
            "degC",
            1_700_000_100,
        )
        .unwrap()],
        &original_sensors,
    )
    .unwrap();

    let mut initial_write = store.begin_local(&scope()).unwrap();
    initial_write
        .save_environmental_sensors(&original_sensors)
        .unwrap();
    initial_write
        .save_environmental_telemetry(&original_telemetry)
        .unwrap();
    initial_write.commit().unwrap();

    let revised_sensors = EnvironmentalSensorRegister::new(
        vec![EnvironmentalSensor::new(
            "sensor-revision-1",
            EnvironmentalLocationId::parse("field-device").unwrap(),
            "combined_temperature_humidity_probe",
            vec!["air_temperature".to_owned(), "relative_humidity".to_owned()],
            1_700_000_000,
            None,
        )
        .unwrap()],
        &sites,
    )
    .unwrap();
    let revised_telemetry = EnvironmentalTelemetryRegister::new(
        vec![EnvironmentalTelemetry::new(
            "telemetry-revision-1",
            "sensor-revision-1",
            "air_temperature",
            23.5,
            "degC",
            1_700_000_200,
        )
        .unwrap()],
        &revised_sensors,
    )
    .unwrap();

    let mut revision_write = store.begin_local(&scope()).unwrap();
    revision_write
        .upsert_environmental_sensors(&revised_sensors)
        .unwrap();
    revision_write
        .upsert_environmental_telemetry(&revised_telemetry)
        .unwrap();
    revision_write.commit().unwrap();

    let read = store.begin_local(&scope()).unwrap();
    let restored_sensors = read.load_environmental_sensors(&sites).unwrap();
    let restored_telemetry = read
        .load_environmental_telemetry(&restored_sensors)
        .unwrap();

    assert_eq!(restored_sensors, revised_sensors);
    assert_eq!(restored_telemetry, revised_telemetry);
    assert_eq!(restored_telemetry.readings()[0].value(), 23.5);

    drop(read);
    drop(store);
    let _ = std::fs::remove_file(path);
}

#[test]
fn coordinated_device_upsert_commits_both_registers_in_one_sqlite_transaction() {
    let path = database_path();
    let store = SqliteLocalStore::open(&path).unwrap();
    let sites = sites();
    let original_sensors = EnvironmentalSensorRegister::new(
        vec![EnvironmentalSensor::new(
            "sensor-atomic-1",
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
    let original_telemetry = EnvironmentalTelemetryRegister::new(
        vec![EnvironmentalTelemetry::new(
            "reading-atomic-1",
            "sensor-atomic-1",
            "air_temperature",
            18.0,
            "degC",
            1_700_000_100,
        )
        .unwrap()],
        &original_sensors,
    )
    .unwrap();

    let mut initial_write = store.begin_local(&scope()).unwrap();
    initial_write
        .save_environmental_sensors(&original_sensors)
        .unwrap();
    initial_write
        .save_environmental_telemetry(&original_telemetry)
        .unwrap();
    initial_write.commit().unwrap();

    let (updated_sensors, updated_telemetry) = upsert_environmental_device_state(
        &original_sensors,
        &original_telemetry,
        vec![EnvironmentalSensor::new(
            "sensor-atomic-1",
            EnvironmentalLocationId::parse("field-device").unwrap(),
            "precision_temperature_probe",
            vec!["air_temperature".to_owned()],
            1_700_000_000,
            None,
        )
        .unwrap()],
        vec![EnvironmentalTelemetry::new(
            "reading-atomic-1",
            "sensor-atomic-1",
            "air_temperature",
            21.5,
            "degC",
            1_700_000_200,
        )
        .unwrap()],
        &sites,
        |sensors, telemetry| {
            let mut transaction = store.begin_local(&scope()).unwrap();
            transaction.upsert_environmental_sensors(sensors)?;
            transaction.upsert_environmental_telemetry(telemetry)?;
            transaction.commit()
        },
    )
    .unwrap();

    assert_eq!(
        updated_sensors
            .sensor("sensor-atomic-1")
            .unwrap()
            .sensor_type(),
        "precision_temperature_probe"
    );
    assert_eq!(updated_telemetry.readings()[0].value(), 21.5);

    let read = store.begin_local(&scope()).unwrap();
    let restored_sensors = read.load_environmental_sensors(&sites).unwrap();
    let restored_telemetry = read
        .load_environmental_telemetry(&restored_sensors)
        .unwrap();
    assert_eq!(restored_sensors, updated_sensors);
    assert_eq!(restored_telemetry, updated_telemetry);

    drop(read);
    drop(store);
    let _ = std::fs::remove_file(path);
}

#[test]
fn coordinated_device_upsert_rolls_back_sensor_write_when_telemetry_persistence_fails() {
    let path = database_path();
    let store = SqliteLocalStore::open(&path).unwrap();
    let sites = sites();
    let original_sensors = EnvironmentalSensorRegister::new(
        vec![EnvironmentalSensor::new(
            "sensor-rollback-1",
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
    let original_telemetry = EnvironmentalTelemetryRegister::new(
        vec![EnvironmentalTelemetry::new(
            "reading-rollback-1",
            "sensor-rollback-1",
            "air_temperature",
            18.0,
            "degC",
            1_700_000_100,
        )
        .unwrap()],
        &original_sensors,
    )
    .unwrap();

    let mut initial_write = store.begin_local(&scope()).unwrap();
    initial_write
        .save_environmental_sensors(&original_sensors)
        .unwrap();
    initial_write
        .save_environmental_telemetry(&original_telemetry)
        .unwrap();
    initial_write.commit().unwrap();

    let result: Result<_, cultureops_application_adapters::EnvironmentalDeviceUpdateError<&str>> =
        upsert_environmental_device_state(
            &original_sensors,
            &original_telemetry,
            vec![EnvironmentalSensor::new(
                "sensor-rollback-1",
                EnvironmentalLocationId::parse("field-device").unwrap(),
                "precision_temperature_probe",
                vec!["air_temperature".to_owned()],
                1_700_000_000,
                None,
            )
            .unwrap()],
            vec![EnvironmentalTelemetry::new(
                "reading-rollback-1",
                "sensor-rollback-1",
                "air_temperature",
                21.5,
                "degC",
                1_700_000_200,
            )
            .unwrap()],
            &sites,
            |sensors, _| {
                let mut transaction = store.begin_local(&scope()).unwrap();
                transaction
                    .upsert_environmental_sensors(sensors)
                    .map_err(|_| "sensor persistence failed")?;
                Err("telemetry persistence failed")
            },
        );

    assert!(matches!(
        result,
        Err(
            cultureops_application_adapters::EnvironmentalDeviceUpdateError::Persistence(
                "telemetry persistence failed"
            )
        )
    ));

    let read = store.begin_local(&scope()).unwrap();
    let restored_sensors = read.load_environmental_sensors(&sites).unwrap();
    let restored_telemetry = read
        .load_environmental_telemetry(&restored_sensors)
        .unwrap();
    assert_eq!(restored_sensors, original_sensors);
    assert_eq!(restored_telemetry, original_telemetry);

    drop(read);
    drop(store);
    let _ = std::fs::remove_file(path);
}

#[test]
fn retiring_sensor_before_persisted_reading_rejects_revision_and_preserves_sqlite_state() {
    let path = database_path();
    let store = SqliteLocalStore::open(&path).unwrap();
    let sites = sites();
    let original_sensors = EnvironmentalSensorRegister::new(
        vec![EnvironmentalSensor::new(
            "sensor-retirement-1",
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
    let original_telemetry = EnvironmentalTelemetryRegister::new(
        vec![EnvironmentalTelemetry::new(
            "reading-retirement-1",
            "sensor-retirement-1",
            "air_temperature",
            18.0,
            "degC",
            1_700_000_100,
        )
        .unwrap()],
        &original_sensors,
    )
    .unwrap();

    let mut initial_write = store.begin_local(&scope()).unwrap();
    initial_write
        .save_environmental_sensors(&original_sensors)
        .unwrap();
    initial_write
        .save_environmental_telemetry(&original_telemetry)
        .unwrap();
    initial_write.commit().unwrap();

    let premature_retirement = EnvironmentalSensor::new(
        "sensor-retirement-1",
        EnvironmentalLocationId::parse("field-device").unwrap(),
        "temperature_probe",
        vec!["air_temperature".to_owned()],
        1_700_000_000,
        Some(1_700_000_050),
    )
    .unwrap();
    let result: Result<_, cultureops_application_adapters::EnvironmentalDeviceUpdateError<()>> =
        upsert_environmental_device_state(
            &original_sensors,
            &original_telemetry,
            vec![premature_retirement],
            Vec::new(),
            &sites,
            |_, _| panic!("invalid lifecycle revision must not reach SQLite persistence"),
        );

    assert!(matches!(
        result,
        Err(
            cultureops_application_adapters::EnvironmentalDeviceUpdateError::Telemetry(
                cultureops_green_tech::EnvironmentalContextError::InvalidTelemetryTime
            )
        )
    ));

    let read = store.begin_local(&scope()).unwrap();
    let restored_sensors = read.load_environmental_sensors(&sites).unwrap();
    let restored_telemetry = read
        .load_environmental_telemetry(&restored_sensors)
        .unwrap();
    assert_eq!(restored_sensors, original_sensors);
    assert_eq!(restored_telemetry, original_telemetry);
    assert_eq!(
        restored_sensors
            .sensor("sensor-retirement-1")
            .unwrap()
            .retired_at(),
        None
    );
    assert_eq!(
        restored_telemetry.readings()[0].observed_at(),
        1_700_000_100
    );

    drop(read);
    drop(store);
    let _ = std::fs::remove_file(path);
}
