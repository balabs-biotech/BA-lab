//! Authorized application orchestration for use cases targeting Mycology entities.
use crate::{
    execute_authorized_use_case, require_resolved_reference, BiologicalReference,
    BiologicalReferenceResolver, ReferenceResolutionError, UseCaseAuthorizationPort,
    UseCaseAuthorizationRequest, UseCaseExecutionError, UseCaseUnitOfWork,
};

#[derive(Debug, Eq, PartialEq)]
enum BiologicalOperationError<ResolutionError, OperationError> {
    Resolution(ResolutionError),
    Operation(OperationError),
}

/// Failures from an authorized use case that must resolve a biological subject.
#[derive(Debug, Eq, PartialEq)]
pub enum BiologicalUseCaseExecutionError<TransactionError, AuthorizationError, OperationError> {
    Begin(TransactionError),
    AuthorizationService(AuthorizationError),
    Denied,
    Resolution(ReferenceResolutionError),
    Operation(OperationError),
    Commit(TransactionError),
}

/// Runs a transactional operation only after authorization and biological resolution.
///
/// Ordering is deliberate: begin transaction, authorize in that transaction,
/// resolve the biological reference through its owning adapter, run the operation,
/// then commit. Any failure before commit leaves the transaction uncommitted.
pub fn execute_authorized_biological_use_case<U, A, R, F, O, E>(
    unit_of_work: &U,
    authorization: &A,
    resolver: &R,
    authorization_request: &UseCaseAuthorizationRequest,
    biological_reference: &BiologicalReference,
    operation: F,
) -> Result<O, BiologicalUseCaseExecutionError<U::Error, A::Error, E>>
where
    U: UseCaseUnitOfWork,
    A: UseCaseAuthorizationPort<U::Transaction>,
    R: BiologicalReferenceResolver,
    F: FnOnce(&mut U::Transaction, &BiologicalReference) -> Result<O, E>,
{
    let result = execute_authorized_use_case(
        unit_of_work,
        authorization,
        authorization_request,
        |transaction| {
            let resolved = require_resolved_reference(resolver, biological_reference)
                .map_err(BiologicalOperationError::Resolution)?;
            operation(transaction, &resolved).map_err(BiologicalOperationError::Operation)
        },
    );

    match result {
        Ok(value) => Ok(value),
        Err(UseCaseExecutionError::Begin(error)) => {
            Err(BiologicalUseCaseExecutionError::Begin(error))
        }
        Err(UseCaseExecutionError::AuthorizationService(error)) => {
            Err(BiologicalUseCaseExecutionError::AuthorizationService(error))
        }
        Err(UseCaseExecutionError::Denied) => Err(BiologicalUseCaseExecutionError::Denied),
        Err(UseCaseExecutionError::Operation(BiologicalOperationError::Resolution(error))) => {
            Err(BiologicalUseCaseExecutionError::Resolution(error))
        }
        Err(UseCaseExecutionError::Operation(BiologicalOperationError::Operation(error))) => {
            Err(BiologicalUseCaseExecutionError::Operation(error))
        }
        Err(UseCaseExecutionError::Commit(error)) => {
            Err(BiologicalUseCaseExecutionError::Commit(error))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        BiologicalReferenceKind, ReferenceResolution, ReferenceResolutionStatus,
        UseCasePermission, UseCaseTransaction,
    };
    use cultureops_kernel::{ApplicationContext, OrganizationId, RequestId, UserId};
    use std::sync::{
        atomic::{AtomicUsize, Ordering},
        Arc,
    };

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

    struct UnitOfWork {
        commits: Arc<AtomicUsize>,
        rollbacks: Arc<AtomicUsize>,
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

    struct Authorization(bool);

    impl UseCaseAuthorizationPort<Transaction> for Authorization {
        type Error = &'static str;

        fn authorize(
            &self,
            _: &mut Transaction,
            _: &UseCaseAuthorizationRequest,
        ) -> Result<bool, Self::Error> {
            Ok(self.0)
        }
    }

    struct Resolver(bool);

    impl BiologicalReferenceResolver for Resolver {
        fn resolve(
            &self,
            reference: &BiologicalReference,
        ) -> Result<ReferenceResolution, ReferenceResolutionError> {
            Ok(ReferenceResolution::new(
                reference.clone(),
                if self.0 {
                    ReferenceResolutionStatus::Found
                } else {
                    ReferenceResolutionStatus::NotFound
                },
            ))
        }
    }

    fn authorization_request() -> UseCaseAuthorizationRequest {
        UseCaseAuthorizationRequest::new(
            ApplicationContext::new(
                UserId::parse("user-1").unwrap(),
                OrganizationId::parse("org-1").unwrap(),
                RequestId::parse("request-1").unwrap(),
            ),
            UseCasePermission::Create,
            "measurement",
            "measurement-1",
        )
        .unwrap()
    }

    fn biological_reference() -> BiologicalReference {
        BiologicalReference::new(BiologicalReferenceKind::Culture, "culture-1").unwrap()
    }

    fn unit_of_work() -> UnitOfWork {
        UnitOfWork {
            commits: Arc::new(AtomicUsize::new(0)),
            rollbacks: Arc::new(AtomicUsize::new(0)),
        }
    }

    #[test]
    fn resolved_biological_subject_is_passed_to_operation_and_committed() {
        let uow = unit_of_work();
        let reference = biological_reference();
        let result = execute_authorized_biological_use_case(
            &uow,
            &Authorization(true),
            &Resolver(true),
            &authorization_request(),
            &reference,
            |_: &mut Transaction, resolved| Ok::<_, &'static str>(resolved.clone()),
        );

        assert_eq!(result, Ok(reference));
        assert_eq!(uow.commits.load(Ordering::SeqCst), 1);
        assert_eq!(uow.rollbacks.load(Ordering::SeqCst), 0);
    }

    #[test]
    fn unresolved_biological_subject_aborts_and_rolls_back() {
        let uow = unit_of_work();
        let mut operation_called = false;
        let result = execute_authorized_biological_use_case(
            &uow,
            &Authorization(true),
            &Resolver(false),
            &authorization_request(),
            &biological_reference(),
            |_: &mut Transaction, _: &BiologicalReference| {
                operation_called = true;
                Ok::<_, &'static str>(())
            },
        );

        assert_eq!(
            result,
            Err(BiologicalUseCaseExecutionError::Resolution(
                ReferenceResolutionError::NotFound
            ))
        );
        assert!(!operation_called);
        assert_eq!(uow.commits.load(Ordering::SeqCst), 0);
        assert_eq!(uow.rollbacks.load(Ordering::SeqCst), 1);
    }

    #[test]
    fn authorization_denial_prevents_resolution_and_operation() {
        struct MustNotResolve;

        impl BiologicalReferenceResolver for MustNotResolve {
            fn resolve(
                &self,
                _: &BiologicalReference,
            ) -> Result<ReferenceResolution, ReferenceResolutionError> {
                panic!("resolver must not run after authorization denial");
            }
        }

        let uow = unit_of_work();
        let mut operation_called = false;
        let result = execute_authorized_biological_use_case(
            &uow,
            &Authorization(false),
            &MustNotResolve,
            &authorization_request(),
            &biological_reference(),
            |_: &mut Transaction, _: &BiologicalReference| {
                operation_called = true;
                Ok::<_, &'static str>(())
            },
        );

        assert_eq!(result, Err(BiologicalUseCaseExecutionError::Denied));
        assert!(!operation_called);
        assert_eq!(uow.commits.load(Ordering::SeqCst), 0);
        assert_eq!(uow.rollbacks.load(Ordering::SeqCst), 1);
    }
}
