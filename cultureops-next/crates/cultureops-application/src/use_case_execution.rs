//! Transactional orchestration boundary for application use cases.
//!
//! The application layer owns the ordering of authorization, work and commit.
//! Infrastructure adapters implement the transaction and authorization ports;
//! the closure contains domain orchestration and is never run after denial.

use cultureops_kernel::ApplicationContext;

/// Transaction whose uncommitted writes are rolled back when dropped.
pub trait UseCaseTransaction {
    type Error;
    fn commit(self) -> Result<(), Self::Error>;
}

/// Begins a transaction scoped to a verified application context.
pub trait UseCaseUnitOfWork {
    type Error;
    type Transaction: UseCaseTransaction<Error = Self::Error>;
    fn begin(&self, context: &ApplicationContext) -> Result<Self::Transaction, Self::Error>;
}

/// Permission required by a cross-domain application use case.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum UseCasePermission {
    Read,
    Create,
    Update,
    Delete,
    Manage,
}

/// Opaque resource scope presented to the authorization adapter.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct UseCaseAuthorizationRequest {
    context: ApplicationContext,
    permission: UseCasePermission,
    resource_kind: String,
    resource_id: String,
}

impl UseCaseAuthorizationRequest {
    pub fn new(
        context: ApplicationContext,
        permission: UseCasePermission,
        resource_kind: impl Into<String>,
        resource_id: impl Into<String>,
    ) -> Result<Self, UseCaseAuthorizationError> {
        let resource_kind = resource_kind.into();
        let resource_id = resource_id.into();
        if resource_kind.trim().is_empty()
            || resource_id.trim().is_empty()
            || resource_kind.chars().any(char::is_control)
            || resource_id.chars().any(char::is_control)
        {
            return Err(UseCaseAuthorizationError::InvalidTarget);
        }
        Ok(Self {
            context,
            permission,
            resource_kind,
            resource_id,
        })
    }

    pub fn context(&self) -> &ApplicationContext {
        &self.context
    }

    pub fn permission(&self) -> UseCasePermission {
        self.permission
    }

    pub fn resource_kind(&self) -> &str {
        &self.resource_kind
    }

    pub fn resource_id(&self) -> &str {
        &self.resource_id
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum UseCaseAuthorizationError {
    InvalidTarget,
    Denied,
}

/// Infrastructure authorization port. Errors and denials both fail closed.
pub trait UseCaseAuthorizationPort<T: UseCaseTransaction> {
    type Error;
    fn authorize(
        &self,
        transaction: &mut T,
        request: &UseCaseAuthorizationRequest,
    ) -> Result<bool, Self::Error>;
}

#[derive(Debug, Eq, PartialEq)]
pub enum UseCaseExecutionError<TransactionError, AuthorizationError, OperationError> {
    Begin(TransactionError),
    AuthorizationService(AuthorizationError),
    Denied,
    Operation(OperationError),
    Commit(TransactionError),
}

/// Executes one authorized use case in one transaction.
///
/// The operation is invoked only after authorization succeeds. The transaction
/// commits only after the operation returns successfully; all earlier failures
/// leave it uncommitted so the adapter can roll it back on drop.
pub fn execute_authorized_use_case<U, A, F, R, E>(
    unit_of_work: &U,
    authorization: &A,
    request: &UseCaseAuthorizationRequest,
    operation: F,
) -> Result<R, UseCaseExecutionError<U::Error, A::Error, E>>
where
    U: UseCaseUnitOfWork,
    A: UseCaseAuthorizationPort<U::Transaction>,
    F: FnOnce(&mut U::Transaction) -> Result<R, E>,
{
    let mut transaction = unit_of_work
        .begin(request.context())
        .map_err(UseCaseExecutionError::Begin)?;
    let authorized = authorization
        .authorize(&mut transaction, request)
        .map_err(UseCaseExecutionError::AuthorizationService)?;
    if !authorized {
        return Err(UseCaseExecutionError::Denied);
    }
    let result = operation(&mut transaction).map_err(UseCaseExecutionError::Operation)?;
    transaction
        .commit()
        .map_err(UseCaseExecutionError::Commit)?;
    Ok(result)
}

#[cfg(test)]
mod tests {
    use super::*;
    use cultureops_kernel::{OrganizationId, RequestId, UserId};
    use std::sync::{
        atomic::{AtomicUsize, Ordering},
        Arc,
    };

    #[derive(Clone, Default)]
    struct UnitOfWork {
        commits: Arc<AtomicUsize>,
        rollbacks: Arc<AtomicUsize>,
    }
    struct Transaction {
        commits: Arc<AtomicUsize>,
        rollbacks: Arc<AtomicUsize>,
        committed: bool,
    }
    impl UseCaseTransaction for Transaction {
        type Error = &'static str;
        fn commit(mut self) -> Result<(), Self::Error> {
            self.commits.fetch_add(1, Ordering::SeqCst);
            self.committed = true;
            Ok(())
        }
    }
    impl Drop for Transaction {
        fn drop(&mut self) {
            if !self.committed {
                self.rollbacks.fetch_add(1, Ordering::SeqCst);
            }
        }
    }
    impl UseCaseUnitOfWork for UnitOfWork {
        type Error = &'static str;
        type Transaction = Transaction;
        fn begin(&self, _: &ApplicationContext) -> Result<Transaction, Self::Error> {
            Ok(Transaction {
                commits: self.commits.clone(),
                rollbacks: self.rollbacks.clone(),
                committed: false,
            })
        }
    }
    struct Authorization {
        allowed: bool,
    }
    impl UseCaseAuthorizationPort<Transaction> for Authorization {
        type Error = &'static str;
        fn authorize(
            &self,
            _: &mut Transaction,
            _: &UseCaseAuthorizationRequest,
        ) -> Result<bool, Self::Error> {
            Ok(self.allowed)
        }
    }
    fn request() -> UseCaseAuthorizationRequest {
        UseCaseAuthorizationRequest::new(
            ApplicationContext::new(
                UserId::parse("user-1").unwrap(),
                OrganizationId::parse("org-1").unwrap(),
                RequestId::parse("request-1").unwrap(),
            ),
            UseCasePermission::Create,
            "culture",
            "culture-1",
        )
        .unwrap()
    }

    #[test]
    fn authorized_operation_commits_once_after_success() {
        let uow = UnitOfWork::default();
        let result = execute_authorized_use_case(
            &uow,
            &Authorization { allowed: true },
            &request(),
            |_: &mut Transaction| Ok::<_, &'static str>(42),
        );
        assert_eq!(result, Ok(42));
        assert_eq!(uow.commits.load(Ordering::SeqCst), 1);
        assert_eq!(uow.rollbacks.load(Ordering::SeqCst), 0);
    }

    #[test]
    fn denied_operation_is_never_run_and_transaction_rolls_back() {
        let uow = UnitOfWork::default();
        let mut called = false;
        let result = execute_authorized_use_case(
            &uow,
            &Authorization { allowed: false },
            &request(),
            |_: &mut Transaction| {
                called = true;
                Ok::<_, &'static str>(())
            },
        );
        assert_eq!(result, Err(UseCaseExecutionError::Denied));
        assert!(!called);
        assert_eq!(uow.commits.load(Ordering::SeqCst), 0);
        assert_eq!(uow.rollbacks.load(Ordering::SeqCst), 1);
    }

    #[test]
    fn operation_failure_rolls_back_without_commit() {
        let uow = UnitOfWork::default();
        let result = execute_authorized_use_case(
            &uow,
            &Authorization { allowed: true },
            &request(),
            |_: &mut Transaction| Err::<(), _>("domain failure"),
        );
        assert_eq!(
            result,
            Err(UseCaseExecutionError::Operation("domain failure"))
        );
        assert_eq!(uow.commits.load(Ordering::SeqCst), 0);
        assert_eq!(uow.rollbacks.load(Ordering::SeqCst), 1);
    }

    #[test]
    fn authorization_service_failure_rolls_back_and_never_runs_operation() {
        struct UnavailableAuthorization;

        impl UseCaseAuthorizationPort<Transaction> for UnavailableAuthorization {
            type Error = &'static str;

            fn authorize(
                &self,
                _: &mut Transaction,
                _: &UseCaseAuthorizationRequest,
            ) -> Result<bool, Self::Error> {
                Err("authorization unavailable")
            }
        }

        let uow = UnitOfWork::default();
        let mut called = false;
        let result = execute_authorized_use_case(
            &uow,
            &UnavailableAuthorization,
            &request(),
            |_: &mut Transaction| {
                called = true;
                Ok::<_, &'static str>(())
            },
        );

        assert_eq!(
            result,
            Err(UseCaseExecutionError::AuthorizationService(
                "authorization unavailable"
            ))
        );
        assert!(!called);
        assert_eq!(uow.commits.load(Ordering::SeqCst), 0);
        assert_eq!(uow.rollbacks.load(Ordering::SeqCst), 1);
    }

    struct FailingBeginUnitOfWork;

    impl UseCaseUnitOfWork for FailingBeginUnitOfWork {
        type Error = &'static str;
        type Transaction = Transaction;

        fn begin(&self, _: &ApplicationContext) -> Result<Self::Transaction, Self::Error> {
            Err("begin failure")
        }
    }

    #[test]
    fn begin_failure_is_reported_without_running_authorization_or_operation() {
        let mut called = false;
        let result = execute_authorized_use_case(
            &FailingBeginUnitOfWork,
            &Authorization { allowed: true },
            &request(),
            |_: &mut Transaction| {
                called = true;
                Ok::<_, &'static str>(())
            },
        );

        assert_eq!(result, Err(UseCaseExecutionError::Begin("begin failure")));
        assert!(!called);
    }

    struct CommitFailTransaction {
        rollbacks: Arc<AtomicUsize>,
    }

    impl UseCaseTransaction for CommitFailTransaction {
        type Error = &'static str;

        fn commit(self) -> Result<(), Self::Error> {
            Err("commit failure")
        }
    }

    impl Drop for CommitFailTransaction {
        fn drop(&mut self) {
            self.rollbacks.fetch_add(1, Ordering::SeqCst);
        }
    }

    struct CommitFailUnitOfWork {
        rollbacks: Arc<AtomicUsize>,
    }

    impl UseCaseUnitOfWork for CommitFailUnitOfWork {
        type Error = &'static str;
        type Transaction = CommitFailTransaction;

        fn begin(&self, _: &ApplicationContext) -> Result<Self::Transaction, Self::Error> {
            Ok(CommitFailTransaction {
                rollbacks: self.rollbacks.clone(),
            })
        }
    }

    struct CommitFailAuthorization;

    impl UseCaseAuthorizationPort<CommitFailTransaction> for CommitFailAuthorization {
        type Error = &'static str;

        fn authorize(
            &self,
            _: &mut CommitFailTransaction,
            _: &UseCaseAuthorizationRequest,
        ) -> Result<bool, Self::Error> {
            Ok(true)
        }
    }

    #[test]
    fn commit_failure_is_reported_and_uncommitted_transaction_is_dropped() {
        let rollbacks = Arc::new(AtomicUsize::new(0));
        let uow = CommitFailUnitOfWork {
            rollbacks: rollbacks.clone(),
        };
        let result = execute_authorized_use_case(
            &uow,
            &CommitFailAuthorization,
            &request(),
            |_: &mut CommitFailTransaction| Ok::<_, &'static str>(()),
        );

        assert_eq!(result, Err(UseCaseExecutionError::Commit("commit failure")));
        assert_eq!(rollbacks.load(Ordering::SeqCst), 1);
    }

    #[test]
    fn invalid_resource_target_is_rejected_before_authorization() {
        let context = request().context().clone();
        assert_eq!(
            UseCaseAuthorizationRequest::new(context, UseCasePermission::Read, "culture", "  "),
            Err(UseCaseAuthorizationError::InvalidTarget)
        );
    }
}
