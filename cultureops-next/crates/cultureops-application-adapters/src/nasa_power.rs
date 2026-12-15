//! NASA POWER daily point-response decoding.

use cultureops_green_tech::{
    EnvironmentalContextError, EnvironmentalContextProviderPort, EnvironmentalContextQuery,
    EnvironmentalLocationId, EnvironmentalObservationId, EnvironmentalObservationKind,
    EnvironmentalProvider, EnvironmentalQuality, EnvironmentalQueryError, EnvironmentalSite,
    EnvironmentalSiteRegister, ExternalEnvironmentalObservation,
};
use serde_json::Value;

/// Errors encountered while converting a NASA POWER daily JSON response.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum NasaPowerDecodeError {
    InvalidJson,
    MissingParameterData,
    MissingParameterSeries(String),
    UnexpectedParameterSeries(String),
    MissingParameterUnits(String),
    InvalidDate(String),
    InvalidValue { parameter: String, date: String },
    InvalidObservation(EnvironmentalContextError),
}

impl From<EnvironmentalContextError> for NasaPowerDecodeError {
    fn from(error: EnvironmentalContextError) -> Self {
        Self::InvalidObservation(error)
    }
}

/// Decodes NASA POWER's `properties.parameter` daily series into provenance-rich
/// domain observations. The provider's -999 fill value is retained and marked
/// `NoData`; it is never silently converted to a measured zero.
pub fn decode_nasa_power_daily_response(
    location_id: &EnvironmentalLocationId,
    response_json: &str,
    retrieved_at: i64,
) -> Result<Vec<ExternalEnvironmentalObservation>, NasaPowerDecodeError> {
    let document: Value =
        serde_json::from_str(response_json).map_err(|_| NasaPowerDecodeError::InvalidJson)?;
    let parameter_data = document
        .pointer("/properties/parameter")
        .and_then(Value::as_object)
        .ok_or(NasaPowerDecodeError::MissingParameterData)?;
    let parameter_metadata = document
        .get("parameters")
        .and_then(Value::as_object)
        .ok_or(NasaPowerDecodeError::MissingParameterData)?;

    let mut observations = Vec::new();
    for (parameter_code, daily_values) in parameter_data {
        let unit_code = parameter_metadata
            .get(parameter_code)
            .and_then(|metadata| metadata.get("units"))
            .and_then(Value::as_str)
            .filter(|unit| !unit.trim().is_empty())
            .ok_or_else(|| NasaPowerDecodeError::MissingParameterUnits(parameter_code.clone()))?;

        let daily_values = daily_values
            .as_object()
            .ok_or(NasaPowerDecodeError::MissingParameterData)?;
        for (date, raw_value) in daily_values {
            let value = raw_value
                .as_f64()
                .ok_or_else(|| NasaPowerDecodeError::InvalidValue {
                    parameter: parameter_code.clone(),
                    date: date.clone(),
                })?;
            let observed_from = parse_nasa_power_date(date)
                .ok_or_else(|| NasaPowerDecodeError::InvalidDate(date.clone()))?;
            let observed_until = observed_from + 86_400;
            let quality = if value == -999.0 {
                EnvironmentalQuality::NoData
            } else {
                EnvironmentalQuality::Accepted
            };
            let id = format!(
                "nasa-power-{}-{}-{}",
                location_id.as_str(),
                parameter_code.to_ascii_lowercase(),
                date
            );
            observations.push(ExternalEnvironmentalObservation::new(
                EnvironmentalObservationId::parse(id)?,
                location_id.clone(),
                EnvironmentalProvider::NasaPower,
                "POWER",
                parameter_code,
                value,
                unit_code,
                observed_from,
                observed_until,
                retrieved_at,
                None,
                EnvironmentalObservationKind::GriddedEstimate,
                quality,
                "https://power.larc.nasa.gov/api/temporal/daily/point",
            )?);
        }
    }

    observations.sort_by(|left, right| {
        left.parameter_code()
            .cmp(right.parameter_code())
            .then_with(|| left.observed_from().cmp(&right.observed_from()))
    });
    Ok(observations)
}

/// Invalid input while building a NASA POWER daily point query.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum NasaPowerQueryError {
    InvalidDate(String),
    ReversedDateRange,
    EmptyParameters,
    InvalidParameter(String),
    DuplicateParameter(String),
}

/// Builds deterministic query parameters for NASA POWER's daily point endpoint.
/// Parameter names are validated, sorted and URL-encoded as a comma-separated list.
pub fn build_nasa_power_daily_query(
    site: &EnvironmentalSite,
    start_date: &str,
    end_date: &str,
    parameters: &[String],
) -> Result<String, NasaPowerQueryError> {
    let start = parse_nasa_power_date(start_date)
        .ok_or_else(|| NasaPowerQueryError::InvalidDate(start_date.to_owned()))?;
    let end = parse_nasa_power_date(end_date)
        .ok_or_else(|| NasaPowerQueryError::InvalidDate(end_date.to_owned()))?;
    if end < start {
        return Err(NasaPowerQueryError::ReversedDateRange);
    }
    if parameters.is_empty() {
        return Err(NasaPowerQueryError::EmptyParameters);
    }

    let mut normalized = parameters.to_vec();
    for parameter in &normalized {
        if parameter.is_empty()
            || !parameter
                .bytes()
                .all(|byte| byte.is_ascii_uppercase() || byte.is_ascii_digit() || byte == b'_')
        {
            return Err(NasaPowerQueryError::InvalidParameter(parameter.clone()));
        }
    }
    normalized.sort();
    for pair in normalized.windows(2) {
        if pair[0] == pair[1] {
            return Err(NasaPowerQueryError::DuplicateParameter(pair[0].clone()));
        }
    }

    Ok(format!(
        "community=AG&longitude={:.6}&latitude={:.6}&start={}&end={}&parameters={}&format=JSON",
        site.longitude(),
        site.latitude(),
        start_date,
        end_date,
        normalized.join("%2C")
    ))
}


/// Ensures the provider returned exactly the parameter series requested by the client.
fn validate_nasa_power_parameter_series(
    response_json: &str,
    requested_parameters: &[String],
) -> Result<(), NasaPowerDecodeError> {
    let document: Value =
        serde_json::from_str(response_json).map_err(|_| NasaPowerDecodeError::InvalidJson)?;
    let parameter_data = document
        .pointer("/properties/parameter")
        .and_then(Value::as_object)
        .ok_or(NasaPowerDecodeError::MissingParameterData)?;

    for requested in requested_parameters {
        if !parameter_data.contains_key(requested) {
            return Err(NasaPowerDecodeError::MissingParameterSeries(
                requested.clone(),
            ));
        }
    }

    for returned in parameter_data.keys() {
        if !requested_parameters
            .iter()
            .any(|requested| requested == returned)
        {
            return Err(NasaPowerDecodeError::UnexpectedParameterSeries(
                returned.clone(),
            ));
        }
    }

    Ok(())
}

/// Narrow HTTP boundary used by the NASA POWER adapter.
pub trait NasaPowerHttpTransport {
    fn get(&self, url: &str) -> Result<String, String>;
}

/// Failure stages for one NASA POWER daily request.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum NasaPowerClientError {
    Query(NasaPowerQueryError),
    Transport(String),
    Decode(NasaPowerDecodeError),
}

impl From<NasaPowerQueryError> for NasaPowerClientError {
    fn from(error: NasaPowerQueryError) -> Self {
        Self::Query(error)
    }
}

impl From<NasaPowerDecodeError> for NasaPowerClientError {
    fn from(error: NasaPowerDecodeError) -> Self {
        Self::Decode(error)
    }
}

/// Executes a NASA POWER daily request through an injected transport.
///
/// The adapter owns URL construction and response decoding; platform-specific
/// HTTP clients implement only the small transport trait.
pub struct NasaPowerDailyClient<T> {
    transport: T,
}

impl<T: NasaPowerHttpTransport> NasaPowerDailyClient<T> {
    pub fn new(transport: T) -> Self {
        Self { transport }
    }

    pub fn fetch_daily(
        &self,
        site: &EnvironmentalSite,
        location_id: &EnvironmentalLocationId,
        start_date: &str,
        end_date: &str,
        parameters: &[String],
        retrieved_at: i64,
    ) -> Result<Vec<ExternalEnvironmentalObservation>, NasaPowerClientError> {
        let query = build_nasa_power_daily_query(site, start_date, end_date, parameters)?;
        let url = format!("https://power.larc.nasa.gov/api/temporal/daily/point?{query}");
        let response = self
            .transport
            .get(&url)
            .map_err(NasaPowerClientError::Transport)?;
        validate_nasa_power_parameter_series(&response, parameters)
            .map_err(NasaPowerClientError::Decode)?;
        decode_nasa_power_daily_response(location_id, &response, retrieved_at)
            .map_err(NasaPowerClientError::Decode)
    }
}

/// Native blocking HTTP transport backed by ureq and Rustls.
///
/// Requests have a bounded 30-second timeout. Callers on mobile must execute
/// this adapter off the UI thread. WebAssembly uses a separate browser-fetch
/// transport and does not compile this native implementation.
#[cfg(not(target_arch = "wasm32"))]
pub struct UreqNasaPowerHttpTransport {
    agent: ureq::Agent,
}

#[cfg(not(target_arch = "wasm32"))]
impl Default for UreqNasaPowerHttpTransport {
    fn default() -> Self {
        Self {
            agent: ureq::AgentBuilder::new()
                .timeout(std::time::Duration::from_secs(30))
                .build(),
        }
    }
}

#[cfg(not(target_arch = "wasm32"))]
impl NasaPowerHttpTransport for UreqNasaPowerHttpTransport {
    fn get(&self, url: &str) -> Result<String, String> {
        let response = self
            .agent
            .get(url)
            .call()
            .map_err(|error| error.to_string())?;
        response.into_string().map_err(|error| error.to_string())
    }
}

/// Resolves a Green Tech location identifier to its georeferenced site record.
pub trait NasaPowerSiteResolver {
    fn resolve_site(
        &self,
        location_id: &EnvironmentalLocationId,
    ) -> Result<Option<EnvironmentalSite>, String>;
}

/// Uses the canonical Green Tech site catalogue for NASA POWER location resolution.
impl NasaPowerSiteResolver for EnvironmentalSiteRegister {
    fn resolve_site(
        &self,
        location_id: &EnvironmentalLocationId,
    ) -> Result<Option<EnvironmentalSite>, String> {
        Ok(self
            .sites()
            .iter()
            .find(|site| site.id() == location_id)
            .cloned())
    }
}

/// Supplies retrieval time without coupling the adapter to a platform clock.
pub trait NasaPowerClock {
    fn unix_timestamp(&self) -> i64;
}

/// Native system clock for provider retrieval timestamps.
///
/// The WebAssembly host supplies its own clock adapter. A pre-epoch system
/// clock is clamped to zero; timestamps beyond the signed Unix range are
/// clamped to the largest representable value.
#[cfg(not(target_arch = "wasm32"))]
#[derive(Clone, Copy, Debug, Default)]
pub struct SystemNasaPowerClock;

#[cfg(not(target_arch = "wasm32"))]
impl NasaPowerClock for SystemNasaPowerClock {
    fn unix_timestamp(&self) -> i64 {
        use std::time::{SystemTime, UNIX_EPOCH};

        let elapsed = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default();
        i64::try_from(elapsed.as_secs()).unwrap_or(i64::MAX)
    }
}

/// Errors returned while adapting NASA POWER to the Green Tech provider port.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum NasaPowerProviderError {
    SiteResolver(String),
    SiteNotFound,
    SiteLocationMismatch,
    Client(NasaPowerClientError),
    InvalidQueryResults(EnvironmentalQueryError),
}

/// Application-port adapter for NASA POWER daily gridded estimates.
///
/// Only complete UTC days contained in the requested half-open interval are
/// returned. Partial boundary days are intentionally excluded because POWER
/// daily aggregates cannot represent a partial-day observation.
pub struct NasaPowerEnvironmentalContextProvider<T, S, C> {
    client: NasaPowerDailyClient<T>,
    sites: S,
    clock: C,
    parameters: Vec<String>,
}

impl<T, S, C> NasaPowerEnvironmentalContextProvider<T, S, C> {
    pub fn new(
        client: NasaPowerDailyClient<T>,
        sites: S,
        clock: C,
        parameters: Vec<String>,
    ) -> Self {
        Self {
            client,
            sites,
            clock,
            parameters,
        }
    }
}

impl<T, S, C> EnvironmentalContextProviderPort for NasaPowerEnvironmentalContextProvider<T, S, C>
where
    T: NasaPowerHttpTransport,
    S: NasaPowerSiteResolver,
    C: NasaPowerClock,
{
    type Error = NasaPowerProviderError;

    fn fetch_observations(
        &self,
        query: &EnvironmentalContextQuery,
    ) -> Result<Vec<ExternalEnvironmentalObservation>, Self::Error> {
        const SECONDS_PER_DAY: i64 = 86_400;
        let first_full_day = query.observed_from().div_euclid(SECONDS_PER_DAY)
            + i64::from(query.observed_from().rem_euclid(SECONDS_PER_DAY) != 0);
        let end_exclusive_day = query.observed_until().div_euclid(SECONDS_PER_DAY);
        if first_full_day >= end_exclusive_day {
            return Ok(Vec::new());
        }

        let site = self
            .sites
            .resolve_site(query.location_id())
            .map_err(NasaPowerProviderError::SiteResolver)?
            .ok_or(NasaPowerProviderError::SiteNotFound)?;
        if site.id() != query.location_id() {
            return Err(NasaPowerProviderError::SiteLocationMismatch);
        }

        let start_date = nasa_power_date_from_days(first_full_day);
        let end_date = nasa_power_date_from_days(end_exclusive_day - 1);
        let observations = self
            .client
            .fetch_daily(
                &site,
                query.location_id(),
                &start_date,
                &end_date,
                &self.parameters,
                self.clock.unix_timestamp(),
            )
            .map_err(NasaPowerProviderError::Client)?;

        query
            .validate_results(&observations)
            .map_err(NasaPowerProviderError::InvalidQueryResults)?;
        Ok(observations)
    }
}

/// Converts days since the Unix epoch to a Gregorian YYYYMMDD date.
fn nasa_power_date_from_days(days_since_epoch: i64) -> String {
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
    format!("{year:04}{month:02}{day:02}")
}

/// Converts a strict Gregorian YYYYMMDD date to midnight UTC Unix seconds.
fn parse_nasa_power_date(value: &str) -> Option<i64> {
    if value.len() != 8 || !value.bytes().all(|byte| byte.is_ascii_digit()) {
        return None;
    }
    let year = value[0..4].parse::<i64>().ok()?;
    if year == 0 {
        return None;
    }
    let month = value[4..6].parse::<i64>().ok()?;
    let day = value[6..8].parse::<i64>().ok()?;
    if !(1..=12).contains(&month) {
        return None;
    }
    let leap_year = year % 4 == 0 && (year % 100 != 0 || year % 400 == 0);
    let month_days = match month {
        2 if leap_year => 29,
        2 => 28,
        4 | 6 | 9 | 11 => 30,
        _ => 31,
    };
    if !(1..=month_days).contains(&day) {
        return None;
    }

    let adjusted_year = year - i64::from(month <= 2);
    let era = adjusted_year.div_euclid(400);
    let year_of_era = adjusted_year - era * 400;
    let adjusted_month = month + if month > 2 { -3 } else { 9 };
    let day_of_year = (153 * adjusted_month + 2) / 5 + day - 1;
    let day_of_era = year_of_era * 365 + year_of_era / 4 - year_of_era / 100 + day_of_year;
    let days_since_epoch = era * 146_097 + day_of_era - 719_468;
    Some(days_since_epoch * 86_400)
}

#[cfg(test)]
mod tests {
    #[cfg(not(target_arch = "wasm32"))]
    use super::UreqNasaPowerHttpTransport;
    use super::{
        nasa_power_date_from_days, NasaPowerClock, NasaPowerDailyClient,
        NasaPowerEnvironmentalContextProvider, NasaPowerHttpTransport, NasaPowerSiteResolver,
    };
    use cultureops_green_tech::{
        EnvironmentalLocationId, EnvironmentalObservationKind, EnvironmentalProvider,
        EnvironmentalQuality,
    };

    use crate::{build_nasa_power_daily_query, decode_nasa_power_daily_response};

    const RESPONSE: &str = r#"{
        "properties": {
            "parameter": {
                "T2M": {
                    "20200101": 1.36,
                    "20200102": -999.0
                },
                "RH2M": {
                    "20200101": 65.0
                }
            }
        },
        "parameters": {
            "T2M": { "units": "C" },
            "RH2M": { "units": "%" }
        }
    }"#;

    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn concrete_http_transport_returns_a_successful_response_body() {
        use std::io::{Read, Write};
        use std::net::TcpListener;
        use std::thread;

        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = listener.local_addr().unwrap();
        let body = r#"{"status":"ok"}"#;
        let server_body = body.to_owned();
        let server = thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            let mut request = [0_u8; 1024];
            let read = stream.read(&mut request).unwrap();
            let request = String::from_utf8_lossy(&request[..read]);
            assert!(request.starts_with("GET /nasa-power HTTP/1.1"));
            write!(
                stream,
                "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                server_body.len(),
                server_body
            )
            .unwrap();
        });

        let transport = UreqNasaPowerHttpTransport::default();
        let response = transport
            .get(&format!("http://{address}/nasa-power"))
            .unwrap();

        server.join().unwrap();
        assert_eq!(response, body);
    }

    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn concrete_http_transport_rejects_non_success_status_codes() {
        use std::io::{Read, Write};
        use std::net::TcpListener;
        use std::thread;

        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = listener.local_addr().unwrap();
        let server = thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            let mut request = [0_u8; 1024];
            let _ = stream.read(&mut request).unwrap();
            let body = "provider unavailable";
            write!(
                stream,
                "HTTP/1.1 503 Service Unavailable\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                body.len(),
                body
            )
            .unwrap();
        });

        let transport = UreqNasaPowerHttpTransport::default();
        let result = transport.get(&format!("http://{address}/nasa-power"));

        server.join().unwrap();
        assert!(result.is_err());
    }

    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn system_nasa_power_clock_returns_current_unix_seconds() {
        use std::time::{SystemTime, UNIX_EPOCH};

        let before = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_secs() as i64;
        let timestamp = super::SystemNasaPowerClock.unix_timestamp();
        let after = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_secs() as i64;

        assert!((before..=after).contains(&timestamp));
    }

    #[test]
    fn converts_unix_days_to_gregorian_dates_across_leap_and_year_boundaries() {
        assert_eq!(nasa_power_date_from_days(0), "19700101");
        assert_eq!(nasa_power_date_from_days(18_262), "20200101");
        assert_eq!(nasa_power_date_from_days(18_321), "20200229");
        assert_eq!(nasa_power_date_from_days(18_628), "20210101");
    }

    #[test]
    fn decodes_each_daily_parameter_with_source_units_and_no_data_quality() {
        let location = EnvironmentalLocationId::parse("field-north").unwrap();
        let observations =
            decode_nasa_power_daily_response(&location, RESPONSE, 1_800_100_000).unwrap();

        assert_eq!(observations.len(), 3);
        let t2m = observations
            .iter()
            .find(|observation| {
                observation.parameter_code() == "T2M"
                    && observation.observed_from() == 1_577_836_800
            })
            .unwrap();
        assert_eq!(t2m.provider(), EnvironmentalProvider::NasaPower);
        assert_eq!(t2m.dataset(), "POWER");
        assert_eq!(t2m.unit_code(), "C");
        assert_eq!(t2m.value(), 1.36);
        assert_eq!(t2m.observed_until(), 1_577_923_200);
        assert_eq!(t2m.kind(), EnvironmentalObservationKind::GriddedEstimate);
        assert_eq!(t2m.quality(), EnvironmentalQuality::Accepted);

        let missing = observations
            .iter()
            .find(|observation| {
                observation.parameter_code() == "T2M"
                    && observation.observed_from() == 1_577_923_200
            })
            .unwrap();
        assert_eq!(missing.value(), -999.0);
        assert_eq!(missing.quality(), EnvironmentalQuality::NoData);

        let humidity = observations
            .iter()
            .find(|observation| observation.parameter_code() == "RH2M")
            .unwrap();
        assert_eq!(humidity.unit_code(), "%");
        assert_eq!(humidity.value(), 65.0);
    }

    #[test]
    fn rejects_a_daily_response_without_parameter_metadata() {
        let location = EnvironmentalLocationId::parse("field-north").unwrap();
        let result = decode_nasa_power_daily_response(
            &location,
            r#"{"properties":{"parameter":{"T2M":{"20200101":1.0}}}}"#,
            1_800_100_000,
        );

        assert!(result.is_err());
    }

    #[test]
    fn builds_a_stable_daily_point_query_from_a_site_and_validated_window() {
        use cultureops_green_tech::EnvironmentalSite;

        let site = EnvironmentalSite::new(
            EnvironmentalLocationId::parse("field-north").unwrap(),
            "Field North",
            36.75,
            3.05,
            Some(120.0),
        )
        .unwrap();

        let query = build_nasa_power_daily_query(
            &site,
            "20200101",
            "20200103",
            &["T2M".to_owned(), "RH2M".to_owned()],
        )
        .unwrap();

        assert_eq!(
            query,
            "community=AG&longitude=3.050000&latitude=36.750000&start=20200101&end=20200103&parameters=RH2M%2CT2M&format=JSON"
        );
    }

    #[test]
    fn rejects_invalid_dates_and_empty_parameter_lists_when_building_a_query() {
        use cultureops_green_tech::EnvironmentalSite;

        let site = EnvironmentalSite::new(
            EnvironmentalLocationId::parse("field-north").unwrap(),
            "Field North",
            36.75,
            3.05,
            None,
        )
        .unwrap();

        assert!(
            build_nasa_power_daily_query(&site, "20200230", "20200301", &["T2M".into()]).is_err()
        );
        assert!(
            build_nasa_power_daily_query(&site, "20200302", "20200301", &["T2M".into()]).is_err()
        );
        assert!(build_nasa_power_daily_query(&site, "20200301", "20200302", &[]).is_err());
    }

    #[test]
    fn rejects_year_zero_when_building_a_nasa_power_daily_query() {
        use cultureops_green_tech::EnvironmentalSite;

        let site = EnvironmentalSite::new(
            EnvironmentalLocationId::parse("field-north").unwrap(),
            "Field North",
            36.75,
            3.05,
            None,
        )
        .unwrap();

        assert!(matches!(
            build_nasa_power_daily_query(&site, "00000101", "00000102", &["T2M".into()]),
            Err(super::NasaPowerQueryError::InvalidDate(_))
        ));
    }

    #[test]
    fn rejects_invalid_daily_values_instead_of_silently_coercing_them() {
        let location = EnvironmentalLocationId::parse("field-north").unwrap();
        let result = decode_nasa_power_daily_response(
            &location,
            r#"{
                "properties":{"parameter":{"T2M":{"20200101":"not-a-number"}}},
                "parameters":{"T2M":{"units":"C"}}
            }"#,
            1_800_100_000,
        );

        assert!(result.is_err());
    }

    #[test]
    fn nasa_power_provider_implements_environmental_context_port_for_complete_utc_days() {
        use cultureops_green_tech::{
            EnvironmentalContextProviderPort, EnvironmentalContextQuery, EnvironmentalLocationId,
            EnvironmentalSite,
        };

        struct FakeTransport;
        impl NasaPowerHttpTransport for FakeTransport {
            fn get(&self, _url: &str) -> Result<String, String> {
                Ok(RESPONSE.to_owned())
            }
        }
        struct FakeSites(EnvironmentalSite);
        impl NasaPowerSiteResolver for FakeSites {
            fn resolve_site(
                &self,
                location_id: &EnvironmentalLocationId,
            ) -> Result<Option<EnvironmentalSite>, String> {
                Ok((self.0.id() == location_id).then(|| self.0.clone()))
            }
        }
        struct FixedClock(i64);
        impl NasaPowerClock for FixedClock {
            fn unix_timestamp(&self) -> i64 {
                self.0
            }
        }

        let location = EnvironmentalLocationId::parse("field-north").unwrap();
        let site =
            EnvironmentalSite::new(location.clone(), "Field North", 36.75, 3.05, None).unwrap();
        let provider = NasaPowerEnvironmentalContextProvider::new(
            NasaPowerDailyClient::new(FakeTransport),
            FakeSites(site),
            FixedClock(1_800_100_000),
            vec!["T2M".to_owned(), "RH2M".to_owned()],
        );
        let query = EnvironmentalContextQuery::new(location, 1_577_836_800, 1_578_009_600).unwrap();

        let observations = provider.fetch_observations(&query).unwrap();

        assert_eq!(observations.len(), 3);
        assert!(observations.iter().all(|observation| {
            observation.observed_from() >= query.observed_from()
                && observation.observed_until() <= query.observed_until()
        }));
    }

    #[test]
    fn nasa_power_provider_reports_an_unknown_environmental_site() {
        use cultureops_green_tech::{
            EnvironmentalContextProviderPort, EnvironmentalContextQuery, EnvironmentalLocationId,
            EnvironmentalSite,
        };

        struct UnusedTransport;
        impl NasaPowerHttpTransport for UnusedTransport {
            fn get(&self, _url: &str) -> Result<String, String> {
                panic!("transport must not be called when the site cannot be resolved");
            }
        }
        struct MissingSites;
        impl NasaPowerSiteResolver for MissingSites {
            fn resolve_site(
                &self,
                _location_id: &EnvironmentalLocationId,
            ) -> Result<Option<EnvironmentalSite>, String> {
                Ok(None)
            }
        }
        struct FixedClock;
        impl NasaPowerClock for FixedClock {
            fn unix_timestamp(&self) -> i64 {
                1_800_100_000
            }
        }

        let location = EnvironmentalLocationId::parse("field-missing").unwrap();
        let provider = NasaPowerEnvironmentalContextProvider::new(
            NasaPowerDailyClient::new(UnusedTransport),
            MissingSites,
            FixedClock,
            vec!["T2M".to_owned()],
        );
        let query = EnvironmentalContextQuery::new(location, 1_577_836_800, 1_577_923_200).unwrap();

        let error = provider.fetch_observations(&query).unwrap_err();

        assert_eq!(error, super::NasaPowerProviderError::SiteNotFound);
    }

    #[test]
    fn nasa_power_provider_returns_empty_for_a_window_without_a_complete_utc_day() {
        use cultureops_green_tech::{
            EnvironmentalContextProviderPort, EnvironmentalContextQuery, EnvironmentalLocationId,
        };

        struct UnusedTransport;
        impl NasaPowerHttpTransport for UnusedTransport {
            fn get(&self, _url: &str) -> Result<String, String> {
                panic!("transport must not be called when the query contains no full UTC day");
            }
        }
        struct UnusedSites;
        impl NasaPowerSiteResolver for UnusedSites {
            fn resolve_site(
                &self,
                _location_id: &EnvironmentalLocationId,
            ) -> Result<Option<cultureops_green_tech::EnvironmentalSite>, String> {
                panic!("site resolution is unnecessary when the query contains no full UTC day");
            }
        }
        struct FixedClock;
        impl NasaPowerClock for FixedClock {
            fn unix_timestamp(&self) -> i64 {
                1_800_100_000
            }
        }

        let location = EnvironmentalLocationId::parse("field-north").unwrap();
        let provider = NasaPowerEnvironmentalContextProvider::new(
            NasaPowerDailyClient::new(UnusedTransport),
            UnusedSites,
            FixedClock,
            vec!["T2M".to_owned()],
        );
        let query = EnvironmentalContextQuery::new(location, 1_577_880_000, 1_577_923_200).unwrap();

        let observations = provider.fetch_observations(&query).unwrap();

        assert!(observations.is_empty());
    }

    #[test]
    fn nasa_power_client_fetches_and_decodes_a_daily_response_through_injected_transport() {
        use cultureops_green_tech::{EnvironmentalLocationId, EnvironmentalSite};

        struct FakeTransport {
            response: String,
            requested_url: std::sync::Arc<std::sync::Mutex<Option<String>>>,
        }

        impl NasaPowerHttpTransport for FakeTransport {
            fn get(&self, url: &str) -> Result<String, String> {
                *self.requested_url.lock().unwrap() = Some(url.to_owned());
                Ok(self.response.clone())
            }
        }

        let transport = FakeTransport {
            response: RESPONSE.to_owned(),
            requested_url: std::sync::Arc::new(std::sync::Mutex::new(None)),
        };
        let requested_url = std::sync::Arc::clone(&transport.requested_url);
        let client = NasaPowerDailyClient::new(transport);
        let location = EnvironmentalLocationId::parse("field-north").unwrap();
        let site =
            EnvironmentalSite::new(location.clone(), "Field North", 36.75, 3.05, None).unwrap();

        let observations = client
            .fetch_daily(
                &site,
                &location,
                "20200101",
                "20200103",
                &["T2M".to_owned(), "RH2M".to_owned()],
                1_800_100_000,
            )
            .unwrap();

        assert_eq!(observations.len(), 3);
        assert!(requested_url
            .lock()
            .unwrap()
            .as_ref()
            .unwrap()
            .starts_with("https://power.larc.nasa.gov/api/temporal/daily/point?"));
        let requested_url = requested_url.lock().unwrap().clone().unwrap();
        assert!(requested_url.contains("longitude=3.050000&latitude=36.750000"));
        assert!(requested_url.contains("parameters=RH2M%2CT2M"));
    }

    #[test]
    fn nasa_power_provider_rejects_a_resolved_site_with_a_different_location_id() {
        use cultureops_green_tech::{
            EnvironmentalContextProviderPort, EnvironmentalContextQuery, EnvironmentalLocationId,
            EnvironmentalSite,
        };

        struct UnusedTransport;
        impl NasaPowerHttpTransport for UnusedTransport {
            fn get(&self, _url: &str) -> Result<String, String> {
                panic!("transport must not run for a mismatched site");
            }
        }
        struct WrongSite(EnvironmentalSite);
        impl NasaPowerSiteResolver for WrongSite {
            fn resolve_site(
                &self,
                _location_id: &EnvironmentalLocationId,
            ) -> Result<Option<EnvironmentalSite>, String> {
                Ok(Some(self.0.clone()))
            }
        }
        struct FixedClock;
        impl NasaPowerClock for FixedClock {
            fn unix_timestamp(&self) -> i64 {
                1_800_100_000
            }
        }

        let requested = EnvironmentalLocationId::parse("field-requested").unwrap();
        let other = EnvironmentalLocationId::parse("field-other").unwrap();
        let site = EnvironmentalSite::new(other, "Other field", 36.75, 3.05, None).unwrap();
        let provider = NasaPowerEnvironmentalContextProvider::new(
            NasaPowerDailyClient::new(UnusedTransport),
            WrongSite(site),
            FixedClock,
            vec!["T2M".to_owned()],
        );
        let query =
            EnvironmentalContextQuery::new(requested, 1_577_836_800, 1_577_923_200).unwrap();

        assert_eq!(
            provider.fetch_observations(&query).unwrap_err(),
            super::NasaPowerProviderError::SiteLocationMismatch
        );
    }

    #[test]
    fn nasa_power_provider_preserves_site_resolver_failures() {
        use cultureops_green_tech::{
            EnvironmentalContextProviderPort, EnvironmentalContextQuery, EnvironmentalLocationId,
        };

        struct UnusedTransport;
        impl NasaPowerHttpTransport for UnusedTransport {
            fn get(&self, _url: &str) -> Result<String, String> {
                panic!("transport must not run when site resolution fails");
            }
        }
        struct FailedSites;
        impl NasaPowerSiteResolver for FailedSites {
            fn resolve_site(
                &self,
                _location_id: &EnvironmentalLocationId,
            ) -> Result<Option<cultureops_green_tech::EnvironmentalSite>, String> {
                Err("site catalogue unavailable".to_owned())
            }
        }
        struct FixedClock;
        impl NasaPowerClock for FixedClock {
            fn unix_timestamp(&self) -> i64 {
                1_800_100_000
            }
        }

        let location = EnvironmentalLocationId::parse("field-north").unwrap();
        let provider = NasaPowerEnvironmentalContextProvider::new(
            NasaPowerDailyClient::new(UnusedTransport),
            FailedSites,
            FixedClock,
            vec!["T2M".to_owned()],
        );
        let query = EnvironmentalContextQuery::new(location, 1_577_836_800, 1_577_923_200).unwrap();

        assert_eq!(
            provider.fetch_observations(&query).unwrap_err(),
            super::NasaPowerProviderError::SiteResolver("site catalogue unavailable".to_owned())
        );
    }

    #[test]
    fn nasa_power_site_resolver_reads_the_canonical_environmental_site_register() {
        use cultureops_green_tech::{
            EnvironmentalLocationId, EnvironmentalSite, EnvironmentalSiteRegister,
        };

        let site = EnvironmentalSite::new(
            EnvironmentalLocationId::parse("field-canonical").unwrap(),
            "Canonical field",
            36.75,
            3.05,
            Some(120.0),
        )
        .unwrap();
        let register = EnvironmentalSiteRegister::new(vec![site]).unwrap();
        let requested = EnvironmentalLocationId::parse("field-canonical").unwrap();

        let resolved = NasaPowerSiteResolver::resolve_site(&register, &requested).unwrap();

        assert_eq!(resolved.unwrap().id(), &requested);
    }

    #[test]
    fn nasa_power_site_resolver_returns_none_for_a_missing_registered_site() {
        use cultureops_green_tech::{EnvironmentalLocationId, EnvironmentalSiteRegister};

        let register = EnvironmentalSiteRegister::default();
        let requested = EnvironmentalLocationId::parse("field-absent").unwrap();

        let resolved = NasaPowerSiteResolver::resolve_site(&register, &requested).unwrap();

        assert!(resolved.is_none());
    }

    #[test]
    fn nasa_power_client_rejects_a_response_missing_a_requested_parameter_series() {
        use cultureops_green_tech::{EnvironmentalLocationId, EnvironmentalSite};

        struct MissingSeriesTransport;
        impl NasaPowerHttpTransport for MissingSeriesTransport {
            fn get(&self, _url: &str) -> Result<String, String> {
                Ok(r#"{"properties":{"parameter":{"RH2M":{"20200101":65.0}}},"parameters":{"RH2M":{"units":"%"}}}"#.to_owned())
            }
        }

        let location = EnvironmentalLocationId::parse("field-north").unwrap();
        let site =
            EnvironmentalSite::new(location.clone(), "Field North", 36.75, 3.05, None).unwrap();
        let client = NasaPowerDailyClient::new(MissingSeriesTransport);

        let error = client
            .fetch_daily(
                &site,
                &location,
                "20200101",
                "20200101",
                &["T2M".to_owned(), "RH2M".to_owned()],
                1_800_100_000,
            )
            .unwrap_err();

        assert_eq!(
            error,
            super::NasaPowerClientError::Decode(
                super::NasaPowerDecodeError::MissingParameterSeries("T2M".to_owned())
            )
        );
    }

    #[test]
    fn nasa_power_client_rejects_an_unrequested_parameter_series() {
        use cultureops_green_tech::{EnvironmentalLocationId, EnvironmentalSite};

        struct UnexpectedSeriesTransport;
        impl NasaPowerHttpTransport for UnexpectedSeriesTransport {
            fn get(&self, _url: &str) -> Result<String, String> {
                Ok(r#"{"properties":{"parameter":{"T2M":{"20200101":1.0},"RH2M":{"20200101":65.0},"WS10M":{"20200101":2.0}}},"parameters":{"T2M":{"units":"C"},"RH2M":{"units":"%"},"WS10M":{"units":"m/s"}}}"#.to_owned())
            }
        }

        let location = EnvironmentalLocationId::parse("field-north").unwrap();
        let site =
            EnvironmentalSite::new(location.clone(), "Field North", 36.75, 3.05, None).unwrap();
        let client = NasaPowerDailyClient::new(UnexpectedSeriesTransport);

        let error = client
            .fetch_daily(
                &site,
                &location,
                "20200101",
                "20200101",
                &["T2M".to_owned(), "RH2M".to_owned()],
                1_800_100_000,
            )
            .unwrap_err();

        assert_eq!(
            error,
            super::NasaPowerClientError::Decode(
                super::NasaPowerDecodeError::UnexpectedParameterSeries("WS10M".to_owned())
            )
        );
    }
}
