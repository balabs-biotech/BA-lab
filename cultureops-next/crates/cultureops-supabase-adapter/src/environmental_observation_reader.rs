//! Authenticated PostgREST read adapter for provider-sourced weather rows.

use crate::SupabaseRestTransport;
use cultureops_green_tech::{
    EnvironmentalContextQuery, EnvironmentalLocationId, EnvironmentalObservationId,
    EnvironmentalObservationKind, EnvironmentalProvider, EnvironmentalQuality,
    ExternalEnvironmentalObservation,
};
use serde_json::{Map, Value};
use std::fmt;

const TABLE: &str = "environmental_observations";
const PROVIDER: &str = "NASA_POWER";
const DATASET: &str = "POWER_DAILY_AGRO";
const VARIABLES_PER_DAY: usize = 8;
const MAX_ROWS: usize = 366 * VARIABLES_PER_DAY;

/// A persisted NASA POWER row, including its complete source metadata.
#[derive(Clone, Debug, PartialEq)]
pub struct SupabaseEnvironmentalObservationRow {
    pub id: String,
    pub location_id: String,
    pub provider_code: String,
    pub dataset_code: String,
    pub variable_code: String,
    pub value: f64,
    pub unit_code: String,
    pub observed_at: String,
    pub retrieved_at: String,
    pub spatial_resolution_m: Option<f64>,
    pub quality_flag: Option<String>,
    pub source_url: Option<String>,
    pub metadata: Map<String, Value>,
}

impl SupabaseEnvironmentalObservationRow {
    /// Converts the persisted NASA POWER row into the validated Green Tech domain record.
    /// The complete provider metadata object is retained as opaque JSON.
    pub fn into_domain_observation(
        self,
    ) -> Result<ExternalEnvironmentalObservation, SupabaseEnvironmentalReadError> {
        if self.provider_code != PROVIDER || self.dataset_code != DATASET {
            return Err(SupabaseEnvironmentalReadError::ScopeMismatch);
        }
        let observed_at = parse_utc_timestamp(&self.observed_at)
            .ok_or(SupabaseEnvironmentalReadError::InvalidResponse)?;
        let observed_from = observed_at.div_euclid(86_400) * 86_400;
        let observed_until = observed_from
            .checked_add(86_400)
            .ok_or(SupabaseEnvironmentalReadError::InvalidResponse)?;
        let retrieved_at = parse_utc_timestamp(&self.retrieved_at)
            .ok_or(SupabaseEnvironmentalReadError::InvalidResponse)?;
        let quality = match self.quality_flag.as_deref() {
            Some("suspect") => EnvironmentalQuality::Suspect,
            Some("no_data") => EnvironmentalQuality::NoData,
            Some("cloud_contaminated") => EnvironmentalQuality::CloudContaminated,
            Some("accepted" | "gridded_estimate") | None => EnvironmentalQuality::Accepted,
            _ => return Err(SupabaseEnvironmentalReadError::InvalidResponse),
        };
        let source_url = self
            .source_url
            .ok_or(SupabaseEnvironmentalReadError::InvalidResponse)?;
        let metadata = serde_json::to_string(&self.metadata)
            .map_err(|_| SupabaseEnvironmentalReadError::InvalidResponse)?;

        ExternalEnvironmentalObservation::new(
            EnvironmentalObservationId::parse(self.id)
                .map_err(|_| SupabaseEnvironmentalReadError::InvalidResponse)?,
            EnvironmentalLocationId::parse(self.location_id)
                .map_err(|_| SupabaseEnvironmentalReadError::InvalidResponse)?,
            EnvironmentalProvider::NasaPower,
            self.dataset_code,
            self.variable_code,
            self.value,
            self.unit_code,
            observed_from,
            observed_until,
            retrieved_at,
            self.spatial_resolution_m,
            EnvironmentalObservationKind::GriddedEstimate,
            quality,
            source_url,
        )
        .and_then(|observation| observation.with_source_metadata_json(metadata))
        .map_err(|_| SupabaseEnvironmentalReadError::InvalidResponse)
    }
}

/// Fail-closed errors while reading cached environmental observations.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum SupabaseEnvironmentalReadError {
    InvalidConfiguration,
    MissingAccessToken,
    Transport(String),
    Unauthorized,
    Forbidden,
    InvalidRequest,
    UnexpectedStatus(u16),
    InvalidResponse,
    ScopeMismatch,
    ObservationOutsideRequestedPeriod,
    PeriodTooLong,
}

impl fmt::Display for SupabaseEnvironmentalReadError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidConfiguration => {
                f.write_str("invalid Supabase project URL or publishable key")
            }
            Self::MissingAccessToken => {
                f.write_str("authenticated Supabase access token is required")
            }
            Self::Transport(error) => write!(f, "Supabase REST transport failed: {error}"),
            Self::Unauthorized => f.write_str("Supabase session is invalid or expired"),
            Self::Forbidden => f.write_str(
                "the session cannot read this organization's environmental observations",
            ),
            Self::InvalidRequest => {
                f.write_str("Supabase rejected the environmental observation query")
            }
            Self::UnexpectedStatus(status) => {
                write!(f, "unexpected Supabase REST status: {status}")
            }
            Self::InvalidResponse => {
                f.write_str("Supabase returned malformed environmental observation data")
            }
            Self::ScopeMismatch => f.write_str(
                "Supabase returned an observation outside the requested location/provider scope",
            ),
            Self::ObservationOutsideRequestedPeriod => {
                f.write_str("Supabase returned an observation outside the requested time window")
            }
            Self::PeriodTooLong => {
                f.write_str("NASA POWER history queries are limited to 366 days per request")
            }
        }
    }
}

impl std::error::Error for SupabaseEnvironmentalReadError {}

/// Reads only NASA POWER's persisted daily agroclimate series. Postgres RLS
/// remains authoritative for organization membership and row visibility.
pub struct SupabaseEnvironmentalObservationReader<T> {
    transport: T,
    project_url: String,
    publishable_key: String,
}

impl<T: SupabaseRestTransport> SupabaseEnvironmentalObservationReader<T> {
    pub fn new(
        transport: T,
        project_url: impl Into<String>,
        publishable_key: impl Into<String>,
    ) -> Result<Self, SupabaseEnvironmentalReadError> {
        let project_url = project_url.into().trim_end_matches('/').to_owned();
        let publishable_key = publishable_key.into();
        if !crate::is_valid_project_url(&project_url) || publishable_key.trim().is_empty() {
            return Err(SupabaseEnvironmentalReadError::InvalidConfiguration);
        }
        Ok(Self {
            transport,
            project_url,
            publishable_key,
        })
    }

    pub fn read(
        &self,
        query: &EnvironmentalContextQuery,
        access_token: &str,
    ) -> Result<Vec<SupabaseEnvironmentalObservationRow>, SupabaseEnvironmentalReadError> {
        if access_token.trim().is_empty() {
            return Err(SupabaseEnvironmentalReadError::MissingAccessToken);
        }
        if query.observed_until() - query.observed_from() > 366 * 86_400 {
            return Err(SupabaseEnvironmentalReadError::PeriodTooLong);
        }
        let start = timestamp_to_utc(query.observed_from());
        let end = timestamp_to_utc(query.observed_until());
        let filter = format!("(observed_at.gte.{start},observed_at.lt.{end})");
        let select = "id,location_id,provider_code,dataset_code,variable_code,value,unit_code,observed_at,retrieved_at,spatial_resolution_m,quality_flag,source_url,metadata";
        let endpoint = format!(
            "{}/{TABLE}?select={}&location_id={}&provider_code=eq.{PROVIDER}&dataset_code=eq.{DATASET}&and={}&order=observed_at.asc&limit={MAX_ROWS}",
            self.project_url,
            encode_query_component(select),
            encode_query_component(&format!("eq.{}", query.location_id().as_str())),
            encode_query_component(&filter),
        );
        let (status, body) = self
            .transport
            .get_json(&endpoint, &self.publishable_key, access_token)
            .map_err(|error| SupabaseEnvironmentalReadError::Transport(error.to_string()))?;
        match status {
            200 => {}
            400 | 422 => return Err(SupabaseEnvironmentalReadError::InvalidRequest),
            401 => return Err(SupabaseEnvironmentalReadError::Unauthorized),
            403 => return Err(SupabaseEnvironmentalReadError::Forbidden),
            other => return Err(SupabaseEnvironmentalReadError::UnexpectedStatus(other)),
        }

        let payload: Value = serde_json::from_str(&body)
            .map_err(|_| SupabaseEnvironmentalReadError::InvalidResponse)?;
        let values = payload
            .as_array()
            .ok_or(SupabaseEnvironmentalReadError::InvalidResponse)?;
        if values.len() > MAX_ROWS {
            return Err(SupabaseEnvironmentalReadError::InvalidResponse);
        }
        let mut rows = Vec::with_capacity(values.len());
        for value in values {
            let row = decode_row(value)?;
            if row.location_id != query.location_id().as_str()
                || row.provider_code != PROVIDER
                || row.dataset_code != DATASET
            {
                return Err(SupabaseEnvironmentalReadError::ScopeMismatch);
            }
            let observed_at = parse_utc_timestamp(&row.observed_at)
                .ok_or(SupabaseEnvironmentalReadError::InvalidResponse)?;
            if observed_at < query.observed_from() || observed_at >= query.observed_until() {
                return Err(SupabaseEnvironmentalReadError::ObservationOutsideRequestedPeriod);
            }
            rows.push(row);
        }
        Ok(rows)
    }
}

fn decode_row(
    value: &Value,
) -> Result<SupabaseEnvironmentalObservationRow, SupabaseEnvironmentalReadError> {
    let object = value
        .as_object()
        .ok_or(SupabaseEnvironmentalReadError::InvalidResponse)?;
    let required_string = |key: &str| {
        object
            .get(key)
            .and_then(Value::as_str)
            .filter(|value| !value.trim().is_empty())
            .map(str::to_owned)
            .ok_or(SupabaseEnvironmentalReadError::InvalidResponse)
    };
    let value = object
        .get("value")
        .and_then(Value::as_f64)
        .filter(|value| value.is_finite())
        .ok_or(SupabaseEnvironmentalReadError::InvalidResponse)?;
    let unit_code = required_string("unit_code")?;
    let metadata = object
        .get("metadata")
        .and_then(Value::as_object)
        .cloned()
        .ok_or(SupabaseEnvironmentalReadError::InvalidResponse)?;
    let spatial_resolution_m = match object.get("spatial_resolution_m") {
        Some(Value::Null) | None => None,
        Some(value) => Some(
            value
                .as_f64()
                .filter(|value| value.is_finite() && *value >= 0.0)
                .ok_or(SupabaseEnvironmentalReadError::InvalidResponse)?,
        ),
    };
    let optional_string = |key: &str| -> Result<Option<String>, SupabaseEnvironmentalReadError> {
        match object.get(key) {
            Some(Value::Null) | None => Ok(None),
            Some(value) => value
                .as_str()
                .map(str::to_owned)
                .ok_or(SupabaseEnvironmentalReadError::InvalidResponse)
                .map(Some),
        }
    };
    Ok(SupabaseEnvironmentalObservationRow {
        id: required_string("id")?,
        location_id: required_string("location_id")?,
        provider_code: required_string("provider_code")?,
        dataset_code: required_string("dataset_code")?,
        variable_code: required_string("variable_code")?,
        value,
        unit_code,
        observed_at: required_string("observed_at")?,
        retrieved_at: required_string("retrieved_at")?,
        spatial_resolution_m,
        quality_flag: optional_string("quality_flag")?,
        source_url: optional_string("source_url")?,
        metadata,
    })
}

fn encode_query_component(value: &str) -> String {
    let mut encoded = String::with_capacity(value.len());
    for byte in value.bytes() {
        if byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.' | b'~') {
            encoded.push(byte as char);
        } else {
            encoded.push_str(&format!("%{byte:02X}"));
        }
    }
    encoded
}

fn timestamp_to_utc(timestamp: i64) -> String {
    let days = timestamp.div_euclid(86_400);
    let seconds = timestamp.rem_euclid(86_400);
    format!(
        "{}T{:02}:{:02}:{:02}Z",
        date_from_days(days),
        seconds / 3_600,
        (seconds % 3_600) / 60,
        seconds % 60
    )
}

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

fn parse_utc_timestamp(value: &str) -> Option<i64> {
    let (date, time_with_zone) = value.split_once('T')?;
    let mut date_parts = date.split('-');
    let year = date_parts.next()?.parse::<i64>().ok()?;
    let month = date_parts.next()?.parse::<i64>().ok()?;
    let day = date_parts.next()?.parse::<i64>().ok()?;
    if date_parts.next().is_some() || !(1..=12).contains(&month) {
        return None;
    }
    let leap = year % 4 == 0 && (year % 100 != 0 || year % 400 == 0);
    let month_days = match month {
        2 if leap => 29,
        2 => 28,
        4 | 6 | 9 | 11 => 30,
        _ => 31,
    };
    if !(1..=month_days).contains(&day) {
        return None;
    }
    let year_adjusted = year - i64::from(month <= 2);
    let era = year_adjusted.div_euclid(400);
    let year_of_era = year_adjusted - era * 400;
    let month_adjusted = month + if month > 2 { -3 } else { 9 };
    let day_of_year = (153 * month_adjusted + 2) / 5 + day - 1;
    let day_of_era = year_of_era * 365 + year_of_era / 4 - year_of_era / 100 + day_of_year;
    let days = era * 146_097 + day_of_era - 719_468;

    let zone_index = time_with_zone
        .find(['Z', '+', '-'])
        .unwrap_or(time_with_zone.len());
    let time = &time_with_zone[..zone_index];
    let mut time_parts = time.split(':');
    let hour = time_parts.next()?.parse::<i64>().ok()?;
    let minute = time_parts.next()?.parse::<i64>().ok()?;
    let second_text = time_parts.next()?;
    if time_parts.next().is_some() || !(0..=23).contains(&hour) || !(0..=59).contains(&minute) {
        return None;
    }
    let second = second_text.split('.').next()?.parse::<i64>().ok()?;
    if !(0..=59).contains(&second) {
        return None;
    }
    let zone = &time_with_zone[zone_index..];
    let offset = if zone.is_empty() || zone == "Z" {
        0
    } else {
        let sign = if zone.starts_with('+') {
            1
        } else if zone.starts_with('-') {
            -1
        } else {
            return None;
        };
        let mut parts = zone[1..].split(':');
        let hours = parts.next()?.parse::<i64>().ok()?;
        let minutes = parts.next()?.parse::<i64>().ok()?;
        if parts.next().is_some() || hours > 23 || minutes > 59 {
            return None;
        }
        sign * (hours * 3_600 + minutes * 60)
    };
    Some(days * 86_400 + hour * 3_600 + minute * 60 + second - offset)
}

#[cfg(test)]
mod tests {
    use super::*;
    use cultureops_green_tech::EnvironmentalLocationId;
    use std::cell::RefCell;

    #[derive(Default)]
    struct FakeRestTransport {
        request: RefCell<Option<(String, String, String)>>,
        response: RefCell<(u16, String)>,
    }

    impl SupabaseRestTransport for FakeRestTransport {
        type Error = &'static str;
        fn get_json(
            &self,
            url: &str,
            key: &str,
            token: &str,
        ) -> Result<(u16, String), Self::Error> {
            *self.request.borrow_mut() = Some((url.to_owned(), key.to_owned(), token.to_owned()));
            Ok(self.response.borrow().clone())
        }
    }

    fn query() -> EnvironmentalContextQuery {
        EnvironmentalContextQuery::new(
            EnvironmentalLocationId::parse("field-a").unwrap(),
            1_704_067_200,
            1_704_240_000,
        )
        .unwrap()
    }

    fn response_row() -> String {
        r#"[{
            "id":"e7f6d9b0-32f0-4c12-9b50-8c4b7a43a2b1",
            "location_id":"field-a",
            "provider_code":"NASA_POWER",
            "dataset_code":"POWER_DAILY_AGRO",
            "variable_code":"air_temperature_mean",
            "value":18.5,
            "unit_code":"degC",
            "observed_at":"2024-01-01T12:00:00+00:00",
            "retrieved_at":"2024-01-03T00:00:00+00:00",
            "spatial_resolution_m":55000,
            "quality_flag":"gridded_estimate",
            "source_url":"https://power.larc.nasa.gov/api/temporal/daily/point",
            "metadata":{"source_parameter":"T2M","source_time_standard":"NASA POWER daily local solar time"}
        }]"#.to_owned()
    }

    #[test]
    fn reader_uses_authenticated_rls_scoped_location_and_half_open_time_window() {
        let transport = FakeRestTransport::default();
        *transport.response.borrow_mut() = (200, response_row());
        let reader = SupabaseEnvironmentalObservationReader::new(
            transport,
            "https://project.supabase.co",
            "publishable",
        )
        .unwrap();
        let rows = reader.read(&query(), "user-access-token").unwrap();
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].variable_code, "air_temperature_mean");
        assert_eq!(rows[0].metadata["source_parameter"], "T2M");
        assert_eq!(rows[0].quality_flag.as_deref(), Some("gridded_estimate"));

        let request = reader.transport.request.borrow();
        let (url, key, token) = request.as_ref().unwrap();
        assert!(url.contains("location_id=eq.field-a"));
        assert!(url.contains("provider_code=eq.NASA_POWER"));
        assert!(url.contains("dataset_code=eq.POWER_DAILY_AGRO"));
        assert!(url.contains("observed_at.gte.2024-01-01T00%3A00%3A00Z"));
        assert!(url.contains("observed_at.lt.2024-01-03T00%3A00%3A00Z"));
        assert!(url.contains("limit=2928"));
        assert_eq!(key, "publishable");
        assert_eq!(token, "user-access-token");
    }

    #[test]
    fn reader_rejects_periods_over_366_days_without_truncating_the_result() {
        let transport = FakeRestTransport::default();
        let reader = SupabaseEnvironmentalObservationReader::new(
            transport,
            "https://project.supabase.co",
            "publishable",
        )
        .unwrap();
        let query = EnvironmentalContextQuery::new(
            EnvironmentalLocationId::parse("field-a").unwrap(),
            1_704_067_200,
            1_704_067_200 + 366 * 86_400 + 1,
        )
        .unwrap();

        assert_eq!(
            reader.read(&query, "user-access-token"),
            Err(SupabaseEnvironmentalReadError::PeriodTooLong)
        );
        assert!(reader.transport.request.borrow().is_none());
    }

    #[test]
    fn reader_accepts_a_366_day_window() {
        let transport = FakeRestTransport::default();
        *transport.response.borrow_mut() = (200, "[]".to_owned());
        let reader = SupabaseEnvironmentalObservationReader::new(
            transport,
            "https://project.supabase.co",
            "publishable",
        )
        .unwrap();
        let query = EnvironmentalContextQuery::new(
            EnvironmentalLocationId::parse("field-a").unwrap(),
            1_704_067_200,
            1_704_067_200 + 366 * 86_400,
        )
        .unwrap();

        assert!(reader.read(&query, "user-access-token").unwrap().is_empty());
    }

    #[test]
    fn reader_rejects_missing_session_without_network_access() {
        let transport = FakeRestTransport::default();
        let reader = SupabaseEnvironmentalObservationReader::new(
            transport,
            "https://project.supabase.co",
            "publishable",
        )
        .unwrap();
        assert_eq!(
            reader.read(&query(), " "),
            Err(SupabaseEnvironmentalReadError::MissingAccessToken)
        );
        assert!(reader.transport.request.borrow().is_none());
    }

    #[test]
    fn reader_fails_closed_when_rls_denies_access() {
        let transport = FakeRestTransport::default();
        *transport.response.borrow_mut() = (403, r#"{"code":"42501"}"#.to_owned());
        let reader = SupabaseEnvironmentalObservationReader::new(
            transport,
            "https://project.supabase.co",
            "publishable",
        )
        .unwrap();
        assert_eq!(
            reader.read(&query(), "token"),
            Err(SupabaseEnvironmentalReadError::Forbidden)
        );
    }

    #[test]
    fn reader_rejects_rows_outside_location_or_period_even_if_transport_returns_them() {
        let transport = FakeRestTransport::default();
        *transport.response.borrow_mut() = (200, response_row().replace("field-a", "field-b"));
        let reader = SupabaseEnvironmentalObservationReader::new(
            transport,
            "https://project.supabase.co",
            "publishable",
        )
        .unwrap();
        assert_eq!(
            reader.read(&query(), "token"),
            Err(SupabaseEnvironmentalReadError::ScopeMismatch)
        );
    }

    #[test]
    fn reader_rejects_observation_outside_half_open_period() {
        let transport = FakeRestTransport::default();
        *transport.response.borrow_mut() = (
            200,
            response_row().replace("2024-01-01T12:00:00", "2024-01-03T12:00:00"),
        );
        let reader = SupabaseEnvironmentalObservationReader::new(
            transport,
            "https://project.supabase.co",
            "publishable",
        )
        .unwrap();
        assert_eq!(
            reader.read(&query(), "token"),
            Err(SupabaseEnvironmentalReadError::ObservationOutsideRequestedPeriod)
        );
    }

    #[test]
    fn timestamp_parser_handles_offsets_and_rejects_invalid_dates() {
        assert_eq!(
            parse_utc_timestamp("2024-01-01T13:00:00+01:00"),
            Some(1_704_067_200 + 12 * 3_600)
        );
        assert_eq!(parse_utc_timestamp("2024-02-30T12:00:00Z"), None);
    }
}
