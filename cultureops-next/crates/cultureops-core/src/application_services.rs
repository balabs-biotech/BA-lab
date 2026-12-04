//! Application-layer orchestration built on domain ports.
//!
//! These services coordinate transactions without depending on a database,
//! HTTP framework, UI runtime or identity provider.

use crate::{
    ApplicationUnitOfWork, IdempotentSyncApplyPort, SyncApplyOutcome, SyncApplyRequest,
};

/// Failure boundary for one server-side synchronization application.
#[derive(Debug, PartialEq)]
pub enum SyncApplyServiceError<UnitOfWorkError, AuthorizationError, PortError> {
    Begin(UnitOfWorkError),
    AuthorizationService(AuthorizationError),
    Authorization(crate::AuthorizationDenialReason),
    InvalidTarget(crate::AuthorizationTargetError),
    Apply(PortError),
    Commit(UnitOfWorkError),
    InvalidReceipt(crate::SyncServerResponseIntegrityError),
}

#[derive(Debug, PartialEq)]
enum SyncApplyOperationError<PortError> {
    PayloadMismatch,
    InvalidReceipt(crate::SyncServerResponseIntegrityError),
    Apply(PortError),
}

/// Applies one synchronization operation after an explicit authorization check.
///
/// The verified context is taken from the request. The authorization adapter
/// must derive membership and effective permissions from trusted server-side
/// state. The operation ID is the protected resource identifier. The
/// idempotency adapter remains responsible for atomic domain-write/receipt
/// persistence. This service independently verifies every success receipt
/// against the submitted scope, operation ID and payload digest before commit.
pub fn apply_sync_operation<U, A, P, Payload>(
    unit_of_work: &U,
    authorization: &A,
    apply_port: &P,
    request: SyncApplyRequest<Payload>,
) -> Result<
    SyncApplyOutcome,
    SyncApplyServiceError<U::Error, A::Error, P::Error>,
>
where
    U: ApplicationUnitOfWork,
    A: crate::AuthorizationPort<U::Transaction>,
    P: IdempotentSyncApplyPort<U::Transaction, Payload>,
{
    let context = request.context().clone();
    let expected_scope = request.operation().scope().clone();
    let expected_operation_id = request.operation().id().clone();
    let expected_payload_digest = request.payload_digest().clone();
    let target = crate::AuthorizationTarget::new(
        crate::ProtectedResourceKind::SyncOperation,
        request.operation().id().as_str(),
    )
    .map_err(SyncApplyServiceError::InvalidTarget)?;

    match crate::execute_authorized(
        unit_of_work,
        authorization,
        &context,
        crate::ApplicationPermission::Synchronize,
        target,
        |transaction| {
            let outcome = apply_port
                .apply_once(transaction, request)
                .map_err(SyncApplyOperationError::Apply)?;
            match &outcome {
                SyncApplyOutcome::PayloadMismatch => {
                    Err(SyncApplyOperationError::PayloadMismatch)
                }
                SyncApplyOutcome::Applied(receipt) => {
                    let response = crate::SyncServerResponse::Applied(receipt.clone());
                    response
                        .validate_receipt_for(
                            &expected_scope,
                            &expected_operation_id,
                            &expected_payload_digest,
                        )
                        .map_err(SyncApplyOperationError::InvalidReceipt)?;
                    Ok(outcome)
                }
                SyncApplyOutcome::AlreadyApplied(receipt) => {
                    let response = crate::SyncServerResponse::AlreadyApplied(receipt.clone());
                    response
                        .validate_receipt_for(
                            &expected_scope,
                            &expected_operation_id,
                            &expected_payload_digest,
                        )
                        .map_err(SyncApplyOperationError::InvalidReceipt)?;
                    Ok(outcome)
                }
            }
        },
    ) {
        Ok(outcome) => Ok(outcome),
        Err(crate::ProtectedExecutionError::BeginTransaction(error)) => {
            Err(SyncApplyServiceError::Begin(error))
        }
        Err(crate::ProtectedExecutionError::AuthorizationService(error)) => {
            Err(SyncApplyServiceError::AuthorizationService(error))
        }
        Err(crate::ProtectedExecutionError::AccessDenied(reason)) => {
            Err(SyncApplyServiceError::Authorization(reason))
        }
        Err(crate::ProtectedExecutionError::Operation(
            SyncApplyOperationError::PayloadMismatch,
        )) => Ok(SyncApplyOutcome::PayloadMismatch),
        Err(crate::ProtectedExecutionError::Operation(
            SyncApplyOperationError::InvalidReceipt(error),
        )) => Err(SyncApplyServiceError::InvalidReceipt(error)),
        Err(crate::ProtectedExecutionError::Operation(
            SyncApplyOperationError::Apply(error),
        )) => Err(SyncApplyServiceError::Apply(error)),
        Err(crate::ProtectedExecutionError::Commit(error)) => {
            Err(SyncApplyServiceError::Commit(error))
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

    #[derive(Default)]
    struct FakeUnitOfWork {
        committed: std::sync::Arc<std::sync::atomic::AtomicUsize>,
        rolled_back: std::sync::Arc<std::sync::atomic::AtomicUsize>,
        fail_begin: bool,
        fail_commit: bool,
    }

    struct FakeTransaction {
        committed_count: std::sync::Arc<std::sync::atomic::AtomicUsize>,
        rolled_back_count: std::sync::Arc<std::sync::atomic::AtomicUsize>,
        fail_commit: bool,
        did_commit: bool,
    }

    impl ApplicationTransaction for FakeTransaction {
        type Error = &'static str;

        fn commit(mut self) -> Result<(), Self::Error> {
            if self.fail_commit {
                return Err("commit failed");
            }
            self.did_commit = true;
            self.committed_count
                .fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            Ok(())
        }
    }

    impl Drop for FakeTransaction {
        fn drop(&mut self) {
            if !self.did_commit {
                self.rolled_back_count
                    .fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            }
        }
    }

    impl crate::ApplicationUnitOfWork for FakeUnitOfWork {
        type Error = &'static str;
        type Transaction = FakeTransaction;

        fn begin(
            &self,
            _context: &ApplicationContext,
        ) -> Result<Self::Transaction, Self::Error> {
            if self.fail_begin {
                return Err("begin failed");
            }
            Ok(FakeTransaction {
                committed_count: std::sync::Arc::clone(&self.committed),
                rolled_back_count: std::sync::Arc::clone(&self.rolled_back),
                fail_commit: self.fail_commit,
                did_commit: false,
            })
        }
    }

    struct FakeApplyPort {
        outcome: SyncApplyOutcome,
        fail: bool,
    }

    impl crate::IdempotentSyncApplyPort<FakeTransaction, &'static str> for FakeApplyPort {
        type Error = &'static str;

        fn apply_once(
            &self,
            _transaction: &mut FakeTransaction,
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

    struct FakeAuthorization {
        decision: Result<crate::AuthorizationDecision, &'static str>,
    }

    impl crate::AuthorizationPort<FakeTransaction> for FakeAuthorization {
        type Error = &'static str;

        fn authorize(
            &self,
            _transaction: &mut FakeTransaction,
            _request: &crate::AuthorizationRequest,
        ) -> Result<crate::AuthorizationDecision, Self::Error> {
            self.decision
        }
    }

    fn authorization_allowed() -> FakeAuthorization {
        FakeAuthorization {
            decision: Ok(crate::AuthorizationDecision::Allowed),
        }
    }

    #[test]
    fn denied_sync_application_rolls_back_without_commit() {
        let uow = FakeUnitOfWork::default();
        let port = FakeApplyPort {
            outcome: SyncApplyOutcome::Applied(receipt()),
            fail: false,
        };
        let authorization = FakeAuthorization {
            decision: Ok(crate::AuthorizationDecision::Denied(
                crate::AuthorizationDenialReason::PermissionMissing,
            )),
        };

        let result = apply_sync_operation(&uow, &authorization, &port, request());

        assert!(matches!(
            result,
            Err(SyncApplyServiceError::Authorization(
                crate::AuthorizationDenialReason::PermissionMissing
            ))
        ));
        assert_eq!(uow.committed.load(std::sync::atomic::Ordering::SeqCst), 0);
        assert_eq!(uow.rolled_back.load(std::sync::atomic::Ordering::SeqCst), 1);
    }

    #[test]
    fn authorization_service_failure_stops_sync_application() {
        let uow = FakeUnitOfWork::default();
        let port = FakeApplyPort {
            outcome: SyncApplyOutcome::Applied(receipt()),
            fail: false,
        };
        let authorization = FakeAuthorization {
            decision: Err("authorization unavailable"),
        };

        assert_eq!(
            apply_sync_operation(&uow, &authorization, &port, request()),
            Err(SyncApplyServiceError::AuthorizationService(
                "authorization unavailable"
            ))
        );
        assert_eq!(uow.committed.load(std::sync::atomic::Ordering::SeqCst), 0);
        assert_eq!(uow.rolled_back.load(std::sync::atomic::Ordering::SeqCst), 1);
    }

    #[test]
    fn commits_a_newly_applied_operation() {
        let uow = FakeUnitOfWork::default();
        let port = FakeApplyPort {
            outcome: SyncApplyOutcome::Applied(receipt()),
            fail: false,
        };
        assert!(matches!(
            apply_sync_operation(&uow, &authorization_allowed(), &port, request()),
            Ok(SyncApplyOutcome::Applied(_))
        ));
        assert_eq!(uow.committed.load(std::sync::atomic::Ordering::SeqCst), 1);
        assert_eq!(uow.rolled_back.load(std::sync::atomic::Ordering::SeqCst), 0);
    }

    #[test]
    fn commits_an_idempotent_replay() {
        let uow = FakeUnitOfWork::default();
        let port = FakeApplyPort {
            outcome: SyncApplyOutcome::AlreadyApplied(receipt()),
            fail: false,
        };
        assert!(matches!(
            apply_sync_operation(&uow, &authorization_allowed(), &port, request()),
            Ok(SyncApplyOutcome::AlreadyApplied(_))
        ));
        assert_eq!(uow.committed.load(std::sync::atomic::Ordering::SeqCst), 1);
        assert_eq!(uow.rolled_back.load(std::sync::atomic::Ordering::SeqCst), 0);
    }

    #[test]
    fn payload_mismatch_does_not_commit() {
        let uow = FakeUnitOfWork::default();
        let port = FakeApplyPort {
            outcome: SyncApplyOutcome::PayloadMismatch,
            fail: false,
        };
        assert_eq!(
            apply_sync_operation(&uow, &authorization_allowed(), &port, request()),
            Ok(SyncApplyOutcome::PayloadMismatch)
        );
        assert_eq!(uow.committed.load(std::sync::atomic::Ordering::SeqCst), 0);
        assert_eq!(uow.rolled_back.load(std::sync::atomic::Ordering::SeqCst), 1);
    }

    #[test]
    fn adapter_failure_is_returned_without_commit() {
        let uow = FakeUnitOfWork::default();
        let port = FakeApplyPort {
            outcome: SyncApplyOutcome::Applied(receipt()),
            fail: true,
        };
        assert_eq!(
            apply_sync_operation(&uow, &authorization_allowed(), &port, request()),
            Err(SyncApplyServiceError::Apply("apply failed"))
        );
        assert_eq!(uow.committed.load(std::sync::atomic::Ordering::SeqCst), 0);
        assert_eq!(uow.rolled_back.load(std::sync::atomic::Ordering::SeqCst), 1);
    }

    #[test]
    fn commit_failure_is_reported() {
        let uow = FakeUnitOfWork {
            fail_commit: true,
            ..FakeUnitOfWork::default()
        };
        let port = FakeApplyPort {
            outcome: SyncApplyOutcome::Applied(receipt()),
            fail: false,
        };
        assert_eq!(
            apply_sync_operation(&uow, &authorization_allowed(), &port, request()),
            Err(SyncApplyServiceError::Commit("commit failed"))
        );
        assert_eq!(uow.committed.load(std::sync::atomic::Ordering::SeqCst), 0);
        assert_eq!(uow.rolled_back.load(std::sync::atomic::Ordering::SeqCst), 1);
    }

    #[test]
    fn malformed_success_receipts_roll_back_for_both_success_outcomes() {
        let other_scope = LocalStorageScope::from_context(&ApplicationContext::new(
            UserId::parse("foreign-user").unwrap(),
            OrganizationId::parse("service-org").unwrap(),
            RequestId::parse("service-request").unwrap(),
        ));
        let valid_scope = LocalStorageScope::from_context(&ApplicationContext::new(
            UserId::parse("service-user").unwrap(),
            OrganizationId::parse("service-org").unwrap(),
            RequestId::parse("service-request").unwrap(),
        ));
        let valid_operation = SyncOperationId::parse("service-operation").unwrap();
        let valid_digest = SyncPayloadDigest::new([4; 32]);
        let malformed_receipts = [
            (
                other_scope.clone(),
                valid_operation.clone(),
                valid_digest.clone(),
                crate::SyncServerResponseIntegrityError::ScopeMismatch,
            ),
            (
                valid_scope.clone(),
                SyncOperationId::parse("foreign-operation").unwrap(),
                valid_digest.clone(),
                crate::SyncServerResponseIntegrityError::OperationIdMismatch,
            ),
            (
                valid_scope,
                valid_operation,
                SyncPayloadDigest::new([5; 32]),
                crate::SyncServerResponseIntegrityError::PayloadDigestMismatch,
            ),
        ];

        for (scope, operation_id, digest, expected_error) in malformed_receipts {
            for already_applied in [false, true] {
                let malformed_receipt = crate::SyncApplyReceipt::new(
                    scope.clone(),
                    operation_id.clone(),
                    digest.clone(),
                    1,
                    1_800_000_200,
                );
                let outcome = if already_applied {
                    SyncApplyOutcome::AlreadyApplied(malformed_receipt)
                } else {
                    SyncApplyOutcome::Applied(malformed_receipt)
                };
                let uow = FakeUnitOfWork::default();
                let port = FakeApplyPort { outcome, fail: false };

                assert_eq!(
                    apply_sync_operation(&uow, &authorization_allowed(), &port, request()),
                    Err(SyncApplyServiceError::InvalidReceipt(expected_error))
                );
                assert_eq!(
                    uow.committed.load(std::sync::atomic::Ordering::SeqCst),
                    0
                );
                assert_eq!(
                    uow.rolled_back.load(std::sync::atomic::Ordering::SeqCst),
                    1
                );
            }
        }
    }

    #[test]
    fn success_receipts_with_invalid_server_metadata_roll_back() {
        for (server_revision, acknowledged_at, expected_error) in [
            (
                0,
                1_800_000_200,
                crate::SyncServerResponseIntegrityError::InvalidServerRevision,
            ),
            (
                1,
                -1,
                crate::SyncServerResponseIntegrityError::InvalidAcknowledgementTimestamp,
            ),
        ] {
            for already_applied in [false, true] {
                let invalid_receipt = crate::SyncApplyReceipt::new(
                    request().operation().scope().clone(),
                    SyncOperationId::parse("service-operation").unwrap(),
                    SyncPayloadDigest::new([4; 32]),
                    server_revision,
                    acknowledged_at,
                );
                let outcome = if already_applied {
                    SyncApplyOutcome::AlreadyApplied(invalid_receipt)
                } else {
                    SyncApplyOutcome::Applied(invalid_receipt)
                };
                let uow = FakeUnitOfWork::default();
                let port = FakeApplyPort { outcome, fail: false };

                assert_eq!(
                    apply_sync_operation(&uow, &authorization_allowed(), &port, request()),
                    Err(SyncApplyServiceError::InvalidReceipt(expected_error))
                );
                assert_eq!(
                    uow.committed.load(std::sync::atomic::Ordering::SeqCst),
                    0
                );
                assert_eq!(
                    uow.rolled_back.load(std::sync::atomic::Ordering::SeqCst),
                    1
                );
            }
        }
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
            apply_sync_operation(&uow, &authorization_allowed(), &port, request()),
            Err(SyncApplyServiceError::Begin("begin failed"))
        );
    }
}
