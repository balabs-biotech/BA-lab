//! Authorization contracts for protected application operations.
//!
//! This module describes the authorization boundary; it does not authenticate
//! users or grant access by itself. Identity adapters must construct
//! ApplicationContext only from verified identity, and infrastructure adapters
//! must enforce membership, permissions and tenant isolation on every request.
//! Supabase RLS remains a mandatory server-side enforcement layer.
//!
//! Callers must stop the operation on a denial or authorization error. An
//! adapter must never translate an unavailable authorization service into
//! Allowed. Authorization should be checked in the same transaction as the
//! protected read/write whenever the backend supports it.

use crate::{ApplicationContext, ApplicationTransaction};
use std::fmt;

/// Maximum length for an externally supplied protected-resource identifier.
pub const MAX_AUTHORIZATION_IDENTIFIER_BYTES: usize = 128;

/// Categories of resources whose access can be authorized.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ProtectedResourceKind {
    Culture,
    Sample,
    Observation,
    Measurement,
    Protocol,
    Experiment,
    Inventory,
    ProductionOperation,
    OrganizationSettings,
}

/// A resource reference paired with its domain category.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct AuthorizationTarget {
    kind: ProtectedResourceKind,
    identifier: String,
}

impl AuthorizationTarget {
    /// Validates a resource identifier before it reaches an adapter or query.
    pub fn new(
        kind: ProtectedResourceKind,
        identifier: impl Into<String>,
    ) -> Result<Self, AuthorizationTargetError> {
        let identifier = identifier.into();
        if identifier.trim().is_empty() || identifier.chars().any(char::is_control) {
            return Err(AuthorizationTargetError::InvalidIdentifier);
        }
        if identifier.len() > MAX_AUTHORIZATION_IDENTIFIER_BYTES {
            return Err(AuthorizationTargetError::IdentifierTooLong);
        }
        Ok(Self { kind, identifier })
    }

    pub fn kind(&self) -> ProtectedResourceKind {
        self.kind
    }

    pub fn identifier(&self) -> &str {
        &self.identifier
    }
}

/// Validation failures for a protected-resource identifier.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum AuthorizationTargetError {
    InvalidIdentifier,
    IdentifierTooLong,
}

impl fmt::Display for AuthorizationTargetError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidIdentifier => {
                formatter.write_str("invalid authorization target identifier")
            }
            Self::IdentifierTooLong => {
                formatter.write_str("authorization target identifier is too long")
            }
        }
    }
}

impl std::error::Error for AuthorizationTargetError {}

/// Operations that require an explicit authorization decision.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ApplicationPermission {
    Read,
    Create,
    Update,
    Delete,
    Export,
    ManageMembers,
    ManageOrganization,
}

/// Reasons why an otherwise authenticated request is not authorized.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum AuthorizationDenialReason {
    NotMember,
    PermissionMissing,
    ResourceOutsideOrganization,
    AccountDisabled,
}

/// Explicit authorization result. Only Allowed permits the caller to proceed.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum AuthorizationDecision {
    Allowed,
    Denied(AuthorizationDenialReason),
}

impl AuthorizationDecision {
    pub fn is_allowed(self) -> bool {
        matches!(self, Self::Allowed)
    }
}

/// Complete authorization input, including the verified request context.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct AuthorizationRequest {
    context: ApplicationContext,
    permission: ApplicationPermission,
    target: AuthorizationTarget,
}

impl AuthorizationRequest {
    pub fn new(
        context: ApplicationContext,
        permission: ApplicationPermission,
        target: AuthorizationTarget,
    ) -> Self {
        Self {
            context,
            permission,
            target,
        }
    }

    pub fn context(&self) -> &ApplicationContext {
        &self.context
    }

    pub fn permission(&self) -> ApplicationPermission {
        self.permission
    }

    pub fn target(&self) -> &AuthorizationTarget {
        &self.target
    }
}

/// Infrastructure authorization boundary for one protected operation.
///
/// Implementations must derive effective permissions from verified identity
/// and server-side membership data, not from client-supplied role flags.
/// Errors are not grants: callers must abort when this method returns Err.
/// Supabase adapters must still rely on RLS as defense in depth; this port is
/// not a replacement for database policies.
pub trait AuthorizationPort<T: ApplicationTransaction> {
    type Error;

    fn authorize(
        &self,
        transaction: &mut T,
        request: &AuthorizationRequest,
    ) -> Result<AuthorizationDecision, Self::Error>;
}


/// Failure stages for one protected application operation.
#[derive(Debug, Eq, PartialEq)]
pub enum ProtectedExecutionError<TransactionError, AuthorizationError, OperationError> {
    BeginTransaction(TransactionError),
    AuthorizationService(AuthorizationError),
    AccessDenied(AuthorizationDenialReason),
    Operation(OperationError),
    Commit(TransactionError),
}

/// Runs a protected operation through one transaction and one mandatory
/// authorization check. The operation closure is never invoked unless the
/// authorization adapter explicitly returns Allowed.
///
/// The transaction remains uncommitted on denial, authorization failure or
/// operation failure and must be rolled back by its adapter when dropped.
/// Authorization and the protected read/write therefore share one transaction.
/// This wrapper is the application-layer guard; adapters and Supabase RLS must
/// still enforce authorization independently.
pub fn execute_authorized<U, A, F, R, OperationError>(
    unit_of_work: &U,
    authorization: &A,
    context: &ApplicationContext,
    permission: ApplicationPermission,
    target: AuthorizationTarget,
    operation: F,
) -> Result<
    R,
    ProtectedExecutionError<U::Error, A::Error, OperationError>,
>
where
    U: crate::ApplicationUnitOfWork,
    A: AuthorizationPort<U::Transaction>,
    F: FnOnce(&mut U::Transaction) -> Result<R, OperationError>,
{
    let mut transaction = unit_of_work
        .begin(context)
        .map_err(ProtectedExecutionError::BeginTransaction)?;

    let request = AuthorizationRequest::new(context.clone(), permission, target);
    let decision = authorization
        .authorize(&mut transaction, &request)
        .map_err(ProtectedExecutionError::AuthorizationService)?;

    match decision {
        AuthorizationDecision::Allowed => {}
        AuthorizationDecision::Denied(reason) => {
            return Err(ProtectedExecutionError::AccessDenied(reason));
        }
    }

    let result = operation(&mut transaction).map_err(ProtectedExecutionError::Operation)?;
    transaction
        .commit()
        .map_err(ProtectedExecutionError::Commit)?;

    Ok(result)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{ApplicationContext, OrganizationId, RequestId, UserId};

    fn context() -> ApplicationContext {
        ApplicationContext::new(
            UserId::parse("security-user").unwrap(),
            OrganizationId::parse("security-org").unwrap(),
            RequestId::parse("security-request").unwrap(),
        )
    }

    #[test]
    fn authorization_target_rejects_blank_identifiers() {
        assert_eq!(
            AuthorizationTarget::new(ProtectedResourceKind::Culture, "  "),
            Err(AuthorizationTargetError::InvalidIdentifier)
        );
    }

    #[test]
    fn authorization_target_rejects_control_characters() {
        assert_eq!(
            AuthorizationTarget::new(ProtectedResourceKind::Culture, "culture\n42"),
            Err(AuthorizationTargetError::InvalidIdentifier)
        );
    }

    #[test]
    fn authorization_target_rejects_oversized_identifiers() {
        let identifier = "x".repeat(129);
        assert_eq!(
            AuthorizationTarget::new(ProtectedResourceKind::Culture, identifier),
            Err(AuthorizationTargetError::IdentifierTooLong)
        );
    }

    #[test]
    fn authorization_decision_exposes_fail_closed_outcome() {
        assert!(AuthorizationDecision::Allowed.is_allowed());
        assert!(!AuthorizationDecision::Denied(AuthorizationDenialReason::NotMember).is_allowed());
        assert!(
            !AuthorizationDecision::Denied(AuthorizationDenialReason::PermissionMissing)
                .is_allowed()
        );
    }

    #[test]
    fn authorization_request_retains_verified_context_and_exact_target() {
        let target =
            AuthorizationTarget::new(ProtectedResourceKind::Measurement, "measurement-42").unwrap();
        let request = AuthorizationRequest::new(context(), ApplicationPermission::Export, target);

        assert_eq!(request.context().user_id().as_str(), "security-user");
        assert_eq!(request.context().organization_id().as_str(), "security-org");
        assert_eq!(request.permission(), ApplicationPermission::Export);
        assert_eq!(request.target().identifier(), "measurement-42");
        assert_eq!(request.target().kind(), ProtectedResourceKind::Measurement);
    }
}
