//! Scheduled, cache-aware ingestion of provider observations in an authenticated scope.

use std::collections::BTreeSet;

use cultureops_core::{
    ApplicationTransaction, LocalStorageScope, SessionAuthenticationPort, SessionCredential,
};
use cultureops_green_tech::{
    EnvironmentalContextProviderPort, EnvironmentalContextQuery, EnvironmentalObservationRegister,
    EnvironmentalProvider, EnvironmentalRefreshSchedule, EnvironmentalSiteRegister,
    ExternalEnvironmentalObservation, RefreshScheduleError,
};
use cultureops_storage_sqlite::{SqliteLocalStore, SqliteStorageError};

const SECONDS_PER_DAY: i64 = 86_400;
const MAX_REFRESH_DAYS: usize = 366;
const MAX_REFRESH_PARAMETERS: usize = 32;

/// Result of a cache-aware provider refresh.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum EnvironmentalRefreshOutcome {
    /// Every requested daily value is already stored and still within its refresh interval.
    CacheHit {
        observation_count: usize,
        last_success_at: i64,
    },
    /// The provider batch was validated and atomically persisted.
    Refreshed {
        observation_count: usize,
        last_success_at: i64,
    },
}

/// Validation failures for a daily environmental provider batch.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum EnvironmentalRefreshValidationError {
    EmptyParameters,
    DuplicateParameter,
    TooManyParameters,
    WindowTooLarge,
    NoCompleteUtcDays,
    EmptyProviderBatch,
    WrongProvider,
    UnexpectedParameter,
    NonDailyObservation,
    DuplicateDailyValue,
    MissingDailyValue,
    InvalidQueryResults,
}

/// Failure stages for authenticated, cache-aware environmental refresh.
#[derive(Debug)]
pub enum EnvironmentalRefreshError<AuthenticationError, ProviderError> {
    MissingCredential,
    Authentication(AuthenticationError),
    Storage(SqliteStorageError),
    Schedule(RefreshScheduleError),
    Provider(ProviderError),
    InvalidBatch(EnvironmentalRefreshValidationError),
}

/// Refreshes a site's daily provider data only when its authenticated cache is
/// incomplete or its last successful retrieval has exceeded the supplied interval.
///
/// Cache completeness is checked per UTC day and requested parameter. NoData
/// observations count as present evidence; they are not silently re-requested
/// as if they were missing. Provider calls occur outside SQLite transactions.
/// The entire validated batch is then committed atomically in the caller's scope.
#[allow(clippy::too_many_arguments)]
pub fn refresh_authenticated_daily_environmental_observations<S, P>(
    sessions: &S,
    credential: &SessionCredential,
    store: &SqliteLocalStore,
    sites: &EnvironmentalSiteRegister,
    provider: &P,
    provider_kind: EnvironmentalProvider,
    query: &EnvironmentalContextQuery,
    parameter_codes: &[String],
    schedule: EnvironmentalRefreshSchedule,
    now: i64,
) -> Result<EnvironmentalRefreshOutcome, EnvironmentalRefreshError<S::Error, P::Error>>
where
    S: SessionAuthenticationPort,
    P: EnvironmentalContextProviderPort,
{
    if credential.is_empty() {
        return Err(EnvironmentalRefreshError::MissingCredential);
    }
    if parameter_codes.is_empty() {
        return Err(EnvironmentalRefreshError::InvalidBatch(
            EnvironmentalRefreshValidationError::EmptyParameters,
        ));
    }
    let mut expected_parameters = BTreeSet::new();
    if parameter_codes.len() > MAX_REFRESH_PARAMETERS {
        return Err(EnvironmentalRefreshError::InvalidBatch(
            EnvironmentalRefreshValidationError::TooManyParameters,
        ));
    }
    for parameter in parameter_codes {
        if !expected_parameters.insert(parameter.as_str()) {
            return Err(EnvironmentalRefreshError::InvalidBatch(
                EnvironmentalRefreshValidationError::DuplicateParameter,
            ));
        }
    }

    let days = complete_utc_days(query);
    if days.is_empty() {
        return Err(EnvironmentalRefreshError::InvalidBatch(
            EnvironmentalRefreshValidationError::NoCompleteUtcDays,
        ));
    }
    if days.len() > MAX_REFRESH_DAYS {
        return Err(EnvironmentalRefreshError::InvalidBatch(
            EnvironmentalRefreshValidationError::WindowTooLarge,
        ));
    }

    let context = sessions
        .authenticate(credential)
        .map_err(EnvironmentalRefreshError::Authentication)?;
    let scope = LocalStorageScope::from_context(&context);

    let read = store
        .begin_local(&scope)
        .map_err(EnvironmentalRefreshError::Storage)?;
    let cached = read
        .load_environmental_observations(sites)
        .map_err(EnvironmentalRefreshError::Storage)?;

    let mut cached_pairs = BTreeSet::new();
    let mut last_success_at = None;
    let mut cached_count = 0usize;
    for observation in cached.observations() {
        if observation.location_id() != query.location_id()
            || observation.provider() != provider_kind
            || !expected_parameters.contains(observation.parameter_code())
        {
            continue;
        }
        let day = observation.observed_from();
        if observation.observed_until() != day.saturating_add(SECONDS_PER_DAY)
            || day.rem_euclid(SECONDS_PER_DAY) != 0
            || !days.contains(&day)
        {
            continue;
        }
        let pair = (day, observation.parameter_code());
        if cached_pairs.insert(pair) {
            cached_count += 1;
            last_success_at = Some(
                last_success_at.map_or(observation.retrieved_at(), |oldest: i64| {
                    oldest.min(observation.retrieved_at())
                }),
            );
        }
    }
    read.commit().map_err(EnvironmentalRefreshError::Storage)?;

    let expected_count = days.len() * expected_parameters.len();
    let cache_complete = cached_pairs.len() == expected_count;
    if cache_complete {
        let last_success = last_success_at.unwrap_or(0);
        let due = schedule
            .is_due(now, Some(last_success))
            .map_err(EnvironmentalRefreshError::Schedule)?;
        if !due {
            return Ok(EnvironmentalRefreshOutcome::CacheHit {
                observation_count: cached_count,
                last_success_at: last_success,
            });
        }
    } else {
        // Validate the clock even when an incomplete cache forces a refresh.
        schedule
            .is_due(now, last_success_at)
            .map_err(EnvironmentalRefreshError::Schedule)?;
    }

    let observations = provider
        .fetch_observations(query)
        .map_err(EnvironmentalRefreshError::Provider)?;
    validate_daily_provider_batch(
        query,
        provider_kind,
        &days,
        &expected_parameters,
        &observations,
    )
    .map_err(EnvironmentalRefreshError::InvalidBatch)?;

    let last_success_at = observations
        .iter()
        .map(ExternalEnvironmentalObservation::retrieved_at)
        .max()
        .ok_or(EnvironmentalRefreshError::InvalidBatch(
            EnvironmentalRefreshValidationError::EmptyProviderBatch,
        ))?;
    let register = EnvironmentalObservationRegister::new(observations, sites).map_err(|_| {
        EnvironmentalRefreshError::InvalidBatch(
            EnvironmentalRefreshValidationError::InvalidQueryResults,
        )
    })?;

    let mut write = store
        .begin_local(&scope)
        .map_err(EnvironmentalRefreshError::Storage)?;
    write
        .upsert_environmental_observations(&register)
        .map_err(EnvironmentalRefreshError::Storage)?;
    write.commit().map_err(EnvironmentalRefreshError::Storage)?;

    Ok(EnvironmentalRefreshOutcome::Refreshed {
        observation_count: register.observations().len(),
        last_success_at,
    })
}

fn complete_utc_days(query: &EnvironmentalContextQuery) -> Vec<i64> {
    let first = query.observed_from().div_euclid(SECONDS_PER_DAY)
        + i64::from(query.observed_from().rem_euclid(SECONDS_PER_DAY) != 0);
    let end_exclusive = query.observed_until().div_euclid(SECONDS_PER_DAY);
    if first >= end_exclusive {
        return Vec::new();
    }
    (first..end_exclusive)
        .filter_map(|day| day.checked_mul(SECONDS_PER_DAY))
        .collect()
}

fn validate_daily_provider_batch(
    query: &EnvironmentalContextQuery,
    provider_kind: EnvironmentalProvider,
    days: &[i64],
    expected_parameters: &BTreeSet<&str>,
    observations: &[ExternalEnvironmentalObservation],
) -> Result<(), EnvironmentalRefreshValidationError> {
    if observations.is_empty() {
        return Err(EnvironmentalRefreshValidationError::EmptyProviderBatch);
    }
    query
        .validate_results(observations)
        .map_err(|_| EnvironmentalRefreshValidationError::InvalidQueryResults)?;

    let mut received = BTreeSet::new();
    for observation in observations {
        if observation.provider() != provider_kind {
            return Err(EnvironmentalRefreshValidationError::WrongProvider);
        }
        if !expected_parameters.contains(observation.parameter_code()) {
            return Err(EnvironmentalRefreshValidationError::UnexpectedParameter);
        }
        let day = observation.observed_from();
        if observation.observed_until() != day.saturating_add(SECONDS_PER_DAY)
            || day.rem_euclid(SECONDS_PER_DAY) != 0
            || !days.contains(&day)
        {
            return Err(EnvironmentalRefreshValidationError::NonDailyObservation);
        }
        if !received.insert((day, observation.parameter_code())) {
            return Err(EnvironmentalRefreshValidationError::DuplicateDailyValue);
        }
    }
    if received.len() != days.len() * expected_parameters.len() {
        return Err(EnvironmentalRefreshValidationError::MissingDailyValue);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;

    use cultureops_core::{ApplicationContext, OrganizationId, RequestId, UserId};
    use cultureops_green_tech::{
        EnvironmentalLocationId, EnvironmentalObservationId, EnvironmentalObservationKind,
        EnvironmentalQuality, EnvironmentalSite,
    };

    struct Sessions(ApplicationContext);

    impl SessionAuthenticationPort for Sessions {
        type Error = &'static str;

        fn authenticate(
            &self,
            credential: &SessionCredential,
        ) -> Result<ApplicationContext, Self::Error> {
            if credential.expose_to_authenticator() == "ok" {
                Ok(self.0.clone())
            } else {
                Err("unauthorized")
            }
        }
    }

    struct Provider {
        calls: Cell<usize>,
        observations: Vec<ExternalEnvironmentalObservation>,
    }

    impl EnvironmentalContextProviderPort for Provider {
        type Error = &'static str;

        fn fetch_observations(
            &self,
            _query: &EnvironmentalContextQuery,
        ) -> Result<Vec<ExternalEnvironmentalObservation>, Self::Error> {
            self.calls.set(self.calls.get() + 1);
            Ok(self.observations.clone())
        }
    }

    fn fixture() -> (
        Sessions,
        SessionCredential,
        SqliteLocalStore,
        EnvironmentalSiteRegister,
        EnvironmentalContextQuery,
        Provider,
        String,
        std::path::PathBuf,
    ) {
        use std::sync::atomic::{AtomicU64, Ordering};
        static NEXT_DATABASE: AtomicU64 = AtomicU64::new(0);
        let path = std::env::temp_dir().join(format!(
            "green-tech-refresh-{}-{}.sqlite",
            std::process::id(),
            NEXT_DATABASE.fetch_add(1, Ordering::Relaxed)
        ));
        let store = SqliteLocalStore::open(&path).unwrap();
        let context = ApplicationContext::new(
            UserId::parse("refresh-user").unwrap(),
            OrganizationId::parse("refresh-org").unwrap(),
            RequestId::parse("refresh-request").unwrap(),
        );
        let sessions = Sessions(context);
        let credential = SessionCredential::new("ok");
        let site = EnvironmentalSite::new(
            EnvironmentalLocationId::parse("refresh-field").unwrap(),
            "Refresh field",
            36.75,
            3.05,
            Some(100.0),
        )
        .unwrap();
        let location = site.id().clone();
        let sites = EnvironmentalSiteRegister::new(vec![site]).unwrap();
        let day = 1_799_971_200_i64;
        let query =
            EnvironmentalContextQuery::new(location.clone(), day, day + SECONDS_PER_DAY).unwrap();
        let observation = ExternalEnvironmentalObservation::new(
            EnvironmentalObservationId::parse("refresh-power-precip-1").unwrap(),
            location,
            EnvironmentalProvider::NasaPower,
            "POWER",
            "PRECTOTCORR",
            2.5,
            "mm/day",
            day,
            day + SECONDS_PER_DAY,
            day + SECONDS_PER_DAY + 100,
            Some(25_000.0),
            EnvironmentalObservationKind::GriddedEstimate,
            EnvironmentalQuality::Accepted,
            "https://power.larc.nasa.gov/api/temporal/daily/point",
        )
        .unwrap();
        let provider = Provider {
            calls: Cell::new(0),
            observations: vec![observation],
        };
        (
            sessions,
            credential,
            store,
            sites,
            query,
            provider,
            "PRECTOTCORR".to_owned(),
            path,
        )
    }

    #[test]
    fn refresh_persists_a_complete_provider_batch_then_uses_fresh_authenticated_cache() {
        let (sessions, credential, store, sites, query, provider, parameter, path) = fixture();
        let schedule = EnvironmentalRefreshSchedule::new(3_600).unwrap();
        let first = refresh_authenticated_daily_environmental_observations(
            &sessions,
            &credential,
            &store,
            &sites,
            &provider,
            EnvironmentalProvider::NasaPower,
            &query,
            std::slice::from_ref(&parameter),
            schedule,
            1_800_057_900,
        )
        .unwrap();
        assert_eq!(
            first,
            EnvironmentalRefreshOutcome::Refreshed {
                observation_count: 1,
                last_success_at: 1_800_057_700,
            }
        );
        assert_eq!(provider.calls.get(), 1);

        let second = refresh_authenticated_daily_environmental_observations(
            &sessions,
            &credential,
            &store,
            &sites,
            &provider,
            EnvironmentalProvider::NasaPower,
            &query,
            &[parameter],
            schedule,
            1_800_058_400,
        )
        .unwrap();
        assert_eq!(
            second,
            EnvironmentalRefreshOutcome::CacheHit {
                observation_count: 1,
                last_success_at: 1_800_057_700,
            }
        );
        assert_eq!(provider.calls.get(), 1);

        drop(store);
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn refresh_uses_oldest_cached_observation_to_detect_partially_stale_cache() {
        let (sessions, credential, store, sites, query, mut provider, parameter, path) = fixture();
        let day = query.observed_from();
        let now = day + SECONDS_PER_DAY + 10_000;
        let location = query.location_id().clone();
        provider.observations = vec![
            ExternalEnvironmentalObservation::new(
                EnvironmentalObservationId::parse("refresh-power-precip-stale").unwrap(),
                location.clone(),
                EnvironmentalProvider::NasaPower,
                "POWER",
                "PRECTOTCORR",
                2.5,
                "mm/day",
                day,
                day + SECONDS_PER_DAY,
                day + SECONDS_PER_DAY + 1_000,
                Some(25_000.0),
                EnvironmentalObservationKind::GriddedEstimate,
                EnvironmentalQuality::Accepted,
                "https://power.larc.nasa.gov/api/temporal/daily/point",
            )
            .unwrap(),
            ExternalEnvironmentalObservation::new(
                EnvironmentalObservationId::parse("refresh-power-temperature-fresh").unwrap(),
                location,
                EnvironmentalProvider::NasaPower,
                "POWER",
                "T2M",
                21.0,
                "C",
                day,
                day + SECONDS_PER_DAY,
                day + SECONDS_PER_DAY + 9_000,
                Some(25_000.0),
                EnvironmentalObservationKind::GriddedEstimate,
                EnvironmentalQuality::Accepted,
                "https://power.larc.nasa.gov/api/temporal/daily/point",
            )
            .unwrap(),
        ];
        let parameters = vec![parameter, "T2M".to_owned()];
        let schedule = EnvironmentalRefreshSchedule::new(3_600).unwrap();

        let result = refresh_authenticated_daily_environmental_observations(
            &sessions,
            &credential,
            &store,
            &sites,
            &provider,
            EnvironmentalProvider::NasaPower,
            &query,
            &parameters,
            schedule,
            now,
        )
        .unwrap();

        assert!(matches!(
            result,
            EnvironmentalRefreshOutcome::Refreshed {
                observation_count: 2,
                ..
            }
        ));
        assert_eq!(provider.calls.get(), 1);

        drop(store);
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn refresh_uses_latest_revision_for_a_cached_day_and_parameter() {
        let (sessions, credential, store, sites, query, provider, parameter, path) = fixture();
        let day = query.observed_from();
        let latest_retrieval = day + SECONDS_PER_DAY + 9_000;
        let now = day + SECONDS_PER_DAY + 10_000;
        let location = query.location_id().clone();
        let observations = vec![
            ExternalEnvironmentalObservation::new(
                EnvironmentalObservationId::parse("refresh-power-revision-old").unwrap(),
                location.clone(),
                EnvironmentalProvider::NasaPower,
                "POWER",
                "PRECTOTCORR",
                2.0,
                "mm/day",
                day,
                day + SECONDS_PER_DAY,
                day + SECONDS_PER_DAY + 1_000,
                Some(25_000.0),
                EnvironmentalObservationKind::GriddedEstimate,
                EnvironmentalQuality::Accepted,
                "https://power.larc.nasa.gov/api/temporal/daily/point",
            )
            .unwrap(),
            ExternalEnvironmentalObservation::new(
                EnvironmentalObservationId::parse("refresh-power-revision-new").unwrap(),
                location,
                EnvironmentalProvider::NasaPower,
                "POWER",
                "PRECTOTCORR",
                2.5,
                "mm/day",
                day,
                day + SECONDS_PER_DAY,
                latest_retrieval,
                Some(25_000.0),
                EnvironmentalObservationKind::GriddedEstimate,
                EnvironmentalQuality::Accepted,
                "https://power.larc.nasa.gov/api/temporal/daily/point",
            )
            .unwrap(),
        ];
        let register = EnvironmentalObservationRegister::new(observations, &sites).unwrap();
        let scope = LocalStorageScope::from_context(&sessions.0);
        let mut write = store.begin_local(&scope).unwrap();
        write.upsert_environmental_observations(&register).unwrap();
        write.commit().unwrap();

        let result = refresh_authenticated_daily_environmental_observations(
            &sessions,
            &credential,
            &store,
            &sites,
            &provider,
            EnvironmentalProvider::NasaPower,
            &query,
            &[parameter],
            EnvironmentalRefreshSchedule::new(3_600).unwrap(),
            now,
        )
        .unwrap();

        assert_eq!(
            result,
            EnvironmentalRefreshOutcome::CacheHit {
                observation_count: 1,
                last_success_at: latest_retrieval,
            }
        );
        assert_eq!(provider.calls.get(), 0);

        drop(store);
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn refresh_rejects_windows_larger_than_provider_limit_before_network_access() {
        let (sessions, credential, store, sites, query, provider, parameter, path) = fixture();
        let oversized = EnvironmentalContextQuery::new(
            query.location_id().clone(),
            query.observed_from(),
            query.observed_from() + 367 * SECONDS_PER_DAY,
        )
        .unwrap();
        let result = refresh_authenticated_daily_environmental_observations(
            &sessions,
            &credential,
            &store,
            &sites,
            &provider,
            EnvironmentalProvider::NasaPower,
            &oversized,
            &[parameter],
            EnvironmentalRefreshSchedule::new(3_600).unwrap(),
            1_800_057_900,
        );
        assert!(matches!(
            result,
            Err(EnvironmentalRefreshError::InvalidBatch(
                EnvironmentalRefreshValidationError::WindowTooLarge
            ))
        ));
        assert_eq!(provider.calls.get(), 0);
        drop(store);
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn refresh_rejects_wrong_provider_without_persisting_the_batch() {
        let (sessions, credential, store, sites, query, provider, parameter, path) = fixture();
        let result = refresh_authenticated_daily_environmental_observations(
            &sessions,
            &credential,
            &store,
            &sites,
            &provider,
            EnvironmentalProvider::EarthSearchAws,
            &query,
            &[parameter],
            EnvironmentalRefreshSchedule::new(3_600).unwrap(),
            1_800_057_900,
        );
        assert!(matches!(
            result,
            Err(EnvironmentalRefreshError::InvalidBatch(
                EnvironmentalRefreshValidationError::WrongProvider
            ))
        ));

        let records = crate::load_authenticated_environmental_observations(
            &sessions,
            &credential,
            &store,
            &sites,
        )
        .unwrap();
        assert!(records.observations().is_empty());
        drop(store);
        let _ = std::fs::remove_file(path);
    }
}
