//! Authorization contracts for protected application operations.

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
        assert!(!AuthorizationDecision::Denied(
            AuthorizationDenialReason::PermissionMissing
        )
        .is_allowed());
    }

    #[test]
    fn authorization_request_retains_verified_context_and_exact_target() {
        let target = AuthorizationTarget::new(
            ProtectedResourceKind::Measurement,
            "measurement-42",
        )
        .unwrap();
        let request = AuthorizationRequest::new(
            context(),
            ApplicationPermission::Export,
            target,
        );

        assert_eq!(request.context().user_id().as_str(), "security-user");
        assert_eq!(request.context().organization_id().as_str(), "security-org");
        assert_eq!(request.permission(), ApplicationPermission::Export);
        assert_eq!(request.target().identifier(), "measurement-42");
        assert_eq!(request.target().kind(), ProtectedResourceKind::Measurement);
    }
}
