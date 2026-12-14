//! Typed persistence for Green Tech sensor inventories and telemetry.
//!
//! This adapter reuses the existing user/organization-scoped local_records
//! table. It does not add tables or alter the SQLite schema.

use crate::{SqliteStorageError, SqliteTransaction};
use cultureops_green_tech::{
    EnvironmentalLocationId, EnvironmentalSensor, EnvironmentalSensorRegister,
    EnvironmentalSiteRegister, EnvironmentalTelemetry, EnvironmentalTelemetryRegister,
    EnvironmentalSensorId,
};
use serde_json::{json, Value};

const SENSOR_RECORD_TYPE: &str = "green-tech.environmental-sensor.v1";
const TELEMETRY_RECORD_TYPE: &str = "green-tech.environmental-telemetry.v1";

impl SqliteTransaction {
    /// Saves a validated sensor inventory atomically; existing IDs are rejected.
    pub fn save_environmental_sensors(
        &mut self,
        register: &EnvironmentalSensorRegister,
    ) -> Result<(), SqliteStorageError> {
        let records = register
            .sensors()
            .iter()
            .map(|sensor| (sensor.id().as_str().to_owned(), encode_sensor(sensor)))
            .collect::<Vec<_>>();
        self.put_records_batch(SENSOR_RECORD_TYPE, &records)
    }

    /// Replaces sensor definitions by stable sensor ID in one atomic batch.
    pub fn upsert_environmental_sensors(
        &mut self,
        register: &EnvironmentalSensorRegister,
    ) -> Result<(), SqliteStorageError> {
        let records = register
            .sensors()
            .iter()
            .map(|sensor| (sensor.id().as_str().to_owned(), encode_sensor(sensor)))
            .collect::<Vec<_>>();
        self.upsert_records_batch(SENSOR_RECORD_TYPE, &records)
    }

    /// Loads and revalidates the sensor inventory against canonical sites.
    pub fn load_environmental_sensors(
        &self,
        sites: &EnvironmentalSiteRegister,
    ) -> Result<EnvironmentalSensorRegister, SqliteStorageError> {
        let sensors = self
            .list_records(SENSOR_RECORD_TYPE)?
            .into_iter()
            .map(|(record_id, payload)| {
                let sensor = decode_sensor(&payload)?;
                if sensor.id().as_str() != record_id {
                    return Err(SqliteStorageError::InvalidStoredEnvironmentalSensor);
                }
                Ok(sensor)
            })
            .collect::<Result<Vec<_>, _>>()?;
        EnvironmentalSensorRegister::new(sensors, sites)
            .map_err(|_| SqliteStorageError::InvalidStoredEnvironmentalSensor)
    }

    /// Saves a validated telemetry batch atomically; duplicate IDs are rejected.
    pub fn save_environmental_telemetry(
        &mut self,
        register: &EnvironmentalTelemetryRegister,
    ) -> Result<(), SqliteStorageError> {
        let records = register
            .readings()
            .iter()
            .map(|reading| (reading.id().as_str().to_owned(), encode_telemetry(reading)))
            .collect::<Vec<_>>();
        self.put_records_batch(TELEMETRY_RECORD_TYPE, &records)
    }

    /// Replaces telemetry revisions by stable reading ID in one atomic batch.
    pub fn upsert_environmental_telemetry(
        &mut self,
        register: &EnvironmentalTelemetryRegister,
    ) -> Result<(), SqliteStorageError> {
        let records = register
            .readings()
            .iter()
            .map(|reading| (reading.id().as_str().to_owned(), encode_telemetry(reading)))
            .collect::<Vec<_>>();
        self.upsert_records_batch(TELEMETRY_RECORD_TYPE, &records)
    }

    /// Loads telemetry and revalidates sensor existence, parameter and lifecycle.
    pub fn load_environmental_telemetry(
        &self,
        sensors: &EnvironmentalSensorRegister,
    ) -> Result<EnvironmentalTelemetryRegister, SqliteStorageError> {
        let readings = self
            .list_records(TELEMETRY_RECORD_TYPE)?
            .into_iter()
            .map(|(record_id, payload)| {
                let reading = decode_telemetry(&payload)?;
                if reading.id().as_str() != record_id {
                    return Err(SqliteStorageError::InvalidStoredEnvironmentalTelemetry);
                }
                Ok(reading)
            })
            .collect::<Result<Vec<_>, _>>()?;
        EnvironmentalTelemetryRegister::new(readings, sensors)
            .map_err(|_| SqliteStorageError::InvalidStoredEnvironmentalTelemetry)
    }
}

fn encode_sensor(sensor: &EnvironmentalSensor) -> String {
    json!({
        "id": sensor.id().as_str(),
        "site_id": sensor.site_id().as_str(),
        "sensor_type": sensor.sensor_type(),
        "parameter_codes": sensor.parameter_codes(),
        "installed_at": sensor.installed_at(),
        "retired_at": sensor.retired_at(),
    })
    .to_string()
}

fn decode_sensor(payload: &str) -> Result<EnvironmentalSensor, SqliteStorageError> {
    let value: Value = serde_json::from_str(payload)
        .map_err(|_| SqliteStorageError::InvalidStoredEnvironmentalSensor)?;
    let string = |key: &str| {
        value
            .get(key)
            .and_then(Value::as_str)
            .ok_or(SqliteStorageError::InvalidStoredEnvironmentalSensor)
    };
    let installed_at = value
        .get("installed_at")
        .and_then(Value::as_i64)
        .ok_or(SqliteStorageError::InvalidStoredEnvironmentalSensor)?;
    let retired_at = match value.get("retired_at") {
        Some(Value::Null) => None,
        Some(value) => Some(
            value
                .as_i64()
                .ok_or(SqliteStorageError::InvalidStoredEnvironmentalSensor)?,
        ),
        None => return Err(SqliteStorageError::InvalidStoredEnvironmentalSensor),
    };
    let parameter_codes = value
        .get("parameter_codes")
        .and_then(Value::as_array)
        .ok_or(SqliteStorageError::InvalidStoredEnvironmentalSensor)?
        .iter()
        .map(|value| {
            value
                .as_str()
                .map(str::to_owned)
                .ok_or(SqliteStorageError::InvalidStoredEnvironmentalSensor)
        })
        .collect::<Result<Vec<_>, _>>()?;

    EnvironmentalSensor::new(
        string("id")?,
        EnvironmentalLocationId::parse(string("site_id")?)
            .map_err(|_| SqliteStorageError::InvalidStoredEnvironmentalSensor)?,
        string("sensor_type")?,
        parameter_codes,
        installed_at,
        retired_at,
    )
    .map_err(|_| SqliteStorageError::InvalidStoredEnvironmentalSensor)
}

fn encode_telemetry(reading: &EnvironmentalTelemetry) -> String {
    json!({
        "id": reading.id().as_str(),
        "sensor_id": reading.sensor_id().as_str(),
        "parameter_code": reading.parameter_code(),
        "value": reading.value(),
        "unit_code": reading.unit_code(),
        "observed_at": reading.observed_at(),
    })
    .to_string()
}

fn decode_telemetry(payload: &str) -> Result<EnvironmentalTelemetry, SqliteStorageError> {
    let value: Value = serde_json::from_str(payload)
        .map_err(|_| SqliteStorageError::InvalidStoredEnvironmentalTelemetry)?;
    let string = |key: &str| {
        value
            .get(key)
            .and_then(Value::as_str)
            .ok_or(SqliteStorageError::InvalidStoredEnvironmentalTelemetry)
    };
    let number = value
        .get("value")
        .and_then(Value::as_f64)
        .ok_or(SqliteStorageError::InvalidStoredEnvironmentalTelemetry)?;
    let observed_at = value
        .get("observed_at")
        .and_then(Value::as_i64)
        .ok_or(SqliteStorageError::InvalidStoredEnvironmentalTelemetry)?;

    EnvironmentalTelemetry::new(
        string("id")?,
        string("sensor_id")?,
        string("parameter_code")?,
        number,
        string("unit_code")?,
        observed_at,
    )
    .map_err(|_| SqliteStorageError::InvalidStoredEnvironmentalTelemetry)
}
