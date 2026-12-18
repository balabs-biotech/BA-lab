//! Offline synchronization contracts shared by every runtime adapter.
//!
//! The core describes stable operation identity and outcomes. Storage and
//! transport adapters implement delivery, persistence and retry mechanics.

use crate::{ApplicationContext, ApplicationTransaction, LocalStorageScope};
use sha2::{Digest, Sha256};
use std::fmt;

/// Stable idempotency key for one logical local change.
#[derive(Clone, Debug, Eq, Hash, PartialEq)]
pub struct SyncOperationId(String);

impl SyncOperationId {
    pub fn parse(value: impl Into<String>) -> Result<Self, crate::DomainError> {
        let value = value.into();
        if value.trim().is_empty() {
            return Err(crate::DomainError::InvalidIdentifier);
        }
        Ok(Self(value))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for SyncOperationId {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.0)
    }
}

/// A locally committed change waiting for shared-backend acknowledgement.
///
/// The operation ID must be generated once when the local change is created
/// and retained unchanged across every retry.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct SyncOperation<Payload> {
    id: SyncOperationId,
    scope: LocalStorageScope,
    payload: Payload,
    payload_metadata: Option<SyncPayloadMetadata>,
}

impl<Payload> SyncOperation<Payload> {
    pub fn new(id: SyncOperationId, scope: LocalStorageScope, payload: Payload) -> Self {
        Self {
            id,
            scope,
            payload,
            payload_metadata: None,
        }
    }

    /// Creates a versioned operation and calculates SHA-256 from caller-produced
    /// canonical bytes in the same construction step.
    ///
    /// The caller must obtain canonical_payload_bytes by applying the
    /// canonicalization identified by canonicalization to this exact payload
    /// and schema version. The core hashes those bytes but deliberately does
    /// not invent a serializer for arbitrary payload types.
    pub fn new_versioned_from_canonical_bytes(
        id: SyncOperationId,
        scope: LocalStorageScope,
        payload: Payload,
        payload_kind: impl Into<String>,
        schema_version: u16,
        canonicalization: impl Into<String>,
        canonical_payload_bytes: &[u8],
    ) -> Result<Self, SyncPayloadMetadataError> {
        let payload_metadata = SyncPayloadMetadata::from_canonical_bytes(
            payload_kind,
            schema_version,
            "sha256",
            canonicalization,
            canonical_payload_bytes,
        )?;
        Ok(Self {
            id,
            scope,
            payload,
            payload_metadata: Some(payload_metadata),
        })
    }

    /// Creates an operation with schema and digest identity pinned at enqueue time.
    /// Legacy operations remain explicitly unversioned.
    pub fn new_versioned(
        id: SyncOperationId,
        scope: LocalStorageScope,
        payload: Payload,
        payload_metadata: SyncPayloadMetadata,
    ) -> Self {
        Self {
            id,
            scope,
            payload,
            payload_metadata: Some(payload_metadata),
        }
    }

    pub fn id(&self) -> &SyncOperationId {
        &self.id
    }

    pub fn scope(&self) -> &LocalStorageScope {
        &self.scope
    }

    pub fn payload(&self) -> &Payload {
        &self.payload
    }

    /// Returns immutable schema/digest metadata. None identifies a legacy operation.
    pub fn payload_metadata(&self) -> Option<&SyncPayloadMetadata> {
        self.payload_metadata.as_ref()
    }
}

/// A pending outbox operation together with its durable retry metadata.
///
/// This is a recovery snapshot, not a mutable lifecycle. Runtime schedulers use
/// the attempt count, timestamp and optional persisted lease expiry to reconstruct
/// when the FIFO head may next be claimed after process restart. Owner tokens are
/// intentionally excluded from snapshots.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct SyncQueueEntry<Payload> {
    operation: SyncOperation<Payload>,
    attempt_count: u32,
    last_attempt_at: Option<i64>,
    delivery_lease_expires_at: Option<i64>,
    server_retry_not_before: Option<i64>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum SyncQueueEntryError {
    InvalidAttemptMetadata,
    InvalidDeliveryLeaseMetadata,
    InvalidRetryDeadlineMetadata,
    InvalidCurrentTimestamp,
    RetryDeadlineOverflow,
    ScopeMismatch,
}

impl<Payload> SyncQueueEntry<Payload> {
    pub fn new(
        operation: SyncOperation<Payload>,
        attempt_count: u32,
        last_attempt_at: Option<i64>,
    ) -> Result<Self, SyncQueueEntryError> {
        Self::new_with_delivery_lease(operation, attempt_count, last_attempt_at, None)
    }

    /// Constructs a recovery snapshot including a persisted lease expiry.
    /// The owner token is deliberately not exposed through queue snapshots.
    pub fn new_with_delivery_lease(
        operation: SyncOperation<Payload>,
        attempt_count: u32,
        last_attempt_at: Option<i64>,
        delivery_lease_expires_at: Option<i64>,
    ) -> Result<Self, SyncQueueEntryError> {
        Self::new_with_retry_deadline(
            operation,
            attempt_count,
            last_attempt_at,
            delivery_lease_expires_at,
            None,
        )
    }

    /// Constructs a recovery snapshot including a durable absolute server retry deadline.
    pub fn new_with_retry_deadline(
        operation: SyncOperation<Payload>,
        attempt_count: u32,
        last_attempt_at: Option<i64>,
        delivery_lease_expires_at: Option<i64>,
        server_retry_not_before: Option<i64>,
    ) -> Result<Self, SyncQueueEntryError> {
        let metadata_is_consistent = match (attempt_count, last_attempt_at) {
            (0, None) => true,
            (0, Some(_)) | (_, None) => false,
            (_, Some(timestamp)) => timestamp >= 0,
        };
        if !metadata_is_consistent {
            return Err(SyncQueueEntryError::InvalidAttemptMetadata);
        }
        if matches!(delivery_lease_expires_at, Some(expires_at) if expires_at < 0) {
            return Err(SyncQueueEntryError::InvalidDeliveryLeaseMetadata);
        }
        if matches!(server_retry_not_before, Some(deadline) if deadline < 0)
            || (server_retry_not_before.is_some() && last_attempt_at.is_none())
        {
            return Err(SyncQueueEntryError::InvalidRetryDeadlineMetadata);
        }
        Ok(Self {
            operation,
            attempt_count,
            last_attempt_at,
            delivery_lease_expires_at,
            server_retry_not_before,
        })
    }

    pub fn operation(&self) -> &SyncOperation<Payload> {
        &self.operation
    }

    pub fn attempt_count(&self) -> u32 {
        self.attempt_count
    }

    pub fn last_attempt_at(&self) -> Option<i64> {
        self.last_attempt_at
    }

    /// Returns the durable lease expiry, without exposing its owner token.
    pub fn delivery_lease_expires_at(&self) -> Option<i64> {
        self.delivery_lease_expires_at
    }

    /// Returns the persisted absolute server retry deadline, if one was supplied.
    pub fn server_retry_not_before(&self) -> Option<i64> {
        self.server_retry_not_before
    }

    /// Computes the earliest retry deadline from durable attempt metadata.
    ///
    /// A never-attempted entry is immediately eligible and therefore has no
    /// retry deadline. For attempted entries, the policy delay is added to the
    /// last attempt timestamp. Overflow is reported rather than wrapping or
    /// silently scheduling an incorrect time.
    pub fn next_retry_at(
        &self,
        policy: &SyncRetryPolicy,
    ) -> Result<Option<i64>, SyncQueueEntryError> {
        self.next_retry_at_with_minimum_delay(policy, None)
    }

    /// Computes a retry deadline while honoring an optional server-provided
    /// minimum delay (for example, HTTP Retry-After). The server hint may
    /// lengthen local exponential backoff but can never shorten it.
    ///
    /// The hint is a duration in seconds from the recorded attempt timestamp,
    /// not an absolute timestamp. A fresh entry has no attempt timestamp and
    /// remains immediately eligible.
    pub fn next_retry_at_with_minimum_delay(
        &self,
        policy: &SyncRetryPolicy,
        server_minimum_delay_seconds: Option<u64>,
    ) -> Result<Option<i64>, SyncQueueEntryError> {
        let Some(last_attempt_at) = self.last_attempt_at else {
            return Ok(None);
        };
        let local_delay = policy
            .delay_seconds_for_attempt(self.attempt_count)
            .ok_or(SyncQueueEntryError::InvalidAttemptMetadata)?;
        let delay = local_delay.max(server_minimum_delay_seconds.unwrap_or(0));
        let delay = i64::try_from(delay).map_err(|_| SyncQueueEntryError::RetryDeadlineOverflow)?;
        let local_deadline = last_attempt_at
            .checked_add(delay)
            .ok_or(SyncQueueEntryError::RetryDeadlineOverflow)?;
        Ok(Some(
            self.server_retry_not_before
                .map_or(local_deadline, |server_deadline| {
                    local_deadline.max(server_deadline)
                }),
        ))
    }

    /// Reports whether a pending entry may be attempted at the supplied Unix
    /// timestamp. Fresh entries are immediately due; retried entries become
    /// due exactly at their computed deadline.
    pub fn is_due_at(
        &self,
        now: i64,
        policy: &SyncRetryPolicy,
    ) -> Result<bool, SyncQueueEntryError> {
        if now < 0 {
            return Err(SyncQueueEntryError::InvalidCurrentTimestamp);
        }
        match self.next_retry_at(policy)? {
            None => Ok(true),
            Some(deadline) => Ok(deadline <= now),
        }
    }
}

/// Result of inserting an operation into the durable local outbox.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum SyncEnqueueOutcome {
    Queued,
    AlreadyQueued,
}

/// Opaque owner identity for one delivery lease.
///
/// Tokens must be generated by the runtime using a cryptographically strong
/// source. The core validates shape and redacts diagnostics; it does not
/// generate, persist or derive tokens.
#[derive(Clone, Eq, Hash, PartialEq)]
pub struct SyncDeliveryOwnerToken(String);

impl SyncDeliveryOwnerToken {
    pub fn parse(value: impl Into<String>) -> Result<Self, SyncDeliveryLeaseError> {
        let value = value.into();
        if value.trim().is_empty() {
            return Err(SyncDeliveryLeaseError::InvalidOwnerToken);
        }
        Ok(Self(value))
    }

    /// Exposes the opaque token only for storage-adapter comparison/persistence.
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Debug for SyncDeliveryOwnerToken {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("SyncDeliveryOwnerToken([REDACTED])")
    }
}

/// Validated identity and expiry for one attempt to own an outbox operation.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct SyncDeliveryLease {
    operation_id: SyncOperationId,
    owner_token: SyncDeliveryOwnerToken,
    expires_at: i64,
}

impl SyncDeliveryLease {
    pub fn new(
        operation_id: SyncOperationId,
        owner_token: SyncDeliveryOwnerToken,
        expires_at: i64,
    ) -> Result<Self, SyncDeliveryLeaseError> {
        if expires_at < 0 {
            return Err(SyncDeliveryLeaseError::InvalidExpiration);
        }
        Ok(Self {
            operation_id,
            owner_token,
            expires_at,
        })
    }

    /// Builds a lease from a runtime-selected positive duration.
    ///
    /// The runtime remains responsible for generating a fresh unpredictable
    /// owner token and for enforcing its maximum lease-duration policy.
    pub fn from_duration(
        operation_id: SyncOperationId,
        owner_token: SyncDeliveryOwnerToken,
        now: i64,
        lease_duration_seconds: i64,
    ) -> Result<Self, SyncDeliveryLeaseError> {
        if now < 0 {
            return Err(SyncDeliveryLeaseError::InvalidExpiration);
        }
        if lease_duration_seconds <= 0 {
            return Err(SyncDeliveryLeaseError::InvalidDuration);
        }
        let expires_at = now
            .checked_add(lease_duration_seconds)
            .filter(|expires_at| *expires_at > now)
            .ok_or(SyncDeliveryLeaseError::ExpirationOverflow)?;
        Self::new(operation_id, owner_token, expires_at)
    }

    pub fn operation_id(&self) -> &SyncOperationId {
        &self.operation_id
    }
    pub fn owner_token(&self) -> &SyncDeliveryOwnerToken {
        &self.owner_token
    }
    pub fn expires_at(&self) -> i64 {
        self.expires_at
    }

    /// A lease is live strictly before its expiry, never at the expiry second.
    pub fn is_live_at(&self, now: i64) -> bool {
        now >= 0 && now < self.expires_at
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum SyncDeliveryLeaseError {
    InvalidOwnerToken,
    InvalidExpiration,
    InvalidDuration,
    ExpirationOverflow,
}

impl fmt::Display for SyncDeliveryLeaseError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidOwnerToken => {
                formatter.write_str("delivery owner token must not be blank")
            }
            Self::InvalidExpiration => formatter
                .write_str("delivery lease expiration must be a non-negative Unix timestamp"),
            Self::InvalidDuration => {
                formatter.write_str("delivery lease duration must be positive")
            }
            Self::ExpirationOverflow => formatter
                .write_str("delivery lease expiration exceeds the supported timestamp range"),
        }
    }
}

impl std::error::Error for SyncDeliveryLeaseError {}

/// Acknowledges that the shared backend has durably accepted an operation.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct SyncAcknowledgement {
    operation_id: SyncOperationId,
}

impl SyncAcknowledgement {
    pub fn new(operation_id: SyncOperationId) -> Self {
        Self { operation_id }
    }

    pub fn operation_id(&self) -> &SyncOperationId {
        &self.operation_id
    }
}

/// Machine-readable reason why an operation cannot currently be applied.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum SyncConflictKind {
    ConcurrentModification,
    DeletedRemotely,
    PermissionRevoked,
}

/// A conflict is retained for explicit resolution, not silently discarded or
/// retried forever.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct SyncConflict {
    operation_id: SyncOperationId,
    kind: SyncConflictKind,
}

impl SyncConflict {
    pub fn new(operation_id: SyncOperationId, kind: SyncConflictKind) -> Self {
        Self { operation_id, kind }
    }
    pub fn operation_id(&self) -> &SyncOperationId {
        &self.operation_id
    }

    pub fn kind(&self) -> SyncConflictKind {
        self.kind
    }
}

/// A deliberate user/application decision for a retained synchronization conflict.
///
/// Retrying never reopens the original idempotency key: the replacement must
/// use a new operation ID and remain inside the original user/organization
/// scope. Discarding records the decision against the original operation.
// Keep the replacement inline: this decision is short-lived application input,
// and boxing it would leak allocation details into the public domain API.
#[allow(clippy::large_enum_variant)]
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum SyncConflictResolution<Payload> {
    RetryWithReplacement {
        conflicted_operation_id: SyncOperationId,
        replacement: SyncOperation<Payload>,
    },
    DiscardLocal {
        conflicted_operation_id: SyncOperationId,
    },
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum SyncConflictResolutionError {
    ReusedOperationId,
    ScopeMismatch,
}

impl<Payload> SyncConflictResolution<Payload> {
    pub fn retry_with_replacement(
        conflicted: &SyncOperation<Payload>,
        replacement: SyncOperation<Payload>,
    ) -> Result<Self, SyncConflictResolutionError> {
        if replacement.id() == conflicted.id() {
            return Err(SyncConflictResolutionError::ReusedOperationId);
        }
        if replacement.scope() != conflicted.scope() {
            return Err(SyncConflictResolutionError::ScopeMismatch);
        }
        Ok(Self::RetryWithReplacement {
            conflicted_operation_id: conflicted.id().clone(),
            replacement,
        })
    }

    pub fn discard_local(conflicted: &SyncOperation<Payload>) -> Self {
        Self::DiscardLocal {
            conflicted_operation_id: conflicted.id().clone(),
        }
    }

    pub fn conflicted_operation_id(&self) -> &SyncOperationId {
        match self {
            Self::RetryWithReplacement {
                conflicted_operation_id,
                ..
            }
            | Self::DiscardLocal {
                conflicted_operation_id,
            } => conflicted_operation_id,
        }
    }

    pub fn replacement(&self) -> Option<&SyncOperation<Payload>> {
        match self {
            Self::RetryWithReplacement { replacement, .. } => Some(replacement),
            Self::DiscardLocal { .. } => None,
        }
    }

    pub fn discards_local_change(&self) -> bool {
        matches!(self, Self::DiscardLocal { .. })
    }
}

/// Durable lifecycle state of one queued synchronization operation.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum SyncOperationPhase {
    Pending,
    Acknowledged {
        at: i64,
    },
    Conflicted {
        kind: SyncConflictKind,
        at: i64,
    },
    Rejected {
        code: SyncServerRejectionCode,
        at: i64,
    },
}

/// Durable phase classification used by storage adapters when reading an outbox row.
/// Terminal timestamps are intentionally omitted because older local schemas did
/// not persist them; this type reports state, not an event history.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum SyncOperationPhaseKind {
    Pending,
    Acknowledged,
    Conflicted { kind: SyncConflictKind },
    Rejected { code: SyncServerRejectionCode },
}

/// Invalid state transitions for a queued synchronization operation.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum SyncLifecycleError {
    AlreadyTerminal,
    NoAttemptRecorded,
    TimestampRegression,
    AttemptCounterOverflow,
}

/// Tracks retry attempts and the terminal outcome of one outbox operation.
///
/// A transient delivery failure leaves the operation pending: the adapter
/// records the attempt, then may retry it later. Acknowledgement and conflict
/// are terminal in this lifecycle; resolving a conflict creates a new
/// application-level operation rather than silently reopening this one.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct SyncOperationLifecycle {
    attempts: u32,
    last_attempt_at: Option<i64>,
    phase: SyncOperationPhase,
}

impl SyncOperationLifecycle {
    pub fn pending() -> Self {
        Self {
            attempts: 0,
            last_attempt_at: None,
            phase: SyncOperationPhase::Pending,
        }
    }

    pub fn record_attempt(&mut self, at: i64) -> Result<(), SyncLifecycleError> {
        if self.phase != SyncOperationPhase::Pending {
            return Err(SyncLifecycleError::AlreadyTerminal);
        }
        if self.last_attempt_at.is_some_and(|previous| at < previous) {
            return Err(SyncLifecycleError::TimestampRegression);
        }
        self.attempts = self
            .attempts
            .checked_add(1)
            .ok_or(SyncLifecycleError::AttemptCounterOverflow)?;
        self.last_attempt_at = Some(at);
        Ok(())
    }

    pub fn acknowledge(&mut self, at: i64) -> Result<(), SyncLifecycleError> {
        self.ensure_terminal_transition_time(at)?;
        self.phase = SyncOperationPhase::Acknowledged { at };
        Ok(())
    }

    pub fn mark_conflicted(
        &mut self,
        kind: SyncConflictKind,
        at: i64,
    ) -> Result<(), SyncLifecycleError> {
        self.ensure_terminal_transition_time(at)?;
        self.phase = SyncOperationPhase::Conflicted { kind, at };
        Ok(())
    }

    /// Permanently rejects an operation. Unchanged payloads must not be retried.
    pub fn mark_rejected(
        &mut self,
        code: SyncServerRejectionCode,
        at: i64,
    ) -> Result<(), SyncLifecycleError> {
        self.ensure_terminal_transition_time(at)?;
        self.phase = SyncOperationPhase::Rejected { code, at };
        Ok(())
    }

    fn ensure_terminal_transition_time(&self, at: i64) -> Result<(), SyncLifecycleError> {
        if self.phase != SyncOperationPhase::Pending {
            return Err(SyncLifecycleError::AlreadyTerminal);
        }
        let last_attempt = self
            .last_attempt_at
            .ok_or(SyncLifecycleError::NoAttemptRecorded)?;
        if at < last_attempt {
            return Err(SyncLifecycleError::TimestampRegression);
        }
        Ok(())
    }

    pub fn attempt_count(&self) -> u32 {
        self.attempts
    }

    pub fn last_attempt_at(&self) -> Option<i64> {
        self.last_attempt_at
    }

    pub fn phase(&self) -> SyncOperationPhase {
        self.phase
    }

    pub fn is_retryable(&self) -> bool {
        self.phase == SyncOperationPhase::Pending
    }
}
/// Fixed-size SHA-256 digest of a canonical, versioned synchronization payload.
///
/// The core deliberately does not hash transport bytes: adapters must
/// canonicalize the logical payload and compute SHA-256 before constructing
/// this value. A digest detects operation-ID reuse with changed content; it is
/// not an authentication token or a substitute for authorization.
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub struct SyncPayloadDigest([u8; 32]);

impl SyncPayloadDigest {
    pub fn new(bytes: [u8; 32]) -> Self {
        Self(bytes)
    }

    /// Calculates SHA-256 over the exact canonical payload bytes supplied.
    pub fn sha256(canonical_payload_bytes: &[u8]) -> Self {
        let digest: [u8; 32] = Sha256::digest(canonical_payload_bytes).into();
        Self(digest)
    }

    pub fn as_bytes(&self) -> &[u8; 32] {
        &self.0
    }
}
/// Immutable payload identity metadata captured when a versioned operation is created.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct SyncPayloadMetadata {
    payload_kind: String,
    schema_version: u16,
    digest_algorithm: String,
    canonicalization: String,
    digest: SyncPayloadDigest,
    canonical_payload_bytes: Option<Vec<u8>>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum SyncPayloadMetadataError {
    InvalidPayloadKind,
    InvalidSchemaVersion,
    InvalidDigestAlgorithm,
    InvalidCanonicalization,
}

impl SyncPayloadMetadata {
    /// Builds metadata by hashing caller-produced canonical bytes with SHA-256.
    ///
    /// This guarantees that the stored digest matches the bytes supplied here.
    /// The caller remains responsible for deriving those bytes from the
    /// operation payload using the declared canonicalization.
    pub fn from_canonical_bytes(
        payload_kind: impl Into<String>,
        schema_version: u16,
        digest_algorithm: impl Into<String>,
        canonicalization: impl Into<String>,
        canonical_payload_bytes: &[u8],
    ) -> Result<Self, SyncPayloadMetadataError> {
        let digest_algorithm = digest_algorithm.into();
        if digest_algorithm != "sha256" {
            return Err(SyncPayloadMetadataError::InvalidDigestAlgorithm);
        }
        let mut metadata = Self::new(
            payload_kind,
            schema_version,
            digest_algorithm,
            canonicalization,
            SyncPayloadDigest::sha256(canonical_payload_bytes),
        )?;
        metadata.canonical_payload_bytes = Some(canonical_payload_bytes.to_vec());
        Ok(metadata)
    }

    pub fn new(
        payload_kind: impl Into<String>,
        schema_version: u16,
        digest_algorithm: impl Into<String>,
        canonicalization: impl Into<String>,
        digest: SyncPayloadDigest,
    ) -> Result<Self, SyncPayloadMetadataError> {
        let payload_kind = payload_kind.into();
        let digest_algorithm = digest_algorithm.into();
        let canonicalization = canonicalization.into();
        if payload_kind.trim().is_empty() {
            return Err(SyncPayloadMetadataError::InvalidPayloadKind);
        }
        if schema_version == 0 {
            return Err(SyncPayloadMetadataError::InvalidSchemaVersion);
        }
        if digest_algorithm.trim().is_empty() {
            return Err(SyncPayloadMetadataError::InvalidDigestAlgorithm);
        }
        if canonicalization.trim().is_empty() {
            return Err(SyncPayloadMetadataError::InvalidCanonicalization);
        }
        Ok(Self {
            payload_kind,
            schema_version,
            digest_algorithm,
            canonicalization,
            digest,
            canonical_payload_bytes: None,
        })
    }
    /// True only when this metadata was built by hashing canonical bytes in this process.
    /// Rehydrating a stored digest without the original canonical bytes is not verification.
    pub fn canonical_bytes_verified(&self) -> bool {
        self.canonical_payload_bytes.is_some()
    }
    /// Returns the exact canonical bytes hashed when this metadata was created.
    pub fn canonical_payload_bytes(&self) -> Option<&[u8]> {
        self.canonical_payload_bytes.as_deref()
    }
    pub fn payload_kind(&self) -> &str {
        &self.payload_kind
    }
    pub fn schema_version(&self) -> u16 {
        self.schema_version
    }
    pub fn digest_algorithm(&self) -> &str {
        &self.digest_algorithm
    }
    pub fn canonicalization(&self) -> &str {
        &self.canonicalization
    }
    pub fn digest(&self) -> &SyncPayloadDigest {
        &self.digest
    }
}

/// Wire-protocol version for synchronization requests.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct SyncProtocolVersion(u16);

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum SyncProtocolVersionError {
    InvalidVersion,
    UnsupportedVersion,
}

impl SyncProtocolVersion {
    pub const CURRENT: Self = Self(1);

    pub fn parse(value: u16) -> Result<Self, SyncProtocolVersionError> {
        if value == 0 {
            return Err(SyncProtocolVersionError::InvalidVersion);
        }
        if value != Self::CURRENT.0 {
            return Err(SyncProtocolVersionError::UnsupportedVersion);
        }
        Ok(Self(value))
    }

    pub fn as_u16(self) -> u16 {
        self.0
    }
}

/// Transport-safe synchronization envelope.
///
/// The authenticated user identity is deliberately absent: the server derives
/// it from the verified session/token. The organization is a requested scope,
/// not an authorization grant. The envelope carries only the exact canonical
/// bytes and digest pinned by the local operation; it intentionally omits the
/// separate logical payload to prevent transport adapters from applying a
/// reserialized or divergent representation. The server verifies the digest
/// and decodes these bytes according to the declared schema/canonicalization.
///
/// Versioned operations must supply the exact schema version, canonical bytes
/// and digest pinned in their immutable metadata. Legacy operations without
/// proven metadata are rejected; callers must not infer a schema from the
/// current app version.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct SyncTransportEnvelope {
    protocol_version: SyncProtocolVersion,
    organization_id: crate::OrganizationId,
    operation_id: SyncOperationId,
    payload_kind: String,
    payload_schema_version: u16,
    digest_algorithm: String,
    canonicalization: String,
    expected_revision: Option<u64>,
    payload_digest: SyncPayloadDigest,
    canonical_payload_bytes: Vec<u8>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum SyncTransportEnvelopeError {
    InvalidPayloadSchemaVersion,
    MissingPinnedPayloadMetadata,
    UnverifiedCanonicalPayload,
    UnsupportedDigestAlgorithm,
    PinnedPayloadMetadataMismatch,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum SyncTransportEnvelopeIntegrityError {
    UnsupportedDigestAlgorithm,
    PayloadDigestMismatch,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum SyncTransportEnvelopeCapabilityError {
    UnsupportedProtocolVersion,
    UnsupportedPayloadSchema,
    UnsupportedDigestCanonicalization,
    PayloadTooLarge,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum SyncTransportEnvelopeValidationError {
    Capability(SyncTransportEnvelopeCapabilityError),
    Integrity(SyncTransportEnvelopeIntegrityError),
}

impl SyncTransportEnvelope {
    pub fn from_apply_request<Payload>(
        request: SyncApplyRequest<Payload>,
        protocol_version: SyncProtocolVersion,
        payload_schema_version: u16,
        expected_revision: Option<u64>,
    ) -> Result<Self, SyncTransportEnvelopeError> {
        if payload_schema_version == 0 {
            return Err(SyncTransportEnvelopeError::InvalidPayloadSchemaVersion);
        }

        let (context, operation, payload_digest) = request.into_parts();
        let metadata = operation
            .payload_metadata()
            .ok_or(SyncTransportEnvelopeError::MissingPinnedPayloadMetadata)?;
        if !metadata.canonical_bytes_verified() {
            return Err(SyncTransportEnvelopeError::UnverifiedCanonicalPayload);
        }
        if metadata.digest_algorithm() != "sha256" {
            return Err(SyncTransportEnvelopeError::UnsupportedDigestAlgorithm);
        }
        if metadata.schema_version() != payload_schema_version
            || metadata.digest() != &payload_digest
        {
            return Err(SyncTransportEnvelopeError::PinnedPayloadMetadataMismatch);
        }
        let payload_kind = metadata.payload_kind().to_owned();
        let digest_algorithm = metadata.digest_algorithm().to_owned();
        let canonicalization = metadata.canonicalization().to_owned();
        let canonical_payload_bytes = metadata
            .canonical_payload_bytes()
            .ok_or(SyncTransportEnvelopeError::UnverifiedCanonicalPayload)?
            .to_vec();

        let SyncOperation {
            id: operation_id,
            scope: _,
            payload: _,
            payload_metadata: _,
        } = operation;

        Ok(Self {
            protocol_version,
            organization_id: context.organization_id().clone(),
            operation_id,
            payload_kind,
            payload_schema_version,
            digest_algorithm,
            canonicalization,
            expected_revision,
            payload_digest,
            canonical_payload_bytes,
        })
    }

    pub fn protocol_version(&self) -> SyncProtocolVersion {
        self.protocol_version
    }

    pub fn organization_id(&self) -> &crate::OrganizationId {
        &self.organization_id
    }

    pub fn operation_id(&self) -> &SyncOperationId {
        &self.operation_id
    }

    pub fn payload_kind(&self) -> &str {
        &self.payload_kind
    }

    pub fn payload_schema_version(&self) -> u16 {
        self.payload_schema_version
    }

    pub fn digest_algorithm(&self) -> &str {
        &self.digest_algorithm
    }

    pub fn canonicalization(&self) -> &str {
        &self.canonicalization
    }

    /// Checks that the server explicitly advertises every protocol and
    /// payload capability required by this envelope. This does not replace
    /// digest verification, authentication, authorization, or server decoding.
    pub fn validate_against_capabilities(
        &self,
        capabilities: &crate::sync_capabilities::SyncCapabilityDocument,
    ) -> Result<(), SyncTransportEnvelopeCapabilityError> {
        if !capabilities
            .supported_protocol_versions()
            .contains(&self.protocol_version.as_u16())
        {
            return Err(SyncTransportEnvelopeCapabilityError::UnsupportedProtocolVersion);
        }
        if !capabilities.supports_payload_schema(&self.payload_kind, self.payload_schema_version) {
            return Err(SyncTransportEnvelopeCapabilityError::UnsupportedPayloadSchema);
        }
        let digest_capability = crate::sync_capabilities::SyncDigestCapability::new(
            self.digest_algorithm.clone(),
            self.canonicalization.clone(),
        )
        .map_err(|_| SyncTransportEnvelopeCapabilityError::UnsupportedDigestCanonicalization)?;
        if !capabilities.supports_digest(&digest_capability) {
            return Err(SyncTransportEnvelopeCapabilityError::UnsupportedDigestCanonicalization);
        }
        if self.canonical_payload_bytes.len() > capabilities.max_operation_payload_bytes() {
            return Err(SyncTransportEnvelopeCapabilityError::PayloadTooLarge);
        }
        Ok(())
    }

    /// Performs the complete local pre-dispatch validation sequence:
    /// advertised protocol/schema/digest/size, then digest over exact bytes.
    /// A server must independently repeat these checks on received data.
    pub fn validate_for_dispatch(
        &self,
        capabilities: &crate::sync_capabilities::SyncCapabilityDocument,
    ) -> Result<(), SyncTransportEnvelopeValidationError> {
        self.validate_against_capabilities(capabilities)
            .map_err(SyncTransportEnvelopeValidationError::Capability)?;
        self.validate_payload_digest()
            .map_err(SyncTransportEnvelopeValidationError::Integrity)
    }

    /// Recomputes the digest from the exact received bytes. A server adapter
    /// must call this before decoding or applying the payload.
    pub fn validate_payload_digest(&self) -> Result<(), SyncTransportEnvelopeIntegrityError> {
        if self.digest_algorithm != "sha256" {
            return Err(SyncTransportEnvelopeIntegrityError::UnsupportedDigestAlgorithm);
        }
        if SyncPayloadDigest::sha256(&self.canonical_payload_bytes) != self.payload_digest {
            return Err(SyncTransportEnvelopeIntegrityError::PayloadDigestMismatch);
        }
        Ok(())
    }

    pub fn expected_revision(&self) -> Option<u64> {
        self.expected_revision
    }

    pub fn payload_digest(&self) -> &SyncPayloadDigest {
        &self.payload_digest
    }

    /// Returns the exact canonical byte sequence covered by the payload digest.
    /// Transports must send these bytes unchanged rather than reserializing the
    /// logical payload with a platform-specific encoder.
    pub fn canonical_payload_bytes(&self) -> &[u8] {
        &self.canonical_payload_bytes
    }
}

/// A synchronization request bound to the verified user and organization.
///
/// Construction rejects an operation whose local scope differs from the
/// verified application context. The server adapter must independently
/// re-check authorization and scope; this value alone grants no access.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct SyncApplyRequest<Payload> {
    context: ApplicationContext,
    operation: SyncOperation<Payload>,
    payload_digest: SyncPayloadDigest,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum SyncApplyRequestError {
    ScopeMismatch,
}

impl<Payload> SyncApplyRequest<Payload> {
    pub fn new(
        context: ApplicationContext,
        operation: SyncOperation<Payload>,
        payload_digest: SyncPayloadDigest,
    ) -> Result<Self, SyncApplyRequestError> {
        let verified_scope = LocalStorageScope::from_context(&context);
        if operation.scope() != &verified_scope {
            return Err(SyncApplyRequestError::ScopeMismatch);
        }
        Ok(Self {
            context,
            operation,
            payload_digest,
        })
    }

    pub fn context(&self) -> &ApplicationContext {
        &self.context
    }

    pub fn operation(&self) -> &SyncOperation<Payload> {
        &self.operation
    }

    pub fn payload_digest(&self) -> &SyncPayloadDigest {
        &self.payload_digest
    }

    pub fn into_parts(
        self,
    ) -> (
        ApplicationContext,
        SyncOperation<Payload>,
        SyncPayloadDigest,
    ) {
        (self.context, self.operation, self.payload_digest)
    }
}

/// Durable server receipt for one accepted operation in one user/org scope.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct SyncApplyReceipt {
    scope: LocalStorageScope,
    operation_id: SyncOperationId,
    payload_digest: SyncPayloadDigest,
    server_revision: u64,
    acknowledged_at: i64,
}

impl SyncApplyReceipt {
    pub fn new(
        scope: LocalStorageScope,
        operation_id: SyncOperationId,
        payload_digest: SyncPayloadDigest,
        server_revision: u64,
        acknowledged_at: i64,
    ) -> Self {
        Self {
            scope,
            operation_id,
            payload_digest,
            server_revision,
            acknowledged_at,
        }
    }

    pub fn scope(&self) -> &LocalStorageScope {
        &self.scope
    }

    pub fn operation_id(&self) -> &SyncOperationId {
        &self.operation_id
    }

    pub fn payload_digest(&self) -> &SyncPayloadDigest {
        &self.payload_digest
    }

    pub fn server_revision(&self) -> u64 {
        self.server_revision
    }

    pub fn acknowledged_at(&self) -> i64 {
        self.acknowledged_at
    }
}

/// Result of atomically applying or replaying a synchronization operation.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum SyncApplyOutcome {
    Applied(SyncApplyReceipt),
    AlreadyApplied(SyncApplyReceipt),
    PayloadMismatch,
}

impl SyncApplyOutcome {
    pub fn receipt(&self) -> Option<&SyncApplyReceipt> {
        match self {
            Self::Applied(receipt) | Self::AlreadyApplied(receipt) => Some(receipt),
            Self::PayloadMismatch => None,
        }
    }

    pub fn is_rejected(&self) -> bool {
        matches!(self, Self::PayloadMismatch)
    }
}

/// Atomic server-side idempotency boundary for synchronization.
///
/// Implementations MUST perform authorization, scope validation, deduplication,
/// domain writes and receipt insertion atomically in the supplied transaction.
/// The durable uniqueness key is (user_id, organization_id, operation_id).
/// If the key exists with the same digest, return its original receipt as
/// AlreadyApplied without repeating writes. If the digest differs, return
/// PayloadMismatch and do not overwrite the receipt or apply any part of the
/// operation. For a new key, apply all domain writes and persist the receipt
/// together; rollback must leave neither behind.
///
/// A unique database constraint or equivalent serializable primitive is
/// required to make concurrent duplicate deliveries safe. A read-then-write
/// check outside one atomic server transaction is not sufficient.
///
/// Concurrent-delivery algorithm required of adapters:
/// 1. Begin the transaction and authorize the verified user against the
///    requested organization and synchronization action.
/// 2. Attempt to claim the complete idempotency key using a database-enforced
///    uniqueness primitive. Do not rely on an earlier absence check.
/// 3. The transaction that owns a new key applies domain writes and inserts its
///    receipt before commit. Both must succeed or both must roll back.
/// 4. A transaction that loses the uniqueness race must not apply domain writes.
///    It must obtain the committed receipt for that exact user/org/key, then
///    compare the canonical payload digest: equal means AlreadyApplied with
///    the original receipt; different means PayloadMismatch.
/// 5. If the competing transaction rolls back and no receipt exists, the
///    adapter may retry the claim within a bounded transaction policy. It must
///    not manufacture AlreadyApplied from a failed or ambiguous lookup.
///
/// Database-specific conflict behavior and isolation rules differ. An adapter
/// must prove that its chosen constraint/upsert/locking strategy cannot expose
/// an uncommitted or missing receipt as success. The acknowledgement timestamp
/// and revision are assigned by the transaction that first commits the key.
pub trait IdempotentSyncApplyPort<T: ApplicationTransaction, Payload> {
    type Error;

    fn apply_once(
        &self,
        transaction: &mut T,
        request: SyncApplyRequest<Payload>,
    ) -> Result<SyncApplyOutcome, Self::Error>;
}

#[cfg(test)]
mod authorized_sync_apply_tests {
    use super::*;
    use crate::{ApplicationContext, ApplicationUnitOfWork, OrganizationId, RequestId, UserId};
    use std::sync::{Arc, Mutex};

    struct Tx(Arc<Mutex<Vec<&'static str>>>);
    impl ApplicationTransaction for Tx {
        type Error = &'static str;
        fn commit(self) -> Result<(), Self::Error> {
            self.0.lock().unwrap().push("commit");
            Ok(())
        }
    }

    struct Unit(Arc<Mutex<Vec<&'static str>>>);
    impl ApplicationUnitOfWork for Unit {
        type Error = &'static str;
        type Transaction = Tx;
        fn begin(&self, _context: &ApplicationContext) -> Result<Tx, Self::Error> {
            self.0.lock().unwrap().push("begin");
            Ok(Tx(Arc::clone(&self.0)))
        }
    }

    struct Auth;
    impl crate::security::AuthorizationPort<Tx> for Auth {
        type Error = &'static str;
        fn authorize(
            &self,
            transaction: &mut Tx,
            request: &crate::security::AuthorizationRequest,
        ) -> Result<crate::security::AuthorizationDecision, Self::Error> {
            assert_eq!(
                request.permission(),
                crate::security::ApplicationPermission::Synchronize
            );
            assert_eq!(
                request.target().kind(),
                crate::security::ProtectedResourceKind::SyncOperation
            );
            transaction.0.lock().unwrap().push("authorize");
            Ok(crate::security::AuthorizationDecision::Allowed)
        }
    }

    struct Apply;
    impl IdempotentSyncApplyPort<Tx, String> for Apply {
        type Error = &'static str;
        fn apply_once(
            &self,
            transaction: &mut Tx,
            request: SyncApplyRequest<String>,
        ) -> Result<SyncApplyOutcome, Self::Error> {
            transaction.0.lock().unwrap().push("apply");
            let (context, operation, digest) = request.into_parts();
            Ok(SyncApplyOutcome::Applied(SyncApplyReceipt::new(
                LocalStorageScope::from_context(&context),
                operation.id().clone(),
                digest,
                1,
                100,
            )))
        }
    }

    struct DenyAuth;
    impl crate::security::AuthorizationPort<Tx> for DenyAuth {
        type Error = &'static str;
        fn authorize(
            &self,
            transaction: &mut Tx,
            _request: &crate::security::AuthorizationRequest,
        ) -> Result<crate::security::AuthorizationDecision, Self::Error> {
            transaction.0.lock().unwrap().push("authorize");
            Ok(crate::security::AuthorizationDecision::Denied(
                crate::security::AuthorizationDenialReason::PermissionMissing,
            ))
        }
    }

    #[test]
    fn denied_sync_apply_never_invokes_idempotency_port_or_commits() {
        let context = ApplicationContext::new(
            UserId::parse("sync-denied-user").unwrap(),
            OrganizationId::parse("sync-denied-org").unwrap(),
            RequestId::parse("sync-denied-request").unwrap(),
        );
        let digest = SyncPayloadDigest::sha256(b"payload");
        let metadata = SyncPayloadMetadata::from_canonical_bytes(
            "measurement",
            1,
            "sha256",
            "measurement-utf8-v1",
            b"payload",
        )
        .unwrap();
        let operation = SyncOperation::new_versioned(
            SyncOperationId::parse("sync-denied-operation").unwrap(),
            LocalStorageScope::from_context(&context),
            "logical payload".to_owned(),
            metadata,
        );
        let request = SyncApplyRequest::new(context, operation, digest).unwrap();
        let events = Arc::new(Mutex::new(Vec::new()));

        let result =
            apply_sync_once_authorized(&Unit(Arc::clone(&events)), &DenyAuth, &Apply, request);

        assert!(matches!(
            result,
            Err(AuthorizedSyncApplyError::Execution(
                crate::security::ProtectedExecutionError::AccessDenied(
                    crate::security::AuthorizationDenialReason::PermissionMissing
                )
            ))
        ));
        assert_eq!(*events.lock().unwrap(), vec!["begin", "authorize"]);
    }

    struct InvalidReceiptApply;
    impl IdempotentSyncApplyPort<Tx, String> for InvalidReceiptApply {
        type Error = &'static str;
        fn apply_once(
            &self,
            transaction: &mut Tx,
            request: SyncApplyRequest<String>,
        ) -> Result<SyncApplyOutcome, Self::Error> {
            transaction.0.lock().unwrap().push("apply");
            let (_context, operation, digest) = request.into_parts();
            let foreign_scope = LocalStorageScope::from_context(&ApplicationContext::new(
                UserId::parse("foreign-user").unwrap(),
                OrganizationId::parse("foreign-org").unwrap(),
                RequestId::parse("foreign-request").unwrap(),
            ));
            Ok(SyncApplyOutcome::Applied(SyncApplyReceipt::new(
                foreign_scope,
                operation.id().clone(),
                digest,
                1,
                100,
            )))
        }
    }

    #[test]
    fn invalid_server_receipt_prevents_transaction_commit() {
        let context = ApplicationContext::new(
            UserId::parse("sync-invalid-user").unwrap(),
            OrganizationId::parse("sync-invalid-org").unwrap(),
            RequestId::parse("sync-invalid-request").unwrap(),
        );
        let digest = SyncPayloadDigest::sha256(b"payload");
        let metadata = SyncPayloadMetadata::from_canonical_bytes(
            "measurement",
            1,
            "sha256",
            "measurement-utf8-v1",
            b"payload",
        )
        .unwrap();
        let operation = SyncOperation::new_versioned(
            SyncOperationId::parse("sync-invalid-operation").unwrap(),
            LocalStorageScope::from_context(&context),
            "logical payload".to_owned(),
            metadata,
        );
        let request = SyncApplyRequest::new(context, operation, digest).unwrap();
        let events = Arc::new(Mutex::new(Vec::new()));

        let result = apply_sync_once_authorized(
            &Unit(Arc::clone(&events)),
            &Auth,
            &InvalidReceiptApply,
            request,
        );

        assert!(matches!(
            result,
            Err(AuthorizedSyncApplyError::Execution(
                crate::security::ProtectedExecutionError::Operation(
                    AuthorizedSyncApplyOperationError::InvalidOutcome(
                        SyncServerResponseIntegrityError::ScopeMismatch
                    )
                )
            ))
        ));
        assert_eq!(*events.lock().unwrap(), vec!["begin", "authorize", "apply"]);
    }

    struct PayloadMismatchApply;
    impl IdempotentSyncApplyPort<Tx, String> for PayloadMismatchApply {
        type Error = &'static str;
        fn apply_once(
            &self,
            transaction: &mut Tx,
            _request: SyncApplyRequest<String>,
        ) -> Result<SyncApplyOutcome, Self::Error> {
            transaction.0.lock().unwrap().push("apply");
            Ok(SyncApplyOutcome::PayloadMismatch)
        }
    }

    #[test]
    fn payload_mismatch_remains_an_explicit_non_success_outcome_without_receipt() {
        let context = ApplicationContext::new(
            UserId::parse("sync-mismatch-user").unwrap(),
            OrganizationId::parse("sync-mismatch-org").unwrap(),
            RequestId::parse("sync-mismatch-request").unwrap(),
        );
        let digest = SyncPayloadDigest::sha256(b"payload");
        let metadata = SyncPayloadMetadata::from_canonical_bytes(
            "measurement",
            1,
            "sha256",
            "measurement-utf8-v1",
            b"payload",
        )
        .unwrap();
        let operation = SyncOperation::new_versioned(
            SyncOperationId::parse("sync-mismatch-operation").unwrap(),
            LocalStorageScope::from_context(&context),
            "logical payload".to_owned(),
            metadata,
        );
        let request = SyncApplyRequest::new(context, operation, digest).unwrap();
        let events = Arc::new(Mutex::new(Vec::new()));

        let result = apply_sync_once_authorized(
            &Unit(Arc::clone(&events)),
            &Auth,
            &PayloadMismatchApply,
            request,
        );

        assert_eq!(result, Ok(SyncApplyOutcome::PayloadMismatch));
        assert!(result.unwrap().receipt().is_none());
        assert_eq!(
            *events.lock().unwrap(),
            vec!["begin", "authorize", "apply", "commit"]
        );
    }

    #[test]
    fn authorized_sync_apply_authorizes_and_applies_before_committing_one_transaction() {
        let context = ApplicationContext::new(
            UserId::parse("sync-auth-user").unwrap(),
            OrganizationId::parse("sync-auth-org").unwrap(),
            RequestId::parse("sync-auth-request").unwrap(),
        );
        let digest = SyncPayloadDigest::sha256(b"payload");
        let metadata = SyncPayloadMetadata::from_canonical_bytes(
            "measurement",
            1,
            "sha256",
            "measurement-utf8-v1",
            b"payload",
        )
        .unwrap();
        let operation = SyncOperation::new_versioned(
            SyncOperationId::parse("sync-auth-operation").unwrap(),
            LocalStorageScope::from_context(&context),
            "logical payload".to_owned(),
            metadata,
        );
        let request = SyncApplyRequest::new(context, operation, digest).unwrap();
        let events = Arc::new(Mutex::new(Vec::new()));

        let result = apply_sync_once_authorized(&Unit(Arc::clone(&events)), &Auth, &Apply, request);

        assert!(matches!(result, Ok(SyncApplyOutcome::Applied(_))));
        assert_eq!(
            *events.lock().unwrap(),
            vec!["begin", "authorize", "apply", "commit"]
        );
    }
}

/// Failures returned by the idempotent apply port or detected while validating its outcome.
#[derive(Debug, Eq, PartialEq)]
pub enum AuthorizedSyncApplyOperationError<ApplyError> {
    Apply(ApplyError),
    InvalidOutcome(SyncServerResponseIntegrityError),
}

/// Failures while running the authenticated, authorized atomic sync-apply path.
#[derive(Debug, Eq, PartialEq)]
pub enum AuthorizedSyncApplyError<TransactionError, AuthorizationError, ApplyError> {
    InvalidAuthorizationTarget(crate::security::AuthorizationTargetError),
    Execution(
        crate::security::ProtectedExecutionError<
            TransactionError,
            AuthorizationError,
            AuthorizedSyncApplyOperationError<ApplyError>,
        >,
    ),
}

/// Runs one idempotent sync apply only after explicit Synchronize authorization.
///
/// The verified context embedded in the request determines both the transaction
/// scope and authorization scope. Authorization and the idempotent apply port
/// receive the same transaction; commit occurs only after apply_once succeeds.
/// Infrastructure adapters remain responsible for atomic uniqueness, receipt
/// persistence, tenant isolation, and database-level authorization guarantees.
#[allow(clippy::type_complexity)]
pub fn apply_sync_once_authorized<U, A, P, Payload>(
    unit_of_work: &U,
    authorization: &A,
    apply_port: &P,
    request: SyncApplyRequest<Payload>,
) -> Result<SyncApplyOutcome, AuthorizedSyncApplyError<U::Error, A::Error, P::Error>>
where
    U: crate::ApplicationUnitOfWork,
    A: crate::security::AuthorizationPort<U::Transaction>,
    P: IdempotentSyncApplyPort<U::Transaction, Payload>,
{
    let context = request.context().clone();
    let scope = LocalStorageScope::from_context(&context);
    let operation_id = request.operation().id().clone();
    let payload_digest = *request.payload_digest();
    let operation_identifier = operation_id.to_string();
    let target = crate::security::AuthorizationTarget::new(
        crate::security::ProtectedResourceKind::SyncOperation,
        operation_identifier,
    )
    .map_err(AuthorizedSyncApplyError::InvalidAuthorizationTarget)?;

    crate::security::execute_authorized(
        unit_of_work,
        authorization,
        &context,
        crate::security::ApplicationPermission::Synchronize,
        target,
        |transaction| {
            let outcome = apply_port
                .apply_once(transaction, request)
                .map_err(AuthorizedSyncApplyOperationError::Apply)?;
            if let Some(receipt) = outcome.receipt() {
                SyncServerResponse::Applied(receipt.clone())
                    .validate_receipt_for(&scope, &operation_id, &payload_digest)
                    .map_err(AuthorizedSyncApplyOperationError::InvalidOutcome)?;
            }
            Ok(outcome)
        },
    )
    .map_err(AuthorizedSyncApplyError::Execution)
}

/// Configuration error for bounded exponential retry delays.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum SyncRetryPolicyError {
    ZeroBaseDelay,
    MaximumBelowBase,
}

/// Deterministic exponential backoff for transient synchronization failures.
///
/// The returned delay is a minimum scheduling delay. Runtime adapters may add
/// bounded random jitter to avoid synchronized retry bursts across devices.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct SyncRetryPolicy {
    base_delay_seconds: u64,
    maximum_delay_seconds: u64,
}

/// Pure scheduling decision for the head of a scope's pending outbox.
///
/// The queue adapter must supply entries in stable enqueue order and isolate
/// them to one complete user/organization scope. The scheduler intentionally
/// considers only the first entry: a delayed head blocks later entries so a
/// transient failure cannot reorder dependent local changes.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum SyncDeliveryDecision {
    Idle,
    Dispatch(SyncOperationId),
    WaitUntil(i64),
}

/// Recovery action after the local claim transaction returned an ambiguous
/// commit result. This decision never authorizes network dispatch by itself.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum SyncClaimRecoveryDecision {
    /// Reload/schedule the queue again; a new claim may be attempted only if
    /// the normal scheduler selects this operation as due.
    ReevaluateQueue,
    /// A durable claim is visible. Do not send until its expiry, then reload.
    WaitUntil(i64),
    /// The refreshed state is inconsistent or the operation is no longer
    /// pending. Pause this scope and require a later reconciliation.
    Pause,
}

/// Interprets a fresh pending-row snapshot after an ambiguous claim commit.
///
/// The caller supplies the attempt count observed before the claim began.
/// A live persisted lease blocks dispatch regardless of its hidden owner token.
/// An expired lease is passed back through the normal scheduler so retry
/// backoff is still honored. Without a lease, only an unchanged attempt count
/// is evidence that the claim did not become durable. Missing/replaced rows or
/// changed attempt metadata without a lease fail closed.
pub fn decide_ambiguous_sync_claim_recovery<Payload>(
    scope: &LocalStorageScope,
    expected_operation_id: &SyncOperationId,
    previous_attempt_count: u32,
    refreshed_entry: Option<&SyncQueueEntry<Payload>>,
    now: i64,
) -> Result<SyncClaimRecoveryDecision, SyncQueueEntryError> {
    if now < 0 {
        return Err(SyncQueueEntryError::InvalidCurrentTimestamp);
    }

    let Some(entry) = refreshed_entry else {
        return Ok(SyncClaimRecoveryDecision::Pause);
    };
    if entry.operation().scope() != scope {
        return Err(SyncQueueEntryError::ScopeMismatch);
    }
    if entry.operation().id() != expected_operation_id
        || entry.attempt_count() < previous_attempt_count
    {
        return Ok(SyncClaimRecoveryDecision::Pause);
    }

    match entry.delivery_lease_expires_at() {
        Some(expires_at) if expires_at > now => {
            Ok(SyncClaimRecoveryDecision::WaitUntil(expires_at))
        }
        Some(_) => Ok(SyncClaimRecoveryDecision::ReevaluateQueue),
        None if entry.attempt_count() == previous_attempt_count => {
            Ok(SyncClaimRecoveryDecision::ReevaluateQueue)
        }
        None => Ok(SyncClaimRecoveryDecision::Pause),
    }
}

/// Recovery action after the local acknowledgement transaction returned an
/// ambiguous commit result.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum SyncAcknowledgementRecoveryDecision {
    /// The durable local phase is acknowledged; do not dispatch this operation.
    CompleteLocally,
    /// The operation is still pending. Reload the FIFO and retry only the exact
    /// same operation ID and payload digest through normal lease scheduling.
    ReevaluateQueue,
    /// The row is missing or conflicted; stop and reconcile rather than guess.
    Pause,
}

/// Interprets the durable phase read after an ambiguous local acknowledgement
/// commit. A missing phase is deliberately not treated as success: callers must
/// distinguish an acknowledged row from a missing or unreadable one.
pub fn decide_ambiguous_sync_acknowledgement_recovery(
    refreshed_phase: Option<SyncOperationPhaseKind>,
) -> SyncAcknowledgementRecoveryDecision {
    match refreshed_phase {
        Some(SyncOperationPhaseKind::Acknowledged) => {
            SyncAcknowledgementRecoveryDecision::CompleteLocally
        }
        Some(SyncOperationPhaseKind::Pending) => {
            SyncAcknowledgementRecoveryDecision::ReevaluateQueue
        }
        Some(SyncOperationPhaseKind::Conflicted { .. })
        | Some(SyncOperationPhaseKind::Rejected { .. })
        | None => SyncAcknowledgementRecoveryDecision::Pause,
    }
}

/// Selects at most one operation for delivery without performing I/O.
///
/// A timeout or lost response is represented by leaving the operation pending;
/// the caller retries the same operation ID after this decision becomes due.
/// The server minimum delay applies only to the head entry and can only
/// extend the local exponential backoff.
pub fn decide_next_sync_delivery<Payload>(
    scope: &LocalStorageScope,
    pending_entries: &[SyncQueueEntry<Payload>],
    now: i64,
    retry_policy: &SyncRetryPolicy,
    server_minimum_delay_seconds: Option<u64>,
) -> Result<SyncDeliveryDecision, SyncQueueEntryError> {
    if now < 0 {
        return Err(SyncQueueEntryError::InvalidCurrentTimestamp);
    }
    if pending_entries
        .iter()
        .any(|entry| entry.operation().scope() != scope)
    {
        return Err(SyncQueueEntryError::ScopeMismatch);
    }

    let Some(head) = pending_entries.first() else {
        return Ok(SyncDeliveryDecision::Idle);
    };

    let retry_deadline =
        head.next_retry_at_with_minimum_delay(retry_policy, server_minimum_delay_seconds)?;
    let next_eligible_at = match (retry_deadline, head.delivery_lease_expires_at()) {
        (Some(retry), Some(lease)) => Some(retry.max(lease)),
        (Some(retry), None) => Some(retry),
        (None, Some(lease)) => Some(lease),
        (None, None) => None,
    };

    match next_eligible_at {
        None => Ok(SyncDeliveryDecision::Dispatch(
            head.operation().id().clone(),
        )),
        Some(deadline) if deadline <= now => Ok(SyncDeliveryDecision::Dispatch(
            head.operation().id().clone(),
        )),
        Some(deadline) => Ok(SyncDeliveryDecision::WaitUntil(deadline)),
    }
}

impl SyncRetryPolicy {
    pub fn new(
        base_delay_seconds: u64,
        maximum_delay_seconds: u64,
    ) -> Result<Self, SyncRetryPolicyError> {
        if base_delay_seconds == 0 {
            return Err(SyncRetryPolicyError::ZeroBaseDelay);
        }
        if maximum_delay_seconds < base_delay_seconds {
            return Err(SyncRetryPolicyError::MaximumBelowBase);
        }
        Ok(Self {
            base_delay_seconds,
            maximum_delay_seconds,
        })
    }

    /// Returns the delay for a one-based attempt number; attempt zero is invalid.
    pub fn delay_seconds_for_attempt(&self, attempt: u32) -> Option<u64> {
        let exponent = attempt.checked_sub(1)?;
        let multiplier = 1_u64.checked_shl(exponent).unwrap_or(u64::MAX);
        Some(
            self.base_delay_seconds
                .saturating_mul(multiplier)
                .min(self.maximum_delay_seconds),
        )
    }
}

/// Durable local outbox contract for offline-first synchronization.
///
/// Adapter requirements:
/// - enqueue is idempotent by (scope, operation_id). The operation's embedded
///   scope must equal the scope argument; a mismatch must be rejected without
///   writing. The same ID and identical payload returns AlreadyQueued; reusing
///   an ID with a different payload must return an error and must not overwrite
///   the original.
/// - pending returns only unacknowledged, non-conflicted operations in stable
///   order, each carrying exactly the requested scope. An operation remains
///   pending after interruption until acknowledged or explicitly conflicted.
/// - acknowledge affects only the matching operation in the supplied scope.
///   Repeating an acknowledgement for an already acknowledged operation is an
///   idempotent success: it must not change the stored terminal state. Unknown,
///   foreign-scope, or conflicted operations must not mutate data and are
///   rejected.
/// - mark_conflict durably records the conflict and removes the operation from
///   automatic retry. Conflict resolution is a separate explicit action.
/// - Every method isolates data by the complete user + organization scope; a
///   scope mismatch is a rejected request, never a cross-scope lookup.
pub trait OfflineSyncQueuePort<T: ApplicationTransaction, Payload> {
    type Error;

    fn enqueue(
        &self,
        transaction: &mut T,
        scope: &LocalStorageScope,
        operation: SyncOperation<Payload>,
    ) -> Result<SyncEnqueueOutcome, Self::Error>;

    fn pending(
        &self,
        transaction: &mut T,
        scope: &LocalStorageScope,
        limit: usize,
    ) -> Result<Vec<SyncOperation<Payload>>, Self::Error>;

    /// Loads pending operations with their persisted retry metadata and optional
    /// delivery-lease expiry. Owner tokens must never be exposed in queue snapshots.
    /// Entries retain the same stable enqueue order as pending.
    fn pending_entries(
        &self,
        transaction: &mut T,
        scope: &LocalStorageScope,
        limit: usize,
    ) -> Result<Vec<SyncQueueEntry<Payload>>, Self::Error>;

    /// Reads the durable lifecycle phase for an operation, including terminal rows.
    ///
    /// Adapters that cannot inspect terminal rows safely return None. Recovery
    /// treats that result conservatively and pauses instead of assuming success.
    fn operation_phase(
        &self,
        _transaction: &mut T,
        _scope: &LocalStorageScope,
        _operation_id: &SyncOperationId,
    ) -> Result<Option<SyncOperationPhaseKind>, Self::Error> {
        Ok(None)
    }

    /// Durably records one delivery attempt for an unclaimed pending operation.
    ///
    /// Attempt timestamps are Unix seconds and must never move backwards for
    /// one operation. The increment and timestamp update are atomic. This
    /// legacy operation must reject rows currently held by a delivery lease;
    /// lease-aware workers use claim_delivery instead.
    fn record_attempt(
        &self,
        transaction: &mut T,
        scope: &LocalStorageScope,
        operation_id: &SyncOperationId,
        attempted_at: i64,
    ) -> Result<u32, Self::Error>;

    /// Atomically claims the oldest pending operation when no live lease
    /// exists. The attempt timestamp and counter must be committed with the
    /// claim before any network request begins. Returns false when another
    /// worker owns it, it is not the FIFO head, or it is not pending.
    fn claim_delivery(
        &self,
        transaction: &mut T,
        scope: &LocalStorageScope,
        lease: &SyncDeliveryLease,
        claimed_at: i64,
    ) -> Result<bool, Self::Error>;

    /// Persists a server retry hint as an absolute deadline and releases
    /// this exact live lease atomically. Implementations must reject stale owners.
    fn schedule_retry_claimed(
        &self,
        transaction: &mut T,
        scope: &LocalStorageScope,
        lease: &SyncDeliveryLease,
        response_received_at: i64,
        retry_after_seconds: Option<u64>,
    ) -> Result<(), Self::Error>;

    /// Applies a successful server outcome only if this exact lease is still
    /// live and owned by the caller.
    fn acknowledge_claimed(
        &self,
        transaction: &mut T,
        scope: &LocalStorageScope,
        lease: &SyncDeliveryLease,
        acknowledged_at: i64,
    ) -> Result<(), Self::Error>;

    /// Applies a conflict outcome only if this exact lease is still live and
    /// owned by the caller.
    fn mark_conflict_claimed(
        &self,
        transaction: &mut T,
        scope: &LocalStorageScope,
        conflict: SyncConflict,
        lease: &SyncDeliveryLease,
        conflicted_at: i64,
    ) -> Result<(), Self::Error>;

    /// Permanently rejects an operation only while this exact lease is live.
    /// Rejected operations are terminal and must leave automatic retry.
    fn mark_rejected_claimed(
        &self,
        transaction: &mut T,
        scope: &LocalStorageScope,
        operation_id: &SyncOperationId,
        code: SyncServerRejectionCode,
        lease: &SyncDeliveryLease,
        rejected_at: i64,
    ) -> Result<(), Self::Error>;

    fn acknowledge(
        &self,
        transaction: &mut T,
        scope: &LocalStorageScope,
        acknowledgement: SyncAcknowledgement,
    ) -> Result<(), Self::Error>;

    fn mark_conflict(
        &self,
        transaction: &mut T,
        scope: &LocalStorageScope,
        conflict: SyncConflict,
    ) -> Result<(), Self::Error>;

    /// Persists an explicit conflict decision. A replacement operation and its
    /// resolution record must be committed atomically by the adapter.
    fn resolve_conflict(
        &self,
        transaction: &mut T,
        scope: &LocalStorageScope,
        resolution: SyncConflictResolution<Payload>,
        resolved_at: i64,
    ) -> Result<SyncConflictResolutionOutcome, Self::Error>;
}

/// Result of recording a conflict resolution decision.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum SyncConflictResolutionOutcome {
    Resolved,
    AlreadyResolved,
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{ApplicationContext, OrganizationId, RequestId, UserId};

    fn scope() -> LocalStorageScope {
        let context = ApplicationContext::new(
            UserId::parse("sync-user").unwrap(),
            OrganizationId::parse("sync-org").unwrap(),
            RequestId::parse("sync-request").unwrap(),
        );
        LocalStorageScope::from_context(&context)
    }

    #[test]
    fn sync_operation_id_rejects_blank_values() {
        assert!(SyncOperationId::parse("  ").is_err());
    }

    #[test]
    fn pending_operation_keeps_its_stable_id_scope_and_payload() {
        let operation = SyncOperation::new(
            SyncOperationId::parse("op-001").unwrap(),
            scope(),
            "measurement:temperature=22.5",
        );
        assert_eq!(operation.id().as_str(), "op-001");
        assert_eq!(operation.scope(), &scope());
        assert_eq!(operation.payload(), &"measurement:temperature=22.5");
    }

    #[test]
    fn canonical_payload_metadata_calculates_sha256_from_supplied_bytes() {
        let digest = SyncPayloadDigest::sha256(b"abc");
        assert_eq!(
            digest.as_bytes(),
            &[
                0xba, 0x78, 0x16, 0xbf, 0x8f, 0x01, 0xcf, 0xea, 0x41, 0x41, 0x40, 0xde, 0x5d, 0xae,
                0x22, 0x23, 0xb0, 0x03, 0x61, 0xa3, 0x96, 0x17, 0x7a, 0x9c, 0xb4, 0x10, 0xff, 0x61,
                0xf2, 0x00, 0x15, 0xad,
            ]
        );

        let metadata = SyncPayloadMetadata::from_canonical_bytes(
            "measurement",
            1,
            "sha256",
            "measurement-utf8-v1",
            b"abc",
        )
        .unwrap();
        assert_eq!(metadata.digest(), &digest);
        assert_eq!(metadata.canonicalization(), "measurement-utf8-v1");
    }

    #[test]
    fn versioned_operation_can_pin_digest_calculated_from_canonical_bytes() {
        let operation = SyncOperation::new_versioned_from_canonical_bytes(
            SyncOperationId::parse("canonical-op-1").unwrap(),
            scope(),
            "abc",
            "measurement",
            1,
            "measurement-utf8-v1",
            b"abc",
        )
        .unwrap();

        assert_eq!(
            operation.payload_metadata().unwrap().digest(),
            &SyncPayloadDigest::sha256(b"abc")
        );
        assert_eq!(
            operation
                .payload_metadata()
                .unwrap()
                .canonical_payload_bytes(),
            Some(b"abc".as_slice())
        );
        assert!(operation
            .payload_metadata()
            .unwrap()
            .canonical_bytes_verified());
    }

    #[test]
    fn canonical_payload_metadata_rejects_unimplemented_digest_algorithms() {
        assert_eq!(
            SyncPayloadMetadata::from_canonical_bytes(
                "measurement",
                1,
                "blake3",
                "measurement-utf8-v1",
                b"abc",
            ),
            Err(SyncPayloadMetadataError::InvalidDigestAlgorithm)
        );
    }

    #[test]
    fn versioned_sync_operation_pins_payload_schema_and_digest_metadata() {
        let digest = SyncPayloadDigest::new([7; 32]);
        let metadata =
            SyncPayloadMetadata::new("measurement", 3, "sha256", "json-c14n-v1", digest).unwrap();
        let operation = SyncOperation::new_versioned(
            SyncOperationId::parse("versioned-op-1").unwrap(),
            scope(),
            "measurement:temperature=22.5",
            metadata.clone(),
        );

        assert_eq!(operation.payload_metadata(), Some(&metadata));
        assert_eq!(operation.payload_metadata().unwrap().schema_version(), 3);
        assert_eq!(
            operation.payload_metadata().unwrap().payload_kind(),
            "measurement"
        );
        assert_eq!(operation.payload_metadata().unwrap().digest(), &digest);
    }

    #[test]
    fn versioned_sync_operation_rejects_missing_or_invalid_schema_metadata() {
        assert_eq!(
            SyncPayloadMetadata::new(
                "",
                1,
                "sha256",
                "json-c14n-v1",
                SyncPayloadDigest::new([1; 32])
            ),
            Err(SyncPayloadMetadataError::InvalidPayloadKind)
        );
        assert_eq!(
            SyncPayloadMetadata::new(
                "measurement",
                0,
                "sha256",
                "json-c14n-v1",
                SyncPayloadDigest::new([1; 32])
            ),
            Err(SyncPayloadMetadataError::InvalidSchemaVersion)
        );
        assert_eq!(
            SyncPayloadMetadata::new(
                "measurement",
                1,
                "",
                "json-c14n-v1",
                SyncPayloadDigest::new([1; 32])
            ),
            Err(SyncPayloadMetadataError::InvalidDigestAlgorithm)
        );
        assert_eq!(
            SyncPayloadMetadata::new(
                "measurement",
                1,
                "sha256",
                " ",
                SyncPayloadDigest::new([1; 32])
            ),
            Err(SyncPayloadMetadataError::InvalidCanonicalization)
        );
    }

    #[test]
    fn sync_queue_entry_requires_consistent_retry_metadata() {
        let operation = SyncOperation::new(
            SyncOperationId::parse("entry-1").unwrap(),
            scope(),
            "payload",
        );
        let fresh = SyncQueueEntry::new(operation.clone(), 0, None).unwrap();
        assert_eq!(fresh.attempt_count(), 0);
        assert_eq!(fresh.last_attempt_at(), None);
        assert!(matches!(
            SyncQueueEntry::new(operation.clone(), 0, Some(10)),
            Err(SyncQueueEntryError::InvalidAttemptMetadata)
        ));
        assert!(matches!(
            SyncQueueEntry::new(operation.clone(), 2, None),
            Err(SyncQueueEntryError::InvalidAttemptMetadata)
        ));
        assert!(matches!(
            SyncQueueEntry::new(operation, 1, Some(-1)),
            Err(SyncQueueEntryError::InvalidAttemptMetadata)
        ));
    }
    #[test]
    fn sync_queue_entry_calculates_retry_deadline_from_persisted_metadata() {
        let operation = SyncOperation::new(
            SyncOperationId::parse("retry-deadline").unwrap(),
            scope(),
            "payload",
        );
        let policy = SyncRetryPolicy::new(5, 30).unwrap();

        let fresh = SyncQueueEntry::new(operation.clone(), 0, None).unwrap();
        assert_eq!(fresh.next_retry_at(&policy), Ok(None));

        let first_retry = SyncQueueEntry::new(operation.clone(), 1, Some(100)).unwrap();
        assert_eq!(first_retry.next_retry_at(&policy), Ok(Some(105)));

        let second_retry = SyncQueueEntry::new(operation.clone(), 2, Some(100)).unwrap();
        assert_eq!(second_retry.next_retry_at(&policy), Ok(Some(110)));

        let capped_retry = SyncQueueEntry::new(operation, 5, Some(100)).unwrap();
        assert_eq!(capped_retry.next_retry_at(&policy), Ok(Some(130)));
    }

    #[test]
    fn sync_queue_entry_rejects_retry_deadline_timestamp_overflow() {
        let operation = SyncOperation::new(
            SyncOperationId::parse("retry-overflow").unwrap(),
            scope(),
            "payload",
        );
        let entry = SyncQueueEntry::new(operation, 1, Some(i64::MAX - 2)).unwrap();
        let policy = SyncRetryPolicy::new(5, 30).unwrap();

        assert_eq!(
            entry.next_retry_at(&policy),
            Err(SyncQueueEntryError::RetryDeadlineOverflow)
        );
    }

    #[test]
    fn sync_queue_entry_is_due_only_when_retry_deadline_has_arrived() {
        let operation = SyncOperation::new(
            SyncOperationId::parse("due-check").unwrap(),
            scope(),
            "payload",
        );
        let policy = SyncRetryPolicy::new(5, 30).unwrap();

        let fresh = SyncQueueEntry::new(operation.clone(), 0, None).unwrap();
        assert_eq!(fresh.is_due_at(0, &policy), Ok(true));

        let attempted = SyncQueueEntry::new(operation, 2, Some(100)).unwrap();
        assert_eq!(attempted.is_due_at(109, &policy), Ok(false));
        assert_eq!(attempted.is_due_at(110, &policy), Ok(true));
        assert_eq!(attempted.is_due_at(111, &policy), Ok(true));
    }

    #[test]
    fn sync_queue_entry_rejects_negative_current_timestamp() {
        let operation = SyncOperation::new(
            SyncOperationId::parse("negative-now").unwrap(),
            scope(),
            "payload",
        );
        let fresh = SyncQueueEntry::new(operation, 0, None).unwrap();
        let policy = SyncRetryPolicy::new(5, 30).unwrap();

        assert_eq!(
            fresh.is_due_at(-1, &policy),
            Err(SyncQueueEntryError::InvalidCurrentTimestamp)
        );
    }

    #[test]
    fn acknowledgement_identifies_exactly_one_operation() {
        let acknowledgement = SyncAcknowledgement::new(SyncOperationId::parse("op-002").unwrap());
        assert_eq!(acknowledgement.operation_id().as_str(), "op-002");
    }

    #[test]
    fn conflict_preserves_operation_identity_and_conflict_kind() {
        let conflict = SyncConflict::new(
            SyncOperationId::parse("op-003").unwrap(),
            SyncConflictKind::ConcurrentModification,
        );
        assert_eq!(conflict.operation_id().as_str(), "op-003");
        assert_eq!(conflict.kind(), SyncConflictKind::ConcurrentModification);
    }

    #[test]
    fn lifecycle_records_attempts_without_leaving_pending_state() {
        let mut lifecycle = SyncOperationLifecycle::pending();
        lifecycle.record_attempt(100).unwrap();
        lifecycle.record_attempt(120).unwrap();
        assert_eq!(lifecycle.attempt_count(), 2);
        assert_eq!(lifecycle.last_attempt_at(), Some(120));
        assert!(lifecycle.is_retryable());
    }

    #[test]
    fn lifecycle_rejects_attempt_timestamps_that_move_backwards() {
        let mut lifecycle = SyncOperationLifecycle::pending();
        lifecycle.record_attempt(120).unwrap();
        assert_eq!(
            lifecycle.record_attempt(119),
            Err(SyncLifecycleError::TimestampRegression)
        );
    }

    #[test]
    fn acknowledged_operation_is_terminal_and_not_retryable() {
        let mut lifecycle = SyncOperationLifecycle::pending();
        lifecycle.record_attempt(100).unwrap();
        lifecycle.acknowledge(110).unwrap();
        assert_eq!(
            lifecycle.phase(),
            SyncOperationPhase::Acknowledged { at: 110 }
        );
        assert!(!lifecycle.is_retryable());
        assert_eq!(
            lifecycle.record_attempt(120),
            Err(SyncLifecycleError::AlreadyTerminal)
        );
    }

    #[test]
    fn conflict_is_terminal_and_retains_its_reason() {
        let mut lifecycle = SyncOperationLifecycle::pending();
        lifecycle.record_attempt(100).unwrap();
        lifecycle
            .mark_conflicted(SyncConflictKind::PermissionRevoked, 105)
            .unwrap();
        assert_eq!(
            lifecycle.phase(),
            SyncOperationPhase::Conflicted {
                kind: SyncConflictKind::PermissionRevoked,
                at: 105
            }
        );
        assert!(!lifecycle.is_retryable());
    }

    #[test]
    fn permanent_rejection_is_terminal_and_retains_its_reason() {
        let mut lifecycle = SyncOperationLifecycle::pending();
        lifecycle.record_attempt(100).unwrap();
        lifecycle
            .mark_rejected(SyncServerRejectionCode::InvalidEnvelope, 105)
            .unwrap();
        assert_eq!(
            lifecycle.phase(),
            SyncOperationPhase::Rejected {
                code: SyncServerRejectionCode::InvalidEnvelope,
                at: 105
            }
        );
        assert!(!lifecycle.is_retryable());
        assert_eq!(
            lifecycle.record_attempt(120),
            Err(SyncLifecycleError::AlreadyTerminal)
        );
    }

    #[test]
    fn terminal_transition_requires_an_attempt_and_non_regressing_time() {
        let mut untouched = SyncOperationLifecycle::pending();
        assert_eq!(
            untouched.acknowledge(10),
            Err(SyncLifecycleError::NoAttemptRecorded)
        );

        let mut attempted = SyncOperationLifecycle::pending();
        attempted.record_attempt(20).unwrap();
        assert_eq!(
            attempted.acknowledge(19),
            Err(SyncLifecycleError::TimestampRegression)
        );
        assert!(attempted.is_retryable());
    }

    #[test]
    fn attempt_counter_overflow_does_not_change_lifecycle_state() {
        let mut lifecycle = SyncOperationLifecycle::pending();
        lifecycle.attempts = u32::MAX;
        assert_eq!(
            lifecycle.record_attempt(100),
            Err(SyncLifecycleError::AttemptCounterOverflow)
        );
        assert_eq!(lifecycle.attempt_count(), u32::MAX);
        assert_eq!(lifecycle.last_attempt_at(), None);
        assert!(lifecycle.is_retryable());
    }

    #[test]
    fn acknowledged_and_conflicted_states_cannot_transition_into_each_other() {
        let mut acknowledged = SyncOperationLifecycle::pending();
        acknowledged.record_attempt(100).unwrap();
        acknowledged.acknowledge(110).unwrap();
        assert_eq!(
            acknowledged.mark_conflicted(SyncConflictKind::DeletedRemotely, 120),
            Err(SyncLifecycleError::AlreadyTerminal)
        );

        let mut conflicted = SyncOperationLifecycle::pending();
        conflicted.record_attempt(100).unwrap();
        conflicted
            .mark_conflicted(SyncConflictKind::PermissionRevoked, 110)
            .unwrap();
        assert_eq!(
            conflicted.acknowledge(120),
            Err(SyncLifecycleError::AlreadyTerminal)
        );
    }

    #[test]
    fn retry_policy_uses_exponential_delay_and_caps_it() {
        let policy = SyncRetryPolicy::new(5, 30).unwrap();
        assert_eq!(policy.delay_seconds_for_attempt(1), Some(5));
        assert_eq!(policy.delay_seconds_for_attempt(2), Some(10));
        assert_eq!(policy.delay_seconds_for_attempt(3), Some(20));
        assert_eq!(policy.delay_seconds_for_attempt(4), Some(30));
        assert_eq!(policy.delay_seconds_for_attempt(5), Some(30));
    }

    #[test]
    fn server_retry_after_is_a_minimum_and_never_shortens_local_backoff() {
        let policy = SyncRetryPolicy::new(5, 30).unwrap();
        let operation = SyncOperation::new(
            SyncOperationId::parse("retry-after-op").unwrap(),
            scope(),
            "payload",
        );
        let entry = SyncQueueEntry::new(operation, 2, Some(100)).unwrap();

        assert_eq!(
            entry.next_retry_at_with_minimum_delay(&policy, None),
            Ok(Some(110))
        );
        assert_eq!(
            entry.next_retry_at_with_minimum_delay(&policy, Some(3)),
            Ok(Some(110)),
            "a shorter server hint must not shorten exponential backoff"
        );
        assert_eq!(
            entry.next_retry_at_with_minimum_delay(&policy, Some(20)),
            Ok(Some(120)),
            "a longer server hint must be respected"
        );
        assert_eq!(
            entry.next_retry_at_with_minimum_delay(&policy, Some(u64::MAX)),
            Err(SyncQueueEntryError::RetryDeadlineOverflow),
            "an unrepresentable server hint must fail closed"
        );
    }

    #[test]
    fn retry_policy_rejects_zero_attempt_and_invalid_bounds() {
        assert_eq!(
            SyncRetryPolicy::new(0, 30),
            Err(SyncRetryPolicyError::ZeroBaseDelay)
        );
        assert_eq!(
            SyncRetryPolicy::new(10, 5),
            Err(SyncRetryPolicyError::MaximumBelowBase)
        );
        let policy = SyncRetryPolicy::new(5, 30).unwrap();
        assert_eq!(policy.delay_seconds_for_attempt(0), None);
    }

    #[test]
    fn retry_policy_caps_extreme_attempt_counts_without_overflow() {
        let policy = SyncRetryPolicy::new(5, 300).unwrap();
        assert_eq!(policy.delay_seconds_for_attempt(u32::MAX), Some(300));
    }
}

#[cfg(test)]
mod idempotent_apply_contract_tests {
    use super::*;
    use crate::{ApplicationContext, OrganizationId, RequestId, UserId};

    fn context(user: &str, organization: &str) -> ApplicationContext {
        ApplicationContext::new(
            UserId::parse(user).unwrap(),
            OrganizationId::parse(organization).unwrap(),
            RequestId::parse("idempotency-request").unwrap(),
        )
    }

    fn scope() -> LocalStorageScope {
        LocalStorageScope::from_context(&context("sync-user", "sync-org"))
    }

    fn operation(user: &str, organization: &str, id: &str) -> SyncOperation<&'static str> {
        let scope = LocalStorageScope::from_context(&context(user, organization));
        SyncOperation::new(
            SyncOperationId::parse(id).unwrap(),
            scope,
            "measurement:temperature=22.5",
        )
    }

    #[test]
    fn payload_digest_preserves_fixed_sha256_bytes() {
        let bytes = [7_u8; 32];
        let digest = SyncPayloadDigest::new(bytes);
        assert_eq!(digest.as_bytes(), &bytes);
    }

    #[test]
    fn apply_request_accepts_operation_in_verified_user_and_org_scope() {
        let ctx = context("user-a", "org-a");
        let request = SyncApplyRequest::new(
            ctx,
            operation("user-a", "org-a", "op-001"),
            SyncPayloadDigest::new([1; 32]),
        )
        .unwrap();

        assert_eq!(request.context().user_id().as_str(), "user-a");
        assert_eq!(request.operation().id().as_str(), "op-001");
        assert_eq!(request.payload_digest().as_bytes(), &[1; 32]);
    }

    #[test]
    fn apply_request_rejects_foreign_user_or_organization_scope() {
        let result = SyncApplyRequest::new(
            context("user-a", "org-a"),
            operation("user-b", "org-a", "op-002"),
            SyncPayloadDigest::new([2; 32]),
        );

        assert_eq!(result, Err(SyncApplyRequestError::ScopeMismatch));
    }

    #[test]
    fn receipt_retains_operation_digest_and_server_revision() {
        let receipt = SyncApplyReceipt::new(
            scope(),
            SyncOperationId::parse("op-003").unwrap(),
            SyncPayloadDigest::new([3; 32]),
            42,
            1_800_000_000,
        );

        assert_eq!(receipt.operation_id().as_str(), "op-003");
        assert_eq!(receipt.payload_digest().as_bytes(), &[3; 32]);
        assert_eq!(receipt.server_revision(), 42);
        assert_eq!(receipt.acknowledged_at(), 1_800_000_000);
    }

    #[test]
    fn apply_outcomes_distinguish_first_delivery_from_safe_replay() {
        let receipt = SyncApplyReceipt::new(
            scope(),
            SyncOperationId::parse("op-004").unwrap(),
            SyncPayloadDigest::new([4; 32]),
            8,
            1_800_000_010,
        );

        assert_eq!(
            SyncApplyOutcome::Applied(receipt.clone()),
            SyncApplyOutcome::Applied(receipt.clone())
        );
        assert_eq!(
            SyncApplyOutcome::AlreadyApplied(receipt.clone()).receipt(),
            Some(&receipt)
        );
        assert!(SyncApplyOutcome::PayloadMismatch.is_rejected());
        assert_eq!(SyncApplyOutcome::PayloadMismatch.receipt(), None);
        assert!(!SyncApplyOutcome::AlreadyApplied(receipt).is_rejected());
    }
}

#[cfg(test)]
mod sync_transport_envelope_tests {
    use super::*;
    use crate::{OrganizationId, RequestId, UserId};

    fn context() -> ApplicationContext {
        ApplicationContext::new(
            UserId::parse("transport-user").unwrap(),
            OrganizationId::parse("transport-org").unwrap(),
            RequestId::parse("transport-request").unwrap(),
        )
    }

    fn apply_request() -> SyncApplyRequest<&'static str> {
        let context = context();
        let scope = LocalStorageScope::from_context(&context);
        let digest = SyncPayloadDigest::sha256(b"measurement:temperature=22.5");
        let metadata = SyncPayloadMetadata::from_canonical_bytes(
            "measurement",
            1,
            "sha256",
            "measurement-utf8-v1",
            b"measurement:temperature=22.5",
        )
        .unwrap();
        let operation = SyncOperation::new_versioned(
            SyncOperationId::parse("transport-op-1").unwrap(),
            scope,
            "measurement:temperature=22.5",
            metadata,
        );
        SyncApplyRequest::new(context, operation, digest).unwrap()
    }

    #[test]
    fn transport_envelope_carries_versioned_operation_without_user_identity() {
        let envelope: SyncTransportEnvelope = SyncTransportEnvelope::from_apply_request(
            apply_request(),
            SyncProtocolVersion::CURRENT,
            1,
            Some(17),
        )
        .unwrap();

        assert_eq!(envelope.protocol_version(), SyncProtocolVersion::CURRENT);
        assert_eq!(envelope.organization_id().as_str(), "transport-org");
        assert_eq!(envelope.operation_id().as_str(), "transport-op-1");
        assert_eq!(envelope.payload_schema_version(), 1);
        assert_eq!(envelope.payload_kind(), "measurement");
        assert_eq!(envelope.digest_algorithm(), "sha256");
        assert_eq!(envelope.canonicalization(), "measurement-utf8-v1");
        assert_eq!(envelope.validate_payload_digest(), Ok(()));
        assert_eq!(envelope.expected_revision(), Some(17));
        assert_eq!(
            envelope.payload_digest(),
            &SyncPayloadDigest::sha256(b"measurement:temperature=22.5")
        );
        assert_eq!(
            envelope.canonical_payload_bytes(),
            b"measurement:temperature=22.5",
            "the wire envelope must carry the exact bytes whose digest is pinned",
        );
    }

    #[test]
    fn transport_envelope_must_match_the_server_capability_document_before_dispatch() {
        use crate::sync_capabilities::{
            SyncCapabilityDocument, SyncDigestCapability, SyncPayloadSchemaCapability,
        };

        let envelope = SyncTransportEnvelope::from_apply_request(
            apply_request(),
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

        assert_eq!(
            envelope.validate_against_capabilities(&capabilities),
            Ok(())
        );
    }

    #[test]
    fn transport_envelope_rejects_unadvertised_schema_and_digest_pair() {
        use crate::sync_capabilities::{
            SyncCapabilityDocument, SyncDigestCapability, SyncPayloadSchemaCapability,
        };

        let envelope = SyncTransportEnvelope::from_apply_request(
            apply_request(),
            SyncProtocolVersion::CURRENT,
            1,
            None,
        )
        .unwrap();
        let capabilities = SyncCapabilityDocument::new(
            1,
            vec![1],
            vec![SyncPayloadSchemaCapability::new("measurement", vec![2]).unwrap()],
            false,
            1,
            1024,
            128,
            vec![SyncDigestCapability::new("sha256", "other-canonicalization").unwrap()],
            vec!["per-item-results".into()],
        )
        .unwrap();

        assert_eq!(
            envelope.validate_against_capabilities(&capabilities),
            Err(SyncTransportEnvelopeCapabilityError::UnsupportedPayloadSchema)
        );
    }

    #[test]
    fn transport_envelope_rejects_unadvertised_digest_pair_and_oversized_payload() {
        use crate::sync_capabilities::{
            SyncCapabilityDocument, SyncDigestCapability, SyncPayloadSchemaCapability,
        };

        let envelope = SyncTransportEnvelope::from_apply_request(
            apply_request(),
            SyncProtocolVersion::CURRENT,
            1,
            None,
        )
        .unwrap();
        let schema = || SyncPayloadSchemaCapability::new("measurement", vec![1]).unwrap();
        let features = || vec!["per-item-results".into()];
        let wrong_digest = SyncCapabilityDocument::new(
            1,
            vec![1],
            vec![schema()],
            false,
            1,
            1024,
            128,
            vec![SyncDigestCapability::new("sha256", "other-canonicalization").unwrap()],
            features(),
        )
        .unwrap();
        assert_eq!(
            envelope.validate_against_capabilities(&wrong_digest),
            Err(SyncTransportEnvelopeCapabilityError::UnsupportedDigestCanonicalization)
        );

        let too_small = SyncCapabilityDocument::new(
            1,
            vec![1],
            vec![schema()],
            false,
            1,
            1024,
            1,
            vec![SyncDigestCapability::new("sha256", "measurement-utf8-v1").unwrap()],
            features(),
        )
        .unwrap();
        assert_eq!(
            envelope.validate_against_capabilities(&too_small),
            Err(SyncTransportEnvelopeCapabilityError::PayloadTooLarge)
        );
    }

    #[test]
    fn transport_envelope_dispatch_validation_checks_capabilities_and_received_digest_together() {
        use crate::sync_capabilities::{
            SyncCapabilityDocument, SyncDigestCapability, SyncPayloadSchemaCapability,
        };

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
        let mut envelope = SyncTransportEnvelope::from_apply_request(
            apply_request(),
            SyncProtocolVersion::CURRENT,
            1,
            None,
        )
        .unwrap();

        assert_eq!(envelope.validate_for_dispatch(&capabilities), Ok(()));

        envelope.canonical_payload_bytes[0] ^= 1;
        assert_eq!(
            envelope.validate_for_dispatch(&capabilities),
            Err(SyncTransportEnvelopeValidationError::Integrity(
                SyncTransportEnvelopeIntegrityError::PayloadDigestMismatch
            ))
        );
    }

    #[test]
    fn transport_envelope_detects_received_canonical_bytes_changed_after_construction() {
        let mut envelope = SyncTransportEnvelope::from_apply_request(
            apply_request(),
            SyncProtocolVersion::CURRENT,
            1,
            None,
        )
        .unwrap();
        envelope.canonical_payload_bytes[0] ^= 1;

        assert_eq!(
            envelope.validate_payload_digest(),
            Err(SyncTransportEnvelopeIntegrityError::PayloadDigestMismatch),
        );
    }

    #[test]
    fn transport_envelope_rejects_unsupported_protocol_version() {
        assert_eq!(
            SyncProtocolVersion::parse(2),
            Err(SyncProtocolVersionError::UnsupportedVersion)
        );
    }

    #[test]
    fn transport_envelope_rejects_schema_or_digest_that_differs_from_pinned_operation() {
        let context = ApplicationContext::new(
            UserId::parse("transport-user").unwrap(),
            OrganizationId::parse("transport-org").unwrap(),
            RequestId::parse("transport-request").unwrap(),
        );
        let digest = SyncPayloadDigest::sha256(b"measurement:temperature=22.5");
        let metadata = SyncPayloadMetadata::from_canonical_bytes(
            "measurement",
            3,
            "sha256",
            "measurement-utf8-v1",
            b"measurement:temperature=22.5",
        )
        .unwrap();
        let operation = SyncOperation::new_versioned(
            SyncOperationId::parse("transport-op-pinned").unwrap(),
            LocalStorageScope::from_context(&context),
            "measurement:temperature=22.5",
            metadata,
        );
        let request = SyncApplyRequest::new(context, operation, digest).unwrap();

        assert_eq!(
            SyncTransportEnvelope::from_apply_request(
                request.clone(),
                SyncProtocolVersion::CURRENT,
                2,
                None,
            ),
            Err(SyncTransportEnvelopeError::PinnedPayloadMetadataMismatch)
        );
        assert_eq!(
            SyncTransportEnvelope::from_apply_request(
                request,
                SyncProtocolVersion::CURRENT,
                3,
                None,
            )
            .unwrap()
            .payload_schema_version(),
            3
        );
    }

    #[test]
    fn transport_envelope_rejects_metadata_without_verified_canonical_bytes() {
        let context = context();
        let digest = SyncPayloadDigest::sha256(b"measurement:temperature=22.5");
        let metadata =
            SyncPayloadMetadata::new("measurement", 1, "sha256", "measurement-utf8-v1", digest)
                .unwrap();
        let operation = SyncOperation::new_versioned(
            SyncOperationId::parse("unverified-canonical-op").unwrap(),
            LocalStorageScope::from_context(&context),
            "measurement:temperature=22.5",
            metadata,
        );
        let request = SyncApplyRequest::new(context, operation, digest).unwrap();

        assert_eq!(
            SyncTransportEnvelope::from_apply_request(
                request,
                SyncProtocolVersion::CURRENT,
                1,
                None,
            ),
            Err(SyncTransportEnvelopeError::UnverifiedCanonicalPayload)
        );
    }

    #[test]
    fn transport_envelope_rejects_legacy_operation_without_pinned_metadata() {
        let context = context();
        let operation = SyncOperation::new(
            SyncOperationId::parse("legacy-transport-op").unwrap(),
            LocalStorageScope::from_context(&context),
            "legacy-payload",
        );
        let request =
            SyncApplyRequest::new(context, operation, SyncPayloadDigest::new([4; 32])).unwrap();

        assert_eq!(
            SyncTransportEnvelope::from_apply_request(
                request,
                SyncProtocolVersion::CURRENT,
                1,
                None,
            ),
            Err(SyncTransportEnvelopeError::MissingPinnedPayloadMetadata)
        );
    }

    #[test]
    fn transport_envelope_rejects_zero_payload_schema_version() {
        assert_eq!(
            SyncTransportEnvelope::from_apply_request(
                apply_request(),
                SyncProtocolVersion::CURRENT,
                0,
                None,
            ),
            Err(SyncTransportEnvelopeError::InvalidPayloadSchemaVersion)
        );
    }

    #[test]
    fn transport_envelope_rejects_zero_protocol_version() {
        assert_eq!(
            SyncProtocolVersion::parse(0),
            Err(SyncProtocolVersionError::InvalidVersion)
        );
    }
}

#[cfg(test)]
mod conflict_resolution_contract_tests {
    use super::*;
    use crate::{ApplicationContext, OrganizationId, RequestId, UserId};

    fn scope(user: &str, organization: &str) -> LocalStorageScope {
        let context = ApplicationContext::new(
            UserId::parse(user).unwrap(),
            OrganizationId::parse(organization).unwrap(),
            RequestId::parse("conflict-resolution-request").unwrap(),
        );
        LocalStorageScope::from_context(&context)
    }

    fn operation(
        id: &str,
        user: &str,
        organization: &str,
        payload: &'static str,
    ) -> SyncOperation<&'static str> {
        SyncOperation::new(
            SyncOperationId::parse(id).unwrap(),
            scope(user, organization),
            payload,
        )
    }

    #[test]
    fn conflict_retry_requires_a_new_operation_id_and_preserves_the_original_reference() {
        let conflicted = operation("original-1", "user-a", "org-a", "old-value");
        let replacement = operation("replacement-1", "user-a", "org-a", "merged-value");

        let resolution =
            SyncConflictResolution::retry_with_replacement(&conflicted, replacement).unwrap();

        assert_eq!(resolution.conflicted_operation_id(), conflicted.id());
        assert_eq!(
            resolution.replacement().unwrap().id().as_str(),
            "replacement-1"
        );
        assert_eq!(resolution.replacement().unwrap().payload(), &"merged-value");
    }

    #[test]
    fn conflict_retry_rejects_reusing_the_conflicted_operation_id() {
        let conflicted = operation("same-id", "user-a", "org-a", "original");
        let replacement = operation("same-id", "user-a", "org-a", "changed");

        assert_eq!(
            SyncConflictResolution::retry_with_replacement(&conflicted, replacement),
            Err(SyncConflictResolutionError::ReusedOperationId)
        );
    }

    #[test]
    fn conflict_retry_rejects_a_replacement_from_another_scope() {
        let conflicted = operation("original-2", "user-a", "org-a", "original");
        let replacement = operation("replacement-2", "user-b", "org-a", "merged");

        assert_eq!(
            SyncConflictResolution::retry_with_replacement(&conflicted, replacement),
            Err(SyncConflictResolutionError::ScopeMismatch)
        );
    }

    #[test]
    fn conflict_discard_retains_the_original_operation_reference() {
        let conflicted = operation("original-3", "user-a", "org-a", "original");
        let resolution = SyncConflictResolution::<&'static str>::discard_local(&conflicted);

        assert_eq!(resolution.conflicted_operation_id(), conflicted.id());
        assert!(resolution.replacement().is_none());
        assert!(resolution.discards_local_change());
    }
}

/// Stable conflict codes returned by the synchronization server.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum SyncServerConflictCode {
    ConcurrentModification,
    DeletedRemotely,
    PermissionRevoked,
}

/// Conflict details returned when the server cannot apply an operation safely.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct SyncServerConflict {
    operation_id: SyncOperationId,
    code: SyncServerConflictCode,
    current_revision: Option<u64>,
    conflict_reference: Option<String>,
}

impl SyncServerConflict {
    pub fn new(
        operation_id: SyncOperationId,
        code: SyncServerConflictCode,
        current_revision: Option<u64>,
        conflict_reference: Option<String>,
    ) -> Self {
        Self {
            operation_id,
            code,
            current_revision,
            conflict_reference,
        }
    }

    pub fn operation_id(&self) -> &SyncOperationId {
        &self.operation_id
    }

    pub fn code(&self) -> SyncServerConflictCode {
        self.code
    }

    pub fn current_revision(&self) -> Option<u64> {
        self.current_revision
    }

    pub fn conflict_reference(&self) -> Option<&str> {
        self.conflict_reference.as_deref()
    }
}

/// Stable machine-readable authorization failure codes.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum SyncServerAuthorizationCode {
    SessionExpired,
    ScopeForbidden,
    ActionForbidden,
}

/// Authorization failure; credentials and authorization internals are never exposed.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct SyncServerUnauthorized {
    code: SyncServerAuthorizationCode,
    reauthentication_required: bool,
}

impl SyncServerUnauthorized {
    pub fn new(code: SyncServerAuthorizationCode, reauthentication_required: bool) -> Self {
        Self {
            code,
            reauthentication_required,
        }
    }

    pub fn code(&self) -> SyncServerAuthorizationCode {
        self.code
    }

    pub fn reauthentication_required(&self) -> bool {
        self.reauthentication_required
    }
}

/// Stable transient server failure codes.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum SyncServerTransientCode {
    TemporarilyUnavailable,
    RateLimited,
    TransactionAborted,
}

/// A transient failure preserves the pending operation for bounded retry.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct SyncServerRetryableFailure {
    code: SyncServerTransientCode,
    retry_after_seconds: Option<u64>,
    request_id: Option<String>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum SyncServerRetryableFailureError {
    NegativeRetryDelay,
}

impl SyncServerRetryableFailure {
    pub fn new(
        code: SyncServerTransientCode,
        retry_after_seconds: Option<i64>,
        request_id: Option<String>,
    ) -> Result<Self, SyncServerRetryableFailureError> {
        let retry_after_seconds = match retry_after_seconds {
            Some(value) if value < 0 => {
                return Err(SyncServerRetryableFailureError::NegativeRetryDelay);
            }
            Some(value) => Some(value as u64),
            None => None,
        };

        Ok(Self {
            code,
            retry_after_seconds,
            request_id,
        })
    }

    pub fn code(&self) -> SyncServerTransientCode {
        self.code
    }

    pub fn retry_after_seconds(&self) -> Option<u64> {
        self.retry_after_seconds
    }

    pub fn request_id(&self) -> Option<&str> {
        self.request_id.as_deref()
    }
}

/// Stable permanent rejection codes; unchanged requests must not be retried.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum SyncServerRejectionCode {
    UnsupportedProtocolVersion,
    UnsupportedPayloadSchema,
    InvalidEnvelope,
    PayloadDigestMismatch,
    OperationIdPayloadMismatch,
}

/// The server rejected the request before accepting a domain change.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct SyncServerRejected {
    code: SyncServerRejectionCode,
    field: Option<String>,
}

impl SyncServerRejected {
    pub fn new(code: SyncServerRejectionCode, field: Option<String>) -> Self {
        Self { code, field }
    }

    pub fn code(&self) -> SyncServerRejectionCode {
        self.code
    }

    pub fn field(&self) -> Option<&str> {
        self.field.as_deref()
    }
}

/// Typed application result shared by Android, Web and future desktop transports.
///
/// A successful receipt is not sufficient by itself to acknowledge a local
/// operation: the client must also verify its scope, operation ID and digest.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum SyncServerResponse {
    Applied(SyncApplyReceipt),
    AlreadyApplied(SyncApplyReceipt),
    Conflict(SyncServerConflict),
    Unauthorized(SyncServerUnauthorized),
    RetryableFailure(SyncServerRetryableFailure),
    Rejected(SyncServerRejected),
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum SyncServerResponseIntegrityError {
    NotSuccessful,
    NotConflictResponse,
    ScopeMismatch,
    OperationIdMismatch,
    PayloadDigestMismatch,
    InvalidServerRevision,
    InvalidAcknowledgementTimestamp,
}

impl SyncServerResponse {
    pub fn receipt(&self) -> Option<&SyncApplyReceipt> {
        match self {
            Self::Applied(receipt) | Self::AlreadyApplied(receipt) => Some(receipt),
            Self::Conflict(_)
            | Self::Unauthorized(_)
            | Self::RetryableFailure(_)
            | Self::Rejected(_) => None,
        }
    }

    /// Validates a success receipt against the exact local operation before
    /// allowing an adapter to acknowledge its outbox entry.
    pub fn validate_receipt_for(
        &self,
        scope: &LocalStorageScope,
        operation_id: &SyncOperationId,
        payload_digest: &SyncPayloadDigest,
    ) -> Result<&SyncApplyReceipt, SyncServerResponseIntegrityError> {
        let receipt = self
            .receipt()
            .ok_or(SyncServerResponseIntegrityError::NotSuccessful)?;

        if receipt.scope() != scope {
            return Err(SyncServerResponseIntegrityError::ScopeMismatch);
        }
        if receipt.operation_id() != operation_id {
            return Err(SyncServerResponseIntegrityError::OperationIdMismatch);
        }
        if receipt.payload_digest() != payload_digest {
            return Err(SyncServerResponseIntegrityError::PayloadDigestMismatch);
        }
        if receipt.server_revision() == 0 {
            return Err(SyncServerResponseIntegrityError::InvalidServerRevision);
        }
        if receipt.acknowledged_at() < 0 {
            return Err(SyncServerResponseIntegrityError::InvalidAcknowledgementTimestamp);
        }

        Ok(receipt)
    }

    /// Validates that a conflict response refers to the operation that was
    /// actually submitted. A mismatched conflict must never stop another
    /// local outbox entry.
    pub fn validate_conflict_for(
        &self,
        operation_id: &SyncOperationId,
    ) -> Result<&SyncServerConflict, SyncServerResponseIntegrityError> {
        let conflict = match self {
            Self::Conflict(conflict) => conflict,
            Self::Applied(_)
            | Self::AlreadyApplied(_)
            | Self::Unauthorized(_)
            | Self::RetryableFailure(_)
            | Self::Rejected(_) => {
                return Err(SyncServerResponseIntegrityError::NotConflictResponse);
            }
        };

        if conflict.operation_id() != operation_id {
            return Err(SyncServerResponseIntegrityError::OperationIdMismatch);
        }

        Ok(conflict)
    }
}

#[cfg(test)]
mod sync_server_response_tests {
    use super::*;
    use crate::{ApplicationContext, OrganizationId, RequestId, UserId};

    fn scope() -> LocalStorageScope {
        let context = ApplicationContext::new(
            UserId::parse("response-user").unwrap(),
            OrganizationId::parse("response-org").unwrap(),
            RequestId::parse("response-request").unwrap(),
        );
        LocalStorageScope::from_context(&context)
    }

    fn receipt() -> SyncApplyReceipt {
        SyncApplyReceipt::new(
            scope(),
            SyncOperationId::parse("response-operation").unwrap(),
            SyncPayloadDigest::new([7; 32]),
            19,
            1_800_000_100,
        )
    }

    #[test]
    fn applied_and_replayed_responses_validate_the_exact_local_receipt() {
        let operation_id = SyncOperationId::parse("response-operation").unwrap();
        let digest = SyncPayloadDigest::new([7; 32]);

        for response in [
            SyncServerResponse::Applied(receipt()),
            SyncServerResponse::AlreadyApplied(receipt()),
        ] {
            let validated = response
                .validate_receipt_for(&scope(), &operation_id, &digest)
                .unwrap();
            assert_eq!(validated.server_revision(), 19);
            assert_eq!(validated.acknowledged_at(), 1_800_000_100);
        }
    }

    #[test]
    fn success_receipt_rejects_a_foreign_scope() {
        let foreign = LocalStorageScope::from_context(&ApplicationContext::new(
            UserId::parse("other-user").unwrap(),
            OrganizationId::parse("response-org").unwrap(),
            RequestId::parse("response-request").unwrap(),
        ));
        assert_eq!(
            SyncServerResponse::Applied(receipt()).validate_receipt_for(
                &foreign,
                &SyncOperationId::parse("response-operation").unwrap(),
                &SyncPayloadDigest::new([7; 32]),
            ),
            Err(SyncServerResponseIntegrityError::ScopeMismatch)
        );
    }

    #[test]
    fn applied_and_replayed_receipts_reject_wrong_operation_id_or_digest() {
        for response in [
            SyncServerResponse::Applied(receipt()),
            SyncServerResponse::AlreadyApplied(receipt()),
        ] {
            assert_eq!(
                response.validate_receipt_for(
                    &scope(),
                    &SyncOperationId::parse("other-operation").unwrap(),
                    &SyncPayloadDigest::new([7; 32]),
                ),
                Err(SyncServerResponseIntegrityError::OperationIdMismatch)
            );
            assert_eq!(
                response.validate_receipt_for(
                    &scope(),
                    &SyncOperationId::parse("response-operation").unwrap(),
                    &SyncPayloadDigest::new([8; 32]),
                ),
                Err(SyncServerResponseIntegrityError::PayloadDigestMismatch)
            );
        }
    }

    #[test]
    fn unsuccessful_responses_never_provide_an_acknowledgement_receipt() {
        let response = SyncServerResponse::Unauthorized(SyncServerUnauthorized::new(
            SyncServerAuthorizationCode::SessionExpired,
            true,
        ));
        assert_eq!(response.receipt(), None);
        assert_eq!(
            response.validate_receipt_for(
                &scope(),
                &SyncOperationId::parse("response-operation").unwrap(),
                &SyncPayloadDigest::new([7; 32]),
            ),
            Err(SyncServerResponseIntegrityError::NotSuccessful)
        );
    }

    #[test]
    fn conflict_response_must_reference_the_submitted_operation() {
        let response = SyncServerResponse::Conflict(SyncServerConflict::new(
            SyncOperationId::parse("response-operation").unwrap(),
            SyncServerConflictCode::ConcurrentModification,
            Some(20),
            None,
        ));
        assert!(response
            .validate_conflict_for(&SyncOperationId::parse("response-operation").unwrap())
            .is_ok());
        assert_eq!(
            SyncServerResponse::Unauthorized(SyncServerUnauthorized::new(
                SyncServerAuthorizationCode::SessionExpired,
                true,
            ))
            .validate_conflict_for(&SyncOperationId::parse("response-operation").unwrap()),
            Err(SyncServerResponseIntegrityError::NotConflictResponse)
        );
        assert_eq!(
            response.validate_conflict_for(&SyncOperationId::parse("different-operation").unwrap()),
            Err(SyncServerResponseIntegrityError::OperationIdMismatch)
        );
    }

    #[test]
    fn retryable_failure_rejects_negative_retry_after_values() {
        assert_eq!(
            SyncServerRetryableFailure::new(SyncServerTransientCode::RateLimited, Some(-1), None,),
            Err(SyncServerRetryableFailureError::NegativeRetryDelay)
        );
        let valid = SyncServerRetryableFailure::new(
            SyncServerTransientCode::RateLimited,
            Some(30),
            Some("request-123".into()),
        )
        .unwrap();
        assert_eq!(valid.retry_after_seconds(), Some(30));
        assert_eq!(valid.request_id(), Some("request-123"));
    }

    #[test]
    fn conflict_and_rejection_responses_keep_machine_readable_codes() {
        let conflict = SyncServerConflict::new(
            SyncOperationId::parse("response-operation").unwrap(),
            SyncServerConflictCode::ConcurrentModification,
            Some(20),
            Some("conflict-abc".into()),
        );
        assert_eq!(
            conflict.code(),
            SyncServerConflictCode::ConcurrentModification
        );
        assert_eq!(conflict.current_revision(), Some(20));
        assert_eq!(conflict.conflict_reference(), Some("conflict-abc"));

        let rejected = SyncServerRejected::new(
            SyncServerRejectionCode::UnsupportedPayloadSchema,
            Some("payload_schema_version".into()),
        );
        assert_eq!(
            rejected.code(),
            SyncServerRejectionCode::UnsupportedPayloadSchema
        );
        assert_eq!(rejected.field(), Some("payload_schema_version"));
    }
}

#[cfg(test)]
mod delivery_scheduler_tests {
    use super::*;
    use crate::{ApplicationContext, OrganizationId, RequestId, UserId};

    fn scope() -> LocalStorageScope {
        let context = ApplicationContext::new(
            UserId::parse("scheduler-user").unwrap(),
            OrganizationId::parse("scheduler-org").unwrap(),
            RequestId::parse("scheduler-request").unwrap(),
        );
        LocalStorageScope::from_context(&context)
    }

    fn other_scope() -> LocalStorageScope {
        let context = ApplicationContext::new(
            UserId::parse("another-user").unwrap(),
            OrganizationId::parse("scheduler-org").unwrap(),
            RequestId::parse("scheduler-request").unwrap(),
        );
        LocalStorageScope::from_context(&context)
    }

    fn entry_in_scope(
        id: &str,
        operation_scope: LocalStorageScope,
        attempts: u32,
        last_attempt_at: Option<i64>,
    ) -> SyncQueueEntry<&'static str> {
        SyncQueueEntry::new(
            SyncOperation::new(
                SyncOperationId::parse(id).unwrap(),
                operation_scope,
                "payload",
            ),
            attempts,
            last_attempt_at,
        )
        .unwrap()
    }

    fn entry(
        id: &str,
        attempts: u32,
        last_attempt_at: Option<i64>,
    ) -> SyncQueueEntry<&'static str> {
        entry_in_scope(id, scope(), attempts, last_attempt_at)
    }

    #[test]
    fn scheduler_rejects_entries_from_a_different_user_or_organization_scope() {
        let policy = SyncRetryPolicy::new(10, 60).unwrap();
        let entries = [entry_in_scope("foreign", other_scope(), 0, None)];

        assert_eq!(
            decide_next_sync_delivery(&scope(), &entries, 100, &policy, None),
            Err(SyncQueueEntryError::ScopeMismatch)
        );
    }

    #[test]
    fn scheduler_waits_for_the_oldest_pending_entry_instead_of_skipping_a_later_due_entry() {
        let policy = SyncRetryPolicy::new(10, 60).unwrap();
        let entries = [entry("oldest", 1, Some(100)), entry("later", 0, None)];

        assert_eq!(
            decide_next_sync_delivery(&scope(), &entries, 105, &policy, None),
            Ok(SyncDeliveryDecision::WaitUntil(110))
        );
    }

    #[test]
    fn scheduler_dispatches_only_the_first_pending_entry_when_it_is_due() {
        let policy = SyncRetryPolicy::new(10, 60).unwrap();
        let entries = [entry("oldest", 1, Some(100)), entry("later", 0, None)];

        assert_eq!(
            decide_next_sync_delivery(&scope(), &entries, 110, &policy, None),
            Ok(SyncDeliveryDecision::Dispatch(
                SyncOperationId::parse("oldest").unwrap()
            ))
        );
    }

    #[test]
    fn scheduler_uses_server_retry_after_as_a_minimum_for_the_head_entry() {
        let policy = SyncRetryPolicy::new(10, 60).unwrap();
        let entries = [entry("oldest", 1, Some(100))];

        assert_eq!(
            decide_next_sync_delivery(&scope(), &entries, 110, &policy, Some(30)),
            Ok(SyncDeliveryDecision::WaitUntil(130))
        );
    }

    #[test]
    fn scheduler_reports_idle_for_an_empty_pending_queue() {
        let policy = SyncRetryPolicy::new(10, 60).unwrap();

        assert_eq!(
            decide_next_sync_delivery::<&str>(&scope(), &[], 110, &policy, None),
            Ok(SyncDeliveryDecision::Idle)
        );
    }

    #[test]
    fn sync_delivery_owner_token_rejects_blank_values_and_redacts_debug_output() {
        assert!(SyncDeliveryOwnerToken::parse(" ").is_err());
        let token = SyncDeliveryOwnerToken::parse("runtime-secret-token").unwrap();
        assert_eq!(format!("{token:?}"), "SyncDeliveryOwnerToken([REDACTED])");
        assert!(!format!("{token:?}").contains("runtime-secret-token"));
    }

    #[test]
    fn sync_delivery_lease_requires_a_non_negative_expiration_and_keeps_identity() {
        let operation_id = SyncOperationId::parse("lease-core-op").unwrap();
        let owner = SyncDeliveryOwnerToken::parse("opaque-owner-token").unwrap();
        assert!(SyncDeliveryLease::new(operation_id.clone(), owner.clone(), -1).is_err());

        let lease = SyncDeliveryLease::new(operation_id.clone(), owner, 150).unwrap();
        assert_eq!(lease.operation_id(), &operation_id);
        assert_eq!(lease.expires_at(), 150);
        assert_eq!(lease.owner_token().as_str(), "opaque-owner-token");
        assert!(!format!("{lease:?}").contains("opaque-owner-token"));
    }

    #[test]
    fn sync_delivery_lease_is_valid_only_strictly_before_its_expiration() {
        let lease = SyncDeliveryLease::new(
            SyncOperationId::parse("lease-expiry-op").unwrap(),
            SyncDeliveryOwnerToken::parse("opaque-token").unwrap(),
            150,
        )
        .unwrap();
        assert!(lease.is_live_at(149));
        assert!(!lease.is_live_at(150));
        assert!(!lease.is_live_at(151));
        assert!(!lease.is_live_at(-1));
    }

    #[test]
    fn scheduler_waits_until_a_live_delivery_lease_expires() {
        let operation = SyncOperation::new(
            SyncOperationId::parse("leased-head").unwrap(),
            scope(),
            "payload",
        );
        let entry =
            SyncQueueEntry::new_with_delivery_lease(operation, 1, Some(100), Some(160)).unwrap();
        let policy = SyncRetryPolicy::new(10, 60).unwrap();

        assert_eq!(
            decide_next_sync_delivery(&scope(), &[entry], 120, &policy, None),
            Ok(SyncDeliveryDecision::WaitUntil(160))
        );
    }

    #[test]
    fn scheduler_waits_for_the_later_of_retry_deadline_and_lease_expiry() {
        let operation = SyncOperation::new(
            SyncOperationId::parse("leased-retry-head").unwrap(),
            scope(),
            "payload",
        );
        let entry =
            SyncQueueEntry::new_with_delivery_lease(operation, 1, Some(100), Some(180)).unwrap();
        let policy = SyncRetryPolicy::new(10, 60).unwrap();

        assert_eq!(
            decide_next_sync_delivery(&scope(), &[entry], 120, &policy, Some(40)),
            Ok(SyncDeliveryDecision::WaitUntil(180))
        );
    }

    #[test]
    fn scheduler_dispatches_after_a_persisted_delivery_lease_has_expired() {
        let operation = SyncOperation::new(
            SyncOperationId::parse("expired-lease-head").unwrap(),
            scope(),
            "payload",
        );
        let entry =
            SyncQueueEntry::new_with_delivery_lease(operation, 1, Some(100), Some(110)).unwrap();
        let policy = SyncRetryPolicy::new(10, 60).unwrap();

        assert_eq!(
            decide_next_sync_delivery(&scope(), &[entry], 110, &policy, None),
            Ok(SyncDeliveryDecision::Dispatch(
                SyncOperationId::parse("expired-lease-head").unwrap()
            ))
        );
    }

    #[test]
    fn queue_entry_rejects_a_negative_persisted_delivery_lease_expiration() {
        let operation = SyncOperation::new(
            SyncOperationId::parse("invalid-lease-expiry").unwrap(),
            scope(),
            "payload",
        );
        assert_eq!(
            SyncQueueEntry::new_with_delivery_lease(operation, 0, None, Some(-1)),
            Err(SyncQueueEntryError::InvalidDeliveryLeaseMetadata)
        );
    }

    #[test]
    fn scheduler_keeps_retry_backoff_when_it_outlasts_the_delivery_lease() {
        let operation = SyncOperation::new(
            SyncOperationId::parse("retry-outlasts-lease").unwrap(),
            scope(),
            "payload",
        );
        let entry =
            SyncQueueEntry::new_with_delivery_lease(operation, 1, Some(100), Some(120)).unwrap();
        let policy = SyncRetryPolicy::new(10, 60).unwrap();

        assert_eq!(
            decide_next_sync_delivery(&scope(), &[entry], 120, &policy, Some(40)),
            Ok(SyncDeliveryDecision::WaitUntil(140))
        );
    }

    #[test]
    fn scheduler_honors_an_absolute_server_retry_deadline_after_a_long_request() {
        let operation = SyncOperation::new(
            SyncOperationId::parse("absolute-retry-head").unwrap(),
            scope(),
            "payload",
        );
        let entry =
            SyncQueueEntry::new_with_retry_deadline(operation, 1, Some(100), None, Some(190))
                .unwrap();
        let policy = SyncRetryPolicy::new(10, 60).unwrap();

        assert_eq!(
            decide_next_sync_delivery(&scope(), std::slice::from_ref(&entry), 189, &policy, None),
            Ok(SyncDeliveryDecision::WaitUntil(190))
        );
        assert_eq!(
            decide_next_sync_delivery(&scope(), &[entry], 190, &policy, None),
            Ok(SyncDeliveryDecision::Dispatch(
                SyncOperationId::parse("absolute-retry-head").unwrap()
            ))
        );
    }

    #[test]
    fn delivery_lease_can_be_created_from_a_positive_bounded_duration() {
        let lease = SyncDeliveryLease::from_duration(
            SyncOperationId::parse("duration-lease").unwrap(),
            SyncDeliveryOwnerToken::parse("runtime-generated-random-token").unwrap(),
            100,
            30,
        )
        .unwrap();

        assert_eq!(lease.expires_at(), 130);
        assert!(lease.is_live_at(129));
        assert!(!lease.is_live_at(130));
    }

    #[test]
    fn delivery_lease_rejects_zero_or_negative_duration() {
        let operation_id = SyncOperationId::parse("invalid-duration-lease").unwrap();
        let owner = SyncDeliveryOwnerToken::parse("runtime-generated-random-token").unwrap();

        assert_eq!(
            SyncDeliveryLease::from_duration(operation_id.clone(), owner.clone(), 100, 0),
            Err(SyncDeliveryLeaseError::InvalidDuration)
        );
        assert_eq!(
            SyncDeliveryLease::from_duration(operation_id, owner, 100, -1),
            Err(SyncDeliveryLeaseError::InvalidDuration)
        );
    }

    #[test]
    fn delivery_lease_rejects_expiration_overflow() {
        assert_eq!(
            SyncDeliveryLease::from_duration(
                SyncOperationId::parse("overflow-lease").unwrap(),
                SyncDeliveryOwnerToken::parse("runtime-generated-random-token").unwrap(),
                i64::MAX - 1,
                2,
            ),
            Err(SyncDeliveryLeaseError::ExpirationOverflow)
        );
    }

    #[test]
    fn delivery_lease_rejects_negative_start_timestamp() {
        assert_eq!(
            SyncDeliveryLease::from_duration(
                SyncOperationId::parse("negative-start-lease").unwrap(),
                SyncDeliveryOwnerToken::parse("runtime-generated-random-token").unwrap(),
                -1,
                10,
            ),
            Err(SyncDeliveryLeaseError::InvalidExpiration)
        );
    }

    #[test]
    fn ambiguous_claim_recovery_waits_for_a_persisted_live_lease() {
        let refreshed = SyncQueueEntry::new_with_delivery_lease(
            SyncOperation::new(
                SyncOperationId::parse("ambiguous-claim").unwrap(),
                scope(),
                "payload",
            ),
            1,
            Some(100),
            Some(160),
        )
        .unwrap();

        assert_eq!(
            decide_ambiguous_sync_claim_recovery(
                &scope(),
                &SyncOperationId::parse("ambiguous-claim").unwrap(),
                0,
                Some(&refreshed),
                120,
            ),
            Ok(SyncClaimRecoveryDecision::WaitUntil(160))
        );
    }

    #[test]
    fn ambiguous_claim_recovery_rechecks_an_unchanged_unclaimed_operation() {
        let refreshed = entry("ambiguous-claim", 0, None);

        assert_eq!(
            decide_ambiguous_sync_claim_recovery(
                &scope(),
                &SyncOperationId::parse("ambiguous-claim").unwrap(),
                0,
                Some(&refreshed),
                120,
            ),
            Ok(SyncClaimRecoveryDecision::ReevaluateQueue)
        );
    }

    #[test]
    fn ambiguous_claim_recovery_rechecks_an_expired_persisted_lease() {
        let refreshed = SyncQueueEntry::new_with_delivery_lease(
            SyncOperation::new(
                SyncOperationId::parse("ambiguous-claim").unwrap(),
                scope(),
                "payload",
            ),
            1,
            Some(100),
            Some(110),
        )
        .unwrap();

        assert_eq!(
            decide_ambiguous_sync_claim_recovery(
                &scope(),
                &SyncOperationId::parse("ambiguous-claim").unwrap(),
                0,
                Some(&refreshed),
                110,
            ),
            Ok(SyncClaimRecoveryDecision::ReevaluateQueue)
        );
    }

    #[test]
    fn ambiguous_claim_recovery_pauses_when_attempt_changed_without_a_lease() {
        let refreshed = entry("ambiguous-claim", 1, Some(100));

        assert_eq!(
            decide_ambiguous_sync_claim_recovery(
                &scope(),
                &SyncOperationId::parse("ambiguous-claim").unwrap(),
                0,
                Some(&refreshed),
                120,
            ),
            Ok(SyncClaimRecoveryDecision::Pause)
        );
    }

    #[test]
    fn ambiguous_claim_recovery_pauses_when_operation_is_missing_or_replaced() {
        let replacement = entry("different-operation", 0, None);
        let expected_id = SyncOperationId::parse("ambiguous-claim").unwrap();

        assert_eq!(
            decide_ambiguous_sync_claim_recovery::<&str>(&scope(), &expected_id, 0, None, 120,),
            Ok(SyncClaimRecoveryDecision::Pause)
        );
        assert_eq!(
            decide_ambiguous_sync_claim_recovery(
                &scope(),
                &expected_id,
                0,
                Some(&replacement),
                120,
            ),
            Ok(SyncClaimRecoveryDecision::Pause)
        );
    }

    #[test]
    fn ambiguous_claim_recovery_rejects_a_foreign_scope_and_negative_time() {
        let foreign = entry_in_scope("ambiguous-claim", other_scope(), 0, None);
        let expected_id = SyncOperationId::parse("ambiguous-claim").unwrap();

        assert_eq!(
            decide_ambiguous_sync_claim_recovery(&scope(), &expected_id, 0, Some(&foreign), 120,),
            Err(SyncQueueEntryError::ScopeMismatch)
        );
        assert_eq!(
            decide_ambiguous_sync_claim_recovery::<&str>(&scope(), &expected_id, 0, None, -1,),
            Err(SyncQueueEntryError::InvalidCurrentTimestamp)
        );
    }

    #[test]
    fn ambiguous_acknowledgement_recovery_treats_acknowledged_phase_as_complete() {
        assert_eq!(
            decide_ambiguous_sync_acknowledgement_recovery(Some(
                SyncOperationPhaseKind::Acknowledged,
            )),
            SyncAcknowledgementRecoveryDecision::CompleteLocally
        );
    }

    #[test]
    fn ambiguous_acknowledgement_recovery_requeues_pending_operation_for_same_identity() {
        assert_eq!(
            decide_ambiguous_sync_acknowledgement_recovery(Some(SyncOperationPhaseKind::Pending,)),
            SyncAcknowledgementRecoveryDecision::ReevaluateQueue
        );
    }

    #[test]
    fn ambiguous_acknowledgement_recovery_pauses_for_conflict_or_missing_row() {
        assert_eq!(
            decide_ambiguous_sync_acknowledgement_recovery(Some(
                SyncOperationPhaseKind::Conflicted {
                    kind: SyncConflictKind::ConcurrentModification,
                },
            )),
            SyncAcknowledgementRecoveryDecision::Pause
        );
        assert_eq!(
            decide_ambiguous_sync_acknowledgement_recovery(None),
            SyncAcknowledgementRecoveryDecision::Pause
        );
    }
}
