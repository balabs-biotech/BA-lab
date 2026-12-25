//! Application request envelope and handler contracts.

pub use cultureops_kernel::{
    ApplicationContext, ApplicationContextError, OrganizationId, RequestId, UserId,
};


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
