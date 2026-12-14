//! Scoped SQLite persistence for the Green Tech cultivation register.
//!
//! The register is stored as one versioned opaque local_records payload. This
//! keeps the existing SQLite schema intact and makes replacement atomic within
//! the caller's transaction.

use crate::{SqliteStorageError, SqliteTransaction};
use cultureops_green_tech::{
    AgronomicObservation, AgronomicObservationId, AgronomicObservationKind, CropCycle, CropCycleId,
    CropCycleStatus, CultivationOperation, CultivationOperationId, CultivationOperationKind,
    CultivationPlot, CultivationPlotId, CultivationRegister,
};
use serde_json::{json, Value};

const RECORD_TYPE: &str = "green-tech.cultivation-register.v1";
const RECORD_ID: &str = "current";

fn invalid() -> SqliteStorageError {
    SqliteStorageError::InvalidStoredCultivationRegister
}

fn string<'a>(value: &'a Value, key: &str) -> Result<&'a str, SqliteStorageError> {
    value.get(key).and_then(Value::as_str).ok_or_else(invalid)
}

fn integer(value: &Value, key: &str) -> Result<i64, SqliteStorageError> {
    value.get(key).and_then(Value::as_i64).ok_or_else(invalid)
}

fn number(value: &Value, key: &str) -> Result<f64, SqliteStorageError> {
    value.get(key).and_then(Value::as_f64).ok_or_else(invalid)
}

fn optional_integer(value: &Value, key: &str) -> Result<Option<i64>, SqliteStorageError> {
    match value.get(key) {
        Some(Value::Null) => Ok(None),
        Some(value) => value.as_i64().map(Some).ok_or_else(invalid),
        None => Err(invalid()),
    }
}

fn optional_number(value: &Value, key: &str) -> Result<Option<f64>, SqliteStorageError> {
    match value.get(key) {
        Some(Value::Null) => Ok(None),
        Some(value) => value.as_f64().map(Some).ok_or_else(invalid),
        None => Err(invalid()),
    }
}

fn optional_string(value: &Value, key: &str) -> Result<Option<String>, SqliteStorageError> {
    match value.get(key) {
        Some(Value::Null) => Ok(None),
        Some(value) => value
            .as_str()
            .map(|text| Some(text.to_owned()))
            .ok_or_else(invalid),
        None => Err(invalid()),
    }
}

fn operation_kind_name(kind: CultivationOperationKind) -> &'static str {
    match kind {
        CultivationOperationKind::Sowing => "Sowing",
        CultivationOperationKind::Transplanting => "Transplanting",
        CultivationOperationKind::Irrigation => "Irrigation",
        CultivationOperationKind::Fertilization => "Fertilization",
        CultivationOperationKind::SubstratePreparation => "SubstratePreparation",
        CultivationOperationKind::Pruning => "Pruning",
        CultivationOperationKind::PlantHealthTreatment => "PlantHealthTreatment",
        CultivationOperationKind::Inspection => "Inspection",
        CultivationOperationKind::Harvest => "Harvest",
        CultivationOperationKind::Other => "Other",
    }
}

fn parse_operation_kind(value: &str) -> Result<CultivationOperationKind, SqliteStorageError> {
    match value {
        "Sowing" => Ok(CultivationOperationKind::Sowing),
        "Transplanting" => Ok(CultivationOperationKind::Transplanting),
        "Irrigation" => Ok(CultivationOperationKind::Irrigation),
        "Fertilization" => Ok(CultivationOperationKind::Fertilization),
        "SubstratePreparation" => Ok(CultivationOperationKind::SubstratePreparation),
        "Pruning" => Ok(CultivationOperationKind::Pruning),
        "PlantHealthTreatment" => Ok(CultivationOperationKind::PlantHealthTreatment),
        "Inspection" => Ok(CultivationOperationKind::Inspection),
        "Harvest" => Ok(CultivationOperationKind::Harvest),
        "Other" => Ok(CultivationOperationKind::Other),
        _ => Err(invalid()),
    }
}

fn observation_kind_name(kind: AgronomicObservationKind) -> &'static str {
    match kind {
        AgronomicObservationKind::Growth => "Growth",
        AgronomicObservationKind::Soil => "Soil",
        AgronomicObservationKind::PlantHealth => "PlantHealth",
        AgronomicObservationKind::PestPressure => "PestPressure",
        AgronomicObservationKind::DiseasePressure => "DiseasePressure",
        AgronomicObservationKind::Phenology => "Phenology",
        AgronomicObservationKind::WeatherImpact => "WeatherImpact",
        AgronomicObservationKind::Other => "Other",
    }
}

fn parse_observation_kind(value: &str) -> Result<AgronomicObservationKind, SqliteStorageError> {
    match value {
        "Growth" => Ok(AgronomicObservationKind::Growth),
        "Soil" => Ok(AgronomicObservationKind::Soil),
        "PlantHealth" => Ok(AgronomicObservationKind::PlantHealth),
        "PestPressure" => Ok(AgronomicObservationKind::PestPressure),
        "DiseasePressure" => Ok(AgronomicObservationKind::DiseasePressure),
        "Phenology" => Ok(AgronomicObservationKind::Phenology),
        "WeatherImpact" => Ok(AgronomicObservationKind::WeatherImpact),
        "Other" => Ok(AgronomicObservationKind::Other),
        _ => Err(invalid()),
    }
}

fn register_payload(register: &CultivationRegister) -> Result<String, SqliteStorageError> {
    let plots: Vec<_> = register
        .plots()
        .map(|plot| {
            json!({
                "id": plot.id().as_str(),
                "name": plot.name(),
                "area_m2": plot.area_m2()
            })
        })
        .collect();

    let mut cycles = Vec::new();
    for plot in register.plots() {
        for cycle in register.cycles_for_plot(plot.id()) {
            let operations: Vec<_> = cycle
                .operations()
                .iter()
                .map(|operation| {
                    json!({
                        "id": operation.id().as_str(),
                        "occurred_at": operation.occurred_at(),
                        "kind": operation_kind_name(operation.kind()),
                        "quantity": operation.quantity(),
                        "unit": operation.unit(),
                        "note": operation.note()
                    })
                })
                .collect();
            let observations: Vec<_> = cycle
                .observations()
                .iter()
                .map(|observation| {
                    json!({
                        "id": observation.id().as_str(),
                        "observed_at": observation.observed_at(),
                        "kind": observation_kind_name(observation.kind()),
                        "parameter": observation.parameter(),
                        "value": observation.value(),
                        "unit": observation.unit(),
                        "note": observation.note()
                    })
                })
                .collect();
            cycles.push(json!({
                "id": cycle.id().as_str(),
                "plot_id": cycle.plot_id().as_str(),
                "crop_code": cycle.crop_code(),
                "planted_at": cycle.planted_at(),
                "expected_harvest_at": cycle.expected_harvest_at(),
                "status": match cycle.status() {
                    CropCycleStatus::Active => "Active",
                    CropCycleStatus::Completed => "Completed",
                },
                "harvested_at": cycle.harvested_at(),
                "yield_kg": cycle.yield_kg(),
                "operations": operations,
                "observations": observations
            }));
        }
    }

    serde_json::to_string(&json!({
        "version": 1,
        "plots": plots,
        "cycles": cycles
    }))
    .map_err(|_| invalid())
}

fn decode_register(payload: &str) -> Result<CultivationRegister, SqliteStorageError> {
    let value: Value = serde_json::from_str(payload).map_err(|_| invalid())?;
    if integer(&value, "version")? != 1 {
        return Err(invalid());
    }
    let plots = value
        .get("plots")
        .and_then(Value::as_array)
        .ok_or_else(invalid)?;
    let cycles = value
        .get("cycles")
        .and_then(Value::as_array)
        .ok_or_else(invalid)?;
    let mut register = CultivationRegister::new();

    for stored in plots {
        let plot = CultivationPlot::new(
            CultivationPlotId::parse(string(stored, "id")?).map_err(|_| invalid())?,
            string(stored, "name")?,
            number(stored, "area_m2")?,
        )
        .map_err(|_| invalid())?;
        register.register_plot(plot).map_err(|_| invalid())?;
    }

    for stored in cycles {
        let cycle_id = CropCycleId::parse(string(stored, "id")?).map_err(|_| invalid())?;
        let plot_id =
            CultivationPlotId::parse(string(stored, "plot_id")?).map_err(|_| invalid())?;
        let cycle = CropCycle::new(
            cycle_id.clone(),
            plot_id,
            string(stored, "crop_code")?,
            integer(stored, "planted_at")?,
            optional_integer(stored, "expected_harvest_at")?,
        )
        .map_err(|_| invalid())?;
        let operations = stored
            .get("operations")
            .and_then(Value::as_array)
            .ok_or_else(invalid)?;
        let observations = stored
            .get("observations")
            .and_then(Value::as_array)
            .ok_or_else(invalid)?;
        let mut harvest_details = None;
        for operation in operations {
            let kind = parse_operation_kind(string(operation, "kind")?)?;
            let id =
                CultivationOperationId::parse(string(operation, "id")?).map_err(|_| invalid())?;
            let occurred_at = integer(operation, "occurred_at")?;
            if kind == CultivationOperationKind::Harvest {
                if harvest_details
                    .replace((
                        id,
                        occurred_at,
                        optional_number(operation, "quantity")?,
                        optional_string(operation, "unit")?,
                        optional_string(operation, "note")?,
                    ))
                    .is_some()
                {
                    return Err(invalid());
                }
            }
        }
        register.start_cycle(cycle.clone()).map_err(|_| invalid())?;

        for operation in operations {
            let kind = parse_operation_kind(string(operation, "kind")?)?;
            if kind == CultivationOperationKind::Harvest {
                continue;
            }
            let item = CultivationOperation::new(
                CultivationOperationId::parse(string(operation, "id")?).map_err(|_| invalid())?,
                integer(operation, "occurred_at")?,
                kind,
                optional_number(operation, "quantity")?,
                optional_string(operation, "unit")?,
                optional_string(operation, "note")?,
            )
            .map_err(|_| invalid())?;
            register
                .record_operation(&cycle_id, item)
                .map_err(|_| invalid())?;
        }

        for observation in observations {
            let item = AgronomicObservation::new(
                AgronomicObservationId::parse(string(observation, "id")?).map_err(|_| invalid())?,
                integer(observation, "observed_at")?,
                parse_observation_kind(string(observation, "kind")?)?,
                string(observation, "parameter")?,
                number(observation, "value")?,
                string(observation, "unit")?,
                optional_string(observation, "note")?,
            )
            .map_err(|_| invalid())?;
            register
                .record_observation(&cycle_id, item)
                .map_err(|_| invalid())?;
        }

        match string(stored, "status")? {
            "Active" => {
                if optional_integer(stored, "harvested_at")?.is_some()
                    || optional_number(stored, "yield_kg")?.is_some()
                    || harvest_details.is_some()
                {
                    return Err(invalid());
                }
            }
            "Completed" => {
                let harvested_at = optional_integer(stored, "harvested_at")?.ok_or_else(invalid)?;
                let yield_kg = optional_number(stored, "yield_kg")?.ok_or_else(invalid)?;
                let (id, operation_at, quantity, unit, note) =
                    harvest_details.ok_or_else(invalid)?;
                if operation_at != harvested_at
                    || quantity != Some(yield_kg)
                    || unit.as_deref() != Some("kg")
                    || note.is_some()
                {
                    return Err(invalid());
                }
                register
                    .complete_cycle(&cycle_id, id, harvested_at, yield_kg)
                    .map_err(|_| invalid())?;
            }
            _ => return Err(invalid()),
        }
    }

    Ok(register)
}

impl SqliteTransaction {
    /// Atomically replaces the current user's complete cultivation register.
    /// The outer SQLite transaction controls commit/rollback; no schema migration
    /// or cross-scope lookup is performed.
    pub fn save_cultivation_register(
        &mut self,
        register: &CultivationRegister,
    ) -> Result<(), SqliteStorageError> {
        let payload = register_payload(register)?;
        self.upsert_record(RECORD_TYPE, RECORD_ID, &payload)
    }

    /// Restores and revalidates the cultivation register in this transaction's
    /// authenticated user/organization scope.
    pub fn load_cultivation_register(&self) -> Result<CultivationRegister, SqliteStorageError> {
        match self.get_record(RECORD_TYPE, RECORD_ID)? {
            Some(payload) => decode_register(&payload),
            None => Ok(CultivationRegister::new()),
        }
    }
}
