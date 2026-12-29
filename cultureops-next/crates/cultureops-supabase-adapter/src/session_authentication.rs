//! Supabase Auth + membership adapter for the shared session boundary.
//!
//! The adapter validates the opaque access token against Supabase Auth, then
//! resolves organization scope through the caller's RLS-protected
//! organization_members rows. A caller-supplied organization is never trusted.
//! Until the product supports an explicit verified organization selector,
//! multiple memberships fail closed rather than silently choosing one.

use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

use cultureops_core::{
    ApplicationContext, OrganizationId, RequestId, SessionAuthenticationPort, SessionCredential,
    UserId,
};
use serde_json::Value;

use crate::SupabaseRestTransport;

static REQUEST_SEQUENCE: AtomicU64 = AtomicU64::new(1);

/// Fail-closed errors while validating a Supabase user session and its organization scope.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum SupabaseSessionAuthenticationError {
    InvalidConfiguration,
    MissingCredential,
    Transport(String),
    InvalidSession,
    Forbidden,
    UnexpectedStatus(u16),
    InvalidAuthResponse,
    NoOrganizationMembership,
    AmbiguousOrganizationMembership,
    InvalidMembershipResponse,
}

impl std::fmt::Display for SupabaseSessionAuthenticationError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::InvalidConfiguration => formatter.write_str("invalid Supabase project URL or publishable key"),
            Self::MissingCredential => formatter.write_str("a Supabase access token is required"),
            Self::Transport(error) => write!(formatter, "Supabase authentication transport failed: {error}"),
            Self::InvalidSession => formatter.write_str("Supabase rejected or expired the user session"),
            Self::Forbidden => formatter.write_str("the authenticated user cannot resolve organization membership"),
            Self::UnexpectedStatus(status) => write!(formatter, "unexpected Supabase authentication status: {status}"),
            Self::InvalidAuthResponse => formatter.write_str("Supabase Auth returned an invalid user response"),
            Self::NoOrganizationMembership => formatter.write_str("the authenticated user has no organization membership"),
            Self::AmbiguousOrganizationMembership => formatter.write_str("the authenticated user belongs to multiple organizations; an explicit organization selector is required"),
            Self::InvalidMembershipResponse => formatter.write_str("Supabase returned invalid organization membership data"),
        }
    }
}

impl std::error::Error for SupabaseSessionAuthenticationError {}

/// Validates sessions with Supabase Auth and derives a single organization from RLS-protected membership rows.
pub struct SupabaseSessionAuthenticationAdapter<T> {
    transport: T,
    project_url: String,
    publishable_key: String,
}

/// Non-blocking session validation for browser Fetch transports.
pub struct SupabaseAsyncSessionAuthenticationAdapter<T> {
    transport: T,
    project_url: String,
    publishable_key: String,
}

impl<T: crate::SupabaseAsyncRestTransport> SupabaseAsyncSessionAuthenticationAdapter<T> {
    pub fn new(
        transport: T,
        project_url: impl Into<String>,
        publishable_key: impl Into<String>,
    ) -> Result<Self, SupabaseSessionAuthenticationError> {
        let project_url = project_url.into().trim_end_matches('/').to_owned();
        let publishable_key = publishable_key.into();
        if !crate::is_valid_project_url(&project_url) || publishable_key.trim().is_empty() {
            return Err(SupabaseSessionAuthenticationError::InvalidConfiguration);
        }
        Ok(Self {
            transport,
            project_url,
            publishable_key,
        })
    }

    async fn get(
        &self,
        url: &str,
        token: &str,
    ) -> Result<(u16, String), SupabaseSessionAuthenticationError> {
        self.transport
            .get_json(url, &self.publishable_key, token)
            .await
            .map_err(|error| SupabaseSessionAuthenticationError::Transport(error.to_string()))
    }

    /// Returns a session only after Supabase Auth and the caller's RLS membership
    /// query have both validated. No caller-provided organization is trusted.
    pub async fn authenticate_session(
        &self,
        credential: &SessionCredential,
    ) -> Result<SupabaseAuthenticatedSession, SupabaseSessionAuthenticationError> {
        let token = credential.expose_to_authenticator();
        if token.trim().is_empty() {
            return Err(SupabaseSessionAuthenticationError::MissingCredential);
        }

        let (status, body) = self
            .get(&format!("{}/auth/v1/user", self.project_url), token)
            .await?;
        match status {
            200 => {}
            401 => return Err(SupabaseSessionAuthenticationError::InvalidSession),
            403 => return Err(SupabaseSessionAuthenticationError::Forbidden),
            other => return Err(SupabaseSessionAuthenticationError::UnexpectedStatus(other)),
        }
        let user: Value = serde_json::from_str(&body)
            .map_err(|_| SupabaseSessionAuthenticationError::InvalidAuthResponse)?;
        let user_id = user
            .get("id")
            .and_then(Value::as_str)
            .filter(|value| is_uuid(value))
            .ok_or(SupabaseSessionAuthenticationError::InvalidAuthResponse)?;

        let membership_url = format!(
            "{}/rest/v1/organization_members?select=organization_id&user_id=eq.{}&order=created_at.asc&limit=2",
            self.project_url, user_id
        );
        let (status, body) = self.get(&membership_url, token).await?;
        match status {
            200 => {}
            401 => return Err(SupabaseSessionAuthenticationError::InvalidSession),
            403 => return Err(SupabaseSessionAuthenticationError::Forbidden),
            other => return Err(SupabaseSessionAuthenticationError::UnexpectedStatus(other)),
        }
        let memberships: Value = serde_json::from_str(&body)
            .map_err(|_| SupabaseSessionAuthenticationError::InvalidMembershipResponse)?;
        let rows = memberships
            .as_array()
            .ok_or(SupabaseSessionAuthenticationError::InvalidMembershipResponse)?;
        let organization_id = match rows.as_slice() {
            [] => return Err(SupabaseSessionAuthenticationError::NoOrganizationMembership),
            [row] => row
                .get("organization_id")
                .and_then(Value::as_str)
                .filter(|value| is_uuid(value))
                .ok_or(SupabaseSessionAuthenticationError::InvalidMembershipResponse)?,
            _ => return Err(SupabaseSessionAuthenticationError::AmbiguousOrganizationMembership),
        };

        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos();
        let sequence = REQUEST_SEQUENCE.fetch_add(1, Ordering::Relaxed);
        let request_id = format!("supabase-{now}-{sequence}");
        let context = ApplicationContext::new(
            UserId::parse(user_id.to_owned())
                .map_err(|_| SupabaseSessionAuthenticationError::InvalidAuthResponse)?,
            OrganizationId::parse(organization_id.to_owned())
                .map_err(|_| SupabaseSessionAuthenticationError::InvalidMembershipResponse)?,
            RequestId::parse(request_id).expect("generated request identifier is non-empty"),
        );
        Ok(SupabaseAuthenticatedSession {
            context,
            access_token: token.to_owned(),
        })
    }
}

/// A session whose access token and application scope were validated together
/// by Supabase Auth and the RLS-protected membership lookup.
#[derive(Clone)]
pub struct SupabaseAuthenticatedSession {
    context: ApplicationContext,
    access_token: String,
}

impl std::fmt::Debug for SupabaseAuthenticatedSession {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("SupabaseAuthenticatedSession")
            .field("context", &self.context)
            .field("access_token", &"[REDACTED]")
            .finish()
    }
}

impl SupabaseAuthenticatedSession {
    pub fn context(&self) -> &ApplicationContext {
        &self.context
    }

    pub(crate) fn access_token(&self) -> &str {
        &self.access_token
    }

    #[cfg(test)]
    pub(crate) fn from_verified_parts_for_test(
        context: ApplicationContext,
        access_token: impl Into<String>,
    ) -> Self {
        Self {
            context,
            access_token: access_token.into(),
        }
    }
}

impl<T: SupabaseRestTransport> SupabaseSessionAuthenticationAdapter<T> {
    /// Returns a transport-ready session only after verifying this exact token
    /// and deriving its user/organization context from Supabase.
    pub fn authenticate_session(
        &self,
        credential: &cultureops_core::SessionCredential,
    ) -> Result<SupabaseAuthenticatedSession, SupabaseSessionAuthenticationError> {
        let context = <Self as SessionAuthenticationPort>::authenticate(self, credential)?;
        Ok(SupabaseAuthenticatedSession {
            context,
            access_token: credential.expose_to_authenticator().to_owned(),
        })
    }

    pub fn new(
        transport: T,
        project_url: impl Into<String>,
        publishable_key: impl Into<String>,
    ) -> Result<Self, SupabaseSessionAuthenticationError> {
        let project_url = project_url.into().trim_end_matches('/').to_owned();
        let publishable_key = publishable_key.into();
        if !crate::is_valid_project_url(&project_url) || publishable_key.trim().is_empty() {
            return Err(SupabaseSessionAuthenticationError::InvalidConfiguration);
        }
        Ok(Self {
            transport,
            project_url,
            publishable_key,
        })
    }

    fn get(
        &self,
        url: &str,
        token: &str,
    ) -> Result<(u16, String), SupabaseSessionAuthenticationError> {
        self.transport
            .get_json(url, &self.publishable_key, token)
            .map_err(|error| SupabaseSessionAuthenticationError::Transport(error.to_string()))
    }
}

impl<T: SupabaseRestTransport> SessionAuthenticationPort
    for SupabaseSessionAuthenticationAdapter<T>
{
    type Error = SupabaseSessionAuthenticationError;

    fn authenticate(
        &self,
        credential: &SessionCredential,
    ) -> Result<ApplicationContext, Self::Error> {
        let token = credential.expose_to_authenticator();
        if token.trim().is_empty() {
            return Err(SupabaseSessionAuthenticationError::MissingCredential);
        }

        // Supabase Auth validates the bearer token and returns the authenticated user.
        let (status, body) = self.get(&format!("{}/auth/v1/user", self.project_url), token)?;
        match status {
            200 => {}
            401 => return Err(SupabaseSessionAuthenticationError::InvalidSession),
            403 => return Err(SupabaseSessionAuthenticationError::Forbidden),
            other => return Err(SupabaseSessionAuthenticationError::UnexpectedStatus(other)),
        }
        let user: Value = serde_json::from_str(&body)
            .map_err(|_| SupabaseSessionAuthenticationError::InvalidAuthResponse)?;
        let user_id = user
            .get("id")
            .and_then(Value::as_str)
            .filter(|value| is_uuid(value))
            .ok_or(SupabaseSessionAuthenticationError::InvalidAuthResponse)?;

        // The same user token is used for membership lookup; Postgres RLS is authoritative.
        let membership_url = format!(
            "{}/rest/v1/organization_members?select=organization_id&user_id=eq.{}&order=created_at.asc&limit=2",
            self.project_url, user_id
        );
        let (status, body) = self.get(&membership_url, token)?;
        match status {
            200 => {}
            401 => return Err(SupabaseSessionAuthenticationError::InvalidSession),
            403 => return Err(SupabaseSessionAuthenticationError::Forbidden),
            other => return Err(SupabaseSessionAuthenticationError::UnexpectedStatus(other)),
        }
        let memberships: Value = serde_json::from_str(&body)
            .map_err(|_| SupabaseSessionAuthenticationError::InvalidMembershipResponse)?;
        let rows = memberships
            .as_array()
            .ok_or(SupabaseSessionAuthenticationError::InvalidMembershipResponse)?;
        let organization_id = match rows.as_slice() {
            [] => return Err(SupabaseSessionAuthenticationError::NoOrganizationMembership),
            [row] => row
                .get("organization_id")
                .and_then(Value::as_str)
                .filter(|value| is_uuid(value))
                .ok_or(SupabaseSessionAuthenticationError::InvalidMembershipResponse)?,
            _ => return Err(SupabaseSessionAuthenticationError::AmbiguousOrganizationMembership),
        };

        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos();
        let sequence = REQUEST_SEQUENCE.fetch_add(1, Ordering::Relaxed);
        let request_id = format!("supabase-{now}-{sequence}");
        Ok(ApplicationContext::new(
            UserId::parse(user_id.to_owned())
                .map_err(|_| SupabaseSessionAuthenticationError::InvalidAuthResponse)?,
            OrganizationId::parse(organization_id.to_owned())
                .map_err(|_| SupabaseSessionAuthenticationError::InvalidMembershipResponse)?,
            RequestId::parse(request_id).expect("generated request identifier is non-empty"),
        ))
    }
}

fn is_uuid(value: &str) -> bool {
    value.len() == 36
        && value.bytes().enumerate().all(|(index, byte)| {
            if matches!(index, 8 | 13 | 18 | 23) {
                byte == b'-'
            } else {
                byte.is_ascii_hexdigit()
            }
        })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;
    use std::collections::VecDeque;

    struct FakeTransport {
        responses: RefCell<VecDeque<(u16, String)>>,
        requests: RefCell<Vec<(String, String, String)>>,
    }

    impl FakeTransport {
        fn new(responses: Vec<(u16, String)>) -> Self {
            Self {
                responses: RefCell::new(responses.into()),
                requests: RefCell::new(Vec::new()),
            }
        }
    }

    impl SupabaseRestTransport for FakeTransport {
        type Error = &'static str;

        fn get_json(
            &self,
            url: &str,
            key: &str,
            token: &str,
        ) -> Result<(u16, String), Self::Error> {
            self.requests
                .borrow_mut()
                .push((url.to_owned(), key.to_owned(), token.to_owned()));
            self.responses
                .borrow_mut()
                .pop_front()
                .ok_or("unexpected request")
        }
    }

    const USER: &str = "123e4567-e89b-12d3-a456-426614174000";
    const ORG: &str = "123e4567-e89b-12d3-a456-426614174001";

    struct FakeAsyncTransport {
        responses: RefCell<VecDeque<(u16, String)>>,
        requests: RefCell<Vec<(String, String, String)>>,
    }

    impl FakeAsyncTransport {
        fn new(responses: Vec<(u16, String)>) -> Self {
            Self {
                responses: RefCell::new(responses.into()),
                requests: RefCell::new(Vec::new()),
            }
        }
    }

    impl crate::SupabaseAsyncRestTransport for FakeAsyncTransport {
        type Error = &'static str;

        async fn get_json(
            &self,
            url: &str,
            key: &str,
            token: &str,
        ) -> Result<(u16, String), Self::Error> {
            self.requests
                .borrow_mut()
                .push((url.to_owned(), key.to_owned(), token.to_owned()));
            self.responses
                .borrow_mut()
                .pop_front()
                .ok_or("unexpected request")
        }
    }

    fn block_on_ready<F: std::future::Future>(future: F) -> F::Output {
        use std::task::{Context, Poll, Waker};
        let waker = Waker::noop();
        let mut context = Context::from_waker(waker);
        let mut future = std::pin::pin!(future);
        match future.as_mut().poll(&mut context) {
            Poll::Ready(output) => output,
            Poll::Pending => panic!("fake transport unexpectedly yielded"),
        }
    }

    #[test]
    fn async_browser_authentication_derives_scope_before_returning_session() {
        let transport = FakeAsyncTransport::new(vec![
            (200, format!(r#"{{"id":"{USER}"}}"#)),
            (200, format!(r#"[{{"organization_id":"{ORG}"}}]"#)),
        ]);
        let adapter = SupabaseAsyncSessionAuthenticationAdapter::new(
            transport,
            "https://project.supabase.co",
            "publishable-key",
        )
        .unwrap();

        let session = block_on_ready(
            adapter.authenticate_session(&SessionCredential::new("browser-user-token")),
        )
        .unwrap();
        assert_eq!(session.context().user_id().as_str(), USER);
        assert_eq!(session.context().organization_id().as_str(), ORG);
        assert_eq!(session.access_token(), "browser-user-token");
        let requests = adapter.transport.requests.borrow();
        assert_eq!(requests.len(), 2);
        assert_eq!(requests[0].0, "https://project.supabase.co/auth/v1/user");
        assert!(requests[1].0.contains(&format!("user_id=eq.{USER}")));
        assert!(requests
            .iter()
            .all(|(_, key, token)| { key == "publishable-key" && token == "browser-user-token" }));
    }

    #[test]
    fn async_browser_authentication_fails_closed_for_missing_or_ambiguous_membership() {
        let no_membership = FakeAsyncTransport::new(vec![
            (200, format!(r#"{{"id":"{USER}"}}"#)),
            (200, "[]".to_owned()),
        ]);
        let adapter = SupabaseAsyncSessionAuthenticationAdapter::new(
            no_membership,
            "https://project.supabase.co",
            "publishable-key",
        )
        .unwrap();
        assert_eq!(
            block_on_ready(
                adapter.authenticate_session(&SessionCredential::new("browser-user-token")),
            )
            .unwrap_err(),
            SupabaseSessionAuthenticationError::NoOrganizationMembership,
        );

        let ambiguous_membership = FakeAsyncTransport::new(vec![
            (200, format!(r#"{{"id":"{USER}"}}"#)),
            (
                200,
                format!(
                    r#"[{{"organization_id":"{ORG}"}},{{"organization_id":"123e4567-e89b-12d3-a456-426614174002"}}]"#
                ),
            ),
        ]);
        let adapter = SupabaseAsyncSessionAuthenticationAdapter::new(
            ambiguous_membership,
            "https://project.supabase.co",
            "publishable-key",
        )
        .unwrap();
        assert_eq!(
            block_on_ready(
                adapter.authenticate_session(&SessionCredential::new("browser-user-token")),
            )
            .unwrap_err(),
            SupabaseSessionAuthenticationError::AmbiguousOrganizationMembership,
        );
    }

    #[test]
    fn async_browser_authentication_rejects_invalid_session_before_membership_lookup() {
        let transport = FakeAsyncTransport::new(vec![(401, "{}".to_owned())]);
        let adapter = SupabaseAsyncSessionAuthenticationAdapter::new(
            transport,
            "https://project.supabase.co",
            "publishable-key",
        )
        .unwrap();
        assert_eq!(
            block_on_ready(
                adapter.authenticate_session(&SessionCredential::new("expired-browser-token")),
            )
            .unwrap_err(),
            SupabaseSessionAuthenticationError::InvalidSession,
        );
        assert_eq!(adapter.transport.requests.borrow().len(), 1);
    }

    #[test]
    fn derives_user_and_single_organization_from_verified_auth_and_rls_membership() {
        let transport = FakeTransport::new(vec![
            (200, format!(r#"{{"id":"{USER}"}}"#)),
            (200, format!(r#"[{{"organization_id":"{ORG}"}}]"#)),
        ]);
        let adapter = SupabaseSessionAuthenticationAdapter::new(
            transport,
            "https://project.supabase.co",
            "publishable-key",
        )
        .unwrap();

        let context = adapter
            .authenticate(&SessionCredential::new("opaque-user-token"))
            .unwrap();
        assert_eq!(context.user_id().as_str(), USER);
        assert_eq!(context.organization_id().as_str(), ORG);

        let requests = adapter.transport.requests.borrow();
        assert_eq!(requests.len(), 2);
        assert_eq!(requests[0].0, "https://project.supabase.co/auth/v1/user");
        assert_eq!(
            requests[1].0,
            format!(
                "https://project.supabase.co/rest/v1/organization_members?select=organization_id&user_id=eq.{USER}&order=created_at.asc&limit=2"
            )
        );
        for (_, key, token) in requests.iter() {
            assert_eq!(key, "publishable-key");
            assert_eq!(token, "opaque-user-token");
        }
    }

    #[test]
    fn authenticated_session_binds_the_verified_context_to_the_same_access_token() {
        let transport = FakeTransport::new(vec![
            (200, format!(r#"{{"id":"{USER}"}}"#)),
            (200, format!(r#"[{{"organization_id":"{ORG}"}}]"#)),
        ]);
        let adapter = SupabaseSessionAuthenticationAdapter::new(
            transport,
            "https://project.supabase.co",
            "publishable-key",
        )
        .unwrap();

        let session = adapter
            .authenticate_session(&SessionCredential::new("verified-user-token"))
            .unwrap();
        assert_eq!(session.context().user_id().as_str(), USER);
        assert_eq!(session.context().organization_id().as_str(), ORG);
        assert_eq!(session.access_token(), "verified-user-token");
        let debug = format!("{session:?}");
        assert!(debug.contains("[REDACTED]"));
        assert!(!debug.contains("verified-user-token"));
    }

    #[test]
    fn invalid_session_stops_before_membership_lookup() {
        let transport =
            FakeTransport::new(vec![(401, r#"{"message":"invalid token"}"#.to_owned())]);
        let adapter = SupabaseSessionAuthenticationAdapter::new(
            transport,
            "https://project.supabase.co",
            "publishable-key",
        )
        .unwrap();

        assert_eq!(
            adapter.authenticate(&SessionCredential::new("expired-token")),
            Err(SupabaseSessionAuthenticationError::InvalidSession),
        );
        assert_eq!(adapter.transport.requests.borrow().len(), 1);
    }

    #[test]
    fn missing_or_ambiguous_membership_fails_closed() {
        for (body, expected) in [
            (
                "[]",
                SupabaseSessionAuthenticationError::NoOrganizationMembership,
            ),
            (
                r#"[{"organization_id":"123e4567-e89b-12d3-a456-426614174001"},{"organization_id":"123e4567-e89b-12d3-a456-426614174002"}]"#,
                SupabaseSessionAuthenticationError::AmbiguousOrganizationMembership,
            ),
        ] {
            let transport = FakeTransport::new(vec![
                (200, format!(r#"{{"id":"{USER}"}}"#)),
                (200, body.to_owned()),
            ]);
            let adapter = SupabaseSessionAuthenticationAdapter::new(
                transport,
                "https://project.supabase.co",
                "publishable-key",
            )
            .unwrap();
            assert_eq!(
                adapter.authenticate(&SessionCredential::new("valid-token")),
                Err(expected)
            );
        }
    }

    #[test]
    fn empty_credential_is_rejected_without_network_access() {
        let transport = FakeTransport::new(vec![]);
        let adapter = SupabaseSessionAuthenticationAdapter::new(
            transport,
            "https://project.supabase.co",
            "publishable-key",
        )
        .unwrap();
        assert_eq!(
            adapter.authenticate(&SessionCredential::new("")),
            Err(SupabaseSessionAuthenticationError::MissingCredential),
        );
        assert!(adapter.transport.requests.borrow().is_empty());
    }

    #[test]
    fn rejects_non_uuid_identity_values_from_auth_or_membership_payloads() {
        assert!(!is_uuid("user-1"));
        assert!(!is_uuid("123e4567-e89b-12d3-a456-42661417400z"));
        assert!(is_uuid(USER));
    }
}
