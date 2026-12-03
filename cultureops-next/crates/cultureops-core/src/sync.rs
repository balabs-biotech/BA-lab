//! Offline synchronization contracts shared by every runtime adapter.

use crate::LocalStorageScope;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{OrganizationId, RequestId, UserId, ApplicationContext};

    fn scope() -> LocalStorageScope {
        let context = ApplicationContext::new(
            UserId::parse("sync-user").unwrap(),
            OrganizationId::parse("sync-org").unwrap(),
            RequestId::parse("sync-request").unwrap(),
        );
        LocalStorageScope::from_context(&context)
    }

    #[test]
    fn sync_operation_id_rejects_blank_values() {
        assert!(SyncOperationId::parse("  ").is_err());
    }

    #[test]
    fn pending_operation_keeps_its_stable_id_scope_and_payload() {
        let operation = SyncOperation::new(
            SyncOperationId::parse("op-001").unwrap(),
            scope(),
            "measurement:temperature=22.5",
        );

        assert_eq!(operation.id().as_str(), "op-001");
        assert_eq!(operation.scope(), &scope());
        assert_eq!(operation.payload(), &"measurement:temperature=22.5");
    }

    #[test]
    fn acknowledgement_identifies_exactly_one_operation() {
        let acknowledgement =
            SyncAcknowledgement::new(SyncOperationId::parse("op-002").unwrap());

        assert_eq!(acknowledgement.operation_id().as_str(), "op-002");
    }

    #[test]
    fn conflict_preserves_operation_identity_and_conflict_kind() {
        let conflict = SyncConflict::new(
            SyncOperationId::parse("op-003").unwrap(),
            SyncConflictKind::ConcurrentModification,
        );

        assert_eq!(conflict.operation_id().as_str(), "op-003");
        assert_eq!(
            conflict.kind(),
            SyncConflictKind::ConcurrentModification
        );
    }
}
