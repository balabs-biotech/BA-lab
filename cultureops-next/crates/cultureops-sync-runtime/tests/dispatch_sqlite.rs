use cultureops_core::{
    ApplicationContext, ApplicationTransaction, LocalStorageScope, LocalStorageUnitOfWork,
    OfflineSyncQueuePort, OrganizationId, RequestId, SyncApplyReceipt, SyncApplyRequest,
    SyncCapabilityDocument, SyncDeliveryOwnerToken, SyncDigestCapability, SyncOperation,
    SyncOperationId, SyncPayloadDigest, SyncPayloadMetadata, SyncPayloadSchemaCapability,
    SyncProtocolVersion, SyncRetryPolicy, SyncServerResponse, SyncTransportEnvelope, UserId,
};
use cultureops_storage_sqlite::{SqliteLocalStore, SqliteStorageError, SqliteTransaction};
use cultureops_sync_runtime::{
    claim_next_delivery, dispatch_claimed_delivery, dispatch_claimed_delivery_with_clock,
    run_one_sync_worker_invocation, SyncRuntimeClaimOutcome, SyncRuntimeClaimRequest,
    SyncRuntimeClockDispatchRequest, SyncRuntimeDispatchRequest, SyncRuntimePolicy,
    SyncRuntimeTokenClaimRequest, SyncRuntimeWorkerRequest, SyncTransportPort,
};
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};

static NEXT_DATABASE_ID: AtomicU64 = AtomicU64::new(1);

fn block_on<F: std::future::Future>(future: F) -> F::Output {
    use std::sync::Arc;
    use std::task::{Context, Poll, Wake, Waker};
    struct TestWake;
    impl Wake for TestWake {
        fn wake(self: Arc<Self>) {}
    }

    let waker = Waker::from(Arc::new(TestWake));
    let mut context = Context::from_waker(&waker);
    let mut future = Box::pin(future);
    loop {
        match future.as_mut().poll(&mut context) {
            Poll::Ready(output) => return output,
            Poll::Pending => std::thread::yield_now(),
        }
    }
}

struct AcceptedTransport {
    outcome: SyncServerResponse,
}

impl SyncTransportPort for AcceptedTransport {
    type Error = &'static str;

    async fn send(
        &self,
        _envelope: &SyncTransportEnvelope,
    ) -> Result<SyncServerResponse, Self::Error> {
        // Model a browser-style future: it suspends once and is deliberately !Send.
        let local_only_state = std::rc::Rc::new(());
        let mut suspended = false;
        std::future::poll_fn(|context| {
            if suspended {
                std::task::Poll::Ready(())
            } else {
                suspended = true;
                context.waker().wake_by_ref();
                std::task::Poll::Pending
            }
        })
        .await;
        assert_eq!(std::rc::Rc::strong_count(&local_only_state), 1);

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
    let result = block_on(dispatch_claimed_delivery(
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
    ))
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
    let result = block_on(dispatch_claimed_delivery_with_clock(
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
    ));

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
    let result = block_on(dispatch_claimed_delivery(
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
    ))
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
    let result = block_on(dispatch_claimed_delivery(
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
    ))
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
    let result = block_on(dispatch_claimed_delivery(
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
    ))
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
    let result = block_on(dispatch_claimed_delivery(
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
    ))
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

/// Injects a lost commit confirmation only after SQLite has durably committed.
/// This exercises the ambiguous-commit boundary without replacing SQLite itself.
#[derive(Debug)]
enum AmbiguousCommitError {
    Storage(SqliteStorageError),
    LostCommitConfirmation,
}

impl From<SqliteStorageError> for AmbiguousCommitError {
    fn from(error: SqliteStorageError) -> Self {
        Self::Storage(error)
    }
}

impl std::fmt::Display for AmbiguousCommitError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Storage(error) => write!(formatter, "SQLite storage error: {error}"),
            Self::LostCommitConfirmation => {
                formatter.write_str("SQLite commit confirmation was lost")
            }
        }
    }
}

struct AmbiguousCommitTransaction {
    inner: Option<SqliteTransaction>,
    lose_next_confirmation: std::sync::Arc<std::sync::atomic::AtomicBool>,
    lose_after_commits: std::sync::Arc<std::sync::atomic::AtomicUsize>,
}

impl ApplicationTransaction for AmbiguousCommitTransaction {
    type Error = AmbiguousCommitError;

    fn commit(mut self) -> Result<(), Self::Error> {
        self.inner
            .take()
            .expect("transaction is committed only once")
            .commit()
            .map_err(AmbiguousCommitError::Storage)?;
        let mut remaining = self
            .lose_after_commits
            .load(std::sync::atomic::Ordering::SeqCst);
        let countdown_reached = loop {
            let next = if remaining == 0 {
                usize::MAX
            } else {
                remaining - 1
            };
            match self.lose_after_commits.compare_exchange_weak(
                remaining,
                next,
                std::sync::atomic::Ordering::SeqCst,
                std::sync::atomic::Ordering::SeqCst,
            ) {
                Ok(_) => break remaining == 0,
                Err(actual) => remaining = actual,
            }
        };
        if self
            .lose_next_confirmation
            .swap(false, std::sync::atomic::Ordering::SeqCst)
            || countdown_reached
        {
            return Err(AmbiguousCommitError::LostCommitConfirmation);
        }
        Ok(())
    }
}

struct AmbiguousCommitUnitOfWork<'a> {
    store: &'a SqliteLocalStore,
    lose_next_confirmation: std::sync::Arc<std::sync::atomic::AtomicBool>,
    lose_after_commits: std::sync::Arc<std::sync::atomic::AtomicUsize>,
}

impl LocalStorageUnitOfWork for AmbiguousCommitUnitOfWork<'_> {
    type Error = AmbiguousCommitError;
    type Transaction = AmbiguousCommitTransaction;

    fn begin_local(&self, scope: &LocalStorageScope) -> Result<Self::Transaction, Self::Error> {
        Ok(AmbiguousCommitTransaction {
            inner: Some(
                self.store
                    .begin_local(scope)
                    .map_err(AmbiguousCommitError::Storage)?,
            ),
            lose_next_confirmation: std::sync::Arc::clone(&self.lose_next_confirmation),
            lose_after_commits: std::sync::Arc::clone(&self.lose_after_commits),
        })
    }
}

struct AmbiguousCommitQueue<'a> {
    store: &'a SqliteLocalStore,
}

impl AmbiguousCommitQueue<'_> {
    fn inner(transaction: &mut AmbiguousCommitTransaction) -> &mut SqliteTransaction {
        transaction
            .inner
            .as_mut()
            .expect("queue operation requires an active SQLite transaction")
    }
}

impl OfflineSyncQueuePort<AmbiguousCommitTransaction, String> for AmbiguousCommitQueue<'_> {
    type Error = AmbiguousCommitError;

    fn enqueue(
        &self,
        transaction: &mut AmbiguousCommitTransaction,
        scope: &LocalStorageScope,
        operation: SyncOperation<String>,
    ) -> Result<cultureops_core::SyncEnqueueOutcome, Self::Error> {
        self.store
            .enqueue(Self::inner(transaction), scope, operation)
            .map_err(Into::into)
    }

    fn pending(
        &self,
        transaction: &mut AmbiguousCommitTransaction,
        scope: &LocalStorageScope,
        limit: usize,
    ) -> Result<Vec<SyncOperation<String>>, Self::Error> {
        self.store
            .pending(Self::inner(transaction), scope, limit)
            .map_err(Into::into)
    }

    fn pending_entries(
        &self,
        transaction: &mut AmbiguousCommitTransaction,
        scope: &LocalStorageScope,
        limit: usize,
    ) -> Result<Vec<cultureops_core::SyncQueueEntry<String>>, Self::Error> {
        self.store
            .pending_entries(Self::inner(transaction), scope, limit)
            .map_err(Into::into)
    }

    fn operation_phase(
        &self,
        transaction: &mut AmbiguousCommitTransaction,
        scope: &LocalStorageScope,
        operation_id: &SyncOperationId,
    ) -> Result<Option<cultureops_core::SyncOperationPhaseKind>, Self::Error> {
        self.store
            .operation_phase(Self::inner(transaction), scope, operation_id)
            .map_err(Into::into)
    }

    fn record_attempt(
        &self,
        transaction: &mut AmbiguousCommitTransaction,
        scope: &LocalStorageScope,
        operation_id: &SyncOperationId,
        attempted_at: i64,
    ) -> Result<u32, Self::Error> {
        self.store
            .record_attempt(Self::inner(transaction), scope, operation_id, attempted_at)
            .map_err(Into::into)
    }

    fn claim_delivery(
        &self,
        transaction: &mut AmbiguousCommitTransaction,
        scope: &LocalStorageScope,
        lease: &cultureops_core::SyncDeliveryLease,
        claimed_at: i64,
    ) -> Result<bool, Self::Error> {
        <SqliteLocalStore as OfflineSyncQueuePort<SqliteTransaction, String>>::claim_delivery(
            self.store,
            Self::inner(transaction),
            scope,
            lease,
            claimed_at,
        )
        .map_err(Into::into)
    }

    fn schedule_retry_claimed(
        &self,
        transaction: &mut AmbiguousCommitTransaction,
        scope: &LocalStorageScope,
        lease: &cultureops_core::SyncDeliveryLease,
        response_received_at: i64,
        retry_after_seconds: Option<u64>,
    ) -> Result<(), Self::Error> {
        <SqliteLocalStore as OfflineSyncQueuePort<SqliteTransaction, String>>::schedule_retry_claimed(
            self.store,
            Self::inner(transaction),
            scope,
            lease,
            response_received_at,
            retry_after_seconds,
        )
        .map_err(Into::into)
    }

    fn acknowledge_claimed(
        &self,
        transaction: &mut AmbiguousCommitTransaction,
        scope: &LocalStorageScope,
        lease: &cultureops_core::SyncDeliveryLease,
        acknowledged_at: i64,
    ) -> Result<(), Self::Error> {
        <SqliteLocalStore as OfflineSyncQueuePort<SqliteTransaction, String>>::acknowledge_claimed(
            self.store,
            Self::inner(transaction),
            scope,
            lease,
            acknowledged_at,
        )
        .map_err(Into::into)
    }

    fn mark_conflict_claimed(
        &self,
        transaction: &mut AmbiguousCommitTransaction,
        scope: &LocalStorageScope,
        conflict: cultureops_core::SyncConflict,
        lease: &cultureops_core::SyncDeliveryLease,
        conflicted_at: i64,
    ) -> Result<(), Self::Error> {
        <SqliteLocalStore as OfflineSyncQueuePort<SqliteTransaction, String>>::mark_conflict_claimed(
            self.store,
            Self::inner(transaction),
            scope,
            conflict,
            lease,
            conflicted_at,
        )
        .map_err(Into::into)
    }

    fn mark_rejected_claimed(
        &self,
        transaction: &mut AmbiguousCommitTransaction,
        scope: &LocalStorageScope,
        operation_id: &SyncOperationId,
        code: cultureops_core::SyncServerRejectionCode,
        lease: &cultureops_core::SyncDeliveryLease,
        rejected_at: i64,
    ) -> Result<(), Self::Error> {
        <SqliteLocalStore as OfflineSyncQueuePort<SqliteTransaction, String>>::mark_rejected_claimed(
            self.store,
            Self::inner(transaction),
            scope,
            operation_id,            code,
            lease,
            rejected_at,
        )
        .map_err(Into::into)
    }
    fn acknowledge(
        &self,
        transaction: &mut AmbiguousCommitTransaction,
        scope: &LocalStorageScope,
        acknowledgement: cultureops_core::SyncAcknowledgement,
    ) -> Result<(), Self::Error> {
        self.store
            .acknowledge(Self::inner(transaction), scope, acknowledgement)
            .map_err(Into::into)
    }

    fn mark_conflict(
        &self,
        transaction: &mut AmbiguousCommitTransaction,
        scope: &LocalStorageScope,
        conflict: cultureops_core::SyncConflict,
    ) -> Result<(), Self::Error> {
        self.store
            .mark_conflict(Self::inner(transaction), scope, conflict)
            .map_err(Into::into)
    }

    fn resolve_conflict(
        &self,
        transaction: &mut AmbiguousCommitTransaction,
        scope: &LocalStorageScope,
        resolution: cultureops_core::SyncConflictResolution<String>,
        resolved_at: i64,
    ) -> Result<cultureops_core::SyncConflictResolutionOutcome, Self::Error> {
        self.store
            .resolve_conflict(Self::inner(transaction), scope, resolution, resolved_at)
            .map_err(Into::into)
    }
}

struct LostConfirmationTransport {
    lose_next_confirmation: std::sync::Arc<std::sync::atomic::AtomicBool>,
    calls: std::sync::atomic::AtomicUsize,
    scope: LocalStorageScope,
    operation_id: SyncOperationId,
    digest: SyncPayloadDigest,
}

impl SyncTransportPort for LostConfirmationTransport {
    type Error = &'static str;

    async fn send(
        &self,
        _envelope: &SyncTransportEnvelope,
    ) -> Result<SyncServerResponse, Self::Error> {
        self.calls.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        self.lose_next_confirmation
            .store(true, std::sync::atomic::Ordering::SeqCst);
        Ok(SyncServerResponse::Applied(SyncApplyReceipt::new(
            self.scope.clone(),
            self.operation_id.clone(),
            self.digest,
            7,
            115,
        )))
    }
}

#[test]
fn one_shot_worker_recovers_ambiguous_sqlite_claim_commit_without_preparing_or_sending() {
    use cultureops_sync_runtime::{
        run_one_sync_worker_invocation, SyncRuntimeTokenClaimRequest, SyncRuntimeWorkerRequest,
    };

    struct NeverTransport {
        calls: std::sync::atomic::AtomicUsize,
    }

    impl SyncTransportPort for NeverTransport {
        type Error = &'static str;

        async fn send(
            &self,
            _envelope: &SyncTransportEnvelope,
        ) -> Result<SyncServerResponse, Self::Error> {
            self.calls.fetch_add(1, Ordering::SeqCst);
            panic!("transport must not run after an ambiguous claim commit with a live lease");
        }
    }

    let id = NEXT_DATABASE_ID.fetch_add(1, Ordering::Relaxed);
    let path: PathBuf = std::env::temp_dir().join(format!(
        "cultureops-sync-ambiguous-claim-{}-{id}.sqlite",
        std::process::id()
    ));
    let context = ApplicationContext::new(
        UserId::parse("ambiguous-claim-user").unwrap(),
        OrganizationId::parse("ambiguous-claim-org").unwrap(),
        RequestId::parse("ambiguous-claim-request").unwrap(),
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
    let operation_id = SyncOperationId::parse("ambiguous-claim-operation").unwrap();
    let operation = SyncOperation::new_versioned(
        operation_id.clone(),
        scope.clone(),
        String::from_utf8(bytes.to_vec()).unwrap(),
        metadata,
    );
    let store = SqliteLocalStore::open(&path).unwrap();
    let mut enqueue = store.begin_local(&scope).unwrap();
    assert_eq!(
        store.enqueue(&mut enqueue, &scope, operation).unwrap(),
        cultureops_core::SyncEnqueueOutcome::Queued
    );
    enqueue.commit().unwrap();

    let unit = AmbiguousCommitUnitOfWork {
        store: &store,
        lose_next_confirmation: std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false)),
        // The first worker transaction is the FIFO snapshot; the second is
        // the durable claim. Lose only the second commit confirmation.
        lose_after_commits: std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(1)),
    };
    let queue = AmbiguousCommitQueue { store: &store };
    let transport = NeverTransport {
        calls: std::sync::atomic::AtomicUsize::new(0),
    };
    let retry_policy = SyncRetryPolicy::new(5, 60).unwrap();
    let runtime_policy = SyncRuntimePolicy::new(120, 60, 10).unwrap();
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
    let preparations = std::sync::atomic::AtomicUsize::new(0);

    let result = block_on(run_one_sync_worker_invocation(
        &unit,
        &queue,
        &transport,
        SyncRuntimeWorkerRequest {
            claim: SyncRuntimeTokenClaimRequest {
                scope: &scope,
                read_limit: 16,
                now: 100,
                retry_policy: &retry_policy,
                server_minimum_delay_seconds: None,
                policy: &runtime_policy,
                lease_duration_seconds: 90,
            },
            capabilities: &capabilities,
        },
        || Ok::<_, &'static str>(SyncDeliveryOwnerToken::parse("ambiguous-claim-owner").unwrap()),
        |_| {
            preparations.fetch_add(1, Ordering::SeqCst);
            Err::<cultureops_sync_runtime::SyncRuntimePreparedEnvelope, _>(
                "envelope must not be prepared",
            )
        },
        || 110,
    ))
    .unwrap();

    assert_eq!(
        result,
        cultureops_sync_runtime::SyncRuntimeWorkerOutcome::WaitUntil(190)
    );
    assert_eq!(preparations.load(Ordering::SeqCst), 0);
    assert_eq!(transport.calls.load(Ordering::SeqCst), 0);

    drop(unit);
    drop(store);
    let reopened = SqliteLocalStore::open(&path).unwrap();
    let mut read = reopened.begin_local(&scope).unwrap();
    let pending = reopened.pending_entries(&mut read, &scope, 16).unwrap();
    assert_eq!(pending.len(), 1);
    assert_eq!(pending[0].operation().id(), &operation_id);
    assert_eq!(pending[0].attempt_count(), 1);
    assert_eq!(pending[0].last_attempt_at(), Some(100));
    assert_eq!(pending[0].delivery_lease_expires_at(), Some(190));
    assert_eq!(
        pending[0].operation().payload_metadata().unwrap().digest(),
        &digest
    );
    read.commit().unwrap();

    drop(reopened);
    let _ = std::fs::remove_file(path);
}

#[test]
fn one_shot_dispatch_recovers_acknowledgement_after_sqlite_commit_confirmation_is_lost() {
    use cultureops_sync_runtime::{
        run_one_sync_worker_invocation, SyncRuntimeTokenClaimRequest, SyncRuntimeWorkerRequest,
    };

    let id = NEXT_DATABASE_ID.fetch_add(1, Ordering::Relaxed);
    let path: PathBuf = std::env::temp_dir().join(format!(
        "cultureops-sync-ambiguous-worker-{}-{id}.sqlite",
        std::process::id()
    ));
    let context = ApplicationContext::new(
        UserId::parse("ambiguous-worker-user").unwrap(),
        OrganizationId::parse("ambiguous-worker-org").unwrap(),
        RequestId::parse("ambiguous-worker-request").unwrap(),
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
    let operation_id = SyncOperationId::parse("ambiguous-worker-operation").unwrap();
    let operation = SyncOperation::new_versioned(
        operation_id.clone(),
        scope.clone(),
        String::from_utf8(bytes.to_vec()).unwrap(),
        metadata,
    );
    let store = SqliteLocalStore::open(&path).unwrap();
    let mut enqueue = store.begin_local(&scope).unwrap();
    assert_eq!(
        store.enqueue(&mut enqueue, &scope, operation).unwrap(),
        cultureops_core::SyncEnqueueOutcome::Queued
    );
    enqueue.commit().unwrap();

    let lose_next_confirmation = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
    let unit = AmbiguousCommitUnitOfWork {
        store: &store,
        lose_next_confirmation: std::sync::Arc::clone(&lose_next_confirmation),
        lose_after_commits: std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(usize::MAX)),
    };
    let queue = AmbiguousCommitQueue { store: &store };
    let transport = LostConfirmationTransport {
        lose_next_confirmation,
        calls: std::sync::atomic::AtomicUsize::new(0),
        scope: scope.clone(),
        operation_id: operation_id.clone(),
        digest,
    };
    let retry_policy = SyncRetryPolicy::new(5, 60).unwrap();
    let runtime_policy = SyncRuntimePolicy::new(120, 60, 10).unwrap();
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

    let dispatched = block_on(run_one_sync_worker_invocation(
        &unit,
        &queue,
        &transport,
        SyncRuntimeWorkerRequest {
            claim: SyncRuntimeTokenClaimRequest {
                scope: &scope,
                read_limit: 16,
                now: 100,
                retry_policy: &retry_policy,
                server_minimum_delay_seconds: None,
                policy: &runtime_policy,
                lease_duration_seconds: 90,
            },
            capabilities: &capabilities,
        },
        || Ok::<_, &'static str>(SyncDeliveryOwnerToken::parse("ambiguous-worker-owner").unwrap()),
        |claimed_operation| {
            let request = SyncApplyRequest::new(context.clone(), claimed_operation.clone(), digest)
                .map_err(|_| "could not create apply request")?;
            let envelope = SyncTransportEnvelope::from_apply_request(
                request,
                SyncProtocolVersion::CURRENT,
                1,
                None,
            )
            .map_err(|_| "could not create transport envelope")?;
            Ok::<_, &'static str>(cultureops_sync_runtime::SyncRuntimePreparedEnvelope {
                expected_digest: digest,
                envelope,
            })
        },
        || 110,
    ));

    assert_eq!(
        dispatched.unwrap(),
        cultureops_sync_runtime::SyncRuntimeWorkerOutcome::RecoveredAcknowledgement
    );
    assert_eq!(transport.calls.load(std::sync::atomic::Ordering::SeqCst), 1);

    let mut read = store.begin_local(&scope).unwrap();
    assert_eq!(
        store
            .operation_phase(&mut read, &scope, &operation_id)
            .unwrap(),
        Some(cultureops_core::SyncOperationPhaseKind::Acknowledged)
    );
    assert!(store
        .pending_entries(&mut read, &scope, 16)
        .unwrap()
        .is_empty());
    read.commit().unwrap();
    assert_eq!(transport.calls.load(std::sync::atomic::Ordering::SeqCst), 1);

    drop(store);
    let _ = std::fs::remove_file(path);
}

#[test]
fn sqlite_worker_cancellation_during_transport_keeps_operation_pending_until_lease_expiry() {
    use std::future::Future;
    use std::sync::atomic::{AtomicBool, Ordering as AtomicOrdering};
    use std::sync::Arc;
    use std::task::{Context, Poll, Wake, Waker};

    struct PendingTransport {
        started: Arc<AtomicBool>,
    }

    impl SyncTransportPort for PendingTransport {
        type Error = &'static str;

        async fn send(
            &self,
            _envelope: &SyncTransportEnvelope,
        ) -> Result<SyncServerResponse, Self::Error> {
            self.started.store(true, AtomicOrdering::SeqCst);
            std::future::pending::<Result<SyncServerResponse, Self::Error>>().await
        }
    }

    struct TestWake;
    impl Wake for TestWake {
        fn wake(self: Arc<Self>) {}
    }

    let id = NEXT_DATABASE_ID.fetch_add(1, Ordering::Relaxed);
    let path: PathBuf = std::env::temp_dir().join(format!(
        "cultureops-sync-cancelled-transport-{}-{id}.sqlite",
        std::process::id()
    ));
    let context = ApplicationContext::new(
        UserId::parse("cancel-user").unwrap(),
        OrganizationId::parse("cancel-org").unwrap(),
        RequestId::parse("cancel-request").unwrap(),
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
    let operation_id = SyncOperationId::parse("cancelled-transport-operation").unwrap();
    let operation = SyncOperation::new_versioned(
        operation_id.clone(),
        scope.clone(),
        String::from_utf8(bytes.to_vec()).unwrap(),
        metadata,
    );

    let store = SqliteLocalStore::open(&path).unwrap();
    let mut transaction = store.begin_local(&scope).unwrap();
    assert_eq!(
        store.enqueue(&mut transaction, &scope, operation).unwrap(),
        cultureops_core::SyncEnqueueOutcome::Queued
    );
    transaction.commit().unwrap();

    let retry_policy = SyncRetryPolicy::new(5, 60).unwrap();
    let runtime_policy = SyncRuntimePolicy::new(120, 60, 10).unwrap();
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
    let started = Arc::new(AtomicBool::new(false));
    let transport = PendingTransport {
        started: Arc::clone(&started),
    };

    let mut worker = Box::pin(run_one_sync_worker_invocation(
        &store,
        &store,
        &transport,
        SyncRuntimeWorkerRequest {
            claim: SyncRuntimeTokenClaimRequest {
                scope: &scope,
                read_limit: 16,
                now: 100,
                retry_policy: &retry_policy,
                server_minimum_delay_seconds: None,
                policy: &runtime_policy,
                lease_duration_seconds: 90,
            },
            capabilities: &capabilities,
        },
        || Ok::<_, &'static str>(SyncDeliveryOwnerToken::parse("cancelled-worker-owner").unwrap()),
        |claimed_operation| {
            let request = SyncApplyRequest::new(context.clone(), claimed_operation.clone(), digest)
                .map_err(|_| "could not create apply request")?;
            let envelope = SyncTransportEnvelope::from_apply_request(
                request,
                SyncProtocolVersion::CURRENT,
                1,
                None,
            )
            .map_err(|_| "could not create transport envelope")?;
            Ok::<_, &'static str>(cultureops_sync_runtime::SyncRuntimePreparedEnvelope {
                expected_digest: digest,
                envelope,
            })
        },
        || 110,
    ));

    let waker = Waker::from(Arc::new(TestWake));
    let mut context = Context::from_waker(&waker);
    assert!(
        matches!(worker.as_mut().poll(&mut context), Poll::Pending),
        "the worker must be suspended inside the in-flight transport"
    );
    assert!(
        started.load(AtomicOrdering::SeqCst),
        "the transport must have started before cancellation"
    );

    // Dropping the worker future models task cancellation while the network
    // result is unknown. The durable claim must survive; no local success is
    // written merely because the future was dropped.
    drop(worker);
    drop(store);

    let reopened = SqliteLocalStore::open(&path).unwrap();
    let mut transaction = reopened.begin_local(&scope).unwrap();
    let pending = reopened
        .pending_entries(&mut transaction, &scope, 16)
        .unwrap();
    transaction.commit().unwrap();
    assert_eq!(pending.len(), 1);
    assert_eq!(pending[0].operation().id(), &operation_id);
    assert_eq!(pending[0].attempt_count(), 1);
    assert_eq!(pending[0].last_attempt_at(), Some(100));
    assert_eq!(pending[0].delivery_lease_expires_at(), Some(190));
    let restored_metadata = pending[0].operation().payload_metadata().unwrap();
    assert_eq!(restored_metadata.digest(), &digest);
    assert_eq!(
        restored_metadata.canonical_payload_bytes(),
        Some(bytes.as_slice())
    );

    // A second worker must wait for the original committed lease to expire.
    assert_eq!(
        claim_next_delivery(
            &reopened,
            &reopened,
            SyncRuntimeClaimRequest {
                scope: &scope,
                read_limit: 16,
                now: 120,
                retry_policy: &retry_policy,
                server_minimum_delay_seconds: None,
                policy: &runtime_policy,
                owner_token: SyncDeliveryOwnerToken::parse("worker-during-cancelled-lease")
                    .unwrap(),
                lease_duration_seconds: 90,
            },
        )
        .unwrap(),
        SyncRuntimeClaimOutcome::WaitUntil(190)
    );

    // Once the lease expires, the same durable operation (and therefore the
    // same operation identity and payload digest) becomes claimable again.
    let replacement = claim_next_delivery(
        &reopened,
        &reopened,
        SyncRuntimeClaimRequest {
            scope: &scope,
            read_limit: 16,
            now: 190,
            retry_policy: &retry_policy,
            server_minimum_delay_seconds: None,
            policy: &runtime_policy,
            owner_token: SyncDeliveryOwnerToken::parse("worker-after-cancelled-lease").unwrap(),
            lease_duration_seconds: 90,
        },
    )
    .unwrap();
    match replacement {
        SyncRuntimeClaimOutcome::Claimed {
            operation: claimed_operation,
            lease,
        } => {
            assert_eq!(claimed_operation.id(), &operation_id);
            assert_eq!(lease.owner_token().as_str(), "worker-after-cancelled-lease");
            assert_eq!(SyncPayloadDigest::sha256(bytes), digest);
        }
        other => panic!("expected the same operation to be reclaimable, got {other:?}"),
    }

    drop(reopened);
    let _ = std::fs::remove_file(path);
}

#[test]
fn sqlite_worker_retries_accepted_operation_after_response_is_lost() {
    use std::future::Future;
    use std::sync::atomic::{AtomicUsize, Ordering as AtomicOrdering};
    use std::sync::{Arc, Mutex};
    use std::task::{Context, Poll, Wake, Waker};

    struct AcceptThenLoseResponse {
        accepted: Mutex<Option<(SyncOperationId, SyncPayloadDigest)>>,
        calls: AtomicUsize,
        scope: LocalStorageScope,
    }

    impl SyncTransportPort for AcceptThenLoseResponse {
        type Error = &'static str;

        async fn send(
            &self,
            envelope: &SyncTransportEnvelope,
        ) -> Result<SyncServerResponse, Self::Error> {
            let identity = (envelope.operation_id().clone(), *envelope.payload_digest());
            let call = self.calls.fetch_add(1, AtomicOrdering::SeqCst);
            if call == 0 {
                *self.accepted.lock().unwrap() = Some(identity);
                // The simulated server has committed the operation, but its
                // response is lost while the client future remains pending.
                std::future::pending::<Result<SyncServerResponse, Self::Error>>().await
            } else {
                assert_eq!(*self.accepted.lock().unwrap(), Some(identity.clone()));
                Ok(SyncServerResponse::AlreadyApplied(SyncApplyReceipt::new(
                    self.scope.clone(),
                    identity.0,
                    identity.1,
                    12,
                    205,
                )))
            }
        }
    }

    struct TestWake;
    impl Wake for TestWake {
        fn wake(self: Arc<Self>) {}
    }

    let id = NEXT_DATABASE_ID.fetch_add(1, Ordering::Relaxed);
    let path: PathBuf = std::env::temp_dir().join(format!(
        "cultureops-sync-lost-response-{}-{id}.sqlite",
        std::process::id()
    ));
    let context = ApplicationContext::new(
        UserId::parse("lost-response-user").unwrap(),
        OrganizationId::parse("lost-response-org").unwrap(),
        RequestId::parse("lost-response-request").unwrap(),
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
    let operation_id = SyncOperationId::parse("lost-response-operation").unwrap();
    let operation = SyncOperation::new_versioned(
        operation_id.clone(),
        scope.clone(),
        String::from_utf8(bytes.to_vec()).unwrap(),
        metadata,
    );

    let store = SqliteLocalStore::open(&path).unwrap();
    let mut transaction = store.begin_local(&scope).unwrap();
    assert_eq!(
        store.enqueue(&mut transaction, &scope, operation).unwrap(),
        cultureops_core::SyncEnqueueOutcome::Queued
    );
    transaction.commit().unwrap();

    let retry_policy = SyncRetryPolicy::new(5, 60).unwrap();
    let runtime_policy = SyncRuntimePolicy::new(120, 60, 10).unwrap();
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
    let transport = AcceptThenLoseResponse {
        accepted: Mutex::new(None),
        calls: AtomicUsize::new(0),
        scope: scope.clone(),
    };

    let mut first_worker = Box::pin(run_one_sync_worker_invocation(
        &store,
        &store,
        &transport,
        SyncRuntimeWorkerRequest {
            claim: SyncRuntimeTokenClaimRequest {
                scope: &scope,
                read_limit: 16,
                now: 100,
                retry_policy: &retry_policy,
                server_minimum_delay_seconds: None,
                policy: &runtime_policy,
                lease_duration_seconds: 90,
            },
            capabilities: &capabilities,
        },
        || Ok::<_, &'static str>(SyncDeliveryOwnerToken::parse("lost-response-owner-1").unwrap()),
        |claimed_operation| {
            let request = SyncApplyRequest::new(context.clone(), claimed_operation.clone(), digest)
                .map_err(|_| "could not create apply request")?;
            let envelope = SyncTransportEnvelope::from_apply_request(
                request,
                SyncProtocolVersion::CURRENT,
                1,
                None,
            )
            .map_err(|_| "could not create transport envelope")?;
            Ok::<_, &'static str>(cultureops_sync_runtime::SyncRuntimePreparedEnvelope {
                expected_digest: digest,
                envelope,
            })
        },
        || 110,
    ));

    let waker = Waker::from(Arc::new(TestWake));
    let mut task_context = Context::from_waker(&waker);
    assert!(matches!(
        first_worker.as_mut().poll(&mut task_context),
        Poll::Pending
    ));
    assert_eq!(transport.calls.load(AtomicOrdering::SeqCst), 1);
    assert_eq!(
        *transport.accepted.lock().unwrap(),
        Some((operation_id.clone(), digest))
    );

    // The server has accepted the first request; cancel the client before its
    // response arrives. The durable local operation remains unacknowledged.
    drop(first_worker);
    let mut transaction = store.begin_local(&scope).unwrap();
    assert_eq!(
        store
            .operation_phase(&mut transaction, &scope, &operation_id)
            .unwrap(),
        Some(cultureops_core::SyncOperationPhaseKind::Pending)
    );
    transaction.commit().unwrap();

    // After lease expiry, the worker retries the same operation. The server
    // recognizes its stable identity and digest and returns AlreadyApplied.
    let retried = block_on(run_one_sync_worker_invocation(
        &store,
        &store,
        &transport,
        SyncRuntimeWorkerRequest {
            claim: SyncRuntimeTokenClaimRequest {
                scope: &scope,
                read_limit: 16,
                now: 190,
                retry_policy: &retry_policy,
                server_minimum_delay_seconds: None,
                policy: &runtime_policy,
                lease_duration_seconds: 90,
            },
            capabilities: &capabilities,
        },
        || Ok::<_, &'static str>(SyncDeliveryOwnerToken::parse("lost-response-owner-2").unwrap()),
        |claimed_operation| {
            let request = SyncApplyRequest::new(context.clone(), claimed_operation.clone(), digest)
                .map_err(|_| "could not create apply request")?;
            let envelope = SyncTransportEnvelope::from_apply_request(
                request,
                SyncProtocolVersion::CURRENT,
                1,
                None,
            )
            .map_err(|_| "could not create transport envelope")?;
            Ok::<_, &'static str>(cultureops_sync_runtime::SyncRuntimePreparedEnvelope {
                expected_digest: digest,
                envelope,
            })
        },
        || 200,
    ))
    .unwrap();

    assert_eq!(transport.calls.load(AtomicOrdering::SeqCst), 2);
    assert!(matches!(
        retried,
        cultureops_sync_runtime::SyncRuntimeWorkerOutcome::Delivered(
            cultureops_sync_runtime::SyncRuntimeApplyResult::Accepted {
                server_revision: 12,
                ..
            }
        )
    ));

    let mut transaction = store.begin_local(&scope).unwrap();
    assert_eq!(
        store
            .operation_phase(&mut transaction, &scope, &operation_id)
            .unwrap(),
        Some(cultureops_core::SyncOperationPhaseKind::Acknowledged)
    );
    assert!(store
        .pending_entries(&mut transaction, &scope, 16)
        .unwrap()
        .is_empty());
    transaction.commit().unwrap();

    drop(store);
    let _ = std::fs::remove_file(path);
}

#[test]
fn sqlite_worker_transport_error_preserves_claim_until_expiry_then_reclaims_same_operation() {
    struct FailingTransport;

    impl SyncTransportPort for FailingTransport {
        type Error = &'static str;

        async fn send(
            &self,
            _envelope: &SyncTransportEnvelope,
        ) -> Result<SyncServerResponse, Self::Error> {
            Err("network unavailable")
        }
    }

    let id = NEXT_DATABASE_ID.fetch_add(1, Ordering::Relaxed);
    let path: PathBuf = std::env::temp_dir().join(format!(
        "cultureops-sync-transport-error-{}-{id}.sqlite",
        std::process::id()
    ));
    let context = ApplicationContext::new(
        UserId::parse("transport-error-user").unwrap(),
        OrganizationId::parse("transport-error-org").unwrap(),
        RequestId::parse("transport-error-request").unwrap(),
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
    let operation_id = SyncOperationId::parse("transport-error-operation").unwrap();
    let operation = SyncOperation::new_versioned(
        operation_id.clone(),
        scope.clone(),
        String::from_utf8(bytes.to_vec()).unwrap(),
        metadata,
    );
    let store = SqliteLocalStore::open(&path).unwrap();
    let mut enqueue = store.begin_local(&scope).unwrap();
    assert_eq!(
        store.enqueue(&mut enqueue, &scope, operation).unwrap(),
        cultureops_core::SyncEnqueueOutcome::Queued
    );
    enqueue.commit().unwrap();

    let retry_policy = SyncRetryPolicy::new(5, 60).unwrap();
    let runtime_policy = SyncRuntimePolicy::new(120, 60, 10).unwrap();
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

    let error = block_on(run_one_sync_worker_invocation(
        &store,
        &store,
        &FailingTransport,
        SyncRuntimeWorkerRequest {
            claim: SyncRuntimeTokenClaimRequest {
                scope: &scope,
                read_limit: 16,
                now: 100,
                retry_policy: &retry_policy,
                server_minimum_delay_seconds: None,
                policy: &runtime_policy,
                lease_duration_seconds: 90,
            },
            capabilities: &capabilities,
        },
        || Ok::<_, &'static str>(SyncDeliveryOwnerToken::parse("transport-error-owner").unwrap()),
        |claimed_operation| {
            let request = SyncApplyRequest::new(context.clone(), claimed_operation.clone(), digest)
                .map_err(|_| "could not create apply request")?;
            let envelope = SyncTransportEnvelope::from_apply_request(
                request,
                SyncProtocolVersion::CURRENT,
                1,
                None,
            )
            .map_err(|_| "could not create transport envelope")?;
            Ok::<_, &'static str>(cultureops_sync_runtime::SyncRuntimePreparedEnvelope {
                expected_digest: digest,
                envelope,
            })
        },
        || 110,
    ))
    .unwrap_err();

    assert!(matches!(
        error,
        cultureops_sync_runtime::SyncRuntimeWorkerError::Dispatch(
            cultureops_sync_runtime::SyncRuntimeDispatchError::Transport(
                cultureops_sync_runtime::SyncRuntimeTransportError::Transport(
                    "network unavailable"
                )
            )
        )
    ));

    let mut read = store.begin_local(&scope).unwrap();
    assert_eq!(
        store
            .operation_phase(&mut read, &scope, &operation_id)
            .unwrap(),
        Some(cultureops_core::SyncOperationPhaseKind::Pending)
    );
    let pending = store.pending_entries(&mut read, &scope, 16).unwrap();
    assert_eq!(pending.len(), 1);
    assert_eq!(pending[0].operation().id(), &operation_id);
    assert_eq!(pending[0].attempt_count(), 1);
    assert_eq!(pending[0].last_attempt_at(), Some(100));
    assert_eq!(pending[0].delivery_lease_expires_at(), Some(190));
    assert_eq!(
        pending[0].operation().payload_metadata().unwrap().digest(),
        &digest
    );
    read.commit().unwrap();

    // Simulate a process restart: close the original SQLite connection and
    // recover the claim exclusively from durable state.
    drop(store);
    let reopened = SqliteLocalStore::open(&path).unwrap();

    assert_eq!(
        claim_next_delivery(
            &reopened,
            &reopened,
            SyncRuntimeClaimRequest {
                scope: &scope,
                read_limit: 16,
                now: 120,
                retry_policy: &retry_policy,
                server_minimum_delay_seconds: None,
                policy: &runtime_policy,
                owner_token: SyncDeliveryOwnerToken::parse("transport-error-too-early").unwrap(),
                lease_duration_seconds: 90,
            },
        )
        .unwrap(),
        SyncRuntimeClaimOutcome::WaitUntil(190)
    );

    match claim_next_delivery(
        &reopened,
        &reopened,
        SyncRuntimeClaimRequest {
            scope: &scope,
            read_limit: 16,
            now: 190,
            retry_policy: &retry_policy,
            server_minimum_delay_seconds: None,
            policy: &runtime_policy,
            owner_token: SyncDeliveryOwnerToken::parse("transport-error-recovered").unwrap(),
            lease_duration_seconds: 90,
        },
    )
    .unwrap()
    {
        SyncRuntimeClaimOutcome::Claimed {
            operation: claimed,
            lease,
        } => {
            assert_eq!(claimed.id(), &operation_id);
            assert_eq!(lease.owner_token().as_str(), "transport-error-recovered");
            assert_eq!(SyncPayloadDigest::sha256(bytes), digest);
        }
        other => panic!("expected the original operation to be reclaimable, got {other:?}"),
    }

    drop(reopened);
    let _ = std::fs::remove_file(path);
}

#[test]
fn sqlite_outbox_isolates_identical_operation_ids_between_users_in_one_organization() {
    let id = NEXT_DATABASE_ID.fetch_add(1, Ordering::Relaxed);
    let path = std::env::temp_dir().join(format!(
        "cultureops-sync-tenant-isolation-{}-{id}.sqlite",
        std::process::id()
    ));
    let first_context = ApplicationContext::new(
        UserId::parse("tenant-user-one").unwrap(),
        OrganizationId::parse("shared-organization").unwrap(),
        RequestId::parse("tenant-request-one").unwrap(),
    );
    let second_context = ApplicationContext::new(
        UserId::parse("tenant-user-two").unwrap(),
        OrganizationId::parse("shared-organization").unwrap(),
        RequestId::parse("tenant-request-two").unwrap(),
    );
    let first_scope = LocalStorageScope::from_context(&first_context);
    let second_scope = LocalStorageScope::from_context(&second_context);
    let shared_operation_id = SyncOperationId::parse("same-client-operation-id").unwrap();
    let store = SqliteLocalStore::open(&path).unwrap();

    for (scope, payload) in [
        (&first_scope, "payload-for-user-one"),
        (&second_scope, "payload-for-user-two"),
    ] {
        let operation = SyncOperation::new(
            shared_operation_id.clone(),
            scope.clone(),
            payload.to_owned(),
        );
        let mut transaction = store.begin_local(scope).unwrap();
        assert_eq!(
            store.enqueue(&mut transaction, scope, operation).unwrap(),
            cultureops_core::SyncEnqueueOutcome::Queued
        );
        transaction.commit().unwrap();
    }

    for (scope, expected_payload) in [
        (&first_scope, "payload-for-user-one"),
        (&second_scope, "payload-for-user-two"),
    ] {
        let mut transaction = store.begin_local(scope).unwrap();
        let entries = store.pending_entries(&mut transaction, scope, 8).unwrap();
        transaction.commit().unwrap();
        assert_eq!(entries.len(), 1);
        assert_eq!(entries[0].operation().id(), &shared_operation_id);
        assert_eq!(entries[0].operation().payload(), expected_payload);
    }

    drop(store);
    let _ = std::fs::remove_file(path);
}

#[test]
fn sqlite_delivery_claims_are_isolated_by_user_even_for_identical_operation_ids() {
    let id = NEXT_DATABASE_ID.fetch_add(1, Ordering::Relaxed);
    let path = std::env::temp_dir().join(format!(
        "cultureops-sync-claim-isolation-{}-{id}.sqlite",
        std::process::id()
    ));
    let first_context = ApplicationContext::new(
        UserId::parse("claim-user-one").unwrap(),
        OrganizationId::parse("claim-shared-org").unwrap(),
        RequestId::parse("claim-request-one").unwrap(),
    );
    let second_context = ApplicationContext::new(
        UserId::parse("claim-user-two").unwrap(),
        OrganizationId::parse("claim-shared-org").unwrap(),
        RequestId::parse("claim-request-two").unwrap(),
    );
    let first_scope = LocalStorageScope::from_context(&first_context);
    let second_scope = LocalStorageScope::from_context(&second_context);
    let operation_id = SyncOperationId::parse("shared-operation-id").unwrap();
    let store = SqliteLocalStore::open(&path).unwrap();

    for scope in [&first_scope, &second_scope] {
        let operation = SyncOperation::new(operation_id.clone(), scope.clone(), "payload".to_owned());
        let mut transaction = store.begin_local(scope).unwrap();
        store.enqueue(&mut transaction, scope, operation).unwrap();
        transaction.commit().unwrap();
    }

    let retry_policy = SyncRetryPolicy::new(5, 60).unwrap();
    let policy = SyncRuntimePolicy::new(120, 60, 10).unwrap();
    for (scope, owner) in [
        (&first_scope, "claim-owner-one"),
        (&second_scope, "claim-owner-two"),
    ] {
        let result = claim_next_delivery(
            &store,
            &store,
            SyncRuntimeClaimRequest {
                scope,
                read_limit: 8,
                now: 100,
                retry_policy: &retry_policy,
                server_minimum_delay_seconds: None,
                policy: &policy,
                owner_token: SyncDeliveryOwnerToken::parse(owner).unwrap(),
                lease_duration_seconds: 30,
            },
        )
        .unwrap();
        match result {
            SyncRuntimeClaimOutcome::Claimed { operation, lease } => {
                assert_eq!(operation.id(), &operation_id);
                assert_eq!(lease.owner_token().as_str(), owner);
            }
            other => panic!("expected independent tenant claim, got {other:?}"),
        }
    }

    drop(store);
    let _ = std::fs::remove_file(path);
}

#[test]
fn sqlite_outbox_and_delivery_claims_are_isolated_between_organizations_for_one_user() {
    let id = NEXT_DATABASE_ID.fetch_add(1, Ordering::Relaxed);
    let path = std::env::temp_dir().join(format!(
        "cultureops-sync-organization-isolation-{}-{id}.sqlite",
        std::process::id()
    ));
    let first_context = ApplicationContext::new(
        UserId::parse("shared-user").unwrap(),
        OrganizationId::parse("organization-alpha").unwrap(),
        RequestId::parse("organization-request-alpha").unwrap(),
    );
    let second_context = ApplicationContext::new(
        UserId::parse("shared-user").unwrap(),
        OrganizationId::parse("organization-beta").unwrap(),
        RequestId::parse("organization-request-beta").unwrap(),
    );
    let first_scope = LocalStorageScope::from_context(&first_context);
    let second_scope = LocalStorageScope::from_context(&second_context);
    let operation_id = SyncOperationId::parse("same-operation-in-two-organizations").unwrap();
    let store = SqliteLocalStore::open(&path).unwrap();

    for (scope, payload) in [
        (&first_scope, "alpha-payload"),
        (&second_scope, "beta-payload"),
    ] {
        let operation =
            SyncOperation::new(operation_id.clone(), scope.clone(), payload.to_owned());
        let mut transaction = store.begin_local(scope).unwrap();
        assert_eq!(
            store.enqueue(&mut transaction, scope, operation).unwrap(),
            cultureops_core::SyncEnqueueOutcome::Queued
        );
        transaction.commit().unwrap();
    }

    for (scope, expected_payload) in [
        (&first_scope, "alpha-payload"),
        (&second_scope, "beta-payload"),
    ] {
        let mut transaction = store.begin_local(scope).unwrap();
        let entries = store.pending_entries(&mut transaction, scope, 8).unwrap();
        transaction.commit().unwrap();
        assert_eq!(entries.len(), 1);
        assert_eq!(entries[0].operation().id(), &operation_id);
        assert_eq!(entries[0].operation().payload(), expected_payload);
    }

    let retry_policy = SyncRetryPolicy::new(5, 60).unwrap();
    let policy = SyncRuntimePolicy::new(120, 60, 10).unwrap();
    for (scope, owner) in [
        (&first_scope, "organization-owner-alpha"),
        (&second_scope, "organization-owner-beta"),
    ] {
        let result = claim_next_delivery(
            &store,
            &store,
            SyncRuntimeClaimRequest {
                scope,
                read_limit: 8,
                now: 100,
                retry_policy: &retry_policy,
                server_minimum_delay_seconds: None,
                policy: &policy,
                owner_token: SyncDeliveryOwnerToken::parse(owner).unwrap(),
                lease_duration_seconds: 30,
            },
        )
        .unwrap();
        match result {
            SyncRuntimeClaimOutcome::Claimed { operation, lease } => {
                assert_eq!(operation.id(), &operation_id);
                assert_eq!(lease.owner_token().as_str(), owner);
            }
            other => panic!("expected independent organization claim, got {other:?}"),
        }
    }

    drop(store);
    let _ = std::fs::remove_file(path);
}
