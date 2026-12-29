//! Application-layer orchestration built on domain ports.
//!
//! These services coordinate transactions without depending on a database,
//! HTTP framework, UI runtime or identity provider.

use crate::{
    ApplicationContext, ApplicationPermission, ApplicationUnitOfWork, AuthorizationDenialReason,
    AuthorizationTargetError, IdempotentSyncApplyPort, SyncApplyOutcome, SyncApplyRequest,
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
#[allow(clippy::type_complexity)]
pub fn apply_sync_operation<U, A, P, Payload>(
    unit_of_work: &U,
    authorization: &A,
    apply_port: &P,
    request: SyncApplyRequest<Payload>,
) -> Result<SyncApplyOutcome, SyncApplyServiceError<U::Error, A::Error, P::Error>>
where
    U: ApplicationUnitOfWork,
    A: crate::AuthorizationPort<U::Transaction>,
    P: IdempotentSyncApplyPort<U::Transaction, Payload>,
{
    let context = request.context().clone();
    let expected_scope = request.operation().scope().clone();
    let expected_operation_id = request.operation().id().clone();
    let expected_payload_digest = *request.payload_digest();
    let target = crate::AuthorizationTarget::new(
        crate::ProtectedResourceKind::SyncOperation,
        request.operation().id().as_str(),
    )
    .map_err(SyncApplyServiceError::InvalidTarget)?;

    let apply_operation = |transaction: &mut U::Transaction| {
        let outcome = apply_port
            .apply_once(transaction, request)
            .map_err(SyncApplyOperationError::Apply)?;
        match &outcome {
            SyncApplyOutcome::PayloadMismatch => Err(SyncApplyOperationError::PayloadMismatch),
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
    };

    match crate::execute_authorized(
        unit_of_work,
        authorization,
        &context,
        crate::ApplicationPermission::Synchronize,
        target,
        apply_operation,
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
        Err(crate::ProtectedExecutionError::Operation(SyncApplyOperationError::Apply(error))) => {
            Err(SyncApplyServiceError::Apply(error))
        }
        Err(crate::ProtectedExecutionError::Commit(error)) => {
            Err(SyncApplyServiceError::Commit(error))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        ApplicationContext, ApplicationTransaction, LocalStorageScope, OrganizationId, RequestId,
        SyncOperation, SyncOperationId, SyncPayloadDigest, UserId,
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

        fn begin(&self, _context: &ApplicationContext) -> Result<Self::Transaction, Self::Error> {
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
                valid_digest,
                crate::SyncServerResponseIntegrityError::ScopeMismatch,
            ),
            (
                valid_scope.clone(),
                SyncOperationId::parse("foreign-operation").unwrap(),
                valid_digest,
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
                    digest,
                    1,
                    1_800_000_200,
                );
                let outcome = if already_applied {
                    SyncApplyOutcome::AlreadyApplied(malformed_receipt)
                } else {
                    SyncApplyOutcome::Applied(malformed_receipt)
                };
                let uow = FakeUnitOfWork::default();
                let port = FakeApplyPort {
                    outcome,
                    fail: false,
                };

                assert_eq!(
                    apply_sync_operation(&uow, &authorization_allowed(), &port, request()),
                    Err(SyncApplyServiceError::InvalidReceipt(expected_error))
                );
                assert_eq!(uow.committed.load(std::sync::atomic::Ordering::SeqCst), 0);
                assert_eq!(uow.rolled_back.load(std::sync::atomic::Ordering::SeqCst), 1);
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
                let port = FakeApplyPort {
                    outcome,
                    fail: false,
                };

                assert_eq!(
                    apply_sync_operation(&uow, &authorization_allowed(), &port, request()),
                    Err(SyncApplyServiceError::InvalidReceipt(expected_error))
                );
                assert_eq!(uow.committed.load(std::sync::atomic::Ordering::SeqCst), 0);
                assert_eq!(uow.rolled_back.load(std::sync::atomic::Ordering::SeqCst), 1);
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

/// Commands accepted by the Mycology cultivation-cycle application service.
/// Identifiers are explicit so callers can generate stable IDs before retrying.
#[derive(Clone, Debug, PartialEq)]
pub enum MycologyCultivationCommand {
    Register(cultureops_mycology::CultivationCycle),
    BeginFruiting {
        cycle_id: cultureops_mycology::CultivationCycleId,
        event_id: cultureops_mycology::CultivationEventId,
        occurred_at: i64,
    },
    RecordHarvest {
        cycle_id: cultureops_mycology::CultivationCycleId,
        event_id: cultureops_mycology::CultivationEventId,
        flush_number: u32,
        fresh_weight_g: f64,
        occurred_at: i64,
    },
    ReportContamination {
        cycle_id: cultureops_mycology::CultivationCycleId,
        event_id: cultureops_mycology::CultivationEventId,
        observation: String,
        occurred_at: i64,
    },
    Close {
        cycle_id: cultureops_mycology::CultivationCycleId,
        event_id: cultureops_mycology::CultivationEventId,
        occurred_at: i64,
    },
    Abort {
        cycle_id: cultureops_mycology::CultivationCycleId,
        event_id: cultureops_mycology::CultivationEventId,
        reason: Option<String>,
        occurred_at: i64,
    },
}

impl MycologyCultivationCommand {
    fn target_id(&self) -> &str {
        match self {
            Self::Register(cycle) => cycle.id().as_str(),
            Self::BeginFruiting { cycle_id, .. }
            | Self::RecordHarvest { cycle_id, .. }
            | Self::ReportContamination { cycle_id, .. }
            | Self::Close { cycle_id, .. }
            | Self::Abort { cycle_id, .. } => cycle_id.as_str(),
        }
    }

    fn permission(&self) -> ApplicationPermission {
        match self {
            Self::Register(_) => crate::ApplicationPermission::Create,
            _ => crate::ApplicationPermission::Update,
        }
    }
}

/// Failure stages for a protected Mycology cultivation-cycle command.
#[derive(Debug, PartialEq)]
pub enum MycologyCultivationServiceError<UnitOfWorkError, AuthorizationError, PortError> {
    Begin(UnitOfWorkError),
    AuthorizationService(AuthorizationError),
    Authorization(AuthorizationDenialReason),
    InvalidTarget(AuthorizationTargetError),
    Persistence(PortError),
    Domain(cultureops_mycology::CultivationCycleError),
    Register(cultureops_mycology::CultivationRegisterError),
    Commit(UnitOfWorkError),
}

/// Executes one cultivation command after authorization, using one transaction
/// for the register read, domain transition, persistence and commit.
#[allow(clippy::type_complexity)]
pub fn apply_mycology_cultivation_command<U, A, P>(
    unit_of_work: &U,
    authorization: &A,
    persistence: &P,
    context: &ApplicationContext,
    command: MycologyCultivationCommand,
) -> Result<
    cultureops_mycology::CultivationCycle,
    MycologyCultivationServiceError<U::Error, A::Error, P::Error>,
>
where
    U: ApplicationUnitOfWork,
    A: crate::AuthorizationPort<U::Transaction>,
    P: crate::MycologyCultivationRegisterPort<U::Transaction>,
{
    let target = crate::AuthorizationTarget::new(
        crate::ProtectedResourceKind::CultivationCycle,
        command.target_id(),
    )
    .map_err(MycologyCultivationServiceError::InvalidTarget)?;
    let permission = command.permission();
    let context = context.clone();

    let operation = |transaction: &mut U::Transaction| {
        let mut register = persistence
            .load_cultivation_register(transaction, &context)
            .map_err(MycologyCultivationServiceError::Persistence)?;
        match command {
            MycologyCultivationCommand::Register(cycle) => {
                let result = cycle.clone();
                register
                    .register(cycle)
                    .map_err(MycologyCultivationServiceError::Register)?;
                persistence
                    .save_cultivation_register(transaction, &context, &register)
                    .map_err(MycologyCultivationServiceError::Persistence)?;
                Ok(result)
            }
            MycologyCultivationCommand::BeginFruiting {
                cycle_id,
                event_id,
                occurred_at,
            } => {
                let cycle = register
                    .cycle_mut(&cycle_id)
                    .map_err(MycologyCultivationServiceError::Register)?;
                cycle
                    .begin_fruiting(event_id, occurred_at)
                    .map_err(MycologyCultivationServiceError::Domain)?;
                let result = cycle.clone();
                persistence
                    .save_cultivation_register(transaction, &context, &register)
                    .map_err(MycologyCultivationServiceError::Persistence)?;
                Ok(result)
            }
            MycologyCultivationCommand::RecordHarvest {
                cycle_id,
                event_id,
                flush_number,
                fresh_weight_g,
                occurred_at,
            } => {
                let cycle = register
                    .cycle_mut(&cycle_id)
                    .map_err(MycologyCultivationServiceError::Register)?;
                cycle
                    .record_harvest(event_id, flush_number, fresh_weight_g, occurred_at)
                    .map_err(MycologyCultivationServiceError::Domain)?;
                let result = cycle.clone();
                persistence
                    .save_cultivation_register(transaction, &context, &register)
                    .map_err(MycologyCultivationServiceError::Persistence)?;
                Ok(result)
            }
            MycologyCultivationCommand::ReportContamination {
                cycle_id,
                event_id,
                observation,
                occurred_at,
            } => {
                let cycle = register
                    .cycle_mut(&cycle_id)
                    .map_err(MycologyCultivationServiceError::Register)?;
                cycle
                    .report_contamination(event_id, observation, occurred_at)
                    .map_err(MycologyCultivationServiceError::Domain)?;
                let result = cycle.clone();
                persistence
                    .save_cultivation_register(transaction, &context, &register)
                    .map_err(MycologyCultivationServiceError::Persistence)?;
                Ok(result)
            }
            MycologyCultivationCommand::Close {
                cycle_id,
                event_id,
                occurred_at,
            } => {
                let cycle = register
                    .cycle_mut(&cycle_id)
                    .map_err(MycologyCultivationServiceError::Register)?;
                cycle
                    .close(event_id, occurred_at)
                    .map_err(MycologyCultivationServiceError::Domain)?;
                let result = cycle.clone();
                persistence
                    .save_cultivation_register(transaction, &context, &register)
                    .map_err(MycologyCultivationServiceError::Persistence)?;
                Ok(result)
            }
            MycologyCultivationCommand::Abort {
                cycle_id,
                event_id,
                reason,
                occurred_at,
            } => {
                let cycle = register
                    .cycle_mut(&cycle_id)
                    .map_err(MycologyCultivationServiceError::Register)?;
                cycle
                    .abort(event_id, reason, occurred_at)
                    .map_err(MycologyCultivationServiceError::Domain)?;
                let result = cycle.clone();
                persistence
                    .save_cultivation_register(transaction, &context, &register)
                    .map_err(MycologyCultivationServiceError::Persistence)?;
                Ok(result)
            }
        }
    };

    match crate::execute_authorized(
        unit_of_work,
        authorization,
        &context,
        permission,
        target,
        operation,
    ) {
        Ok(cycle) => Ok(cycle),
        Err(crate::ProtectedExecutionError::BeginTransaction(error)) => {
            Err(MycologyCultivationServiceError::Begin(error))
        }
        Err(crate::ProtectedExecutionError::AuthorizationService(error)) => {
            Err(MycologyCultivationServiceError::AuthorizationService(error))
        }
        Err(crate::ProtectedExecutionError::AccessDenied(reason)) => {
            Err(MycologyCultivationServiceError::Authorization(reason))
        }
        Err(crate::ProtectedExecutionError::Operation(error)) => Err(error),
        Err(crate::ProtectedExecutionError::Commit(error)) => {
            Err(MycologyCultivationServiceError::Commit(error))
        }
    }
}

#[cfg(test)]
mod mycology_cultivation_service_tests {
    use super::*;
    use crate::{
        ApplicationContext, ApplicationTransaction, ApplicationUnitOfWork, AuthorizationDecision,
        AuthorizationPort, AuthorizationRequest, MycologyCultivationRegisterPort, OrganizationId,
        ProtectedResourceKind, RequestId, UserId,
    };
    use cultureops_mycology::{
        CultivationCycle, CultivationCycleId, CultivationCycleStatus, CultivationEventId,
        CultivationRegister, CultureId, MaterialReference,
    };
    use std::sync::{
        atomic::{AtomicUsize, Ordering},
        Arc, Mutex,
    };

    struct TestTransaction(Arc<AtomicUsize>);
    impl ApplicationTransaction for TestTransaction {
        type Error = &'static str;
        fn commit(self) -> Result<(), Self::Error> {
            self.0.fetch_add(1, Ordering::SeqCst);
            Ok(())
        }
    }

    struct TestUnitOfWork(Arc<AtomicUsize>);
    impl ApplicationUnitOfWork for TestUnitOfWork {
        type Error = &'static str;
        type Transaction = TestTransaction;
        fn begin(&self, _context: &ApplicationContext) -> Result<Self::Transaction, Self::Error> {
            Ok(TestTransaction(Arc::clone(&self.0)))
        }
    }

    struct TestAuthorization(AuthorizationDecision);
    impl AuthorizationPort<TestTransaction> for TestAuthorization {
        type Error = &'static str;
        fn authorize(
            &self,
            _transaction: &mut TestTransaction,
            request: &AuthorizationRequest,
        ) -> Result<AuthorizationDecision, Self::Error> {
            assert_eq!(
                request.target().kind(),
                ProtectedResourceKind::CultivationCycle
            );
            Ok(self.0)
        }
    }

    #[derive(Default)]
    struct TestPersistence(Mutex<CultivationRegister>);
    impl MycologyCultivationRegisterPort<TestTransaction> for TestPersistence {
        type Error = &'static str;
        fn load_cultivation_register(
            &self,
            _transaction: &mut TestTransaction,
            _context: &ApplicationContext,
        ) -> Result<CultivationRegister, Self::Error> {
            Ok(self.0.lock().unwrap().clone())
        }
        fn save_cultivation_register(
            &self,
            _transaction: &mut TestTransaction,
            _context: &ApplicationContext,
            register: &CultivationRegister,
        ) -> Result<(), Self::Error> {
            *self.0.lock().unwrap() = register.clone();
            Ok(())
        }
    }

    fn context() -> ApplicationContext {
        ApplicationContext::new(
            UserId::parse("myco-service-user").unwrap(),
            OrganizationId::parse("myco-service-org").unwrap(),
            RequestId::parse("myco-service-request").unwrap(),
        )
    }

    fn cycle() -> CultivationCycle {
        CultivationCycle::start(
            CultivationCycleId::parse("CYC-SERVICE").unwrap(),
            CultureId::parse("CUL-SERVICE").unwrap(),
            MaterialReference::new("MAT-SERVICE").unwrap(),
            CultivationEventId::parse("EVT-SERVICE-1").unwrap(),
            10,
        )
        .unwrap()
    }

    #[test]
    fn application_handler_uses_the_verified_request_context() {
        let commits = Arc::new(AtomicUsize::new(0));
        let service = MycologyCultivationApplicationService::new(
            TestUnitOfWork(Arc::clone(&commits)),
            TestAuthorization(AuthorizationDecision::Allowed),
            TestPersistence::default(),
        );
        let request_context = context();
        let result = crate::ApplicationHandler::handle(
            &service,
            crate::ApplicationRequest::new(
                request_context,
                MycologyCultivationCommand::Register(cycle()),
            ),
        );

        assert!(result.is_ok());
        assert_eq!(commits.load(Ordering::SeqCst), 1);
    }

    #[test]
    fn denied_cycle_query_never_loads_or_commits_the_register() {
        let commits = Arc::new(AtomicUsize::new(0));
        let uow = TestUnitOfWork(Arc::clone(&commits));
        let auth = TestAuthorization(AuthorizationDecision::Denied(
            crate::AuthorizationDenialReason::NotMember,
        ));
        let persistence = TestPersistence::default();

        let result = get_mycology_cultivation_cycle(
            &uow,
            &auth,
            &persistence,
            &context(),
            CultivationCycleId::parse("CYC-SERVICE").unwrap(),
        );

        assert_eq!(
            result,
            Err(MycologyCultivationServiceError::Authorization(
                crate::AuthorizationDenialReason::NotMember,
            ))
        );
        assert_eq!(commits.load(Ordering::SeqCst), 0);
    }

    #[test]
    fn authorized_cycle_query_returns_only_the_requested_registered_cycle() {
        let commits = Arc::new(AtomicUsize::new(0));
        let uow = TestUnitOfWork(Arc::clone(&commits));
        let auth = TestAuthorization(AuthorizationDecision::Allowed);
        let persistence = TestPersistence::default();
        let mut register = CultivationRegister::new();
        register.register(cycle()).unwrap();
        *persistence.0.lock().unwrap() = register;

        let result = get_mycology_cultivation_cycle(
            &uow,
            &auth,
            &persistence,
            &context(),
            CultivationCycleId::parse("CYC-SERVICE").unwrap(),
        );

        assert_eq!(result.unwrap().id().as_str(), "CYC-SERVICE");
        assert_eq!(commits.load(Ordering::SeqCst), 1);
    }

    #[test]
    fn authorized_commands_create_fruiting_and_record_sequential_harvests() {
        let commits = Arc::new(AtomicUsize::new(0));
        let uow = TestUnitOfWork(Arc::clone(&commits));
        let auth = TestAuthorization(AuthorizationDecision::Allowed);
        let persistence = TestPersistence::default();
        let context = context();

        apply_mycology_cultivation_command(
            &uow,
            &auth,
            &persistence,
            &context,
            MycologyCultivationCommand::Register(cycle()),
        )
        .unwrap();
        apply_mycology_cultivation_command(
            &uow,
            &auth,
            &persistence,
            &context,
            MycologyCultivationCommand::BeginFruiting {
                cycle_id: CultivationCycleId::parse("CYC-SERVICE").unwrap(),
                event_id: CultivationEventId::parse("EVT-SERVICE-2").unwrap(),
                occurred_at: 20,
            },
        )
        .unwrap();
        let first = apply_mycology_cultivation_command(
            &uow,
            &auth,
            &persistence,
            &context,
            MycologyCultivationCommand::RecordHarvest {
                cycle_id: CultivationCycleId::parse("CYC-SERVICE").unwrap(),
                event_id: CultivationEventId::parse("EVT-SERVICE-3").unwrap(),
                flush_number: 1,
                fresh_weight_g: 1250.0,
                occurred_at: 30,
            },
        )
        .unwrap();
        assert_eq!(first.status(), CultivationCycleStatus::Fruiting);
        assert_eq!(first.last_flush_number(), 1);

        let second = apply_mycology_cultivation_command(
            &uow,
            &auth,
            &persistence,
            &context,
            MycologyCultivationCommand::RecordHarvest {
                cycle_id: CultivationCycleId::parse("CYC-SERVICE").unwrap(),
                event_id: CultivationEventId::parse("EVT-SERVICE-4").unwrap(),
                flush_number: 2,
                fresh_weight_g: 850.0,
                occurred_at: 40,
            },
        )
        .unwrap();
        assert_eq!(second.last_flush_number(), 2);
        assert_eq!(commits.load(Ordering::SeqCst), 4);
    }

    #[test]
    fn denied_cultivation_command_does_not_change_the_register_or_commit() {
        let commits = Arc::new(AtomicUsize::new(0));
        let uow = TestUnitOfWork(Arc::clone(&commits));
        let auth = TestAuthorization(AuthorizationDecision::Denied(
            crate::AuthorizationDenialReason::PermissionMissing,
        ));
        let persistence = TestPersistence::default();

        let result = apply_mycology_cultivation_command(
            &uow,
            &auth,
            &persistence,
            &context(),
            MycologyCultivationCommand::Register(cycle()),
        );

        assert_eq!(
            result,
            Err(MycologyCultivationServiceError::Authorization(
                crate::AuthorizationDenialReason::PermissionMissing,
            ))
        );
        assert!(persistence.0.lock().unwrap().cycles().is_empty());
        assert_eq!(commits.load(Ordering::SeqCst), 0);
    }

    #[test]
    fn invalid_harvest_transition_does_not_persist_or_commit() {
        let commits = Arc::new(AtomicUsize::new(0));
        let uow = TestUnitOfWork(Arc::clone(&commits));
        let auth = TestAuthorization(AuthorizationDecision::Allowed);
        let persistence = TestPersistence::default();
        let mut initial = CultivationRegister::new();
        initial.register(cycle()).unwrap();
        *persistence.0.lock().unwrap() = initial;

        let result = apply_mycology_cultivation_command(
            &uow,
            &auth,
            &persistence,
            &context(),
            MycologyCultivationCommand::RecordHarvest {
                cycle_id: CultivationCycleId::parse("CYC-SERVICE").unwrap(),
                event_id: CultivationEventId::parse("EVT-SERVICE-INVALID").unwrap(),
                flush_number: 1,
                fresh_weight_g: 500.0,
                occurred_at: 20,
            },
        );

        assert!(matches!(
            result,
            Err(MycologyCultivationServiceError::Domain(
                cultureops_mycology::CultivationCycleError::InvalidTransition,
            ))
        ));
        assert_eq!(
            persistence
                .0
                .lock()
                .unwrap()
                .cycle(&CultivationCycleId::parse("CYC-SERVICE").unwrap())
                .unwrap()
                .events()
                .len(),
            1
        );
        assert_eq!(commits.load(Ordering::SeqCst), 0);
    }
}

/// Read operations exposed by the Mycology cultivation application boundary.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum MycologyCultivationQuery {
    GetCycle(cultureops_mycology::CultivationCycleId),
}

/// Ready-to-compose Mycology command handler. The host supplies the transaction,
/// authorization and persistence adapters; this service never invents grants.
pub struct MycologyCultivationApplicationService<U, A, P> {
    unit_of_work: U,
    authorization: A,
    persistence: P,
}

impl<U, A, P> MycologyCultivationApplicationService<U, A, P> {
    pub fn new(unit_of_work: U, authorization: A, persistence: P) -> Self {
        Self {
            unit_of_work,
            authorization,
            persistence,
        }
    }

    pub fn unit_of_work(&self) -> &U {
        &self.unit_of_work
    }

    pub fn authorization(&self) -> &A {
        &self.authorization
    }

    pub fn persistence(&self) -> &P {
        &self.persistence
    }
}

impl<U, A, P> crate::ApplicationHandler<MycologyCultivationCommand>
    for MycologyCultivationApplicationService<U, A, P>
where
    U: ApplicationUnitOfWork,
    A: crate::AuthorizationPort<U::Transaction>,
    P: crate::MycologyCultivationRegisterPort<U::Transaction>,
{
    type Output = cultureops_mycology::CultivationCycle;
    type Error = MycologyCultivationServiceError<U::Error, A::Error, P::Error>;

    fn handle(
        &self,
        request: crate::ApplicationRequest<MycologyCultivationCommand>,
    ) -> Result<Self::Output, Self::Error> {
        let (context, command) = request.into_parts();
        apply_mycology_cultivation_command(
            &self.unit_of_work,
            &self.authorization,
            &self.persistence,
            &context,
            command,
        )
    }
}

impl<U, A, P> crate::ApplicationHandler<MycologyCultivationQuery>
    for MycologyCultivationApplicationService<U, A, P>
where
    U: ApplicationUnitOfWork,
    A: crate::AuthorizationPort<U::Transaction>,
    P: crate::MycologyCultivationRegisterPort<U::Transaction>,
{
    type Output = cultureops_mycology::CultivationCycle;
    type Error = MycologyCultivationServiceError<U::Error, A::Error, P::Error>;

    fn handle(
        &self,
        request: crate::ApplicationRequest<MycologyCultivationQuery>,
    ) -> Result<Self::Output, Self::Error> {
        let (context, query) = request.into_parts();
        match query {
            MycologyCultivationQuery::GetCycle(cycle_id) => get_mycology_cultivation_cycle(
                &self.unit_of_work,
                &self.authorization,
                &self.persistence,
                &context,
                cycle_id,
            ),
        }
    }
}

/// Reads one cultivation cycle only after an explicit organization-scoped
/// authorization check. The read and authorization share one transaction.
#[allow(clippy::type_complexity)]
pub fn get_mycology_cultivation_cycle<U, A, P>(
    unit_of_work: &U,
    authorization: &A,
    persistence: &P,
    context: &ApplicationContext,
    cycle_id: cultureops_mycology::CultivationCycleId,
) -> Result<
    cultureops_mycology::CultivationCycle,
    MycologyCultivationServiceError<U::Error, A::Error, P::Error>,
>
where
    U: ApplicationUnitOfWork,
    A: crate::AuthorizationPort<U::Transaction>,
    P: crate::MycologyCultivationRegisterPort<U::Transaction>,
{
    let target = crate::AuthorizationTarget::new(
        crate::ProtectedResourceKind::CultivationCycle,
        cycle_id.as_str(),
    )
    .map_err(MycologyCultivationServiceError::InvalidTarget)?;
    let context = context.clone();

    match crate::execute_authorized(
        unit_of_work,
        authorization,
        &context,
        crate::ApplicationPermission::Read,
        target,
        |transaction| {
            let register = persistence
                .load_cultivation_register(transaction, &context)
                .map_err(MycologyCultivationServiceError::Persistence)?;
            register
                .cycle(&cycle_id)
                .cloned()
                .map_err(MycologyCultivationServiceError::Register)
        },
    ) {
        Ok(cycle) => Ok(cycle),
        Err(crate::ProtectedExecutionError::BeginTransaction(error)) => {
            Err(MycologyCultivationServiceError::Begin(error))
        }
        Err(crate::ProtectedExecutionError::AuthorizationService(error)) => {
            Err(MycologyCultivationServiceError::AuthorizationService(error))
        }
        Err(crate::ProtectedExecutionError::AccessDenied(reason)) => {
            Err(MycologyCultivationServiceError::Authorization(reason))
        }
        Err(crate::ProtectedExecutionError::Operation(error)) => Err(error),
        Err(crate::ProtectedExecutionError::Commit(error)) => {
            Err(MycologyCultivationServiceError::Commit(error))
        }
    }
}
