use cultureops_green_tech::{
    EnvironmentalContextError, EnvironmentalSensor, EnvironmentalSensorRegister,
    EnvironmentalSiteRegister, EnvironmentalTelemetry, EnvironmentalTelemetryRegister,
};

/// Errors produced while applying a validated environmental-device revision.
#[derive(Clone, Debug, PartialEq)]
pub enum EnvironmentalDeviceUpdateError<PersistenceError> {
    Sensors(EnvironmentalContextError),
    Telemetry(EnvironmentalContextError),
    Persistence(PersistenceError),
}

/// Atomically prepares sensor and telemetry revisions, then delegates their
/// durable write to one caller-owned transaction boundary.
pub fn upsert_environmental_device_state<Persist, PersistenceError>(
    current_sensors: &EnvironmentalSensorRegister,
    current_telemetry: &EnvironmentalTelemetryRegister,
    incoming_sensors: Vec<EnvironmentalSensor>,
    incoming_telemetry: Vec<EnvironmentalTelemetry>,
    sites: &EnvironmentalSiteRegister,
    persist: Persist,
) -> Result<
    (EnvironmentalSensorRegister, EnvironmentalTelemetryRegister),
    EnvironmentalDeviceUpdateError<PersistenceError>,
>
where
    Persist: FnOnce(
        &EnvironmentalSensorRegister,
        &EnvironmentalTelemetryRegister,
    ) -> Result<(), PersistenceError>,
{
    let sensors = current_sensors
        .upsert_batch(incoming_sensors, sites)
        .map_err(EnvironmentalDeviceUpdateError::Sensors)?;
    let telemetry = current_telemetry
        .upsert_batch(incoming_telemetry, &sensors)
        .map_err(EnvironmentalDeviceUpdateError::Telemetry)?;
    persist(&sensors, &telemetry).map_err(EnvironmentalDeviceUpdateError::Persistence)?;
    Ok((sensors, telemetry))
}

#[cfg(test)]
mod tests {
    use super::*;
    use cultureops_green_tech::{EnvironmentalLocationId, EnvironmentalSite};

    fn sites() -> EnvironmentalSiteRegister {
        EnvironmentalSiteRegister::new(vec![EnvironmentalSite::new(
            EnvironmentalLocationId::parse("device-field").unwrap(),
            "Device field",
            36.75,
            3.05,
            Some(120.0),
        )
        .unwrap()])
        .unwrap()
    }

    fn sensor(sensor_type: &str) -> EnvironmentalSensor {
        EnvironmentalSensor::new(
            "device-sensor",
            EnvironmentalLocationId::parse("device-field").unwrap(),
            sensor_type,
            vec!["air_temperature".to_owned()],
            1_000,
            None,
        )
        .unwrap()
    }

    fn telemetry(id: &str, value: f64) -> EnvironmentalTelemetry {
        EnvironmentalTelemetry::new(id, "device-sensor", "air_temperature", value, "degC", 1_500)
            .unwrap()
    }

    #[test]
    fn coordinated_upsert_persists_sensor_and_telemetry_revisions_together() {
        let sites = sites();
        let current_sensors =
            EnvironmentalSensorRegister::new(vec![sensor("temperature_probe")], &sites).unwrap();
        let current_telemetry = EnvironmentalTelemetryRegister::new(
            vec![telemetry("reading-1", 18.0)],
            &current_sensors,
        )
        .unwrap();

        let (sensors, readings) = upsert_environmental_device_state(
            &current_sensors,
            &current_telemetry,
            vec![sensor("precision_temperature_probe")],
            vec![telemetry("reading-1", 19.5), telemetry("reading-2", 20.0)],
            &sites,
            |saved_sensors, saved_readings| {
                assert_eq!(
                    saved_sensors.sensor("device-sensor").unwrap().sensor_type(),
                    "precision_temperature_probe"
                );
                assert_eq!(saved_readings.readings().len(), 2);
                Ok::<(), &'static str>(())
            },
        )
        .unwrap();

        assert_eq!(
            sensors.sensor("device-sensor").unwrap().sensor_type(),
            "precision_temperature_probe"
        );
        assert_eq!(readings.readings().len(), 2);
        assert_eq!(
            current_sensors
                .sensor("device-sensor")
                .unwrap()
                .sensor_type(),
            "temperature_probe"
        );
        assert_eq!(current_telemetry.readings()[0].value(), 18.0);
    }

    #[test]
    fn invalid_telemetry_revision_never_reaches_persistence() {
        let sites = sites();
        let current_sensors =
            EnvironmentalSensorRegister::new(vec![sensor("temperature_probe")], &sites).unwrap();
        let current_telemetry = EnvironmentalTelemetryRegister::new(
            vec![telemetry("reading-1", 18.0)],
            &current_sensors,
        )
        .unwrap();

        let result: Result<_, EnvironmentalDeviceUpdateError<&'static str>> =
            upsert_environmental_device_state(
                &current_sensors,
                &current_telemetry,
                vec![sensor("temperature_probe")],
                vec![EnvironmentalTelemetry::new(
                    "invalid-reading",
                    "missing-sensor",
                    "air_temperature",
                    20.0,
                    "degC",
                    1_500,
                )
                .unwrap()],
                &sites,
                |_, _| {
                    panic!("persistence must not run for invalid telemetry");
                },
            );

        assert!(matches!(
            result,
            Err(EnvironmentalDeviceUpdateError::Telemetry(
                EnvironmentalContextError::SensorNotFound
            ))
        ));
    }

    #[test]
    fn persistence_failure_returns_error_without_mutating_source_registers() {
        let sites = sites();
        let current_sensors =
            EnvironmentalSensorRegister::new(vec![sensor("temperature_probe")], &sites).unwrap();
        let current_telemetry = EnvironmentalTelemetryRegister::new(
            vec![telemetry("reading-1", 18.0)],
            &current_sensors,
        )
        .unwrap();

        let result = upsert_environmental_device_state(
            &current_sensors,
            &current_telemetry,
            vec![sensor("precision_temperature_probe")],
            vec![telemetry("reading-1", 19.5)],
            &sites,
            |_, _| Err("sqlite write failed"),
        );

        assert_eq!(
            result,
            Err(EnvironmentalDeviceUpdateError::Persistence(
                "sqlite write failed"
            ))
        );
        assert_eq!(
            current_sensors
                .sensor("device-sensor")
                .unwrap()
                .sensor_type(),
            "temperature_probe"
        );
        assert_eq!(current_telemetry.readings()[0].value(), 18.0);
    }
}
