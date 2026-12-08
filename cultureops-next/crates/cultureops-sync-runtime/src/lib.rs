//! Platform-independent synchronization runtime policy.
//!
//! This crate owns runtime orchestration policy; platform schedulers and
//! transports are supplied by Android/Web adapters.

/// Bounds a delivery lease against its request deadline and safety margin.
///
/// A lease must outlive the request timeout plus the configured margin. The
/// maximum prevents a runtime configuration from accidentally reserving an
/// outbox row for an unbounded period.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct SyncRuntimePolicy {
    maximum_lease_seconds: i64,
    request_timeout_seconds: i64,
    safety_margin_seconds: i64,
}

impl SyncRuntimePolicy {
    /// Creates a policy with a positive maximum lease and request timeout.
    ///
    /// The safety margin may be zero, but cannot be negative. The sum of the
    /// request timeout and safety margin must fit strictly inside the maximum
    /// lease window.
    pub fn new(
        maximum_lease_seconds: i64,
        request_timeout_seconds: i64,
        safety_margin_seconds: i64,
    ) -> Result<Self, SyncRuntimePolicyError> {
        if maximum_lease_seconds <= 0 {
            return Err(SyncRuntimePolicyError::InvalidMaximumLease);
        }
        if request_timeout_seconds <= 0 {
            return Err(SyncRuntimePolicyError::InvalidRequestTimeout);
        }
        if safety_margin_seconds < 0 {
            return Err(SyncRuntimePolicyError::InvalidSafetyMargin);
        }

        let required_window = request_timeout_seconds
            .checked_add(safety_margin_seconds)
            .ok_or(SyncRuntimePolicyError::PolicyWindowOverflow)?;
        if required_window >= maximum_lease_seconds {
            return Err(SyncRuntimePolicyError::InvalidPolicyWindow);
        }

        Ok(Self {
            maximum_lease_seconds,
            request_timeout_seconds,
            safety_margin_seconds,
        })
    }

    /// Checks whether one selected lease duration can safely contain a request.
    pub fn validate_lease_duration(
        &self,
        lease_duration_seconds: i64,
    ) -> Result<(), SyncRuntimePolicyError> {
        if lease_duration_seconds <= 0 {
            return Err(SyncRuntimePolicyError::InvalidLeaseDuration);
        }
        if lease_duration_seconds > self.maximum_lease_seconds {
            return Err(SyncRuntimePolicyError::LeaseExceedsMaximum);
        }

        let required_window = self
            .request_timeout_seconds
            .checked_add(self.safety_margin_seconds)
            .ok_or(SyncRuntimePolicyError::PolicyWindowOverflow)?;
        if required_window >= lease_duration_seconds {
            return Err(SyncRuntimePolicyError::InsufficientLeaseWindow);
        }

        Ok(())
    }

    pub fn maximum_lease_seconds(&self) -> i64 {
        self.maximum_lease_seconds
    }

    pub fn request_timeout_seconds(&self) -> i64 {
        self.request_timeout_seconds
    }

    pub fn safety_margin_seconds(&self) -> i64 {
        self.safety_margin_seconds
    }
}

/// Configuration or validation error for a synchronization lease policy.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum SyncRuntimePolicyError {
    InvalidMaximumLease,
    InvalidRequestTimeout,
    InvalidSafetyMargin,
    InvalidPolicyWindow,
    PolicyWindowOverflow,
    InvalidLeaseDuration,
    LeaseExceedsMaximum,
    InsufficientLeaseWindow,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builds_a_core_lease_only_after_runtime_window_validation() {
        use cultureops_core::{SyncDeliveryOwnerToken, SyncOperationId};

        let policy = SyncRuntimePolicy::new(120, 60, 10).unwrap();
        let lease = policy
            .create_delivery_lease(
                SyncOperationId::parse("runtime-op-1").unwrap(),
                SyncDeliveryOwnerToken::parse("owner-token-1").unwrap(),
                100,
                90,
            )
            .unwrap();

        assert_eq!(lease.expires_at(), 190);
        assert!(lease.is_live_at(189));
        assert!(!lease.is_live_at(190));
    }

    #[test]
    fn rejects_invalid_clock_values_when_building_a_core_lease() {
        use cultureops_core::{SyncDeliveryLeaseError, SyncDeliveryOwnerToken, SyncOperationId};

        let policy = SyncRuntimePolicy::new(120, 60, 10).unwrap();
        let result = policy.create_delivery_lease(
            SyncOperationId::parse("runtime-op-2").unwrap(),
            SyncDeliveryOwnerToken::parse("owner-token-2").unwrap(),
            -1,
            90,
        );

        assert_eq!(
            result,
            Err(SyncRuntimeLeaseError::Lease(
                SyncDeliveryLeaseError::InvalidExpiration
            ))
        );
    }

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
        assert_eq!(
            policy.validate_lease_duration(-1),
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

    #[test]
    fn rejects_request_window_arithmetic_overflow() {
        assert_eq!(
            SyncRuntimePolicy::new(i64::MAX, i64::MAX, 1),
            Err(SyncRuntimePolicyError::PolicyWindowOverflow)
        );
    }
}
