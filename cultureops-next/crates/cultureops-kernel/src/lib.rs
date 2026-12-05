//! Trusted application scope passed from an outer identity adapter.
//!
//! This value identifies the user, organization and request for auditing and
//! application routing. It is not an authorization grant: adapters and the
//! shared backend must still enforce access control and organization isolation.

use std::fmt;

/// Validation errors for a neutral, versioned reference crossing domain boundaries.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum VersionedReferenceError {
    InvalidIdentifier,
    InvalidVersion,
}

impl fmt::Display for VersionedReferenceError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidIdentifier => {
                formatter.write_str("reference identifier must not be blank")
            }
            Self::InvalidVersion => {
                formatter.write_str("reference contract version must be greater than zero")
            }
        }
    }
}

impl std::error::Error for VersionedReferenceError {}

/// Opaque reference value with an explicit contract version.
///
/// The kernel deliberately does not interpret the identifier or resolve its
/// target. The field name and owning domain contract supply that meaning;
/// resolution belongs to an application service or adapter.
#[derive(Clone, Debug, Eq, Hash, PartialEq)]
pub struct VersionedReference {
    value: String,
    contract_version: u16,
}

impl VersionedReference {
    pub const CURRENT_VERSION: u16 = 1;

    pub fn new(value: impl Into<String>) -> Result<Self, VersionedReferenceError> {
        Self::from_versioned(value, Self::CURRENT_VERSION)
    }

    pub fn from_versioned(
        value: impl Into<String>,
        contract_version: u16,
    ) -> Result<Self, VersionedReferenceError> {
        let value = value.into();
        if value.trim().is_empty() {
            return Err(VersionedReferenceError::InvalidIdentifier);
        }
        if contract_version == 0 {
            return Err(VersionedReferenceError::InvalidVersion);
        }
        Ok(Self {
            value,
            contract_version,
        })
    }

    pub fn as_str(&self) -> &str {
        &self.value
    }

    pub fn contract_version(&self) -> u16 {
        self.contract_version
    }
}

/// Errors raised while constructing application execution context.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ApplicationContextError {
    InvalidUserId,
    InvalidOrganizationId,
    InvalidRequestId,
}

macro_rules! context_id {
    ($name:ident, $error:ident) => {
        #[derive(Clone, Debug, Eq, Hash, PartialEq)]
        pub struct $name(String);

        impl $name {
            /// Parses an opaque external identifier, rejecting blank values.
            pub fn parse(value: impl Into<String>) -> Result<Self, ApplicationContextError> {
                let value = value.into();
                if value.trim().is_empty() {
                    return Err(ApplicationContextError::$error);
                }
                Ok(Self(value))
            }

            pub fn as_str(&self) -> &str {
                &self.0
            }
        }

        impl fmt::Display for $name {
            fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
                formatter.write_str(&self.0)
            }
        }
    };
}

context_id!(UserId, InvalidUserId);
context_id!(OrganizationId, InvalidOrganizationId);
context_id!(RequestId, InvalidRequestId);

/// Identity and correlation scope for one application request.
///
/// Construct this only from identity information verified by the outer
/// adapter. The presence of an organization ID does not prove membership or
/// grant permission to access that organization's records.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ApplicationContext {
    user_id: UserId,
    organization_id: OrganizationId,
    request_id: RequestId,
}

impl ApplicationContext {
    pub fn new(user_id: UserId, organization_id: OrganizationId, request_id: RequestId) -> Self {
        Self {
            user_id,
            organization_id,
            request_id,
        }
    }

    pub fn user_id(&self) -> &UserId {
        &self.user_id
    }

    pub fn organization_id(&self) -> &OrganizationId {
        &self.organization_id
    }

    pub fn request_id(&self) -> &RequestId {
        &self.request_id
    }
}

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
        assert_eq!(
            UserId::parse("  "),
            Err(ApplicationContextError::InvalidUserId)
        );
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

#[cfg(test)]
mod versioned_reference_tests {
    use super::*;

    #[test]
    fn versioned_reference_preserves_opaque_value_and_version() {
        let reference = VersionedReference::from_versioned("bio|culture:17", 3).unwrap();
        assert_eq!(reference.as_str(), "bio|culture:17");
        assert_eq!(reference.contract_version(), 3);
    }

    #[test]
    fn versioned_reference_rejects_blank_values() {
        assert_eq!(
            VersionedReference::from_versioned("  ", 1),
            Err(VersionedReferenceError::InvalidIdentifier)
        );
    }

    #[test]
    fn versioned_reference_rejects_zero_contract_version() {
        assert_eq!(
            VersionedReference::from_versioned("culture-17", 0),
            Err(VersionedReferenceError::InvalidVersion)
        );
    }

    #[test]
    fn versioned_reference_defaults_to_current_contract_version() {
        let reference = VersionedReference::new("culture-17").unwrap();
        assert_eq!(
            reference.contract_version(),
            VersionedReference::CURRENT_VERSION
        );
    }
}
