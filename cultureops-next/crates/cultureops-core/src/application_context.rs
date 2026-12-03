#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn context_carries_user_organization_and_request_scope() {
        let context = ApplicationContext::new(
            UserId::parse("user-17").unwrap(),
            OrganizationId::parse("org-lab").unwrap(),
            RequestId::parse("req-0001").unwrap(),
        );

        assert_eq!(context.user_id().as_str(), "user-17");
        assert_eq!(context.organization_id().as_str(), "org-lab");
        assert_eq!(context.request_id().as_str(), "req-0001");
    }

    #[test]
    fn context_identifiers_reject_blank_values() {
        assert_eq!(UserId::parse("  "), Err(ApplicationContextError::InvalidUserId));
        assert_eq!(
            OrganizationId::parse(""),
            Err(ApplicationContextError::InvalidOrganizationId)
        );
        assert_eq!(
            RequestId::parse("\t"),
            Err(ApplicationContextError::InvalidRequestId)
        );
    }

    #[test]
    fn context_preserves_opaque_identifier_values() {
        let user = UserId::parse("  external|user  ").unwrap();
        assert_eq!(user.as_str(), "  external|user  ");
    }
}
