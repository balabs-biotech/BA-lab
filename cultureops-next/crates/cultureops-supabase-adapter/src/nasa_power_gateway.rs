//! NASA POWER provider backed by the existing authenticated Supabase functions.

use crate::{
    NasaPowerEdgeFunctionClient, NasaPowerEdgeFunctionError, SupabaseEdgeFunctionTransport,
    SupabaseEnvironmentalObservationReader, SupabaseEnvironmentalReadError,
    SupabaseRestTransport,
};
use cultureops_green_tech::{EnvironmentalContextQuery, ExternalEnvironmentalObservation};

/// Failure stage for the authenticated refresh-then-read provider flow.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum SupabaseNasaPowerGatewayError {
    Refresh(NasaPowerEdgeFunctionError),
    Read(SupabaseEnvironmentalReadError),
    Decode(SupabaseEnvironmentalReadError),
}

/// Fetches observations by first requesting the existing server-side refresh,
/// then reading the RLS-protected persisted rows with the same user session.
pub struct SupabaseNasaPowerEnvironmentalContextGateway<P, R> {
    refresher: NasaPowerEdgeFunctionClient<P>,
    reader: SupabaseEnvironmentalObservationReader<R>,
    access_token: String,
    force_refresh: bool,
}

impl<P, R> SupabaseNasaPowerEnvironmentalContextGateway<P, R>
where
    P: SupabaseEdgeFunctionTransport,
    R: SupabaseRestTransport,
{
    pub fn new(
        refresher: NasaPowerEdgeFunctionClient<P>,
        reader: SupabaseEnvironmentalObservationReader<R>,
        access_token: impl Into<String>,
        force_refresh: bool,
    ) -> Result<Self, NasaPowerEdgeFunctionError> {
        let access_token = access_token.into();
        if access_token.trim().is_empty() {
            return Err(NasaPowerEdgeFunctionError::MissingAccessToken);
        }
        Ok(Self {
            refresher,
            reader,
            access_token,
            force_refresh,
        })
    }
}

impl<P, R> SupabaseNasaPowerEnvironmentalContextGateway<P, R>
where
    P: SupabaseEdgeFunctionTransport,
    R: SupabaseRestTransport,
{
    pub fn refresh_and_read(
        &self,
        query: &EnvironmentalContextQuery,
    ) -> Result<Vec<ExternalEnvironmentalObservation>, SupabaseNasaPowerGatewayError> {
        let receipt = self
            .refresher
            .refresh(query, &self.access_token, self.force_refresh)
            .map_err(SupabaseNasaPowerGatewayError::Refresh)?;
        if receipt.is_none() {
            return Ok(Vec::new());
        }
        self.reader
            .read(query, &self.access_token)
            .map_err(SupabaseNasaPowerGatewayError::Read)?
            .into_iter()
            .map(|row| {
                row.into_domain_observation()
                    .map_err(SupabaseNasaPowerGatewayError::Decode)
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{SupabaseEdgeFunctionTransport, SupabaseRestTransport};
    use cultureops_green_tech::{
        EnvironmentalLocationId, EnvironmentalObservationKind, EnvironmentalProvider,
        EnvironmentalQuality,
    };
    use serde_json::Value;
    use std::cell::RefCell;

    #[derive(Default)]
    struct FakePost {
        request: RefCell<Option<(String, String, String, Value)>>,
    }

    impl SupabaseEdgeFunctionTransport for FakePost {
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
            Ok((
                200,
                r#"{"ok":true,"cached":false,"records":1,"variables":["air_temperature_mean"]}"#
                    .to_owned(),
            ))
        }
    }

    #[derive(Default)]
    struct FakeGet {
        request: RefCell<Option<(String, String, String)>>,
    }

    impl SupabaseRestTransport for FakeGet {
        type Error = &'static str;

        fn get_json(
            &self,
            url: &str,
            key: &str,
            token: &str,
        ) -> Result<(u16, String), Self::Error> {
            *self.request.borrow_mut() = Some((url.to_owned(), key.to_owned(), token.to_owned()));
            Ok((
                200,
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
                }]"#.to_owned(),
            ))
        }
    }

    #[test]
    fn provider_refreshes_then_reads_and_preserves_domain_provenance() {
        let post = FakePost::default();
        let get = FakeGet::default();
        let refresher =
            NasaPowerEdgeFunctionClient::new(post, "https://project.supabase.co", "publishable")
                .unwrap();
        let reader = SupabaseEnvironmentalObservationReader::new(
            get,
            "https://project.supabase.co",
            "publishable",
        )
        .unwrap();
        let provider = SupabaseNasaPowerEnvironmentalContextGateway::new(
            refresher,
            reader,
            "verified-user-token",
            false,
        )
        .unwrap();
        let query = EnvironmentalContextQuery::new(
            EnvironmentalLocationId::parse("field-a").unwrap(),
            1_704_067_200,
            1_704_240_000,
        )
        .unwrap();

        let observations = provider.refresh_and_read(&query).unwrap();
        assert_eq!(observations.len(), 1);
        let observation = &observations[0];
        assert_eq!(observation.provider(), EnvironmentalProvider::NasaPower);
        assert_eq!(
            observation.kind(),
            EnvironmentalObservationKind::GriddedEstimate
        );
        assert_eq!(observation.quality(), EnvironmentalQuality::Accepted);
        assert_eq!(observation.observed_from(), 1_704_067_200);
        assert_eq!(observation.observed_until(), 1_704_153_600);
        assert!(observation.source_metadata_json().unwrap().contains("T2M"));
    }
    #[test]
    fn gateway_skips_cached_read_when_query_contains_no_complete_utc_day() {
        let refresher = NasaPowerEdgeFunctionClient::new(
            FakePost::default(),
            "https://project.supabase.co",
            "publishable",
        )
        .unwrap();
        let reader = SupabaseEnvironmentalObservationReader::new(
            FakeGet::default(),
            "https://project.supabase.co",
            "publishable",
        )
        .unwrap();
        let gateway = SupabaseNasaPowerEnvironmentalContextGateway::new(
            refresher,
            reader,
            "verified-user-token",
            false,
        )
        .unwrap();
        let query = EnvironmentalContextQuery::new(
            EnvironmentalLocationId::parse("field-a").unwrap(),
            1_704_067_200,
            1_704_070_800,
        )
        .unwrap();

        assert!(gateway.refresh_and_read(&query).unwrap().is_empty());
    }

}
