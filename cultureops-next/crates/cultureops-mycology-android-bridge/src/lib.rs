//! Mycology-owned Android JNI bridge for cultivation outbox synchronization.

use cultureops_core::{
    ApplicationContext, ApplicationTransaction, LocalStorageScope, OrganizationId, RequestId,
    SessionCredential, SyncCapabilityDocument, SyncDeliveryOwnerToken, SyncDigestCapability,
    SyncPayloadSchemaCapability, SyncRetryPolicy, UserId,
};
use cultureops_mycology_storage_sqlite::MycologySqliteStore;
use cultureops_product_config::{Capability, ProductId};
use cultureops_product_runtime::ProductRuntimePolicy;
use cultureops_storage_sqlite::SqliteLocalStore;
use cultureops_supabase_adapter::{
    run_one_mycology_cultivation_sync_worker, MycologyCultivationRpcTransport,
    SupabaseSessionAuthenticationAdapter, SupabaseSessionAuthenticationError,
    UreqSupabaseEdgeFunctionTransport, UreqSupabaseRpcTransport,
};
use cultureops_sync_runtime::{
    SyncRuntimeApplyResult, SyncRuntimePolicy, SyncRuntimeWorkerOutcome,
};
use std::path::Path;

/// Input for a local Mycology cycle-creation command.
struct MycologyCycleCommand<'a> {
    database_path: &'a str,
    user_id: &'a str,
    organization_id: &'a str,
    request_id: &'a str,
    cycle_id: &'a str,
    culture_id: &'a str,
    material_reference: &'a str,
    event_id: &'a str,
    occurred_at: i64,
}

/// Creates a cultivation cycle in the Mycology-owned local SQLite database.
///
/// The cached identity is used exclusively to select the local tenant partition.
/// This command never authenticates or dispatches a remote request.
#[cfg_attr(not(any(target_os = "android", test)), allow(dead_code))]
fn create_mycology_cycle_json(command: MycologyCycleCommand<'_>) -> String {
    let MycologyCycleCommand {
        database_path,
        user_id,
        organization_id,
        request_id,
        cycle_id,
        culture_id,
        material_reference,
        event_id,
        occurred_at,
    } = command;
    let result = (|| {
        if user_id.trim().is_empty() || organization_id.trim().is_empty() {
            return Err("local_identity_unavailable");
        }
        let context = ApplicationContext::new(
            UserId::parse(user_id).map_err(|_| "invalid_local_identity")?,
            OrganizationId::parse(organization_id).map_err(|_| "invalid_local_identity")?,
            RequestId::parse(request_id).map_err(|_| "invalid_request_id")?,
        );
        let store = SqliteLocalStore::open(Path::new(database_path))
            .map_err(|_| "local_storage_unavailable")?;
        cultureops_mycology_storage_sqlite::create_cultivation_cycle(
            &store,
            &context,
            cycle_id,
            culture_id,
            material_reference,
            event_id,
            occurred_at,
        )
        .map_err(|_| "local_storage_unavailable")?;
        Ok::<_, &'static str>(serde_json::json!({ "ok": true }))
    })();

    match result {
        Ok(payload) => payload.to_string(),
        Err(code) => serde_json::json!({ "ok": false, "error": code }).to_string(),
    }
}

/// Lists locally stored cultivation cycles in the caller's validated tenant partition.
#[cfg_attr(not(any(target_os = "android", test)), allow(dead_code))]
fn list_mycology_cycles_json(
    database_path: &str,
    user_id: &str,
    organization_id: &str,
    request_id: &str,
) -> String {
    let result = (|| {
        if user_id.trim().is_empty() || organization_id.trim().is_empty() {
            return Err("local_identity_unavailable");
        }
        let context = ApplicationContext::new(
            UserId::parse(user_id).map_err(|_| "invalid_local_identity")?,
            OrganizationId::parse(organization_id).map_err(|_| "invalid_local_identity")?,
            RequestId::parse(request_id).map_err(|_| "invalid_request_id")?,
        );
        let store = SqliteLocalStore::open(Path::new(database_path))
            .map_err(|_| "local_storage_unavailable")?;
        let cycles =
            cultureops_mycology_storage_sqlite::list_cultivation_cycles_json(&store, &context)
                .map_err(|_| "local_storage_unavailable")?;
        let cycles: serde_json::Value =
            serde_json::from_str(&cycles).map_err(|_| "invalid_local_read_model")?;
        Ok::<_, &'static str>(serde_json::json!({ "ok": true, "cycles": cycles }))
    })();

    match result {
        Ok(payload) => payload.to_string(),
        Err(code) => serde_json::json!({ "ok": false, "error": code }).to_string(),
    }
}

/// Lists durable Mycology outbox phases without exposing payloads or claim-owner tokens.
#[cfg_attr(not(any(target_os = "android", test)), allow(dead_code))]
fn list_mycology_sync_inbox_json(
    database_path: &str,
    user_id: &str,
    organization_id: &str,
    request_id: &str,
    limit: usize,
) -> String {
    let result = (|| {
        if user_id.trim().is_empty() || organization_id.trim().is_empty() {
            return Err("local_identity_unavailable");
        }
        let context = ApplicationContext::new(
            UserId::parse(user_id).map_err(|_| "invalid_local_identity")?,
            OrganizationId::parse(organization_id).map_err(|_| "invalid_local_identity")?,
            RequestId::parse(request_id).map_err(|_| "invalid_request_id")?,
        );
        let store = SqliteLocalStore::open(Path::new(database_path))
            .map_err(|_| "local_storage_unavailable")?;
        let scope = LocalStorageScope::from_context(&context);
        let mut transaction = store
            .begin_local(&scope)
            .map_err(|_| "local_storage_unavailable")?;
        let entries = store
            .sync_inbox_entries(&mut transaction, &scope, limit)
            .map_err(|_| "local_storage_unavailable")?;
        let entries = entries
            .into_iter()
            .map(|entry| {
                let (phase, detail) = match entry.phase {
                    cultureops_core::SyncOperationPhaseKind::Pending => ("pending", None),
                    cultureops_core::SyncOperationPhaseKind::Acknowledged => ("acknowledged", None),
                    cultureops_core::SyncOperationPhaseKind::Conflicted { kind } => {
                        let detail = match kind {
                            cultureops_core::SyncConflictKind::ConcurrentModification => "concurrent_modification",
                            cultureops_core::SyncConflictKind::DeletedRemotely => "deleted_remotely",
                            cultureops_core::SyncConflictKind::PermissionRevoked => "permission_revoked",
                        };
                        ("conflicted", Some(detail))
                    }
                    cultureops_core::SyncOperationPhaseKind::Rejected { code } => {
                        let detail = match code {
                            cultureops_core::SyncServerRejectionCode::UnsupportedProtocolVersion => "unsupported_protocol_version",
                            cultureops_core::SyncServerRejectionCode::UnsupportedPayloadSchema => "unsupported_payload_schema",
                            cultureops_core::SyncServerRejectionCode::InvalidEnvelope => "invalid_envelope",
                            cultureops_core::SyncServerRejectionCode::PayloadDigestMismatch => "payload_digest_mismatch",
                            cultureops_core::SyncServerRejectionCode::OperationIdPayloadMismatch => "operation_id_payload_mismatch",
                        };
                        ("rejected", Some(detail))
                    }
                };
                serde_json::json!({
                    "operation_id": entry.operation_id,
                    "phase": phase,
                    "detail": detail,
                    "attempt_count": entry.attempt_count,
                    "last_attempt_at": entry.last_attempt_at,
                    "delivery_lease_expires_at": entry.delivery_lease_expires_at,
                    "retry_not_before": entry.retry_not_before
                })
            })
            .collect::<Vec<_>>();
        transaction
            .commit()
            .map_err(|_| "local_storage_unavailable")?;
        Ok::<_, &'static str>(serde_json::json!({ "ok": true, "entries": entries }))
    })();

    match result {
        Ok(payload) => payload.to_string(),
        Err(code) => serde_json::json!({ "ok": false, "error": code }).to_string(),
    }
}

/// Reads one versioned biological catalog from the caller's local tenant partition.
#[cfg_attr(not(any(target_os = "android", test)), allow(dead_code))]
fn load_mycology_biological_catalog_json(
    database_path: &str,
    user_id: &str,
    organization_id: &str,
    request_id: &str,
    version_id: &str,
) -> String {
    let result = (|| {
        if user_id.trim().is_empty() || organization_id.trim().is_empty() {
            return Err("local_identity_unavailable");
        }
        let context = ApplicationContext::new(
            UserId::parse(user_id).map_err(|_| "invalid_local_identity")?,
            OrganizationId::parse(organization_id).map_err(|_| "invalid_local_identity")?,
            RequestId::parse(request_id).map_err(|_| "invalid_request_id")?,
        );
        if version_id.trim().is_empty() || version_id.chars().any(char::is_control) {
            return Err("invalid_catalog_version");
        }
        let store = SqliteLocalStore::open(Path::new(database_path))
            .map_err(|_| "local_storage_unavailable")?;
        let catalog = cultureops_mycology_storage_sqlite::load_biological_catalog_version(
            &store, &context, version_id,
        )
        .map_err(|_| "local_storage_unavailable")?;
        let Some(catalog) = catalog else {
            return Ok(serde_json::json!({
                "ok": true,
                "version_id": version_id,
                "found": false,
                "species": [],
                "strains": []
            }));
        };
        let species = catalog
            .species()
            .iter()
            .map(|item| {
                serde_json::json!({
                    "id": item.id.as_str(),
                    "scientific_name": item.scientific_name
                })
            })
            .collect::<Vec<_>>();
        let strains = catalog
            .strains()
            .iter()
            .map(|item| {
                serde_json::json!({
                    "id": item.id.as_str(),
                    "species_id": item.species_id.as_str(),
                    "designation": item.designation
                })
            })
            .collect::<Vec<_>>();
        Ok(serde_json::json!({
            "ok": true,
            "version_id": version_id,
            "found": true,
            "species": species,
            "strains": strains
        }))
    })();

    match result {
        Ok(payload) => payload.to_string(),
        Err(code) => serde_json::json!({ "ok": false, "error": code }).to_string(),
    }
}

/// Starts a Mycology fruiting phase in the caller's validated local partition.
#[cfg_attr(not(any(target_os = "android", test)), allow(dead_code))]
fn begin_mycology_fruiting_json(
    database_path: &str,
    user_id: &str,
    organization_id: &str,
    request_id: &str,
    cycle_id: &str,
    event_id: &str,
    occurred_at: i64,
) -> String {
    let result = (|| {
        if user_id.trim().is_empty() || organization_id.trim().is_empty() {
            return Err("local_identity_unavailable");
        }
        let context = ApplicationContext::new(
            UserId::parse(user_id).map_err(|_| "invalid_local_identity")?,
            OrganizationId::parse(organization_id).map_err(|_| "invalid_local_identity")?,
            RequestId::parse(request_id).map_err(|_| "invalid_request_id")?,
        );
        let store = SqliteLocalStore::open(Path::new(database_path))
            .map_err(|_| "local_storage_unavailable")?;
        cultureops_mycology_storage_sqlite::begin_cultivation_fruiting(
            &store,
            &context,
            cycle_id,
            event_id,
            occurred_at,
        )
        .map_err(|_| "local_storage_unavailable")?;
        Ok::<_, &'static str>(serde_json::json!({ "ok": true }))
    })();

    match result {
        Ok(payload) => payload.to_string(),
        Err(code) => serde_json::json!({ "ok": false, "error": code }).to_string(),
    }
}

/// Records a harvest in the caller's validated local Mycology partition.
#[cfg_attr(not(any(target_os = "android", test)), allow(dead_code))]
// This adapter mirrors the flat JNI command payload; the JNI ABI itself is fixed.
#[allow(clippy::too_many_arguments)]
fn record_mycology_harvest_json(
    database_path: &str,
    user_id: &str,
    organization_id: &str,
    request_id: &str,
    cycle_id: &str,
    event_id: &str,
    flush_number: u32,
    fresh_weight_g: f64,
    occurred_at: i64,
) -> String {
    let result = (|| {
        if user_id.trim().is_empty() || organization_id.trim().is_empty() {
            return Err("local_identity_unavailable");
        }
        let context = ApplicationContext::new(
            UserId::parse(user_id).map_err(|_| "invalid_local_identity")?,
            OrganizationId::parse(organization_id).map_err(|_| "invalid_local_identity")?,
            RequestId::parse(request_id).map_err(|_| "invalid_request_id")?,
        );
        let store = SqliteLocalStore::open(Path::new(database_path))
            .map_err(|_| "local_storage_unavailable")?;
        cultureops_mycology_storage_sqlite::record_cultivation_harvest(
            &store,
            &context,
            cycle_id,
            event_id,
            flush_number,
            fresh_weight_g,
            occurred_at,
        )
        .map_err(|_| "local_storage_unavailable")?;
        Ok::<_, &'static str>(serde_json::json!({ "ok": true }))
    })();

    match result {
        Ok(payload) => payload.to_string(),
        Err(code) => serde_json::json!({ "ok": false, "error": code }).to_string(),
    }
}

/// Reports a contamination observation in the caller's validated local partition.
#[cfg_attr(not(any(target_os = "android", test)), allow(dead_code))]
#[allow(clippy::too_many_arguments)]
fn report_mycology_contamination_json(
    database_path: &str,
    user_id: &str,
    organization_id: &str,
    request_id: &str,
    cycle_id: &str,
    event_id: &str,
    observation: &str,
    occurred_at: i64,
) -> String {
    let result = (|| {
        if user_id.trim().is_empty() || organization_id.trim().is_empty() {
            return Err("local_identity_unavailable");
        }
        let context = ApplicationContext::new(
            UserId::parse(user_id).map_err(|_| "invalid_local_identity")?,
            OrganizationId::parse(organization_id).map_err(|_| "invalid_local_identity")?,
            RequestId::parse(request_id).map_err(|_| "invalid_request_id")?,
        );
        let store = SqliteLocalStore::open(Path::new(database_path))
            .map_err(|_| "local_storage_unavailable")?;
        cultureops_mycology_storage_sqlite::report_cultivation_contamination(
            &store,
            &context,
            cycle_id,
            event_id,
            observation,
            occurred_at,
        )
        .map_err(|_| "local_storage_unavailable")?;
        Ok::<_, &'static str>(serde_json::json!({ "ok": true }))
    })();

    match result {
        Ok(payload) => payload.to_string(),
        Err(code) => serde_json::json!({ "ok": false, "error": code }).to_string(),
    }
}

/// Closes a cycle in the caller's validated local Mycology partition.
#[cfg_attr(not(any(target_os = "android", test)), allow(dead_code))]
#[allow(clippy::too_many_arguments)]
fn close_mycology_cycle_json(
    database_path: &str,
    user_id: &str,
    organization_id: &str,
    request_id: &str,
    cycle_id: &str,
    event_id: &str,
    occurred_at: i64,
) -> String {
    let result = (|| {
        if user_id.trim().is_empty() || organization_id.trim().is_empty() {
            return Err("local_identity_unavailable");
        }
        let context = ApplicationContext::new(
            UserId::parse(user_id).map_err(|_| "invalid_local_identity")?,
            OrganizationId::parse(organization_id).map_err(|_| "invalid_local_identity")?,
            RequestId::parse(request_id).map_err(|_| "invalid_request_id")?,
        );
        let store = SqliteLocalStore::open(Path::new(database_path))
            .map_err(|_| "local_storage_unavailable")?;
        cultureops_mycology_storage_sqlite::close_cultivation_cycle(
            &store,
            &context,
            cycle_id,
            event_id,
            occurred_at,
        )
        .map_err(|_| "local_storage_unavailable")?;
        Ok::<_, &'static str>(serde_json::json!({ "ok": true }))
    })();

    match result {
        Ok(payload) => payload.to_string(),
        Err(code) => serde_json::json!({ "ok": false, "error": code }).to_string(),
    }
}

/// Aborts a cycle in the caller's validated local Mycology partition.
#[cfg_attr(not(any(target_os = "android", test)), allow(dead_code))]
#[allow(clippy::too_many_arguments)]
fn abort_mycology_cycle_json(
    database_path: &str,
    user_id: &str,
    organization_id: &str,
    request_id: &str,
    cycle_id: &str,
    event_id: &str,
    reason: Option<String>,
    occurred_at: i64,
) -> String {
    let result = (|| {
        if user_id.trim().is_empty() || organization_id.trim().is_empty() {
            return Err("local_identity_unavailable");
        }
        let context = ApplicationContext::new(
            UserId::parse(user_id).map_err(|_| "invalid_local_identity")?,
            OrganizationId::parse(organization_id).map_err(|_| "invalid_local_identity")?,
            RequestId::parse(request_id).map_err(|_| "invalid_request_id")?,
        );
        let store = SqliteLocalStore::open(Path::new(database_path))
            .map_err(|_| "local_storage_unavailable")?;
        cultureops_mycology_storage_sqlite::abort_cultivation_cycle(
            &store,
            &context,
            cycle_id,
            event_id,
            reason,
            occurred_at,
        )
        .map_err(|_| "local_storage_unavailable")?;
        Ok::<_, &'static str>(serde_json::json!({ "ok": true }))
    })();

    match result {
        Ok(payload) => payload.to_string(),
        Err(code) => serde_json::json!({ "ok": false, "error": code }).to_string(),
    }
}

/// Generates a fresh opaque delivery-owner token from the operating system CSPRNG.
/// The token is a lease ownership secret, not an authentication credential.
#[cfg_attr(not(any(target_os = "android", test)), allow(dead_code))]
fn secure_delivery_owner_token() -> Result<SyncDeliveryOwnerToken, &'static str> {
    use std::io::Read as _;

    let mut entropy = [0_u8; 32];
    std::fs::File::open("/dev/urandom")
        .and_then(|mut source| source.read_exact(&mut entropy))
        .map_err(|_| "secure_random_unavailable")?;

    let mut token = String::with_capacity(entropy.len() * 2);
    for byte in entropy {
        use std::fmt::Write as _;
        write!(&mut token, "{byte:02x}").map_err(|_| "secure_random_encoding_failed")?;
    }

    SyncDeliveryOwnerToken::parse(token).map_err(|_| "invalid_delivery_owner_token")
}

/// Runs one authenticated Mycology outbox delivery using the existing shared runtime.
///
/// This function is synchronous because the native ureq transport performs blocking
/// HTTP. Android must call it from its background Executor, not from the UI thread.
#[cfg_attr(not(any(target_os = "android", test)), allow(dead_code))]
fn run_mycology_sync_once_json(
    database_path: &str,
    project_url: &str,
    publishable_key: &str,
    access_token: &str,
) -> String {
    let result = (|| {
        if access_token.trim().is_empty() {
            return Err("missing_access_token");
        }
        if ProductRuntimePolicy::for_product(ProductId::Mycology)
            .require(Capability::Mycology)
            .is_err()
        {
            return Err("product_capability_denied");
        }

        let auth = SupabaseSessionAuthenticationAdapter::new(
            UreqSupabaseEdgeFunctionTransport::default(),
            project_url,
            publishable_key,
        )
        .map_err(|_| "invalid_configuration")?;
        let session = auth
            .authenticate_session(&SessionCredential::new(access_token))
            .map_err(|error| match error {
                SupabaseSessionAuthenticationError::InvalidSession => "session_expired",
                SupabaseSessionAuthenticationError::Transport(_) => "authentication_unavailable",
                SupabaseSessionAuthenticationError::Forbidden => "session_forbidden",
                SupabaseSessionAuthenticationError::NoOrganizationMembership => {
                    "organization_membership_missing"
                }
                SupabaseSessionAuthenticationError::AmbiguousOrganizationMembership => {
                    "organization_selection_required"
                }
                _ => "session_validation_failed",
            })?;
        let context = session.context().clone();

        let store = SqliteLocalStore::open(Path::new(database_path))
            .map_err(|_| "local_storage_unavailable")?;
        let mycology_persistence = MycologySqliteStore::new(&store);
        let transport = MycologyCultivationRpcTransport::new(
            UreqSupabaseRpcTransport::default(),
            project_url,
            publishable_key,
            session,
        )
        .map_err(|_| "invalid_rpc_configuration")?;

        let capabilities = SyncCapabilityDocument::new(
            1,
            vec![1],
            vec![
                SyncPayloadSchemaCapability::new("mycology.cultivation-event", vec![1])
                    .map_err(|_| "invalid_sync_capabilities")?,
            ],
            false,
            1,
            4096,
            2048,
            vec![SyncDigestCapability::new("sha256", "rfc8785-jcs")
                .map_err(|_| "invalid_sync_capabilities")?],
            vec!["per-item-results".into()],
        )
        .map_err(|_| "invalid_sync_capabilities")?;
        let retry_policy = SyncRetryPolicy::new(5, 60).map_err(|_| "invalid_sync_retry_policy")?;
        let runtime_policy =
            SyncRuntimePolicy::new(120, 60, 10).map_err(|_| "invalid_sync_runtime_policy")?;
        let now = unix_time_seconds();
        let owner = secure_delivery_owner_token()?;

        let outcome = block_on(run_one_mycology_cultivation_sync_worker(
            &store,
            &store,
            &mycology_persistence,
            &transport,
            &context,
            &capabilities,
            8,
            now,
            &retry_policy,
            None,
            &runtime_policy,
            90,
            || Ok::<_, &'static str>(owner),
            unix_time_seconds,
        ))
        .map_err(|_| "sync_worker_failed")?;

        let (outcome_code, reauthentication_required) = match &outcome {
            SyncRuntimeWorkerOutcome::Idle => ("idle", false),
            SyncRuntimeWorkerOutcome::WaitUntil(_) => ("wait_until", false),
            SyncRuntimeWorkerOutcome::ClaimUnavailable => ("claim_unavailable", false),
            SyncRuntimeWorkerOutcome::Delivered(SyncRuntimeApplyResult::Accepted { .. }) => {
                ("delivered", false)
            }
            SyncRuntimeWorkerOutcome::Delivered(SyncRuntimeApplyResult::ConflictRecorded {
                ..
            }) => ("conflict_recorded", false),
            SyncRuntimeWorkerOutcome::Delivered(SyncRuntimeApplyResult::Unauthorized {
                reauthentication_required,
                ..
            }) => (
                if *reauthentication_required {
                    "reauthentication_required"
                } else {
                    "unauthorized"
                },
                *reauthentication_required,
            ),
            SyncRuntimeWorkerOutcome::Delivered(SyncRuntimeApplyResult::RetryableFailure {
                ..
            }) => ("retry_scheduled", false),
            SyncRuntimeWorkerOutcome::Delivered(SyncRuntimeApplyResult::Rejected { .. }) => {
                ("rejected", false)
            }
            SyncRuntimeWorkerOutcome::Delivered(SyncRuntimeApplyResult::PayloadMismatch) => {
                ("payload_mismatch", false)
            }
            SyncRuntimeWorkerOutcome::RecoveredAcknowledgement => {
                ("recovered_acknowledgement", false)
            }
            SyncRuntimeWorkerOutcome::RecoveredRetrySchedule => ("recovered_retry_schedule", false),
            SyncRuntimeWorkerOutcome::ReevaluateQueue => ("reevaluate_queue", false),
            SyncRuntimeWorkerOutcome::Paused => ("paused", false),
        };
        Ok::<_, &'static str>(serde_json::json!({
            "ok": true,
            "outcome": outcome_code,
            "reauthentication_required": reauthentication_required,
        }))
    })();

    match result {
        Ok(payload) => payload.to_string(),
        Err(code) => serde_json::json!({ "ok": false, "error": code }).to_string(),
    }
}

#[cfg_attr(not(any(target_os = "android", test)), allow(dead_code))]
fn unix_time_seconds() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
        .min(i64::MAX as u64) as i64
}

#[cfg_attr(not(any(target_os = "android", test)), allow(dead_code))]
fn block_on<F: std::future::Future>(future: F) -> F::Output {
    use std::task::{Context, Poll, Waker};
    let waker = Waker::noop().clone();
    let mut context = Context::from_waker(&waker);
    let mut future = std::pin::pin!(future);
    loop {
        match future.as_mut().poll(&mut context) {
            Poll::Ready(output) => return output,
            Poll::Pending => std::thread::yield_now(),
        }
    }
}

/// Lists version identifiers in the caller's local Mycology tenant partition.
#[cfg_attr(not(any(target_os = "android", test)), allow(dead_code))]
fn list_mycology_biological_catalog_versions_json(
    database_path: &str,
    user_id: &str,
    organization_id: &str,
    request_id: &str,
) -> String {
    let result = (|| {
        if user_id.trim().is_empty() || organization_id.trim().is_empty() {
            return Err("local_identity_unavailable");
        }
        let context = ApplicationContext::new(
            UserId::parse(user_id).map_err(|_| "invalid_local_identity")?,
            OrganizationId::parse(organization_id).map_err(|_| "invalid_local_identity")?,
            RequestId::parse(request_id).map_err(|_| "invalid_request_id")?,
        );
        let store = SqliteLocalStore::open(Path::new(database_path))
            .map_err(|_| "local_storage_unavailable")?;
        let versions = cultureops_mycology_storage_sqlite::list_biological_catalog_versions(
            &store, &context,
        )
        .map_err(|_| "local_storage_unavailable")?;
        Ok::<_, &'static str>(serde_json::json!({ "ok": true, "versions": versions }))
    })();

    match result {
        Ok(payload) => payload.to_string(),
        Err(code) => serde_json::json!({ "ok": false, "error": code }).to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::{run_mycology_sync_once_json, secure_delivery_owner_token};

    #[test]
    fn local_cycle_creation_requires_a_cached_partition_identity() {
        let result = super::create_mycology_cycle_json(super::MycologyCycleCommand {
            database_path: "/tmp/mycology-bridge-test.sqlite",
            user_id: "",
            organization_id: "org-1",
            request_id: "req-1",
            cycle_id: "cycle-1",
            culture_id: "culture-1",
            material_reference: "material-1",
            event_id: "event-1",
            occurred_at: 100,
        });
        let payload: serde_json::Value = serde_json::from_str(&result).unwrap();
        assert_eq!(payload["ok"], false);
        assert_eq!(payload["error"], "local_identity_unavailable");
    }

    #[test]
    fn local_cycle_listing_requires_a_cached_partition_identity() {
        let result = super::list_mycology_cycles_json(
            "/tmp/mycology-bridge-test.sqlite",
            "",
            "org-1",
            "req-1",
        );
        let payload: serde_json::Value = serde_json::from_str(&result).unwrap();
        assert_eq!(payload["ok"], false);
        assert_eq!(payload["error"], "local_identity_unavailable");
    }

    #[test]
    fn local_harvest_recording_requires_a_cached_partition_identity() {
        let result = super::record_mycology_harvest_json(
            "/tmp/mycology-bridge-test.sqlite",
            "",
            "org-1",
            "req-1",
            "cycle-1",
            "event-1",
            1,
            1250.0,
            100,
        );
        let payload: serde_json::Value = serde_json::from_str(&result).unwrap();
        assert_eq!(payload["ok"], false);
        assert_eq!(payload["error"], "local_identity_unavailable");
    }

    #[test]
    fn local_contamination_report_requires_a_cached_partition_identity() {
        let result = super::report_mycology_contamination_json(
            "/tmp/mycology-bridge-test.sqlite",
            "",
            "org-1",
            "req-1",
            "cycle-1",
            "event-1",
            "green growth",
            100,
        );
        let payload: serde_json::Value = serde_json::from_str(&result).unwrap();
        assert_eq!(payload["ok"], false);
        assert_eq!(payload["error"], "local_identity_unavailable");
    }

    #[test]
    fn local_cycle_abort_requires_a_cached_partition_identity() {
        let result = super::abort_mycology_cycle_json(
            "/tmp/mycology-bridge-test.sqlite",
            "",
            "org-1",
            "req-1",
            "cycle-1",
            "event-1",
            Some("reason".to_owned()),
            100,
        );
        let payload: serde_json::Value = serde_json::from_str(&result).unwrap();
        assert_eq!(payload["ok"], false);
        assert_eq!(payload["error"], "local_identity_unavailable");
    }

    #[test]
    fn local_cycle_closure_requires_a_cached_partition_identity() {
        let result = super::close_mycology_cycle_json(
            "/tmp/mycology-bridge-test.sqlite",
            "",
            "org-1",
            "req-1",
            "cycle-1",
            "event-1",
            100,
        );
        let payload: serde_json::Value = serde_json::from_str(&result).unwrap();
        assert_eq!(payload["ok"], false);
        assert_eq!(payload["error"], "local_identity_unavailable");
    }

    #[test]
    fn local_fruiting_transition_requires_a_cached_partition_identity() {
        let result = super::begin_mycology_fruiting_json(
            "/tmp/mycology-bridge-test.sqlite",
            "",
            "org-1",
            "req-1",
            "cycle-1",
            "event-1",
            100,
        );
        let payload: serde_json::Value = serde_json::from_str(&result).unwrap();
        assert_eq!(payload["ok"], false);
        assert_eq!(payload["error"], "local_identity_unavailable");
    }

    #[test]
    fn biological_catalog_read_requires_a_cached_partition_identity() {
        let result = super::load_mycology_biological_catalog_json(
            "/tmp/mycology-bridge-test.sqlite",
            "",
            "org-1",
            "req-1",
            "catalog-v1",
        );
        let payload: serde_json::Value = serde_json::from_str(&result).unwrap();
        assert_eq!(payload["ok"], false);
        assert_eq!(payload["error"], "local_identity_unavailable");
    }

    #[test]
    fn biological_catalog_version_listing_requires_a_cached_partition_identity() {
        let result = super::list_mycology_biological_catalog_versions_json(
            "/tmp/mycology-bridge-test.sqlite",
            "",
            "org-1",
            "req-1",
        );
        let payload: serde_json::Value = serde_json::from_str(&result).unwrap();
        assert_eq!(payload["ok"], false);
        assert_eq!(payload["error"], "local_identity_unavailable");
    }

    #[test]
    fn sync_inbox_listing_requires_a_cached_partition_identity() {
        let result = super::list_mycology_sync_inbox_json(
            "/tmp/mycology-bridge-test.sqlite",
            "",
            "org-1",
            "req-1",
            50,
        );
        let payload: serde_json::Value = serde_json::from_str(&result).unwrap();
        assert_eq!(payload["ok"], false);
        assert_eq!(payload["error"], "local_identity_unavailable");
    }

    #[test]
    fn rejects_missing_token_before_storage_or_network() {
        let result =
            run_mycology_sync_once_json("", "https://project.supabase.co", "publishable-key", "");
        let payload: serde_json::Value = serde_json::from_str(&result).unwrap();
        assert_eq!(payload["ok"], false);
        assert_eq!(payload["error"], "missing_access_token");
    }

    #[test]
    fn rejects_invalid_configuration_before_network_access() {
        let result = run_mycology_sync_once_json(
            "/tmp/mycology-bridge-test.sqlite",
            "http://remote.example",
            "publishable-key",
            "opaque-user-token",
        );
        let payload: serde_json::Value = serde_json::from_str(&result).unwrap();
        assert_eq!(payload["ok"], false);
        assert_eq!(payload["error"], "invalid_configuration");
    }

    #[test]
    fn delivery_owner_tokens_use_fresh_cryptographic_entropy() {
        let first = secure_delivery_owner_token().unwrap();
        let second = secure_delivery_owner_token().unwrap();
        assert_eq!(first.as_str().len(), 64);
        assert!(first.as_str().bytes().all(|byte| byte.is_ascii_hexdigit()));
        assert_ne!(first.as_str(), second.as_str());
    }
}

/// JNI entry point for local cultivation creation. Identity arguments are
/// restricted to the local SQLite partition and are never sent over the network.
#[cfg(target_os = "android")]
#[no_mangle]
pub extern "system" fn Java_com_balabs_cultureops_mycology_MycologyNativeBridge_nativeCreateCultivationCycle(
    mut env: jni::JNIEnv<'_>,
    _this: jni::objects::JObject<'_>,
    database_path: jni::objects::JString<'_>,
    user_id: jni::objects::JString<'_>,
    organization_id: jni::objects::JString<'_>,
    request_id: jni::objects::JString<'_>,
    cycle_id: jni::objects::JString<'_>,
    culture_id: jni::objects::JString<'_>,
    material_reference: jni::objects::JString<'_>,
    event_id: jni::objects::JString<'_>,
    occurred_at: jni::sys::jlong,
) -> jni::sys::jstring {
    let Ok(database_path) = env.get_string(&database_path) else {
        return std::ptr::null_mut();
    };
    let database_path: String = database_path.into();
    let Ok(user_id) = env.get_string(&user_id) else {
        return std::ptr::null_mut();
    };
    let user_id: String = user_id.into();
    let Ok(organization_id) = env.get_string(&organization_id) else {
        return std::ptr::null_mut();
    };
    let organization_id: String = organization_id.into();
    let Ok(request_id) = env.get_string(&request_id) else {
        return std::ptr::null_mut();
    };
    let request_id: String = request_id.into();
    let Ok(cycle_id) = env.get_string(&cycle_id) else {
        return std::ptr::null_mut();
    };
    let cycle_id: String = cycle_id.into();
    let Ok(culture_id) = env.get_string(&culture_id) else {
        return std::ptr::null_mut();
    };
    let culture_id: String = culture_id.into();
    let Ok(material_reference) = env.get_string(&material_reference) else {
        return std::ptr::null_mut();
    };
    let material_reference: String = material_reference.into();
    let Ok(event_id) = env.get_string(&event_id) else {
        return std::ptr::null_mut();
    };
    let event_id: String = event_id.into();
    let result = create_mycology_cycle_json(MycologyCycleCommand {
        database_path: &database_path,
        user_id: &user_id,
        organization_id: &organization_id,
        request_id: &request_id,
        cycle_id: &cycle_id,
        culture_id: &culture_id,
        material_reference: &material_reference,
        event_id: &event_id,
        occurred_at: occurred_at as i64,
    });
    match env.new_string(result) {
        Ok(value) => value.into_raw(),
        Err(_) => std::ptr::null_mut(),
    }
}

/// JNI entry point for starting the fruiting phase of a local cultivation cycle.
#[cfg(target_os = "android")]
#[no_mangle]
pub extern "system" fn Java_com_balabs_cultureops_mycology_MycologyNativeBridge_nativeBeginCultivationFruiting(
    mut env: jni::JNIEnv<'_>,
    _this: jni::objects::JObject<'_>,
    database_path: jni::objects::JString<'_>,
    user_id: jni::objects::JString<'_>,
    organization_id: jni::objects::JString<'_>,
    request_id: jni::objects::JString<'_>,
    cycle_id: jni::objects::JString<'_>,
    event_id: jni::objects::JString<'_>,
    occurred_at: jni::sys::jlong,
) -> jni::sys::jstring {
    let Ok(database_path) = env.get_string(&database_path) else {
        return std::ptr::null_mut();
    };
    let Ok(user_id) = env.get_string(&user_id) else {
        return std::ptr::null_mut();
    };
    let Ok(organization_id) = env.get_string(&organization_id) else {
        return std::ptr::null_mut();
    };
    let Ok(request_id) = env.get_string(&request_id) else {
        return std::ptr::null_mut();
    };
    let Ok(cycle_id) = env.get_string(&cycle_id) else {
        return std::ptr::null_mut();
    };
    let Ok(event_id) = env.get_string(&event_id) else {
        return std::ptr::null_mut();
    };
    let database_path: String = database_path.into();
    let user_id: String = user_id.into();
    let organization_id: String = organization_id.into();
    let request_id: String = request_id.into();
    let cycle_id: String = cycle_id.into();
    let event_id: String = event_id.into();
    let result = begin_mycology_fruiting_json(
        &database_path,
        &user_id,
        &organization_id,
        &request_id,
        &cycle_id,
        &event_id,
        occurred_at as i64,
    );
    match env.new_string(result) {
        Ok(value) => value.into_raw(),
        Err(_) => std::ptr::null_mut(),
    }
}

/// JNI entry point for recording one Mycology harvest flush offline.
#[cfg(target_os = "android")]
#[no_mangle]
pub extern "system" fn Java_com_balabs_cultureops_mycology_MycologyNativeBridge_nativeRecordCultivationHarvest(
    mut env: jni::JNIEnv<'_>,
    _this: jni::objects::JObject<'_>,
    database_path: jni::objects::JString<'_>,
    user_id: jni::objects::JString<'_>,
    organization_id: jni::objects::JString<'_>,
    request_id: jni::objects::JString<'_>,
    cycle_id: jni::objects::JString<'_>,
    event_id: jni::objects::JString<'_>,
    flush_number: jni::sys::jint,
    fresh_weight_g: jni::sys::jdouble,
    occurred_at: jni::sys::jlong,
) -> jni::sys::jstring {
    let Ok(database_path) = env.get_string(&database_path) else {
        return std::ptr::null_mut();
    };
    let Ok(user_id) = env.get_string(&user_id) else {
        return std::ptr::null_mut();
    };
    let Ok(organization_id) = env.get_string(&organization_id) else {
        return std::ptr::null_mut();
    };
    let Ok(request_id) = env.get_string(&request_id) else {
        return std::ptr::null_mut();
    };
    let Ok(cycle_id) = env.get_string(&cycle_id) else {
        return std::ptr::null_mut();
    };
    let Ok(event_id) = env.get_string(&event_id) else {
        return std::ptr::null_mut();
    };
    let database_path: String = database_path.into();
    let user_id: String = user_id.into();
    let organization_id: String = organization_id.into();
    let request_id: String = request_id.into();
    let cycle_id: String = cycle_id.into();
    let event_id: String = event_id.into();
    let result = record_mycology_harvest_json(
        &database_path,
        &user_id,
        &organization_id,
        &request_id,
        &cycle_id,
        &event_id,
        flush_number as u32,
        fresh_weight_g,
        occurred_at as i64,
    );
    match env.new_string(result) {
        Ok(value) => value.into_raw(),
        Err(_) => std::ptr::null_mut(),
    }
}

/// JNI entry point for reporting contamination and quarantining a cycle offline.
#[cfg(target_os = "android")]
#[no_mangle]
pub extern "system" fn Java_com_balabs_cultureops_mycology_MycologyNativeBridge_nativeReportCultivationContamination(
    mut env: jni::JNIEnv<'_>,
    _this: jni::objects::JObject<'_>,
    database_path: jni::objects::JString<'_>,
    user_id: jni::objects::JString<'_>,
    organization_id: jni::objects::JString<'_>,
    request_id: jni::objects::JString<'_>,
    cycle_id: jni::objects::JString<'_>,
    event_id: jni::objects::JString<'_>,
    observation: jni::objects::JString<'_>,
    occurred_at: jni::sys::jlong,
) -> jni::sys::jstring {
    let Ok(database_path) = env.get_string(&database_path) else {
        return std::ptr::null_mut();
    };
    let Ok(user_id) = env.get_string(&user_id) else {
        return std::ptr::null_mut();
    };
    let Ok(organization_id) = env.get_string(&organization_id) else {
        return std::ptr::null_mut();
    };
    let Ok(request_id) = env.get_string(&request_id) else {
        return std::ptr::null_mut();
    };
    let Ok(cycle_id) = env.get_string(&cycle_id) else {
        return std::ptr::null_mut();
    };
    let Ok(event_id) = env.get_string(&event_id) else {
        return std::ptr::null_mut();
    };
    let Ok(observation) = env.get_string(&observation) else {
        return std::ptr::null_mut();
    };

    let database_path: String = database_path.into();
    let user_id: String = user_id.into();
    let organization_id: String = organization_id.into();
    let request_id: String = request_id.into();
    let cycle_id: String = cycle_id.into();
    let event_id: String = event_id.into();
    let observation: String = observation.into();
    let result = report_mycology_contamination_json(
        &database_path,
        &user_id,
        &organization_id,
        &request_id,
        &cycle_id,
        &event_id,
        &observation,
        occurred_at as i64,
    );
    match env.new_string(result) {
        Ok(value) => value.into_raw(),
        Err(_) => std::ptr::null_mut(),
    }
}

/// JNI entry point for closing a cultivation cycle offline.
#[cfg(target_os = "android")]
#[no_mangle]
pub extern "system" fn Java_com_balabs_cultureops_mycology_MycologyNativeBridge_nativeCloseCultivationCycle(
    mut env: jni::JNIEnv<'_>,
    _this: jni::objects::JObject<'_>,
    database_path: jni::objects::JString<'_>,
    user_id: jni::objects::JString<'_>,
    organization_id: jni::objects::JString<'_>,
    request_id: jni::objects::JString<'_>,
    cycle_id: jni::objects::JString<'_>,
    event_id: jni::objects::JString<'_>,
    occurred_at: jni::sys::jlong,
) -> jni::sys::jstring {
    let Ok(database_path) = env.get_string(&database_path) else {
        return std::ptr::null_mut();
    };
    let Ok(user_id) = env.get_string(&user_id) else {
        return std::ptr::null_mut();
    };
    let Ok(organization_id) = env.get_string(&organization_id) else {
        return std::ptr::null_mut();
    };
    let Ok(request_id) = env.get_string(&request_id) else {
        return std::ptr::null_mut();
    };
    let Ok(cycle_id) = env.get_string(&cycle_id) else {
        return std::ptr::null_mut();
    };
    let Ok(event_id) = env.get_string(&event_id) else {
        return std::ptr::null_mut();
    };

    let database_path: String = database_path.into();
    let user_id: String = user_id.into();
    let organization_id: String = organization_id.into();
    let request_id: String = request_id.into();
    let cycle_id: String = cycle_id.into();
    let event_id: String = event_id.into();
    let result = close_mycology_cycle_json(
        &database_path,
        &user_id,
        &organization_id,
        &request_id,
        &cycle_id,
        &event_id,
        occurred_at as i64,
    );
    match env.new_string(result) {
        Ok(value) => value.into_raw(),
        Err(_) => std::ptr::null_mut(),
    }
}

/// JNI entry point for aborting a cultivation cycle offline.
#[cfg(target_os = "android")]
#[no_mangle]
pub extern "system" fn Java_com_balabs_cultureops_mycology_MycologyNativeBridge_nativeAbortCultivationCycle(
    mut env: jni::JNIEnv<'_>,
    _this: jni::objects::JObject<'_>,
    database_path: jni::objects::JString<'_>,
    user_id: jni::objects::JString<'_>,
    organization_id: jni::objects::JString<'_>,
    request_id: jni::objects::JString<'_>,
    cycle_id: jni::objects::JString<'_>,
    event_id: jni::objects::JString<'_>,
    reason: jni::objects::JString<'_>,
    occurred_at: jni::sys::jlong,
) -> jni::sys::jstring {
    let Ok(database_path) = env.get_string(&database_path) else {
        return std::ptr::null_mut();
    };
    let Ok(user_id) = env.get_string(&user_id) else {
        return std::ptr::null_mut();
    };
    let Ok(organization_id) = env.get_string(&organization_id) else {
        return std::ptr::null_mut();
    };
    let Ok(request_id) = env.get_string(&request_id) else {
        return std::ptr::null_mut();
    };
    let Ok(cycle_id) = env.get_string(&cycle_id) else {
        return std::ptr::null_mut();
    };
    let Ok(event_id) = env.get_string(&event_id) else {
        return std::ptr::null_mut();
    };
    let Ok(reason) = env.get_string(&reason) else {
        return std::ptr::null_mut();
    };

    let database_path: String = database_path.into();
    let user_id: String = user_id.into();
    let organization_id: String = organization_id.into();
    let request_id: String = request_id.into();
    let cycle_id: String = cycle_id.into();
    let event_id: String = event_id.into();
    let reason: String = reason.into();
    let reason = if reason.trim().is_empty() {
        None
    } else {
        Some(reason)
    };
    let result = abort_mycology_cycle_json(
        &database_path,
        &user_id,
        &organization_id,
        &request_id,
        &cycle_id,
        &event_id,
        reason,
        occurred_at as i64,
    );
    match env.new_string(result) {
        Ok(value) => value.into_raw(),
        Err(_) => std::ptr::null_mut(),
    }
}

/// JNI entry point for listing cycles from the Mycology-owned local SQLite partition.
#[cfg(target_os = "android")]
#[no_mangle]
pub extern "system" fn Java_com_balabs_cultureops_mycology_MycologyNativeBridge_nativeListCultivationCycles(
    mut env: jni::JNIEnv<'_>,
    _this: jni::objects::JObject<'_>,
    database_path: jni::objects::JString<'_>,
    user_id: jni::objects::JString<'_>,
    organization_id: jni::objects::JString<'_>,
    request_id: jni::objects::JString<'_>,
) -> jni::sys::jstring {
    let Ok(database_path) = env.get_string(&database_path) else {
        return std::ptr::null_mut();
    };
    let Ok(user_id) = env.get_string(&user_id) else {
        return std::ptr::null_mut();
    };
    let Ok(organization_id) = env.get_string(&organization_id) else {
        return std::ptr::null_mut();
    };
    let Ok(request_id) = env.get_string(&request_id) else {
        return std::ptr::null_mut();
    };
    let database_path: String = database_path.into();
    let user_id: String = user_id.into();
    let organization_id: String = organization_id.into();
    let request_id: String = request_id.into();
    let result = list_mycology_cycles_json(&database_path, &user_id, &organization_id, &request_id);
    match env.new_string(result) {
        Ok(value) => value.into_raw(),
        Err(_) => std::ptr::null_mut(),
    }
}

/// JNI entry point for reading the durable Mycology sync inbox.
#[cfg(target_os = "android")]
#[no_mangle]
pub extern "system" fn Java_com_balabs_cultureops_mycology_MycologyNativeBridge_nativeListSyncInbox(
    mut env: jni::JNIEnv<'_>,
    _this: jni::objects::JObject<'_>,
    database_path: jni::objects::JString<'_>,
    user_id: jni::objects::JString<'_>,
    organization_id: jni::objects::JString<'_>,
    request_id: jni::objects::JString<'_>,
    limit: jni::sys::jint,
) -> jni::sys::jstring {
    let Ok(database_path) = env.get_string(&database_path) else {
        return std::ptr::null_mut();
    };
    let Ok(user_id) = env.get_string(&user_id) else {
        return std::ptr::null_mut();
    };
    let Ok(organization_id) = env.get_string(&organization_id) else {
        return std::ptr::null_mut();
    };
    let Ok(request_id) = env.get_string(&request_id) else {
        return std::ptr::null_mut();
    };
    let database_path: String = database_path.into();
    let user_id: String = user_id.into();
    let organization_id: String = organization_id.into();
    let request_id: String = request_id.into();
    let result = list_mycology_sync_inbox_json(
        &database_path,
        &user_id,
        &organization_id,
        &request_id,
        usize::try_from(limit.max(0)).unwrap_or(0),
    );
    match env.new_string(result) {
        Ok(value) => value.into_raw(),
        Err(_) => std::ptr::null_mut(),
    }
}

/// JNI entry point for reading a versioned biological catalog.
#[cfg(target_os = "android")]
#[no_mangle]
pub extern "system" fn Java_com_balabs_cultureops_mycology_MycologyNativeBridge_nativeLoadBiologicalCatalog(
    mut env: jni::JNIEnv<'_>,
    _this: jni::objects::JObject<'_>,
    database_path: jni::objects::JString<'_>,
    user_id: jni::objects::JString<'_>,
    organization_id: jni::objects::JString<'_>,
    request_id: jni::objects::JString<'_>,
    version_id: jni::objects::JString<'_>,
) -> jni::sys::jstring {
    let Ok(database_path) = env.get_string(&database_path) else {
        return std::ptr::null_mut();
    };
    let Ok(user_id) = env.get_string(&user_id) else {
        return std::ptr::null_mut();
    };
    let Ok(organization_id) = env.get_string(&organization_id) else {
        return std::ptr::null_mut();
    };
    let Ok(request_id) = env.get_string(&request_id) else {
        return std::ptr::null_mut();
    };
    let Ok(version_id) = env.get_string(&version_id) else {
        return std::ptr::null_mut();
    };
    let database_path: String = database_path.into();
    let user_id: String = user_id.into();
    let organization_id: String = organization_id.into();
    let request_id: String = request_id.into();
    let version_id: String = version_id.into();
    let result = load_mycology_biological_catalog_json(
        &database_path,
        &user_id,
        &organization_id,
        &request_id,
        &version_id,
    );
    match env.new_string(result) {
        Ok(value) => value.into_raw(),
        Err(_) => std::ptr::null_mut(),
    }
}

/// JNI entry point for tenant-scoped biological catalog version discovery.
#[cfg(target_os = "android")]
#[no_mangle]
pub extern "system" fn Java_com_balabs_cultureops_mycology_MycologyNativeBridge_nativeListBiologicalCatalogVersions(
    mut env: jni::JNIEnv<'_>,
    _this: jni::objects::JObject<'_>,
    database_path: jni::objects::JString<'_>,
    user_id: jni::objects::JString<'_>,
    organization_id: jni::objects::JString<'_>,
    request_id: jni::objects::JString<'_>,
) -> jni::sys::jstring {
    let Ok(database_path) = env.get_string(&database_path) else {
        return std::ptr::null_mut();
    };
    let Ok(user_id) = env.get_string(&user_id) else {
        return std::ptr::null_mut();
    };
    let Ok(organization_id) = env.get_string(&organization_id) else {
        return std::ptr::null_mut();
    };
    let Ok(request_id) = env.get_string(&request_id) else {
        return std::ptr::null_mut();
    };
    let database_path: String = database_path.into();
    let user_id: String = user_id.into();
    let organization_id: String = organization_id.into();
    let request_id: String = request_id.into();
    let result = list_mycology_biological_catalog_versions_json(
        &database_path,
        &user_id,
        &organization_id,
        &request_id,
    );
    match env.new_string(result) {
        Ok(value) => value.into_raw(),
        Err(_) => std::ptr::null_mut(),
    }
}

/// JNI entry point for one authenticated Mycology outbox delivery.
///
/// The call performs bounded blocking HTTP and must be dispatched by Kotlin
/// through SupabaseSessionOperationRunner's background Executor.
#[cfg(target_os = "android")]
#[no_mangle]
pub extern "system" fn Java_com_balabs_cultureops_mycology_MycologyNativeBridge_nativeRunMycologySyncOnce(
    mut env: jni::JNIEnv<'_>,
    _this: jni::objects::JObject<'_>,
    database_path: jni::objects::JString<'_>,
    project_url: jni::objects::JString<'_>,
    publishable_key: jni::objects::JString<'_>,
    access_token: jni::objects::JString<'_>,
) -> jni::sys::jstring {
    let Ok(database_path) = env.get_string(&database_path) else {
        return std::ptr::null_mut();
    };
    let Ok(project_url) = env.get_string(&project_url) else {
        return std::ptr::null_mut();
    };
    let Ok(publishable_key) = env.get_string(&publishable_key) else {
        return std::ptr::null_mut();
    };
    let Ok(access_token) = env.get_string(&access_token) else {
        return std::ptr::null_mut();
    };
    let database_path: String = database_path.into();
    let project_url: String = project_url.into();
    let publishable_key: String = publishable_key.into();
    let access_token: String = access_token.into();
    let result = run_mycology_sync_once_json(
        &database_path,
        &project_url,
        &publishable_key,
        &access_token,
    );
    match env.new_string(result) {
        Ok(value) => value.into_raw(),
        Err(_) => std::ptr::null_mut(),
    }
}
