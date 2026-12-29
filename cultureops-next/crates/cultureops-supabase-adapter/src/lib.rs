//! Infrastructure adapters for existing Supabase Edge Functions.

mod environmental_observation_reader;
mod mycology_cultivation_rpc;
mod nasa_power_edge_function;
mod nasa_power_gateway;
mod session_authentication;

#[cfg(target_arch = "wasm32")]
mod fetch_transport;

#[cfg(target_arch = "wasm32")]
pub use fetch_transport::FetchSupabaseRpcTransport;

pub use nasa_power_edge_function::{
    NasaPowerEdgeFunctionClient, NasaPowerEdgeFunctionError, NasaPowerRefreshReceipt,
    SupabaseEdgeFunctionTransport,
};

#[cfg(not(target_arch = "wasm32"))]
pub use nasa_power_edge_function::UreqSupabaseEdgeFunctionTransport;

pub use session_authentication::{
    SupabaseAsyncSessionAuthenticationAdapter, SupabaseAuthenticatedSession,
    SupabaseSessionAuthenticationAdapter, SupabaseSessionAuthenticationError,
};

pub use nasa_power_gateway::{
    SupabaseNasaPowerEnvironmentalContextGateway, SupabaseNasaPowerGatewayError,
};

pub use environmental_observation_reader::{
    SupabaseEnvironmentalObservationReader, SupabaseEnvironmentalObservationRow,
    SupabaseEnvironmentalReadError,
};

/// Injectable authenticated PostgREST RPC boundary.
/// Native callers use the bounded-timeout ureq adapter from a background
/// executor. Browser callers use FetchSupabaseRpcTransport and the browser
/// Fetch API; both preserve the same request and response contract.
#[allow(async_fn_in_trait)]
pub trait SupabaseRpcTransport {
    type Error: std::fmt::Display;

    async fn post_json(
        &self,
        url: &str,
        publishable_key: &str,
        access_token: &str,
        body: &str,
    ) -> Result<(u16, String), Self::Error>;
}

/// Browser-compatible asynchronous authenticated PostgREST GET boundary.
#[allow(async_fn_in_trait)]
pub trait SupabaseAsyncRestTransport {
    type Error: std::fmt::Display;

    async fn get_json(
        &self,
        url: &str,
        publishable_key: &str,
        access_token: &str,
    ) -> Result<(u16, String), Self::Error>;
}

/// Injectable authenticated PostgREST GET boundary.
pub trait SupabaseRestTransport {
    type Error: std::fmt::Display;

    fn get_json(
        &self,
        url: &str,
        publishable_key: &str,
        access_token: &str,
    ) -> Result<(u16, String), Self::Error>;
}

pub(crate) fn is_valid_project_url(project_url: &str) -> bool {
    let Some((scheme, remainder)) = project_url.split_once("://") else {
        return false;
    };
    let authority = remainder.split('/').next().unwrap_or_default();
    if authority.is_empty()
        || authority.contains('@')
        || authority.contains('?')
        || authority.contains('#')
    {
        return false;
    }
    let Some((host, port)) = authority.split_once(':') else {
        return (scheme == "https" && valid_project_host(authority))
            || (scheme == "http" && (authority == "localhost" || authority == "127.0.0.1"));
    };
    if !valid_project_host(host) || port.is_empty() || port.parse::<u16>().is_err() {
        return false;
    }
    scheme == "https" || (scheme == "http" && (host == "localhost" || host == "127.0.0.1"))
}

fn valid_project_host(host: &str) -> bool {
    !host.is_empty()
        && host
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || byte == b'.' || byte == b'-')
}

pub use mycology_cultivation_rpc::{
    prepare_mycology_cultivation_envelope, run_one_mycology_cultivation_sync_worker,
    MycologyCultivationEnvelopePreparationError, MycologyCultivationRpcError,
    MycologyCultivationRpcTransport, MycologyCultivationWorkerError,
};

#[cfg(not(target_arch = "wasm32"))]
pub use mycology_cultivation_rpc::UreqSupabaseRpcTransport;

#[cfg(test)]
mod project_url_tests {
    use super::is_valid_project_url;

    #[test]
    fn accepts_https_and_explicit_local_development_hosts() {
        assert!(is_valid_project_url("https://project.supabase.co"));
        assert!(is_valid_project_url("https://project.supabase.co:8443"));
        assert!(is_valid_project_url("http://localhost"));
        assert!(is_valid_project_url("http://127.0.0.1"));
        assert!(is_valid_project_url("http://localhost:54321"));
        assert!(is_valid_project_url("http://127.0.0.1:54321"));
    }

    #[test]
    fn rejects_lookalike_local_hosts_and_malformed_authorities() {
        assert!(!is_valid_project_url(
            "http://localhost.attacker.example:54321"
        ));
        assert!(!is_valid_project_url("http://127.0.0.1.attacker.example"));
        assert!(!is_valid_project_url("https://"));
        assert!(!is_valid_project_url("https://user@project.supabase.co"));
        assert!(!is_valid_project_url("http://remote.example"));
    }
}
