//! Authenticated PostgREST transport for Mycology cultivation events.
//!
//! The shared sync runtime remains responsible for envelope validation,
//! durable leases, retry scheduling, receipt validation and outbox acknowledgement.

use crate::{SupabaseAuthenticatedSession, SupabaseRpcTransport};
use cultureops_core::{
    mycology_cultivation_sync_envelope_v1, ApplicationContext, ApplicationTransaction,
    LocalStorageScope, LocalStorageUnitOfWork, MycologyCultivationEnvelopeError,
    MycologyCultivationRegisterPort, OfflineSyncQueuePort, SyncApplyReceipt, SyncApplyRequest,
    SyncCapabilityDocument, SyncDeliveryOwnerToken, SyncOperation, SyncRetryPolicy,
    SyncServerAuthorizationCode, SyncServerConflict, SyncServerConflictCode, SyncServerRejected,
    SyncServerRejectionCode, SyncServerResponse, SyncServerRetryableFailure,
    SyncServerTransientCode, SyncServerUnauthorized, SyncTransportEnvelope,
};
use cultureops_sync_runtime::{
    run_one_sync_worker_invocation, SyncRuntimePolicy, SyncRuntimePreparedEnvelope,
    SyncRuntimeTokenClaimRequest, SyncRuntimeWorkerOutcome, SyncRuntimeWorkerRequest,
    SyncTransportPort,
};
use serde_json::{json, Value};
use std::fmt;

const RPC_NAME: &str = "accept_mycology_cultivation_event";
const PAYLOAD_KIND: &str = "mycology.cultivation-event";
const PAYLOAD_SCHEMA_VERSION_V1: u16 = 1;
const PAYLOAD_SCHEMA_VERSION_V2: u16 = 2;

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum MycologyCultivationRpcError {
    InvalidConfiguration,
    ScopeMismatch,
    UnsupportedEnvelope,
    MissingExpectedRevision,
    RevisionOutOfRange,
    InvalidPayload,
    PayloadDigestMismatch,
    Transport(String),
    InvalidResponse,
}

impl fmt::Display for MycologyCultivationRpcError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidConfiguration => f.write_str("invalid Supabase RPC configuration"),
            Self::ScopeMismatch => {
                f.write_str("RPC context and envelope organization do not match")
            }
            Self::UnsupportedEnvelope => f.write_str("unsupported Mycology sync envelope"),
            Self::MissingExpectedRevision => {
                f.write_str("Mycology RPC requires a pinned expected revision")
            }
            Self::RevisionOutOfRange => {
                f.write_str("Mycology expected revision exceeds the PostgreSQL integer range")
            }
            Self::InvalidPayload => {
                f.write_str("canonical Mycology payload is not valid UTF-8 JSON")
            }
            Self::PayloadDigestMismatch => {
                f.write_str("canonical Mycology payload digest does not match its pinned bytes")
            }
            Self::Transport(error) => write!(f, "Supabase Mycology RPC transport failed: {error}"),
            Self::InvalidResponse => {
                f.write_str("Supabase Mycology RPC returned an invalid response")
            }
        }
    }
}

impl std::error::Error for MycologyCultivationRpcError {}

/// Runs one FIFO delivery for the authenticated Mycology user/organization.
/// The caller supplies platform scheduling, secure lease-token generation and
/// an async transport; the shared runtime owns claim, retry, receipt and ack.
#[allow(clippy::too_many_arguments)]
pub async fn run_one_mycology_cultivation_sync_worker<
    U,
    Q,
    P,
    Http,
    TokenProvider,
    TokenError,
    Clock,
>(
    unit_of_work: &U,
    queue: &Q,
    persistence: &P,
    transport: &MycologyCultivationRpcTransport<Http>,
    context: &ApplicationContext,
    capabilities: &SyncCapabilityDocument,
    read_limit: usize,
    now: i64,
    retry_policy: &SyncRetryPolicy,
    server_minimum_delay_seconds: Option<u64>,
    runtime_policy: &SyncRuntimePolicy,
    lease_duration_seconds: i64,
    token_provider: TokenProvider,
    clock: Clock,
) -> Result<
    SyncRuntimeWorkerOutcome,
    MycologyCultivationWorkerError<U::Error, TokenError, MycologyCultivationRpcError>,
>
where
    U: LocalStorageUnitOfWork,
    Q: OfflineSyncQueuePort<U::Transaction, String, Error = U::Error>,
    P: MycologyCultivationRegisterPort<U::Transaction, Error = U::Error>,
    U::Transaction: ApplicationTransaction,
    Http: SupabaseRpcTransport,
    TokenProvider: FnOnce() -> Result<SyncDeliveryOwnerToken, TokenError>,
    Clock: FnMut() -> i64,
{
    if transport.context().user_id() != context.user_id()
        || transport.context().organization_id() != context.organization_id()
    {
        return Err(MycologyCultivationWorkerError::SessionScopeMismatch);
    }
    let scope = LocalStorageScope::from_context(context);
    run_one_sync_worker_invocation(
        unit_of_work,
        queue,
        transport,
        SyncRuntimeWorkerRequest {
            claim: SyncRuntimeTokenClaimRequest {
                scope: &scope,
                read_limit,
                now,
                retry_policy,
                server_minimum_delay_seconds,
                policy: runtime_policy,
                lease_duration_seconds,
            },
            capabilities,
        },
        token_provider,
        |operation| {
            prepare_mycology_cultivation_envelope(unit_of_work, persistence, context, operation)
        },
        clock,
    )
    .await
    .map_err(MycologyCultivationWorkerError::Runtime)
}

/// Native HTTP implementation for the Mycology RPC boundary.
///
/// This adapter uses the repository's bounded-timeout ureq agent. Its network
/// call is blocking by design; Android callers must invoke the worker from the
/// supplied background Executor, never from the main thread. Web builds should
/// implement SupabaseRpcTransport with Fetch instead.
#[cfg(not(target_arch = "wasm32"))]
#[derive(Default)]
pub struct UreqSupabaseRpcTransport {
    inner: crate::UreqSupabaseEdgeFunctionTransport,
}

#[cfg(not(target_arch = "wasm32"))]
impl crate::SupabaseRpcTransport for UreqSupabaseRpcTransport {
    type Error = String;

    async fn post_json(
        &self,
        url: &str,
        publishable_key: &str,
        access_token: &str,
        body: &str,
    ) -> Result<(u16, String), Self::Error> {
        crate::SupabaseEdgeFunctionTransport::post_json(
            &self.inner,
            url,
            publishable_key,
            access_token,
            body,
        )
    }
}

/// Failures before or during a one-item Mycology worker invocation.
#[derive(Debug, Eq, PartialEq)]
pub enum MycologyCultivationWorkerError<StorageError, TokenError, TransportError> {
    SessionScopeMismatch,
    Runtime(
        cultureops_sync_runtime::SyncRuntimeWorkerError<
            StorageError,
            TokenError,
            MycologyCultivationEnvelopePreparationError<StorageError>,
            TransportError,
        >,
    ),
}

/// Errors while preparing a Mycology envelope from the durable local register.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum MycologyCultivationEnvelopePreparationError<E> {
    ScopeMismatch,
    MissingPayloadMetadata,
    StorageBegin(E),
    StorageLoad(E),
    StorageCommit(E),
    Envelope(MycologyCultivationEnvelopeError),
}

/// Loads the scoped append-only register after the worker has committed its
/// lease claim, then derives the optimistic server revision from that history.
/// The read transaction is committed before the network transport is invoked.
pub fn prepare_mycology_cultivation_envelope<U, P>(
    unit_of_work: &U,
    persistence: &P,
    context: &ApplicationContext,
    operation: &SyncOperation<String>,
) -> Result<SyncRuntimePreparedEnvelope, MycologyCultivationEnvelopePreparationError<U::Error>>
where
    U: cultureops_core::LocalStorageUnitOfWork,
    P: MycologyCultivationRegisterPort<U::Transaction, Error = U::Error>,
    U::Transaction: ApplicationTransaction,
{
    let scope = LocalStorageScope::from_context(context);
    if operation.scope() != &scope {
        return Err(MycologyCultivationEnvelopePreparationError::ScopeMismatch);
    }
    let mut transaction = unit_of_work
        .begin_local(&scope)
        .map_err(MycologyCultivationEnvelopePreparationError::StorageBegin)?;
    let register = persistence
        .load_cultivation_register(&mut transaction, context)
        .map_err(MycologyCultivationEnvelopePreparationError::StorageLoad)?;
    transaction
        .commit()
        .map_err(MycologyCultivationEnvelopePreparationError::StorageCommit)?;

    let digest = *operation
        .payload_metadata()
        .ok_or(MycologyCultivationEnvelopePreparationError::MissingPayloadMetadata)?
        .digest();
    let request = SyncApplyRequest::new(context.clone(), operation.clone(), digest)
        .map_err(|_| MycologyCultivationEnvelopePreparationError::ScopeMismatch)?;
    let envelope = mycology_cultivation_sync_envelope_v1(request, &register)
        .map_err(MycologyCultivationEnvelopePreparationError::Envelope)?;
    let expected_digest = *envelope.payload_digest();
    Ok(SyncRuntimePreparedEnvelope {
        expected_digest,
        envelope,
    })
}

/// One authenticated Mycology RPC client, scoped to the verified app session
/// and active organization. Recreate it when the access token or scope changes.
pub struct MycologyCultivationRpcTransport<T> {
    transport: T,
    project_url: String,
    publishable_key: String,
    session: SupabaseAuthenticatedSession,
}

impl<T: SupabaseRpcTransport> MycologyCultivationRpcTransport<T> {
    pub fn new(
        transport: T,
        project_url: impl Into<String>,
        publishable_key: impl Into<String>,
        session: SupabaseAuthenticatedSession,
    ) -> Result<Self, MycologyCultivationRpcError> {
        let project_url = project_url.into().trim_end_matches('/').to_owned();
        let publishable_key = publishable_key.into();
        if !crate::is_valid_project_url(&project_url) || publishable_key.trim().is_empty() {
            return Err(MycologyCultivationRpcError::InvalidConfiguration);
        }
        Ok(Self {
            transport,
            project_url,
            publishable_key,
            session,
        })
    }

    pub fn context(&self) -> &ApplicationContext {
        self.session.context()
    }

    async fn send_rpc(
        &self,
        envelope: &SyncTransportEnvelope,
    ) -> Result<SyncServerResponse, MycologyCultivationRpcError> {
        if envelope.organization_id().as_str() != self.session.context().organization_id().as_str()
        {
            return Err(MycologyCultivationRpcError::ScopeMismatch);
        }
        if envelope.payload_kind() != PAYLOAD_KIND
            || !matches!(
                envelope.payload_schema_version(),
                PAYLOAD_SCHEMA_VERSION_V1 | PAYLOAD_SCHEMA_VERSION_V2
            )
            || envelope.digest_algorithm() != "sha256"
            || envelope.canonicalization() != "rfc8785-jcs"
        {
            return Err(MycologyCultivationRpcError::UnsupportedEnvelope);
        }
        let expected_revision = envelope
            .expected_revision()
            .ok_or(MycologyCultivationRpcError::MissingExpectedRevision)?;
        let expected_revision = i32::try_from(expected_revision)
            .map_err(|_| MycologyCultivationRpcError::RevisionOutOfRange)?;
        let calculated_digest =
            cultureops_core::SyncPayloadDigest::sha256(envelope.canonical_payload_bytes());
        if &calculated_digest != envelope.payload_digest() {
            return Err(MycologyCultivationRpcError::PayloadDigestMismatch);
        }
        let canonical_payload = std::str::from_utf8(envelope.canonical_payload_bytes())
            .map_err(|_| MycologyCultivationRpcError::InvalidPayload)?;
        let payload: Value = serde_json::from_str(canonical_payload)
            .map_err(|_| MycologyCultivationRpcError::InvalidPayload)?;
        let cycle_id = payload
            .get("cycle_id")
            .and_then(Value::as_str)
            .ok_or(MycologyCultivationRpcError::InvalidPayload)?;
        let event_id = payload
            .get("event")
            .and_then(|event| event.get("event_id"))
            .and_then(Value::as_str)
            .ok_or(MycologyCultivationRpcError::InvalidPayload)?;
        let digest = hex_digest(envelope.payload_digest().as_bytes());

        let body = json!({
            "p_organization_id": self.session.context().organization_id().as_str(),
            "p_cycle_id": cycle_id,
            "p_expected_revision": expected_revision,
            "p_operation_id": envelope.operation_id().as_str(),
            "p_canonical_payload": canonical_payload,
            "p_payload_sha256": digest,
        })
        .to_string();
        let endpoint = format!("{}/rest/v1/rpc/{}", self.project_url, RPC_NAME);
        let (status, response_body) = self
            .transport
            .post_json(
                &endpoint,
                &self.publishable_key,
                self.session.access_token(),
                &body,
            )
            .await
            .map_err(|error| MycologyCultivationRpcError::Transport(error.to_string()))?;

        if !(200..300).contains(&status) {
            return Ok(map_rpc_error(
                status,
                &response_body,
                envelope.operation_id().clone(),
            ));
        }

        let receipt: Value = serde_json::from_str(&response_body)
            .map_err(|_| MycologyCultivationRpcError::InvalidResponse)?;
        let operation_id = receipt
            .get("operation_id")
            .and_then(Value::as_str)
            .ok_or(MycologyCultivationRpcError::InvalidResponse)?;
        let returned_event_id = receipt
            .get("event_id")
            .and_then(Value::as_str)
            .ok_or(MycologyCultivationRpcError::InvalidResponse)?;
        let revision = receipt
            .get("cycle_revision")
            .and_then(Value::as_u64)
            .filter(|value| *value > 0)
            .ok_or(MycologyCultivationRpcError::InvalidResponse)?;
        let acknowledged_at = receipt
            .get("server_timestamp")
            .and_then(Value::as_i64)
            .filter(|value| *value >= 0)
            .ok_or(MycologyCultivationRpcError::InvalidResponse)?;
        let returned_digest = receipt
            .get("payload_sha256")
            .and_then(Value::as_str)
            .ok_or(MycologyCultivationRpcError::InvalidResponse)?;

        if operation_id != envelope.operation_id().as_str()
            || returned_event_id != event_id
            || returned_digest != digest
        {
            return Err(MycologyCultivationRpcError::InvalidResponse);
        }

        let scope = LocalStorageScope::from_context(self.session.context());
        let receipt = SyncApplyReceipt::new(
            scope.clone(),
            envelope.operation_id().clone(),
            *envelope.payload_digest(),
            revision,
            acknowledged_at,
        );
        let response = SyncServerResponse::Applied(receipt);
        response
            .validate_receipt_for(&scope, envelope.operation_id(), envelope.payload_digest())
            .map_err(|_| MycologyCultivationRpcError::InvalidResponse)?;
        Ok(response)
    }
}

impl<T: SupabaseRpcTransport> SyncTransportPort for MycologyCultivationRpcTransport<T> {
    type Error = MycologyCultivationRpcError;

    async fn send(
        &self,
        envelope: &SyncTransportEnvelope,
    ) -> Result<SyncServerResponse, Self::Error> {
        self.send_rpc(envelope).await
    }
}

fn hex_digest(bytes: &[u8; 32]) -> String {
    let mut output = String::with_capacity(64);
    for byte in bytes {
        use fmt::Write as _;
        let _ = write!(&mut output, "{byte:02x}");
    }
    output
}

fn map_rpc_error(
    status: u16,
    body: &str,
    operation_id: cultureops_core::SyncOperationId,
) -> SyncServerResponse {
    let message = body.to_ascii_lowercase();
    if status == 401 {
        return SyncServerResponse::Unauthorized(SyncServerUnauthorized::new(
            SyncServerAuthorizationCode::SessionExpired,
            true,
        ));
    }
    if status == 403 || message.contains("mycology_write_forbidden") {
        return SyncServerResponse::Unauthorized(SyncServerUnauthorized::new(
            SyncServerAuthorizationCode::ActionForbidden,
            false,
        ));
    }
    if status == 429 {
        return SyncServerResponse::RetryableFailure(
            SyncServerRetryableFailure::new(SyncServerTransientCode::RateLimited, None, None)
                .expect("no retry delay is always valid"),
        );
    }
    if status >= 500 {
        return SyncServerResponse::RetryableFailure(
            SyncServerRetryableFailure::new(
                SyncServerTransientCode::TemporarilyUnavailable,
                None,
                None,
            )
            .expect("no retry delay is always valid"),
        );
    }
    if message.contains("mycology_revision_conflict")
        || message.contains("mycology_cycle_not_found_or_revision_conflict")
    {
        return SyncServerResponse::Conflict(SyncServerConflict::new(
            operation_id,
            SyncServerConflictCode::ConcurrentModification,
            None,
            None,
        ));
    }
    let code = if message.contains("mycology_payload_digest_mismatch") {
        SyncServerRejectionCode::PayloadDigestMismatch
    } else if message.contains("mycology_operation_payload_mismatch") {
        SyncServerRejectionCode::OperationIdPayloadMismatch
    } else {
        SyncServerRejectionCode::InvalidEnvelope
    };
    SyncServerResponse::Rejected(SyncServerRejected::new(code, None))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;

    #[derive(Default)]
    struct RecordingTransport {
        request: RefCell<Option<(String, String, String, Value)>>,
        response: RefCell<(u16, String)>,
    }

    impl crate::SupabaseRpcTransport for RecordingTransport {
        type Error = &'static str;

        async fn post_json(
            &self,
            url: &str,
            key: &str,
            token: &str,
            body: &str,
        ) -> Result<(u16, String), Self::Error> {
            *self.request.borrow_mut() = Some((
                url.to_owned(),
                key.to_owned(),
                token.to_owned(),
                serde_json::from_str(body).unwrap(),
            ));
            Ok(self.response.borrow().clone())
        }
    }

    fn test_envelope() -> (ApplicationContext, SyncTransportEnvelope, String) {
        use cultureops_core::{
            ApplicationContext, OrganizationId, RequestId, SyncApplyRequest, SyncOperationId,
            SyncPayloadDigest, SyncProtocolVersion, UserId,
        };
        let context = ApplicationContext::new(
            UserId::parse("rpc-user").unwrap(),
            OrganizationId::parse("rpc-org").unwrap(),
            RequestId::parse("rpc-request").unwrap(),
        );
        let canonical = r#"{"cycle_id":"CYC-1","event":{"event_id":"EVT-1","kind":{"type":"inoculated"},"occurred_at":100},"inoculum_culture_id":"CUL-1","schema_version":1,"substrate_material_id":"MAT-1"}"#.to_owned();
        let scope = LocalStorageScope::from_context(&context);
        let operation = cultureops_core::SyncOperation::new_versioned_from_canonical_bytes(
            SyncOperationId::parse("myco-operation-1").unwrap(),
            scope,
            canonical.clone(),
            PAYLOAD_KIND,
            PAYLOAD_SCHEMA_VERSION_V1,
            "rfc8785-jcs",
            canonical.as_bytes(),
        )
        .unwrap();
        let digest = SyncPayloadDigest::sha256(canonical.as_bytes());
        let request = SyncApplyRequest::new(context.clone(), operation, digest).unwrap();
        let envelope = SyncTransportEnvelope::from_apply_request(
            request,
            SyncProtocolVersion::CURRENT,
            PAYLOAD_SCHEMA_VERSION_V1,
            Some(0),
        )
        .unwrap();
        (context, envelope, canonical)
    }

    fn test_envelope_v2() -> (ApplicationContext, SyncTransportEnvelope, String) {
        use cultureops_core::{
            ApplicationContext, OrganizationId, RequestId, SyncApplyRequest, SyncOperationId,
            SyncPayloadDigest, SyncProtocolVersion, UserId,
        };
        let context = ApplicationContext::new(
            UserId::parse("rpc-user").unwrap(),
            OrganizationId::parse("rpc-org").unwrap(),
            RequestId::parse("rpc-request").unwrap(),
        );
        let canonical = r#"{"biological_catalog_version_id":"catalog-v7","biological_strain_id":"strain-v7-1","cycle_id":"CYC-1","event":{"event_id":"EVT-1","kind":{"type":"inoculated"},"occurred_at":100},"inoculum_culture_id":"CUL-1","schema_version":2,"substrate_material_id":"MAT-1"}"#.to_owned();
        let scope = LocalStorageScope::from_context(&context);
        let operation = cultureops_core::SyncOperation::new_versioned_from_canonical_bytes(
            SyncOperationId::parse("myco-operation-v2").unwrap(),
            scope,
            canonical.clone(),
            PAYLOAD_KIND,
            2,
            "rfc8785-jcs",
            canonical.as_bytes(),
        )
        .unwrap();
        let digest = SyncPayloadDigest::sha256(canonical.as_bytes());
        let request = SyncApplyRequest::new(context.clone(), operation, digest).unwrap();
        let envelope = SyncTransportEnvelope::from_apply_request(
            request,
            SyncProtocolVersion::CURRENT,
            2,
            Some(0),
        )
        .unwrap();
        (context, envelope, canonical)
    }

    #[test]
    fn sends_v2_biological_provenance_payload_to_authenticated_rpc() {
        let (context, envelope, canonical) = test_envelope_v2();
        let digest = hex_digest(envelope.payload_digest().as_bytes());
        let transport = RecordingTransport::default();
        *transport.response.borrow_mut() = (
            200,
            format!(
                r#"{{"operation_id":"myco-operation-v2","event_id":"EVT-1","cycle_revision":1,"server_timestamp":110,"payload_sha256":"{digest}"}}"#
            ),
        );
        let client = MycologyCultivationRpcTransport::new(
            transport,
            "https://project.supabase.co",
            "publishable-key",
            SupabaseAuthenticatedSession::from_verified_parts_for_test(
                context,
                "user-access-token",
            ),
        )
        .unwrap();
        let response = block_on(client.send_rpc(&envelope)).unwrap();
        assert!(matches!(response, SyncServerResponse::Applied(_)));
        let request = client.transport.request.borrow();
        let (_, _, _, body) = request.as_ref().unwrap();
        assert_eq!(body["p_canonical_payload"], canonical);
        assert_eq!(body["p_payload_sha256"], digest);
    }

    #[test]
    fn sends_exact_canonical_payload_and_digest_to_authenticated_rpc() {
        let (context, envelope, canonical) = test_envelope();
        let digest = hex_digest(envelope.payload_digest().as_bytes());
        let transport = RecordingTransport::default();
        *transport.response.borrow_mut() = (
            200,
            format!(
                r#"{{"operation_id":"myco-operation-1","event_id":"EVT-1","cycle_revision":1,"server_timestamp":110,"payload_sha256":"{digest}"}}"#
            ),
        );
        let client = MycologyCultivationRpcTransport::new(
            transport,
            "https://project.supabase.co",
            "publishable-key",
            SupabaseAuthenticatedSession::from_verified_parts_for_test(
                context,
                "user-access-token",
            ),
        )
        .unwrap();
        let response = block_on(client.send_rpc(&envelope)).unwrap();
        assert!(matches!(response, SyncServerResponse::Applied(_)));
        let request = client.transport.request.borrow();
        let (url, key, token, body) = request.as_ref().unwrap();
        assert_eq!(
            url,
            "https://project.supabase.co/rest/v1/rpc/accept_mycology_cultivation_event"
        );
        assert_eq!(key, "publishable-key");
        assert_eq!(token, "user-access-token");
        assert_eq!(body["p_canonical_payload"], canonical);
        assert_eq!(body["p_payload_sha256"], digest);
        assert_eq!(body["p_expected_revision"], 0);
        assert_eq!(body["p_organization_id"], "rpc-org");
    }

    #[test]
    fn rejects_rpc_receipts_that_do_not_echo_the_verified_digest() {
        let (context, envelope, _) = test_envelope();
        let transport = RecordingTransport::default();
        *transport.response.borrow_mut() = (
            200,
            r#"{"operation_id":"myco-operation-1","event_id":"EVT-1","cycle_revision":1,"server_timestamp":1700000000,"payload_sha256":"0000000000000000000000000000000000000000000000000000000000000000"}"#.to_owned(),
        );
        let client = MycologyCultivationRpcTransport::new(
            transport,
            "https://project.supabase.co",
            "publishable-key",
            SupabaseAuthenticatedSession::from_verified_parts_for_test(
                context,
                "user-access-token",
            ),
        )
        .unwrap();
        assert_eq!(
            block_on(client.send_rpc(&envelope)),
            Err(MycologyCultivationRpcError::InvalidResponse)
        );
    }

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

    #[test]
    fn envelope_preparation_reads_scoped_sqlite_history_and_pins_each_event_revision() {
        use cultureops_core::{
            ApplicationContext, ApplicationTransaction, LocalStorageScope, OrganizationId,
            RequestId, SyncOperationId, UserId,
        };
        use cultureops_mycology::{
            CultivationCycle, CultivationCycleId, CultivationEventId, CultivationRegister,
            CultureId, MaterialReference,
        };
        use cultureops_mycology_storage_sqlite::MycologySqliteStore;
        use cultureops_storage_sqlite::SqliteLocalStore;
        use std::sync::atomic::{AtomicU64, Ordering};

        static NEXT_DB: AtomicU64 = AtomicU64::new(1);
        let id = NEXT_DB.fetch_add(1, Ordering::Relaxed);
        let path = std::env::temp_dir().join(format!(
            "mycology-envelope-prepare-{}-{id}.sqlite",
            std::process::id()
        ));
        let store = SqliteLocalStore::open(&path).unwrap();
        let persistence = MycologySqliteStore::new(&store);
        let context = ApplicationContext::new(
            UserId::parse("envelope-user").unwrap(),
            OrganizationId::parse("envelope-org").unwrap(),
            RequestId::parse("envelope-request").unwrap(),
        );
        let scope = LocalStorageScope::from_context(&context);
        let mut cycle = CultivationCycle::start(
            CultivationCycleId::parse("cycle-prepare-1").unwrap(),
            CultureId::parse("culture-prepare-1").unwrap(),
            MaterialReference::new("substrate-prepare-1").unwrap(),
            CultivationEventId::parse("event-prepare-0").unwrap(),
            100,
        )
        .unwrap();
        let mut register = CultivationRegister::new();
        register.register(cycle.clone()).unwrap();
        let mut tx = store.begin_local(&scope).unwrap();
        cultureops_core::MycologyCultivationRegisterPort::save_cultivation_register(
            &persistence,
            &mut tx,
            &context,
            &register,
        )
        .unwrap();
        tx.commit().unwrap();

        let initial_payload =
            cultureops_core::MycologyCultivationSyncPayload::new(&cycle, cycle.events()[0].clone());
        let initial_operation = cultureops_core::mycology_cultivation_sync_operation_v1(
            SyncOperationId::parse("cycle-prepare-op-0").unwrap(),
            scope.clone(),
            initial_payload,
        )
        .unwrap();
        let initial = prepare_mycology_cultivation_envelope(
            &store,
            &persistence,
            &context,
            &initial_operation,
        )
        .unwrap();
        assert_eq!(initial.envelope.expected_revision(), Some(0));

        cycle
            .begin_fruiting(CultivationEventId::parse("event-prepare-1").unwrap(), 110)
            .unwrap();
        let mut register = CultivationRegister::new();
        register.register(cycle.clone()).unwrap();
        let mut tx = store.begin_local(&scope).unwrap();
        cultureops_core::MycologyCultivationRegisterPort::save_cultivation_register(
            &persistence,
            &mut tx,
            &context,
            &register,
        )
        .unwrap();
        tx.commit().unwrap();

        let fruiting_payload =
            cultureops_core::MycologyCultivationSyncPayload::new(&cycle, cycle.events()[1].clone());
        let fruiting_operation = cultureops_core::mycology_cultivation_sync_operation_v1(
            SyncOperationId::parse("cycle-prepare-op-1").unwrap(),
            scope,
            fruiting_payload,
        )
        .unwrap();
        let fruiting = prepare_mycology_cultivation_envelope(
            &store,
            &persistence,
            &context,
            &fruiting_operation,
        )
        .unwrap();
        assert_eq!(fruiting.envelope.expected_revision(), Some(1));

        drop(store);
        let _ = std::fs::remove_file(&path);
        let _ = std::fs::remove_file(path.with_extension("sqlite-wal"));
        let _ = std::fs::remove_file(path.with_extension("sqlite-shm"));
    }

    #[test]
    fn mycology_worker_claims_dispatches_and_acknowledges_through_shared_runtime() {
        use cultureops_core::{
            ApplicationContext, ApplicationTransaction, LocalStorageScope, OfflineSyncQueuePort,
            OrganizationId, RequestId, SyncCapabilityDocument, SyncDeliveryOwnerToken,
            SyncDigestCapability, SyncPayloadSchemaCapability, SyncRetryPolicy, UserId,
        };
        use cultureops_mycology::{
            CultivationCycle, CultivationCycleId, CultivationEventId, CultivationRegister,
            CultureId, MaterialReference,
        };
        use cultureops_mycology_storage_sqlite::MycologySqliteStore;
        use cultureops_storage_sqlite::SqliteLocalStore;
        use cultureops_sync_runtime::{
            SyncRuntimeApplyResult, SyncRuntimePolicy, SyncRuntimeWorkerOutcome,
        };
        use std::sync::atomic::{AtomicU64, Ordering};

        static NEXT_DB: AtomicU64 = AtomicU64::new(1);
        let id = NEXT_DB.fetch_add(1, Ordering::Relaxed);
        let path = std::env::temp_dir().join(format!(
            "mycology-worker-{}-{id}.sqlite",
            std::process::id()
        ));
        let store = SqliteLocalStore::open(&path).unwrap();
        let persistence = MycologySqliteStore::new(&store);
        let context = ApplicationContext::new(
            UserId::parse("worker-user").unwrap(),
            OrganizationId::parse("worker-org").unwrap(),
            RequestId::parse("worker-request").unwrap(),
        );
        let scope = LocalStorageScope::from_context(&context);
        let cycle = CultivationCycle::start(
            CultivationCycleId::parse("worker-cycle-1").unwrap(),
            CultureId::parse("worker-culture-1").unwrap(),
            MaterialReference::new("worker-substrate-1").unwrap(),
            CultivationEventId::parse("worker-event-0").unwrap(),
            100,
        )
        .unwrap();
        let mut register = CultivationRegister::new();
        register.register(cycle).unwrap();
        let mut tx = store.begin_local(&scope).unwrap();
        cultureops_core::MycologyCultivationRegisterPort::save_cultivation_register(
            &persistence,
            &mut tx,
            &context,
            &register,
        )
        .unwrap();
        tx.commit().unwrap();

        let mut tx = store.begin_local(&scope).unwrap();
        let pending = store.pending_entries(&mut tx, &scope, 8).unwrap();
        tx.commit().unwrap();
        assert_eq!(pending.len(), 1);
        let operation = pending[0].operation();
        let operation_id = operation.id().as_str().to_owned();
        let digest = hex_digest(operation.payload_metadata().unwrap().digest().as_bytes());
        let payload: Value = serde_json::from_str(operation.payload()).unwrap();
        let event_id = payload["event"]["event_id"].as_str().unwrap();
        let response = format!(
            r#"{{"operation_id":"{operation_id}","event_id":"{event_id}","cycle_revision":1,"server_timestamp":110,"payload_sha256":"{digest}"}}"#
        );

        let transport = RecordingTransport::default();
        *transport.response.borrow_mut() = (200, response);
        let session = SupabaseAuthenticatedSession::from_verified_parts_for_test(
            context.clone(),
            "worker-access-token",
        );
        let client = MycologyCultivationRpcTransport::new(
            transport,
            "https://project.supabase.co",
            "publishable-key",
            session,
        )
        .unwrap();
        let capabilities = SyncCapabilityDocument::new(
            1,
            vec![1],
            vec![SyncPayloadSchemaCapability::new("mycology.cultivation-event", vec![1]).unwrap()],
            false,
            1,
            4096,
            2048,
            vec![SyncDigestCapability::new("sha256", "rfc8785-jcs").unwrap()],
            vec!["per-item-results".into()],
        )
        .unwrap();
        let retry_policy = SyncRetryPolicy::new(5, 60).unwrap();
        let runtime_policy = SyncRuntimePolicy::new(120, 60, 10).unwrap();
        let mismatched_context = ApplicationContext::new(
            UserId::parse("different-user").unwrap(),
            OrganizationId::parse("worker-org").unwrap(),
            RequestId::parse("different-request").unwrap(),
        );
        let mismatch = block_on(run_one_mycology_cultivation_sync_worker(
            &store,
            &store,
            &persistence,
            &client,
            &mismatched_context,
            &capabilities,
            8,
            100,
            &retry_policy,
            None,
            &runtime_policy,
            90,
            || Ok::<_, &'static str>(SyncDeliveryOwnerToken::parse("unused-owner").unwrap()),
            || 110,
        ))
        .unwrap_err();
        assert!(matches!(
            mismatch,
            MycologyCultivationWorkerError::SessionScopeMismatch
        ));
        let mut tx = store.begin_local(&scope).unwrap();
        let still_pending = store.pending_entries(&mut tx, &scope, 8).unwrap();
        tx.commit().unwrap();
        assert_eq!(still_pending.len(), 1);

        let outcome = block_on(run_one_mycology_cultivation_sync_worker(
            &store,
            &store,
            &persistence,
            &client,
            &context,
            &capabilities,
            8,
            100,
            &retry_policy,
            None,
            &runtime_policy,
            90,
            || Ok::<_, &'static str>(SyncDeliveryOwnerToken::parse("worker-owner").unwrap()),
            || 110,
        ))
        .unwrap();
        assert_eq!(
            outcome,
            SyncRuntimeWorkerOutcome::Delivered(SyncRuntimeApplyResult::Accepted {
                acknowledged_at: 110,
                server_revision: 1,
            })
        );

        let mut tx = store.begin_local(&scope).unwrap();
        let pending = store.pending_entries(&mut tx, &scope, 8).unwrap();
        tx.commit().unwrap();
        assert!(pending.is_empty());
        let request = client.transport.request.borrow();
        let (_, key, token, body) = request.as_ref().unwrap();
        assert_eq!(key, "publishable-key");
        assert_eq!(token, "worker-access-token");
        assert_eq!(body["p_expected_revision"], 0);
        assert_eq!(body["p_operation_id"].as_str(), Some(operation_id.as_str()));

        drop(store);
        let _ = std::fs::remove_file(&path);
        let _ = std::fs::remove_file(path.with_extension("sqlite-wal"));
        let _ = std::fs::remove_file(path.with_extension("sqlite-shm"));
    }

    #[test]
    fn mycology_worker_dispatches_and_acknowledges_v2_biological_provenance_through_shared_runtime()
    {
        use cultureops_core::{
            ApplicationContext, ApplicationTransaction, LocalStorageScope, OfflineSyncQueuePort,
            OrganizationId, RequestId, SyncCapabilityDocument, SyncDeliveryOwnerToken,
            SyncDigestCapability, SyncPayloadSchemaCapability, SyncRetryPolicy, UserId,
        };
        use cultureops_mycology::{
            BiologicalStrainReference, CultivationCycle, CultivationCycleId, CultivationEventId,
            CultivationRegister, CultureId, MaterialReference, StrainId,
        };
        use cultureops_mycology_storage_sqlite::MycologySqliteStore;
        use cultureops_storage_sqlite::SqliteLocalStore;
        use cultureops_sync_runtime::{
            SyncRuntimeApplyResult, SyncRuntimePolicy, SyncRuntimeWorkerOutcome,
        };
        use std::sync::atomic::{AtomicU64, Ordering};

        static NEXT_DB: AtomicU64 = AtomicU64::new(1);
        let id = NEXT_DB.fetch_add(1, Ordering::Relaxed);
        let path = std::env::temp_dir().join(format!(
            "mycology-worker-v2-{}-{id}.sqlite",
            std::process::id()
        ));
        let store = SqliteLocalStore::open(&path).unwrap();
        let persistence = MycologySqliteStore::new(&store);
        let context = ApplicationContext::new(
            UserId::parse("worker-v2-user").unwrap(),
            OrganizationId::parse("worker-v2-org").unwrap(),
            RequestId::parse("worker-v2-request").unwrap(),
        );
        let scope = LocalStorageScope::from_context(&context);
        let cycle = CultivationCycle::start_with_biological_strain(
            CultivationCycleId::parse("worker-v2-cycle-1").unwrap(),
            CultureId::parse("worker-v2-culture-1").unwrap(),
            MaterialReference::new("worker-v2-substrate-1").unwrap(),
            BiologicalStrainReference::new("catalog-v7", StrainId::parse("strain-v7-1").unwrap())
                .unwrap(),
            CultivationEventId::parse("worker-v2-event-0").unwrap(),
            100,
        )
        .unwrap();
        let mut register = CultivationRegister::new();
        register.register(cycle).unwrap();
        let mut tx = store.begin_local(&scope).unwrap();
        cultureops_core::MycologyCultivationRegisterPort::save_cultivation_register(
            &persistence,
            &mut tx,
            &context,
            &register,
        )
        .unwrap();
        tx.commit().unwrap();

        let mut tx = store.begin_local(&scope).unwrap();
        let pending = store.pending_entries(&mut tx, &scope, 8).unwrap();
        tx.commit().unwrap();
        assert_eq!(pending.len(), 1);
        let operation = pending[0].operation();
        let operation_id = operation.id().as_str().to_owned();
        let digest = hex_digest(operation.payload_metadata().unwrap().digest().as_bytes());
        let payload: Value = serde_json::from_str(operation.payload()).unwrap();
        assert_eq!(payload["schema_version"], 2);
        assert_eq!(payload["biological_catalog_version_id"], "catalog-v7");
        assert_eq!(payload["biological_strain_id"], "strain-v7-1");
        let event_id = payload["event"]["event_id"].as_str().unwrap();
        let response = format!(
            r#"{{"operation_id":"{operation_id}","event_id":"{event_id}","cycle_revision":1,"server_timestamp":110,"payload_sha256":"{digest}"}}"#
        );

        let transport = RecordingTransport::default();
        *transport.response.borrow_mut() = (200, response);
        let session = SupabaseAuthenticatedSession::from_verified_parts_for_test(
            context.clone(),
            "worker-v2-access-token",
        );
        let client = MycologyCultivationRpcTransport::new(
            transport,
            "https://project.supabase.co",
            "publishable-key",
            session,
        )
        .unwrap();
        let capabilities = SyncCapabilityDocument::new(
            1,
            vec![1],
            vec![
                SyncPayloadSchemaCapability::new("mycology.cultivation-event", vec![1, 2]).unwrap(),
            ],
            false,
            1,
            4096,
            2048,
            vec![SyncDigestCapability::new("sha256", "rfc8785-jcs").unwrap()],
            vec!["per-item-results".into()],
        )
        .unwrap();
        let retry_policy = SyncRetryPolicy::new(5, 60).unwrap();
        let runtime_policy = SyncRuntimePolicy::new(120, 60, 10).unwrap();
        let mismatched_context = ApplicationContext::new(
            UserId::parse("different-v2-user").unwrap(),
            OrganizationId::parse("worker-org").unwrap(),
            RequestId::parse("different-request").unwrap(),
        );
        let mismatch = block_on(run_one_mycology_cultivation_sync_worker(
            &store,
            &store,
            &persistence,
            &client,
            &mismatched_context,
            &capabilities,
            8,
            100,
            &retry_policy,
            None,
            &runtime_policy,
            90,
            || Ok::<_, &'static str>(SyncDeliveryOwnerToken::parse("unused-owner").unwrap()),
            || 110,
        ))
        .unwrap_err();
        assert!(matches!(
            mismatch,
            MycologyCultivationWorkerError::SessionScopeMismatch
        ));
        let mut tx = store.begin_local(&scope).unwrap();
        let still_pending = store.pending_entries(&mut tx, &scope, 8).unwrap();
        tx.commit().unwrap();
        assert_eq!(still_pending.len(), 1);

        let outcome = block_on(run_one_mycology_cultivation_sync_worker(
            &store,
            &store,
            &persistence,
            &client,
            &context,
            &capabilities,
            8,
            100,
            &retry_policy,
            None,
            &runtime_policy,
            90,
            || Ok::<_, &'static str>(SyncDeliveryOwnerToken::parse("worker-v2-owner").unwrap()),
            || 110,
        ))
        .unwrap();
        assert_eq!(
            outcome,
            SyncRuntimeWorkerOutcome::Delivered(SyncRuntimeApplyResult::Accepted {
                acknowledged_at: 110,
                server_revision: 1,
            })
        );

        let mut tx = store.begin_local(&scope).unwrap();
        let pending = store.pending_entries(&mut tx, &scope, 8).unwrap();
        tx.commit().unwrap();
        assert!(pending.is_empty());
        let request = client.transport.request.borrow();
        let (_, key, token, body) = request.as_ref().unwrap();
        assert_eq!(key, "publishable-key");
        assert_eq!(token, "worker-v2-access-token");
        assert_eq!(body["p_expected_revision"], 0);
        assert_eq!(body["p_operation_id"].as_str(), Some(operation_id.as_str()));
        let canonical_payload: Value =
            serde_json::from_str(body["p_canonical_payload"].as_str().unwrap()).unwrap();
        assert_eq!(canonical_payload["schema_version"], 2);
        assert_eq!(
            canonical_payload["biological_catalog_version_id"],
            "catalog-v7"
        );
        assert_eq!(
            canonical_payload["biological_strain_id"],
            "strain-v7-1"
        );

        drop(store);
        let _ = std::fs::remove_file(&path);
        let _ = std::fs::remove_file(path.with_extension("sqlite-wal"));
        let _ = std::fs::remove_file(path.with_extension("sqlite-shm"));
    }

    #[test]
    fn maps_digest_mismatch_to_a_permanent_rejection() {
        let operation_id = cultureops_core::SyncOperationId::parse("myco-op-1").unwrap();
        let response = map_rpc_error(
            400,
            r#"{"message":"mycology_payload_digest_mismatch"}"#,
            operation_id,
        );
        assert!(matches!(
            response,
            SyncServerResponse::Rejected(ref rejected)
                if rejected.code() == SyncServerRejectionCode::PayloadDigestMismatch
        ));
    }

    #[test]
    fn maps_revision_conflict_to_a_conflict_not_a_retryable_transport_error() {
        let operation_id = cultureops_core::SyncOperationId::parse("myco-op-2").unwrap();
        let response = map_rpc_error(
            400,
            r#"{"message":"mycology_revision_conflict"}"#,
            operation_id,
        );
        assert!(matches!(
            response,
            SyncServerResponse::Conflict(ref conflict)
                if conflict.code() == SyncServerConflictCode::ConcurrentModification
        ));
    }

    #[test]
    fn native_ureq_rpc_transport_posts_authenticated_json_and_preserves_http_status() {
        use std::io::{Read, Write};
        use std::net::TcpListener;
        use std::time::Duration;

        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = listener.local_addr().unwrap();
        let server = std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            stream
                .set_read_timeout(Some(Duration::from_secs(2)))
                .unwrap();
            let mut request = Vec::new();
            let mut header_end = None;
            let mut content_length = 0usize;
            let mut buffer = [0u8; 1024];
            loop {
                let read = stream.read(&mut buffer).unwrap();
                if read == 0 {
                    break;
                }
                request.extend_from_slice(&buffer[..read]);
                if header_end.is_none() {
                    if let Some(position) =
                        request.windows(4).position(|window| window == b"\r\n\r\n")
                    {
                        header_end = Some(position + 4);
                        let headers = String::from_utf8_lossy(&request[..position]);
                        content_length = headers
                            .lines()
                            .find_map(|line| {
                                let (name, value) = line.split_once(':')?;
                                name.eq_ignore_ascii_case("content-length")
                                    .then(|| value.trim().parse::<usize>().ok())
                                    .flatten()
                            })
                            .unwrap_or(0);
                    }
                }
                if let Some(end) = header_end {
                    if request.len() >= end + content_length {
                        break;
                    }
                }
            }
            stream
                .write_all(
                    b"HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: 11\r\nConnection: close\r\n\r\n{\"ok\":true}",
                )
                .unwrap();
            String::from_utf8(request).unwrap()
        });

        let url = format!("http://{address}/rest/v1/rpc/accept_mycology_cultivation_event");
        let (status, body) = block_on(UreqSupabaseRpcTransport::default().post_json(
            &url,
            "public-key",
            "short-lived-access-token",
            r#"{"p_operation_id":"op-1"}"#,
        ))
        .unwrap();

        assert_eq!(status, 200);
        assert_eq!(body, r#"{"ok":true}"#);
        let request = server.join().unwrap();
        let lower = request.to_ascii_lowercase();
        assert!(request.starts_with("POST /rest/v1/rpc/accept_mycology_cultivation_event "));
        assert!(lower.contains("apikey: public-key"));
        assert!(lower.contains("authorization: bearer short-lived-access-token"));
        assert!(lower.contains("content-type: application/json"));
        assert!(request.ends_with(r#"{"p_operation_id":"op-1"}"#));
    }

    #[test]
    fn digest_hex_encoding_is_lowercase_and_fixed_width() {
        assert_eq!(hex_digest(&[0xab; 32]), "ab".repeat(32));
    }
}
