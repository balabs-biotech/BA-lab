//! Scoped SQLite persistence for Mycology cultivation cycles.
use crate::{SqliteStorageError, SqliteTransaction};
use cultureops_mycology::{
    CultivationCycle, CultivationCycleId, CultivationCycleStatus, CultivationEventId,
    CultivationEventKind, CultivationRegister, CultureId, MaterialReference,
};
use serde_json::{json, Value};
const TYPE: &str = "mycology.cultivation-register.v1";
const ID: &str = "current";
fn invalid() -> SqliteStorageError {
    SqliteStorageError::InvalidStoredCultivationRegister
}
fn strf<'a>(v: &'a Value, k: &str) -> Result<&'a str, SqliteStorageError> {
    v.get(k).and_then(Value::as_str).ok_or_else(invalid)
}
fn int(v: &Value, k: &str) -> Result<i64, SqliteStorageError> {
    v.get(k).and_then(Value::as_i64).ok_or_else(invalid)
}
fn kind_json(k: &CultivationEventKind) -> Value {
    match k {
        CultivationEventKind::Inoculated => json!({"type":"inoculated"}),
        CultivationEventKind::FruitingInitiated => json!({"type":"fruiting"}),
        CultivationEventKind::HarvestRecorded {
            flush_number,
            fresh_weight_g,
        } => json!({"type":"harvest","flush":flush_number,"weight_g":fresh_weight_g}),
        CultivationEventKind::ContaminationReported { observation } => {
            json!({"type":"contamination","observation":observation})
        }
        CultivationEventKind::Closed => json!({"type":"closed"}),
        CultivationEventKind::Aborted { reason } => json!({"type":"aborted","reason":reason}),
    }
}
fn encode(r: &CultivationRegister) -> Result<String, SqliteStorageError> {
    let cycles:Vec<_>=r.cycles().iter().map(|c|json!({"id":c.id().as_str(),"culture":c.inoculum_culture_id().as_str(),"material":c.substrate_material().as_str(),"events":c.events().iter().map(|e|json!({"id":e.id().as_str(),"at":e.occurred_at(),"kind":kind_json(e.kind())})).collect::<Vec<_>>()})).collect();
    serde_json::to_string(&json!({"version":1,"cycles":cycles})).map_err(|_| invalid())
}
fn decode(s: &str) -> Result<CultivationRegister, SqliteStorageError> {
    let v: Value = serde_json::from_str(s).map_err(|_| invalid())?;
    if v.get("version").and_then(Value::as_u64) != Some(1) {
        return Err(invalid());
    }
    let rows = v
        .get("cycles")
        .and_then(Value::as_array)
        .ok_or_else(invalid)?;
    let mut register = CultivationRegister::new();
    for row in rows {
        let events = row
            .get("events")
            .and_then(Value::as_array)
            .ok_or_else(invalid)?;
        let first = events.first().ok_or_else(invalid)?;
        let first_kind = first.get("kind").ok_or_else(invalid)?;
        if strf(first_kind, "type")? != "inoculated" {
            return Err(invalid());
        }
        let mut cycle = CultivationCycle::start(
            CultivationCycleId::parse(strf(row, "id")?).map_err(|_| invalid())?,
            CultureId::parse(strf(row, "culture")?).map_err(|_| invalid())?,
            MaterialReference::new(strf(row, "material")?).map_err(|_| invalid())?,
            CultivationEventId::parse(strf(first, "id")?).map_err(|_| invalid())?,
            int(first, "at")?,
        )
        .map_err(|_| invalid())?;
        for e in events.iter().skip(1) {
            let id = CultivationEventId::parse(strf(e, "id")?).map_err(|_| invalid())?;
            let at = int(e, "at")?;
            let k = e.get("kind").ok_or_else(invalid)?;
            match strf(k, "type")? {
                "inoculated" => return Err(invalid()),
                "fruiting" => cycle.begin_fruiting(id, at).map_err(|_| invalid())?,
                "harvest" => {
                    let flush = k
                        .get("flush")
                        .and_then(Value::as_u64)
                        .and_then(|n| u32::try_from(n).ok())
                        .ok_or_else(invalid)?;
                    let weight = k
                        .get("weight_g")
                        .and_then(Value::as_f64)
                        .ok_or_else(invalid)?;
                    cycle
                        .record_harvest(id, flush, weight, at)
                        .map_err(|_| invalid())?
                }
                "contamination" => cycle
                    .report_contamination(id, strf(k, "observation")?, at)
                    .map_err(|_| invalid())?,
                "closed" => cycle.close(id, at).map_err(|_| invalid())?,
                "aborted" => {
                    let reason = match k.get("reason") {
                        Some(Value::Null) => None,
                        Some(Value::String(s)) => Some(s.clone()),
                        _ => return Err(invalid()),
                    };
                    cycle.abort(id, reason, at).map_err(|_| invalid())?
                }
                _ => return Err(invalid()),
            }
        }
        register.register(cycle).map_err(|_| invalid())?;
    }
    Ok(register)
}
impl SqliteTransaction {
    /// Atomically saves the register inside this transaction's user/organization scope.
    pub fn save_mycology_cultivation_register(
        &mut self,
        r: &CultivationRegister,
    ) -> Result<(), SqliteStorageError> {
        self.upsert_record(TYPE, ID, &encode(r)?)
    }
    /// Loads and revalidates cycles only from this transaction's user/organization scope.
    pub fn load_mycology_cultivation_register(
        &self,
    ) -> Result<CultivationRegister, SqliteStorageError> {
        match self.get_record(TYPE, ID)? {
            Some(s) => decode(&s),
            None => Ok(CultivationRegister::new()),
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn round_trip_preserves_harvests_and_terminal_status() {
        let mut r = CultivationRegister::new();
        let mut c = CultivationCycle::start(
            CultivationCycleId::parse("CYC-1").unwrap(),
            CultureId::parse("CUL-1").unwrap(),
            MaterialReference::new("MAT-1").unwrap(),
            CultivationEventId::parse("EVT-1").unwrap(),
            10,
        )
        .unwrap();
        c.begin_fruiting(CultivationEventId::parse("EVT-2").unwrap(), 20)
            .unwrap();
        c.record_harvest(CultivationEventId::parse("EVT-3").unwrap(), 1, 1250.0, 30)
            .unwrap();
        c.record_harvest(CultivationEventId::parse("EVT-4").unwrap(), 2, 850.0, 40)
            .unwrap();
        c.close(CultivationEventId::parse("EVT-5").unwrap(), 50)
            .unwrap();
        r.register(c).unwrap();
        let restored = decode(&encode(&r).unwrap()).unwrap();
        let c = restored
            .cycle(&CultivationCycleId::parse("CYC-1").unwrap())
            .unwrap();
        assert_eq!(c.status(), CultivationCycleStatus::Closed);
        assert_eq!(c.last_flush_number(), 2);
        assert_eq!(c.events().len(), 5);
    }
    #[test]
    fn decoder_rejects_non_chronological_history() {
        let v = json!({"version":1,"cycles":[{"id":"CYC-1","culture":"CUL-1","material":"MAT-1","events":[{"id":"EVT-1","at":10,"kind":{"type":"inoculated"}},{"id":"EVT-2","at":9,"kind":{"type":"fruiting"}}]}]});
        assert!(decode(&v.to_string()).is_err());
    }
}
