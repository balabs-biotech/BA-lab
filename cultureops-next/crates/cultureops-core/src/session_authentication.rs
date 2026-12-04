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
    let context = sessions
        .authenticate(credential)
        .map_err(AuthenticatedSyncApplyError::Authentication)?;

    let request = crate::SyncApplyRequest::new(context, operation, payload_digest)
        .map_err(|_| AuthenticatedSyncApplyError::RequestScopeMismatch)?;

    crate::apply_sync_operation(unit_of_work, authorization, apply_port, request)
        .map_err(AuthenticatedSyncApplyError::Apply)
}
