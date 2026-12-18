//! Platform-independent synchronization runtime policy.
//!
//! This crate owns runtime orchestration policy; platform schedulers and
//! transports are supplied by Android/Web adapters.

use cultureops_core::{
    ApplicationTransaction, SyncAcknowledgementRecoveryDecision, SyncDeliveryLease,
    SyncDeliveryLeaseError, SyncDeliveryOwnerToken, SyncOperationId,
};

use cultureops_core::{
    decide_ambiguous_sync_acknowledgement_recovery, decide_ambiguous_sync_claim_recovery,
    decide_next_sync_delivery, LocalStorageScope, LocalStorageUnitOfWork, OfflineSyncQueuePort,
    SyncApplyOutcome, SyncCapabilityDocument, SyncClaimRecoveryDecision, SyncConflict,
    SyncConflictKind, SyncDeliveryDecision, SyncOperation, SyncPayloadDigest, SyncQueueEntryError,
    SyncRetryPolicy, SyncServerAuthorizationCode, SyncServerConflictCode, SyncServerRejectionCode,
    SyncServerResponse, SyncServerResponseIntegrityError, SyncServerTransientCode,
    SyncTransportEnvelope, SyncTransportEnvelopeValidationError,
};

/// Identifies the storage phase that failed while taking an outbox snapshot.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum SyncRuntimeStorageStage {
    BeginRead,
    ReadPendingEntries,
    CommitRead,
    BeginRecoveryRead,
    ReadRecoveryEntries,
    CommitRecoveryRead,
    BeginClaim,
    ClaimDelivery,
    CommitClaim,
    BeginAcknowledge,
    Acknowledge,
    CommitAcknowledge,
    BeginConflict,
    MarkConflict,
    CommitConflict,
    BeginRejection,
    MarkRejection,
    CommitRejection,
    BeginRetry,
    ScheduleRetry,
    CommitRetry,
    BeginRetryRecoveryRead,
    ReadRetryRecoveryEntries,
    CommitRetryRecoveryRead,
    BeginAcknowledgementRecoveryRead,
    ReadAcknowledgementRecoveryPhase,
    CommitAcknowledgementRecoveryRead,
}

/// Failure while reading and scheduling the next FIFO outbox operation.
#[derive(Debug, Eq, PartialEq)]
pub enum SyncRuntimeInspectionError<E> {
    Storage {
        stage: SyncRuntimeStorageStage,
        source: E,
    },
    Scheduling(SyncQueueEntryError),
}

/// Reads a scope-isolated FIFO snapshot, commits its read transaction, then
/// computes the next scheduling decision.
///
/// The returned Dispatch is only permission for the caller to proceed to the
/// separate claim transaction. It is not permission to send a network request:
/// the caller must still durably claim the exact operation and commit that
/// claim before invoking a transport.
pub fn inspect_next_delivery<U, Q, Payload>(
    unit_of_work: &U,
    queue: &Q,
    scope: &LocalStorageScope,
    read_limit: usize,
    now: i64,
    retry_policy: &SyncRetryPolicy,
    server_minimum_delay_seconds: Option<u64>,
) -> Result<SyncDeliveryDecision, SyncRuntimeInspectionError<U::Error>>
where
    U: LocalStorageUnitOfWork,
    Q: OfflineSyncQueuePort<U::Transaction, Payload, Error = U::Error>,
{
    let mut transaction =
        unit_of_work
            .begin_local(scope)
            .map_err(|source| SyncRuntimeInspectionError::Storage {
                stage: SyncRuntimeStorageStage::BeginRead,
                source,
            })?;

    let pending_entries = queue
        .pending_entries(&mut transaction, scope, read_limit)
        .map_err(|source| SyncRuntimeInspectionError::Storage {
            stage: SyncRuntimeStorageStage::ReadPendingEntries,
            source,
        })?;

    transaction
        .commit()
        .map_err(|source| SyncRuntimeInspectionError::Storage {
            stage: SyncRuntimeStorageStage::CommitRead,
            source,
        })?;

    decide_next_sync_delivery(
        scope,
        &pending_entries,
        now,
        retry_policy,
        server_minimum_delay_seconds,
    )
    .map_err(SyncRuntimeInspectionError::Scheduling)
}

/// Failure while reloading durable queue state after an ambiguous claim commit.
#[derive(Debug, Eq, PartialEq)]
pub enum SyncRuntimeClaimRecoveryError<E> {
    Storage {
        stage: SyncRuntimeStorageStage,
        source: E,
    },
    Scheduling(SyncQueueEntryError),
}

/// Inputs for conservative recovery after a claim transaction has an ambiguous commit result.
pub struct SyncRuntimeClaimRecoveryRequest<'a> {
    pub scope: &'a LocalStorageScope,
    pub operation_id: &'a SyncOperationId,
    pub previous_attempt_count: u32,
    pub read_limit: usize,
    pub now: i64,
}

/// Reloads the exact scope in a fresh transaction before interpreting an ambiguous claim.
///
/// This function never authorizes transport. ReevaluateQueue means the caller
/// must run the normal FIFO scheduler and claim path again; WaitUntil and
/// Pause must not dispatch the operation.
pub fn recover_ambiguous_claim<U, Q, Payload>(
    unit_of_work: &U,
    queue: &Q,
    request: SyncRuntimeClaimRecoveryRequest<'_>,
) -> Result<SyncClaimRecoveryDecision, SyncRuntimeClaimRecoveryError<U::Error>>
where
    U: LocalStorageUnitOfWork,
    Q: OfflineSyncQueuePort<U::Transaction, Payload, Error = U::Error>,
{
    let SyncRuntimeClaimRecoveryRequest {
        scope,
        operation_id,
        previous_attempt_count,
        read_limit,
        now,
    } = request;

    let mut transaction = unit_of_work.begin_local(scope).map_err(|source| {
        SyncRuntimeClaimRecoveryError::Storage {
            stage: SyncRuntimeStorageStage::BeginRecoveryRead,
            source,
        }
    })?;
    let entries = queue
        .pending_entries(&mut transaction, scope, read_limit)
        .map_err(|source| SyncRuntimeClaimRecoveryError::Storage {
            stage: SyncRuntimeStorageStage::ReadRecoveryEntries,
            source,
        })?;
    transaction
        .commit()
        .map_err(|source| SyncRuntimeClaimRecoveryError::Storage {
            stage: SyncRuntimeStorageStage::CommitRecoveryRead,
            source,
        })?;

    let refreshed_entry = entries
        .iter()
        .find(|entry| entry.operation().id() == operation_id);
    decide_ambiguous_sync_claim_recovery(
        scope,
        operation_id,
        previous_attempt_count,
        refreshed_entry,
        now,
    )
    .map_err(SyncRuntimeClaimRecoveryError::Scheduling)
}

/// Failure while inspecting durable state after an ambiguous acknowledgement commit.
#[derive(Debug, Eq, PartialEq)]
pub enum SyncRuntimeAcknowledgementRecoveryError<E> {
    Storage {
        stage: SyncRuntimeStorageStage,
        source: E,
    },
}

/// Inputs for recovering a local acknowledgement whose commit result was ambiguous.
pub struct SyncRuntimeAcknowledgementRecoveryRequest<'a> {
    pub scope: &'a LocalStorageScope,
    pub operation_id: &'a SyncOperationId,
}

/// Reloads the durable lifecycle phase in a fresh transaction after an
/// acknowledgement commit returned an ambiguous result. Acknowledged rows are
/// complete locally; pending rows may re-enter normal FIFO scheduling; missing
/// or conflicted rows pause for reconciliation. No network request is made here.
pub fn recover_ambiguous_acknowledgement<U, Q, Payload>(
    unit_of_work: &U,
    queue: &Q,
    request: SyncRuntimeAcknowledgementRecoveryRequest<'_>,
) -> Result<SyncAcknowledgementRecoveryDecision, SyncRuntimeAcknowledgementRecoveryError<U::Error>>
where
    U: LocalStorageUnitOfWork,
    Q: OfflineSyncQueuePort<U::Transaction, Payload, Error = U::Error>,
{
    let SyncRuntimeAcknowledgementRecoveryRequest {
        scope,
        operation_id,
    } = request;
    let mut transaction = unit_of_work.begin_local(scope).map_err(|source| {
        SyncRuntimeAcknowledgementRecoveryError::Storage {
            stage: SyncRuntimeStorageStage::BeginAcknowledgementRecoveryRead,
            source,
        }
    })?;
    let phase = queue
        .operation_phase(&mut transaction, scope, operation_id)
        .map_err(|source| SyncRuntimeAcknowledgementRecoveryError::Storage {
            stage: SyncRuntimeStorageStage::ReadAcknowledgementRecoveryPhase,
            source,
        })?;
    transaction
        .commit()
        .map_err(|source| SyncRuntimeAcknowledgementRecoveryError::Storage {
            stage: SyncRuntimeStorageStage::CommitAcknowledgementRecoveryRead,
            source,
        })?;

    Ok(decide_ambiguous_sync_acknowledgement_recovery(phase))
}

/// Result of evaluating and, when eligible, durably claiming the FIFO head.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum SyncRuntimeClaimOutcome<Payload> {
    Idle,
    WaitUntil(i64),
    ClaimUnavailable,
    Claimed {
        operation: Box<SyncOperation<Payload>>,
        lease: SyncDeliveryLease,
    },
}

/// Inputs required to inspect and durably claim the next FIFO operation.
pub struct SyncRuntimeClaimRequest<'a> {
    pub scope: &'a LocalStorageScope,
    pub read_limit: usize,
    pub now: i64,
    pub retry_policy: &'a SyncRetryPolicy,
    pub server_minimum_delay_seconds: Option<u64>,
    pub policy: &'a SyncRuntimePolicy,
    pub owner_token: SyncDeliveryOwnerToken,
    pub lease_duration_seconds: i64,
}

/// Transaction or scheduling failure while attempting a durable delivery claim.
#[derive(Debug, Eq, PartialEq)]
pub enum SyncRuntimeClaimError<E> {
    Storage {
        stage: SyncRuntimeStorageStage,
        source: E,
    },
    Scheduling(SyncQueueEntryError),
    Lease(SyncRuntimeLeaseError),
    DispatchEntryMissing,
}

/// Inputs for lazy secure-token acquisition. The provider is called only when
/// the FIFO scheduler has selected an operation for delivery.
pub struct SyncRuntimeTokenClaimRequest<'a> {
    pub scope: &'a LocalStorageScope,
    pub read_limit: usize,
    pub now: i64,
    pub retry_policy: &'a SyncRetryPolicy,
    pub server_minimum_delay_seconds: Option<u64>,
    pub policy: &'a SyncRuntimePolicy,
    pub lease_duration_seconds: i64,
}

/// Failure while claiming when secure owner-token acquisition is fallible.
#[derive(Debug, Eq, PartialEq)]
pub enum SyncRuntimeTokenClaimError<StorageError, TokenError> {
    Storage(SyncRuntimeClaimError<StorageError>),
    Token(TokenError),
}

struct SyncRuntimeSelectedClaim<'a, Payload> {
    scope: &'a LocalStorageScope,
    entries: &'a [cultureops_core::SyncQueueEntry<Payload>],
    operation_id: SyncOperationId,
    owner_token: SyncDeliveryOwnerToken,
    now: i64,
    policy: &'a SyncRuntimePolicy,
    lease_duration_seconds: i64,
}

fn claim_selected_delivery<U, Q, Payload>(
    unit_of_work: &U,
    queue: &Q,
    request: SyncRuntimeSelectedClaim<'_, Payload>,
) -> Result<SyncRuntimeClaimOutcome<Payload>, SyncRuntimeClaimError<U::Error>>
where
    U: LocalStorageUnitOfWork,
    Q: OfflineSyncQueuePort<U::Transaction, Payload, Error = U::Error>,
    Payload: Clone,
{
    let SyncRuntimeSelectedClaim {
        scope,
        entries,
        operation_id,
        owner_token,
        now,
        policy,
        lease_duration_seconds,
    } = request;
    let operation = entries
        .iter()
        .find(|entry| entry.operation().id() == &operation_id)
        .map(|entry| entry.operation().clone())
        .ok_or(SyncRuntimeClaimError::DispatchEntryMissing)?;

    let lease = policy
        .create_delivery_lease(operation_id, owner_token, now, lease_duration_seconds)
        .map_err(SyncRuntimeClaimError::Lease)?;

    let mut claim_transaction =
        unit_of_work
            .begin_local(scope)
            .map_err(|source| SyncRuntimeClaimError::Storage {
                stage: SyncRuntimeStorageStage::BeginClaim,
                source,
            })?;
    let claimed = queue
        .claim_delivery(&mut claim_transaction, scope, &lease, now)
        .map_err(|source| SyncRuntimeClaimError::Storage {
            stage: SyncRuntimeStorageStage::ClaimDelivery,
            source,
        })?;
    claim_transaction
        .commit()
        .map_err(|source| SyncRuntimeClaimError::Storage {
            stage: SyncRuntimeStorageStage::CommitClaim,
            source,
        })?;

    if !claimed {
        return Ok(SyncRuntimeClaimOutcome::ClaimUnavailable);
    }

    Ok(SyncRuntimeClaimOutcome::Claimed {
        operation: Box::new(operation),
        lease,
    })
}

/// Reads the FIFO snapshot, commits it, then claims the selected head in a
/// separate transaction. A Claimed result is returned only after claim commit.
pub fn claim_next_delivery<U, Q, Payload>(
    unit_of_work: &U,
    queue: &Q,
    request: SyncRuntimeClaimRequest<'_>,
) -> Result<SyncRuntimeClaimOutcome<Payload>, SyncRuntimeClaimError<U::Error>>
where
    U: LocalStorageUnitOfWork,
    Q: OfflineSyncQueuePort<U::Transaction, Payload, Error = U::Error>,
    Payload: Clone,
{
    let SyncRuntimeClaimRequest {
        scope,
        read_limit,
        now,
        retry_policy,
        server_minimum_delay_seconds,
        policy,
        owner_token,
        lease_duration_seconds,
    } = request;

    let mut read_transaction =
        unit_of_work
            .begin_local(scope)
            .map_err(|source| SyncRuntimeClaimError::Storage {
                stage: SyncRuntimeStorageStage::BeginRead,
                source,
            })?;
    let entries = queue
        .pending_entries(&mut read_transaction, scope, read_limit)
        .map_err(|source| SyncRuntimeClaimError::Storage {
            stage: SyncRuntimeStorageStage::ReadPendingEntries,
            source,
        })?;
    read_transaction
        .commit()
        .map_err(|source| SyncRuntimeClaimError::Storage {
            stage: SyncRuntimeStorageStage::CommitRead,
            source,
        })?;

    let decision = decide_next_sync_delivery(
        scope,
        &entries,
        now,
        retry_policy,
        server_minimum_delay_seconds,
    )
    .map_err(SyncRuntimeClaimError::Scheduling)?;

    let operation_id = match decision {
        SyncDeliveryDecision::Idle => return Ok(SyncRuntimeClaimOutcome::Idle),
        SyncDeliveryDecision::WaitUntil(deadline) => {
            return Ok(SyncRuntimeClaimOutcome::WaitUntil(deadline));
        }
        SyncDeliveryDecision::Dispatch(operation_id) => operation_id,
    };

    claim_selected_delivery(
        unit_of_work,
        queue,
        SyncRuntimeSelectedClaim {
            scope,
            entries: &entries,
            operation_id,
            owner_token,
            now,
            policy,
            lease_duration_seconds,
        },
    )
}

/// Acquires a secure owner token lazily, only after a committed FIFO snapshot
/// selects an operation. No token is generated for idle or deferred queues.
pub fn claim_next_delivery_with_provider<U, Q, Payload, F, TokenError>(
    unit_of_work: &U,
    queue: &Q,
    request: SyncRuntimeTokenClaimRequest<'_>,
    token_provider: F,
) -> Result<SyncRuntimeClaimOutcome<Payload>, SyncRuntimeTokenClaimError<U::Error, TokenError>>
where
    U: LocalStorageUnitOfWork,
    Q: OfflineSyncQueuePort<U::Transaction, Payload, Error = U::Error>,
    Payload: Clone,
    F: FnOnce() -> Result<SyncDeliveryOwnerToken, TokenError>,
{
    let SyncRuntimeTokenClaimRequest {
        scope,
        read_limit,
        now,
        retry_policy,
        server_minimum_delay_seconds,
        policy,
        lease_duration_seconds,
    } = request;

    let mut read_transaction = unit_of_work.begin_local(scope).map_err(|source| {
        SyncRuntimeTokenClaimError::Storage(SyncRuntimeClaimError::Storage {
            stage: SyncRuntimeStorageStage::BeginRead,
            source,
        })
    })?;
    let entries = queue
        .pending_entries(&mut read_transaction, scope, read_limit)
        .map_err(|source| {
            SyncRuntimeTokenClaimError::Storage(SyncRuntimeClaimError::Storage {
                stage: SyncRuntimeStorageStage::ReadPendingEntries,
                source,
            })
        })?;
    read_transaction.commit().map_err(|source| {
        SyncRuntimeTokenClaimError::Storage(SyncRuntimeClaimError::Storage {
            stage: SyncRuntimeStorageStage::CommitRead,
            source,
        })
    })?;

    let decision = decide_next_sync_delivery(
        scope,
        &entries,
        now,
        retry_policy,
        server_minimum_delay_seconds,
    )
    .map_err(|error| {
        SyncRuntimeTokenClaimError::Storage(SyncRuntimeClaimError::Scheduling(error))
    })?;

    let operation_id = match decision {
        SyncDeliveryDecision::Idle => return Ok(SyncRuntimeClaimOutcome::Idle),
        SyncDeliveryDecision::WaitUntil(deadline) => {
            return Ok(SyncRuntimeClaimOutcome::WaitUntil(deadline));
        }
        SyncDeliveryDecision::Dispatch(operation_id) => operation_id,
    };

    let owner_token = token_provider().map_err(SyncRuntimeTokenClaimError::Token)?;
    claim_selected_delivery(
        unit_of_work,
        queue,
        SyncRuntimeSelectedClaim {
            scope,
            entries: &entries,
            operation_id,
            owner_token,
            now,
            policy,
            lease_duration_seconds,
        },
    )
    .map_err(SyncRuntimeTokenClaimError::Storage)
}

/// Claim failure that preserves the pre-claim FIFO metadata only when the
/// claim transaction's commit result is ambiguous.
enum SyncRuntimeTrackedClaimError<StorageError, TokenError> {
    Claim(SyncRuntimeTokenClaimError<StorageError, TokenError>),
    AmbiguousCommit {
        operation_id: SyncOperationId,
        previous_attempt_count: u32,
    },
}

fn claim_next_delivery_with_provider_tracked<U, Q, Payload, F, TokenError>(
    unit_of_work: &U,
    queue: &Q,
    request: SyncRuntimeTokenClaimRequest<'_>,
    token_provider: F,
) -> Result<SyncRuntimeClaimOutcome<Payload>, SyncRuntimeTrackedClaimError<U::Error, TokenError>>
where
    U: LocalStorageUnitOfWork,
    Q: OfflineSyncQueuePort<U::Transaction, Payload, Error = U::Error>,
    Payload: Clone,
    F: FnOnce() -> Result<SyncDeliveryOwnerToken, TokenError>,
{
    let SyncRuntimeTokenClaimRequest {
        scope,
        read_limit,
        now,
        retry_policy,
        server_minimum_delay_seconds,
        policy,
        lease_duration_seconds,
    } = request;

    let mut read_transaction = unit_of_work.begin_local(scope).map_err(|source| {
        SyncRuntimeTrackedClaimError::Claim(SyncRuntimeTokenClaimError::Storage(
            SyncRuntimeClaimError::Storage {
                stage: SyncRuntimeStorageStage::BeginRead,
                source,
            },
        ))
    })?;
    let entries = queue
        .pending_entries(&mut read_transaction, scope, read_limit)
        .map_err(|source| {
            SyncRuntimeTrackedClaimError::Claim(SyncRuntimeTokenClaimError::Storage(
                SyncRuntimeClaimError::Storage {
                    stage: SyncRuntimeStorageStage::ReadPendingEntries,
                    source,
                },
            ))
        })?;
    read_transaction.commit().map_err(|source| {
        SyncRuntimeTrackedClaimError::Claim(SyncRuntimeTokenClaimError::Storage(
            SyncRuntimeClaimError::Storage {
                stage: SyncRuntimeStorageStage::CommitRead,
                source,
            },
        ))
    })?;

    let decision = decide_next_sync_delivery(
        scope,
        &entries,
        now,
        retry_policy,
        server_minimum_delay_seconds,
    )
    .map_err(|error| {
        SyncRuntimeTrackedClaimError::Claim(SyncRuntimeTokenClaimError::Storage(
            SyncRuntimeClaimError::Scheduling(error),
        ))
    })?;

    let operation_id = match decision {
        SyncDeliveryDecision::Idle => return Ok(SyncRuntimeClaimOutcome::Idle),
        SyncDeliveryDecision::WaitUntil(deadline) => {
            return Ok(SyncRuntimeClaimOutcome::WaitUntil(deadline));
        }
        SyncDeliveryDecision::Dispatch(operation_id) => operation_id,
    };
    let previous_attempt_count = entries
        .iter()
        .find(|entry| entry.operation().id() == &operation_id)
        .map(|entry| entry.attempt_count())
        .ok_or_else(|| {
            SyncRuntimeTrackedClaimError::Claim(SyncRuntimeTokenClaimError::Storage(
                SyncRuntimeClaimError::DispatchEntryMissing,
            ))
        })?;

    let owner_token = token_provider().map_err(|error| {
        SyncRuntimeTrackedClaimError::Claim(SyncRuntimeTokenClaimError::Token(error))
    })?;

    match claim_selected_delivery(
        unit_of_work,
        queue,
        SyncRuntimeSelectedClaim {
            scope,
            entries: &entries,
            operation_id: operation_id.clone(),
            owner_token,
            now,
            policy,
            lease_duration_seconds,
        },
    ) {
        Ok(outcome) => Ok(outcome),
        Err(SyncRuntimeClaimError::Storage {
            stage: SyncRuntimeStorageStage::CommitClaim,
            source: _,
        }) => Err(SyncRuntimeTrackedClaimError::AmbiguousCommit {
            operation_id,
            previous_attempt_count,
        }),
        Err(error) => Err(SyncRuntimeTrackedClaimError::Claim(
            SyncRuntimeTokenClaimError::Storage(error),
        )),
    }
}

/// Bounds a delivery lease against its request deadline and safety margin.
///
/// A lease must outlive the request timeout plus the configured margin. The
/// maximum prevents a runtime configuration from accidentally reserving an
/// outbox row for an unbounded period.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct SyncRuntimePolicy {
    maximum_lease_seconds: i64,
    request_timeout_seconds: i64,
    safety_margin_seconds: i64,
}

impl SyncRuntimePolicy {
    /// Creates a policy with a positive maximum lease and request timeout.
    ///
    /// The safety margin may be zero, but cannot be negative. The sum of the
    /// request timeout and safety margin must fit strictly inside the maximum
    /// lease window.
    pub fn new(
        maximum_lease_seconds: i64,
        request_timeout_seconds: i64,
        safety_margin_seconds: i64,
    ) -> Result<Self, SyncRuntimePolicyError> {
        if maximum_lease_seconds <= 0 {
            return Err(SyncRuntimePolicyError::InvalidMaximumLease);
        }
        if request_timeout_seconds <= 0 {
            return Err(SyncRuntimePolicyError::InvalidRequestTimeout);
        }
        if safety_margin_seconds < 0 {
            return Err(SyncRuntimePolicyError::InvalidSafetyMargin);
        }

        let required_window = request_timeout_seconds
            .checked_add(safety_margin_seconds)
            .ok_or(SyncRuntimePolicyError::PolicyWindowOverflow)?;
        if required_window >= maximum_lease_seconds {
            return Err(SyncRuntimePolicyError::InvalidPolicyWindow);
        }

        Ok(Self {
            maximum_lease_seconds,
            request_timeout_seconds,
            safety_margin_seconds,
        })
    }

    /// Checks whether one selected lease duration can safely contain a request.
    pub fn validate_lease_duration(
        &self,
        lease_duration_seconds: i64,
    ) -> Result<(), SyncRuntimePolicyError> {
        if lease_duration_seconds <= 0 {
            return Err(SyncRuntimePolicyError::InvalidLeaseDuration);
        }
        if lease_duration_seconds > self.maximum_lease_seconds {
            return Err(SyncRuntimePolicyError::LeaseExceedsMaximum);
        }

        let required_window = self
            .request_timeout_seconds
            .checked_add(self.safety_margin_seconds)
            .ok_or(SyncRuntimePolicyError::PolicyWindowOverflow)?;
        if required_window >= lease_duration_seconds {
            return Err(SyncRuntimePolicyError::InsufficientLeaseWindow);
        }

        Ok(())
    }

    /// Creates the core lease after enforcing this runtime's duration policy.
    ///
    /// The owner token must already have been generated by a cryptographically
    /// secure platform provider. This method validates but never creates tokens.
    pub fn create_delivery_lease(
        &self,
        operation_id: SyncOperationId,
        owner_token: SyncDeliveryOwnerToken,
        now: i64,
        lease_duration_seconds: i64,
    ) -> Result<SyncDeliveryLease, SyncRuntimeLeaseError> {
        self.validate_lease_duration(lease_duration_seconds)
            .map_err(SyncRuntimeLeaseError::Policy)?;

        SyncDeliveryLease::from_duration(operation_id, owner_token, now, lease_duration_seconds)
            .map_err(SyncRuntimeLeaseError::Lease)
    }

    pub fn maximum_lease_seconds(&self) -> i64 {
        self.maximum_lease_seconds
    }

    pub fn request_timeout_seconds(&self) -> i64 {
        self.request_timeout_seconds
    }

    pub fn safety_margin_seconds(&self) -> i64 {
        self.safety_margin_seconds
    }
}

/// Failure while constructing a core delivery lease.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum SyncRuntimeLeaseError {
    Policy(SyncRuntimePolicyError),
    Lease(SyncDeliveryLeaseError),
}

/// Configuration or validation error for a synchronization lease policy.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum SyncRuntimePolicyError {
    InvalidMaximumLease,
    InvalidRequestTimeout,
    InvalidSafetyMargin,
    InvalidPolicyWindow,
    PolicyWindowOverflow,
    InvalidLeaseDuration,
    LeaseExceedsMaximum,
    InsufficientLeaseWindow,
}

/// Platform-provided transport boundary for one already-validated sync envelope.
///
/// Implementations perform the actual authenticated network exchange and must
/// decode the response strictly into the domain outcome. They must not mutate
/// local outbox state; persistence remains a separate runtime transaction.
#[allow(async_fn_in_trait)]
pub trait SyncTransportPort {
    type Error;

    async fn send(
        &self,
        envelope: &SyncTransportEnvelope,
    ) -> Result<SyncServerResponse, Self::Error>;
}

/// Errors that prevent a claimed operation from reaching the transport.
#[derive(Debug, Eq, PartialEq)]
pub enum SyncRuntimeTransportError<E> {
    ScopeMismatch,
    LeaseOperationMismatch,
    LeaseExpired,
    EnvelopeOperationMismatch,
    EnvelopeDigestMismatch,
    EnvelopeValidation(SyncTransportEnvelopeValidationError),
    Transport(E),
}

/// Sends one envelope only after checking its exact operation, digest, scope,
/// live lease, advertised capabilities and canonical-byte integrity.
///
/// The returned outcome is still untrusted. The caller must pass it through
/// `persist_sync_apply_outcome` before treating the operation as complete.
#[allow(clippy::too_many_arguments)]
pub async fn send_validated_envelope<T: SyncTransportPort, Payload>(
    transport: &T,
    scope: &LocalStorageScope,
    operation: &SyncOperation<Payload>,
    expected_digest: &SyncPayloadDigest,
    envelope: &SyncTransportEnvelope,
    lease: &SyncDeliveryLease,
    now: i64,
    capabilities: &SyncCapabilityDocument,
) -> Result<SyncServerResponse, SyncRuntimeTransportError<T::Error>> {
    send_validated_envelope_with_clock(
        transport,
        SyncRuntimeClockDispatchRequest {
            scope,
            operation,
            expected_digest,
            envelope,
            lease,
            capabilities,
        },
        || now,
    )
    .await
}

/// Data required to dispatch one claimed operation with a live platform clock.
pub struct SyncRuntimeClockDispatchRequest<'a, Payload = String> {
    pub scope: &'a LocalStorageScope,
    pub operation: &'a SyncOperation<Payload>,
    pub expected_digest: &'a SyncPayloadDigest,
    pub envelope: &'a SyncTransportEnvelope,
    pub lease: &'a SyncDeliveryLease,
    pub capabilities: &'a SyncCapabilityDocument,
}

/// Validates the immutable envelope before sampling the dispatch clock and
/// invoking the transport. The clock is sampled at the transport boundary.
async fn send_validated_envelope_with_clock<T, Clock, Payload>(
    transport: &T,
    request: SyncRuntimeClockDispatchRequest<'_, Payload>,
    mut clock: Clock,
) -> Result<SyncServerResponse, SyncRuntimeTransportError<T::Error>>
where
    T: SyncTransportPort,
    Clock: FnMut() -> i64,
{
    let SyncRuntimeClockDispatchRequest {
        scope,
        operation,
        expected_digest,
        envelope,
        lease,
        capabilities,
    } = request;

    if operation.scope() != scope || envelope.organization_id() != scope.organization_id() {
        return Err(SyncRuntimeTransportError::ScopeMismatch);
    }
    if lease.operation_id() != operation.id() {
        return Err(SyncRuntimeTransportError::LeaseOperationMismatch);
    }
    if envelope.operation_id() != operation.id() {
        return Err(SyncRuntimeTransportError::EnvelopeOperationMismatch);
    }
    if envelope.payload_digest() != expected_digest {
        return Err(SyncRuntimeTransportError::EnvelopeDigestMismatch);
    }
    envelope
        .validate_for_dispatch(capabilities)
        .map_err(SyncRuntimeTransportError::EnvelopeValidation)?;

    let dispatch_now = clock();
    if !lease.is_live_at(dispatch_now) {
        return Err(SyncRuntimeTransportError::LeaseExpired);
    }

    transport
        .send(envelope)
        .await
        .map_err(SyncRuntimeTransportError::Transport)
}

/// Inputs for one end-to-end claimed delivery attempt.
pub struct SyncRuntimeDispatchRequest<'a, Payload = String> {
    pub scope: &'a LocalStorageScope,
    pub operation: &'a SyncOperation<Payload>,
    pub expected_digest: &'a SyncPayloadDigest,
    pub envelope: &'a SyncTransportEnvelope,
    pub lease: &'a SyncDeliveryLease,
    /// Timestamp immediately before invoking the platform transport.
    pub dispatch_now: i64,
    /// Fresh timestamp taken after the transport returns and before local persistence.
    pub persistence_now: i64,
    pub capabilities: &'a SyncCapabilityDocument,
}

/// Failure while sending a claimed operation and persisting its server result.
#[derive(Debug, Eq, PartialEq)]
pub enum SyncRuntimeDispatchError<TransportError, StorageError> {
    Transport(SyncRuntimeTransportError<TransportError>),
    ResponseIntegrity(SyncServerResponseIntegrityError),
    Persistence(SyncRuntimeApplyError<StorageError>),
    ConflictPersistence(SyncRuntimeConflictError<StorageError>),
    RejectionPersistence(SyncRuntimeRejectionError<StorageError>),
    RetryPersistence {
        error: SyncRuntimeRetryError<StorageError>,
        response_received_at: i64,
        retry_after_seconds: Option<u64>,
    },
}

/// Executes one claimed delivery end to end.
///
/// The caller must pass the operation and lease returned by
/// `claim_next_delivery`. The transport is invoked only after all envelope
/// checks pass. A successful response is persisted in a fresh local
/// transaction, with the lease checked again using `persistence_now` so a
/// response arriving after lease expiry cannot acknowledge the queue item.
pub async fn dispatch_claimed_delivery<U, Q, T, Payload>(
    unit_of_work: &U,
    queue: &Q,
    transport: &T,
    request: SyncRuntimeDispatchRequest<'_, Payload>,
) -> Result<SyncRuntimeApplyResult, SyncRuntimeDispatchError<T::Error, U::Error>>
where
    U: LocalStorageUnitOfWork,
    Q: OfflineSyncQueuePort<U::Transaction, Payload, Error = U::Error>,
    T: SyncTransportPort,
{
    let dispatch_now = request.dispatch_now;
    let persistence_now = request.persistence_now;
    let mut timestamps = [dispatch_now, persistence_now].into_iter();
    let clock_request = SyncRuntimeClockDispatchRequest {
        scope: request.scope,
        operation: request.operation,
        expected_digest: request.expected_digest,
        envelope: request.envelope,
        lease: request.lease,
        capabilities: request.capabilities,
    };
    dispatch_claimed_delivery_with_clock(unit_of_work, queue, transport, clock_request, || {
        timestamps.next().unwrap_or(persistence_now)
    })
    .await
}

/// Dispatches one claimed operation using a platform clock sampled immediately
/// before transport and immediately after the transport returns.
pub async fn dispatch_claimed_delivery_with_clock<U, Q, T, Clock, Payload>(
    unit_of_work: &U,
    queue: &Q,
    transport: &T,
    request: SyncRuntimeClockDispatchRequest<'_, Payload>,
    mut clock: Clock,
) -> Result<SyncRuntimeApplyResult, SyncRuntimeDispatchError<T::Error, U::Error>>
where
    U: LocalStorageUnitOfWork,
    Q: OfflineSyncQueuePort<U::Transaction, Payload, Error = U::Error>,
    T: SyncTransportPort,
    Clock: FnMut() -> i64,
{
    let SyncRuntimeClockDispatchRequest {
        scope,
        operation,
        expected_digest,
        envelope,
        lease,
        capabilities,
    } = request;

    let outcome = send_validated_envelope_with_clock(
        transport,
        SyncRuntimeClockDispatchRequest {
            scope,
            operation,
            expected_digest,
            envelope,
            lease,
            capabilities,
        },
        &mut clock,
    )
    .await
    .map_err(SyncRuntimeDispatchError::Transport)?;

    let persistence_now = clock();

    let persist_success = |apply_outcome: SyncApplyOutcome| {
        persist_sync_apply_outcome(
            unit_of_work,
            queue,
            SyncRuntimeApplyRequest {
                scope,
                operation,
                expected_digest,
                outcome: &apply_outcome,
                lease,
                now: persistence_now,
            },
        )
        .map_err(SyncRuntimeDispatchError::Persistence)
    };

    match outcome {
        SyncServerResponse::Applied(receipt) => persist_success(SyncApplyOutcome::Applied(receipt)),
        SyncServerResponse::AlreadyApplied(receipt) => {
            persist_success(SyncApplyOutcome::AlreadyApplied(receipt))
        }
        SyncServerResponse::Conflict(conflict) => {
            let response = SyncServerResponse::Conflict(conflict);
            let validated = response
                .validate_conflict_for(operation.id())
                .map_err(SyncRuntimeDispatchError::ResponseIntegrity)?;
            let kind = match validated.code() {
                SyncServerConflictCode::ConcurrentModification => {
                    SyncConflictKind::ConcurrentModification
                }
                SyncServerConflictCode::DeletedRemotely => SyncConflictKind::DeletedRemotely,
                SyncServerConflictCode::PermissionRevoked => SyncConflictKind::PermissionRevoked,
            };
            let local_conflict = SyncConflict::new(operation.id().clone(), kind);
            persist_sync_conflict(
                unit_of_work,
                queue,
                SyncRuntimeConflictRequest {
                    scope,
                    operation,
                    conflict: &local_conflict,
                    lease,
                    now: persistence_now,
                    conflicted_at: persistence_now,
                },
            )
            .map_err(SyncRuntimeDispatchError::ConflictPersistence)?;
            Ok(SyncRuntimeApplyResult::ConflictRecorded {
                kind,
                conflicted_at: persistence_now,
            })
        }
        SyncServerResponse::Unauthorized(response) => Ok(SyncRuntimeApplyResult::Unauthorized {
            code: response.code(),
            reauthentication_required: response.reauthentication_required(),
        }),
        SyncServerResponse::RetryableFailure(response) => {
            persist_sync_retry(
                unit_of_work,
                queue,
                scope,
                operation,
                lease,
                persistence_now,
                response.retry_after_seconds(),
            )
            .map_err(|error| SyncRuntimeDispatchError::RetryPersistence {
                error,
                response_received_at: persistence_now,
                retry_after_seconds: response.retry_after_seconds(),
            })?;
            Ok(SyncRuntimeApplyResult::RetryableFailure {
                code: response.code(),
                retry_after_seconds: response.retry_after_seconds(),
            })
        }
        SyncServerResponse::Rejected(response) => {
            let code = response.code();
            persist_sync_rejection(
                unit_of_work,
                queue,
                SyncRuntimeRejectionRequest {
                    scope,
                    operation,
                    code,
                    lease,
                    now: persistence_now,
                    rejected_at: persistence_now,
                },
            )
            .map_err(SyncRuntimeDispatchError::RejectionPersistence)?;
            Ok(SyncRuntimeApplyResult::Rejected { code })
        }
    }
}

/// A validated server outcome. Payload mismatch is a rejection, never an acknowledgement.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum SyncRuntimeApplyResult {
    Accepted {
        acknowledged_at: i64,
        server_revision: u64,
    },
    ConflictRecorded {
        kind: SyncConflictKind,
        conflicted_at: i64,
    },
    Unauthorized {
        code: SyncServerAuthorizationCode,
        reauthentication_required: bool,
    },
    RetryableFailure {
        code: SyncServerTransientCode,
        retry_after_seconds: Option<u64>,
    },
    Rejected {
        code: SyncServerRejectionCode,
    },
    PayloadMismatch,
}

/// A prepared, immutable envelope for the exact operation selected by the worker.
pub struct SyncRuntimePreparedEnvelope {
    pub expected_digest: SyncPayloadDigest,
    pub envelope: SyncTransportEnvelope,
}

/// Inputs for one platform-independent worker invocation.
pub struct SyncRuntimeWorkerRequest<'a> {
    pub claim: SyncRuntimeTokenClaimRequest<'a>,
    pub capabilities: &'a SyncCapabilityDocument,
}

/// Result of one invocation. At most one operation can be dispatched.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum SyncRuntimeWorkerOutcome {
    Idle,
    WaitUntil(i64),
    ClaimUnavailable,
    Delivered(SyncRuntimeApplyResult),
    /// The server accepted the operation and SQLite confirms it is already acknowledged.
    RecoveredAcknowledgement,
    /// SQLite confirms that a retry deadline was committed despite an ambiguous result.
    RecoveredRetrySchedule,
    /// A fresh FIFO evaluation is required before another claim can be attempted.
    ReevaluateQueue,
    /// Durable state was inconsistent after an ambiguous claim commit.
    Paused,
}

/// Failure while selecting, preparing, dispatching or persisting one delivery.
#[derive(Debug, Eq, PartialEq)]
pub enum SyncRuntimeWorkerError<StorageError, TokenError, EnvelopeError, TransportError> {
    Claim(SyncRuntimeTokenClaimError<StorageError, TokenError>),
    Envelope(EnvelopeError),
    Dispatch(SyncRuntimeDispatchError<TransportError, StorageError>),
    AcknowledgementRecovery(SyncRuntimeAcknowledgementRecoveryError<StorageError>),
    RetryRecovery(SyncRuntimeRetryRecoveryError<StorageError>),
    ClaimRecovery(SyncRuntimeClaimRecoveryError<StorageError>),
}

/// Runs exactly one FIFO worker invocation: inspect, claim, prepare, send and
/// persist. The envelope factory receives only the operation returned by the
/// committed claim. No subsequent FIFO entry is processed in this invocation.
pub async fn run_one_sync_worker_invocation<
    U,
    Q,
    T,
    TokenProvider,
    EnvelopeFactory,
    TokenError,
    EnvelopeError,
    Clock,
    Payload,
>(
    unit_of_work: &U,
    queue: &Q,
    transport: &T,
    request: SyncRuntimeWorkerRequest<'_>,
    token_provider: TokenProvider,
    envelope_factory: EnvelopeFactory,
    mut clock: Clock,
) -> Result<
    SyncRuntimeWorkerOutcome,
    SyncRuntimeWorkerError<U::Error, TokenError, EnvelopeError, T::Error>,
>
where
    U: LocalStorageUnitOfWork,
    Q: OfflineSyncQueuePort<U::Transaction, Payload, Error = U::Error>,
    T: SyncTransportPort,
    TokenProvider: FnOnce() -> Result<SyncDeliveryOwnerToken, TokenError>,
    EnvelopeFactory:
        FnOnce(&SyncOperation<Payload>) -> Result<SyncRuntimePreparedEnvelope, EnvelopeError>,
    Clock: FnMut() -> i64,
    Payload: Clone,
{
    let SyncRuntimeWorkerRequest {
        claim,
        capabilities,
    } = request;

    let scope = claim.scope;
    let read_limit = claim.read_limit;
    let claimed =
        match claim_next_delivery_with_provider_tracked(unit_of_work, queue, claim, token_provider)
        {
            Ok(claimed) => claimed,
            Err(SyncRuntimeTrackedClaimError::Claim(error)) => {
                return Err(SyncRuntimeWorkerError::Claim(error));
            }
            Err(SyncRuntimeTrackedClaimError::AmbiguousCommit {
                operation_id,
                previous_attempt_count,
            }) => {
                let recovery = recover_ambiguous_claim(
                    unit_of_work,
                    queue,
                    SyncRuntimeClaimRecoveryRequest {
                        scope,
                        operation_id: &operation_id,
                        previous_attempt_count,
                        read_limit,
                        now: clock(),
                    },
                )
                .map_err(SyncRuntimeWorkerError::ClaimRecovery)?;

                return match recovery {
                    SyncClaimRecoveryDecision::WaitUntil(deadline) => {
                        Ok(SyncRuntimeWorkerOutcome::WaitUntil(deadline))
                    }
                    SyncClaimRecoveryDecision::ReevaluateQueue => {
                        Ok(SyncRuntimeWorkerOutcome::ReevaluateQueue)
                    }
                    SyncClaimRecoveryDecision::Pause => Ok(SyncRuntimeWorkerOutcome::Paused),
                };
            }
        };

    let (operation, lease) = match claimed {
        SyncRuntimeClaimOutcome::Idle => return Ok(SyncRuntimeWorkerOutcome::Idle),
        SyncRuntimeClaimOutcome::WaitUntil(deadline) => {
            return Ok(SyncRuntimeWorkerOutcome::WaitUntil(deadline));
        }
        SyncRuntimeClaimOutcome::ClaimUnavailable => {
            return Ok(SyncRuntimeWorkerOutcome::ClaimUnavailable);
        }
        SyncRuntimeClaimOutcome::Claimed { operation, lease } => (*operation, lease),
    };

    let prepared = envelope_factory(&operation).map_err(SyncRuntimeWorkerError::Envelope)?;
    let result = dispatch_claimed_delivery_with_clock(
        unit_of_work,
        queue,
        transport,
        SyncRuntimeClockDispatchRequest {
            scope,
            operation: &operation,
            expected_digest: &prepared.expected_digest,
            envelope: &prepared.envelope,
            lease: &lease,
            capabilities,
        },
        clock,
    )
    .await;

    let result = match result {
        Ok(result) => result,
        Err(SyncRuntimeDispatchError::RetryPersistence {
            error,
            response_received_at,
            retry_after_seconds,
        }) if matches!(
            &error,
            SyncRuntimeRetryError::Storage {
                stage: SyncRuntimeStorageStage::CommitRetry,
                ..
            }
        ) =>
        {
            let recovery = recover_ambiguous_retry(
                unit_of_work,
                queue,
                SyncRuntimeRetryRecoveryRequest {
                    scope,
                    operation_id: operation.id(),
                    response_received_at,
                    retry_after_seconds,
                },
            )
            .map_err(SyncRuntimeWorkerError::RetryRecovery)?;
            match recovery {
                SyncRetryRecoveryDecision::RetryScheduled => {
                    return Ok(SyncRuntimeWorkerOutcome::RecoveredRetrySchedule);
                }
                SyncRetryRecoveryDecision::ReevaluateQueue => {
                    return Ok(SyncRuntimeWorkerOutcome::ReevaluateQueue);
                }
                SyncRetryRecoveryDecision::Pause => {
                    return Ok(SyncRuntimeWorkerOutcome::Paused);
                }
            }
        }
        Err(error)
            if matches!(
                &error,
                SyncRuntimeDispatchError::Persistence(SyncRuntimeApplyError::Storage {
                    stage: SyncRuntimeStorageStage::CommitAcknowledge,
                    ..
                })
            ) =>
        {
            let recovery = recover_ambiguous_acknowledgement(
                unit_of_work,
                queue,
                SyncRuntimeAcknowledgementRecoveryRequest {
                    scope,
                    operation_id: operation.id(),
                },
            )
            .map_err(SyncRuntimeWorkerError::AcknowledgementRecovery)?;

            match recovery {
                SyncAcknowledgementRecoveryDecision::CompleteLocally => {
                    return Ok(SyncRuntimeWorkerOutcome::RecoveredAcknowledgement);
                }
                SyncAcknowledgementRecoveryDecision::ReevaluateQueue => {
                    return Ok(SyncRuntimeWorkerOutcome::ReevaluateQueue);
                }
                SyncAcknowledgementRecoveryDecision::Pause => {
                    return Ok(SyncRuntimeWorkerOutcome::Paused);
                }
            }
        }
        Err(error) => return Err(SyncRuntimeWorkerError::Dispatch(error)),
    };

    Ok(SyncRuntimeWorkerOutcome::Delivered(result))
}

/// Rejects any receipt that is not bound to the exact local operation and digest.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum SyncRuntimeReceiptValidationError {
    ScopeMismatch,
    OperationMismatch,
    PayloadDigestMismatch,
    InvalidAcknowledgementTimestamp,
    InvalidServerRevision,
}

/// Validates an untrusted server outcome before any local outbox mutation.
///
/// Both Applied and AlreadyApplied require the same strict receipt checks.
/// The caller must persist acknowledgement under the original live lease and
/// commit that transaction before reporting delivery completion.
pub fn validate_sync_apply_outcome<Payload>(
    operation: &SyncOperation<Payload>,
    expected_digest: &SyncPayloadDigest,
    outcome: &SyncApplyOutcome,
) -> Result<SyncRuntimeApplyResult, SyncRuntimeReceiptValidationError> {
    let receipt = match outcome {
        SyncApplyOutcome::Applied(receipt) | SyncApplyOutcome::AlreadyApplied(receipt) => receipt,
        SyncApplyOutcome::PayloadMismatch => return Ok(SyncRuntimeApplyResult::PayloadMismatch),
    };

    if receipt.scope() != operation.scope() {
        return Err(SyncRuntimeReceiptValidationError::ScopeMismatch);
    }
    if receipt.operation_id() != operation.id() {
        return Err(SyncRuntimeReceiptValidationError::OperationMismatch);
    }
    if receipt.payload_digest() != expected_digest {
        return Err(SyncRuntimeReceiptValidationError::PayloadDigestMismatch);
    }
    if receipt.acknowledged_at() < 0 {
        return Err(SyncRuntimeReceiptValidationError::InvalidAcknowledgementTimestamp);
    }
    if receipt.server_revision() == 0 {
        return Err(SyncRuntimeReceiptValidationError::InvalidServerRevision);
    }

    Ok(SyncRuntimeApplyResult::Accepted {
        acknowledged_at: receipt.acknowledged_at(),
        server_revision: receipt.server_revision(),
    })
}

/// Failure while persisting a validated server acknowledgement.
#[derive(Debug, Eq, PartialEq)]
pub enum SyncRuntimeApplyError<E> {
    ScopeMismatch,
    LeaseOperationMismatch,
    LeaseExpired,
    InvalidReceipt(SyncRuntimeReceiptValidationError),
    Storage {
        stage: SyncRuntimeStorageStage,
        source: E,
    },
}

/// Persists an accepted receipt under the exact live lease that authorized delivery.
///
/// A server rejection returns without opening a write transaction. An accepted
/// receipt is acknowledged only after the local transaction commits.
/// Failure while persisting a validated server conflict.
#[derive(Debug, Eq, PartialEq)]
pub enum SyncRuntimeConflictError<E> {
    ScopeMismatch,
    OperationMismatch,
    LeaseExpired,
    InvalidConflictTimestamp,
    Storage {
        stage: SyncRuntimeStorageStage,
        source: E,
    },
}

/// Inputs used to validate and persist one server conflict.
pub struct SyncRuntimeConflictRequest<'a, Payload = String> {
    pub scope: &'a LocalStorageScope,
    pub operation: &'a SyncOperation<Payload>,
    pub conflict: &'a SyncConflict,
    pub lease: &'a SyncDeliveryLease,
    pub now: i64,
    pub conflicted_at: i64,
}

/// Persists a conflict only for the exact claimed operation and live lease.
/// A successful result is returned only after the local transaction commits.
pub fn persist_sync_conflict<U, Q, Payload>(
    unit_of_work: &U,
    queue: &Q,
    request: SyncRuntimeConflictRequest<'_, Payload>,
) -> Result<(), SyncRuntimeConflictError<U::Error>>
where
    U: LocalStorageUnitOfWork,
    Q: OfflineSyncQueuePort<U::Transaction, Payload, Error = U::Error>,
{
    let SyncRuntimeConflictRequest {
        scope,
        operation,
        conflict,
        lease,
        now,
        conflicted_at,
    } = request;

    if operation.scope() != scope {
        return Err(SyncRuntimeConflictError::ScopeMismatch);
    }
    if conflict.operation_id() != operation.id() || lease.operation_id() != operation.id() {
        return Err(SyncRuntimeConflictError::OperationMismatch);
    }
    if !lease.is_live_at(now) {
        return Err(SyncRuntimeConflictError::LeaseExpired);
    }
    if conflicted_at < 0 {
        return Err(SyncRuntimeConflictError::InvalidConflictTimestamp);
    }

    let mut transaction =
        unit_of_work
            .begin_local(scope)
            .map_err(|source| SyncRuntimeConflictError::Storage {
                stage: SyncRuntimeStorageStage::BeginConflict,
                source,
            })?;
    queue
        .mark_conflict_claimed(
            &mut transaction,
            scope,
            conflict.clone(),
            lease,
            conflicted_at,
        )
        .map_err(|source| SyncRuntimeConflictError::Storage {
            stage: SyncRuntimeStorageStage::MarkConflict,
            source,
        })?;
    transaction
        .commit()
        .map_err(|source| SyncRuntimeConflictError::Storage {
            stage: SyncRuntimeStorageStage::CommitConflict,
            source,
        })?;

    Ok(())
}

/// Failure while persisting a permanent server rejection.
#[derive(Debug, Eq, PartialEq)]
pub enum SyncRuntimeRejectionError<E> {
    ScopeMismatch,
    OperationMismatch,
    LeaseExpired,
    InvalidRejectionTimestamp,
    Storage {
        stage: SyncRuntimeStorageStage,
        source: E,
    },
}

/// Inputs used to persist one permanent server rejection.
pub struct SyncRuntimeRejectionRequest<'a, Payload = String> {
    pub scope: &'a LocalStorageScope,
    pub operation: &'a SyncOperation<Payload>,
    pub code: SyncServerRejectionCode,
    pub lease: &'a SyncDeliveryLease,
    pub now: i64,
    pub rejected_at: i64,
}

/// Persists a permanent rejection only for the exact operation and live lease.
/// A successful result is returned only after the local transaction commits.
pub fn persist_sync_rejection<U, Q, Payload>(
    unit_of_work: &U,
    queue: &Q,
    request: SyncRuntimeRejectionRequest<'_, Payload>,
) -> Result<(), SyncRuntimeRejectionError<U::Error>>
where
    U: LocalStorageUnitOfWork,
    Q: OfflineSyncQueuePort<U::Transaction, Payload, Error = U::Error>,
{
    let SyncRuntimeRejectionRequest {
        scope,
        operation,
        code,
        lease,
        now,
        rejected_at,
    } = request;

    if operation.scope() != scope {
        return Err(SyncRuntimeRejectionError::ScopeMismatch);
    }
    if lease.operation_id() != operation.id() {
        return Err(SyncRuntimeRejectionError::OperationMismatch);
    }
    if !lease.is_live_at(now) {
        return Err(SyncRuntimeRejectionError::LeaseExpired);
    }
    if rejected_at < 0 {
        return Err(SyncRuntimeRejectionError::InvalidRejectionTimestamp);
    }

    let mut transaction =
        unit_of_work
            .begin_local(scope)
            .map_err(|source| SyncRuntimeRejectionError::Storage {
                stage: SyncRuntimeStorageStage::BeginRejection,
                source,
            })?;
    queue
        .mark_rejected_claimed(
            &mut transaction,
            scope,
            operation.id(),
            code,
            lease,
            rejected_at,
        )
        .map_err(|source| SyncRuntimeRejectionError::Storage {
            stage: SyncRuntimeStorageStage::MarkRejection,
            source,
        })?;
    transaction
        .commit()
        .map_err(|source| SyncRuntimeRejectionError::Storage {
            stage: SyncRuntimeStorageStage::CommitRejection,
            source,
        })?;

    Ok(())
}

/// Result of checking durable state after a retry commit returned an error.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum SyncRetryRecoveryDecision {
    RetryScheduled,
    ReevaluateQueue,
    Pause,
}

/// Failure while reading durable state after an ambiguous retry commit.
#[derive(Debug, Eq, PartialEq)]
pub enum SyncRuntimeRetryRecoveryError<E> {
    InvalidRetryDeadline,
    Storage {
        stage: SyncRuntimeStorageStage,
        source: E,
    },
}

/// Inputs required to identify the exact retry transition after a commit error.
pub struct SyncRuntimeRetryRecoveryRequest<'a> {
    pub scope: &'a LocalStorageScope,
    pub operation_id: &'a SyncOperationId,
    pub response_received_at: i64,
    pub retry_after_seconds: Option<u64>,
}

/// Reopens the scope in a fresh transaction. Only an entry whose response
/// timestamp and absolute deadline match this exact retry is treated as saved.
pub fn recover_ambiguous_retry<U, Q, Payload>(
    unit_of_work: &U,
    queue: &Q,
    request: SyncRuntimeRetryRecoveryRequest<'_>,
) -> Result<SyncRetryRecoveryDecision, SyncRuntimeRetryRecoveryError<U::Error>>
where
    U: LocalStorageUnitOfWork,
    Q: OfflineSyncQueuePort<U::Transaction, Payload, Error = U::Error>,
{
    let SyncRuntimeRetryRecoveryRequest {
        scope,
        operation_id,
        response_received_at,
        retry_after_seconds,
    } = request;
    if response_received_at < 0 {
        return Err(SyncRuntimeRetryRecoveryError::InvalidRetryDeadline);
    }
    let expected_deadline = retry_after_seconds
        .map(|seconds| {
            let seconds = i64::try_from(seconds)
                .map_err(|_| SyncRuntimeRetryRecoveryError::InvalidRetryDeadline)?;
            response_received_at
                .checked_add(seconds)
                .ok_or(SyncRuntimeRetryRecoveryError::InvalidRetryDeadline)
        })
        .transpose()?;

    let mut transaction = unit_of_work.begin_local(scope).map_err(|source| {
        SyncRuntimeRetryRecoveryError::Storage {
            stage: SyncRuntimeStorageStage::BeginRetryRecoveryRead,
            source,
        }
    })?;
    let entries = queue
        .pending_entries(&mut transaction, scope, 1)
        .map_err(|source| SyncRuntimeRetryRecoveryError::Storage {
            stage: SyncRuntimeStorageStage::ReadRetryRecoveryEntries,
            source,
        })?;
    transaction
        .commit()
        .map_err(|source| SyncRuntimeRetryRecoveryError::Storage {
            stage: SyncRuntimeStorageStage::CommitRetryRecoveryRead,
            source,
        })?;

    let Some(entry) = entries
        .iter()
        .find(|entry| entry.operation().id() == operation_id)
    else {
        return Ok(SyncRetryRecoveryDecision::Pause);
    };
    if entry.last_attempt_at() == Some(response_received_at)
        && entry.delivery_lease_expires_at().is_none()
        && entry.server_retry_not_before() == expected_deadline
    {
        Ok(SyncRetryRecoveryDecision::RetryScheduled)
    } else {
        Ok(SyncRetryRecoveryDecision::ReevaluateQueue)
    }
}

/// Failure while persisting a server retry deadline and releasing its claim.
#[derive(Debug, Eq, PartialEq)]
pub enum SyncRuntimeRetryError<E> {
    ScopeMismatch,
    OperationMismatch,
    LeaseExpired,
    InvalidRetryTimestamp,
    Storage {
        stage: SyncRuntimeStorageStage,
        source: E,
    },
}

/// Persists a retry deadline relative to the response time and releases the
/// exact live claim in one transaction.
pub fn persist_sync_retry<U, Q, Payload>(
    unit_of_work: &U,
    queue: &Q,
    scope: &LocalStorageScope,
    operation: &SyncOperation<Payload>,
    lease: &SyncDeliveryLease,
    response_received_at: i64,
    retry_after_seconds: Option<u64>,
) -> Result<(), SyncRuntimeRetryError<U::Error>>
where
    U: LocalStorageUnitOfWork,
    Q: OfflineSyncQueuePort<U::Transaction, Payload, Error = U::Error>,
{
    if operation.scope() != scope {
        return Err(SyncRuntimeRetryError::ScopeMismatch);
    }
    if lease.operation_id() != operation.id() {
        return Err(SyncRuntimeRetryError::OperationMismatch);
    }
    if !lease.is_live_at(response_received_at) {
        return Err(SyncRuntimeRetryError::LeaseExpired);
    }
    if response_received_at < 0 {
        return Err(SyncRuntimeRetryError::InvalidRetryTimestamp);
    }

    let mut transaction =
        unit_of_work
            .begin_local(scope)
            .map_err(|source| SyncRuntimeRetryError::Storage {
                stage: SyncRuntimeStorageStage::BeginRetry,
                source,
            })?;
    queue
        .schedule_retry_claimed(
            &mut transaction,
            scope,
            lease,
            response_received_at,
            retry_after_seconds,
        )
        .map_err(|source| SyncRuntimeRetryError::Storage {
            stage: SyncRuntimeStorageStage::ScheduleRetry,
            source,
        })?;
    transaction
        .commit()
        .map_err(|source| SyncRuntimeRetryError::Storage {
            stage: SyncRuntimeStorageStage::CommitRetry,
            source,
        })?;
    Ok(())
}

/// Inputs used to validate and persist one server result.
pub struct SyncRuntimeApplyRequest<'a, Payload = String> {
    pub scope: &'a LocalStorageScope,
    pub operation: &'a SyncOperation<Payload>,
    pub expected_digest: &'a SyncPayloadDigest,
    pub outcome: &'a SyncApplyOutcome,
    pub lease: &'a SyncDeliveryLease,
    pub now: i64,
}

pub fn persist_sync_apply_outcome<U, Q, Payload>(
    unit_of_work: &U,
    queue: &Q,
    request: SyncRuntimeApplyRequest<'_, Payload>,
) -> Result<SyncRuntimeApplyResult, SyncRuntimeApplyError<U::Error>>
where
    U: LocalStorageUnitOfWork,
    Q: OfflineSyncQueuePort<U::Transaction, Payload, Error = U::Error>,
{
    let SyncRuntimeApplyRequest {
        scope,
        operation,
        expected_digest,
        outcome,
        lease,
        now,
    } = request;

    if operation.scope() != scope {
        return Err(SyncRuntimeApplyError::ScopeMismatch);
    }
    if lease.operation_id() != operation.id() {
        return Err(SyncRuntimeApplyError::LeaseOperationMismatch);
    }
    if !lease.is_live_at(now) {
        return Err(SyncRuntimeApplyError::LeaseExpired);
    }

    let validated = validate_sync_apply_outcome(operation, expected_digest, outcome)
        .map_err(SyncRuntimeApplyError::InvalidReceipt)?;
    let SyncRuntimeApplyResult::Accepted {
        acknowledged_at,
        server_revision,
    } = validated
    else {
        return Ok(SyncRuntimeApplyResult::PayloadMismatch);
    };

    let mut transaction =
        unit_of_work
            .begin_local(scope)
            .map_err(|source| SyncRuntimeApplyError::Storage {
                stage: SyncRuntimeStorageStage::BeginAcknowledge,
                source,
            })?;
    queue
        .acknowledge_claimed(&mut transaction, scope, lease, acknowledged_at)
        .map_err(|source| SyncRuntimeApplyError::Storage {
            stage: SyncRuntimeStorageStage::Acknowledge,
            source,
        })?;
    transaction
        .commit()
        .map_err(|source| SyncRuntimeApplyError::Storage {
            stage: SyncRuntimeStorageStage::CommitAcknowledge,
            source,
        })?;

    Ok(SyncRuntimeApplyResult::Accepted {
        acknowledged_at,
        server_revision,
    })
}

#[cfg(test)]
fn test_block_on<F: std::future::Future>(future: F) -> F::Output {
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

#[cfg(test)]
mod inspection_tests {
    use super::*;
    use cultureops_core::{
        ApplicationContext, ApplicationTransaction, LocalStorageScope, LocalStorageUnitOfWork,
        OfflineSyncQueuePort, OrganizationId, RequestId, SyncAcknowledgement, SyncApplyOutcome,
        SyncApplyReceipt, SyncConflict, SyncConflictResolution, SyncConflictResolutionOutcome,
        SyncDeliveryDecision, SyncDeliveryLease, SyncDeliveryOwnerToken, SyncEnqueueOutcome,
        SyncOperation, SyncOperationId, SyncOperationPhaseKind, SyncPayloadDigest, SyncQueueEntry,
        SyncRetryPolicy, UserId,
    };
    use std::sync::{Arc, Mutex};

    struct FakeTransaction {
        committed: Arc<Mutex<usize>>,
        fail_commit: bool,
    }

    impl ApplicationTransaction for FakeTransaction {
        type Error = &'static str;

        fn commit(self) -> Result<(), Self::Error> {
            if self.fail_commit {
                return Err("commit failed");
            }
            *self.committed.lock().unwrap() += 1;
            Ok(())
        }
    }

    struct FakeUnitOfWork {
        committed: Arc<Mutex<usize>>,
        fail_commit: bool,
    }

    impl LocalStorageUnitOfWork for FakeUnitOfWork {
        type Error = &'static str;
        type Transaction = FakeTransaction;

        fn begin_local(
            &self,
            _scope: &LocalStorageScope,
        ) -> Result<Self::Transaction, Self::Error> {
            Ok(FakeTransaction {
                committed: Arc::clone(&self.committed),
                fail_commit: self.fail_commit,
            })
        }
    }

    struct FakeQueue {
        entries: Vec<SyncQueueEntry<String>>,
        committed: Arc<Mutex<usize>>,
        read_after_commit: Arc<Mutex<bool>>,
        claim_called: Arc<Mutex<bool>>,
        acknowledge_called: Arc<Mutex<bool>>,
        conflict_called: Arc<Mutex<bool>>,
        rejection_called: Arc<Mutex<bool>>,
        claim_allowed: bool,
        durable_phase: Arc<Mutex<Option<SyncOperationPhaseKind>>>,
        fail_acknowledgement_commit: bool,
        preserve_phase_on_acknowledgement_commit_error: bool,
        fail_claim_commit: bool,
        fail_retry_commit: bool,
        ambiguous_claim_entry: Arc<Mutex<Option<SyncQueueEntry<String>>>>,
    }

    impl OfflineSyncQueuePort<FakeTransaction, String> for FakeQueue {
        type Error = &'static str;

        fn enqueue(
            &self,
            _tx: &mut FakeTransaction,
            _scope: &LocalStorageScope,
            _operation: SyncOperation<String>,
        ) -> Result<SyncEnqueueOutcome, Self::Error> {
            unreachable!()
        }
        fn pending(
            &self,
            _tx: &mut FakeTransaction,
            _scope: &LocalStorageScope,
            _limit: usize,
        ) -> Result<Vec<SyncOperation<String>>, Self::Error> {
            unreachable!()
        }

        fn pending_entries(
            &self,
            _tx: &mut FakeTransaction,
            _scope: &LocalStorageScope,
            limit: usize,
        ) -> Result<Vec<SyncQueueEntry<String>>, Self::Error> {
            *self.read_after_commit.lock().unwrap() = *self.committed.lock().unwrap() > 0;
            if let Some(entry) = self.ambiguous_claim_entry.lock().unwrap().clone() {
                return Ok(vec![entry].into_iter().take(limit).collect());
            }
            Ok(self.entries.iter().take(limit).cloned().collect())
        }

        fn operation_phase(
            &self,
            _tx: &mut FakeTransaction,
            _scope: &LocalStorageScope,
            _operation_id: &SyncOperationId,
        ) -> Result<Option<SyncOperationPhaseKind>, Self::Error> {
            Ok(*self.durable_phase.lock().unwrap())
        }

        fn record_attempt(
            &self,
            _tx: &mut FakeTransaction,
            _scope: &LocalStorageScope,
            _id: &SyncOperationId,
            _at: i64,
        ) -> Result<u32, Self::Error> {
            unreachable!()
        }
        fn claim_delivery(
            &self,
            _tx: &mut FakeTransaction,
            _scope: &LocalStorageScope,
            _lease: &SyncDeliveryLease,
            _at: i64,
        ) -> Result<bool, Self::Error> {
            *self.claim_called.lock().unwrap() = true;
            if self.fail_claim_commit {
                let operation = self.entries[0].operation().clone();
                *self.ambiguous_claim_entry.lock().unwrap() = Some(
                    SyncQueueEntry::new_with_delivery_lease(
                        operation,
                        1,
                        Some(_at),
                        Some(_lease.expires_at()),
                    )
                    .unwrap(),
                );
                _tx.fail_commit = true;
            }
            Ok(self.claim_allowed)
        }
        fn schedule_retry_claimed(
            &self,
            _tx: &mut FakeTransaction,
            _scope: &LocalStorageScope,
            _lease: &SyncDeliveryLease,
            _response_received_at: i64,
            _retry_after_seconds: Option<u64>,
        ) -> Result<(), Self::Error> {
            if self.fail_retry_commit {
                _tx.fail_commit = true;
            }
            Ok(())
        }

        fn acknowledge_claimed(
            &self,
            _tx: &mut FakeTransaction,
            _scope: &LocalStorageScope,
            _lease: &SyncDeliveryLease,
            _at: i64,
        ) -> Result<(), Self::Error> {
            *self.acknowledge_called.lock().unwrap() = true;
            if self.fail_acknowledgement_commit {
                if !self.preserve_phase_on_acknowledgement_commit_error {
                    *self.durable_phase.lock().unwrap() =
                        Some(SyncOperationPhaseKind::Acknowledged);
                }
                _tx.fail_commit = true;
            }
            Ok(())
        }
        fn mark_conflict_claimed(
            &self,
            _tx: &mut FakeTransaction,
            _scope: &LocalStorageScope,
            _conflict: SyncConflict,
            _lease: &SyncDeliveryLease,
            _at: i64,
        ) -> Result<(), Self::Error> {
            *self.conflict_called.lock().unwrap() = true;
            Ok(())
        }
        fn mark_rejected_claimed(
            &self,
            _tx: &mut FakeTransaction,
            _scope: &LocalStorageScope,
            _operation_id: &SyncOperationId,
            _code: SyncServerRejectionCode,
            _lease: &SyncDeliveryLease,
            _at: i64,
        ) -> Result<(), Self::Error> {
            *self.rejection_called.lock().unwrap() = true;
            Ok(())
        }
        fn acknowledge(
            &self,
            _tx: &mut FakeTransaction,
            _scope: &LocalStorageScope,
            _ack: SyncAcknowledgement,
        ) -> Result<(), Self::Error> {
            unreachable!()
        }
        fn mark_conflict(
            &self,
            _tx: &mut FakeTransaction,
            _scope: &LocalStorageScope,
            _conflict: SyncConflict,
        ) -> Result<(), Self::Error> {
            unreachable!()
        }
        fn resolve_conflict(
            &self,
            _tx: &mut FakeTransaction,
            _scope: &LocalStorageScope,
            _resolution: SyncConflictResolution<String>,
            _at: i64,
        ) -> Result<SyncConflictResolutionOutcome, Self::Error> {
            unreachable!()
        }
    }

    fn scope() -> LocalStorageScope {
        let context = ApplicationContext::new(
            UserId::parse("runtime-user").unwrap(),
            OrganizationId::parse("runtime-org").unwrap(),
            RequestId::parse("runtime-request").unwrap(),
        );
        LocalStorageScope::from_context(&context)
    }

    fn queue(committed: Arc<Mutex<usize>>, read_after_commit: Arc<Mutex<bool>>) -> FakeQueue {
        let scope = scope();
        let operation = SyncOperation::new(
            SyncOperationId::parse("fifo-head").unwrap(),
            scope,
            "payload".to_owned(),
        );
        FakeQueue {
            entries: vec![SyncQueueEntry::new(operation, 0, None).unwrap()],
            committed,
            read_after_commit,
            claim_called: Arc::new(Mutex::new(false)),
            acknowledge_called: Arc::new(Mutex::new(false)),
            conflict_called: Arc::new(Mutex::new(false)),
            rejection_called: Arc::new(Mutex::new(false)),
            claim_allowed: true,
            durable_phase: Arc::new(Mutex::new(None)),
            fail_acknowledgement_commit: false,
            preserve_phase_on_acknowledgement_commit_error: false,
            fail_claim_commit: false,
            fail_retry_commit: false,
            ambiguous_claim_entry: Arc::new(Mutex::new(None)),
        }
    }

    #[test]
    fn acknowledgement_recovery_reads_the_durable_phase_in_a_fresh_transaction() {
        let committed = Arc::new(Mutex::new(0));
        let read_after_commit = Arc::new(Mutex::new(false));
        let unit = FakeUnitOfWork {
            committed: Arc::clone(&committed),
            fail_commit: false,
        };
        let queue = queue(Arc::clone(&committed), read_after_commit);
        *queue.durable_phase.lock().unwrap() = Some(SyncOperationPhaseKind::Acknowledged);
        let operation_id = SyncOperationId::parse("fifo-head").unwrap();

        let result = recover_ambiguous_acknowledgement(
            &unit,
            &queue,
            SyncRuntimeAcknowledgementRecoveryRequest {
                scope: &scope(),
                operation_id: &operation_id,
            },
        );

        assert_eq!(
            result,
            Ok(SyncAcknowledgementRecoveryDecision::CompleteLocally)
        );
        assert_eq!(*committed.lock().unwrap(), 1);
    }

    #[test]
    fn retry_recovery_confirms_persisted_deadline_after_ambiguous_commit() {
        let committed = Arc::new(Mutex::new(0));
        let read_after_commit = Arc::new(Mutex::new(false));
        let queue = queue(Arc::clone(&committed), Arc::clone(&read_after_commit));
        *committed.lock().unwrap() = 1;
        let operation = queue.entries[0].operation().clone();
        *queue.ambiguous_claim_entry.lock().unwrap() = Some(
            SyncQueueEntry::new_with_retry_deadline(operation, 1, Some(125), None, Some(185))
                .unwrap(),
        );
        let unit = FakeUnitOfWork {
            committed: Arc::clone(&committed),
            fail_commit: false,
        };
        let operation_id = SyncOperationId::parse("fifo-head").unwrap();

        let result = recover_ambiguous_retry(
            &unit,
            &queue,
            SyncRuntimeRetryRecoveryRequest {
                scope: &scope(),
                operation_id: &operation_id,
                response_received_at: 125,
                retry_after_seconds: Some(60),
            },
        );

        assert_eq!(result, Ok(SyncRetryRecoveryDecision::RetryScheduled));
        assert!(*read_after_commit.lock().unwrap());
        assert_eq!(*committed.lock().unwrap(), 2);
    }

    #[test]
    fn retry_recovery_refuses_a_row_with_a_different_server_deadline() {
        let committed = Arc::new(Mutex::new(1));
        let read_after_commit = Arc::new(Mutex::new(false));
        let queue = queue(Arc::clone(&committed), Arc::clone(&read_after_commit));
        let operation = queue.entries[0].operation().clone();
        *queue.ambiguous_claim_entry.lock().unwrap() = Some(
            SyncQueueEntry::new_with_retry_deadline(operation, 1, Some(125), None, Some(184))
                .unwrap(),
        );
        let unit = FakeUnitOfWork {
            committed,
            fail_commit: false,
        };
        let operation_id = SyncOperationId::parse("fifo-head").unwrap();

        let result = recover_ambiguous_retry(
            &unit,
            &queue,
            SyncRuntimeRetryRecoveryRequest {
                scope: &scope(),
                operation_id: &operation_id,
                response_received_at: 125,
                retry_after_seconds: Some(60),
            },
        );

        assert_eq!(result, Ok(SyncRetryRecoveryDecision::ReevaluateQueue));
    }

    #[test]
    fn retry_recovery_rejects_deadline_overflow_before_opening_storage() {
        let committed = Arc::new(Mutex::new(0));
        let queue = queue(Arc::clone(&committed), Arc::new(Mutex::new(false)));
        let unit = FakeUnitOfWork {
            committed: Arc::clone(&committed),
            fail_commit: false,
        };
        let operation_id = SyncOperationId::parse("fifo-head").unwrap();

        let result = recover_ambiguous_retry(
            &unit,
            &queue,
            SyncRuntimeRetryRecoveryRequest {
                scope: &scope(),
                operation_id: &operation_id,
                response_received_at: i64::MAX,
                retry_after_seconds: Some(1),
            },
        );

        assert_eq!(
            result,
            Err(SyncRuntimeRetryRecoveryError::InvalidRetryDeadline)
        );
        assert_eq!(*committed.lock().unwrap(), 0);
    }

    #[test]
    fn acknowledgement_recovery_does_not_accept_a_phase_when_fresh_read_commit_fails() {
        let committed = Arc::new(Mutex::new(0));
        let unit = FakeUnitOfWork {
            committed: Arc::clone(&committed),
            fail_commit: true,
        };
        let queue = queue(Arc::clone(&committed), Arc::new(Mutex::new(false)));
        *queue.durable_phase.lock().unwrap() = Some(SyncOperationPhaseKind::Acknowledged);
        let operation_id = SyncOperationId::parse("fifo-head").unwrap();

        let result = recover_ambiguous_acknowledgement(
            &unit,
            &queue,
            SyncRuntimeAcknowledgementRecoveryRequest {
                scope: &scope(),
                operation_id: &operation_id,
            },
        );

        assert_eq!(
            result,
            Err(SyncRuntimeAcknowledgementRecoveryError::Storage {
                stage: SyncRuntimeStorageStage::CommitAcknowledgementRecoveryRead,
                source: "commit failed",
            }),
        );
        assert_eq!(*committed.lock().unwrap(), 0);
    }

    #[test]
    fn acknowledgement_recovery_does_not_promote_pending_or_missing_rows_to_success() {
        for phase in [Some(SyncOperationPhaseKind::Pending), None] {
            let committed = Arc::new(Mutex::new(0));
            let unit = FakeUnitOfWork {
                committed: Arc::clone(&committed),
                fail_commit: false,
            };
            let queue = queue(Arc::clone(&committed), Arc::new(Mutex::new(false)));
            *queue.durable_phase.lock().unwrap() = phase;
            let operation_id = SyncOperationId::parse("fifo-head").unwrap();

            let result = recover_ambiguous_acknowledgement(
                &unit,
                &queue,
                SyncRuntimeAcknowledgementRecoveryRequest {
                    scope: &scope(),
                    operation_id: &operation_id,
                },
            );

            let expected = if phase.is_some() {
                SyncAcknowledgementRecoveryDecision::ReevaluateQueue
            } else {
                SyncAcknowledgementRecoveryDecision::Pause
            };
            assert_eq!(result, Ok(expected));
            assert_eq!(*committed.lock().unwrap(), 1);
        }
    }

    #[test]
    fn acknowledgement_recovery_pauses_for_a_conflicted_row() {
        let committed = Arc::new(Mutex::new(0));
        let unit = FakeUnitOfWork {
            committed: Arc::clone(&committed),
            fail_commit: false,
        };
        let queue = queue(Arc::clone(&committed), Arc::new(Mutex::new(false)));
        *queue.durable_phase.lock().unwrap() = Some(SyncOperationPhaseKind::Conflicted {
            kind: SyncConflictKind::ConcurrentModification,
        });
        let operation_id = SyncOperationId::parse("fifo-head").unwrap();

        let result = recover_ambiguous_acknowledgement(
            &unit,
            &queue,
            SyncRuntimeAcknowledgementRecoveryRequest {
                scope: &scope(),
                operation_id: &operation_id,
            },
        );

        assert_eq!(result, Ok(SyncAcknowledgementRecoveryDecision::Pause));
        assert_eq!(*committed.lock().unwrap(), 1);
    }

    #[test]
    fn worker_reevaluates_queue_when_ambiguous_retry_commit_is_not_confirmed() {
        use cultureops_core::{
            SyncApplyRequest, SyncDigestCapability, SyncPayloadMetadata,
            SyncPayloadSchemaCapability, SyncProtocolVersion, SyncServerRetryableFailure,
            SyncServerTransientCode,
        };
        use std::sync::atomic::{AtomicUsize, Ordering};

        struct RetryableTransport {
            calls: AtomicUsize,
        }

        impl SyncTransportPort for RetryableTransport {
            type Error = &'static str;

            async fn send(
                &self,
                _envelope: &SyncTransportEnvelope,
            ) -> Result<SyncServerResponse, Self::Error> {
                self.calls.fetch_add(1, Ordering::SeqCst);
                Ok(SyncServerResponse::RetryableFailure(
                    SyncServerRetryableFailure::new(
                        SyncServerTransientCode::RateLimited,
                        Some(45),
                        Some("retry-recovery-test".into()),
                    )
                    .unwrap(),
                ))
            }
        }

        let committed = Arc::new(Mutex::new(0));
        let unit = FakeUnitOfWork {
            committed: Arc::clone(&committed),
            fail_commit: false,
        };
        let mut queue = queue(Arc::clone(&committed), Arc::new(Mutex::new(false)));
        queue.fail_retry_commit = true;

        let context = ApplicationContext::new(
            UserId::parse("runtime-user").unwrap(),
            OrganizationId::parse("runtime-org").unwrap(),
            RequestId::parse("runtime-request").unwrap(),
        );
        let scope = LocalStorageScope::from_context(&context);
        let payload = b"measurement:temperature=22.5";
        let digest = SyncPayloadDigest::sha256(payload);
        let metadata = SyncPayloadMetadata::from_canonical_bytes(
            "measurement",
            1,
            "sha256",
            "measurement-utf8-v1",
            payload,
        )
        .unwrap();
        let operation = SyncOperation::new_versioned(
            SyncOperationId::parse("fifo-head").unwrap(),
            scope.clone(),
            String::from_utf8(payload.to_vec()).unwrap(),
            metadata,
        );
        queue.entries = vec![SyncQueueEntry::new(operation, 0, None).unwrap()];

        let transport = RetryableTransport {
            calls: AtomicUsize::new(0),
        };
        let capabilities = SyncCapabilityDocument::new(
            1,
            vec![1],
            vec![SyncPayloadSchemaCapability::new("measurement", vec![1]).unwrap()],
            false,
            1,
            4096,
            2048,
            vec![SyncDigestCapability::new("sha256", "measurement-utf8-v1").unwrap()],
            vec!["per-item-results".into()],
        )
        .unwrap();
        let retry_policy = SyncRetryPolicy::new(5, 60).unwrap();
        let runtime_policy = SyncRuntimePolicy::new(120, 60, 10).unwrap();

        let result = crate::test_block_on(run_one_sync_worker_invocation(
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
            || Ok::<_, &'static str>(SyncDeliveryOwnerToken::parse("retry-worker-owner").unwrap()),
            |claimed_operation| {
                let request =
                    SyncApplyRequest::new(context.clone(), claimed_operation.clone(), digest)
                        .unwrap();
                let envelope = SyncTransportEnvelope::from_apply_request(
                    request,
                    SyncProtocolVersion::CURRENT,
                    1,
                    None,
                )
                .unwrap();
                Ok::<_, &'static str>(SyncRuntimePreparedEnvelope {
                    expected_digest: digest,
                    envelope,
                })
            },
            || 110,
        ));

        assert_eq!(result, Ok(SyncRuntimeWorkerOutcome::ReevaluateQueue));
        assert_eq!(transport.calls.load(Ordering::SeqCst), 1);
        assert_eq!(
            *committed.lock().unwrap(),
            3,
            "only the inspection, claim and fresh recovery read should commit",
        );
    }

    #[test]
    fn worker_recovers_only_durable_acknowledgement_after_commit_error_without_resending() {
        for recovery_phase in [
            Some(SyncOperationPhaseKind::Acknowledged),
            Some(SyncOperationPhaseKind::Pending),
            Some(SyncOperationPhaseKind::Conflicted {
                kind: SyncConflictKind::ConcurrentModification,
            }),
            Some(SyncOperationPhaseKind::Rejected {
                code: cultureops_core::SyncServerRejectionCode::InvalidEnvelope,
            }),
            None,
        ] {
            use cultureops_core::{
                SyncApplyRequest, SyncDigestCapability, SyncPayloadMetadata,
                SyncPayloadSchemaCapability, SyncProtocolVersion,
            };
            use std::sync::atomic::{AtomicUsize, Ordering};

            struct AcknowledgeOnceTransport {
                calls: AtomicUsize,
                scope: LocalStorageScope,
                digest: SyncPayloadDigest,
            }

            impl SyncTransportPort for AcknowledgeOnceTransport {
                type Error = &'static str;

                async fn send(
                    &self,
                    envelope: &SyncTransportEnvelope,
                ) -> Result<SyncServerResponse, Self::Error> {
                    self.calls.fetch_add(1, Ordering::SeqCst);
                    Ok(SyncServerResponse::Applied(SyncApplyReceipt::new(
                        self.scope.clone(),
                        envelope.operation_id().clone(),
                        self.digest,
                        7,
                        120,
                    )))
                }
            }

            let committed = Arc::new(Mutex::new(0));
            let unit = FakeUnitOfWork {
                committed: Arc::clone(&committed),
                fail_commit: false,
            };
            let mut queue = queue(Arc::clone(&committed), Arc::new(Mutex::new(false)));
            queue.fail_acknowledgement_commit = true;
            queue.preserve_phase_on_acknowledgement_commit_error = true;
            *queue.durable_phase.lock().unwrap() = recovery_phase;

            let context = ApplicationContext::new(
                UserId::parse("runtime-user").unwrap(),
                OrganizationId::parse("runtime-org").unwrap(),
                RequestId::parse("runtime-request").unwrap(),
            );
            let scope = LocalStorageScope::from_context(&context);
            let payload = b"measurement:temperature=22.5";
            let digest = SyncPayloadDigest::sha256(payload);
            let metadata = SyncPayloadMetadata::from_canonical_bytes(
                "measurement",
                1,
                "sha256",
                "measurement-utf8-v1",
                payload,
            )
            .unwrap();
            let operation = SyncOperation::new_versioned(
                SyncOperationId::parse("fifo-head").unwrap(),
                scope.clone(),
                String::from_utf8(payload.to_vec()).unwrap(),
                metadata,
            );
            queue.entries = vec![SyncQueueEntry::new(operation, 0, None).unwrap()];

            let transport = AcknowledgeOnceTransport {
                calls: AtomicUsize::new(0),
                scope: scope.clone(),
                digest,
            };
            let capabilities = SyncCapabilityDocument::new(
                1,
                vec![1],
                vec![SyncPayloadSchemaCapability::new("measurement", vec![1]).unwrap()],
                false,
                1,
                4096,
                2048,
                vec![SyncDigestCapability::new("sha256", "measurement-utf8-v1").unwrap()],
                vec!["per-item-results".into()],
            )
            .unwrap();
            let retry_policy = SyncRetryPolicy::new(5, 60).unwrap();
            let runtime_policy = SyncRuntimePolicy::new(120, 60, 10).unwrap();

            let result = crate::test_block_on(run_one_sync_worker_invocation(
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
                || Ok::<_, &'static str>(SyncDeliveryOwnerToken::parse("worker-owner").unwrap()),
                |claimed_operation| {
                    let request =
                        SyncApplyRequest::new(context.clone(), claimed_operation.clone(), digest)
                            .unwrap();
                    let envelope = SyncTransportEnvelope::from_apply_request(
                        request,
                        SyncProtocolVersion::CURRENT,
                        1,
                        None,
                    )
                    .unwrap();
                    Ok::<_, &'static str>(SyncRuntimePreparedEnvelope {
                        expected_digest: digest,
                        envelope,
                    })
                },
                || 110,
            ));

            match &recovery_phase {
                Some(SyncOperationPhaseKind::Acknowledged) => assert_eq!(
                    result,
                    Ok(SyncRuntimeWorkerOutcome::RecoveredAcknowledgement)
                ),
                Some(SyncOperationPhaseKind::Pending) => {
                    assert_eq!(result, Ok(SyncRuntimeWorkerOutcome::ReevaluateQueue))
                }
                Some(SyncOperationPhaseKind::Conflicted { .. })
                | Some(SyncOperationPhaseKind::Rejected { .. })
                | None => assert_eq!(result, Ok(SyncRuntimeWorkerOutcome::Paused)),
            }
            assert_eq!(transport.calls.load(Ordering::SeqCst), 1);
            assert_eq!(*queue.durable_phase.lock().unwrap(), recovery_phase,);
            assert_eq!(
                *committed.lock().unwrap(),
                3,
                "only the read snapshot, claim, and fresh recovery read should commit",
            );
        }
    }

    #[test]
    fn one_shot_worker_stops_when_claim_is_declined_without_preparing_or_sending() {
        use cultureops_core::{SyncDigestCapability, SyncPayloadSchemaCapability};
        struct NeverTransport(Arc<Mutex<bool>>);
        impl SyncTransportPort for NeverTransport {
            type Error = &'static str;

            async fn send(
                &self,
                _envelope: &SyncTransportEnvelope,
            ) -> Result<SyncServerResponse, Self::Error> {
                *self.0.lock().unwrap() = true;
                Err("transport must not be called")
            }
        }

        let committed = Arc::new(Mutex::new(0));
        let unit = FakeUnitOfWork {
            committed: Arc::clone(&committed),
            fail_commit: false,
        };
        let mut queue = queue(Arc::clone(&committed), Arc::new(Mutex::new(false)));
        queue.claim_allowed = false;
        let transport_called = Arc::new(Mutex::new(false));
        let transport = NeverTransport(Arc::clone(&transport_called));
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
        let retry_policy = SyncRetryPolicy::new(5, 60).unwrap();
        let runtime_policy = SyncRuntimePolicy::new(120, 60, 10).unwrap();
        let mut token_requests = 0;
        let mut envelope_preparations = 0;
        let mut clock_reads = 0;

        let result = crate::test_block_on(run_one_sync_worker_invocation(
            &unit,
            &queue,
            &transport,
            SyncRuntimeWorkerRequest {
                claim: SyncRuntimeTokenClaimRequest {
                    scope: &scope(),
                    read_limit: 16,
                    now: 100,
                    retry_policy: &retry_policy,
                    server_minimum_delay_seconds: None,
                    policy: &runtime_policy,
                    lease_duration_seconds: 90,
                },
                capabilities: &capabilities,
            },
            || {
                token_requests += 1;
                Ok::<_, &'static str>(SyncDeliveryOwnerToken::parse("worker-owner").unwrap())
            },
            |_operation| {
                envelope_preparations += 1;
                Err::<SyncRuntimePreparedEnvelope, _>("must not prepare")
            },
            || {
                clock_reads += 1;
                100
            },
        ));

        assert_eq!(result, Ok(SyncRuntimeWorkerOutcome::ClaimUnavailable));
        assert_eq!(token_requests, 1);
        assert_eq!(envelope_preparations, 0);
        assert_eq!(clock_reads, 0);
        assert!(!*transport_called.lock().unwrap());
        assert_eq!(*committed.lock().unwrap(), 2);
    }

    #[test]
    fn one_shot_worker_prepares_only_the_exact_fifo_operation_that_was_claimed() {
        use cultureops_core::{SyncDigestCapability, SyncPayloadSchemaCapability};

        struct NeverTransport;
        impl SyncTransportPort for NeverTransport {
            type Error = &'static str;

            async fn send(
                &self,
                _envelope: &SyncTransportEnvelope,
            ) -> Result<SyncServerResponse, Self::Error> {
                panic!("transport must not run when envelope preparation fails");
            }
        }

        let committed = Arc::new(Mutex::new(0));
        let unit = FakeUnitOfWork {
            committed: Arc::clone(&committed),
            fail_commit: false,
        };
        let mut queue = queue(Arc::clone(&committed), Arc::new(Mutex::new(false)));
        let later_operation = SyncOperation::new(
            SyncOperationId::parse("fifo-later").unwrap(),
            scope(),
            "later-payload".to_owned(),
        );
        queue
            .entries
            .push(SyncQueueEntry::new(later_operation, 0, None).unwrap());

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
        let retry_policy = SyncRetryPolicy::new(5, 60).unwrap();
        let runtime_policy = SyncRuntimePolicy::new(120, 60, 10).unwrap();
        let prepared_operation_ids = Arc::new(Mutex::new(Vec::new()));

        let result = crate::test_block_on(run_one_sync_worker_invocation(
            &unit,
            &queue,
            &NeverTransport,
            SyncRuntimeWorkerRequest {
                claim: SyncRuntimeTokenClaimRequest {
                    scope: &scope(),
                    read_limit: 16,
                    now: 100,
                    retry_policy: &retry_policy,
                    server_minimum_delay_seconds: None,
                    policy: &runtime_policy,
                    lease_duration_seconds: 90,
                },
                capabilities: &capabilities,
            },
            || Ok::<_, &'static str>(SyncDeliveryOwnerToken::parse("worker-owner").unwrap()),
            {
                let prepared_operation_ids = Arc::clone(&prepared_operation_ids);
                move |operation| {
                    prepared_operation_ids
                        .lock()
                        .unwrap()
                        .push(operation.id().clone());
                    Err::<SyncRuntimePreparedEnvelope, _>("stop after checking claimed operation")
                }
            },
            || 110,
        ));

        assert_eq!(
            result,
            Err(SyncRuntimeWorkerError::Envelope(
                "stop after checking claimed operation"
            ))
        );
        assert_eq!(
            *prepared_operation_ids.lock().unwrap(),
            vec![SyncOperationId::parse("fifo-head").unwrap()],
            "the envelope factory must receive only the exact FIFO operation whose claim committed"
        );
        assert_eq!(
            *committed.lock().unwrap(),
            2,
            "the read snapshot and the exclusive claim must both commit before preparation"
        );
    }

    #[test]
    fn worker_recovers_a_live_lease_after_an_ambiguous_claim_commit_without_sending() {
        use cultureops_core::{SyncDigestCapability, SyncPayloadSchemaCapability};

        struct NeverTransport;
        impl SyncTransportPort for NeverTransport {
            type Error = &'static str;

            async fn send(
                &self,
                _envelope: &SyncTransportEnvelope,
            ) -> Result<SyncServerResponse, Self::Error> {
                panic!("transport must not run while an ambiguous durable claim is live");
            }
        }

        let committed = Arc::new(Mutex::new(0));
        let unit = FakeUnitOfWork {
            committed: Arc::clone(&committed),
            fail_commit: false,
        };
        let mut queue = queue(Arc::clone(&committed), Arc::new(Mutex::new(false)));
        queue.fail_claim_commit = true;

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
        let retry_policy = SyncRetryPolicy::new(5, 60).unwrap();
        let runtime_policy = SyncRuntimePolicy::new(120, 60, 10).unwrap();
        let envelope_preparations = Arc::new(Mutex::new(0));

        let result = crate::test_block_on(run_one_sync_worker_invocation(
            &unit,
            &queue,
            &NeverTransport,
            SyncRuntimeWorkerRequest {
                claim: SyncRuntimeTokenClaimRequest {
                    scope: &scope(),
                    read_limit: 16,
                    now: 100,
                    retry_policy: &retry_policy,
                    server_minimum_delay_seconds: None,
                    policy: &runtime_policy,
                    lease_duration_seconds: 90,
                },
                capabilities: &capabilities,
            },
            || Ok::<_, &'static str>(SyncDeliveryOwnerToken::parse("ambiguous-owner").unwrap()),
            {
                let envelope_preparations = Arc::clone(&envelope_preparations);
                move |_operation| {
                    *envelope_preparations.lock().unwrap() += 1;
                    Err::<SyncRuntimePreparedEnvelope, _>("must not prepare")
                }
            },
            || 110,
        ));

        assert_eq!(
            result,
            Ok(SyncRuntimeWorkerOutcome::WaitUntil(190)),
            "a fresh snapshot showing the durable live lease must defer this invocation"
        );
        assert_eq!(*envelope_preparations.lock().unwrap(), 0);
        assert_eq!(
            *committed.lock().unwrap(),
            2,
            "the initial FIFO snapshot and fresh recovery snapshot must commit"
        );
    }

    #[test]
    fn idle_queue_does_not_request_a_delivery_owner_token() {
        let committed = Arc::new(Mutex::new(0));
        let read_after_commit = Arc::new(Mutex::new(false));
        let unit = FakeUnitOfWork {
            committed: Arc::clone(&committed),
            fail_commit: false,
        };
        let mut queue = queue(Arc::clone(&committed), Arc::clone(&read_after_commit));
        queue.entries.clear();
        let mut token_requests = 0;
        let policy = SyncRetryPolicy::new(5, 60).unwrap();
        let runtime_policy = SyncRuntimePolicy::new(120, 60, 10).unwrap();

        let result = claim_next_delivery_with_provider(
            &unit,
            &queue,
            SyncRuntimeTokenClaimRequest {
                scope: &scope(),
                read_limit: 16,
                now: 100,
                retry_policy: &policy,
                server_minimum_delay_seconds: None,
                policy: &runtime_policy,
                lease_duration_seconds: 90,
            },
            || {
                token_requests += 1;
                Ok::<_, &'static str>(SyncDeliveryOwnerToken::parse("unused-owner").unwrap())
            },
        );

        assert_eq!(result, Ok(SyncRuntimeClaimOutcome::Idle));
        assert_eq!(token_requests, 0);
        assert_eq!(*committed.lock().unwrap(), 1);
        assert!(!*queue.claim_called.lock().unwrap());
    }

    #[test]
    fn token_provider_failure_leaves_the_selected_operation_unclaimed() {
        let committed = Arc::new(Mutex::new(0));
        let read_after_commit = Arc::new(Mutex::new(false));
        let unit = FakeUnitOfWork {
            committed: Arc::clone(&committed),
            fail_commit: false,
        };
        let queue = queue(Arc::clone(&committed), Arc::clone(&read_after_commit));
        let policy = SyncRetryPolicy::new(5, 60).unwrap();
        let runtime_policy = SyncRuntimePolicy::new(120, 60, 10).unwrap();
        let mut token_requests = 0;

        let result = claim_next_delivery_with_provider(
            &unit,
            &queue,
            SyncRuntimeTokenClaimRequest {
                scope: &scope(),
                read_limit: 16,
                now: 100,
                retry_policy: &policy,
                server_minimum_delay_seconds: None,
                policy: &runtime_policy,
                lease_duration_seconds: 90,
            },
            || {
                token_requests += 1;
                Err::<SyncDeliveryOwnerToken, _>("secure token provider unavailable")
            },
        );

        assert_eq!(
            result,
            Err(SyncRuntimeTokenClaimError::Token(
                "secure token provider unavailable"
            ))
        );
        assert_eq!(token_requests, 1);
        assert!(!*queue.claim_called.lock().unwrap());
        assert_eq!(*committed.lock().unwrap(), 1);
    }

    #[test]
    fn persists_only_a_valid_receipt_and_reports_success_after_commit() {
        let committed = Arc::new(Mutex::new(0));
        let read_after_commit = Arc::new(Mutex::new(false));
        let unit = FakeUnitOfWork {
            committed: Arc::clone(&committed),
            fail_commit: false,
        };
        let queue = queue(Arc::clone(&committed), Arc::clone(&read_after_commit));
        let operation = queue.entries[0].operation().clone();
        let digest = SyncPayloadDigest::sha256(b"canonical-payload");
        let receipt = SyncApplyReceipt::new(
            scope(),
            SyncOperationId::parse("fifo-head").unwrap(),
            digest,
            4,
            123,
        );
        let outcome = SyncApplyOutcome::Applied(receipt);
        let lease = SyncDeliveryLease::from_duration(
            SyncOperationId::parse("fifo-head").unwrap(),
            SyncDeliveryOwnerToken::parse("ack-owner").unwrap(),
            100,
            60,
        )
        .unwrap();

        let result = persist_sync_apply_outcome(
            &unit,
            &queue,
            SyncRuntimeApplyRequest {
                scope: &scope(),
                operation: &operation,
                expected_digest: &digest,
                outcome: &outcome,
                lease: &lease,
                now: 110,
            },
        );

        assert_eq!(
            result,
            Ok(SyncRuntimeApplyResult::Accepted {
                acknowledged_at: 123,
                server_revision: 4,
            })
        );
        assert!(*queue.acknowledge_called.lock().unwrap());
        assert_eq!(*committed.lock().unwrap(), 1);
    }

    #[test]
    fn terminal_outcome_persistence_never_reports_success_when_commit_fails() {
        let operation_id = SyncOperationId::parse("fifo-head").unwrap();
        let operation = SyncOperation::new(operation_id.clone(), scope(), "payload".to_owned());
        let lease = SyncDeliveryLease::from_duration(
            operation_id.clone(),
            SyncDeliveryOwnerToken::parse("outcome-owner").unwrap(),
            100,
            60,
        )
        .unwrap();

        let accepted_committed = Arc::new(Mutex::new(0));
        let accepted_queue = queue(Arc::clone(&accepted_committed), Arc::new(Mutex::new(false)));
        let accepted_unit = FakeUnitOfWork {
            committed: accepted_committed,
            fail_commit: true,
        };
        let digest = SyncPayloadDigest::sha256(b"canonical-payload");
        let receipt = SyncApplyReceipt::new(scope(), operation_id.clone(), digest, 4, 123);
        let accepted = persist_sync_apply_outcome(
            &accepted_unit,
            &accepted_queue,
            SyncRuntimeApplyRequest {
                scope: &scope(),
                operation: &operation,
                expected_digest: &digest,
                outcome: &SyncApplyOutcome::Applied(receipt),
                lease: &lease,
                now: 110,
            },
        );
        assert!(matches!(
            accepted,
            Err(SyncRuntimeApplyError::Storage {
                stage: SyncRuntimeStorageStage::CommitAcknowledge,
                source: "commit failed",
            })
        ));
        assert!(*accepted_queue.acknowledge_called.lock().unwrap());

        let conflict_committed = Arc::new(Mutex::new(0));
        let conflict_queue = queue(Arc::clone(&conflict_committed), Arc::new(Mutex::new(false)));
        let conflict_unit = FakeUnitOfWork {
            committed: conflict_committed,
            fail_commit: true,
        };
        let conflict = SyncConflict::new(
            operation_id.clone(),
            cultureops_core::SyncConflictKind::ConcurrentModification,
        );
        let conflict_result = persist_sync_conflict(
            &conflict_unit,
            &conflict_queue,
            SyncRuntimeConflictRequest {
                scope: &scope(),
                operation: &operation,
                conflict: &conflict,
                lease: &lease,
                now: 110,
                conflicted_at: 110,
            },
        );
        assert!(matches!(
            conflict_result,
            Err(SyncRuntimeConflictError::Storage {
                stage: SyncRuntimeStorageStage::CommitConflict,
                source: "commit failed",
            })
        ));
        assert!(*conflict_queue.conflict_called.lock().unwrap());

        let rejection_committed = Arc::new(Mutex::new(0));
        let rejection_queue = queue(
            Arc::clone(&rejection_committed),
            Arc::new(Mutex::new(false)),
        );
        let rejection_unit = FakeUnitOfWork {
            committed: rejection_committed,
            fail_commit: true,
        };
        let rejection_result = persist_sync_rejection(
            &rejection_unit,
            &rejection_queue,
            SyncRuntimeRejectionRequest {
                scope: &scope(),
                operation: &operation,
                code: SyncServerRejectionCode::InvalidEnvelope,
                lease: &lease,
                now: 110,
                rejected_at: 110,
            },
        );
        assert!(matches!(
            rejection_result,
            Err(SyncRuntimeRejectionError::Storage {
                stage: SyncRuntimeStorageStage::CommitRejection,
                source: "commit failed",
            })
        ));
        assert!(*rejection_queue.rejection_called.lock().unwrap());
    }

    #[test]
    fn persists_permanent_rejection_only_after_commit() {
        let committed = Arc::new(Mutex::new(0));
        let read_after_commit = Arc::new(Mutex::new(false));
        let unit = FakeUnitOfWork {
            committed: Arc::clone(&committed),
            fail_commit: false,
        };
        let queue = queue(Arc::clone(&committed), Arc::clone(&read_after_commit));
        let operation = queue.entries[0].operation().clone();
        let lease = SyncDeliveryLease::from_duration(
            SyncOperationId::parse("fifo-head").unwrap(),
            SyncDeliveryOwnerToken::parse("reject-owner").unwrap(),
            100,
            60,
        )
        .unwrap();

        let result = persist_sync_rejection(
            &unit,
            &queue,
            SyncRuntimeRejectionRequest {
                scope: &scope(),
                operation: &operation,
                code: SyncServerRejectionCode::InvalidEnvelope,
                lease: &lease,
                now: 110,
                rejected_at: 115,
            },
        );

        assert_eq!(result, Ok(()));
        assert!(*queue.rejection_called.lock().unwrap());
        assert_eq!(*committed.lock().unwrap(), 1);
    }

    #[test]
    fn does_not_acknowledge_a_server_payload_mismatch() {
        let committed = Arc::new(Mutex::new(0));
        let read_after_commit = Arc::new(Mutex::new(false));
        let unit = FakeUnitOfWork {
            committed: Arc::clone(&committed),
            fail_commit: false,
        };
        let queue = queue(Arc::clone(&committed), Arc::clone(&read_after_commit));
        let operation = queue.entries[0].operation().clone();
        let digest = SyncPayloadDigest::sha256(b"canonical-payload");
        let lease = SyncDeliveryLease::from_duration(
            SyncOperationId::parse("fifo-head").unwrap(),
            SyncDeliveryOwnerToken::parse("ack-owner").unwrap(),
            100,
            60,
        )
        .unwrap();

        assert_eq!(
            persist_sync_apply_outcome(
                &unit,
                &queue,
                SyncRuntimeApplyRequest {
                    scope: &scope(),
                    operation: &operation,
                    expected_digest: &digest,
                    outcome: &SyncApplyOutcome::PayloadMismatch,
                    lease: &lease,
                    now: 110,
                },
            ),
            Ok(SyncRuntimeApplyResult::PayloadMismatch)
        );
        assert!(!*queue.acknowledge_called.lock().unwrap());
        assert_eq!(*committed.lock().unwrap(), 0);
    }

    #[test]
    fn rejects_a_late_receipt_after_the_delivery_lease_expires() {
        let committed = Arc::new(Mutex::new(0));
        let read_after_commit = Arc::new(Mutex::new(false));
        let unit = FakeUnitOfWork {
            committed: Arc::clone(&committed),
            fail_commit: false,
        };
        let queue = queue(Arc::clone(&committed), Arc::clone(&read_after_commit));
        let operation = queue.entries[0].operation().clone();
        let digest = SyncPayloadDigest::sha256(b"canonical-payload");
        let receipt = SyncApplyReceipt::new(
            scope(),
            SyncOperationId::parse("fifo-head").unwrap(),
            digest,
            4,
            123,
        );
        let lease = SyncDeliveryLease::from_duration(
            SyncOperationId::parse("fifo-head").unwrap(),
            SyncDeliveryOwnerToken::parse("ack-owner").unwrap(),
            100,
            10,
        )
        .unwrap();

        assert_eq!(
            persist_sync_apply_outcome(
                &unit,
                &queue,
                SyncRuntimeApplyRequest {
                    scope: &scope(),
                    operation: &operation,
                    expected_digest: &digest,
                    outcome: &SyncApplyOutcome::Applied(receipt),
                    lease: &lease,
                    now: 110,
                },
            ),
            Err(SyncRuntimeApplyError::LeaseExpired)
        );
        assert!(!*queue.acknowledge_called.lock().unwrap());
        assert_eq!(*committed.lock().unwrap(), 0);
    }

    #[test]
    fn does_not_report_success_when_acknowledgement_commit_fails() {
        let committed = Arc::new(Mutex::new(0));
        let read_after_commit = Arc::new(Mutex::new(false));
        let unit = FakeUnitOfWork {
            committed: Arc::clone(&committed),
            fail_commit: true,
        };
        let queue = queue(Arc::clone(&committed), Arc::clone(&read_after_commit));
        let operation = queue.entries[0].operation().clone();
        let digest = SyncPayloadDigest::sha256(b"canonical-payload");
        let receipt = SyncApplyReceipt::new(
            scope(),
            SyncOperationId::parse("fifo-head").unwrap(),
            digest,
            4,
            123,
        );
        let lease = SyncDeliveryLease::from_duration(
            SyncOperationId::parse("fifo-head").unwrap(),
            SyncDeliveryOwnerToken::parse("ack-owner").unwrap(),
            100,
            60,
        )
        .unwrap();

        assert_eq!(
            persist_sync_apply_outcome(
                &unit,
                &queue,
                SyncRuntimeApplyRequest {
                    scope: &scope(),
                    operation: &operation,
                    expected_digest: &digest,
                    outcome: &SyncApplyOutcome::Applied(receipt),
                    lease: &lease,
                    now: 110,
                },
            ),
            Err(SyncRuntimeApplyError::Storage {
                stage: SyncRuntimeStorageStage::CommitAcknowledge,
                source: "commit failed",
            })
        );
        assert!(*queue.acknowledge_called.lock().unwrap());
        assert_eq!(*committed.lock().unwrap(), 0);
    }

    #[test]
    fn persists_a_matching_conflict_only_after_transaction_commit() {
        let committed = Arc::new(Mutex::new(0));
        let read_after_commit = Arc::new(Mutex::new(false));
        let unit = FakeUnitOfWork {
            committed: Arc::clone(&committed),
            fail_commit: false,
        };
        let queue = queue(Arc::clone(&committed), Arc::clone(&read_after_commit));
        let operation = queue.entries[0].operation().clone();
        let lease = SyncDeliveryLease::from_duration(
            SyncOperationId::parse("fifo-head").unwrap(),
            SyncDeliveryOwnerToken::parse("conflict-owner").unwrap(),
            100,
            60,
        )
        .unwrap();
        let conflict = SyncConflict::new(
            operation.id().clone(),
            cultureops_core::SyncConflictKind::ConcurrentModification,
        );

        let result = persist_sync_conflict(
            &unit,
            &queue,
            SyncRuntimeConflictRequest {
                scope: &scope(),
                operation: &operation,
                conflict: &conflict,
                lease: &lease,
                now: 110,
                conflicted_at: 111,
            },
        );

        assert_eq!(result, Ok(()));
        assert!(*queue.conflict_called.lock().unwrap());
        assert_eq!(*committed.lock().unwrap(), 1);
    }

    #[test]
    fn rejects_a_conflict_for_another_operation_without_mutating_the_queue() {
        let committed = Arc::new(Mutex::new(0));
        let read_after_commit = Arc::new(Mutex::new(false));
        let unit = FakeUnitOfWork {
            committed: Arc::clone(&committed),
            fail_commit: false,
        };
        let queue = queue(Arc::clone(&committed), Arc::clone(&read_after_commit));
        let operation = queue.entries[0].operation().clone();
        let lease = SyncDeliveryLease::from_duration(
            SyncOperationId::parse("fifo-head").unwrap(),
            SyncDeliveryOwnerToken::parse("conflict-owner").unwrap(),
            100,
            60,
        )
        .unwrap();
        let conflict = SyncConflict::new(
            SyncOperationId::parse("different-operation").unwrap(),
            cultureops_core::SyncConflictKind::ConcurrentModification,
        );

        assert_eq!(
            persist_sync_conflict(
                &unit,
                &queue,
                SyncRuntimeConflictRequest {
                    scope: &scope(),
                    operation: &operation,
                    conflict: &conflict,
                    lease: &lease,
                    now: 110,
                    conflicted_at: 111,
                },
            ),
            Err(SyncRuntimeConflictError::OperationMismatch)
        );
        assert!(!*queue.conflict_called.lock().unwrap());
        assert_eq!(*committed.lock().unwrap(), 0);
    }

    #[test]
    fn does_not_report_a_conflict_when_local_commit_fails() {
        let committed = Arc::new(Mutex::new(0));
        let read_after_commit = Arc::new(Mutex::new(false));
        let unit = FakeUnitOfWork {
            committed: Arc::clone(&committed),
            fail_commit: true,
        };
        let queue = queue(Arc::clone(&committed), Arc::clone(&read_after_commit));
        let operation = queue.entries[0].operation().clone();
        let lease = SyncDeliveryLease::from_duration(
            SyncOperationId::parse("fifo-head").unwrap(),
            SyncDeliveryOwnerToken::parse("conflict-owner").unwrap(),
            100,
            60,
        )
        .unwrap();
        let conflict = SyncConflict::new(
            operation.id().clone(),
            cultureops_core::SyncConflictKind::ConcurrentModification,
        );

        assert_eq!(
            persist_sync_conflict(
                &unit,
                &queue,
                SyncRuntimeConflictRequest {
                    scope: &scope(),
                    operation: &operation,
                    conflict: &conflict,
                    lease: &lease,
                    now: 110,
                    conflicted_at: 111,
                },
            ),
            Err(SyncRuntimeConflictError::Storage {
                stage: SyncRuntimeStorageStage::CommitConflict,
                source: "commit failed",
            })
        );
        assert!(*queue.conflict_called.lock().unwrap());
        assert_eq!(*committed.lock().unwrap(), 0);
    }

    #[test]
    fn inspection_commits_the_snapshot_transaction_before_returning_dispatch() {
        let committed = Arc::new(Mutex::new(0));
        let read_after_commit = Arc::new(Mutex::new(false));
        let unit = FakeUnitOfWork {
            committed: Arc::clone(&committed),
            fail_commit: false,
        };
        let queue = queue(Arc::clone(&committed), Arc::clone(&read_after_commit));
        let result = inspect_next_delivery(
            &unit,
            &queue,
            &scope(),
            16,
            100,
            &SyncRetryPolicy::new(5, 60).unwrap(),
            None,
        )
        .unwrap();

        assert_eq!(
            result,
            SyncDeliveryDecision::Dispatch(SyncOperationId::parse("fifo-head").unwrap())
        );
        assert!(
            !*read_after_commit.lock().unwrap(),
            "the read occurs inside the transaction"
        );
        assert!(
            *committed.lock().unwrap() > 0,
            "the read transaction is committed before dispatch is returned"
        );
    }

    #[test]
    fn claim_is_returned_only_after_the_queue_accepts_the_durable_claim() {
        let committed = Arc::new(Mutex::new(0));
        let read_after_commit = Arc::new(Mutex::new(false));
        let unit = FakeUnitOfWork {
            committed: Arc::clone(&committed),
            fail_commit: false,
        };
        let queue = queue(Arc::clone(&committed), read_after_commit);
        let claim_called = Arc::clone(&queue.claim_called);
        let result = claim_next_delivery(
            &unit,
            &queue,
            SyncRuntimeClaimRequest {
                scope: &scope(),
                read_limit: 16,
                now: 100,
                retry_policy: &SyncRetryPolicy::new(5, 60).unwrap(),
                server_minimum_delay_seconds: None,
                policy: &SyncRuntimePolicy::new(120, 60, 10).unwrap(),
                owner_token: SyncDeliveryOwnerToken::parse("runtime-owner").unwrap(),
                lease_duration_seconds: 90,
            },
        )
        .unwrap();

        assert!(*claim_called.lock().unwrap());
        assert_eq!(
            *committed.lock().unwrap(),
            2,
            "snapshot and claim transactions both commit"
        );
        match result {
            SyncRuntimeClaimOutcome::Claimed { operation, lease } => {
                assert_eq!(operation.id().as_str(), "fifo-head");
                assert_eq!(lease.operation_id().as_str(), "fifo-head");
                assert_eq!(lease.expires_at(), 190);
            }
            other => panic!("expected a committed claim, got {other:?}"),
        }
    }

    #[test]
    fn claim_unavailable_never_returns_an_operation_for_transport() {
        let committed = Arc::new(Mutex::new(0));
        let read_after_commit = Arc::new(Mutex::new(false));
        let unit = FakeUnitOfWork {
            committed: Arc::clone(&committed),
            fail_commit: false,
        };
        let mut queue = queue(Arc::clone(&committed), read_after_commit);
        queue.claim_allowed = false;
        let result = claim_next_delivery(
            &unit,
            &queue,
            SyncRuntimeClaimRequest {
                scope: &scope(),
                read_limit: 16,
                now: 100,
                retry_policy: &SyncRetryPolicy::new(5, 60).unwrap(),
                server_minimum_delay_seconds: None,
                policy: &SyncRuntimePolicy::new(120, 60, 10).unwrap(),
                owner_token: SyncDeliveryOwnerToken::parse("runtime-owner").unwrap(),
                lease_duration_seconds: 90,
            },
        )
        .unwrap();

        assert_eq!(result, SyncRuntimeClaimOutcome::ClaimUnavailable);
    }

    #[test]
    fn inspection_never_returns_dispatch_when_snapshot_commit_fails() {
        let committed = Arc::new(Mutex::new(0));
        let read_after_commit = Arc::new(Mutex::new(false));
        let unit = FakeUnitOfWork {
            committed,
            fail_commit: true,
        };
        let queue = queue(Arc::new(Mutex::new(0)), read_after_commit);
        let result = inspect_next_delivery(
            &unit,
            &queue,
            &scope(),
            16,
            100,
            &SyncRetryPolicy::new(5, 60).unwrap(),
            None,
        );

        assert!(matches!(
            result,
            Err(SyncRuntimeInspectionError::Storage {
                stage: SyncRuntimeStorageStage::CommitRead,
                source: "commit failed",
            })
        ));
    }

    #[test]
    fn ambiguous_claim_recovery_waits_for_the_durable_lease_from_a_fresh_snapshot() {
        let committed = Arc::new(Mutex::new(0));
        let read_after_commit = Arc::new(Mutex::new(false));
        let unit = FakeUnitOfWork {
            committed: Arc::clone(&committed),
            fail_commit: false,
        };
        let mut queue = queue(Arc::clone(&committed), Arc::clone(&read_after_commit));
        let operation = queue.entries[0].operation().clone();
        queue.entries[0] =
            SyncQueueEntry::new_with_delivery_lease(operation.clone(), 1, Some(100), Some(150))
                .unwrap();

        let result = recover_ambiguous_claim(
            &unit,
            &queue,
            SyncRuntimeClaimRecoveryRequest {
                scope: &scope(),
                operation_id: operation.id(),
                previous_attempt_count: 0,
                read_limit: 16,
                now: 120,
            },
        );

        assert_eq!(
            result,
            Ok(cultureops_core::SyncClaimRecoveryDecision::WaitUntil(150))
        );
        assert_eq!(*committed.lock().unwrap(), 1);
    }

    #[test]
    fn ambiguous_claim_recovery_reevaluates_only_when_attempt_count_is_unchanged() {
        let committed = Arc::new(Mutex::new(0));
        let read_after_commit = Arc::new(Mutex::new(false));
        let unit = FakeUnitOfWork {
            committed: Arc::clone(&committed),
            fail_commit: false,
        };
        let queue = queue(Arc::clone(&committed), Arc::clone(&read_after_commit));
        let operation = queue.entries[0].operation().clone();

        let result = recover_ambiguous_claim(
            &unit,
            &queue,
            SyncRuntimeClaimRecoveryRequest {
                scope: &scope(),
                operation_id: operation.id(),
                previous_attempt_count: 0,
                read_limit: 16,
                now: 120,
            },
        );

        assert_eq!(
            result,
            Ok(cultureops_core::SyncClaimRecoveryDecision::ReevaluateQueue)
        );
        assert_eq!(*committed.lock().unwrap(), 1);
    }

    #[test]
    fn ambiguous_claim_recovery_pauses_when_attempt_count_changed_without_a_lease() {
        let committed = Arc::new(Mutex::new(0));
        let read_after_commit = Arc::new(Mutex::new(false));
        let unit = FakeUnitOfWork {
            committed: Arc::clone(&committed),
            fail_commit: false,
        };
        let mut queue = queue(Arc::clone(&committed), Arc::clone(&read_after_commit));
        let operation = queue.entries[0].operation().clone();
        queue.entries[0] =
            SyncQueueEntry::new_with_delivery_lease(operation.clone(), 1, Some(100), None).unwrap();

        let result = recover_ambiguous_claim(
            &unit,
            &queue,
            SyncRuntimeClaimRecoveryRequest {
                scope: &scope(),
                operation_id: operation.id(),
                previous_attempt_count: 0,
                read_limit: 16,
                now: 120,
            },
        );

        assert_eq!(
            result,
            Ok(cultureops_core::SyncClaimRecoveryDecision::Pause)
        );
        assert_eq!(*committed.lock().unwrap(), 1);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builds_a_core_lease_only_after_runtime_window_validation() {
        use cultureops_core::{SyncDeliveryOwnerToken, SyncOperationId};

        let policy = SyncRuntimePolicy::new(120, 60, 10).unwrap();
        let lease = policy
            .create_delivery_lease(
                SyncOperationId::parse("runtime-op-1").unwrap(),
                SyncDeliveryOwnerToken::parse("owner-token-1").unwrap(),
                100,
                90,
            )
            .unwrap();

        assert_eq!(lease.expires_at(), 190);
        assert!(lease.is_live_at(189));
        assert!(!lease.is_live_at(190));
    }

    #[test]
    fn rejects_invalid_clock_values_when_building_a_core_lease() {
        use cultureops_core::{SyncDeliveryLeaseError, SyncDeliveryOwnerToken, SyncOperationId};

        let policy = SyncRuntimePolicy::new(120, 60, 10).unwrap();
        let result = policy.create_delivery_lease(
            SyncOperationId::parse("runtime-op-2").unwrap(),
            SyncDeliveryOwnerToken::parse("owner-token-2").unwrap(),
            -1,
            90,
        );

        assert_eq!(
            result,
            Err(SyncRuntimeLeaseError::Lease(
                SyncDeliveryLeaseError::InvalidExpiration
            ))
        );
    }

    #[test]
    fn accepts_a_lease_with_timeout_and_safety_margin_inside_its_window() {
        let policy = SyncRuntimePolicy::new(120, 60, 10).unwrap();

        assert_eq!(policy.validate_lease_duration(90), Ok(()));
    }

    #[test]
    fn rejects_a_lease_that_cannot_cover_request_and_safety_margin() {
        let policy = SyncRuntimePolicy::new(120, 60, 10).unwrap();

        assert_eq!(
            policy.validate_lease_duration(70),
            Err(SyncRuntimePolicyError::InsufficientLeaseWindow)
        );
    }

    #[test]
    fn rejects_a_lease_longer_than_the_configured_maximum() {
        let policy = SyncRuntimePolicy::new(120, 60, 10).unwrap();

        assert_eq!(
            policy.validate_lease_duration(121),
            Err(SyncRuntimePolicyError::LeaseExceedsMaximum)
        );
    }

    #[test]
    fn rejects_non_positive_lease_durations() {
        let policy = SyncRuntimePolicy::new(120, 60, 10).unwrap();

        assert_eq!(
            policy.validate_lease_duration(0),
            Err(SyncRuntimePolicyError::InvalidLeaseDuration)
        );
        assert_eq!(
            policy.validate_lease_duration(-1),
            Err(SyncRuntimePolicyError::InvalidLeaseDuration)
        );
    }

    #[test]
    fn rejects_invalid_runtime_policy_configuration() {
        assert_eq!(
            SyncRuntimePolicy::new(0, 60, 10),
            Err(SyncRuntimePolicyError::InvalidMaximumLease)
        );
        assert_eq!(
            SyncRuntimePolicy::new(120, 0, 10),
            Err(SyncRuntimePolicyError::InvalidRequestTimeout)
        );
        assert_eq!(
            SyncRuntimePolicy::new(120, 60, -1),
            Err(SyncRuntimePolicyError::InvalidSafetyMargin)
        );
    }

    #[test]
    fn rejects_a_policy_whose_request_window_consumes_the_maximum_lease() {
        assert_eq!(
            SyncRuntimePolicy::new(70, 60, 10),
            Err(SyncRuntimePolicyError::InvalidPolicyWindow)
        );
    }

    #[test]
    fn rejects_request_window_arithmetic_overflow() {
        assert_eq!(
            SyncRuntimePolicy::new(i64::MAX, i64::MAX, 1),
            Err(SyncRuntimePolicyError::PolicyWindowOverflow)
        );
    }

    #[test]
    fn runtime_claims_a_typed_measurement_without_string_conversion() {
        use cultureops_core::{ApplicationContext, OrganizationId, RequestId, UserId};
        use cultureops_laboratory::{
            MeasurementRecord, MeasurementSubject, MeasurementSubjectKind,
        };
        use cultureops_storage_sqlite::{SqliteLaboratoryMeasurementSyncQueue, SqliteLocalStore};
        use std::sync::atomic::{AtomicU64, Ordering};

        static NEXT_DATABASE: AtomicU64 = AtomicU64::new(0);
        let path = std::env::temp_dir().join(format!(
            "cultureops-runtime-typed-claim-{}-{}.sqlite",
            std::process::id(),
            NEXT_DATABASE.fetch_add(1, Ordering::Relaxed)
        ));
        let store = SqliteLocalStore::open(&path).unwrap();
        let context = ApplicationContext::new(
            UserId::parse("runtime-typed-user").unwrap(),
            OrganizationId::parse("runtime-typed-org").unwrap(),
            RequestId::parse("runtime-typed-request").unwrap(),
        );
        let partition = LocalStorageScope::from_context(&context);
        let measurement = MeasurementRecord::new(
            "runtime-typed-measurement",
            MeasurementSubject::from_versioned(
                MeasurementSubjectKind::Culture,
                "runtime-typed-culture",
                2,
            )
            .unwrap(),
            "temperature",
            24.5,
            "celsius",
            1_800_000_000,
            Some("probe".to_owned()),
            Some("sensor-runtime-typed".to_owned()),
        )
        .unwrap();
        let operation = cultureops_core::measurement_sync_operation_v2(
            SyncOperationId::parse("runtime-typed-operation").unwrap(),
            partition.clone(),
            measurement.clone(),
        )
        .unwrap();
        let queue = SqliteLaboratoryMeasurementSyncQueue::new(&store);
        let mut enqueue = store.begin_local(&partition).unwrap();
        queue.enqueue(&mut enqueue, &partition, operation).unwrap();
        enqueue.commit().unwrap();

        let retry_policy = SyncRetryPolicy::new(5, 60).unwrap();
        let policy = SyncRuntimePolicy::new(120, 60, 10).unwrap();
        let outcome = claim_next_delivery(
            &store,
            &queue,
            SyncRuntimeClaimRequest {
                scope: &partition,
                read_limit: 10,
                now: 1_800_000_010,
                retry_policy: &retry_policy,
                server_minimum_delay_seconds: None,
                policy: &policy,
                owner_token: SyncDeliveryOwnerToken::parse("runtime-typed-owner").unwrap(),
                lease_duration_seconds: 90,
            },
        )
        .unwrap();

        match outcome {
            SyncRuntimeClaimOutcome::Claimed { operation, .. } => {
                assert_eq!(operation.payload(), &measurement);
                assert_eq!(
                    operation.payload_metadata().unwrap().canonicalization(),
                    cultureops_core::MEASUREMENT_CANONICALIZATION_V2
                );
                assert_eq!(
                    operation.payload().subject().reference().contract_version(),
                    2
                );
                assert!(operation
                    .payload_metadata()
                    .unwrap()
                    .canonical_bytes_verified());
            }
            other => panic!("expected a typed measurement claim, got {other:?}"),
        }

        drop(store);
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn retryable_worker_response_persists_deadline_and_prevents_early_redispatch() {
        use cultureops_core::{
            ApplicationContext, OrganizationId, RequestId, SyncApplyRequest,
            SyncCapabilityDocument, SyncDigestCapability, SyncPayloadSchemaCapability,
            SyncProtocolVersion, SyncServerResponse, SyncServerRetryableFailure,
            SyncServerTransientCode, SyncTransportEnvelope, UserId,
        };
        use cultureops_laboratory::{
            MeasurementRecord, MeasurementSubject, MeasurementSubjectKind,
        };
        use cultureops_storage_sqlite::{SqliteLaboratoryMeasurementSyncQueue, SqliteLocalStore};
        use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};

        struct RetryTransport {
            calls: AtomicUsize,
        }

        impl SyncTransportPort for RetryTransport {
            type Error = &'static str;

            async fn send(
                &self,
                _envelope: &SyncTransportEnvelope,
            ) -> Result<SyncServerResponse, Self::Error> {
                self.calls.fetch_add(1, Ordering::SeqCst);
                Ok(SyncServerResponse::RetryableFailure(
                    SyncServerRetryableFailure::new(
                        SyncServerTransientCode::TemporarilyUnavailable,
                        Some(60),
                        None,
                    )
                    .unwrap(),
                ))
            }
        }

        static NEXT_DATABASE: AtomicU64 = AtomicU64::new(0);
        let path = std::env::temp_dir().join(format!(
            "cultureops-runtime-retry-e2e-{}-{}.sqlite",
            std::process::id(),
            NEXT_DATABASE.fetch_add(1, Ordering::Relaxed)
        ));
        let store = SqliteLocalStore::open(&path).unwrap();
        let context = ApplicationContext::new(
            UserId::parse("runtime-retry-user").unwrap(),
            OrganizationId::parse("runtime-retry-org").unwrap(),
            RequestId::parse("runtime-retry-request").unwrap(),
        );
        let partition = LocalStorageScope::from_context(&context);
        let measurement = MeasurementRecord::new(
            "runtime-retry-measurement",
            MeasurementSubject::from_versioned(
                MeasurementSubjectKind::Culture,
                "runtime-retry-culture",
                2,
            )
            .unwrap(),
            "temperature",
            24.5,
            "celsius",
            1_800_000_000,
            Some("probe".to_owned()),
            Some("sensor-runtime-retry".to_owned()),
        )
        .unwrap();
        let operation = cultureops_core::measurement_sync_operation_v2(
            SyncOperationId::parse("runtime-retry-operation").unwrap(),
            partition.clone(),
            measurement,
        )
        .unwrap();
        let digest = *operation.payload_metadata().unwrap().digest();
        let queue = SqliteLaboratoryMeasurementSyncQueue::new(&store);
        let mut enqueue = store.begin_local(&partition).unwrap();
        queue.enqueue(&mut enqueue, &partition, operation).unwrap();
        enqueue.commit().unwrap();

        let capabilities = SyncCapabilityDocument::new(
            1,
            vec![1],
            vec![SyncPayloadSchemaCapability::new("measurement", vec![2]).unwrap()],
            false,
            1,
            4096,
            2048,
            vec![SyncDigestCapability::new("sha256", "bal-measurement-bin-v2").unwrap()],
            vec!["per-item-results".into()],
        )
        .unwrap();
        let retry_policy = SyncRetryPolicy::new(5, 60).unwrap();
        let runtime_policy = SyncRuntimePolicy::new(120, 60, 10).unwrap();
        let transport = RetryTransport {
            calls: AtomicUsize::new(0),
        };
        let mut clock_values = [1_800_000_011, 1_800_000_021].into_iter();

        let first = crate::test_block_on(run_one_sync_worker_invocation(
            &store,
            &queue,
            &transport,
            SyncRuntimeWorkerRequest {
                claim: SyncRuntimeTokenClaimRequest {
                    scope: &partition,
                    read_limit: 10,
                    now: 1_800_000_010,
                    retry_policy: &retry_policy,
                    server_minimum_delay_seconds: None,
                    policy: &runtime_policy,
                    lease_duration_seconds: 90,
                },
                capabilities: &capabilities,
            },
            || Ok::<_, &'static str>(SyncDeliveryOwnerToken::parse("runtime-retry-owner").unwrap()),
            |claimed_operation| {
                let request =
                    SyncApplyRequest::new(context.clone(), claimed_operation.clone(), digest)
                        .unwrap();
                let envelope = SyncTransportEnvelope::from_apply_request(
                    request,
                    SyncProtocolVersion::CURRENT,
                    2,
                    None,
                )
                .unwrap();
                Ok::<_, &'static str>(SyncRuntimePreparedEnvelope {
                    expected_digest: digest,
                    envelope,
                })
            },
            || clock_values.next().unwrap(),
        ))
        .unwrap();

        assert_eq!(
            first,
            SyncRuntimeWorkerOutcome::Delivered(SyncRuntimeApplyResult::RetryableFailure {
                code: SyncServerTransientCode::TemporarilyUnavailable,
                retry_after_seconds: Some(60),
            })
        );
        assert_eq!(transport.calls.load(Ordering::SeqCst), 1);

        let mut verify = store.begin_local(&partition).unwrap();
        let entries = queue.pending_entries(&mut verify, &partition, 1).unwrap();
        assert_eq!(entries[0].last_attempt_at(), Some(1_800_000_021));
        assert_eq!(entries[0].server_retry_not_before(), Some(1_800_000_081));
        assert_eq!(entries[0].delivery_lease_expires_at(), None);
        verify.commit().unwrap();

        let second = crate::test_block_on(run_one_sync_worker_invocation(
            &store,
            &queue,
            &transport,
            SyncRuntimeWorkerRequest {
                claim: SyncRuntimeTokenClaimRequest {
                    scope: &partition,
                    read_limit: 10,
                    now: 1_800_000_080,
                    retry_policy: &retry_policy,
                    server_minimum_delay_seconds: None,
                    policy: &runtime_policy,
                    lease_duration_seconds: 90,
                },
                capabilities: &capabilities,
            },
            || -> Result<SyncDeliveryOwnerToken, &'static str> {
                panic!("a deferred FIFO head must not request a new owner token")
            },
            |_| -> Result<_, &'static str> {
                panic!("a deferred FIFO head must not build another envelope")
            },
            || 1_800_000_080,
        ))
        .unwrap();

        assert_eq!(second, SyncRuntimeWorkerOutcome::WaitUntil(1_800_000_081));
        assert_eq!(transport.calls.load(Ordering::SeqCst), 1);

        drop(store);
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn typed_measurement_is_transported_and_acknowledged_with_its_pinned_binary_payload() {
        use cultureops_core::{
            ApplicationContext, OrganizationId, RequestId, SyncApplyReceipt, SyncApplyRequest,
            SyncCapabilityDocument, SyncDigestCapability, SyncOperationPhaseKind,
            SyncPayloadSchemaCapability, SyncProtocolVersion, SyncServerResponse,
            SyncTransportEnvelope, UserId,
        };
        use cultureops_laboratory::{
            MeasurementRecord, MeasurementSubject, MeasurementSubjectKind,
        };
        use cultureops_storage_sqlite::{SqliteLaboratoryMeasurementSyncQueue, SqliteLocalStore};
        use std::sync::atomic::{AtomicU64, Ordering};

        struct AcceptMeasurement {
            scope: LocalStorageScope,
            sent_bytes: std::sync::Arc<std::sync::Mutex<Vec<u8>>>,
        }

        impl SyncTransportPort for AcceptMeasurement {
            type Error = &'static str;

            async fn send(
                &self,
                envelope: &SyncTransportEnvelope,
            ) -> Result<SyncServerResponse, Self::Error> {
                *self.sent_bytes.lock().unwrap() = envelope.canonical_payload_bytes().to_vec();
                Ok(SyncServerResponse::Applied(SyncApplyReceipt::new(
                    self.scope.clone(),
                    envelope.operation_id().clone(),
                    *envelope.payload_digest(),
                    7,
                    1_800_000_020,
                )))
            }
        }

        static NEXT_DATABASE: AtomicU64 = AtomicU64::new(0);
        let path = std::env::temp_dir().join(format!(
            "cultureops-runtime-typed-e2e-{}-{}.sqlite",
            std::process::id(),
            NEXT_DATABASE.fetch_add(1, Ordering::Relaxed)
        ));
        let store = SqliteLocalStore::open(&path).unwrap();
        let context = ApplicationContext::new(
            UserId::parse("runtime-e2e-user").unwrap(),
            OrganizationId::parse("runtime-e2e-org").unwrap(),
            RequestId::parse("runtime-e2e-request").unwrap(),
        );
        let partition = LocalStorageScope::from_context(&context);
        let measurement = MeasurementRecord::new(
            "runtime-e2e-measurement",
            MeasurementSubject::from_versioned(
                MeasurementSubjectKind::Culture,
                "runtime-e2e-culture",
                2,
            )
            .unwrap(),
            "temperature",
            24.5,
            "celsius",
            1_800_000_000,
            Some("probe".to_owned()),
            Some("sensor-runtime-e2e".to_owned()),
        )
        .unwrap();
        let operation = cultureops_core::measurement_sync_operation_v2(
            SyncOperationId::parse("runtime-e2e-operation").unwrap(),
            partition.clone(),
            measurement.clone(),
        )
        .unwrap();
        assert_eq!(
            operation.payload_metadata().unwrap().canonicalization(),
            cultureops_core::MEASUREMENT_CANONICALIZATION_V2
        );
        let expected_bytes = operation
            .payload_metadata()
            .unwrap()
            .canonical_payload_bytes()
            .unwrap()
            .to_vec();
        let expected_digest = *operation.payload_metadata().unwrap().digest();

        let queue = SqliteLaboratoryMeasurementSyncQueue::new(&store);
        let mut enqueue = store.begin_local(&partition).unwrap();
        queue.enqueue(&mut enqueue, &partition, operation).unwrap();
        enqueue.commit().unwrap();

        let retry_policy = SyncRetryPolicy::new(5, 60).unwrap();
        let policy = SyncRuntimePolicy::new(120, 60, 10).unwrap();
        let sent_bytes = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
        let transport = AcceptMeasurement {
            scope: partition.clone(),
            sent_bytes: std::sync::Arc::clone(&sent_bytes),
        };

        let capabilities = SyncCapabilityDocument::new(
            1,
            vec![1],
            vec![SyncPayloadSchemaCapability::new("measurement", vec![2]).unwrap()],
            false,
            1,
            4096,
            2048,
            vec![SyncDigestCapability::new("sha256", "bal-measurement-bin-v2").unwrap()],
            vec!["per-item-results".into()],
        )
        .unwrap();
        let mut clock_values = [1_800_000_011, 1_800_000_021].into_iter();
        let result = crate::test_block_on(run_one_sync_worker_invocation(
            &store,
            &queue,
            &transport,
            SyncRuntimeWorkerRequest {
                claim: SyncRuntimeTokenClaimRequest {
                    scope: &partition,
                    read_limit: 10,
                    now: 1_800_000_010,
                    retry_policy: &retry_policy,
                    server_minimum_delay_seconds: None,
                    policy: &policy,
                    lease_duration_seconds: 90,
                },
                capabilities: &capabilities,
            },
            || Ok::<_, &'static str>(SyncDeliveryOwnerToken::parse("runtime-e2e-owner").unwrap()),
            |claimed_operation| {
                let request = SyncApplyRequest::new(
                    context.clone(),
                    claimed_operation.clone(),
                    expected_digest,
                )
                .unwrap();
                let envelope = SyncTransportEnvelope::from_apply_request(
                    request,
                    SyncProtocolVersion::CURRENT,
                    2,
                    None,
                )
                .unwrap();
                Ok::<_, &'static str>(SyncRuntimePreparedEnvelope {
                    expected_digest,
                    envelope,
                })
            },
            || clock_values.next().unwrap(),
        ))
        .unwrap();

        assert_eq!(
            result,
            SyncRuntimeWorkerOutcome::Delivered(SyncRuntimeApplyResult::Accepted {
                acknowledged_at: 1_800_000_020,
                server_revision: 7,
            })
        );
        assert_eq!(*sent_bytes.lock().unwrap(), expected_bytes);

        let mut verify = store.begin_local(&partition).unwrap();
        assert_eq!(
            store
                .sync_operation_phase(
                    &mut verify,
                    &partition,
                    &SyncOperationId::parse("runtime-e2e-operation").unwrap(),
                )
                .unwrap(),
            Some(SyncOperationPhaseKind::Acknowledged),
        );
        assert!(queue
            .pending(&mut verify, &partition, 10)
            .unwrap()
            .is_empty());
        verify.commit().unwrap();

        drop(store);
        let _ = std::fs::remove_file(path);
    }
}

#[cfg(test)]
mod receipt_validation_tests {
    use super::*;
    use cultureops_core::{
        ApplicationContext, LocalStorageScope, OrganizationId, RequestId, SyncApplyOutcome,
        SyncApplyReceipt, SyncOperation, SyncOperationId, SyncPayloadDigest, UserId,
    };

    fn scope(user: &str, organization: &str) -> LocalStorageScope {
        let context = ApplicationContext::new(
            UserId::parse(user).unwrap(),
            OrganizationId::parse(organization).unwrap(),
            RequestId::parse("receipt-validation-request").unwrap(),
        );
        LocalStorageScope::from_context(&context)
    }

    fn operation() -> SyncOperation<String> {
        SyncOperation::new(
            SyncOperationId::parse("receipt-validation-operation").unwrap(),
            scope("receipt-user", "receipt-org"),
            "payload".to_owned(),
        )
    }

    fn digest() -> SyncPayloadDigest {
        SyncPayloadDigest::sha256(b"canonical-payload")
    }

    fn receipt(
        receipt_scope: LocalStorageScope,
        operation_id: &str,
        receipt_digest: SyncPayloadDigest,
        acknowledged_at: i64,
    ) -> SyncApplyReceipt {
        SyncApplyReceipt::new(
            receipt_scope,
            SyncOperationId::parse(operation_id).unwrap(),
            receipt_digest,
            7,
            acknowledged_at,
        )
    }

    #[test]
    fn accepts_applied_receipt_only_when_scope_operation_and_digest_match() {
        let operation = operation();
        let outcome = SyncApplyOutcome::Applied(receipt(
            operation.scope().clone(),
            operation.id().as_str().to_owned().as_str(),
            digest(),
            123,
        ));

        assert_eq!(
            validate_sync_apply_outcome(&operation, &digest(), &outcome),
            Ok(SyncRuntimeApplyResult::Accepted {
                acknowledged_at: 123,
                server_revision: 7,
            })
        );
    }

    #[test]
    fn rejects_receipt_from_another_user_or_organization_scope() {
        let operation = operation();
        let outcome = SyncApplyOutcome::Applied(receipt(
            scope("other-user", "receipt-org"),
            "receipt-validation-operation",
            digest(),
            123,
        ));

        assert_eq!(
            validate_sync_apply_outcome(&operation, &digest(), &outcome),
            Err(SyncRuntimeReceiptValidationError::ScopeMismatch)
        );
    }

    #[test]
    fn rejects_receipt_for_another_operation() {
        let operation = operation();
        let outcome = SyncApplyOutcome::Applied(receipt(
            operation.scope().clone(),
            "different-operation",
            digest(),
            123,
        ));

        assert_eq!(
            validate_sync_apply_outcome(&operation, &digest(), &outcome),
            Err(SyncRuntimeReceiptValidationError::OperationMismatch)
        );
    }

    #[test]
    fn rejects_receipt_with_a_different_payload_digest() {
        let operation = operation();
        let outcome = SyncApplyOutcome::AlreadyApplied(receipt(
            operation.scope().clone(),
            "receipt-validation-operation",
            SyncPayloadDigest::sha256(b"different-payload"),
            123,
        ));

        assert_eq!(
            validate_sync_apply_outcome(&operation, &digest(), &outcome),
            Err(SyncRuntimeReceiptValidationError::PayloadDigestMismatch)
        );
    }

    #[test]
    fn rejects_receipt_with_a_zero_server_revision() {
        let operation = operation();
        let outcome = SyncApplyOutcome::Applied(SyncApplyReceipt::new(
            operation.scope().clone(),
            operation.id().clone(),
            digest(),
            0,
            123,
        ));

        assert_eq!(
            validate_sync_apply_outcome(&operation, &digest(), &outcome),
            Err(SyncRuntimeReceiptValidationError::InvalidServerRevision)
        );
    }

    #[test]
    fn rejects_receipt_with_a_negative_acknowledgement_timestamp() {
        let operation = operation();
        let outcome = SyncApplyOutcome::Applied(receipt(
            operation.scope().clone(),
            "receipt-validation-operation",
            digest(),
            -1,
        ));

        assert_eq!(
            validate_sync_apply_outcome(&operation, &digest(), &outcome),
            Err(SyncRuntimeReceiptValidationError::InvalidAcknowledgementTimestamp)
        );
    }

    #[test]
    fn preserves_payload_mismatch_as_a_non_acknowledging_server_rejection() {
        let operation = operation();

        assert_eq!(
            validate_sync_apply_outcome(&operation, &digest(), &SyncApplyOutcome::PayloadMismatch),
            Ok(SyncRuntimeApplyResult::PayloadMismatch)
        );
    }
}

#[cfg(test)]
mod transport_port_tests {
    use super::*;
    use cultureops_core::{
        ApplicationContext, OrganizationId, RequestId, SyncApplyReceipt, SyncCapabilityDocument,
        SyncDigestCapability, SyncOperationId, SyncPayloadDigest, SyncPayloadMetadata,
        SyncPayloadSchemaCapability, SyncProtocolVersion, SyncServerResponse,
        SyncTransportEnvelope, UserId,
    };
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::sync::Arc;

    struct FakeTransport {
        calls: AtomicUsize,
        outcome: SyncServerResponse,
    }

    impl SyncTransportPort for FakeTransport {
        type Error = &'static str;

        async fn send(
            &self,
            _envelope: &SyncTransportEnvelope,
        ) -> Result<SyncServerResponse, Self::Error> {
            self.calls.fetch_add(1, Ordering::SeqCst);
            Ok(self.outcome.clone())
        }
    }

    fn fixture() -> (
        LocalStorageScope,
        SyncOperation<String>,
        SyncPayloadDigest,
        SyncTransportEnvelope,
        SyncDeliveryLease,
        SyncCapabilityDocument,
    ) {
        let context = ApplicationContext::new(
            UserId::parse("transport-user").unwrap(),
            OrganizationId::parse("transport-org").unwrap(),
            RequestId::parse("transport-request").unwrap(),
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
        let operation = SyncOperation::new_versioned(
            SyncOperationId::parse("transport-op-1").unwrap(),
            scope.clone(),
            String::from_utf8(bytes.to_vec()).unwrap(),
            metadata,
        );
        let apply_request =
            cultureops_core::SyncApplyRequest::new(context, operation.clone(), digest).unwrap();
        let envelope = SyncTransportEnvelope::from_apply_request(
            apply_request,
            SyncProtocolVersion::CURRENT,
            1,
            None,
        )
        .unwrap();
        let lease = SyncDeliveryLease::from_duration(
            operation.id().clone(),
            SyncDeliveryOwnerToken::parse("transport-owner").unwrap(),
            100,
            90,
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
        (scope, operation, digest, envelope, lease, capabilities)
    }

    #[test]
    fn refuses_unadvertised_envelope_without_calling_transport() {
        let (scope, operation, digest, envelope, lease, _) = fixture();
        let transport = FakeTransport {
            calls: AtomicUsize::new(0),
            outcome: SyncServerResponse::Rejected(cultureops_core::SyncServerRejected::new(
                cultureops_core::SyncServerRejectionCode::InvalidEnvelope,
                None,
            )),
        };
        let unsupported = SyncCapabilityDocument::new(
            1,
            vec![1],
            vec![SyncPayloadSchemaCapability::new("measurement", vec![2]).unwrap()],
            false,
            1,
            1024,
            128,
            vec![SyncDigestCapability::new("sha256", "measurement-utf8-v1").unwrap()],
            vec!["per-item-results".into()],
        )
        .unwrap();

        let result = crate::test_block_on(send_validated_envelope(
            &transport,
            &scope,
            &operation,
            &digest,
            &envelope,
            &lease,
            110,
            &unsupported,
        ));

        assert!(matches!(
            result,
            Err(SyncRuntimeTransportError::EnvelopeValidation(
                cultureops_core::SyncTransportEnvelopeValidationError::Capability(
                    cultureops_core::SyncTransportEnvelopeCapabilityError::UnsupportedPayloadSchema
                )
            ))
        ));
        assert_eq!(transport.calls.load(Ordering::SeqCst), 0);
    }

    #[test]
    fn clocked_transport_samples_dispatch_time_after_validation_and_before_send() {
        struct ClockObservingTransport {
            calls: AtomicUsize,
            clock_reads: Arc<AtomicUsize>,
        }

        impl SyncTransportPort for ClockObservingTransport {
            type Error = &'static str;

            async fn send(
                &self,
                _envelope: &SyncTransportEnvelope,
            ) -> Result<SyncServerResponse, Self::Error> {
                assert_eq!(self.clock_reads.load(Ordering::SeqCst), 1);
                self.calls.fetch_add(1, Ordering::SeqCst);
                Ok(SyncServerResponse::Rejected(
                    cultureops_core::SyncServerRejected::new(
                        cultureops_core::SyncServerRejectionCode::InvalidEnvelope,
                        None,
                    ),
                ))
            }
        }

        let (scope, operation, digest, envelope, lease, capabilities) = fixture();
        let clock_reads = Arc::new(AtomicUsize::new(0));
        let transport = ClockObservingTransport {
            calls: AtomicUsize::new(0),
            clock_reads: Arc::clone(&clock_reads),
        };

        let result = crate::test_block_on(send_validated_envelope_with_clock(
            &transport,
            SyncRuntimeClockDispatchRequest {
                scope: &scope,
                operation: &operation,
                expected_digest: &digest,
                envelope: &envelope,
                lease: &lease,
                capabilities: &capabilities,
            },
            || {
                clock_reads.fetch_add(1, Ordering::SeqCst);
                110
            },
        ));

        assert!(matches!(result, Ok(SyncServerResponse::Rejected(_))));
        assert_eq!(clock_reads.load(Ordering::SeqCst), 1);
        assert_eq!(transport.calls.load(Ordering::SeqCst), 1);
    }

    #[test]
    fn sends_only_after_envelope_capability_and_lease_validation() {
        let (scope, operation, digest, envelope, lease, capabilities) = fixture();
        let receipt = SyncApplyReceipt::new(scope.clone(), operation.id().clone(), digest, 7, 110);
        let transport = FakeTransport {
            calls: AtomicUsize::new(0),
            outcome: SyncServerResponse::Applied(receipt),
        };

        let result = crate::test_block_on(send_validated_envelope(
            &transport,
            &scope,
            &operation,
            &digest,
            &envelope,
            &lease,
            110,
            &capabilities,
        ));

        assert!(matches!(result, Ok(SyncServerResponse::Applied(_))));
        assert_eq!(transport.calls.load(Ordering::SeqCst), 1);
    }
}
