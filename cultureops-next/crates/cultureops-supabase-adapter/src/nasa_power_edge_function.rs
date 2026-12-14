//! Authenticated adapter for the existing NASA POWER Supabase Edge Function.
//!
//! This adapter requests a bounded server-side refresh. It never calls NASA
//! directly and never embeds a service-role credential in the client.

use cultureops_green_tech::EnvironmentalContextQuery;
use serde_json::{json, Value};
use std::fmt;

const FUNCTION_NAME: &str = "nasa-power-agroclimate";
const SECONDS_PER_DAY: i64 = 86_400;
const MAX_DAYS: i64 = 366;

/// Injectable POST boundary so native, Android and browser hosts can provide
/// their own HTTP execution model without changing the application contract.
pub trait SupabaseEdgeFunctionTransport {
    type Error: fmt::Display;

    fn post_json(
        &self,
        url: &str,
        publishable_key: &str,
        access_token: &str,
        body: &str,
    ) -> Result<(u16, String), Self::Error>;
}

/// Summary returned by the existing server-side NASA POWER import function.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct NasaPowerRefreshReceipt {
    cached: bool,
    records: Option<usize>,
    variables_checked: Option<usize>,
    variables: Vec<String>,
}

impl NasaPowerRefreshReceipt {
    pub fn cached(&self) -> bool {
        self.cached
    }
    pub fn records(&self) -> Option<usize> {
        self.records
    }
    pub fn variables_checked(&self) -> Option<usize> {
        self.variables_checked
    }
    pub fn variables(&self) -> &[String] {
        &self.variables
    }
}

/// Failure stages for an authenticated Edge Function refresh.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum NasaPowerEdgeFunctionError {
    InvalidConfiguration,
    MissingAccessToken,
    NoCompleteUtcDays,
    DateRangeExceedsLimit,
    Transport(String),
    Unauthorized,
    Forbidden,
    LocationUnavailable,
    InvalidRequest(String),
    ProviderUnavailable(String),
    UnexpectedStatus(u16),
    InvalidResponse,
}

impl fmt::Display for NasaPowerEdgeFunctionError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidConfiguration => {
                f.write_str("invalid Supabase project URL or publishable key")
            }
            Self::MissingAccessToken => {
                f.write_str("authenticated Supabase access token is required")
            }
            Self::NoCompleteUtcDays => {
                f.write_str("the requested period contains no complete UTC day")
            }
            Self::DateRangeExceedsLimit => f.write_str("NASA POWER refresh is limited to 366 days"),
            Self::Transport(error) => write!(f, "Supabase Edge Function transport failed: {error}"),
            Self::Unauthorized => f.write_str("Supabase session is invalid or expired"),
            Self::Forbidden => {
                f.write_str("the session does not have permission to refresh this location")
            }
            Self::LocationUnavailable => f.write_str("location was not found or is not accessible"),
            Self::InvalidRequest(error) => {
                write!(f, "NASA POWER refresh request rejected: {error}")
            }
            Self::ProviderUnavailable(error) => write!(f, "NASA POWER provider failed: {error}"),
            Self::UnexpectedStatus(status) => {
                write!(f, "unexpected Supabase Edge Function status: {status}")
            }
            Self::InvalidResponse => {
                f.write_str("Supabase Edge Function returned an invalid response")
            }
        }
    }
}

impl std::error::Error for NasaPowerEdgeFunctionError {}

/// Calls the existing authenticated Edge Function; service credentials remain
/// exclusively on the server. Only the user access token is sent by the client.
pub struct NasaPowerEdgeFunctionClient<T> {
    transport: T,
    project_url: String,
    publishable_key: String,
}

impl<T: SupabaseEdgeFunctionTransport> NasaPowerEdgeFunctionClient<T> {
    pub fn new(
        transport: T,
        project_url: impl Into<String>,
        publishable_key: impl Into<String>,
    ) -> Result<Self, NasaPowerEdgeFunctionError> {
        let project_url = project_url.into().trim_end_matches('/').to_owned();
        let publishable_key = publishable_key.into();
        let secure_url = project_url.starts_with("https://");
        let local_url = project_url.starts_with("http://localhost")
            || project_url.starts_with("http://127.0.0.1");
        if (!secure_url && !local_url) || publishable_key.trim().is_empty() {
            return Err(NasaPowerEdgeFunctionError::InvalidConfiguration);
        }
        Ok(Self {
            transport,
            project_url,
            publishable_key,
        })
    }

    /// Refreshes complete UTC days inside [observed_from, observed_until).
    /// Returns no receipt and performs no network request when the interval
    /// contains no complete day.
    pub fn refresh(
        &self,
        query: &EnvironmentalContextQuery,
        access_token: &str,
        force_refresh: bool,
    ) -> Result<Option<NasaPowerRefreshReceipt>, NasaPowerEdgeFunctionError> {
        if access_token.trim().is_empty() {
            return Err(NasaPowerEdgeFunctionError::MissingAccessToken);
        }

        let first_full_day = query.observed_from().div_euclid(SECONDS_PER_DAY)
            + i64::from(query.observed_from().rem_euclid(SECONDS_PER_DAY) != 0);
        let end_exclusive_day = query.observed_until().div_euclid(SECONDS_PER_DAY);
        let day_count = end_exclusive_day - first_full_day;
        if day_count <= 0 {
            return Ok(None);
        }
        if day_count > MAX_DAYS {
            return Err(NasaPowerEdgeFunctionError::DateRangeExceedsLimit);
        }

        let body = json!({
            "location_id": query.location_id().as_str(),
            "start_date": date_from_days(first_full_day),
            "end_date": date_from_days(end_exclusive_day - 1),
            "refresh": force_refresh,
        })
        .to_string();
        let endpoint = format!("{}/functions/v1/{}", self.project_url, FUNCTION_NAME);
        let (status, response) = self
            .transport
            .post_json(&endpoint, &self.publishable_key, access_token, &body)
            .map_err(|error| NasaPowerEdgeFunctionError::Transport(error.to_string()))?;

        let payload: Value = serde_json::from_str(&response)
            .map_err(|_| NasaPowerEdgeFunctionError::InvalidResponse)?;
        if status == 200 {
            return decode_receipt(&payload).map(Some);
        }
        let code = payload
            .get("error")
            .and_then(Value::as_str)
            .unwrap_or_default();
        let error = match status {
            401 => NasaPowerEdgeFunctionError::Unauthorized,
            403 => NasaPowerEdgeFunctionError::Forbidden,
            404 => NasaPowerEdgeFunctionError::LocationUnavailable,
            400 | 422 => NasaPowerEdgeFunctionError::InvalidRequest(code.to_owned()),
            502 | 504 => NasaPowerEdgeFunctionError::ProviderUnavailable(code.to_owned()),
            _ => NasaPowerEdgeFunctionError::UnexpectedStatus(status),
        };
        Err(error)
    }
}

fn decode_receipt(payload: &Value) -> Result<NasaPowerRefreshReceipt, NasaPowerEdgeFunctionError> {
    if payload.get("ok").and_then(Value::as_bool) != Some(true) {
        return Err(NasaPowerEdgeFunctionError::InvalidResponse);
    }
    let cached = payload
        .get("cached")
        .and_then(Value::as_bool)
        .ok_or(NasaPowerEdgeFunctionError::InvalidResponse)?;
    let records = payload
        .get("records")
        .and_then(Value::as_u64)
        .map(|value| value as usize);
    let variables_checked = payload
        .get("variables_checked")
        .and_then(Value::as_u64)
        .map(|value| value as usize);
    let variables = payload
        .get("variables")
        .and_then(Value::as_array)
        .map(|values| {
            values
                .iter()
                .filter_map(Value::as_str)
                .map(str::to_owned)
                .collect()
        })
        .unwrap_or_default();
    if !cached && records.is_none() {
        return Err(NasaPowerEdgeFunctionError::InvalidResponse);
    }
    if cached && variables_checked.is_none() {
        return Err(NasaPowerEdgeFunctionError::InvalidResponse);
    }
    Ok(NasaPowerRefreshReceipt {
        cached,
        records,
        variables_checked,
        variables,
    })
}

/// Converts days since the Unix epoch to a Gregorian YYYY-MM-DD date.
fn date_from_days(days_since_epoch: i64) -> String {
    let shifted_days = days_since_epoch + 719_468;
    let era = if shifted_days >= 0 {
        shifted_days / 146_097
    } else {
        (shifted_days - 146_096) / 146_097
    };
    let day_of_era = shifted_days - era * 146_097;
    let year_of_era =
        (day_of_era - day_of_era / 1_460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let mut year = year_of_era + era * 400;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let month_part = (5 * day_of_year + 2) / 153;
    let day = day_of_year - (153 * month_part + 2) / 5 + 1;
    let month = month_part + if month_part < 10 { 3 } else { -9 };
    year += i64::from(month <= 2);
    format!("{year:04}-{month:02}-{day:02}")
}

#[cfg(not(target_arch = "wasm32"))]
pub struct UreqSupabaseEdgeFunctionTransport {
    agent: ureq::Agent,
}

#[cfg(not(target_arch = "wasm32"))]
impl Default for UreqSupabaseEdgeFunctionTransport {
    fn default() -> Self {
        Self {
            agent: ureq::AgentBuilder::new()
                .timeout(std::time::Duration::from_secs(30))
                .build(),
        }
    }
}

#[cfg(not(target_arch = "wasm32"))]
impl SupabaseEdgeFunctionTransport for UreqSupabaseEdgeFunctionTransport {
    type Error = String;

    fn post_json(
        &self,
        url: &str,
        publishable_key: &str,
        access_token: &str,
        body: &str,
    ) -> Result<(u16, String), Self::Error> {
        let response = self
            .agent
            .post(url)
            .set("apikey", publishable_key)
            .set("Authorization", &format!("Bearer {access_token}"))
            .set("Content-Type", "application/json")
            .send_string(body);
        match response {
            Ok(response) => {
                let status = response.status();
                let body = response.into_string().map_err(|error| error.to_string())?;
                Ok((status, body))
            }
            Err(ureq::Error::Status(status, response)) => {
                let body = response.into_string().map_err(|error| error.to_string())?;
                Ok((status, body))
            }
            Err(error) => Err(error.to_string()),
        }
    }
}

#[cfg(not(target_arch = "wasm32"))]
impl crate::SupabaseRestTransport for UreqSupabaseEdgeFunctionTransport {
    type Error = String;

    fn get_json(
        &self,
        url: &str,
        publishable_key: &str,
        access_token: &str,
    ) -> Result<(u16, String), Self::Error> {
        let response = self
            .agent
            .get(url)
            .set("apikey", publishable_key)
            .set("Authorization", &format!("Bearer {access_token}"))
            .call();
        match response {
            Ok(response) => {
                let status = response.status();
                let body = response.into_string().map_err(|error| error.to_string())?;
                Ok((status, body))
            }
            Err(ureq::Error::Status(status, response)) => {
                let body = response.into_string().map_err(|error| error.to_string())?;
                Ok((status, body))
            }
            Err(error) => Err(error.to_string()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use cultureops_green_tech::EnvironmentalLocationId;
    use std::cell::RefCell;

    #[derive(Default)]
    struct RecordingTransport {
        request: RefCell<Option<(String, String, String, Value)>>,
        response: RefCell<(u16, String)>,
    }

    impl SupabaseEdgeFunctionTransport for RecordingTransport {
        type Error = &'static str;
        fn post_json(
            &self,
            url: &str,
            key: &str,
            token: &str,
            body: &str,
        ) -> Result<(u16, String), Self::Error> {
            *self.request.borrow_mut() = Some((
                url.to_owned(),
                key.to_owned(),
                token.to_owned(),
                serde_json::from_str(body).unwrap(),
            ));
            Ok(self.response.borrow().clone())
        }
    }

    fn query(from: i64, until: i64) -> EnvironmentalContextQuery {
        EnvironmentalContextQuery::new(
            EnvironmentalLocationId::parse("field-a").unwrap(),
            from,
            until,
        )
        .unwrap()
    }

    #[test]
    fn refresh_uses_existing_edge_function_and_authenticated_bounded_request() {
        let transport = RecordingTransport::default();
        *transport.response.borrow_mut() = (
            200,
            r#"{"ok":true,"cached":false,"records":8,"variables":["air_temperature_mean"]}"#
                .to_owned(),
        );
        let client = NasaPowerEdgeFunctionClient::new(
            transport,
            "https://project.supabase.co/",
            "publishable",
        )
        .unwrap();
        let receipt = client
            .refresh(
                &query(1_704_067_200, 1_704_240_000),
                "user-access-token",
                false,
            )
            .unwrap()
            .unwrap();
        assert!(!receipt.cached());
        assert_eq!(receipt.records(), Some(8));
        let transport = client.transport;
        let request = transport.request.into_inner().unwrap();
        assert_eq!(
            request.0,
            "https://project.supabase.co/functions/v1/nasa-power-agroclimate"
        );
        assert_eq!(request.1, "publishable");
        assert_eq!(request.2, "user-access-token");
        assert_eq!(request.3["location_id"], "field-a");
        assert_eq!(request.3["start_date"], "2024-01-01");
        assert_eq!(request.3["end_date"], "2024-01-02");
        assert_eq!(request.3["refresh"], false);
    }

    #[test]
    fn refresh_does_not_call_edge_function_for_partial_day_only() {
        let transport = RecordingTransport::default();
        let client = NasaPowerEdgeFunctionClient::new(
            transport,
            "https://project.supabase.co",
            "publishable",
        )
        .unwrap();
        assert!(client
            .refresh(&query(1_704_067_201, 1_704_086_399), "token", true)
            .unwrap()
            .is_none());
        assert!(client.transport.request.borrow().is_none());
    }

    #[test]
    fn refresh_rejects_missing_session_before_network_access() {
        let transport = RecordingTransport::default();
        let client = NasaPowerEdgeFunctionClient::new(
            transport,
            "https://project.supabase.co",
            "publishable",
        )
        .unwrap();
        assert_eq!(
            client.refresh(&query(1_704_067_200, 1_704_153_600), " ", false),
            Err(NasaPowerEdgeFunctionError::MissingAccessToken)
        );
        assert!(client.transport.request.borrow().is_none());
    }

    #[test]
    fn refresh_maps_permission_and_provider_failures_without_exposing_server_secrets() {
        let transport = RecordingTransport::default();
        *transport.response.borrow_mut() =
            (403, r#"{"error":"write_permission_required"}"#.to_owned());
        let client = NasaPowerEdgeFunctionClient::new(
            transport,
            "https://project.supabase.co",
            "publishable",
        )
        .unwrap();
        assert_eq!(
            client.refresh(&query(1_704_067_200, 1_704_153_600), "token", false),
            Err(NasaPowerEdgeFunctionError::Forbidden)
        );
    }

    #[test]
    fn client_rejects_insecure_non_local_project_urls() {
        assert!(matches!(
            NasaPowerEdgeFunctionClient::new(
                RecordingTransport::default(),
                "http://example.com",
                "publishable"
            ),
            Err(NasaPowerEdgeFunctionError::InvalidConfiguration)
        ));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use cultureops_green_tech::EnvironmentalLocationId;
    use std::cell::RefCell;

    #[derive(Default)]
    struct RecordingTransport {
        request: RefCell<Option<(String, String, String, Value)>>,
        response: RefCell<(u16, String)>,
    }

    impl SupabaseEdgeFunctionTransport for RecordingTransport {
        type Error = &'static str;
        fn post_json(
            &self,
            url: &str,
            key: &str,
            token: &str,
            body: &str,
        ) -> Result<(u16, String), Self::Error> {
            *self.request.borrow_mut() = Some((
                url.to_owned(),
                key.to_owned(),
                token.to_owned(),
                serde_json::from_str(body).unwrap(),
            ));
            Ok(self.response.borrow().clone())
        }
    }

    fn query(from: i64, until: i64) -> EnvironmentalContextQuery {
        EnvironmentalContextQuery::new(
            EnvironmentalLocationId::parse("field-a").unwrap(),
            from,
            until,
        )
        .unwrap()
    }

    #[test]
    fn refresh_uses_existing_edge_function_and_authenticated_bounded_request() {
        let transport = RecordingTransport::default();
        *transport.response.borrow_mut() = (
            200,
            r#"{"ok":true,"cached":false,"records":8,"variables":["air_temperature_mean"]}"#
                .to_owned(),
        );
        let client = NasaPowerEdgeFunctionClient::new(
            transport,
            "https://project.supabase.co/",
            "publishable",
        )
        .unwrap();
        let receipt = client
            .refresh(
                &query(1_704_067_200, 1_704_240_000),
                "user-access-token",
                false,
            )
            .unwrap()
            .unwrap();
        assert!(!receipt.cached());
        assert_eq!(receipt.records(), Some(8));
        let transport = client.transport;
        let request = transport.request.into_inner().unwrap();
        assert_eq!(
            request.0,
            "https://project.supabase.co/functions/v1/nasa-power-agroclimate"
        );
        assert_eq!(request.1, "publishable");
        assert_eq!(request.2, "user-access-token");
        assert_eq!(request.3["location_id"], "field-a");
        assert_eq!(request.3["start_date"], "2024-01-01");
        assert_eq!(request.3["end_date"], "2024-01-02");
        assert_eq!(request.3["refresh"], false);
    }

    #[test]
    fn refresh_does_not_call_edge_function_for_partial_day_only() {
        let transport = RecordingTransport::default();
        let client = NasaPowerEdgeFunctionClient::new(
            transport,
            "https://project.supabase.co",
            "publishable",
        )
        .unwrap();
        assert!(client
            .refresh(&query(1_704_067_201, 1_704_086_399), "token", true)
            .unwrap()
            .is_none());
        assert!(client.transport.request.borrow().is_none());
    }

    #[test]
    fn refresh_rejects_missing_session_before_network_access() {
        let transport = RecordingTransport::default();
        let client = NasaPowerEdgeFunctionClient::new(
            transport,
            "https://project.supabase.co",
            "publishable",
        )
        .unwrap();
        assert_eq!(
            client.refresh(&query(1_704_067_200, 1_704_153_600), " ", false),
            Err(NasaPowerEdgeFunctionError::MissingAccessToken)
        );
        assert!(client.transport.request.borrow().is_none());
    }

    #[test]
    fn refresh_maps_permission_and_provider_failures_without_exposing_server_secrets() {
        let transport = RecordingTransport::default();
        *transport.response.borrow_mut() =
            (403, r#"{"error":"write_permission_required"}"#.to_owned());
        let client = NasaPowerEdgeFunctionClient::new(
            transport,
            "https://project.supabase.co",
            "publishable",
        )
        .unwrap();
        assert_eq!(
            client.refresh(&query(1_704_067_200, 1_704_153_600), "token", false),
            Err(NasaPowerEdgeFunctionError::Forbidden)
        );
    }

    #[test]
    fn client_rejects_insecure_non_local_project_urls() {
        assert!(matches!(
            NasaPowerEdgeFunctionClient::new(
                RecordingTransport::default(),
                "http://example.com",
                "publishable"
            ),
            Err(NasaPowerEdgeFunctionError::InvalidConfiguration)
        ));
    }
}

#[cfg(not(target_arch = "wasm32"))]
impl crate::SupabaseRestTransport for UreqSupabaseEdgeFunctionTransport {
    type Error = String;

    fn get_json(
        &self,
        url: &str,
        publishable_key: &str,
        access_token: &str,
    ) -> Result<(u16, String), Self::Error> {
        let response = self
            .agent
            .get(url)
            .set("apikey", publishable_key)
            .set("Authorization", &format!("Bearer {access_token}"))
            .call();
        match response {
            Ok(response) => {
                let status = response.status();
                let body = response.into_string().map_err(|error| error.to_string())?;
                Ok((status, body))
            }
            Err(ureq::Error::Status(status, response)) => {
                let body = response.into_string().map_err(|error| error.to_string())?;
                Ok((status, body))
            }
            Err(error) => Err(error.to_string()),
        }
    }
}
