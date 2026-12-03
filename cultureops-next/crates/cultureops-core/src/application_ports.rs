//! Transaction boundary contracts for application-layer orchestration.
//!
//! These ports are implemented by infrastructure adapters. The core defines
//! when a transaction begins and commits, but does not know how data is stored.

use crate::{
    ApplicationContext, MeasurementId, MeasurementRecord, ObservationTarget, ProductionOperation,
    ProductionOperationError, ProductionOperationEvent, ProductionOperationId,
    ProductionOperationRegister, StockAllocationEvent, StockConsumptionLink,
    StockFulfillmentLedger, StockMovement, StockReservationEvent,
};

/// A transaction that makes its writes visible only when explicitly committed.
///
/// Adapter implementations must abort/roll back an uncommitted transaction
/// when it is dropped. A successful commit must publish all writes atomically.
pub trait ApplicationTransaction {
    type Error;

    fn commit(self) -> Result<(), Self::Error>;
}

/// Starts a transaction using the verified identity and organization scope.
///
/// Passing context does not grant access. The adapter must independently
/// enforce membership, authorization and tenant isolation before exposing data.
pub trait ApplicationUnitOfWork {
    type Error;
    type Transaction: ApplicationTransaction<Error = Self::Error>;

    fn begin(&self, context: &ApplicationContext) -> Result<Self::Transaction, Self::Error>;
}

/// Validated, revisioned view of one production operation and its append-only
/// lifecycle history. The revision is an adapter-managed concurrency token.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ProductionOperationHistorySnapshot {
    operation: ProductionOperation,
    events: Vec<ProductionOperationEvent>,
    revision: u64,
}

impl ProductionOperationHistorySnapshot {
    pub fn new(
        operation: ProductionOperation,
        events: Vec<ProductionOperationEvent>,
        revision: u64,
    ) -> Result<Self, ProductionOperationError> {
        ProductionOperationRegister::new(vec![operation.clone()], events.clone())?;
        Ok(Self {
            operation,
            events,
            revision,
        })
    }

    pub fn operation(&self) -> &ProductionOperation {
        &self.operation
    }

    pub fn events(&self) -> &[ProductionOperationEvent] {
        &self.events
    }

    pub fn revision(&self) -> u64 {
        self.revision
    }
}

/// Persistence port for the append-only lifecycle of production operations.
///
/// Implementations must scope every read and write to the supplied application
/// context and enforce authorization independently. Appending an event must be
/// an atomic compare-and-append: it succeeds only when the stored revision
/// equals expected_revision, appends exactly one event, and returns the
/// incremented revision. A stale revision must fail without writing anything.
pub trait ProductionOperationHistoryPort<T: ApplicationTransaction> {
    type Error;

    fn load(
        &self,
        transaction: &mut T,
        context: &ApplicationContext,
        operation_id: &ProductionOperationId,
    ) -> Result<Option<ProductionOperationHistorySnapshot>, Self::Error>;

    fn append_event(
        &self,
        transaction: &mut T,
        context: &ApplicationContext,
        event: ProductionOperationEvent,
        expected_revision: u64,
    ) -> Result<u64, Self::Error>;
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{OrganizationId, RequestId, UserId};
    use std::sync::{Arc, Mutex};

    #[derive(Clone, Default)]
    struct FakeUnitOfWork {
        begun: Arc<Mutex<Vec<ApplicationContext>>>,
        committed: Arc<Mutex<usize>>,
    }

    struct FakeTransaction {
        committed: Arc<Mutex<usize>>,
    }

    impl ApplicationTransaction for FakeTransaction {
        type Error = &'static str;

        fn commit(self) -> Result<(), Self::Error> {
            *self.committed.lock().unwrap() += 1;
            Ok(())
        }
    }

    impl ApplicationUnitOfWork for FakeUnitOfWork {
        type Error = &'static str;
        type Transaction = FakeTransaction;

        fn begin(&self, context: &ApplicationContext) -> Result<Self::Transaction, Self::Error> {
            self.begun.lock().unwrap().push(context.clone());
            Ok(FakeTransaction {
                committed: Arc::clone(&self.committed),
            })
        }
    }

    fn context() -> ApplicationContext {
        ApplicationContext::new(
            UserId::parse("user-uow").unwrap(),
            OrganizationId::parse("org-uow").unwrap(),
            RequestId::parse("request-uow").unwrap(),
        )
    }

    #[test]
    fn unit_of_work_receives_the_exact_application_scope() {
        let unit_of_work = FakeUnitOfWork::default();
        let expected = context();

        let _transaction = unit_of_work.begin(&expected).unwrap();

        assert_eq!(*unit_of_work.begun.lock().unwrap(), vec![expected]);
    }

    #[test]
    fn transaction_is_committed_only_when_commit_is_called() {
        let unit_of_work = FakeUnitOfWork::default();
        let transaction = unit_of_work.begin(&context()).unwrap();

        assert_eq!(*unit_of_work.committed.lock().unwrap(), 0);

        transaction.commit().unwrap();

        assert_eq!(*unit_of_work.committed.lock().unwrap(), 1);
    }
}

#[cfg(test)]
mod production_history_port_tests {
    use super::*;
    use crate::{
        ProductionOperation, ProductionOperationEvent, ProductionOperationEventId,
        ProductionOperationId, ProductionOperationStatus,
    };

    #[test]
    fn production_history_snapshot_exposes_a_validated_revision() {
        let operation = ProductionOperation::new(
            ProductionOperationId::parse("operation-port-1").unwrap(),
            "Batch de gélose",
            10,
            Some(20),
            Some(30),
        )
        .unwrap();
        let started = ProductionOperationEvent::new(
            ProductionOperationEventId::parse("event-port-1").unwrap(),
            ProductionOperationId::parse("operation-port-1").unwrap(),
            ProductionOperationStatus::Running,
            20,
            None,
            None,
        )
        .unwrap();

        let snapshot =
            ProductionOperationHistorySnapshot::new(operation, vec![started], 1).unwrap();

        assert_eq!(snapshot.revision(), 1);
        assert_eq!(snapshot.events().len(), 1);
        assert_eq!(snapshot.operation().id().as_str(), "operation-port-1");
    }

    #[test]
    fn production_history_snapshot_rejects_events_for_another_operation() {
        let operation = ProductionOperation::new(
            ProductionOperationId::parse("operation-port-2").unwrap(),
            "Batch de gélose",
            10,
            None,
            None,
        )
        .unwrap();
        let foreign_event = ProductionOperationEvent::new(
            ProductionOperationEventId::parse("event-port-2").unwrap(),
            ProductionOperationId::parse("different-operation").unwrap(),
            ProductionOperationStatus::Running,
            20,
            None,
            None,
        )
        .unwrap();

        assert!(
            ProductionOperationHistorySnapshot::new(operation, vec![foreign_event], 1).is_err()
        );
    }
}

#[cfg(test)]
mod stock_fulfillment_port_tests {
    use super::*;

    #[test]
    fn stock_fulfillment_change_set_rejects_an_empty_append() {
        let result = StockFulfillmentAppend::new(Vec::new(), Vec::new(), Vec::new(), Vec::new());

        assert!(result.is_err());
    }
}

/// A validated revisioned measurement history for exactly one biological target.
///
/// The record order is append order, not timestamp order. Consumers can derive
/// chronological views without changing the durable event sequence.
#[derive(Clone, Debug, PartialEq)]
pub struct MeasurementHistorySnapshot {
    target: ObservationTarget,
    measurements: Vec<MeasurementRecord>,
    revision: u64,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum MeasurementHistorySnapshotError {
    DuplicateMeasurementId,
    TargetMismatch,
}

impl MeasurementHistorySnapshot {
    pub fn new(
        target: ObservationTarget,
        measurements: Vec<MeasurementRecord>,
        revision: u64,
    ) -> Result<Self, MeasurementHistorySnapshotError> {
        let mut ids = std::collections::HashSet::with_capacity(measurements.len());
        for measurement in &measurements {
            if !ids.insert(measurement.id().clone()) {
                return Err(MeasurementHistorySnapshotError::DuplicateMeasurementId);
            }
            if measurement.target() != &target {
                return Err(MeasurementHistorySnapshotError::TargetMismatch);
            }
        }
        Ok(Self {
            target,
            measurements,
            revision,
        })
    }

    pub fn target(&self) -> &ObservationTarget {
        &self.target
    }

    pub fn measurements(&self) -> &[MeasurementRecord] {
        &self.measurements
    }

    /// Returns references ordered by measurement time, preserving append order
    /// when two records share the same timestamp.
    pub fn chronological_measurements(&self) -> Vec<&MeasurementRecord> {
        let mut chronological: Vec<_> = self.measurements.iter().collect();
        chronological.sort_by_key(|measurement| measurement.measured_at());
        chronological
    }

    pub fn revision(&self) -> u64 {
        self.revision
    }
}

/// Persistence boundary for append-only measurements on one biological target.
///
/// Reads and writes must be scoped to the supplied verified application context;
/// adapters must independently enforce authorization and tenant isolation.
/// Appending is an atomic compare-and-append against the target history revision:
/// stale revisions and duplicate measurement IDs must not mutate stored data.
/// The adapter must preserve append order and must never silently replace a record.
pub trait MeasurementHistoryPort<T: ApplicationTransaction> {
    type Error;

    fn load_for_target(
        &self,
        transaction: &mut T,
        context: &ApplicationContext,
        target: &ObservationTarget,
    ) -> Result<Option<MeasurementHistorySnapshot>, Self::Error>;

    fn append(
        &self,
        transaction: &mut T,
        context: &ApplicationContext,
        measurement: MeasurementRecord,
        expected_revision: u64,
    ) -> Result<u64, Self::Error>;
}

/// A validated view of the complete stock commitment ledger for one
/// application scope. The revision is an adapter-managed concurrency token.
#[derive(Clone, Debug, PartialEq)]
pub struct StockFulfillmentSnapshot {
    ledger: StockFulfillmentLedger,
    revision: u64,
}

impl StockFulfillmentSnapshot {
    pub fn new(ledger: StockFulfillmentLedger, revision: u64) -> Self {
        Self { ledger, revision }
    }

    pub fn ledger(&self) -> &StockFulfillmentLedger {
        &self.ledger
    }

    pub fn revision(&self) -> u64 {
        self.revision
    }
}

/// One atomic batch of append-only stock ledger facts.
///
/// All four streams are grouped because a physical consumption can need its
/// allocation link in the same transaction. Adapters must validate the
/// resulting complete ledger before committing any part of the batch.
#[derive(Clone, Debug, PartialEq)]
pub struct StockFulfillmentAppend {
    movements: Vec<StockMovement>,
    reservation_events: Vec<StockReservationEvent>,
    allocation_events: Vec<StockAllocationEvent>,
    consumption_links: Vec<StockConsumptionLink>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum StockFulfillmentAppendError {
    EmptyAppend,
}

impl StockFulfillmentAppend {
    pub fn new(
        movements: Vec<StockMovement>,
        reservation_events: Vec<StockReservationEvent>,
        allocation_events: Vec<StockAllocationEvent>,
        consumption_links: Vec<StockConsumptionLink>,
    ) -> Result<Self, StockFulfillmentAppendError> {
        if movements.is_empty()
            && reservation_events.is_empty()
            && allocation_events.is_empty()
            && consumption_links.is_empty()
        {
            return Err(StockFulfillmentAppendError::EmptyAppend);
        }
        Ok(Self {
            movements,
            reservation_events,
            allocation_events,
            consumption_links,
        })
    }

    pub fn movements(&self) -> &[StockMovement] {
        &self.movements
    }

    pub fn reservation_events(&self) -> &[StockReservationEvent] {
        &self.reservation_events
    }

    pub fn allocation_events(&self) -> &[StockAllocationEvent] {
        &self.allocation_events
    }

    pub fn consumption_links(&self) -> &[StockConsumptionLink] {
        &self.consumption_links
    }
}

/// Persistence boundary for stock, reservations, production allocations and
/// physical fulfillment as one consistency aggregate.
///
/// Implementations must scope access to the supplied application context and
/// independently enforce authorization and tenant isolation. Append must
/// compare the stored revision with expected_revision, validate the complete
/// resulting ledger, and append every supplied fact atomically. A stale
/// revision or invalid resulting ledger must leave all four streams unchanged.
pub trait StockFulfillmentPort<T: ApplicationTransaction> {
    type Error;

    fn load(
        &self,
        transaction: &mut T,
        context: &ApplicationContext,
    ) -> Result<Option<StockFulfillmentSnapshot>, Self::Error>;

    fn append(
        &self,
        transaction: &mut T,
        context: &ApplicationContext,
        changes: StockFulfillmentAppend,
        expected_revision: u64,
    ) -> Result<u64, Self::Error>;
}

#[cfg(test)]
mod local_storage_scope_tests {
    use super::*;
    use crate::{OrganizationId, RequestId, UserId};

    fn context(user: &str, organization: &str) -> ApplicationContext {
        ApplicationContext::new(
            UserId::parse(user).unwrap(),
            OrganizationId::parse(organization).unwrap(),
            RequestId::parse("request-local").unwrap(),
        )
    }

    #[test]
    fn local_storage_scope_is_derived_from_verified_user_and_organization() {
        let context = context("user-a", "org-a");
        let scope = LocalStorageScope::from_context(&context);

        assert_eq!(scope.user_id().as_str(), "user-a");
        assert_eq!(scope.organization_id().as_str(), "org-a");
    }

    #[test]
    fn local_storage_scope_separates_users_and_organizations() {
        let first = LocalStorageScope::from_context(&context("user-a", "org-a"));
        let other_user = LocalStorageScope::from_context(&context("user-b", "org-a"));
        let other_org = LocalStorageScope::from_context(&context("user-a", "org-b"));

        assert_ne!(first, other_user);
        assert_ne!(first, other_org);
    }

    #[test]
    fn local_unit_of_work_receives_the_exact_storage_scope() {
        #[derive(Default)]
        struct FakeLocalUnitOfWork {
            scopes: std::sync::Mutex<Vec<LocalStorageScope>>,
        }

        struct FakeTransaction;
        impl ApplicationTransaction for FakeTransaction {
            type Error = &'static str;
            fn commit(self) -> Result<(), Self::Error> {
                Ok(())
            }
        }

        impl LocalStorageUnitOfWork for FakeLocalUnitOfWork {
            type Error = &'static str;
            type Transaction = FakeTransaction;

            fn begin_local(
                &self,
                scope: &LocalStorageScope,
            ) -> Result<Self::Transaction, Self::Error> {
                self.scopes.lock().unwrap().push(scope.clone());
                Ok(FakeTransaction)
            }
        }

        let unit = FakeLocalUnitOfWork::default();
        let scope = LocalStorageScope::from_context(&context("user-c", "org-c"));

        let _transaction = unit.begin_local(&scope).unwrap();

        assert_eq!(*unit.scopes.lock().unwrap(), vec![scope]);
    }
}

/// Stable partition key for records stored on one device.
///
/// Both identifiers are required: a user may belong to several organizations,
/// and a device may be used by more than one authenticated user. Local storage
/// adapters must namespace every record and index by this complete scope.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct LocalStorageScope {
    user_id: crate::UserId,
    organization_id: crate::OrganizationId,
}

impl LocalStorageScope {
    /// Builds a local-data partition from an application context created by a
    /// verified identity adapter. This scope is not an authorization grant.
    pub fn from_context(context: &ApplicationContext) -> Self {
        Self {
            user_id: context.user_id().clone(),
            organization_id: context.organization_id().clone(),
        }
    }

    pub fn user_id(&self) -> &crate::UserId {
        &self.user_id
    }

    pub fn organization_id(&self) -> &crate::OrganizationId {
        &self.organization_id
    }
}

/// Transaction boundary for device-local persistence.
///
/// SQLite on Android (and later desktop) and IndexedDB on the web implement
/// this contract independently. Implementations must isolate records by the
/// complete LocalStorageScope, roll back uncommitted writes on drop, and never
/// treat possession of a local record as proof of server-side authorization.
pub trait LocalStorageUnitOfWork {
    type Error;
    type Transaction: ApplicationTransaction<Error = Self::Error>;

    fn begin_local(&self, scope: &LocalStorageScope) -> Result<Self::Transaction, Self::Error>;
}

#[cfg(test)]
mod measurement_history_port_tests {
    use super::*;
    use crate::{CultureId, MeasurementId, MeasurementRecord, ObservationTarget};

    fn target(id: &str) -> ObservationTarget {
        ObservationTarget::Culture(CultureId::parse(id).unwrap())
    }

    fn measurement(id: &str, target: ObservationTarget, at: i64) -> MeasurementRecord {
        MeasurementRecord::new(
            MeasurementId::parse(id).unwrap(),
            target,
            "temperature",
            24.5,
            "Cel",
            at,
            None,
            None,
        )
        .unwrap()
    }

    #[test]
    fn measurement_snapshot_preserves_target_revision_and_chronological_input() {
        let target = target("culture-measurement-1");
        let snapshot = MeasurementHistorySnapshot::new(
            target.clone(),
            vec![
                measurement("measurement-later", target.clone(), 200),
                measurement("measurement-earlier", target.clone(), 100),
            ],
            7,
        )
        .unwrap();

        assert_eq!(snapshot.target(), &target);
        assert_eq!(snapshot.revision(), 7);
        assert_eq!(snapshot.measurements().len(), 2);
        assert_eq!(
            snapshot.measurements()[0].measured_at(),
            200,
            "snapshot preserves append order; chronological views belong to domain queries"
        );
    }

    #[test]
    fn measurement_snapshot_returns_stable_chronological_view_without_reordering_history() {
        let target = target("culture-measurement-chronology");
        let snapshot = MeasurementHistorySnapshot::new(
            target.clone(),
            vec![
                measurement("measurement-later", target.clone(), 200),
                measurement("measurement-first-at-time", target.clone(), 100),
                measurement("measurement-second-at-time", target, 100),
            ],
            3,
        )
        .unwrap();

        assert_eq!(
            snapshot
                .chronological_measurements()
                .iter()
                .map(|record| record.id().as_str())
                .collect::<Vec<_>>(),
            vec![
                "measurement-first-at-time",
                "measurement-second-at-time",
                "measurement-later"
            ]
        );
        assert_eq!(
            snapshot
                .measurements()
                .iter()
                .map(|record| record.id().as_str())
                .collect::<Vec<_>>(),
            vec![
                "measurement-later",
                "measurement-first-at-time",
                "measurement-second-at-time"
            ]
        );
    }

    #[test]
    fn measurement_snapshot_rejects_duplicate_measurement_ids() {
        let target = target("culture-measurement-2");
        let result = MeasurementHistorySnapshot::new(
            target.clone(),
            vec![
                measurement("measurement-duplicate", target.clone(), 100),
                measurement("measurement-duplicate", target, 200),
            ],
            1,
        );

        assert_eq!(
            result,
            Err(MeasurementHistorySnapshotError::DuplicateMeasurementId)
        );
    }

    #[test]
    fn measurement_snapshot_rejects_records_for_another_target() {
        let selected_target = target("culture-measurement-3");
        let result = MeasurementHistorySnapshot::new(
            selected_target,
            vec![measurement(
                "measurement-foreign-target",
                target("culture-measurement-foreign"),
                100,
            )],
            1,
        );

        assert_eq!(result, Err(MeasurementHistorySnapshotError::TargetMismatch));
    }
}
