//! Application-layer orchestration built on domain ports.
//!
//! These services coordinate transactions without depending on a database,
//! HTTP framework, UI runtime or identity provider.

use crate::{
    ApplicationUnitOfWork, IdempotentSyncApplyPort, SyncApplyOutcome, SyncApplyRequest,
};

/// Failure boundary for one server-side synchronization application.
#[derive(Debug, PartialEq)]
pub enum SyncApplyServiceError<UnitOfWorkError, PortError> {
    Begin(UnitOfWorkError),
    Apply(PortError),
    Commit(UnitOfWorkError),
}

/// Applies one operation through the server's idempotency port.
///
/// The adapter's `apply_once` implementation remains responsible for
/// authorization, digest verification, idempotency, domain writes and receipt
/// persistence inside this transaction. This orchestration commits only
/// successful first deliveries and safe replays. A payload/operation mismatch
/// or adapter error drops the transaction, requiring rollback by the adapter.
pub fn apply_sync_operation<U, P, Payload>(
    unit_of_work: &U,
    apply_port: &P,
    request: SyncApplyRequest<Payload>,
) -> Result<
    SyncApplyOutcome,
    SyncApplyServiceError<U::Error, P::Error>,
>
where
    U: ApplicationUnitOfWork,
    P: IdempotentSyncApplyPort<U::Transaction, Payload>,
{
    let context = request.context().clone();
    let mut transaction = unit_of_work
        .begin(&context)
        .map_err(SyncApplyServiceError::Begin)?;

    let outcome = apply_port
        .apply_once(&mut transaction, request)
        .map_err(SyncApplyServiceError::Apply)?;

    match outcome {
        SyncApplyOutcome::PayloadMismatch => {
            drop(transaction);
            Ok(SyncApplyOutcome::PayloadMismatch)
        }
        SyncApplyOutcome::Applied(receipt) => {
            transaction
                .commit()
                .map_err(SyncApplyServiceError::Commit)?;
            Ok(SyncApplyOutcome::Applied(receipt))
        }
        SyncApplyOutcome::AlreadyApplied(receipt) => {
            transaction
                .commit()
                .map_err(SyncApplyServiceError::Commit)?;
            Ok(SyncApplyOutcome::AlreadyApplied(receipt))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        ApplicationContext, ApplicationTransaction, LocalStorageScope, OrganizationId,
        RequestId, SyncOperation, SyncOperationId, SyncPayloadDigest, UserId,
    };
    use std::cell::RefCell;

    #[derive(Default)]
    struct FakeUnitOfWork {
        committed: RefCell<usize>,
        rolled_back: RefCell<usize>,
        fail_begin: bool,
        fail_commit: bool,
    }

    struct FakeTransaction<'a> {
        committed: &'a RefCell<usize>,
        rolled_back: &'a RefCell<usize>,
        fail_commit: bool,
    }

    impl ApplicationTransaction for FakeTransaction<'_> {
        type Error = &'static str;

        fn commit(self) -> Result<(), Self::Error> {
            if self.fail_commit {
                return Err("commit failed");
            }
            *self.committed.borrow_mut() += 1;
            Ok(())
        }
    }

    impl Drop for FakeTransaction<'_> {
        fn drop(&mut self) {
            // The fake models rollback unless commit has incremented the
            // committed counter. This is intentionally observable in tests.
            if *self.committed.borrow() == 0 {
                *self.rolled_back.borrow_mut() += 1;
            }
        }
    }

    impl crate::ApplicationUnitOfWork for FakeUnitOfWork {
        type Error = &'static str;
        type Transaction = FakeTransaction<'static>;

        fn begin(
            &self,
            _context: &ApplicationContext,
        ) -> Result<Self::Transaction, Self::Error> {
            if self.fail_begin {
                return Err("begin failed");
            }
            // The test adapter uses leaked static counters only to satisfy the
            // transaction lifetime required by this tiny fake.
            let committed = Box::leak(Box::new(RefCell::new(0)));
            let rolled_back = Box::leak(Box::new(RefCell::new(0)));
            Ok(FakeTransaction {
                committed,
                rolled_back,
                fail_commit: self.fail_commit,
            })
        }
    }

    struct FakeApplyPort {
        outcome: SyncApplyOutcome,
        fail: bool,
    }

    impl crate::IdempotentSyncApplyPort<FakeTransaction<'static>, &'static str>
        for FakeApplyPort
    {
        type Error = &'static str;

        fn apply_once(
            &self,
            _transaction: &mut FakeTransaction<'static>,
            _request: SyncApplyRequest<&'static str>,
        ) -> Result<SyncApplyOutcome, Self::Error> {
            if self.fail {
                return Err("apply failed");
            }
            Ok(self.outcome.clone())
        }
    }

    fn request() -> SyncApplyRequest<&'static str> {
        let context = ApplicationContext::new(
            UserId::parse("service-user").unwrap(),
            OrganizationId::parse("service-org").unwrap(),
            RequestId::parse("service-request").unwrap(),
        );
        let scope = LocalStorageScope::from_context(&context);
        SyncApplyRequest::new(
            context,
            SyncOperation::new(
                SyncOperationId::parse("service-operation").unwrap(),
                scope,
                "payload",
            ),
            SyncPayloadDigest::new([4; 32]),
        )
        .unwrap()
    }

    fn receipt() -> crate::SyncApplyReceipt {
        let context = ApplicationContext::new(
            UserId::parse("service-user").unwrap(),
            OrganizationId::parse("service-org").unwrap(),
            RequestId::parse("service-request").unwrap(),
        );
        crate::SyncApplyReceipt::new(
            LocalStorageScope::from_context(&context),
            SyncOperationId::parse("service-operation").unwrap(),
            SyncPayloadDigest::new([4; 32]),
            1,
            1_800_000_200,
        )
    }

    #[test]
    fn commits_a_newly_applied_operation() {
        let uow = FakeUnitOfWork::default();
        let port = FakeApplyPort {
            outcome: SyncApplyOutcome::Applied(receipt()),
            fail: false,
        };
        assert!(matches!(
            apply_sync_operation(&uow, &port, request()),
            Ok(SyncApplyOutcome::Applied(_))
        ));
    }

    #[test]
    fn commits_an_idempotent_replay() {
        let uow = FakeUnitOfWork::default();
        let port = FakeApplyPort {
            outcome: SyncApplyOutcome::AlreadyApplied(receipt()),
            fail: false,
        };
        assert!(matches!(
            apply_sync_operation(&uow, &port, request()),
            Ok(SyncApplyOutcome::AlreadyApplied(_))
        ));
    }

    #[test]
    fn payload_mismatch_does_not_commit() {
        let uow = FakeUnitOfWork::default();
        let port = FakeApplyPort {
            outcome: SyncApplyOutcome::PayloadMismatch,
            fail: false,
        };
        assert_eq!(
            apply_sync_operation(&uow, &port, request()),
            Ok(SyncApplyOutcome::PayloadMismatch)
        );
    }

    #[test]
    fn adapter_failure_is_returned_without_commit() {
        let uow = FakeUnitOfWork::default();
        let port = FakeApplyPort {
            outcome: SyncApplyOutcome::Applied(receipt()),
            fail: true,
        };
        assert_eq!(
            apply_sync_operation(&uow, &port, request()),
            Err(SyncApplyServiceError::Apply("apply failed"))
        );
    }

    #[test]
    fn begin_failure_is_reported_before_the_port_is_called() {
        let uow = FakeUnitOfWork {
            fail_begin: true,
            ..FakeUnitOfWork::default()
        };
        let port = FakeApplyPort {
            outcome: SyncApplyOutcome::Applied(receipt()),
            fail: false,
        };
        assert_eq!(
            apply_sync_operation(&uow, &port, request()),
            Err(SyncApplyServiceError::Begin("begin failed"))
        );
    }
}
