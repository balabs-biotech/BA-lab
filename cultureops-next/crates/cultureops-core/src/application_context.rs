//! Trusted application scope passed from an outer identity adapter.
//!
//! This value identifies the user, organization and request for auditing and
//! application routing. It is not an authorization grant: adapters and the
//! shared backend must still enforce access control and organization isolation.

use std::fmt;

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
            RequestId::parse("\\t"),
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
mod request_tests {
    use super::*;

    #[test]
    fn application_request_keeps_context_attached_to_command() {
        let context = ApplicationContext::new(
            UserId::parse("user-1").unwrap(),
            OrganizationId::parse("org-1").unwrap(),
            RequestId::parse("req-1").unwrap(),
        );
        let request = ApplicationRequest::new(context, "CreateProductionRun");

        assert_eq!(request.context().request_id().as_str(), "req-1");
        assert_eq!(request.command(), &"CreateProductionRun");
    }

    #[test]
    fn application_request_can_be_split_without_losing_context_or_command() {
        let context = ApplicationContext::new(
            UserId::parse("user-2").unwrap(),
            OrganizationId::parse("org-2").unwrap(),
            RequestId::parse("req-2").unwrap(),
        );
        let request = ApplicationRequest::new(context, 42_u32);
        let (context, command) = request.into_parts();

        assert_eq!(context.user_id().as_str(), "user-2");
        assert_eq!(command, 42);
    }

    struct EchoHandler;

    impl ApplicationHandler<&'static str> for EchoHandler {
        type Output = String;
        type Error = &'static str;

        fn handle(
            &self,
            request: ApplicationRequest<&'static str>,
        ) -> Result<Self::Output, Self::Error> {
            if request.command().is_empty() {
                return Err("empty command");
            }
            Ok(format!(
                "{}:{}",
                request.context().request_id(),
                request.command()
            ))
        }
    }

    #[test]
    fn application_handler_receives_context_and_returns_typed_result() {
        let context = ApplicationContext::new(
            UserId::parse("user-3").unwrap(),
            OrganizationId::parse("org-3").unwrap(),
            RequestId::parse("req-3").unwrap(),
        );
        let request = ApplicationRequest::new(context, "StartProduction");

        assert_eq!(
            EchoHandler.handle(request),
            Ok("req-3:StartProduction".to_owned())
        );
    }

    #[test]
    fn application_handler_preserves_typed_failures() {
        let context = ApplicationContext::new(
            UserId::parse("user-4").unwrap(),
            OrganizationId::parse("org-4").unwrap(),
            RequestId::parse("req-4").unwrap(),
        );
        let request = ApplicationRequest::new(context, "");

        assert_eq!(EchoHandler.handle(request), Err("empty command"));
    }
}

/// A command or query paired with the verified context of the request that
/// submitted it. This envelope is transport-neutral and performs no I/O.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ApplicationRequest<C> {
    context: ApplicationContext,
    command: C,
}

impl<C> ApplicationRequest<C> {
    pub fn new(context: ApplicationContext, command: C) -> Self {
        Self { context, command }
    }

    pub fn context(&self) -> &ApplicationContext {
        &self.context
    }

    pub fn command(&self) -> &C {
        &self.command
    }

    pub fn into_parts(self) -> (ApplicationContext, C) {
        (self.context, self.command)
    }
}

/// Synchronous, transport-neutral contract for handling one application command
/// or query. Implementations own domain orchestration; adapters own I/O.
pub trait ApplicationHandler<C> {
    type Output;
    type Error;

    fn handle(&self, request: ApplicationRequest<C>) -> Result<Self::Output, Self::Error>;
}
