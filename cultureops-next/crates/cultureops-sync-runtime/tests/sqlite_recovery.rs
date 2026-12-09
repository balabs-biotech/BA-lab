use cultureops_core::{
    ApplicationContext, ApplicationTransaction, LocalStorageScope, OfflineSyncQueuePort,
    OrganizationId, RequestId, SyncDeliveryOwnerToken, SyncOperation, SyncOperationId,
    SyncRetryPolicy, UserId,
};
use cultureops_storage_sqlite::SqliteLocalStore;
use cultureops_sync_runtime::{
    claim_next_delivery, recover_ambiguous_acknowledgement, recover_ambiguous_claim,
    SyncRuntimeAcknowledgementRecoveryRequest, SyncRuntimeClaimOutcome,
    SyncRuntimeClaimRecoveryRequest, SyncRuntimeClaimRequest, SyncRuntimePolicy,
};
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};

static NEXT_DATABASE_ID: AtomicU64 = AtomicU64::new(1);

fn database_path() -> PathBuf {
    let id = NEXT_DATABASE_ID.fetch_add(1, Ordering::Relaxed);
    std::env::temp_dir().join(format!(
        "cultureops-sync-recovery-{}-{id}.sqlite",
        std::process::id()
    ))
}

fn scope() -> LocalStorageScope {
    let context = ApplicationContext::new(
        UserId::parse("recovery-user").unwrap(),
        OrganizationId::parse("recovery-org").unwrap(),
        RequestId::parse("recovery-request").unwrap(),
    );
    LocalStorageScope::from_context(&context)
}

fn seed_pending_operation(store: &SqliteLocalStore, scope: &LocalStorageScope) -> SyncOperationId {
    let operation_id = SyncOperationId::parse("recovery-operation-1").unwrap();
    let operation = SyncOperation::new(operation_id.clone(), scope.clone(), "payload".to_owned());
    let mut transaction = store.begin_local(scope).unwrap();
    assert_eq!(
        store.enqueue(&mut transaction, scope, operation).unwrap(),
        cultureops_core::SyncEnqueueOutcome::Queued
    );
    transaction.commit().unwrap();
    operation_id
}

fn claim_request<'a>(
    scope: &'a LocalStorageScope,
    now: i64,
    owner: &'static str,
    retry_policy: &'a SyncRetryPolicy,
    policy: &'a SyncRuntimePolicy,
) -> SyncRuntimeClaimRequest<'a> {
    // Retry and lease policy are deterministic; owner tokens are unique per attempt.
    SyncRuntimeClaimRequest {
        scope,
        read_limit: 16,
        now,
        retry_policy,
        server_minimum_delay_seconds: None,
        policy,
        owner_token: SyncDeliveryOwnerToken::parse(owner).unwrap(),
        lease_duration_seconds: 90,
    }
}

#[test]
fn sqlite_reopen_recovers_a_committed_lease_and_reclaims_only_after_expiry() {
    let path = database_path();
    let scope = scope();
    let store = SqliteLocalStore::open(&path).unwrap();
    let operation_id = seed_pending_operation(&store, &scope);
    let retry_policy = SyncRetryPolicy::new(5, 60).unwrap();
    let runtime_policy = SyncRuntimePolicy::new(120, 60, 10).unwrap();

    let first_claim = claim_next_delivery(
        &store,
        &store,
        claim_request(
            &scope,
            100,
            "worker-before-crash",
            &retry_policy,
            &runtime_policy,
        ),
    )
    .unwrap();
    match first_claim {
        SyncRuntimeClaimOutcome::Claimed { operation, lease } => {
            assert_eq!(operation.id(), &operation_id);
            assert_eq!(lease.expires_at(), 190);
        }
        other => panic!("expected first durable claim, got {other:?}"),
    }

    // Reopen the file to model a process restart after the claim commit.
    drop(store);
    let reopened = SqliteLocalStore::open(&path).unwrap();

    let recovery = recover_ambiguous_claim(
        &reopened,
        &reopened,
        SyncRuntimeClaimRecoveryRequest {
            scope: &scope,
            operation_id: &operation_id,
            previous_attempt_count: 0,
            read_limit: 16,
            now: 120,
        },
    )
    .unwrap();
    assert_eq!(
        recovery,
        cultureops_core::SyncClaimRecoveryDecision::WaitUntil(190)
    );

    // A second worker cannot claim or send while the persisted lease is live.
    assert_eq!(
        claim_next_delivery(
            &reopened,
            &reopened,
            claim_request(
                &scope,
                120,
                "worker-during-live-lease",
                &retry_policy,
                &runtime_policy,
            ),
        )
        .unwrap(),
        SyncRuntimeClaimOutcome::WaitUntil(190)
    );

    let expired_recovery = recover_ambiguous_claim(
        &reopened,
        &reopened,
        SyncRuntimeClaimRecoveryRequest {
            scope: &scope,
            operation_id: &operation_id,
            previous_attempt_count: 0,
            read_limit: 16,
            now: 190,
        },
    )
    .unwrap();
    assert_eq!(
        expired_recovery,
        cultureops_core::SyncClaimRecoveryDecision::ReevaluateQueue
    );

    let replacement_claim = claim_next_delivery(
        &reopened,
        &reopened,
        claim_request(
            &scope,
            190,
            "worker-after-expiry",
            &retry_policy,
            &runtime_policy,
        ),
    )
    .unwrap();
    match replacement_claim {
        SyncRuntimeClaimOutcome::Claimed { operation, lease } => {
            assert_eq!(operation.id(), &operation_id);
            assert_eq!(lease.owner_token().as_str(), "worker-after-expiry");
            assert_eq!(lease.expires_at(), 280);
        }
        other => panic!("expected replacement claim after expiry, got {other:?}"),
    }

    drop(reopened);
    let _ = std::fs::remove_file(path);
}

#[test]
fn sqlite_reopen_recognizes_acknowledgement_after_ambiguous_commit_without_redelivery() {
    let path = database_path();
    let scope = scope();
    let store = SqliteLocalStore::open(&path).unwrap();
    let operation_id = seed_pending_operation(&store, &scope);
    let retry_policy = SyncRetryPolicy::new(5, 60).unwrap();
    let runtime_policy = SyncRuntimePolicy::new(120, 60, 10).unwrap();

    let claimed = claim_next_delivery(
        &store,
        &store,
        claim_request(
            &scope,
            100,
            "worker-acknowledging",
            &retry_policy,
            &runtime_policy,
        ),
    )
    .unwrap();
    let lease = match claimed {
        SyncRuntimeClaimOutcome::Claimed { operation, lease } => {
            assert_eq!(operation.id(), &operation_id);
            lease
        }
        other => panic!("expected claim before acknowledgement, got {other:?}"),
    };

    // Simulate the local acknowledgement commit succeeding while its result is lost.
    let mut transaction = store.begin_local(&scope).unwrap();
    <SqliteLocalStore as OfflineSyncQueuePort<_, String>>::acknowledge_claimed(
        &store,
        &mut transaction,
        &scope,
        &lease,
        110,
    )
    .unwrap();
    transaction.commit().unwrap();
    drop(store);

    let reopened = SqliteLocalStore::open(&path).unwrap();
    let recovery = recover_ambiguous_acknowledgement(
        &reopened,
        &reopened,
        SyncRuntimeAcknowledgementRecoveryRequest {
            scope: &scope,
            operation_id: &operation_id,
        },
    )
    .unwrap();

    assert_eq!(
        recovery,
        cultureops_core::SyncAcknowledgementRecoveryDecision::CompleteLocally
    );

    // A terminal operation must no longer appear in the pending FIFO.
    let mut transaction = reopened.begin_local(&scope).unwrap();
    let pending = reopened
        .pending_entries(&mut transaction, &scope, 16)
        .unwrap();
    transaction.commit().unwrap();
    assert!(pending.is_empty());

    // Recovery must not make the acknowledged operation eligible for another claim.
    assert_eq!(
        claim_next_delivery(
            &reopened,
            &reopened,
            claim_request(
                &scope,
                120,
                "worker-after-ambiguous-ack",
                &retry_policy,
                &runtime_policy,
            ),
        )
        .unwrap(),
        SyncRuntimeClaimOutcome::Idle
    );

    drop(reopened);
    let _ = std::fs::remove_file(path);
}
