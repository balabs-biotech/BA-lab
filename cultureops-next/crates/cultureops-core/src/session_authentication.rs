//! Server-side session authentication boundary.
//!
//! This module deliberately does not parse JWTs, trust client-supplied user or
//! organization identifiers, or implement a particular identity provider.
//! A server adapter must validate the credential, session expiry, revocation,
//! account state and organization selection before returning an
//! ApplicationContext. The returned context must be derived from trusted
//! session and membership state, never from an untrusted request body.
//!
//! This port is the authentication boundary; AuthorizationPort remains a
//! separate mandatory membership/permission check for protected operations.
//!
//! Session validity is evaluated when `authenticate` succeeds for the
//! request. Unless an adapter explicitly provides transaction-bound session
//! validation, this is a request-boundary snapshot: expiry or revocation after
//! that point does not retroactively cancel work already admitted. Strict
//! revocation during an in-flight operation requires a database guarantee
//! coordinated with the protected transaction (for example, locking the
//! session/version row or checking a session epoch under serializable
//! isolation). Do not claim that behavior from this trait alone.
//!
//! The adapter must derive the active organization on every request from
//! trusted session/membership state. A client-side organization switch or
//! cached ApplicationContext is never authority for a later request.

use crate::ApplicationContext;
use std::fmt;

/// Opaque bearer/session credential supplied to a trusted authentication
/// adapter. Its contents are intentionally omitted from Debug output.
pub struct SessionCredential(String);

impl SessionCredential {
    /// Wraps a credential without interpreting or validating it.
    ///
    /// Validation belongs to the SessionAuthenticationPort implementation.
    pub fn new(value: impl Into<String>) -> Self {
        Self(value.into())
    }

    /// Exposes the credential to the authentication adapter only.
    pub fn expose_to_authenticator(&self) -> &str {
        &self.0
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
}

impl fmt::Debug for SessionCredential {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("SessionCredential([REDACTED])")
    }
}

/// Authenticates a session and derives the trusted application identity.
///
/// Implementations must reject expired, revoked, malformed or disabled
/// sessions. The organization in the returned context must be selected from
/// verified membership/session state. Client-provided user and organization
/// identifiers must not be treated as proof of identity or membership.
///
/// Successful authentication is the request's session-validity checkpoint.
/// The trait does not itself keep the session locked or revalidate it at the
/// eventual database commit. An adapter requiring strict in-flight
/// revocation must coordinate session state with the protected transaction;
/// otherwise it must document request-boundary snapshot semantics.
///
/// This port does not replace AuthorizationPort or database RLS.
pub trait SessionAuthenticationPort {
    type Error;

    fn authenticate(
        &self,
        credential: &SessionCredential,
    ) -> Result<ApplicationContext, Self::Error>;
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{OrganizationId, RequestId, UserId};

    #[test]
    fn session_credential_debug_never_exposes_secret_material() {
        let credential = SessionCredential::new("sensitive-session-token");
        let rendered = format!("{credential:?}");

        assert_eq!(rendered, "SessionCredential([REDACTED])");
        assert!(!rendered.contains("sensitive-session-token"));
    }

    #[test]
    fn session_credential_exposes_opaque_value_only_through_adapter_accessor() {
        let credential = SessionCredential::new("opaque-token");
        assert_eq!(credential.expose_to_authenticator(), "opaque-token");
        assert!(!credential.is_empty());
        assert!(SessionCredential::new("").is_empty());
    }

    struct TrustedSessionAdapter;

    impl SessionAuthenticationPort for TrustedSessionAdapter {
        type Error = &'static str;

        fn authenticate(
            &self,
            credential: &SessionCredential,
        ) -> Result<ApplicationContext, Self::Error> {
            if credential.expose_to_authenticator() != "valid-session" {
                return Err("invalid session");
            }

            Ok(ApplicationContext::new(
                UserId::parse("session-user").unwrap(),
                OrganizationId::parse("session-org").unwrap(),
                RequestId::parse("session-request").unwrap(),
            ))
        }
    }

    #[test]
    fn authentication_adapter_returns_identity_from_verified_session() {
        let adapter = TrustedSessionAdapter;
        let context = adapter
            .authenticate(&SessionCredential::new("valid-session"))
            .unwrap();

        assert_eq!(context.user_id().as_str(), "session-user");
        assert_eq!(context.organization_id().as_str(), "session-org");
    }

    #[test]
    fn authentication_adapter_rejects_invalid_session() {
        let adapter = TrustedSessionAdapter;
        assert_eq!(
            adapter.authenticate(&SessionCredential::new("untrusted")),
            Err("invalid session")
        );
    }
}

/// Failure boundary for a sync operation submitted with a session credential.
#[derive(Debug, PartialEq)]
pub enum AuthenticatedSyncApplyError<
    AuthenticationError,
    UnitOfWorkError,
    AuthorizationError,
    ApplyError,
> {
    MissingCredential,
    Authentication(AuthenticationError),
    RequestScopeMismatch,
    Apply(crate::SyncApplyServiceError<UnitOfWorkError, AuthorizationError, ApplyError>),
}

/// Authenticates the session before constructing the sync request or opening
/// the application transaction.
///
/// Unlike `apply_sync_operation`, this entry point accepts no caller-built
/// ApplicationContext. The context used for scope binding and authorization
/// comes exclusively from SessionAuthenticationPort. A mismatch between the
/// authenticated user/org and the operation's local scope is rejected before
/// the unit of work begins.
///
/// Session expiry/revocation is evaluated by `authenticate` before the
/// application transaction starts. This function does not promise to cancel
/// an operation if the session changes immediately afterward; strict
/// in-flight revocation requires an adapter-level transaction-bound
/// guarantee. If the commit result becomes unknown to the client, the client
/// must replay the identical operation ID and payload digest so the server
/// can return the original durable receipt.
#[allow(clippy::type_complexity)]
pub fn apply_sync_operation_with_session<U, S, A, P, Payload>(
    unit_of_work: &U,
    sessions: &S,
    authorization: &A,
    apply_port: &P,
    credential: &SessionCredential,
    operation: crate::SyncOperation<Payload>,
    payload_digest: crate::SyncPayloadDigest,
) -> Result<
    crate::SyncApplyOutcome,
    AuthenticatedSyncApplyError<S::Error, U::Error, A::Error, P::Error>,
>
where
    U: crate::ApplicationUnitOfWork,
    S: SessionAuthenticationPort,
    A: crate::AuthorizationPort<U::Transaction>,
    P: crate::IdempotentSyncApplyPort<U::Transaction, Payload>,
{
    if credential.is_empty() {
        return Err(AuthenticatedSyncApplyError::MissingCredential);
    }

    let context = sessions
        .authenticate(credential)
        .map_err(AuthenticatedSyncApplyError::Authentication)?;

    let request = crate::SyncApplyRequest::new(context, operation, payload_digest)
        .map_err(|_| AuthenticatedSyncApplyError::RequestScopeMismatch)?;

    crate::apply_sync_operation(unit_of_work, authorization, apply_port, request)
        .map_err(AuthenticatedSyncApplyError::Apply)
}

#[cfg(test)]
mod authenticated_sync_tests {
    use super::*;
    use crate::{
        ApplicationTransaction, ApplicationUnitOfWork, AuthorizationDecision, AuthorizationPort,
        AuthorizationRequest, IdempotentSyncApplyPort, SyncApplyRequest, SyncOperation,
        SyncOperationId, SyncPayloadDigest,
    };
    use std::sync::{
        atomic::{AtomicUsize, Ordering},
        Arc,
    };

    fn test_scope() -> crate::LocalStorageScope {
        let context = ApplicationContext::new(
            crate::UserId::parse("user").unwrap(),
            crate::OrganizationId::parse("org").unwrap(),
            crate::RequestId::parse("request").unwrap(),
        );
        crate::LocalStorageScope::from_context(&context)
    }

    struct TestTransaction;

    impl ApplicationTransaction for TestTransaction {
        type Error = &'static str;

        fn commit(self) -> Result<(), Self::Error> {
            Ok(())
        }
    }

    struct TestUnitOfWork(Arc<AtomicUsize>);

    impl ApplicationUnitOfWork for TestUnitOfWork {
        type Error = &'static str;
        type Transaction = TestTransaction;

        fn begin(&self, _context: &ApplicationContext) -> Result<Self::Transaction, Self::Error> {
            self.0.fetch_add(1, Ordering::SeqCst);
            Ok(TestTransaction)
        }
    }

    struct TestAuthorization;

    impl AuthorizationPort<TestTransaction> for TestAuthorization {
        type Error = &'static str;

        fn authorize(
            &self,
            _transaction: &mut TestTransaction,
            _request: &AuthorizationRequest,
        ) -> Result<AuthorizationDecision, Self::Error> {
            Ok(AuthorizationDecision::Allowed)
        }
    }

    type RecordedAuthorization = Option<(String, String, String, crate::ApplicationPermission)>;

    struct RecordingAuthorization(Arc<std::sync::Mutex<RecordedAuthorization>>);

    impl AuthorizationPort<TestTransaction> for RecordingAuthorization {
        type Error = &'static str;

        fn authorize(
            &self,
            _transaction: &mut TestTransaction,
            request: &AuthorizationRequest,
        ) -> Result<AuthorizationDecision, Self::Error> {
            *self.0.lock().unwrap() = Some((
                request.context().user_id().as_str().to_owned(),
                request.context().organization_id().as_str().to_owned(),
                request.context().request_id().as_str().to_owned(),
                request.permission(),
            ));
            Ok(AuthorizationDecision::Allowed)
        }
    }

    struct TestApply;

    impl IdempotentSyncApplyPort<TestTransaction, String> for TestApply {
        type Error = &'static str;

        fn apply_once(
            &self,
            _transaction: &mut TestTransaction,
            _request: SyncApplyRequest<String>,
        ) -> Result<crate::SyncApplyOutcome, Self::Error> {
            Ok(crate::SyncApplyOutcome::Applied(
                crate::SyncApplyReceipt::new(
                    test_scope(),
                    SyncOperationId::parse("operation-1").unwrap(),
                    SyncPayloadDigest::new([7; 32]),
                    1,
                    100,
                ),
            ))
        }
    }

    struct AcceptedSessionAdapter;

    impl SessionAuthenticationPort for AcceptedSessionAdapter {
        type Error = &'static str;

        fn authenticate(
            &self,
            credential: &SessionCredential,
        ) -> Result<ApplicationContext, Self::Error> {
            if credential.expose_to_authenticator() != "valid-session" {
                return Err("invalid session");
            }

            Ok(ApplicationContext::new(
                crate::UserId::parse("user").unwrap(),
                crate::OrganizationId::parse("org").unwrap(),
                crate::RequestId::parse("trusted-request").unwrap(),
            ))
        }
    }

    struct RejectingSessionAdapter;

    impl SessionAuthenticationPort for RejectingSessionAdapter {
        type Error = &'static str;

        fn authenticate(
            &self,
            _credential: &SessionCredential,
        ) -> Result<ApplicationContext, Self::Error> {
            Err("session expired")
        }
    }

    #[test]
    fn authenticated_session_opens_transaction_and_applies_scoped_operation() {
        let begins = Arc::new(AtomicUsize::new(0));
        let unit = TestUnitOfWork(Arc::clone(&begins));
        let authorization_context = Arc::new(std::sync::Mutex::new(None));
        let authorization = RecordingAuthorization(Arc::clone(&authorization_context));
        let operation = SyncOperation::new(
            SyncOperationId::parse("operation-1").unwrap(),
            test_scope(),
            "payload".to_owned(),
        );

        let result = apply_sync_operation_with_session(
            &unit,
            &AcceptedSessionAdapter,
            &authorization,
            &TestApply,
            &SessionCredential::new("valid-session"),
            operation,
            SyncPayloadDigest::new([7; 32]),
        );

        assert!(matches!(result, Ok(crate::SyncApplyOutcome::Applied(_))));
        assert_eq!(begins.load(Ordering::SeqCst), 1);
        assert_eq!(
            *authorization_context.lock().unwrap(),
            Some((
                "user".to_owned(),
                "org".to_owned(),
                "trusted-request".to_owned(),
                crate::ApplicationPermission::Synchronize,
            ))
        );
    }

    #[test]
    fn operation_outside_authenticated_scope_is_rejected_before_transaction() {
        let begins = Arc::new(AtomicUsize::new(0));
        let unit = TestUnitOfWork(Arc::clone(&begins));
        let foreign_context = ApplicationContext::new(
            crate::UserId::parse("another-user").unwrap(),
            crate::OrganizationId::parse("another-org").unwrap(),
            crate::RequestId::parse("foreign-request").unwrap(),
        );
        let operation = SyncOperation::new(
            SyncOperationId::parse("operation-1").unwrap(),
            crate::LocalStorageScope::from_context(&foreign_context),
            "payload".to_owned(),
        );

        let result = apply_sync_operation_with_session(
            &unit,
            &AcceptedSessionAdapter,
            &TestAuthorization,
            &TestApply,
            &SessionCredential::new("valid-session"),
            operation,
            SyncPayloadDigest::new([7; 32]),
        );

        assert_eq!(
            result,
            Err(AuthenticatedSyncApplyError::RequestScopeMismatch)
        );
        assert_eq!(begins.load(Ordering::SeqCst), 0);
    }

    #[test]
    fn empty_credential_is_rejected_without_calling_authenticator_or_opening_transaction() {
        let begins = Arc::new(AtomicUsize::new(0));
        let unit = TestUnitOfWork(Arc::clone(&begins));
        let operation = SyncOperation::new(
            SyncOperationId::parse("operation-1").unwrap(),
            test_scope(),
            "payload".to_owned(),
        );

        let result = apply_sync_operation_with_session(
            &unit,
            &AcceptedSessionAdapter,
            &TestAuthorization,
            &TestApply,
            &SessionCredential::new(""),
            operation,
            SyncPayloadDigest::new([7; 32]),
        );

        assert_eq!(result, Err(AuthenticatedSyncApplyError::MissingCredential));
        assert_eq!(begins.load(Ordering::SeqCst), 0);
    }

    #[test]
    fn rejected_session_stops_before_opening_application_transaction() {
        let begins = Arc::new(AtomicUsize::new(0));
        let unit = TestUnitOfWork(Arc::clone(&begins));
        let scope = test_scope();
        let operation = SyncOperation::new(
            SyncOperationId::parse("operation-1").unwrap(),
            scope,
            "payload".to_owned(),
        );

        let result = apply_sync_operation_with_session(
            &unit,
            &RejectingSessionAdapter,
            &TestAuthorization,
            &TestApply,
            &SessionCredential::new("expired"),
            operation,
            SyncPayloadDigest::new([7; 32]),
        );

        assert_eq!(
            result,
            Err(AuthenticatedSyncApplyError::Authentication(
                "session expired"
            ))
        );
        assert_eq!(begins.load(Ordering::SeqCst), 0);
    }
}
