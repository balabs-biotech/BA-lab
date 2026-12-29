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
    CultivationCycle,
    OrganizationSettings,
    SyncOperation,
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
    Synchronize,
}

/// Organization membership roles recognized by the shared authorization policy.
///
/// Unknown values must fail parsing rather than being treated as a member.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum OrganizationRole {
    Viewer,
    Member,
    Admin,
    Owner,
}

impl OrganizationRole {
    /// Parses the canonical role values stored in `organization_members.role`.
    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "viewer" => Some(Self::Viewer),
            "member" => Some(Self::Member),
            "admin" => Some(Self::Admin),
            "owner" => Some(Self::Owner),
            _ => None,
        }
    }

    /// Applies the current Supabase role ceiling to Mycology cultivation cycles.
    ///
    /// Read access is available to all four known roles. Cycle creation and
    /// updates require a writer role. Other permissions are deliberately not
    /// inferred from the broad tenant-write policy.
    pub fn allows_cultivation_cycle(self, permission: ApplicationPermission) -> bool {
        match permission {
            ApplicationPermission::Read => true,
            ApplicationPermission::Create | ApplicationPermission::Update => {
                matches!(self, Self::Member | Self::Admin | Self::Owner)
            }
            ApplicationPermission::Delete
            | ApplicationPermission::Export
            | ApplicationPermission::ManageMembers
            | ApplicationPermission::ManageOrganization
            | ApplicationPermission::Synchronize => false,
        }
    }
}

/// Converts an untrusted database role string into an explicit role policy.
/// Unknown, absent, or malformed roles return `None` and must fail closed.
pub fn organization_role_allows_cultivation_cycle(
    role: &str,
    permission: ApplicationPermission,
) -> bool {
    OrganizationRole::parse(role)
        .map(|parsed| parsed.allows_cultivation_cycle(permission))
        .unwrap_or(false)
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
///
/// The decision protects the operation only if the adapter preserves its
/// validity until the transaction commits. A shared transaction by itself does
/// not prevent a concurrent membership or role revocation from becoming
/// visible between authorization and the protected write. Adapters must use a
/// database-specific concurrency guarantee: for example, lock every
/// membership/permission row whose state authorizes the operation so a
/// conflicting revocation waits, or use a serializable strategy that detects
/// the race and aborts one transaction. The protected mutation must also remain
/// scoped to the verified user and organization.
///
/// Define the ordering explicitly: if revocation wins the serialization/lock
/// order, the protected operation is denied; if the operation wins, it may
/// commit before the revocation. Never claim immediate revocation while using
/// an isolation strategy that permits a stale authorization decision.
///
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


/// Transaction-bound lookup of the caller's current organization role.
///
/// Implementations must resolve the role from authoritative membership data
/// using the same transaction supplied to the authorization port. A role
/// copied from a client session or an unrelated REST preflight is not valid.
pub trait OrganizationRoleLookup<T: ApplicationTransaction> {
    type Error;

    fn organization_role(
        &self,
        transaction: &mut T,
        context: &ApplicationContext,
    ) -> Result<Option<String>, Self::Error>;
}

/// Applies the canonical organization-role policy to Mycology cultivation cycles.
///
/// This adapter deliberately supports only the cultivation-cycle resource.
/// Other resource kinds are denied until they receive their own explicit policy.
pub struct MycologyCultivationRoleAuthorization<L> {
    role_lookup: L,
}

impl<L> MycologyCultivationRoleAuthorization<L> {
    pub fn new(role_lookup: L) -> Self {
        Self { role_lookup }
    }

    pub fn into_inner(self) -> L {
        self.role_lookup
    }
}

impl<T, L> AuthorizationPort<T> for MycologyCultivationRoleAuthorization<L>
where
    T: ApplicationTransaction,
    L: OrganizationRoleLookup<T>,
{
    type Error = L::Error;

    fn authorize(
        &self,
        transaction: &mut T,
        request: &AuthorizationRequest,
    ) -> Result<AuthorizationDecision, Self::Error> {
        if request.target().kind() != ProtectedResourceKind::CultivationCycle {
            return Ok(AuthorizationDecision::Denied(
                AuthorizationDenialReason::PermissionMissing,
            ));
        }

        let Some(role) = self
            .role_lookup
            .organization_role(transaction, request.context())?
        else {
            return Ok(AuthorizationDecision::Denied(
                AuthorizationDenialReason::NotMember,
            ));
        };

        if organization_role_allows_cultivation_cycle(&role, request.permission()) {
            Ok(AuthorizationDecision::Allowed)
        } else {
            Ok(AuthorizationDecision::Denied(
                AuthorizationDenialReason::PermissionMissing,
            ))
        }
    }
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
) -> Result<R, ProtectedExecutionError<U::Error, A::Error, OperationError>>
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
    fn organization_roles_follow_the_supabase_cultivation_permission_matrix() {
        let cases = [
            ("viewer", true, false),
            ("member", true, true),
            ("admin", true, true),
            ("owner", true, true),
        ];

        for (role, can_read, can_write) in cases {
            assert_eq!(
                organization_role_allows_cultivation_cycle(role, ApplicationPermission::Read),
                can_read,
                "unexpected read policy for {role}"
            );
            for permission in [ApplicationPermission::Create, ApplicationPermission::Update] {
                assert_eq!(
                    organization_role_allows_cultivation_cycle(role, permission),
                    can_write,
                    "unexpected write policy for {role} and {permission:?}"
                );
            }
        }
    }

    #[test]
    fn unknown_or_missing_organization_roles_fail_closed() {
        for role in ["", "Viewer", "administrator", "service_role", "unknown"] {
            assert!(!organization_role_allows_cultivation_cycle(
                role,
                ApplicationPermission::Read
            ));
            assert!(!organization_role_allows_cultivation_cycle(
                role,
                ApplicationPermission::Create
            ));
        }
    }

    #[test]
    fn tenant_writer_role_does_not_implicitly_grant_unmodeled_permissions() {
        for role in ["member", "admin", "owner"] {
            for permission in [
                ApplicationPermission::Delete,
                ApplicationPermission::Export,
                ApplicationPermission::ManageMembers,
                ApplicationPermission::ManageOrganization,
                ApplicationPermission::Synchronize,
            ] {
                assert!(
                    !organization_role_allows_cultivation_cycle(role, permission),
                    "{role} must not receive implicit {permission:?} access"
                );
            }
        }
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

#[cfg(test)]
mod mycology_role_authorization_tests {
    use super::*;
    use crate::{ApplicationTransaction, OrganizationId, RequestId, UserId};

    struct TestTransaction;

    impl ApplicationTransaction for TestTransaction {
        type Error = ();

        fn commit(self) -> Result<(), Self::Error> {
            Ok(())
        }
    }

    struct TestRoleLookup {
        role: Option<String>,
        fail: bool,
    }

    impl OrganizationRoleLookup<TestTransaction> for TestRoleLookup {
        type Error = &'static str;

        fn organization_role(
            &self,
            _transaction: &mut TestTransaction,
            _context: &ApplicationContext,
        ) -> Result<Option<String>, Self::Error> {
            if self.fail {
                Err("membership lookup failed")
            } else {
                Ok(self.role.clone())
            }
        }
    }

    fn request(
        kind: ProtectedResourceKind,
        permission: ApplicationPermission,
    ) -> AuthorizationRequest {
        let context = ApplicationContext::new(
            UserId::parse("role-user").unwrap(),
            OrganizationId::parse("role-org").unwrap(),
            RequestId::parse("role-request").unwrap(),
        );
        AuthorizationRequest::new(
            context,
            permission,
            AuthorizationTarget::new(kind, "role-target").unwrap(),
        )
    }

    fn authorize(
        role: Option<&str>,
        kind: ProtectedResourceKind,
        permission: ApplicationPermission,
    ) -> Result<AuthorizationDecision, &'static str> {
        let adapter = MycologyCultivationRoleAuthorization::new(TestRoleLookup {
            role: role.map(str::to_owned),
            fail: false,
        });
        adapter.authorize(&mut TestTransaction, &request(kind, permission))
    }

    #[test]
    fn role_authorization_allows_viewer_reads_but_denies_viewer_writes() {
        assert_eq!(
            authorize(
                Some("viewer"),
                ProtectedResourceKind::CultivationCycle,
                ApplicationPermission::Read
            ),
            Ok(AuthorizationDecision::Allowed)
        );
        assert_eq!(
            authorize(
                Some("viewer"),
                ProtectedResourceKind::CultivationCycle,
                ApplicationPermission::Create
            ),
            Ok(AuthorizationDecision::Denied(
                AuthorizationDenialReason::PermissionMissing
            ))
        );
    }

    #[test]
    fn role_authorization_allows_member_writes_and_denies_unknown_roles() {
        assert_eq!(
            authorize(
                Some("member"),
                ProtectedResourceKind::CultivationCycle,
                ApplicationPermission::Update
            ),
            Ok(AuthorizationDecision::Allowed)
        );
        assert_eq!(
            authorize(
                Some("unknown"),
                ProtectedResourceKind::CultivationCycle,
                ApplicationPermission::Read
            ),
            Ok(AuthorizationDecision::Denied(
                AuthorizationDenialReason::PermissionMissing
            ))
        );
    }

    #[test]
    fn missing_membership_and_unmodeled_resource_kinds_are_denied() {
        assert_eq!(
            authorize(
                None,
                ProtectedResourceKind::CultivationCycle,
                ApplicationPermission::Read
            ),
            Ok(AuthorizationDecision::Denied(
                AuthorizationDenialReason::NotMember
            ))
        );
        assert_eq!(
            authorize(
                Some("owner"),
                ProtectedResourceKind::Culture,
                ApplicationPermission::Read
            ),
            Ok(AuthorizationDecision::Denied(
                AuthorizationDenialReason::PermissionMissing
            ))
        );
    }

    #[test]
    fn membership_lookup_errors_are_propagated_without_a_grant() {
        let adapter = MycologyCultivationRoleAuthorization::new(TestRoleLookup {
            role: Some("owner".to_owned()),
            fail: true,
        });
        let result = adapter.authorize(
            &mut TestTransaction,
            &request(
                ProtectedResourceKind::CultivationCycle,
                ApplicationPermission::Create,
            ),
        );
        assert_eq!(result, Err("membership lookup failed"));
    }
}

#[cfg(test)]
mod protected_execution_tests {
    use super::*;
    use crate::{ApplicationTransaction, ApplicationUnitOfWork, OrganizationId, RequestId, UserId};
    use std::sync::{Arc, Mutex};

    #[derive(Default)]
    struct ExecutionStats {
        commits: usize,
        operation_runs: usize,
    }

    struct FakeTransaction {
        stats: Arc<Mutex<ExecutionStats>>,
    }

    impl ApplicationTransaction for FakeTransaction {
        type Error = &'static str;

        fn commit(self) -> Result<(), Self::Error> {
            self.stats.lock().unwrap().commits += 1;
            Ok(())
        }
    }

    struct FakeUnitOfWork {
        stats: Arc<Mutex<ExecutionStats>>,
    }

    impl ApplicationUnitOfWork for FakeUnitOfWork {
        type Error = &'static str;
        type Transaction = FakeTransaction;

        fn begin(&self, _context: &ApplicationContext) -> Result<Self::Transaction, Self::Error> {
            Ok(FakeTransaction {
                stats: Arc::clone(&self.stats),
            })
        }
    }

    struct FakeAuthorization {
        decision: Result<AuthorizationDecision, &'static str>,
    }

    impl AuthorizationPort<FakeTransaction> for FakeAuthorization {
        type Error = &'static str;

        fn authorize(
            &self,
            _transaction: &mut FakeTransaction,
            _request: &AuthorizationRequest,
        ) -> Result<AuthorizationDecision, Self::Error> {
            self.decision
        }
    }

    fn setup() -> (
        ApplicationContext,
        FakeUnitOfWork,
        Arc<Mutex<ExecutionStats>>,
    ) {
        let context = ApplicationContext::new(
            UserId::parse("guard-user").unwrap(),
            OrganizationId::parse("guard-org").unwrap(),
            RequestId::parse("guard-request").unwrap(),
        );
        let stats = Arc::new(Mutex::new(ExecutionStats::default()));
        (
            context,
            FakeUnitOfWork {
                stats: Arc::clone(&stats),
            },
            stats,
        )
    }

    fn target() -> AuthorizationTarget {
        AuthorizationTarget::new(ProtectedResourceKind::Culture, "culture-guard-1").unwrap()
    }

    #[test]
    fn protected_operation_runs_and_commits_only_after_explicit_allow() {
        let (context, unit, stats) = setup();
        let authorization = FakeAuthorization {
            decision: Ok(AuthorizationDecision::Allowed),
        };

        let result = execute_authorized(
            &unit,
            &authorization,
            &context,
            ApplicationPermission::Update,
            target(),
            |transaction| {
                transaction.stats.lock().unwrap().operation_runs += 1;
                Ok::<_, &'static str>("updated")
            },
        );

        assert_eq!(result, Ok("updated"));
        let stats = stats.lock().unwrap();
        assert_eq!(stats.operation_runs, 1);
        assert_eq!(stats.commits, 1);
    }

    #[test]
    fn denied_access_never_runs_or_commits_the_protected_operation() {
        let (context, unit, stats) = setup();
        let authorization = FakeAuthorization {
            decision: Ok(AuthorizationDecision::Denied(
                AuthorizationDenialReason::PermissionMissing,
            )),
        };

        let result = execute_authorized(
            &unit,
            &authorization,
            &context,
            ApplicationPermission::Delete,
            target(),
            |transaction| {
                transaction.stats.lock().unwrap().operation_runs += 1;
                Ok::<_, &'static str>(())
            },
        );

        assert_eq!(
            result,
            Err(ProtectedExecutionError::AccessDenied(
                AuthorizationDenialReason::PermissionMissing
            ))
        );
        let stats = stats.lock().unwrap();
        assert_eq!(stats.operation_runs, 0);
        assert_eq!(stats.commits, 0);
    }

    #[test]
    fn authorization_service_error_fails_closed_without_running_operation() {
        let (context, unit, stats) = setup();
        let authorization = FakeAuthorization {
            decision: Err("authorization unavailable"),
        };

        let result = execute_authorized(
            &unit,
            &authorization,
            &context,
            ApplicationPermission::Read,
            target(),
            |transaction| {
                transaction.stats.lock().unwrap().operation_runs += 1;
                Ok::<_, &'static str>(())
            },
        );

        assert_eq!(
            result,
            Err(ProtectedExecutionError::AuthorizationService(
                "authorization unavailable"
            ))
        );
        let stats = stats.lock().unwrap();
        assert_eq!(stats.operation_runs, 0);
        assert_eq!(stats.commits, 0);
    }

    #[test]
    fn operation_error_prevents_transaction_commit() {
        let (context, unit, stats) = setup();
        let authorization = FakeAuthorization {
            decision: Ok(AuthorizationDecision::Allowed),
        };

        let result = execute_authorized(
            &unit,
            &authorization,
            &context,
            ApplicationPermission::Update,
            target(),
            |_transaction| Err::<(), _>("domain validation failed"),
        );

        assert_eq!(
            result,
            Err(ProtectedExecutionError::Operation(
                "domain validation failed"
            ))
        );
        assert_eq!(stats.lock().unwrap().commits, 0);
    }
}
