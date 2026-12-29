//! Scoped SQLite persistence for Mycology cultivation cycles.
use crate::{SqliteStorageError, SqliteTransaction};
use cultureops_mycology::{
    CultivationCycle, CultivationCycleId, CultivationEventId, CultivationEventKind,
    CultivationRegister, CultureId, MaterialReference,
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

impl cultureops_core::MycologyCultivationRegisterPort<SqliteTransaction>
    for crate::SqliteLocalStore
{
    type Error = SqliteStorageError;

    fn load_cultivation_register(
        &self,
        transaction: &mut SqliteTransaction,
        context: &cultureops_core::ApplicationContext,
    ) -> Result<CultivationRegister, Self::Error> {
        ensure_cultivation_context(transaction, context)?;
        transaction.load_mycology_cultivation_register()
    }

    fn save_cultivation_register(
        &self,
        transaction: &mut SqliteTransaction,
        context: &cultureops_core::ApplicationContext,
        register: &CultivationRegister,
    ) -> Result<(), Self::Error> {
        ensure_cultivation_context(transaction, context)?;
        let previous = transaction.load_mycology_cultivation_register()?;
        enqueue_new_cultivation_events(self, transaction, context, &previous, register)?;
        transaction.save_mycology_cultivation_register(register)
    }
}

fn enqueue_new_cultivation_events(
    store: &crate::SqliteLocalStore,
    transaction: &mut SqliteTransaction,
    context: &cultureops_core::ApplicationContext,
    previous: &CultivationRegister,
    next: &CultivationRegister,
) -> Result<(), SqliteStorageError> {
    use cultureops_core::{LocalStorageScope, OfflineSyncQueuePort, SyncOperationId};

    // Existing cycles and their event histories are append-only. A local update
    // may add events, but it may not rewrite or remove previously stored facts.
    for old_cycle in previous.cycles() {
        let new_cycle = next.cycle(old_cycle.id()).map_err(|_| invalid())?;
        if new_cycle.events().len() < old_cycle.events().len()
            || !new_cycle.events().starts_with(old_cycle.events())
        {
            return Err(invalid());
        }
    }

    let scope = LocalStorageScope::from_context(context);
    for cycle in next.cycles() {
        let previous_event_count = previous
            .cycle(cycle.id())
            .map(|old_cycle| old_cycle.events().len())
            .unwrap_or(0);
        for event in cycle.events().iter().skip(previous_event_count) {
            let cycle_id = cycle.id().as_str();
            let event_id = event.id().as_str();
            // Length-prefixing makes the derived id collision-free even when
            // either caller-provided identifier contains punctuation.
            let operation_id = format!(
                "myco-cultivation:{}:{}:{}",
                cycle_id.len(),
                cycle_id,
                event_id
            );
            let operation = cultureops_core::mycology_cultivation_sync_operation_v1(
                SyncOperationId::parse(operation_id)
                    .map_err(|_| SqliteStorageError::InvalidStoredCultivationRegister)?,
                scope.clone(),
                cultureops_core::MycologyCultivationSyncPayload::new(cycle, event.clone()),
            )
            .map_err(|_| SqliteStorageError::InvalidStoredCultivationRegister)?;
            <crate::SqliteLocalStore as OfflineSyncQueuePort<SqliteTransaction, String>>::enqueue(
                store,
                transaction,
                &scope,
                operation,
            )?;
        }
    }
    Ok(())
}

fn ensure_cultivation_context(
    transaction: &SqliteTransaction,
    context: &cultureops_core::ApplicationContext,
) -> Result<(), SqliteStorageError> {
    if transaction.user_id != context.user_id().as_str()
        || transaction.organization_id != context.organization_id().as_str()
    {
        return Err(SqliteStorageError::ContextScopeMismatch);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use cultureops_mycology::CultivationCycleStatus;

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
    fn enqueue_payload_mismatch_rolls_back_the_register_write() {
        use crate::SqliteLocalStore;
        use cultureops_core::{
            ApplicationContext, ApplicationTransaction, ApplicationUnitOfWork, LocalStorageScope,
            MycologyCultivationRegisterPort, OfflineSyncQueuePort, OrganizationId, RequestId,
            SyncOperation, SyncOperationId, UserId,
        };

        let path = std::env::temp_dir().join(format!(
            "cultureops-mycology-outbox-rollback-{}-{}.sqlite",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let store = SqliteLocalStore::open(&path).unwrap();
        let context = ApplicationContext::new(
            UserId::parse("outbox-rollback-user").unwrap(),
            OrganizationId::parse("outbox-rollback-org").unwrap(),
            RequestId::parse("outbox-rollback-request").unwrap(),
        );
        let scope = LocalStorageScope::from_context(&context);
        let operation_id =
            SyncOperationId::parse("myco-cultivation:12:CYC-ROLLBACK:EVT-ROLLBACK").unwrap();

        let mut seed = store.begin(&context).unwrap();
        <SqliteLocalStore as OfflineSyncQueuePort<SqliteTransaction, String>>::enqueue(
            &store,
            &mut seed,
            &scope,
            SyncOperation::new(
                operation_id,
                scope.clone(),
                "deliberately-different-payload".to_owned(),
            ),
        )
        .unwrap();
        ApplicationTransaction::commit(seed).unwrap();

        let mut register = CultivationRegister::new();
        register
            .register(
                CultivationCycle::start(
                    CultivationCycleId::parse("CYC-ROLLBACK").unwrap(),
                    CultureId::parse("CUL-ROLLBACK").unwrap(),
                    MaterialReference::new("MAT-ROLLBACK").unwrap(),
                    CultivationEventId::parse("EVT-ROLLBACK").unwrap(),
                    10,
                )
                .unwrap(),
            )
            .unwrap();

        {
            let mut transaction = store.begin(&context).unwrap();
            assert!(matches!(
                store.save_cultivation_register(&mut transaction, &context, &register),
                Err(SqliteStorageError::SyncOperationPayloadMismatch)
            ));
        }

        let mut verify = store.begin(&context).unwrap();
        assert!(store
            .load_cultivation_register(&mut verify, &context)
            .unwrap()
            .cycles()
            .is_empty());
        let pending =
            <SqliteLocalStore as OfflineSyncQueuePort<SqliteTransaction, String>>::pending(
                &store,
                &mut verify,
                &scope,
                10,
            )
            .unwrap();
        assert_eq!(pending.len(), 1);
        assert_eq!(pending[0].payload(), "deliberately-different-payload");
        ApplicationTransaction::commit(verify).unwrap();

        drop(store);
        let _ = std::fs::remove_file(&path);
        let _ = std::fs::remove_file(path.with_extension("sqlite-wal"));
        let _ = std::fs::remove_file(path.with_extension("sqlite-shm"));
    }

    #[test]
    fn decoder_rejects_non_chronological_history() {
        let v = json!({"version":1,"cycles":[{"id":"CYC-1","culture":"CUL-1","material":"MAT-1","events":[{"id":"EVT-1","at":10,"kind":{"type":"inoculated"}},{"id":"EVT-2","at":9,"kind":{"type":"fruiting"}}]}]});
        assert!(decode(&v.to_string()).is_err());
    }

    #[test]
    fn application_port_round_trips_register_inside_context_bound_transaction() {
        use crate::SqliteLocalStore;
        use cultureops_core::{
            ApplicationContext, ApplicationTransaction, ApplicationUnitOfWork, LocalStorageScope,
            MycologyCultivationRegisterPort, OfflineSyncQueuePort, OrganizationId, RequestId,
            UserId,
        };

        let path = std::env::temp_dir().join(format!(
            "cultureops-mycology-port-{}-{}.sqlite",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let store = SqliteLocalStore::open(&path).unwrap();
        let context = ApplicationContext::new(
            UserId::parse("port-user").unwrap(),
            OrganizationId::parse("port-org").unwrap(),
            RequestId::parse("port-request").unwrap(),
        );
        let mut register = CultivationRegister::new();
        register
            .register(
                CultivationCycle::start(
                    CultivationCycleId::parse("CYC-PORT").unwrap(),
                    CultureId::parse("CUL-PORT").unwrap(),
                    MaterialReference::new("MAT-PORT").unwrap(),
                    CultivationEventId::parse("EVT-PORT").unwrap(),
                    10,
                )
                .unwrap(),
            )
            .unwrap();

        let mut transaction = store.begin(&context).unwrap();
        store
            .save_cultivation_register(&mut transaction, &context, &register)
            .unwrap();
        ApplicationTransaction::commit(transaction).unwrap();

        let mut read = store.begin(&context).unwrap();
        let mut loaded = store
            .load_cultivation_register(&mut read, &context)
            .unwrap();
        assert_eq!(loaded.cycles().len(), 1);
        assert_eq!(loaded.cycles()[0].id().as_str(), "CYC-PORT");
        let scope = LocalStorageScope::from_context(&context);
        let queued =
            <SqliteLocalStore as OfflineSyncQueuePort<SqliteTransaction, String>>::pending(
                &store, &mut read, &scope, 10,
            )
            .unwrap();
        assert_eq!(queued.len(), 1);
        assert!(queued[0].payload().contains("EVT-PORT"));
        assert_eq!(
            queued[0].payload_metadata().unwrap().payload_kind(),
            "mycology.cultivation-event",
        );
        loaded
            .cycle_mut(&CultivationCycleId::parse("CYC-PORT").unwrap())
            .unwrap()
            .begin_fruiting(CultivationEventId::parse("EVT-PORT-2").unwrap(), 20)
            .unwrap();
        store
            .save_cultivation_register(&mut read, &context, &loaded)
            .unwrap();
        let queued_after_update = <SqliteLocalStore as OfflineSyncQueuePort<
            SqliteTransaction,
            String,
        >>::pending(&store, &mut read, &scope, 10)
        .unwrap();
        assert_eq!(queued_after_update.len(), 2);
        assert!(queued_after_update[1].payload().contains("EVT-PORT-2"));
        ApplicationTransaction::commit(read).unwrap();

        drop(store);
        let reopened = SqliteLocalStore::open(&path).unwrap();
        let mut recovery = reopened.begin(&context).unwrap();
        let recovered =
            <SqliteLocalStore as OfflineSyncQueuePort<SqliteTransaction, String>>::pending(
                &reopened,
                &mut recovery,
                &scope,
                10,
            )
            .unwrap();
        assert_eq!(recovered.len(), 2);
        assert!(recovered[0].payload().contains("EVT-PORT"));
        assert!(recovered[1].payload().contains("EVT-PORT-2"));
        ApplicationTransaction::commit(recovery).unwrap();
        drop(reopened);
        let _ = std::fs::remove_file(&path);
        let _ = std::fs::remove_file(path.with_extension("sqlite-wal"));
        let _ = std::fs::remove_file(path.with_extension("sqlite-shm"));
    }

    #[test]
    fn application_port_rejects_context_different_from_transaction_scope() {
        use crate::SqliteLocalStore;
        use cultureops_core::{
            ApplicationContext, ApplicationTransaction, ApplicationUnitOfWork,
            MycologyCultivationRegisterPort, OrganizationId, RequestId, UserId,
        };

        let path = std::env::temp_dir().join(format!(
            "cultureops-mycology-context-{}-{}.sqlite",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let store = SqliteLocalStore::open(&path).unwrap();
        let context = |user: &str| {
            ApplicationContext::new(
                UserId::parse(user).unwrap(),
                OrganizationId::parse("port-org").unwrap(),
                RequestId::parse("port-request").unwrap(),
            )
        };
        let owner = context("owner-user");
        let foreign = context("foreign-user");
        let mut transaction = store.begin(&owner).unwrap();

        assert!(matches!(
            store.load_cultivation_register(&mut transaction, &foreign),
            Err(SqliteStorageError::ContextScopeMismatch)
        ));
        drop(transaction);

        let mut verify = store.begin(&owner).unwrap();
        assert!(store
            .load_cultivation_register(&mut verify, &owner)
            .unwrap()
            .cycles()
            .is_empty());
        ApplicationTransaction::commit(verify).unwrap();

        drop(store);
        let _ = std::fs::remove_file(&path);
        let _ = std::fs::remove_file(path.with_extension("sqlite-wal"));
        let _ = std::fs::remove_file(path.with_extension("sqlite-shm"));
    }

    #[test]
    fn sqlite_persistence_isolated_by_user_and_organization_scope() {
        use crate::SqliteLocalStore;
        use cultureops_core::{
            ApplicationContext, ApplicationTransaction, LocalStorageScope, OrganizationId,
            RequestId, UserId,
        };

        let path = std::env::temp_dir().join(format!(
            "cultureops-mycology-scope-{}-{}.sqlite",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let store = SqliteLocalStore::open(&path).unwrap();
        let context = |user: &str, organization: &str| {
            ApplicationContext::new(
                UserId::parse(user).unwrap(),
                OrganizationId::parse(organization).unwrap(),
                RequestId::parse("mycology-store-test").unwrap(),
            )
        };
        let owner_scope = LocalStorageScope::from_context(&context("user-a", "org-a"));
        let other_user_scope = LocalStorageScope::from_context(&context("user-b", "org-a"));
        let other_org_scope = LocalStorageScope::from_context(&context("user-a", "org-b"));

        let mut register = CultivationRegister::new();
        register
            .register(
                CultivationCycle::start(
                    CultivationCycleId::parse("CYC-SCOPED").unwrap(),
                    CultureId::parse("CUL-SCOPED").unwrap(),
                    MaterialReference::new("MAT-SCOPED").unwrap(),
                    CultivationEventId::parse("EVT-SCOPED").unwrap(),
                    10,
                )
                .unwrap(),
            )
            .unwrap();

        let mut transaction = store.begin_local(&owner_scope).unwrap();
        transaction
            .save_mycology_cultivation_register(&register)
            .unwrap();
        ApplicationTransaction::commit(transaction).unwrap();

        let mut other_user = store.begin_local(&other_user_scope).unwrap();
        assert!(other_user
            .load_mycology_cultivation_register()
            .unwrap()
            .cycles()
            .is_empty());
        ApplicationTransaction::commit(other_user).unwrap();

        let mut other_organization = store.begin_local(&other_org_scope).unwrap();
        assert!(other_organization
            .load_mycology_cultivation_register()
            .unwrap()
            .cycles()
            .is_empty());
        ApplicationTransaction::commit(other_organization).unwrap();

        let mut owner = store.begin_local(&owner_scope).unwrap();
        assert_eq!(
            owner
                .load_mycology_cultivation_register()
                .unwrap()
                .cycles()
                .len(),
            1
        );
        ApplicationTransaction::commit(owner).unwrap();

        drop(store);
        let _ = std::fs::remove_file(&path);
        let _ = std::fs::remove_file(path.with_extension("sqlite-wal"));
        let _ = std::fs::remove_file(path.with_extension("sqlite-shm"));
    }

    #[test]
    fn dropped_sqlite_transaction_rolls_back_cultivation_register_write() {
        use crate::SqliteLocalStore;
        use cultureops_core::{
            ApplicationContext, ApplicationTransaction, LocalStorageScope, OrganizationId,
            RequestId, UserId,
        };

        let path = std::env::temp_dir().join(format!(
            "cultureops-mycology-rollback-{}-{}.sqlite",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let store = SqliteLocalStore::open(&path).unwrap();
        let context = ApplicationContext::new(
            UserId::parse("user-rollback").unwrap(),
            OrganizationId::parse("org-rollback").unwrap(),
            RequestId::parse("mycology-rollback-test").unwrap(),
        );
        let scope = LocalStorageScope::from_context(&context);

        let mut register = CultivationRegister::new();
        register
            .register(
                CultivationCycle::start(
                    CultivationCycleId::parse("CYC-ROLLBACK").unwrap(),
                    CultureId::parse("CUL-ROLLBACK").unwrap(),
                    MaterialReference::new("MAT-ROLLBACK").unwrap(),
                    CultivationEventId::parse("EVT-ROLLBACK").unwrap(),
                    10,
                )
                .unwrap(),
            )
            .unwrap();

        {
            let mut transaction = store.begin_local(&scope).unwrap();
            transaction
                .save_mycology_cultivation_register(&register)
                .unwrap();
        }

        let mut verification = store.begin_local(&scope).unwrap();
        assert!(verification
            .load_mycology_cultivation_register()
            .unwrap()
            .cycles()
            .is_empty());
        ApplicationTransaction::commit(verification).unwrap();

        drop(store);
        let _ = std::fs::remove_file(&path);
        let _ = std::fs::remove_file(path.with_extension("sqlite-wal"));
        let _ = std::fs::remove_file(path.with_extension("sqlite-shm"));
    }
}
