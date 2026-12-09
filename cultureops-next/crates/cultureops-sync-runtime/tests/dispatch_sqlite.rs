use cultureops_core::{
    ApplicationContext, ApplicationTransaction, LocalStorageScope, OfflineSyncQueuePort,
    OrganizationId, RequestId, SyncApplyReceipt, SyncApplyRequest, SyncCapabilityDocument,
    SyncDeliveryOwnerToken, SyncDigestCapability, SyncOperation, SyncOperationId,
    SyncPayloadDigest, SyncPayloadMetadata, SyncPayloadSchemaCapability, SyncProtocolVersion,
    SyncRetryPolicy, SyncServerResponse, SyncTransportEnvelope, UserId,
};
use cultureops_storage_sqlite::SqliteLocalStore;
use cultureops_sync_runtime::{
    claim_next_delivery, dispatch_claimed_delivery, dispatch_claimed_delivery_with_clock,
    SyncRuntimeClaimOutcome, SyncRuntimeClaimRequest, SyncRuntimeClockDispatchRequest,
    SyncRuntimeDispatchRequest, SyncRuntimePolicy, SyncTransportPort,
};
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};

static NEXT_DATABASE_ID: AtomicU64 = AtomicU64::new(1);

struct AcceptedTransport {
    outcome: SyncServerResponse,
}

impl SyncTransportPort for AcceptedTransport {
    type Error = &'static str;

    fn send(&self, _envelope: &SyncTransportEnvelope) -> Result<SyncServerResponse, Self::Error> {
        Ok(self.outcome.clone())
    }
}

#[test]
fn sqlite_dispatch_sends_then_persists_acknowledgement_under_the_claimed_lease() {
    let id = NEXT_DATABASE_ID.fetch_add(1, Ordering::Relaxed);
    let path: PathBuf = std::env::temp_dir().join(format!(
        "cultureops-sync-dispatch-{}-{id}.sqlite",
        std::process::id()
    ));
    let context = ApplicationContext::new(
        UserId::parse("dispatch-user").unwrap(),
        OrganizationId::parse("dispatch-org").unwrap(),
        RequestId::parse("dispatch-request").unwrap(),
    );
    let scope = LocalStorageScope::from_context(&context);
    let bytes = b"measurement:temperature=22.5";
    let digest = SyncPayloadDigest::sha256(bytes);
    let metadata = SyncPayloadMetadata::from_canonical_bytes(
        "measurement",
        1,
        "sha256",
        "measurement-utf8-v1",
        bytes,
    )
    .unwrap();
    let operation_id = SyncOperationId::parse("dispatch-operation-1").unwrap();
    let operation = SyncOperation::new_versioned(
        operation_id.clone(),
        scope.clone(),
        String::from_utf8(bytes.to_vec()).unwrap(),
        metadata,
    );
    let apply_request = SyncApplyRequest::new(context, operation.clone(), digest).unwrap();
    let envelope = SyncTransportEnvelope::from_apply_request(
        apply_request,
        SyncProtocolVersion::CURRENT,
        1,
        None,
    )
    .unwrap();
    let capabilities = SyncCapabilityDocument::new(
        1,
        vec![1],
        vec![SyncPayloadSchemaCapability::new("measurement", vec![1]).unwrap()],
        false,
        1,
        1024,
        128,
        vec![SyncDigestCapability::new("sha256", "measurement-utf8-v1").unwrap()],
        vec!["per-item-results".into()],
    )
    .unwrap();

    let store = SqliteLocalStore::open(&path).unwrap();
    let mut transaction = store.begin_local(&scope).unwrap();
    assert_eq!(
        store.enqueue(&mut transaction, &scope, operation).unwrap(),
        cultureops_core::SyncEnqueueOutcome::Queued
    );
    transaction.commit().unwrap();

    let retry_policy = SyncRetryPolicy::new(5, 60).unwrap();
    let runtime_policy = SyncRuntimePolicy::new(120, 60, 10).unwrap();
    let claimed = claim_next_delivery(
        &store,
        &store,
        SyncRuntimeClaimRequest {
            scope: &scope,
            read_limit: 16,
            now: 100,
            retry_policy: &retry_policy,
            server_minimum_delay_seconds: None,
            policy: &runtime_policy,
            owner_token: SyncDeliveryOwnerToken::parse("dispatch-owner").unwrap(),
            lease_duration_seconds: 90,
        },
    )
    .unwrap();
    let (claimed_operation, lease) = match claimed {
        SyncRuntimeClaimOutcome::Claimed { operation, lease } => (*operation, lease),
        other => panic!("expected durable claim, got {other:?}"),
    };
    assert_eq!(claimed_operation.id(), &operation_id);

    let transport = AcceptedTransport {
        outcome: SyncServerResponse::Applied(SyncApplyReceipt::new(
            scope.clone(),
            operation_id.clone(),
            digest,
            7,
            115,
        )),
    };
    let result = dispatch_claimed_delivery(
        &store,
        &store,
        &transport,
        SyncRuntimeDispatchRequest {
            scope: &scope,
            operation: &claimed_operation,
            expected_digest: &digest,
            envelope: &envelope,
            lease: &lease,
            dispatch_now: 110,
            persistence_now: 120,
            capabilities: &capabilities,
        },
    )
    .unwrap();
    assert_eq!(
        result,
        cultureops_sync_runtime::SyncRuntimeApplyResult::Accepted {
            acknowledged_at: 115,
            server_revision: 7,
        }
    );

    let mut transaction = store.begin_local(&scope).unwrap();
    let pending = store.pending_entries(&mut transaction, &scope, 16).unwrap();
    transaction.commit().unwrap();
    assert!(pending.is_empty());

    drop(store);
    let _ = std::fs::remove_file(path);
}

#[test]
fn sqlite_dispatch_rejects_a_response_received_after_lease_expiry() {
    let id = NEXT_DATABASE_ID.fetch_add(1, Ordering::Relaxed);
    let path: PathBuf = std::env::temp_dir().join(format!(
        "cultureops-sync-late-response-{}-{id}.sqlite",
        std::process::id()
    ));
    let context = ApplicationContext::new(
        UserId::parse("dispatch-user").unwrap(),
        OrganizationId::parse("dispatch-org").unwrap(),
        RequestId::parse("dispatch-request").unwrap(),
    );
    let scope = LocalStorageScope::from_context(&context);
    let bytes = b"measurement:temperature=22.5";
    let digest = SyncPayloadDigest::sha256(bytes);
    let metadata = SyncPayloadMetadata::from_canonical_bytes(
        "measurement",
        1,
        "sha256",
        "measurement-utf8-v1",
        bytes,
    )
    .unwrap();
    let operation_id = SyncOperationId::parse("late-response-operation").unwrap();
    let operation = SyncOperation::new_versioned(
        operation_id.clone(),
        scope.clone(),
        String::from_utf8(bytes.to_vec()).unwrap(),
        metadata,
    );
    let apply_request = SyncApplyRequest::new(context, operation.clone(), digest).unwrap();
    let envelope = SyncTransportEnvelope::from_apply_request(
        apply_request,
        SyncProtocolVersion::CURRENT,
        1,
        None,
    )
    .unwrap();
    let capabilities = SyncCapabilityDocument::new(
        1,
        vec![1],
        vec![SyncPayloadSchemaCapability::new("measurement", vec![1]).unwrap()],
        false,
        1,
        1024,
        128,
        vec![SyncDigestCapability::new("sha256", "measurement-utf8-v1").unwrap()],
        vec!["per-item-results".into()],
    )
    .unwrap();

    let store = SqliteLocalStore::open(&path).unwrap();
    let mut transaction = store.begin_local(&scope).unwrap();
    assert_eq!(
        store.enqueue(&mut transaction, &scope, operation).unwrap(),
        cultureops_core::SyncEnqueueOutcome::Queued
    );
    transaction.commit().unwrap();

    let retry_policy = SyncRetryPolicy::new(5, 60).unwrap();
    let runtime_policy = SyncRuntimePolicy::new(120, 60, 10).unwrap();
    let claimed = claim_next_delivery(
        &store,
        &store,
        SyncRuntimeClaimRequest {
            scope: &scope,
            read_limit: 16,
            now: 100,
            retry_policy: &retry_policy,
            server_minimum_delay_seconds: None,
            policy: &runtime_policy,
            owner_token: SyncDeliveryOwnerToken::parse("late-response-owner").unwrap(),
            lease_duration_seconds: 90,
        },
    )
    .unwrap();
    let (claimed_operation, lease) = match claimed {
        SyncRuntimeClaimOutcome::Claimed { operation, lease } => (*operation, lease),
        other => panic!("expected durable claim, got {other:?}"),
    };

    let transport = AcceptedTransport {
        outcome: SyncServerResponse::Applied(SyncApplyReceipt::new(
            scope.clone(),
            operation_id,
            digest,
            7,
            115,
        )),
    };
    let mut clock_values = [110, 200].into_iter();
    let result = dispatch_claimed_delivery_with_clock(
        &store,
        &store,
        &transport,
        SyncRuntimeClockDispatchRequest {
            scope: &scope,
            operation: &claimed_operation,
            expected_digest: &digest,
            envelope: &envelope,
            lease: &lease,
            capabilities: &capabilities,
        },
        || clock_values.next().unwrap(),
    );

    assert!(matches!(
        result,
        Err(
            cultureops_sync_runtime::SyncRuntimeDispatchError::Persistence(
                cultureops_sync_runtime::SyncRuntimeApplyError::LeaseExpired
            )
        )
    ));

    let mut transaction = store.begin_local(&scope).unwrap();
    let pending = store.pending_entries(&mut transaction, &scope, 16).unwrap();
    transaction.commit().unwrap();
    assert_eq!(pending.len(), 1);

    drop(store);
    let _ = std::fs::remove_file(path);
}

#[test]
fn sqlite_dispatch_keeps_unauthorized_operation_pending() {
    let id = NEXT_DATABASE_ID.fetch_add(1, Ordering::Relaxed);
    let path: PathBuf = std::env::temp_dir().join(format!(
        "cultureops-sync-unauthorized-{}-{id}.sqlite",
        std::process::id()
    ));
    let context = ApplicationContext::new(
        UserId::parse("dispatch-user").unwrap(),
        OrganizationId::parse("dispatch-org").unwrap(),
        RequestId::parse("dispatch-request").unwrap(),
    );
    let scope = LocalStorageScope::from_context(&context);
    let bytes = b"measurement:temperature=22.5";
    let digest = SyncPayloadDigest::sha256(bytes);
    let metadata = SyncPayloadMetadata::from_canonical_bytes(
        "measurement",
        1,
        "sha256",
        "measurement-utf8-v1",
        bytes,
    )
    .unwrap();
    let operation_id = SyncOperationId::parse("dispatch-operation-1").unwrap();
    let operation = SyncOperation::new_versioned(
        operation_id.clone(),
        scope.clone(),
        String::from_utf8(bytes.to_vec()).unwrap(),
        metadata,
    );
    let apply_request = SyncApplyRequest::new(context, operation.clone(), digest).unwrap();
    let envelope = SyncTransportEnvelope::from_apply_request(
        apply_request,
        SyncProtocolVersion::CURRENT,
        1,
        None,
    )
    .unwrap();
    let capabilities = SyncCapabilityDocument::new(
        1,
        vec![1],
        vec![SyncPayloadSchemaCapability::new("measurement", vec![1]).unwrap()],
        false,
        1,
        1024,
        128,
        vec![SyncDigestCapability::new("sha256", "measurement-utf8-v1").unwrap()],
        vec!["per-item-results".into()],
    )
    .unwrap();

    let store = SqliteLocalStore::open(&path).unwrap();
    let mut transaction = store.begin_local(&scope).unwrap();
    assert_eq!(
        store.enqueue(&mut transaction, &scope, operation).unwrap(),
        cultureops_core::SyncEnqueueOutcome::Queued
    );
    transaction.commit().unwrap();

    let retry_policy = SyncRetryPolicy::new(5, 60).unwrap();
    let runtime_policy = SyncRuntimePolicy::new(120, 60, 10).unwrap();
    let claimed = claim_next_delivery(
        &store,
        &store,
        SyncRuntimeClaimRequest {
            scope: &scope,
            read_limit: 16,
            now: 100,
            retry_policy: &retry_policy,
            server_minimum_delay_seconds: None,
            policy: &runtime_policy,
            owner_token: SyncDeliveryOwnerToken::parse("dispatch-owner").unwrap(),
            lease_duration_seconds: 90,
        },
    )
    .unwrap();
    let (claimed_operation, lease) = match claimed {
        SyncRuntimeClaimOutcome::Claimed { operation, lease } => (*operation, lease),
        other => panic!("expected durable claim, got {other:?}"),
    };
    assert_eq!(claimed_operation.id(), &operation_id);

    let transport = AcceptedTransport {
        outcome: SyncServerResponse::Unauthorized(cultureops_core::SyncServerUnauthorized::new(
            cultureops_core::SyncServerAuthorizationCode::SessionExpired,
            true,
        )),
    };
    let result = dispatch_claimed_delivery(
        &store,
        &store,
        &transport,
        SyncRuntimeDispatchRequest {
            scope: &scope,
            operation: &claimed_operation,
            expected_digest: &digest,
            envelope: &envelope,
            lease: &lease,
            dispatch_now: 110,
            persistence_now: 120,
            capabilities: &capabilities,
        },
    )
    .unwrap();
    assert_eq!(
        result,
        cultureops_sync_runtime::SyncRuntimeApplyResult::Unauthorized {
            code: cultureops_core::SyncServerAuthorizationCode::SessionExpired,
            reauthentication_required: true,
        }
    );

    let mut transaction = store.begin_local(&scope).unwrap();
    let pending = store.pending_entries(&mut transaction, &scope, 16).unwrap();
    transaction.commit().unwrap();
    assert_eq!(pending.len(), 1);

    drop(store);
    let _ = std::fs::remove_file(path);
}

#[test]
fn sqlite_dispatch_keeps_retryable_operation_pending() {
    let id = NEXT_DATABASE_ID.fetch_add(1, Ordering::Relaxed);
    let path: PathBuf = std::env::temp_dir().join(format!(
        "cultureops-sync-retryable-{}-{id}.sqlite",
        std::process::id()
    ));
    let context = ApplicationContext::new(
        UserId::parse("dispatch-user").unwrap(),
        OrganizationId::parse("dispatch-org").unwrap(),
        RequestId::parse("dispatch-request").unwrap(),
    );
    let scope = LocalStorageScope::from_context(&context);
    let bytes = b"measurement:temperature=22.5";
    let digest = SyncPayloadDigest::sha256(bytes);
    let metadata = SyncPayloadMetadata::from_canonical_bytes(
        "measurement",
        1,
        "sha256",
        "measurement-utf8-v1",
        bytes,
    )
    .unwrap();
    let operation_id = SyncOperationId::parse("dispatch-operation-1").unwrap();
    let operation = SyncOperation::new_versioned(
        operation_id.clone(),
        scope.clone(),
        String::from_utf8(bytes.to_vec()).unwrap(),
        metadata,
    );
    let apply_request = SyncApplyRequest::new(context, operation.clone(), digest).unwrap();
    let envelope = SyncTransportEnvelope::from_apply_request(
        apply_request,
        SyncProtocolVersion::CURRENT,
        1,
        None,
    )
    .unwrap();
    let capabilities = SyncCapabilityDocument::new(
        1,
        vec![1],
        vec![SyncPayloadSchemaCapability::new("measurement", vec![1]).unwrap()],
        false,
        1,
        1024,
        128,
        vec![SyncDigestCapability::new("sha256", "measurement-utf8-v1").unwrap()],
        vec!["per-item-results".into()],
    )
    .unwrap();

    let store = SqliteLocalStore::open(&path).unwrap();
    let mut transaction = store.begin_local(&scope).unwrap();
    assert_eq!(
        store.enqueue(&mut transaction, &scope, operation).unwrap(),
        cultureops_core::SyncEnqueueOutcome::Queued
    );
    transaction.commit().unwrap();

    let retry_policy = SyncRetryPolicy::new(5, 60).unwrap();
    let runtime_policy = SyncRuntimePolicy::new(120, 60, 10).unwrap();
    let claimed = claim_next_delivery(
        &store,
        &store,
        SyncRuntimeClaimRequest {
            scope: &scope,
            read_limit: 16,
            now: 100,
            retry_policy: &retry_policy,
            server_minimum_delay_seconds: None,
            policy: &runtime_policy,
            owner_token: SyncDeliveryOwnerToken::parse("dispatch-owner").unwrap(),
            lease_duration_seconds: 90,
        },
    )
    .unwrap();
    let (claimed_operation, lease) = match claimed {
        SyncRuntimeClaimOutcome::Claimed { operation, lease } => (*operation, lease),
        other => panic!("expected durable claim, got {other:?}"),
    };
    assert_eq!(claimed_operation.id(), &operation_id);

    let transport = AcceptedTransport {
        outcome: SyncServerResponse::RetryableFailure(
            cultureops_core::SyncServerRetryableFailure::new(
                cultureops_core::SyncServerTransientCode::RateLimited,
                Some(45),
                Some("request-123".into()),
            )
            .unwrap(),
        ),
    };
    let result = dispatch_claimed_delivery(
        &store,
        &store,
        &transport,
        SyncRuntimeDispatchRequest {
            scope: &scope,
            operation: &claimed_operation,
            expected_digest: &digest,
            envelope: &envelope,
            lease: &lease,
            dispatch_now: 110,
            persistence_now: 120,
            capabilities: &capabilities,
        },
    )
    .unwrap();
    assert_eq!(
        result,
        cultureops_sync_runtime::SyncRuntimeApplyResult::RetryableFailure {
            code: cultureops_core::SyncServerTransientCode::RateLimited,
            retry_after_seconds: Some(45),
        }
    );

    let mut transaction = store.begin_local(&scope).unwrap();
    let pending = store.pending_entries(&mut transaction, &scope, 16).unwrap();
    transaction.commit().unwrap();
    assert_eq!(pending.len(), 1);

    drop(store);
    let _ = std::fs::remove_file(path);
}

#[test]
fn sqlite_dispatch_persists_conflict_without_acknowledging() {
    let id = NEXT_DATABASE_ID.fetch_add(1, Ordering::Relaxed);
    let path: PathBuf = std::env::temp_dir().join(format!(
        "cultureops-sync-conflict-{}-{id}.sqlite",
        std::process::id()
    ));
    let context = ApplicationContext::new(
        UserId::parse("dispatch-user").unwrap(),
        OrganizationId::parse("dispatch-org").unwrap(),
        RequestId::parse("dispatch-request").unwrap(),
    );
    let scope = LocalStorageScope::from_context(&context);
    let bytes = b"measurement:temperature=22.5";
    let digest = SyncPayloadDigest::sha256(bytes);
    let metadata = SyncPayloadMetadata::from_canonical_bytes(
        "measurement",
        1,
        "sha256",
        "measurement-utf8-v1",
        bytes,
    )
    .unwrap();
    let operation_id = SyncOperationId::parse("dispatch-operation-1").unwrap();
    let operation = SyncOperation::new_versioned(
        operation_id.clone(),
        scope.clone(),
        String::from_utf8(bytes.to_vec()).unwrap(),
        metadata,
    );
    let apply_request = SyncApplyRequest::new(context, operation.clone(), digest).unwrap();
    let envelope = SyncTransportEnvelope::from_apply_request(
        apply_request,
        SyncProtocolVersion::CURRENT,
        1,
        None,
    )
    .unwrap();
    let capabilities = SyncCapabilityDocument::new(
        1,
        vec![1],
        vec![SyncPayloadSchemaCapability::new("measurement", vec![1]).unwrap()],
        false,
        1,
        1024,
        128,
        vec![SyncDigestCapability::new("sha256", "measurement-utf8-v1").unwrap()],
        vec!["per-item-results".into()],
    )
    .unwrap();

    let store = SqliteLocalStore::open(&path).unwrap();
    let mut transaction = store.begin_local(&scope).unwrap();
    assert_eq!(
        store.enqueue(&mut transaction, &scope, operation).unwrap(),
        cultureops_core::SyncEnqueueOutcome::Queued
    );
    transaction.commit().unwrap();

    let retry_policy = SyncRetryPolicy::new(5, 60).unwrap();
    let runtime_policy = SyncRuntimePolicy::new(120, 60, 10).unwrap();
    let claimed = claim_next_delivery(
        &store,
        &store,
        SyncRuntimeClaimRequest {
            scope: &scope,
            read_limit: 16,
            now: 100,
            retry_policy: &retry_policy,
            server_minimum_delay_seconds: None,
            policy: &runtime_policy,
            owner_token: SyncDeliveryOwnerToken::parse("dispatch-owner").unwrap(),
            lease_duration_seconds: 90,
        },
    )
    .unwrap();
    let (claimed_operation, lease) = match claimed {
        SyncRuntimeClaimOutcome::Claimed { operation, lease } => (*operation, lease),
        other => panic!("expected durable claim, got {other:?}"),
    };
    assert_eq!(claimed_operation.id(), &operation_id);

    let transport = AcceptedTransport {
        outcome: SyncServerResponse::Conflict(cultureops_core::SyncServerConflict::new(
            operation_id.clone(),
            cultureops_core::SyncServerConflictCode::ConcurrentModification,
            Some(8),
            None,
        )),
    };
    let result = dispatch_claimed_delivery(
        &store,
        &store,
        &transport,
        SyncRuntimeDispatchRequest {
            scope: &scope,
            operation: &claimed_operation,
            expected_digest: &digest,
            envelope: &envelope,
            lease: &lease,
            dispatch_now: 110,
            persistence_now: 120,
            capabilities: &capabilities,
        },
    )
    .unwrap();
    assert_eq!(
        result,
        cultureops_sync_runtime::SyncRuntimeApplyResult::ConflictRecorded {
            kind: cultureops_core::SyncConflictKind::ConcurrentModification,
            conflicted_at: 120,
        }
    );

    let mut transaction = store.begin_local(&scope).unwrap();
    let phase = store
        .operation_phase(&mut transaction, &scope, &operation_id)
        .unwrap();
    transaction.commit().unwrap();
    assert_eq!(
        phase,
        Some(cultureops_core::SyncOperationPhaseKind::Conflicted {
            kind: cultureops_core::SyncConflictKind::ConcurrentModification,
        })
    );

    drop(store);
    let _ = std::fs::remove_file(path);
}

#[test]
fn sqlite_dispatch_keeps_permanently_rejected_operation_unacknowledged() {
    let id = NEXT_DATABASE_ID.fetch_add(1, Ordering::Relaxed);
    let path: PathBuf = std::env::temp_dir().join(format!(
        "cultureops-sync-rejected-{}-{id}.sqlite",
        std::process::id()
    ));
    let context = ApplicationContext::new(
        UserId::parse("dispatch-user").unwrap(),
        OrganizationId::parse("dispatch-org").unwrap(),
        RequestId::parse("dispatch-request").unwrap(),
    );
    let scope = LocalStorageScope::from_context(&context);
    let bytes = b"measurement:temperature=22.5";
    let digest = SyncPayloadDigest::sha256(bytes);
    let metadata = SyncPayloadMetadata::from_canonical_bytes(
        "measurement",
        1,
        "sha256",
        "measurement-utf8-v1",
        bytes,
    )
    .unwrap();
    let operation_id = SyncOperationId::parse("dispatch-operation-1").unwrap();
    let operation = SyncOperation::new_versioned(
        operation_id.clone(),
        scope.clone(),
        String::from_utf8(bytes.to_vec()).unwrap(),
        metadata,
    );
    let apply_request = SyncApplyRequest::new(context, operation.clone(), digest).unwrap();
    let envelope = SyncTransportEnvelope::from_apply_request(
        apply_request,
        SyncProtocolVersion::CURRENT,
        1,
        None,
    )
    .unwrap();
    let capabilities = SyncCapabilityDocument::new(
        1,
        vec![1],
        vec![SyncPayloadSchemaCapability::new("measurement", vec![1]).unwrap()],
        false,
        1,
        1024,
        128,
        vec![SyncDigestCapability::new("sha256", "measurement-utf8-v1").unwrap()],
        vec!["per-item-results".into()],
    )
    .unwrap();

    let store = SqliteLocalStore::open(&path).unwrap();
    let mut transaction = store.begin_local(&scope).unwrap();
    assert_eq!(
        store.enqueue(&mut transaction, &scope, operation).unwrap(),
        cultureops_core::SyncEnqueueOutcome::Queued
    );
    transaction.commit().unwrap();

    let retry_policy = SyncRetryPolicy::new(5, 60).unwrap();
    let runtime_policy = SyncRuntimePolicy::new(120, 60, 10).unwrap();
    let claimed = claim_next_delivery(
        &store,
        &store,
        SyncRuntimeClaimRequest {
            scope: &scope,
            read_limit: 16,
            now: 100,
            retry_policy: &retry_policy,
            server_minimum_delay_seconds: None,
            policy: &runtime_policy,
            owner_token: SyncDeliveryOwnerToken::parse("dispatch-owner").unwrap(),
            lease_duration_seconds: 90,
        },
    )
    .unwrap();
    let (claimed_operation, lease) = match claimed {
        SyncRuntimeClaimOutcome::Claimed { operation, lease } => (*operation, lease),
        other => panic!("expected durable claim, got {other:?}"),
    };
    assert_eq!(claimed_operation.id(), &operation_id);

    let transport = AcceptedTransport {
        outcome: SyncServerResponse::Rejected(cultureops_core::SyncServerRejected::new(
            cultureops_core::SyncServerRejectionCode::InvalidEnvelope,
            None,
        )),
    };
    let result = dispatch_claimed_delivery(
        &store,
        &store,
        &transport,
        SyncRuntimeDispatchRequest {
            scope: &scope,
            operation: &claimed_operation,
            expected_digest: &digest,
            envelope: &envelope,
            lease: &lease,
            dispatch_now: 110,
            persistence_now: 120,
            capabilities: &capabilities,
        },
    )
    .unwrap();
    assert_eq!(
        result,
        cultureops_sync_runtime::SyncRuntimeApplyResult::Rejected {
            code: cultureops_core::SyncServerRejectionCode::InvalidEnvelope,
        }
    );

    drop(store);
    let reopened = SqliteLocalStore::open(&path).unwrap();
    let mut transaction = reopened.begin_local(&scope).unwrap();
    let phase = reopened
        .operation_phase(&mut transaction, &scope, &operation_id)
        .unwrap();
    let pending = reopened
        .pending_entries(&mut transaction, &scope, 16)
        .unwrap();
    let pending_operations = reopened.pending(&mut transaction, &scope, 16).unwrap();
    transaction.commit().unwrap();
    assert_eq!(
        phase,
        Some(cultureops_core::SyncOperationPhaseKind::Rejected {
            code: cultureops_core::SyncServerRejectionCode::InvalidEnvelope,
        }),
        "a permanent rejection must survive as its own terminal phase"
    );
    assert!(
        pending.is_empty(),
        "a permanently rejected operation must leave the retry metadata queue"
    );
    assert!(
        pending_operations.is_empty(),
        "a permanently rejected operation must leave the operation queue"
    );

    drop(reopened);
    let _ = std::fs::remove_file(path);
}
