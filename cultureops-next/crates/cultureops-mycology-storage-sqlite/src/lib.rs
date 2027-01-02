//! Mycology-owned persistence adapter over the shared scoped SQLite transaction.
//!
//! The wrapper owns the Mycology codec and port implementation. The shared store
//! remains the sole transaction, schema and durable-outbox authority.

use cultureops_core::{
    ApplicationContext, LocalStorageScope, MycologyCultivationRegisterPort, OfflineSyncQueuePort,
    SyncOperationId,
};
use cultureops_mycology::{
    BiologicalCatalog, BiologicalStrainReference, CultivationCycle, CultivationCycleId,
    CultivationEventId, CultivationEventKind, CultivationRegister, CultureId, MaterialReference,
    Species, SpeciesId, Strain, StrainId, SubstrateId, SubstrateIngredient, SubstrateRecipe,
};
use cultureops_storage_sqlite::{SqliteLocalStore, SqliteStorageError, SqliteTransaction};
use serde_json::{json, Value};

/// Creates one cultivation cycle and queues its inoculation event atomically.
///
/// The caller supplies a locally cached, previously server-validated identity
/// only to construct the SQLite partition context. This function performs no
/// remote authorization and makes no network request.
pub fn create_cultivation_cycle(
    store: &SqliteLocalStore,
    context: &ApplicationContext,
    cycle_id: &str,
    culture_id: &str,
    material_reference: &str,
    event_id: &str,
    occurred_at: i64,
) -> Result<(), SqliteStorageError> {
    use cultureops_core::ApplicationTransaction;

    let scope = LocalStorageScope::from_context(context);
    let adapter = MycologySqliteStore::new(store);
    let mut transaction = store.begin_local(&scope)?;

    let mut register = adapter.load_cultivation_register(&mut transaction, context)?;
    let cycle = CultivationCycle::start(
        CultivationCycleId::parse(cycle_id).map_err(|_| invalid())?,
        CultureId::parse(culture_id).map_err(|_| invalid())?,
        MaterialReference::new(material_reference).map_err(|_| invalid())?,
        CultivationEventId::parse(event_id).map_err(|_| invalid())?,
        occurred_at,
    )
    .map_err(|_| invalid())?;
    register.register(cycle).map_err(|_| invalid())?;
    adapter.save_cultivation_register(&mut transaction, context, &register)?;
    transaction.commit()
}

/// Moves an incubating cycle into fruiting and queues the event atomically.
pub fn begin_cultivation_fruiting(
    store: &SqliteLocalStore,
    context: &ApplicationContext,
    cycle_id: &str,
    event_id: &str,
    occurred_at: i64,
) -> Result<(), SqliteStorageError> {
    use cultureops_core::ApplicationTransaction;

    let scope = LocalStorageScope::from_context(context);
    let adapter = MycologySqliteStore::new(store);
    let mut transaction = store.begin_local(&scope)?;

    let mut register = adapter.load_cultivation_register(&mut transaction, context)?;
    register
        .cycle_mut(&CultivationCycleId::parse(cycle_id).map_err(|_| invalid())?)
        .map_err(|_| invalid())?
        .begin_fruiting(
            CultivationEventId::parse(event_id).map_err(|_| invalid())?,
            occurred_at,
        )
        .map_err(|_| invalid())?;

    adapter.save_cultivation_register(&mut transaction, context, &register)?;
    transaction.commit()
}

/// Records one sequential harvest flush and queues its event atomically.
pub fn record_cultivation_harvest(
    store: &SqliteLocalStore,
    context: &ApplicationContext,
    cycle_id: &str,
    event_id: &str,
    flush_number: u32,
    fresh_weight_g: f64,
    occurred_at: i64,
) -> Result<(), SqliteStorageError> {
    use cultureops_core::ApplicationTransaction;

    let scope = LocalStorageScope::from_context(context);
    let adapter = MycologySqliteStore::new(store);
    let mut transaction = store.begin_local(&scope)?;

    let mut register = adapter.load_cultivation_register(&mut transaction, context)?;
    register
        .cycle_mut(&CultivationCycleId::parse(cycle_id).map_err(|_| invalid())?)
        .map_err(|_| invalid())?
        .record_harvest(
            CultivationEventId::parse(event_id).map_err(|_| invalid())?,
            flush_number,
            fresh_weight_g,
            occurred_at,
        )
        .map_err(|_| invalid())?;

    adapter.save_cultivation_register(&mut transaction, context, &register)?;
    transaction.commit()
}

/// Reports a contamination observation, quarantines the cycle and queues the event atomically.
pub fn report_cultivation_contamination(
    store: &SqliteLocalStore,
    context: &ApplicationContext,
    cycle_id: &str,
    event_id: &str,
    observation: &str,
    occurred_at: i64,
) -> Result<(), SqliteStorageError> {
    use cultureops_core::ApplicationTransaction;

    let scope = LocalStorageScope::from_context(context);
    let adapter = MycologySqliteStore::new(store);
    let mut transaction = store.begin_local(&scope)?;

    let mut register = adapter.load_cultivation_register(&mut transaction, context)?;
    register
        .cycle_mut(&CultivationCycleId::parse(cycle_id).map_err(|_| invalid())?)
        .map_err(|_| invalid())?
        .report_contamination(
            CultivationEventId::parse(event_id).map_err(|_| invalid())?,
            observation,
            occurred_at,
        )
        .map_err(|_| invalid())?;

    adapter.save_cultivation_register(&mut transaction, context, &register)?;
    transaction.commit()
}

/// Closes a cultivation cycle (including quarantine) and queues its event atomically.
pub fn close_cultivation_cycle(
    store: &SqliteLocalStore,
    context: &ApplicationContext,
    cycle_id: &str,
    event_id: &str,
    occurred_at: i64,
) -> Result<(), SqliteStorageError> {
    use cultureops_core::ApplicationTransaction;

    let scope = LocalStorageScope::from_context(context);
    let adapter = MycologySqliteStore::new(store);
    let mut transaction = store.begin_local(&scope)?;
    let mut register = adapter.load_cultivation_register(&mut transaction, context)?;
    register
        .cycle_mut(&CultivationCycleId::parse(cycle_id).map_err(|_| invalid())?)
        .map_err(|_| invalid())?
        .close(
            CultivationEventId::parse(event_id).map_err(|_| invalid())?,
            occurred_at,
        )
        .map_err(|_| invalid())?;
    adapter.save_cultivation_register(&mut transaction, context, &register)?;
    transaction.commit()
}

/// Aborts a cultivation cycle and queues its reason-bearing event atomically.
pub fn abort_cultivation_cycle(
    store: &SqliteLocalStore,
    context: &ApplicationContext,
    cycle_id: &str,
    event_id: &str,
    reason: Option<String>,
    occurred_at: i64,
) -> Result<(), SqliteStorageError> {
    use cultureops_core::ApplicationTransaction;

    let scope = LocalStorageScope::from_context(context);
    let adapter = MycologySqliteStore::new(store);
    let mut transaction = store.begin_local(&scope)?;
    let mut register = adapter.load_cultivation_register(&mut transaction, context)?;
    register
        .cycle_mut(&CultivationCycleId::parse(cycle_id).map_err(|_| invalid())?)
        .map_err(|_| invalid())?
        .abort(
            CultivationEventId::parse(event_id).map_err(|_| invalid())?,
            reason,
            occurred_at,
        )
        .map_err(|_| invalid())?;
    adapter.save_cultivation_register(&mut transaction, context, &register)?;
    transaction.commit()
}

/// Reads the current tenant's cultivation cycles for the Mycology UI.
///
/// The returned JSON is a read model only; event history remains append-only
/// and all tenant scoping is derived from the validated application context.
pub fn list_cultivation_cycles_json(
    store: &SqliteLocalStore,
    context: &ApplicationContext,
) -> Result<String, SqliteStorageError> {
    use cultureops_core::ApplicationTransaction;

    let scope = LocalStorageScope::from_context(context);
    let adapter = MycologySqliteStore::new(store);
    let mut transaction = store.begin_local(&scope)?;
    let register = adapter.load_cultivation_register(&mut transaction, context)?;
    let rows: Vec<Value> = register
        .cycles()
        .iter()
        .map(|cycle| {
            let status = match cycle.status() {
                cultureops_mycology::CultivationCycleStatus::Incubating => "incubating",
                cultureops_mycology::CultivationCycleStatus::Fruiting => "fruiting",
                cultureops_mycology::CultivationCycleStatus::Quarantined => "quarantined",
                cultureops_mycology::CultivationCycleStatus::Closed => "closed",
                cultureops_mycology::CultivationCycleStatus::Aborted => "aborted",
            };
            let events: Vec<Value> = cycle
                .events()
                .iter()
                .map(|event| {
                    json!({
                        "id": event.id().as_str(),
                        "occurred_at": event.occurred_at(),
                        "kind": encode_kind(event.kind()),
                    })
                })
                .collect();
            json!({
                "id": cycle.id().as_str(),
                "culture": cycle.inoculum_culture_id().as_str(),
                "material": cycle.substrate_material().as_str(),
                "status": status,
                "event_count": cycle.events().len(),
                "last_event_at": cycle.events().last().map(|event| event.occurred_at()),
                "last_flush": cycle.last_flush_number(),
                "events": events,
            })
        })
        .collect();
    let payload = serde_json::to_string(&rows).map_err(|_| invalid())?;
    transaction.commit()?;
    Ok(payload)
}

const BIOLOGICAL_CATALOG_RECORD_TYPE: &str = "mycology.biological-catalog.v1";

/// Saves a validated, immutable catalogue snapshot under an explicit version ID.
/// No species or strain records are seeded by this adapter.
pub fn save_biological_catalog_version(
    store: &SqliteLocalStore,
    context: &ApplicationContext,
    version_id: &str,
    catalog: &BiologicalCatalog,
) -> Result<(), SqliteStorageError> {
    use cultureops_core::ApplicationTransaction;

    if version_id.trim().is_empty() || version_id.chars().any(char::is_control) {
        return Err(invalid());
    }
    let scope = LocalStorageScope::from_context(context);
    let mut transaction = store.begin_local(&scope)?;
    transaction.ensure_bound_context_scope(context)?;
    let record_id = format!("version:{version_id}");
    let payload = encode_biological_catalog(catalog)?;
    match transaction.get_record(BIOLOGICAL_CATALOG_RECORD_TYPE, &record_id)? {
        Some(existing) if existing == payload => {}
        Some(_) => return Err(invalid()),
        None => transaction.upsert_record(BIOLOGICAL_CATALOG_RECORD_TYPE, &record_id, &payload)?,
    }
    transaction.commit()
}

/// Reads one catalogue snapshot from the caller's tenant partition.
pub fn load_biological_catalog_version(
    store: &SqliteLocalStore,
    context: &ApplicationContext,
    version_id: &str,
) -> Result<Option<BiologicalCatalog>, SqliteStorageError> {
    use cultureops_core::ApplicationTransaction;

    if version_id.trim().is_empty() || version_id.chars().any(char::is_control) {
        return Err(invalid());
    }
    let scope = LocalStorageScope::from_context(context);
    let transaction = store.begin_local(&scope)?;
    transaction.ensure_bound_context_scope(context)?;
    let record_id = format!("version:{version_id}");
    let catalog = transaction
        .get_record(BIOLOGICAL_CATALOG_RECORD_TYPE, &record_id)?
        .map(|payload| decode_biological_catalog(&payload))
        .transpose()?;
    transaction.commit()?;
    Ok(catalog)
}

/// Lists immutable catalogue version identifiers from the caller's tenant partition.
pub fn list_biological_catalog_versions(
    store: &SqliteLocalStore,
    context: &ApplicationContext,
) -> Result<Vec<String>, SqliteStorageError> {
    use cultureops_core::ApplicationTransaction;

    let scope = LocalStorageScope::from_context(context);
    let transaction = store.begin_local(&scope)?;
    transaction.ensure_bound_context_scope(context)?;
    let versions = transaction
        .list_records(BIOLOGICAL_CATALOG_RECORD_TYPE)?
        .into_iter()
        .filter_map(|(record_id, _)| {
            record_id
                .strip_prefix("version:")
                .filter(|version_id| !version_id.trim().is_empty())
                .map(str::to_owned)
        })
        .collect();
    transaction.commit()?;
    Ok(versions)
}

fn encode_biological_catalog(catalog: &BiologicalCatalog) -> Result<String, SqliteStorageError> {
    let species: Vec<Value> = catalog
        .species()
        .iter()
        .map(|item| {
            json!({
                "id": item.id.as_str(),
                "scientific_name": item.scientific_name
            })
        })
        .collect();
    let strains: Vec<Value> = catalog
        .strains()
        .iter()
        .map(|item| {
            json!({
                "id": item.id.as_str(),
                "species_id": item.species_id.as_str(),
                "designation": item.designation
            })
        })
        .collect();
    serde_json::to_string(&json!({
        "version": 1,
        "species": species,
        "strains": strains
    }))
    .map_err(|_| invalid())
}

fn decode_biological_catalog(payload: &str) -> Result<BiologicalCatalog, SqliteStorageError> {
    let value: Value = serde_json::from_str(payload).map_err(|_| invalid())?;
    if integer_field(&value, "version")? != 1 {
        return Err(invalid());
    }
    let species_rows = value
        .get("species")
        .and_then(Value::as_array)
        .ok_or_else(invalid)?;
    let strains_rows = value
        .get("strains")
        .and_then(Value::as_array)
        .ok_or_else(invalid)?;
    let species = species_rows
        .iter()
        .map(|row| {
            Ok(Species {
                id: SpeciesId::parse(string_field(row, "id")?).map_err(|_| invalid())?,
                scientific_name: string_field(row, "scientific_name")?.to_owned(),
            })
        })
        .collect::<Result<Vec<_>, SqliteStorageError>>()?;
    let strains = strains_rows
        .iter()
        .map(|row| {
            Ok(Strain {
                id: StrainId::parse(string_field(row, "id")?).map_err(|_| invalid())?,
                species_id: SpeciesId::parse(string_field(row, "species_id")?)
                    .map_err(|_| invalid())?,
                designation: string_field(row, "designation")?.to_owned(),
            })
        })
        .collect::<Result<Vec<_>, SqliteStorageError>>()?;
    BiologicalCatalog::new(species, strains).map_err(|_| invalid())
}

const SUBSTRATE_RECIPE_RECORD_TYPE: &str = "mycology.substrate-recipe.v1";

/// Persists an immutable Mycology-owned recipe in the caller's tenant partition.
/// Repeating the exact same write is idempotent; changing an existing recipe ID
/// is rejected so recipe history cannot be silently overwritten.
pub fn save_substrate_recipe(
    store: &SqliteLocalStore,
    context: &ApplicationContext,
    recipe: &SubstrateRecipe,
) -> Result<(), SqliteStorageError> {
    use cultureops_core::ApplicationTransaction;

    let scope = LocalStorageScope::from_context(context);
    let mut transaction = store.begin_local(&scope)?;
    transaction.ensure_bound_context_scope(context)?;
    let record_id = format!("recipe:{}", recipe.id().as_str());
    let payload = encode_substrate_recipe(recipe)?;
    match transaction.get_record(SUBSTRATE_RECIPE_RECORD_TYPE, &record_id)? {
        Some(existing) if existing == payload => {}
        Some(_) => return Err(invalid()),
        None => transaction.upsert_record(SUBSTRATE_RECIPE_RECORD_TYPE, &record_id, &payload)?,
    }
    transaction.commit()
}

/// Loads one immutable recipe from the active tenant partition only.
pub fn load_substrate_recipe(
    store: &SqliteLocalStore,
    context: &ApplicationContext,
    recipe_id: &str,
) -> Result<Option<SubstrateRecipe>, SqliteStorageError> {
    use cultureops_core::ApplicationTransaction;

    let id = SubstrateId::parse(recipe_id).map_err(|_| invalid())?;
    let scope = LocalStorageScope::from_context(context);
    let transaction = store.begin_local(&scope)?;
    transaction.ensure_bound_context_scope(context)?;
    let record_id = format!("recipe:{}", id.as_str());
    let recipe = transaction
        .get_record(SUBSTRATE_RECIPE_RECORD_TYPE, &record_id)?
        .map(|payload| decode_substrate_recipe(&payload))
        .transpose()?;
    transaction.commit()?;
    Ok(recipe)
}

fn encode_substrate_recipe(recipe: &SubstrateRecipe) -> Result<String, SqliteStorageError> {
    let ingredients: Vec<Value> = recipe
        .ingredients()
        .iter()
        .map(|ingredient| {
            json!({
                "material": ingredient.material().as_str(),
                "dry_mass_percent": ingredient.dry_mass_percent()
            })
        })
        .collect();
    serde_json::to_string(&json!({
        "version": 1,
        "id": recipe.id().as_str(),
        "name": recipe.name(),
        "ingredients": ingredients
    }))
    .map_err(|_| invalid())
}

fn decode_substrate_recipe(payload: &str) -> Result<SubstrateRecipe, SqliteStorageError> {
    let value: Value = serde_json::from_str(payload).map_err(|_| invalid())?;
    if integer_field(&value, "version")? != 1 {
        return Err(invalid());
    }
    let id = SubstrateId::parse(string_field(&value, "id")?).map_err(|_| invalid())?;
    let name = string_field(&value, "name")?.to_owned();
    let rows = value
        .get("ingredients")
        .and_then(Value::as_array)
        .ok_or_else(invalid)?;
    let ingredients = rows
        .iter()
        .map(|row| {
            let material =
                MaterialReference::new(string_field(row, "material")?).map_err(|_| invalid())?;
            let percentage = row
                .get("dry_mass_percent")
                .and_then(Value::as_f64)
                .ok_or_else(invalid)?;
            SubstrateIngredient::new(material, percentage).map_err(|_| invalid())
        })
        .collect::<Result<Vec<_>, _>>()?;
    SubstrateRecipe::new(id, name, ingredients).map_err(|_| invalid())
}

const RECORD_TYPE: &str = "mycology.cultivation-register.v1";
const RECORD_ID: &str = "current";

/// Product-owned view over the shared store. All operations use the caller's
/// existing transaction; this type never opens a connection or chooses a scope.
pub struct MycologySqliteStore<'a> {
    shared: &'a SqliteLocalStore,
}

impl<'a> MycologySqliteStore<'a> {
    pub fn new(shared: &'a SqliteLocalStore) -> Self {
        Self { shared }
    }
}

fn invalid() -> SqliteStorageError {
    SqliteStorageError::InvalidStoredCultivationRegister
}

fn string_field<'a>(value: &'a Value, key: &str) -> Result<&'a str, SqliteStorageError> {
    value.get(key).and_then(Value::as_str).ok_or_else(invalid)
}

fn integer_field(value: &Value, key: &str) -> Result<i64, SqliteStorageError> {
    value.get(key).and_then(Value::as_i64).ok_or_else(invalid)
}

fn encode_kind(kind: &CultivationEventKind) -> Value {
    match kind {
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

fn encode(register: &CultivationRegister) -> Result<String, SqliteStorageError> {
    let cycles: Vec<_> = register
        .cycles()
        .iter()
        .map(|cycle| {
            json!({
                "id": cycle.id().as_str(),
                "culture": cycle.inoculum_culture_id().as_str(),
                "material": cycle.substrate_material().as_str(),
                "biological_strain": cycle.biological_strain().map(|reference| json!({
                    "catalog_version_id": reference.catalog_version_id(),
                    "strain_id": reference.strain_id().as_str()
                })),
                "events": cycle.events().iter().map(|event| json!({
                    "id": event.id().as_str(),
                    "at": event.occurred_at(),
                    "kind": encode_kind(event.kind())
                })).collect::<Vec<_>>()
            })
        })
        .collect();
    serde_json::to_string(&json!({"version":2,"cycles":cycles})).map_err(|_| invalid())
}

/// Deterministic, injective idempotency key for one cycle event.
///
/// The cycle identifier is length-prefixed so delimiters inside either opaque
/// identifier cannot make two (cycle, event) pairs serialize to the same key.
fn operation_id_for_event(
    cycle_id: &str,
    event_id: &str,
) -> Result<SyncOperationId, SqliteStorageError> {
    SyncOperationId::parse(format!(
        "myco-cultivation:{}:{}:{}",
        cycle_id.len(),
        cycle_id,
        event_id
    ))
    .map_err(|_| invalid())
}

fn validate_append_only(
    previous: &CultivationRegister,
    next: &CultivationRegister,
) -> Result<(), SqliteStorageError> {
    // Existing cycles and event histories are immutable prefixes.
    for old_cycle in previous.cycles() {
        let new_cycle = next.cycle(old_cycle.id()).map_err(|_| invalid())?;
        if new_cycle.inoculum_culture_id().as_str() != old_cycle.inoculum_culture_id().as_str()
            || new_cycle.substrate_material().as_str() != old_cycle.substrate_material().as_str()
            || new_cycle.biological_strain() != old_cycle.biological_strain()
            || new_cycle.events().len() < old_cycle.events().len()
            || !new_cycle.events().starts_with(old_cycle.events())
        {
            return Err(invalid());
        }
    }
    Ok(())
}

fn decode(payload: &str) -> Result<CultivationRegister, SqliteStorageError> {
    let value: Value = serde_json::from_str(payload).map_err(|_| invalid())?;
    let version = value
        .get("version")
        .and_then(Value::as_u64)
        .ok_or_else(invalid)?;
    if version != 1 && version != 2 {
        return Err(invalid());
    }
    let rows = value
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
        if string_field(first.get("kind").ok_or_else(invalid)?, "type")? != "inoculated" {
            return Err(invalid());
        }
        let cycle_id =
            CultivationCycleId::parse(string_field(row, "id")?).map_err(|_| invalid())?;
        let culture_id = CultureId::parse(string_field(row, "culture")?).map_err(|_| invalid())?;
        let material =
            MaterialReference::new(string_field(row, "material")?).map_err(|_| invalid())?;
        let first_event_id =
            CultivationEventId::parse(string_field(first, "id")?).map_err(|_| invalid())?;
        let first_event_at = integer_field(first, "at")?;
        let biological_strain = match row.get("biological_strain") {
            None | Some(Value::Null) => None,
            Some(reference) if version == 2 => Some(
                BiologicalStrainReference::new(
                    string_field(reference, "catalog_version_id")?,
                    StrainId::parse(string_field(reference, "strain_id")?)
                        .map_err(|_| invalid())?,
                )
                .map_err(|_| invalid())?,
            ),
            Some(_) => return Err(invalid()),
        };
        let mut cycle = match biological_strain {
            Some(reference) => CultivationCycle::start_with_biological_strain(
                cycle_id,
                culture_id,
                material,
                reference,
                first_event_id,
                first_event_at,
            ),
            None => CultivationCycle::start(
                cycle_id,
                culture_id,
                material,
                first_event_id,
                first_event_at,
            ),
        }
        .map_err(|_| invalid())?;
        for event in events.iter().skip(1) {
            let id =
                CultivationEventId::parse(string_field(event, "id")?).map_err(|_| invalid())?;
            let at = integer_field(event, "at")?;
            let kind = event.get("kind").ok_or_else(invalid)?;
            match string_field(kind, "type")? {
                "inoculated" => return Err(invalid()),
                "fruiting" => cycle.begin_fruiting(id, at).map_err(|_| invalid())?,
                "harvest" => {
                    let flush = kind
                        .get("flush")
                        .and_then(Value::as_u64)
                        .and_then(|value| u32::try_from(value).ok())
                        .ok_or_else(invalid)?;
                    let weight = kind
                        .get("weight_g")
                        .and_then(Value::as_f64)
                        .ok_or_else(invalid)?;
                    cycle
                        .record_harvest(id, flush, weight, at)
                        .map_err(|_| invalid())?;
                }
                "contamination" => cycle
                    .report_contamination(id, string_field(kind, "observation")?, at)
                    .map_err(|_| invalid())?,
                "closed" => cycle.close(id, at).map_err(|_| invalid())?,
                "aborted" => {
                    let reason = match kind.get("reason") {
                        Some(Value::Null) => None,
                        Some(Value::String(value)) => Some(value.clone()),
                        _ => return Err(invalid()),
                    };
                    cycle.abort(id, reason, at).map_err(|_| invalid())?;
                }
                _ => return Err(invalid()),
            }
        }
        register.register(cycle).map_err(|_| invalid())?;
    }
    Ok(register)
}

impl MycologyCultivationRegisterPort<SqliteTransaction> for MycologySqliteStore<'_> {
    type Error = SqliteStorageError;

    fn load_cultivation_register(
        &self,
        transaction: &mut SqliteTransaction,
        context: &ApplicationContext,
    ) -> Result<CultivationRegister, Self::Error> {
        transaction.ensure_bound_context_scope(context)?;
        match transaction.get_record(RECORD_TYPE, RECORD_ID)? {
            Some(payload) => decode(&payload),
            None => Ok(CultivationRegister::new()),
        }
    }

    fn save_cultivation_register(
        &self,
        transaction: &mut SqliteTransaction,
        context: &ApplicationContext,
        next: &CultivationRegister,
    ) -> Result<(), Self::Error> {
        transaction.ensure_bound_context_scope(context)?;
        let previous = match transaction.get_record(RECORD_TYPE, RECORD_ID)? {
            Some(payload) => decode(&payload)?,
            None => CultivationRegister::new(),
        };

        validate_append_only(&previous, next)?;

        let scope = LocalStorageScope::from_context(context);
        for cycle in next.cycles() {
            let old_len = previous
                .cycle(cycle.id())
                .map(|old_cycle| old_cycle.events().len())
                .unwrap_or(0);
            for event in cycle.events().iter().skip(old_len) {
                let operation_id =
                    operation_id_for_event(cycle.id().as_str(), event.id().as_str())?;
                let operation = cultureops_core::mycology_cultivation_sync_operation(
                    operation_id,
                    scope.clone(),
                    cultureops_core::MycologyCultivationSyncPayload::new(cycle, event.clone()),
                )
                .map_err(|_| invalid())?;
                <SqliteLocalStore as OfflineSyncQueuePort<SqliteTransaction, String>>::enqueue(
                    self.shared,
                    transaction,
                    &scope,
                    operation,
                )?;
            }
        }

        transaction.upsert_record(RECORD_TYPE, RECORD_ID, &encode(next)?)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use cultureops_core::{ApplicationTransaction, OrganizationId, RequestId, UserId};
    use cultureops_mycology::CultivationCycleStatus;

    fn test_context() -> ApplicationContext {
        ApplicationContext::new(
            UserId::parse("myco-storage-test-user").unwrap(),
            OrganizationId::parse("myco-storage-test-org").unwrap(),
            RequestId::parse("myco-storage-test-request").unwrap(),
        )
    }

    fn test_path(label: &str) -> std::path::PathBuf {
        std::env::temp_dir().join(format!(
            "cultureops-myco-storage-{label}-{}-{}.sqlite",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ))
    }

    #[test]
    fn substrate_recipe_persistence_is_immutable_durable_and_tenant_scoped() {
        let path = test_path("substrate-recipe");
        let context = test_context();
        let store = SqliteLocalStore::open(&path).unwrap();
        let recipe = SubstrateRecipe::new(
            SubstrateId::parse("SUB-PERSIST-1").unwrap(),
            "Hardwood base",
            vec![
                SubstrateIngredient::new(MaterialReference::new("MAT-SAWDUST").unwrap(), 80.0)
                    .unwrap(),
                SubstrateIngredient::new(MaterialReference::new("MAT-BRAN").unwrap(), 15.0)
                    .unwrap(),
            ],
        )
        .unwrap();
        save_substrate_recipe(&store, &context, &recipe).unwrap();
        save_substrate_recipe(&store, &context, &recipe).unwrap();
        let restored = load_substrate_recipe(&store, &context, "SUB-PERSIST-1")
            .unwrap()
            .unwrap();
        assert_eq!(restored, recipe);
        assert_eq!(restored.unallocated_dry_mass_percent(), 5.0);

        let other_context = ApplicationContext::new(
            UserId::parse("myco-other-user").unwrap(),
            OrganizationId::parse("myco-other-org").unwrap(),
            RequestId::parse("myco-other-request").unwrap(),
        );
        assert!(
            load_substrate_recipe(&store, &other_context, "SUB-PERSIST-1")
                .unwrap()
                .is_none()
        );
        drop(store);
        let _ = std::fs::remove_file(&path);
        let _ = std::fs::remove_file(path.with_extension("sqlite-wal"));
        let _ = std::fs::remove_file(path.with_extension("sqlite-shm"));
    }

    #[test]
    fn substrate_recipe_persistence_rejects_overwriting_an_existing_identity() {
        let path = test_path("substrate-recipe-immutable");
        let context = test_context();
        let store = SqliteLocalStore::open(&path).unwrap();
        let original = SubstrateRecipe::new(
            SubstrateId::parse("SUB-IMMUTABLE").unwrap(),
            "Original",
            vec![
                SubstrateIngredient::new(MaterialReference::new("MAT-A").unwrap(), 100.0).unwrap(),
            ],
        )
        .unwrap();
        let changed = SubstrateRecipe::new(
            SubstrateId::parse("SUB-IMMUTABLE").unwrap(),
            "Changed",
            vec![
                SubstrateIngredient::new(MaterialReference::new("MAT-B").unwrap(), 100.0).unwrap(),
            ],
        )
        .unwrap();
        save_substrate_recipe(&store, &context, &original).unwrap();
        assert!(save_substrate_recipe(&store, &context, &changed).is_err());
        assert_eq!(
            load_substrate_recipe(&store, &context, "SUB-IMMUTABLE")
                .unwrap()
                .unwrap(),
            original
        );
        drop(store);
        let _ = std::fs::remove_file(&path);
        let _ = std::fs::remove_file(path.with_extension("sqlite-wal"));
        let _ = std::fs::remove_file(path.with_extension("sqlite-shm"));
    }

    fn sample_biological_catalog() -> BiologicalCatalog {
        BiologicalCatalog::new(
            vec![Species {
                id: SpeciesId::parse("SPECIES-TEST").unwrap(),
                scientific_name: "Test species".to_owned(),
            }],
            vec![Strain {
                id: StrainId::parse("STRAIN-TEST").unwrap(),
                species_id: SpeciesId::parse("SPECIES-TEST").unwrap(),
                designation: "TEST-DESIGNATION".to_owned(),
            }],
        )
        .unwrap()
    }

    #[test]
    fn biological_catalog_version_listing_is_sorted_and_tenant_scoped() {
        let path = test_path("biological-catalog-version-list");
        let context = test_context();
        let store = SqliteLocalStore::open(&path).unwrap();
        let catalog = sample_biological_catalog();

        save_biological_catalog_version(&store, &context, "v2", &catalog).unwrap();
        save_biological_catalog_version(&store, &context, "v1", &catalog).unwrap();

        assert_eq!(
            list_biological_catalog_versions(&store, &context).unwrap(),
            vec!["v1".to_owned(), "v2".to_owned()]
        );

        let other_context = ApplicationContext::new(
            UserId::parse("myco-other-user").unwrap(),
            OrganizationId::parse("myco-other-org").unwrap(),
            RequestId::parse("myco-other-request").unwrap(),
        );
        assert!(list_biological_catalog_versions(&store, &other_context)
            .unwrap()
            .is_empty());

        drop(store);
        let _ = std::fs::remove_file(&path);
        let _ = std::fs::remove_file(path.with_extension("sqlite-wal"));
        let _ = std::fs::remove_file(path.with_extension("sqlite-shm"));
    }

    #[test]
    fn biological_catalog_versions_persist_and_remain_tenant_scoped() {
        let path = test_path("biological-catalog");
        let context = test_context();
        let store = SqliteLocalStore::open(&path).unwrap();
        let catalog = sample_biological_catalog();

        save_biological_catalog_version(&store, &context, "v1", &catalog).unwrap();
        let restored = load_biological_catalog_version(&store, &context, "v1")
            .unwrap()
            .unwrap();
        assert_eq!(restored, catalog);

        let other_context = ApplicationContext::new(
            UserId::parse("myco-other-user").unwrap(),
            OrganizationId::parse("myco-other-org").unwrap(),
            RequestId::parse("myco-other-request").unwrap(),
        );
        assert!(
            load_biological_catalog_version(&store, &other_context, "v1")
                .unwrap()
                .is_none()
        );

        drop(store);
        let _ = std::fs::remove_file(&path);
        let _ = std::fs::remove_file(path.with_extension("sqlite-wal"));
        let _ = std::fs::remove_file(path.with_extension("sqlite-shm"));
    }

    #[test]
    fn biological_catalog_version_cannot_be_silently_replaced() {
        let path = test_path("biological-catalog-immutable");
        let context = test_context();
        let store = SqliteLocalStore::open(&path).unwrap();
        let catalog = sample_biological_catalog();
        save_biological_catalog_version(&store, &context, "v1", &catalog).unwrap();

        let changed = BiologicalCatalog::new(
            vec![Species {
                id: SpeciesId::parse("SPECIES-TEST").unwrap(),
                scientific_name: "Changed species".to_owned(),
            }],
            vec![],
        )
        .unwrap();
        assert!(save_biological_catalog_version(&store, &context, "v1", &changed).is_err());
        assert_eq!(
            load_biological_catalog_version(&store, &context, "v1")
                .unwrap()
                .unwrap(),
            catalog
        );

        drop(store);
        let _ = std::fs::remove_file(&path);
        let _ = std::fs::remove_file(path.with_extension("sqlite-wal"));
        let _ = std::fs::remove_file(path.with_extension("sqlite-shm"));
    }

    #[test]
    fn operation_ids_are_stable_and_collision_safe_for_delimiter_rich_identifiers() {
        let first = operation_id_for_event("A:1", "B").unwrap();
        let same_first = operation_id_for_event("A:1", "B").unwrap();
        let second = operation_id_for_event("A", "1:B").unwrap();

        assert_eq!(first, same_first);
        assert_ne!(first, second);
        assert_eq!(first.as_str(), "myco-cultivation:3:A:1:B");
        assert_eq!(second.as_str(), "myco-cultivation:1:A:1:B");
    }

    #[test]
    fn codec_round_trip_preserves_version_pinned_biological_strain() {
        use cultureops_mycology::BiologicalStrainReference;

        let cycle = CultivationCycle::start_with_biological_strain(
            CultivationCycleId::parse("CYC-STRAIN").unwrap(),
            CultureId::parse("CUL-STRAIN").unwrap(),
            MaterialReference::new("MAT-STRAIN").unwrap(),
            BiologicalStrainReference::new("catalog-v7", StrainId::parse("STRAIN-ALPHA").unwrap())
                .unwrap(),
            CultivationEventId::parse("EVT-STRAIN").unwrap(),
            10,
        )
        .unwrap();
        let mut register = CultivationRegister::new();
        register.register(cycle).unwrap();

        let encoded = encode(&register).unwrap();
        let restored = decode(&encoded).unwrap();
        let restored_cycle = restored
            .cycle(&CultivationCycleId::parse("CYC-STRAIN").unwrap())
            .unwrap();
        let provenance = restored_cycle.biological_strain().unwrap();

        assert_eq!(provenance.catalog_version_id(), "catalog-v7");
        assert_eq!(provenance.strain_id().as_str(), "STRAIN-ALPHA");
    }

    #[test]
    fn provenance_cycle_enqueues_a_durable_v2_outbox_operation() {
        let path = test_path("provenance-v2-outbox");
        let context = test_context();
        let scope = LocalStorageScope::from_context(&context);
        let cycle = CultivationCycle::start_with_biological_strain(
            CultivationCycleId::parse("CYC-PROVENANCE-OUTBOX").unwrap(),
            CultureId::parse("CUL-PROVENANCE-OUTBOX").unwrap(),
            MaterialReference::new("MAT-PROVENANCE-OUTBOX").unwrap(),
            BiologicalStrainReference::new("catalog-v7", StrainId::parse("strain-v7-1").unwrap())
                .unwrap(),
            CultivationEventId::parse("EVT-PROVENANCE-OUTBOX").unwrap(),
            100,
        )
        .unwrap();
        let mut register = CultivationRegister::new();
        register.register(cycle).unwrap();

        let store = SqliteLocalStore::open(&path).unwrap();
        let adapter = MycologySqliteStore::new(&store);
        let mut transaction = store.begin_local(&scope).unwrap();
        adapter
            .save_cultivation_register(&mut transaction, &context, &register)
            .unwrap();
        let pending = store.pending_entries(&mut transaction, &scope, 8).unwrap();
        assert_eq!(pending.len(), 1);
        let operation = pending[0].operation();
        let metadata = operation.payload_metadata().unwrap();
        assert_eq!(metadata.schema_version(), 2);
        assert!(operation
            .payload()
            .contains(r#""biological_catalog_version_id":"catalog-v7""#));
        assert!(operation
            .payload()
            .contains(r#""biological_strain_id":"strain-v7-1""#));
        transaction.commit().unwrap();

        let mut reopened_transaction = store.begin_local(&scope).unwrap();
        let restored = store
            .pending_entries(&mut reopened_transaction, &scope, 8)
            .unwrap();
        assert_eq!(restored.len(), 1);
        assert_eq!(
            restored[0]
                .operation()
                .payload_metadata()
                .unwrap()
                .schema_version(),
            2
        );
        assert_eq!(restored[0].operation().payload(), operation.payload());
        reopened_transaction.commit().unwrap();

        drop(store);
        let _ = std::fs::remove_file(&path);
        let _ = std::fs::remove_file(path.with_extension("sqlite-wal"));
        let _ = std::fs::remove_file(path.with_extension("sqlite-shm"));
    }

    #[test]
    fn decoder_keeps_legacy_version_one_cycles_without_biological_provenance() {
        let payload = json!({"version":1,"cycles":[{
            "id":"CYC-LEGACY","culture":"CUL-LEGACY","material":"MAT-LEGACY","events":[
                {"id":"EVT-LEGACY","at":10,"kind":{"type":"inoculated"}}
            ]
        }]});
        let restored = decode(&payload.to_string()).unwrap();
        let cycle = restored
            .cycle(&CultivationCycleId::parse("CYC-LEGACY").unwrap())
            .unwrap();

        assert!(cycle.biological_strain().is_none());
    }

    #[test]
    fn codec_round_trip_preserves_event_history_and_terminal_state() {
        let mut register = CultivationRegister::new();
        let mut cycle = CultivationCycle::start(
            CultivationCycleId::parse("CYC-1").unwrap(),
            CultureId::parse("CUL-1").unwrap(),
            MaterialReference::new("MAT-1").unwrap(),
            CultivationEventId::parse("EVT-1").unwrap(),
            10,
        )
        .unwrap();
        cycle
            .begin_fruiting(CultivationEventId::parse("EVT-2").unwrap(), 20)
            .unwrap();
        cycle
            .record_harvest(CultivationEventId::parse("EVT-3").unwrap(), 1, 1250.0, 30)
            .unwrap();
        cycle
            .close(CultivationEventId::parse("EVT-4").unwrap(), 40)
            .unwrap();
        register.register(cycle).unwrap();

        let restored = decode(&encode(&register).unwrap()).unwrap();
        let restored_cycle = restored
            .cycle(&CultivationCycleId::parse("CYC-1").unwrap())
            .unwrap();
        assert_eq!(restored_cycle.status(), CultivationCycleStatus::Closed);
        assert_eq!(restored_cycle.events().len(), 4);
    }

    fn register_with_identity(
        event_count: usize,
        culture_id: &str,
        material: &str,
    ) -> CultivationRegister {
        let mut cycle = CultivationCycle::start(
            CultivationCycleId::parse("CYC-APPEND").unwrap(),
            CultureId::parse(culture_id).unwrap(),
            MaterialReference::new(material).unwrap(),
            CultivationEventId::parse("EVT-1").unwrap(),
            10,
        )
        .unwrap();
        if event_count >= 2 {
            cycle
                .begin_fruiting(CultivationEventId::parse("EVT-2").unwrap(), 20)
                .unwrap();
        }
        if event_count >= 3 {
            cycle
                .record_harvest(CultivationEventId::parse("EVT-3").unwrap(), 1, 500.0, 30)
                .unwrap();
        }
        let mut register = CultivationRegister::new();
        register.register(cycle).unwrap();
        register
    }

    #[test]
    fn append_only_validation_rejects_cycle_deletion() {
        let previous = register_with_identity(1, "CUL-1", "MAT-1");
        let next = CultivationRegister::new();

        assert!(validate_append_only(&previous, &next).is_err());
    }

    #[test]
    fn append_only_validation_rejects_event_history_truncation() {
        let previous = register_with_identity(2, "CUL-1", "MAT-1");
        let next = register_with_identity(1, "CUL-1", "MAT-1");

        assert!(validate_append_only(&previous, &next).is_err());
    }

    #[test]
    fn append_only_validation_rejects_biological_provenance_changes() {
        use cultureops_mycology::BiologicalStrainReference;

        let previous_cycle = CultivationCycle::start_with_biological_strain(
            CultivationCycleId::parse("CYC-APPEND-STRAIN").unwrap(),
            CultureId::parse("CUL-1").unwrap(),
            MaterialReference::new("MAT-1").unwrap(),
            BiologicalStrainReference::new("catalog-v1", StrainId::parse("STRAIN-1").unwrap())
                .unwrap(),
            CultivationEventId::parse("EVT-1").unwrap(),
            10,
        )
        .unwrap();
        let changed_cycle = CultivationCycle::start_with_biological_strain(
            CultivationCycleId::parse("CYC-APPEND-STRAIN").unwrap(),
            CultureId::parse("CUL-1").unwrap(),
            MaterialReference::new("MAT-1").unwrap(),
            BiologicalStrainReference::new("catalog-v2", StrainId::parse("STRAIN-2").unwrap())
                .unwrap(),
            CultivationEventId::parse("EVT-1").unwrap(),
            10,
        )
        .unwrap();
        let mut previous = CultivationRegister::new();
        previous.register(previous_cycle).unwrap();
        let mut changed = CultivationRegister::new();
        changed.register(changed_cycle).unwrap();

        assert!(validate_append_only(&previous, &changed).is_err());
    }

    #[test]
    fn append_only_validation_accepts_a_valid_history_extension() {
        let previous = register_with_identity(1, "CUL-1", "MAT-1");
        let next = register_with_identity(3, "CUL-1", "MAT-1");

        assert!(validate_append_only(&previous, &next).is_ok());
    }

    #[test]
    fn append_only_validation_rejects_cycle_identity_changes() {
        let previous = register_with_identity(1, "CUL-1", "MAT-1");
        let changed_culture = register_with_identity(1, "CUL-2", "MAT-1");
        let changed_material = register_with_identity(1, "CUL-1", "MAT-2");

        assert!(validate_append_only(&previous, &changed_culture).is_err());
        assert!(validate_append_only(&previous, &changed_material).is_err());
    }

    #[test]
    fn decoder_rejects_non_chronological_history() {
        let payload = json!({"version":1,"cycles":[{
            "id":"CYC-1","culture":"CUL-1","material":"MAT-1","events":[
                {"id":"EVT-1","at":10,"kind":{"type":"inoculated"}},
                {"id":"EVT-2","at":9,"kind":{"type":"fruiting"}}
            ]
        }]});
        assert!(decode(&payload.to_string()).is_err());
    }
}

#[cfg(test)]
mod sqlite_integration_tests {
    use super::*;
    use cultureops_core::{
        ApplicationContext, ApplicationTransaction, LocalStorageScope, OrganizationId, RequestId,
        SyncEnqueueOutcome, SyncOperation, SyncOperationId, UserId,
    };

    fn test_context() -> ApplicationContext {
        ApplicationContext::new(
            UserId::parse("myco-sqlite-test-user").unwrap(),
            OrganizationId::parse("myco-sqlite-test-org").unwrap(),
            RequestId::parse("myco-sqlite-test-request").unwrap(),
        )
    }

    fn test_path(label: &str) -> std::path::PathBuf {
        std::env::temp_dir().join(format!(
            "cultureops-myco-{label}-{}-{}.sqlite",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ))
    }

    fn one_cycle_register() -> CultivationRegister {
        let cycle = CultivationCycle::start(
            CultivationCycleId::parse("CYC-1").unwrap(),
            CultureId::parse("CUL-1").unwrap(),
            MaterialReference::new("MAT-1").unwrap(),
            CultivationEventId::parse("EVT-1").unwrap(),
            10,
        )
        .unwrap();
        let mut register = CultivationRegister::new();
        register.register(cycle).unwrap();
        register
    }

    #[test]
    fn list_cultivation_cycles_returns_only_the_current_tenant_cycles() {
        let path = test_path("list-cycles");
        let context = test_context();
        let store = SqliteLocalStore::open(&path).unwrap();

        create_cultivation_cycle(
            &store,
            &context,
            "CYC-LIST-1",
            "CUL-1",
            "MAT-1",
            "EVT-LIST-1",
            100,
        )
        .unwrap();

        let listed = list_cultivation_cycles_json(&store, &context).unwrap();
        let payload: Value = serde_json::from_str(&listed).unwrap();
        assert_eq!(payload.as_array().unwrap().len(), 1);
        assert_eq!(payload[0]["id"], "CYC-LIST-1");
        assert_eq!(payload[0]["culture"], "CUL-1");
        assert_eq!(payload[0]["material"], "MAT-1");
        assert_eq!(payload[0]["status"], "incubating");
        assert_eq!(payload[0]["event_count"], 1);

        let other_context = ApplicationContext::new(
            UserId::parse("myco-other-user").unwrap(),
            OrganizationId::parse("myco-other-org").unwrap(),
            RequestId::parse("myco-other-request").unwrap(),
        );
        let other_tenant_cycles = list_cultivation_cycles_json(&store, &other_context).unwrap();
        let other_tenant_payload: Value = serde_json::from_str(&other_tenant_cycles).unwrap();
        assert!(other_tenant_payload.as_array().unwrap().is_empty());

        drop(store);
        let _ = std::fs::remove_file(&path);
        let _ = std::fs::remove_file(path.with_extension("sqlite-wal"));
        let _ = std::fs::remove_file(path.with_extension("sqlite-shm"));
    }

    #[test]
    fn begin_fruiting_commits_cycle_transition_and_outbox_event_atomically() {
        let path = test_path("begin-fruiting");
        let context = test_context();
        let store = SqliteLocalStore::open(&path).unwrap();

        create_cultivation_cycle(
            &store,
            &context,
            "CYC-FRUIT-1",
            "CUL-1",
            "MAT-1",
            "EVT-FRUIT-1",
            100,
        )
        .unwrap();

        begin_cultivation_fruiting(&store, &context, "CYC-FRUIT-1", "EVT-FRUIT-2", 200).unwrap();

        let listed: Value =
            serde_json::from_str(&list_cultivation_cycles_json(&store, &context).unwrap()).unwrap();
        assert_eq!(listed[0]["status"], "fruiting");
        assert_eq!(listed[0]["event_count"], 2);

        let scope = LocalStorageScope::from_context(&context);
        let operation_id =
            SyncOperationId::parse("myco-cultivation:11:CYC-FRUIT-1:EVT-FRUIT-2").unwrap();
        let mut transaction = store.begin_local(&scope).unwrap();
        assert!(store
            .sync_operation_phase(&mut transaction, &scope, &operation_id)
            .unwrap()
            .is_some());
        transaction.commit().unwrap();

        assert!(
            begin_cultivation_fruiting(&store, &context, "CYC-FRUIT-1", "EVT-FRUIT-2", 300,)
                .is_err()
        );

        let after_duplicate: Value =
            serde_json::from_str(&list_cultivation_cycles_json(&store, &context).unwrap()).unwrap();
        assert_eq!(after_duplicate[0]["event_count"], 2);

        drop(store);
        let _ = std::fs::remove_file(&path);
        let _ = std::fs::remove_file(path.with_extension("sqlite-wal"));
        let _ = std::fs::remove_file(path.with_extension("sqlite-shm"));
    }

    #[test]
    fn record_harvest_appends_sequential_flush_and_outbox_atomically() {
        let path = test_path("record-harvest");
        let context = test_context();
        let store = SqliteLocalStore::open(&path).unwrap();

        create_cultivation_cycle(
            &store,
            &context,
            "CYC-HARVEST-1",
            "CUL-1",
            "MAT-1",
            "EVT-HARVEST-1",
            100,
        )
        .unwrap();
        begin_cultivation_fruiting(&store, &context, "CYC-HARVEST-1", "EVT-HARVEST-2", 200)
            .unwrap();

        record_cultivation_harvest(
            &store,
            &context,
            "CYC-HARVEST-1",
            "EVT-HARVEST-3",
            1,
            1250.0,
            300,
        )
        .unwrap();

        let listed: Value =
            serde_json::from_str(&list_cultivation_cycles_json(&store, &context).unwrap()).unwrap();
        assert_eq!(listed[0]["last_flush"], 1);
        assert_eq!(listed[0]["event_count"], 3);

        let scope = LocalStorageScope::from_context(&context);
        let operation_id = operation_id_for_event("CYC-HARVEST-1", "EVT-HARVEST-3").unwrap();
        let mut transaction = store.begin_local(&scope).unwrap();
        assert!(store
            .sync_operation_phase(&mut transaction, &scope, &operation_id)
            .unwrap()
            .is_some());
        transaction.commit().unwrap();

        assert!(record_cultivation_harvest(
            &store,
            &context,
            "CYC-HARVEST-1",
            "EVT-HARVEST-4",
            3,
            500.0,
            400,
        )
        .is_err());

        let after_invalid: Value =
            serde_json::from_str(&list_cultivation_cycles_json(&store, &context).unwrap()).unwrap();
        assert_eq!(after_invalid[0]["last_flush"], 1);
        assert_eq!(after_invalid[0]["event_count"], 3);

        drop(store);
        let _ = std::fs::remove_file(&path);
        let _ = std::fs::remove_file(path.with_extension("sqlite-wal"));
        let _ = std::fs::remove_file(path.with_extension("sqlite-shm"));
    }

    #[test]
    fn contamination_report_quarantines_cycle_and_queues_event_atomically() {
        let path = test_path("contamination-report");
        let context = test_context();
        let store = SqliteLocalStore::open(&path).unwrap();

        create_cultivation_cycle(
            &store,
            &context,
            "CYC-CONTAM-1",
            "CUL-1",
            "MAT-1",
            "EVT-CONTAM-1",
            100,
        )
        .unwrap();
        begin_cultivation_fruiting(&store, &context, "CYC-CONTAM-1", "EVT-CONTAM-2", 200).unwrap();

        report_cultivation_contamination(
            &store,
            &context,
            "CYC-CONTAM-1",
            "EVT-CONTAM-3",
            "green growth observed on substrate",
            300,
        )
        .unwrap();

        let listed: Value =
            serde_json::from_str(&list_cultivation_cycles_json(&store, &context).unwrap()).unwrap();
        assert_eq!(listed[0]["status"], "quarantined");
        assert_eq!(listed[0]["event_count"], 3);

        let scope = LocalStorageScope::from_context(&context);
        let operation_id = operation_id_for_event("CYC-CONTAM-1", "EVT-CONTAM-3").unwrap();
        let mut transaction = store.begin_local(&scope).unwrap();
        assert!(store
            .sync_operation_phase(&mut transaction, &scope, &operation_id)
            .unwrap()
            .is_some());
        transaction.commit().unwrap();

        assert!(record_cultivation_harvest(
            &store,
            &context,
            "CYC-CONTAM-1",
            "EVT-CONTAM-4",
            1,
            100.0,
            400,
        )
        .is_err());
        let after_rejected_harvest: Value =
            serde_json::from_str(&list_cultivation_cycles_json(&store, &context).unwrap()).unwrap();
        assert_eq!(after_rejected_harvest[0]["event_count"], 3);

        drop(store);
        let _ = std::fs::remove_file(&path);
        let _ = std::fs::remove_file(path.with_extension("sqlite-wal"));
        let _ = std::fs::remove_file(path.with_extension("sqlite-shm"));
    }

    #[test]
    fn aborting_quarantined_cycle_appends_reason_and_outbox_atomically() {
        let path = test_path("abort-quarantined-cycle");
        let context = test_context();
        let store = SqliteLocalStore::open(&path).unwrap();

        create_cultivation_cycle(
            &store,
            &context,
            "CYC-ABORT-1",
            "CUL-1",
            "MAT-1",
            "EVT-ABORT-1",
            100,
        )
        .unwrap();
        begin_cultivation_fruiting(&store, &context, "CYC-ABORT-1", "EVT-ABORT-2", 200).unwrap();
        report_cultivation_contamination(
            &store,
            &context,
            "CYC-ABORT-1",
            "EVT-ABORT-3",
            "green growth observed",
            300,
        )
        .unwrap();

        abort_cultivation_cycle(
            &store,
            &context,
            "CYC-ABORT-1",
            "EVT-ABORT-4",
            Some("contamination confirmed".to_owned()),
            400,
        )
        .unwrap();

        let listed: Value =
            serde_json::from_str(&list_cultivation_cycles_json(&store, &context).unwrap()).unwrap();
        assert_eq!(listed[0]["status"], "aborted");
        assert_eq!(listed[0]["event_count"], 4);
        assert_eq!(listed[0]["last_event_at"], 400);
        assert_eq!(listed[0]["events"].as_array().unwrap().len(), 4);
        assert_eq!(listed[0]["events"][3]["kind"]["type"], "aborted");
        assert_eq!(
            listed[0]["events"][3]["kind"]["reason"],
            "contamination confirmed"
        );
        assert!(
            abort_cultivation_cycle(&store, &context, "CYC-ABORT-1", "EVT-ABORT-5", None, 500,)
                .is_err()
        );

        let scope = LocalStorageScope::from_context(&context);
        let operation_id = operation_id_for_event("CYC-ABORT-1", "EVT-ABORT-4").unwrap();
        let mut transaction = store.begin_local(&scope).unwrap();
        assert!(store
            .sync_operation_phase(&mut transaction, &scope, &operation_id)
            .unwrap()
            .is_some());
        transaction.commit().unwrap();

        drop(store);
        let _ = std::fs::remove_file(&path);
        let _ = std::fs::remove_file(path.with_extension("sqlite-wal"));
        let _ = std::fs::remove_file(path.with_extension("sqlite-shm"));
    }

    #[test]
    fn closing_quarantined_cycle_appends_closure_and_outbox_atomically() {
        let path = test_path("close-quarantined-cycle");
        let context = test_context();
        let store = SqliteLocalStore::open(&path).unwrap();

        create_cultivation_cycle(
            &store,
            &context,
            "CYC-CLOSE-1",
            "CUL-1",
            "MAT-1",
            "EVT-CLOSE-1",
            100,
        )
        .unwrap();
        begin_cultivation_fruiting(&store, &context, "CYC-CLOSE-1", "EVT-CLOSE-2", 200).unwrap();
        report_cultivation_contamination(
            &store,
            &context,
            "CYC-CLOSE-1",
            "EVT-CLOSE-3",
            "green growth observed",
            300,
        )
        .unwrap();

        close_cultivation_cycle(&store, &context, "CYC-CLOSE-1", "EVT-CLOSE-4", 400).unwrap();

        let listed: Value =
            serde_json::from_str(&list_cultivation_cycles_json(&store, &context).unwrap()).unwrap();
        assert_eq!(listed[0]["status"], "closed");
        assert_eq!(listed[0]["event_count"], 4);
        assert!(
            close_cultivation_cycle(&store, &context, "CYC-CLOSE-1", "EVT-CLOSE-5", 500,).is_err()
        );

        let scope = LocalStorageScope::from_context(&context);
        let operation_id = operation_id_for_event("CYC-CLOSE-1", "EVT-CLOSE-4").unwrap();
        let mut transaction = store.begin_local(&scope).unwrap();
        assert!(store
            .sync_operation_phase(&mut transaction, &scope, &operation_id)
            .unwrap()
            .is_some());
        transaction.commit().unwrap();

        drop(store);
        let _ = std::fs::remove_file(&path);
        let _ = std::fs::remove_file(path.with_extension("sqlite-wal"));
        let _ = std::fs::remove_file(path.with_extension("sqlite-shm"));
    }

    #[test]
    fn create_cultivation_cycle_commits_register_and_outbox_together() {
        let path = test_path("create-cycle-command");
        let context = test_context();
        let store = SqliteLocalStore::open(&path).unwrap();

        create_cultivation_cycle(
            &store,
            &context,
            "CYC-COMMAND-1",
            "CUL-1",
            "MAT-1",
            "EVT-COMMAND-1",
            100,
        )
        .unwrap();

        let scope = LocalStorageScope::from_context(&context);
        let adapter = MycologySqliteStore::new(&store);
        let mut transaction = store.begin_local(&scope).unwrap();
        let register = adapter
            .load_cultivation_register(&mut transaction, &context)
            .unwrap();
        assert_eq!(register.cycles().len(), 1);
        assert_eq!(register.cycles()[0].id().as_str(), "CYC-COMMAND-1");

        let operation_id =
            SyncOperationId::parse("myco-cultivation:13:CYC-COMMAND-1:EVT-COMMAND-1").unwrap();
        assert!(store
            .sync_operation_phase(&mut transaction, &scope, &operation_id)
            .unwrap()
            .is_some());
        transaction.commit().unwrap();

        drop(store);
        let _ = std::fs::remove_file(&path);
        let _ = std::fs::remove_file(path.with_extension("sqlite-wal"));
        let _ = std::fs::remove_file(path.with_extension("sqlite-shm"));
    }

    #[test]
    fn create_cultivation_cycle_rejects_duplicate_without_adding_an_outbox_event() {
        let path = test_path("duplicate-cycle-command");
        let context = test_context();
        let store = SqliteLocalStore::open(&path).unwrap();

        create_cultivation_cycle(
            &store,
            &context,
            "CYC-DUP",
            "CUL-1",
            "MAT-1",
            "EVT-DUP-1",
            100,
        )
        .unwrap();
        assert!(create_cultivation_cycle(
            &store,
            &context,
            "CYC-DUP",
            "CUL-1",
            "MAT-1",
            "EVT-DUP-2",
            200,
        )
        .is_err());

        let scope = LocalStorageScope::from_context(&context);
        let mut transaction = store.begin_local(&scope).unwrap();
        let second_event = SyncOperationId::parse("myco-cultivation:7:CYC-DUP:EVT-DUP-2").unwrap();
        assert!(store
            .sync_operation_phase(&mut transaction, &scope, &second_event)
            .unwrap()
            .is_none());
        transaction.commit().unwrap();

        drop(store);
        let _ = std::fs::remove_file(&path);
        let _ = std::fs::remove_file(path.with_extension("sqlite-wal"));
        let _ = std::fs::remove_file(path.with_extension("sqlite-shm"));
    }

    #[test]
    fn committed_register_and_outbox_survive_database_reopen() {
        let path = test_path("reopen");
        let context = test_context();
        let scope = LocalStorageScope::from_context(&context);
        let register = one_cycle_register();

        {
            let store = SqliteLocalStore::open(&path).unwrap();
            let adapter = MycologySqliteStore::new(&store);
            let mut transaction = store.begin_local(&scope).unwrap();
            adapter
                .save_cultivation_register(&mut transaction, &context, &register)
                .unwrap();
            transaction.commit().unwrap();
        }

        {
            let store = SqliteLocalStore::open(&path).unwrap();
            let adapter = MycologySqliteStore::new(&store);
            let mut transaction = store.begin_local(&scope).unwrap();
            let restored = adapter
                .load_cultivation_register(&mut transaction, &context)
                .unwrap();
            assert_eq!(restored.cycles().len(), 1);
            let operation_id = SyncOperationId::parse("myco-cultivation:5:CYC-1:EVT-1").unwrap();
            assert!(store
                .sync_operation_phase(&mut transaction, &scope, &operation_id)
                .unwrap()
                .is_some());
            transaction.commit().unwrap();
        }

        let _ = std::fs::remove_file(&path);
        let _ = std::fs::remove_file(path.with_extension("sqlite-wal"));
        let _ = std::fs::remove_file(path.with_extension("sqlite-shm"));
    }

    #[test]
    fn outbox_enqueue_failure_rolls_back_prior_event_and_register_writes() {
        let path = test_path("enqueue-failure");
        let context = test_context();
        let scope = LocalStorageScope::from_context(&context);
        let mut cycle = CultivationCycle::start(
            CultivationCycleId::parse("CYC-1").unwrap(),
            CultureId::parse("CUL-1").unwrap(),
            MaterialReference::new("MAT-1").unwrap(),
            CultivationEventId::parse("EVT-1").unwrap(),
            10,
        )
        .unwrap();
        cycle
            .begin_fruiting(CultivationEventId::parse("EVT-2").unwrap(), 20)
            .unwrap();
        let mut register = CultivationRegister::new();
        register.register(cycle).unwrap();

        {
            let store = SqliteLocalStore::open(&path).unwrap();
            let mut transaction = store.begin_local(&scope).unwrap();
            let conflicting_id = operation_id_for_event("CYC-1", "EVT-2").unwrap();
            let conflicting_operation = SyncOperation::new(
                conflicting_id,
                scope.clone(),
                "conflicting-existing-payload".to_owned(),
            );
            assert_eq!(
                <SqliteLocalStore as OfflineSyncQueuePort<SqliteTransaction, String>>::enqueue(
                    &store,
                    &mut transaction,
                    &scope,
                    conflicting_operation,
                )
                .unwrap(),
                SyncEnqueueOutcome::Queued
            );
            transaction.commit().unwrap();
        }

        {
            let store = SqliteLocalStore::open(&path).unwrap();
            let adapter = MycologySqliteStore::new(&store);
            let mut transaction = store.begin_local(&scope).unwrap();
            assert!(matches!(
                adapter.save_cultivation_register(&mut transaction, &context, &register),
                Err(SqliteStorageError::SyncOperationPayloadMismatch)
            ));
            // Event 1 was enqueued before event 2 failed. Dropping this transaction
            // must roll back event 1 and the register while preserving the pre-existing row.
        }

        {
            let store = SqliteLocalStore::open(&path).unwrap();
            let adapter = MycologySqliteStore::new(&store);
            let mut transaction = store.begin_local(&scope).unwrap();
            let restored = adapter
                .load_cultivation_register(&mut transaction, &context)
                .unwrap();
            assert!(restored.cycles().is_empty());

            let first_event = operation_id_for_event("CYC-1", "EVT-1").unwrap();
            let conflicting_event = operation_id_for_event("CYC-1", "EVT-2").unwrap();
            assert!(store
                .sync_operation_phase(&mut transaction, &scope, &first_event)
                .unwrap()
                .is_none());
            assert!(store
                .sync_operation_phase(&mut transaction, &scope, &conflicting_event)
                .unwrap()
                .is_some());
            transaction.commit().unwrap();
        }

        let _ = std::fs::remove_file(&path);
        let _ = std::fs::remove_file(path.with_extension("sqlite-wal"));
        let _ = std::fs::remove_file(path.with_extension("sqlite-shm"));
    }

    #[test]
    fn cultivation_register_is_partitioned_by_user_and_organization() {
        let path = test_path("partition-isolation");
        let owner = test_context();
        let owner_scope = LocalStorageScope::from_context(&owner);
        let register = one_cycle_register();

        {
            let store = SqliteLocalStore::open(&path).unwrap();
            let adapter = MycologySqliteStore::new(&store);
            let mut transaction = store.begin_local(&owner_scope).unwrap();
            adapter
                .save_cultivation_register(&mut transaction, &owner, &register)
                .unwrap();
            transaction.commit().unwrap();
        }

        let foreign_contexts = [
            ApplicationContext::new(
                UserId::parse("myco-other-user").unwrap(),
                OrganizationId::parse("myco-sqlite-test-org").unwrap(),
                RequestId::parse("myco-other-user-request").unwrap(),
            ),
            ApplicationContext::new(
                UserId::parse("myco-sqlite-test-user").unwrap(),
                OrganizationId::parse("myco-other-org").unwrap(),
                RequestId::parse("myco-other-org-request").unwrap(),
            ),
        ];

        let store = SqliteLocalStore::open(&path).unwrap();
        let adapter = MycologySqliteStore::new(&store);
        for foreign_context in foreign_contexts {
            let foreign_scope = LocalStorageScope::from_context(&foreign_context);
            let mut transaction = store.begin_local(&foreign_scope).unwrap();
            let isolated = adapter
                .load_cultivation_register(&mut transaction, &foreign_context)
                .unwrap();
            assert!(
                isolated.cycles().is_empty(),
                "a different user or organization must not observe the owner's cultivation cycles"
            );
            transaction.commit().unwrap();
        }

        let mut owner_transaction = store.begin_local(&owner_scope).unwrap();
        let owner_register = adapter
            .load_cultivation_register(&mut owner_transaction, &owner)
            .unwrap();
        assert_eq!(owner_register.cycles().len(), 1);
        owner_transaction.commit().unwrap();

        drop(store);
        let _ = std::fs::remove_file(&path);
        let _ = std::fs::remove_file(path.with_extension("sqlite-wal"));
        let _ = std::fs::remove_file(path.with_extension("sqlite-shm"));
    }

    #[test]
    fn adapter_rejects_a_context_outside_the_transaction_scope() {
        let path = test_path("scope");
        let context = test_context();
        let foreign_context = ApplicationContext::new(
            UserId::parse("myco-foreign-user").unwrap(),
            OrganizationId::parse("myco-sqlite-test-org").unwrap(),
            RequestId::parse("myco-foreign-request").unwrap(),
        );
        let scope = LocalStorageScope::from_context(&context);
        let store = SqliteLocalStore::open(&path).unwrap();
        let adapter = MycologySqliteStore::new(&store);
        let mut transaction = store.begin_local(&scope).unwrap();

        assert!(matches!(
            adapter.load_cultivation_register(&mut transaction, &foreign_context),
            Err(SqliteStorageError::ContextScopeMismatch)
        ));

        drop(transaction);
        drop(store);
        let _ = std::fs::remove_file(&path);
        let _ = std::fs::remove_file(path.with_extension("sqlite-wal"));
        let _ = std::fs::remove_file(path.with_extension("sqlite-shm"));
    }
}
