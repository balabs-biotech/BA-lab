//! Platform-independent synchronization runtime policy.
//!
//! This crate owns runtime orchestration policy; platform schedulers and
//! transports are supplied by Android/Web adapters.

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accepts_a_lease_with_timeout_and_safety_margin_inside_its_window() {
        let policy = SyncRuntimePolicy::new(120, 60, 10).unwrap();

        assert_eq!(policy.validate_lease_duration(90), Ok(()));
    }

    #[test]
    fn rejects_a_lease_that_cannot_cover_request_and_safety_margin() {
        let policy = SyncRuntimePolicy::new(120, 60, 10).unwrap();

        assert_eq!(
            policy.validate_lease_duration(70),
            Err(SyncRuntimePolicyError::InsufficientLeaseWindow)
        );
    }

    #[test]
    fn rejects_a_lease_longer_than_the_configured_maximum() {
        let policy = SyncRuntimePolicy::new(120, 60, 10).unwrap();

        assert_eq!(
            policy.validate_lease_duration(121),
            Err(SyncRuntimePolicyError::LeaseExceedsMaximum)
        );
    }

    #[test]
    fn rejects_non_positive_lease_durations() {
        let policy = SyncRuntimePolicy::new(120, 60, 10).unwrap();

        assert_eq!(
            policy.validate_lease_duration(0),
            Err(SyncRuntimePolicyError::InvalidLeaseDuration)
        );
    }

    #[test]
    fn rejects_invalid_runtime_policy_configuration() {
        assert_eq!(
            SyncRuntimePolicy::new(0, 60, 10),
            Err(SyncRuntimePolicyError::InvalidMaximumLease)
        );
        assert_eq!(
            SyncRuntimePolicy::new(120, 0, 10),
            Err(SyncRuntimePolicyError::InvalidRequestTimeout)
        );
        assert_eq!(
            SyncRuntimePolicy::new(120, 60, -1),
            Err(SyncRuntimePolicyError::InvalidSafetyMargin)
        );
    }

    #[test]
    fn rejects_a_policy_whose_request_window_consumes_the_maximum_lease() {
        assert_eq!(
            SyncRuntimePolicy::new(70, 60, 10),
            Err(SyncRuntimePolicyError::InvalidPolicyWindow)
        );
    }
}
