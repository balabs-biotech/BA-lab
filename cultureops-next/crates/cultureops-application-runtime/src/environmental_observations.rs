//! Authenticated access to provider-sourced environmental observations.

use cultureops_core::{
    ApplicationTransaction, LocalStorageScope, SessionAuthenticationPort, SessionCredential,
};
use cultureops_green_tech::{
    summarize_satellite_environmental_correlation, EnvironmentalObservationRegister,
    EnvironmentalProvider, EnvironmentalQuality, EnvironmentalSiteRegister, NasaPowerDailyValue,
    NasaPowerFao56Error, NasaPowerFao56Series, NasaPowerWaterBalanceError,
    NasaPowerWaterBalanceSeries, SatelliteEnvironmentalCorrelation,
    SatelliteEnvironmentalCorrelationError,
};
use cultureops_storage_sqlite::{SqliteLocalStore, SqliteStorageError};

#[derive(Debug)]
pub enum EnvironmentalObservationRuntimeError<E> {
    MissingCredential,
    Authentication(E),
    Storage(SqliteStorageError),
    Analysis(SatelliteEnvironmentalCorrelationError),
    Fao56(NasaPowerFao56Error),
    WaterBalance(NasaPowerWaterBalanceError),
    MissingSiteElevation,
    UnknownSite,
}

/// Shared dependencies for authenticated environmental queries.
/// Each query authenticates the credential before opening the local storage scope.
pub struct AuthenticatedEnvironmentalContext<'a, S> {
    pub sessions: &'a S,
    pub credential: &'a SessionCredential,
    pub store: &'a SqliteLocalStore,
    pub sites: &'a EnvironmentalSiteRegister,
}

/// Rebuilds a FAO-56 weather series exclusively from accepted NASA POWER
/// observations in the authenticated user's local storage scope.
pub fn load_authenticated_nasa_power_fao56_series<S>(
    sessions: &S,
    credential: &SessionCredential,
    store: &SqliteLocalStore,
    sites: &EnvironmentalSiteRegister,
    site: &cultureops_green_tech::EnvironmentalSite,
) -> Result<NasaPowerFao56Series, EnvironmentalObservationRuntimeError<S::Error>>
where
    S: SessionAuthenticationPort,
{
    if credential.is_empty() {
        return Err(EnvironmentalObservationRuntimeError::MissingCredential);
    }
    let canonical_site = sites
        .site(site.id())
        .map_err(|_| EnvironmentalObservationRuntimeError::UnknownSite)?;
    if canonical_site != site {
        return Err(EnvironmentalObservationRuntimeError::UnknownSite);
    }
    let context = sessions
        .authenticate(credential)
        .map_err(EnvironmentalObservationRuntimeError::Authentication)?;
    let scope = LocalStorageScope::from_context(&context);
    let transaction = store
        .begin_local(&scope)
        .map_err(EnvironmentalObservationRuntimeError::Storage)?;
    let register = transaction
        .load_environmental_observations(sites)
        .map_err(EnvironmentalObservationRuntimeError::Storage)?;

    const REQUIRED: [&str; 6] = [
        "T2M",
        "T2M_MIN",
        "T2M_MAX",
        "RH2M",
        "WS10M",
        "WS2M",
        "ALLSKY_SFC_SW_DWN",
    ];
    let mut values = Vec::new();
    for observation in register.observations() {
        let Some((parameter, unit)) = nasa_power_daily_parameter(observation) else {
            continue;
        };
        if observation.location_id() != site.id()
            || observation.provider() != EnvironmentalProvider::NasaPower
            || observation.quality() != EnvironmentalQuality::Accepted
            || !REQUIRED.contains(&parameter.as_str())
            || observation.observed_from() % 86_400 != 0
            || observation.observed_until() - observation.observed_from() != 86_400
        {
            continue;
        }
        let date = unix_day_to_power_date(observation.observed_from()).ok_or(
            EnvironmentalObservationRuntimeError::Fao56(NasaPowerFao56Error::InvalidDate),
        )?;
        values.push(NasaPowerDailyValue::from_observation(
            date,
            &parameter,
            &unit,
            Some(observation.value()),
        ));
    }

    let result = NasaPowerFao56Series::from_daily_values(
        &values,
        site.elevation_m().unwrap_or(0.0),
        site.latitude(),
    )
    .map_err(EnvironmentalObservationRuntimeError::Fao56);
    transaction
        .commit()
        .map_err(EnvironmentalObservationRuntimeError::Storage)?;
    result
}

/// Daily field-management inputs not supplied by NASA POWER.
#[derive(Clone, Debug, PartialEq)]
pub struct DailyWaterManagementInput {
    date: String,
    irrigation_mm: f64,
    runoff_mm: f64,
    deep_drainage_mm: f64,
}

impl DailyWaterManagementInput {
    pub fn new(
        date: impl Into<String>,
        irrigation_mm: f64,
        runoff_mm: f64,
        deep_drainage_mm: f64,
    ) -> Self {
        Self {
            date: date.into(),
            irrigation_mm,
            runoff_mm,
            deep_drainage_mm,
        }
    }
}

/// Joins authenticated, accepted NASA POWER weather and rainfall into a daily
/// crop-water balance. ETc is derived from FAO-56 ET0 and the explicit crop Kc;
/// irrigation, runoff and deep drainage remain caller-supplied field inputs.
pub fn load_authenticated_nasa_power_crop_water_balance<S>(
    sessions: &S,
    credential: &SessionCredential,
    store: &SqliteLocalStore,
    sites: &EnvironmentalSiteRegister,
    site: &cultureops_green_tech::EnvironmentalSite,
    crop_coefficient: f64,
    management: &[DailyWaterManagementInput],
) -> Result<NasaPowerWaterBalanceSeries, EnvironmentalObservationRuntimeError<S::Error>>
where
    S: SessionAuthenticationPort,
{
    if credential.is_empty() {
        return Err(EnvironmentalObservationRuntimeError::MissingCredential);
    }
    let canonical_site = sites
        .site(site.id())
        .map_err(|_| EnvironmentalObservationRuntimeError::UnknownSite)?;
    if canonical_site != site {
        return Err(EnvironmentalObservationRuntimeError::UnknownSite);
    }
    let elevation = site
        .elevation_m()
        .ok_or(EnvironmentalObservationRuntimeError::MissingSiteElevation)?;
    let context = sessions
        .authenticate(credential)
        .map_err(EnvironmentalObservationRuntimeError::Authentication)?;
    let scope = LocalStorageScope::from_context(&context);
    let transaction = store
        .begin_local(&scope)
        .map_err(EnvironmentalObservationRuntimeError::Storage)?;
    let register = transaction
        .load_environmental_observations(sites)
        .map_err(EnvironmentalObservationRuntimeError::Storage)?;

    const WEATHER: [&str; 6] = [
        "T2M",
        "T2M_MIN",
        "T2M_MAX",
        "RH2M",
        "WS10M",
        "WS2M",
        "ALLSKY_SFC_SW_DWN",
    ];
    let mut weather_values = Vec::new();
    let mut precipitation_values = Vec::new();
    for observation in register.observations() {
        let elapsed = observation
            .observed_until()
            .checked_sub(observation.observed_from());
        if observation.location_id() != site.id()
            || observation.provider() != EnvironmentalProvider::NasaPower
            || observation.quality() != EnvironmentalQuality::Accepted
            || observation.observed_from() % 86_400 != 0
            || elapsed != Some(86_400)
        {
            continue;
        }
        let Some((parameter, unit)) = nasa_power_daily_parameter(observation) else {
            continue;
        };
        if !WEATHER.contains(&parameter.as_str()) && parameter != "PRECTOTCORR" {
            continue;
        }
        let date = unix_day_to_power_date(observation.observed_from()).ok_or(
            EnvironmentalObservationRuntimeError::Fao56(NasaPowerFao56Error::InvalidDate),
        )?;
        let value = NasaPowerDailyValue::from_observation(
            date,
            &parameter,
            &unit,
            Some(observation.value()),
        );
        if parameter == "PRECTOTCORR" {
            precipitation_values.push(value);
        } else {
            weather_values.push(value);
        }
    }

    let weather =
        NasaPowerFao56Series::from_daily_values(&weather_values, elevation, site.latitude())
            .map_err(EnvironmentalObservationRuntimeError::Fao56)?;
    let mut management_dates = std::collections::BTreeSet::new();
    if management
        .iter()
        .any(|input| !management_dates.insert(input.date.as_str()))
    {
        return Err(EnvironmentalObservationRuntimeError::WaterBalance(
            NasaPowerWaterBalanceError::DuplicateDate,
        ));
    }
    if management.len() < weather.day_count() {
        return Err(EnvironmentalObservationRuntimeError::WaterBalance(
            NasaPowerWaterBalanceError::MissingDailyForcing,
        ));
    }
    if management.len() > weather.day_count() {
        return Err(EnvironmentalObservationRuntimeError::WaterBalance(
            NasaPowerWaterBalanceError::UnexpectedDailyForcing,
        ));
    }
    let crop_inputs = weather
        .days()
        .iter()
        .map(|day| {
            let field = management
                .iter()
                .find(|input| input.date == day.date())
                .ok_or(EnvironmentalObservationRuntimeError::WaterBalance(
                    NasaPowerWaterBalanceError::MissingDailyForcing,
                ))?;
            day.to_crop_water_balance_input(
                crop_coefficient,
                field.irrigation_mm,
                field.runoff_mm,
                field.deep_drainage_mm,
            )
            .map_err(EnvironmentalObservationRuntimeError::Fao56)
        })
        .collect::<Result<Vec<_>, _>>()?;
    let result =
        NasaPowerWaterBalanceSeries::from_daily_values(&precipitation_values, &crop_inputs)
            .map_err(EnvironmentalObservationRuntimeError::WaterBalance);
    transaction
        .commit()
        .map_err(EnvironmentalObservationRuntimeError::Storage)?;
    result
}

/// Restores NASA POWER's original parameter code from persisted provenance.
/// The database keeps stable application variable codes; agronomic algorithms
/// consume provider parameter codes and canonical domain units.
fn nasa_power_daily_parameter(
    observation: &cultureops_green_tech::ExternalEnvironmentalObservation,
) -> Option<(String, String)> {
    let parameter = observation
        .source_metadata_json()
        .and_then(|metadata| serde_json::from_str::<serde_json::Value>(metadata).ok())
        .and_then(|metadata| {
            metadata
                .get("source_parameter")
                .and_then(|value| value.as_str())
                .map(str::to_owned)
        })
        .unwrap_or_else(|| observation.parameter_code().to_owned());
    let unit = match observation.unit_code() {
        "degC" => "C".to_owned(),
        "kWh/m2/day" => "kW-hr/m^2/day".to_owned(),
        value => value.to_owned(),
    };
    Some((parameter, unit))
}

/// Converts a Unix timestamp to NASA POWER's YYYYMMDD date without external crates.
fn unix_day_to_power_date(timestamp: i64) -> Option<String> {
    if timestamp < 0 {
        return None;
    }
    let days = timestamp / 86_400;
    let z = days.checked_add(719_468)?;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let mut year = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = mp + if mp < 10 { 3 } else { -9 };
    year += if month <= 2 { 1 } else { 0 };
    if !(1..=12).contains(&month) || !(1..=31).contains(&day) {
        return None;
    }
    Some(format!("{year:04}{month:02}{day:02}"))
}

/// Atomically upserts a validated provider batch in the authenticated user's scope.
/// Site validation is performed before persistence; source provenance remains intact.
pub fn upsert_authenticated_environmental_observations<S>(
    sessions: &S,
    credential: &SessionCredential,
    store: &SqliteLocalStore,
    sites: &EnvironmentalSiteRegister,
    observations: &EnvironmentalObservationRegister,
) -> Result<(), EnvironmentalObservationRuntimeError<S::Error>>
where
    S: SessionAuthenticationPort,
{
    if credential.is_empty() {
        return Err(EnvironmentalObservationRuntimeError::MissingCredential);
    }
    let context = sessions
        .authenticate(credential)
        .map_err(EnvironmentalObservationRuntimeError::Authentication)?;
    // Rebuild the register against the caller-supplied canonical site catalogue.
    let validated =
        EnvironmentalObservationRegister::new(observations.observations().to_vec(), sites)
            .map_err(|_| {
                EnvironmentalObservationRuntimeError::Storage(
                    SqliteStorageError::InvalidStoredEnvironmentalObservation,
                )
            })?;
    let scope = LocalStorageScope::from_context(&context);
    let mut transaction = store
        .begin_local(&scope)
        .map_err(EnvironmentalObservationRuntimeError::Storage)?;
    transaction
        .upsert_environmental_observations(&validated)
        .map_err(EnvironmentalObservationRuntimeError::Storage)?;
    transaction
        .commit()
        .map_err(EnvironmentalObservationRuntimeError::Storage)
}

/// Loads one authenticated provider/parameter series for a registered site.
pub fn load_authenticated_environmental_series<S>(
    sessions: &S,
    credential: &SessionCredential,
    store: &SqliteLocalStore,
    sites: &EnvironmentalSiteRegister,
    location_id: &cultureops_green_tech::EnvironmentalLocationId,
    provider: cultureops_green_tech::EnvironmentalProvider,
    parameter_code: &str,
) -> Result<
    Vec<cultureops_green_tech::ExternalEnvironmentalObservation>,
    EnvironmentalObservationRuntimeError<S::Error>,
>
where
    S: SessionAuthenticationPort,
{
    if credential.is_empty() {
        return Err(EnvironmentalObservationRuntimeError::MissingCredential);
    }
    let context = sessions
        .authenticate(credential)
        .map_err(EnvironmentalObservationRuntimeError::Authentication)?;
    let scope = LocalStorageScope::from_context(&context);
    let transaction = store
        .begin_local(&scope)
        .map_err(EnvironmentalObservationRuntimeError::Storage)?;
    let register = transaction
        .load_environmental_observations(sites)
        .map_err(EnvironmentalObservationRuntimeError::Storage)?;
    let series = register
        .series_for(location_id, provider, parameter_code)
        .into_iter()
        .cloned()
        .collect();
    transaction
        .commit()
        .map_err(EnvironmentalObservationRuntimeError::Storage)?;
    Ok(series)
}

/// Loads one authenticated provider/parameter series intersecting an inclusive time window.
pub fn load_authenticated_environmental_series_in_window<S>(
    query: &AuthenticatedEnvironmentalContext<'_, S>,
    location_id: &cultureops_green_tech::EnvironmentalLocationId,
    provider: cultureops_green_tech::EnvironmentalProvider,
    parameter_code: &str,
    window_from: i64,
    window_until: i64,
) -> Result<
    Vec<cultureops_green_tech::ExternalEnvironmentalObservation>,
    EnvironmentalObservationRuntimeError<S::Error>,
>
where
    S: SessionAuthenticationPort,
{
    let AuthenticatedEnvironmentalContext {
        sessions,
        credential,
        store,
        sites,
    } = *query;
    if credential.is_empty() {
        return Err(EnvironmentalObservationRuntimeError::MissingCredential);
    }
    let context = sessions
        .authenticate(credential)
        .map_err(EnvironmentalObservationRuntimeError::Authentication)?;
    let scope = LocalStorageScope::from_context(&context);
    let transaction = store
        .begin_local(&scope)
        .map_err(EnvironmentalObservationRuntimeError::Storage)?;
    let register = transaction
        .load_environmental_observations(sites)
        .map_err(EnvironmentalObservationRuntimeError::Storage)?;
    let series = register
        .series_overlapping_window(
            location_id,
            provider,
            parameter_code,
            window_from,
            window_until,
        )
        .into_iter()
        .cloned()
        .collect();
    transaction
        .commit()
        .map_err(EnvironmentalObservationRuntimeError::Storage)?;
    Ok(series)
}

/// Loads an authenticated NDVI-to-environmental coverage timeline for one site.
pub fn load_authenticated_ndvi_environmental_coverage<S>(
    query: &AuthenticatedEnvironmentalContext<'_, S>,
    site: &cultureops_green_tech::EnvironmentalSite,
    products: &[cultureops_green_tech::SatelliteNdviProduct],
    provider: cultureops_green_tech::EnvironmentalProvider,
    parameter_code: &str,
) -> Result<
    Vec<cultureops_green_tech::SatelliteEnvironmentalCoveragePoint>,
    EnvironmentalObservationRuntimeError<S::Error>,
>
where
    S: SessionAuthenticationPort,
{
    let AuthenticatedEnvironmentalContext {
        sessions,
        credential,
        store,
        sites,
    } = *query;
    if credential.is_empty() {
        return Err(EnvironmentalObservationRuntimeError::MissingCredential);
    }
    let context = sessions
        .authenticate(credential)
        .map_err(EnvironmentalObservationRuntimeError::Authentication)?;
    let scope = LocalStorageScope::from_context(&context);
    let transaction = store
        .begin_local(&scope)
        .map_err(EnvironmentalObservationRuntimeError::Storage)?;
    let register = transaction
        .load_environmental_observations(sites)
        .map_err(EnvironmentalObservationRuntimeError::Storage)?;
    let series =
        register.ndvi_environmental_coverage_series(site, products, provider, parameter_code);
    transaction
        .commit()
        .map_err(EnvironmentalObservationRuntimeError::Storage)?;
    Ok(series)
}

/// Loads an authenticated NDMI-to-environmental coverage timeline for one site.
pub fn load_authenticated_ndmi_environmental_coverage<S>(
    query: &AuthenticatedEnvironmentalContext<'_, S>,
    site: &cultureops_green_tech::EnvironmentalSite,
    products: &[cultureops_green_tech::SatelliteNdmiProduct],
    provider: cultureops_green_tech::EnvironmentalProvider,
    parameter_code: &str,
) -> Result<
    Vec<cultureops_green_tech::SatelliteEnvironmentalCoveragePoint>,
    EnvironmentalObservationRuntimeError<S::Error>,
>
where
    S: SessionAuthenticationPort,
{
    let AuthenticatedEnvironmentalContext {
        sessions,
        credential,
        store,
        sites,
    } = *query;
    if credential.is_empty() {
        return Err(EnvironmentalObservationRuntimeError::MissingCredential);
    }
    let context = sessions
        .authenticate(credential)
        .map_err(EnvironmentalObservationRuntimeError::Authentication)?;
    let scope = LocalStorageScope::from_context(&context);
    let transaction = store
        .begin_local(&scope)
        .map_err(EnvironmentalObservationRuntimeError::Storage)?;
    let register = transaction
        .load_environmental_observations(sites)
        .map_err(EnvironmentalObservationRuntimeError::Storage)?;
    let series =
        register.ndmi_environmental_coverage_series(site, products, provider, parameter_code);
    transaction
        .commit()
        .map_err(EnvironmentalObservationRuntimeError::Storage)?;
    Ok(series)
}

/// Computes an authenticated NDVI/environment correlation from uniquely matched,
/// accepted observations in the caller's local scope.
pub fn summarize_authenticated_ndvi_environmental_correlation<S>(
    query: &AuthenticatedEnvironmentalContext<'_, S>,
    site: &cultureops_green_tech::EnvironmentalSite,
    products: &[cultureops_green_tech::SatelliteNdviProduct],
    provider: cultureops_green_tech::EnvironmentalProvider,
    parameter_code: &str,
    minimum_samples: usize,
) -> Result<SatelliteEnvironmentalCorrelation, EnvironmentalObservationRuntimeError<S::Error>>
where
    S: SessionAuthenticationPort,
{
    let AuthenticatedEnvironmentalContext {
        sessions,
        credential,
        store,
        sites,
    } = *query;
    if credential.is_empty() {
        return Err(EnvironmentalObservationRuntimeError::MissingCredential);
    }
    let context = sessions
        .authenticate(credential)
        .map_err(EnvironmentalObservationRuntimeError::Authentication)?;
    let scope = LocalStorageScope::from_context(&context);
    let transaction = store
        .begin_local(&scope)
        .map_err(EnvironmentalObservationRuntimeError::Storage)?;
    let register = transaction
        .load_environmental_observations(sites)
        .map_err(EnvironmentalObservationRuntimeError::Storage)?;
    let pairs = register.ndvi_environmental_pairs(site, products, provider, parameter_code);
    let result = summarize_satellite_environmental_correlation(&pairs, minimum_samples)
        .map_err(EnvironmentalObservationRuntimeError::Analysis);
    transaction
        .commit()
        .map_err(EnvironmentalObservationRuntimeError::Storage)?;
    result
}

/// Computes an authenticated NDMI/environment correlation. NDMI remains a
/// canopy-water proxy; this result must not be interpreted as direct soil moisture.
pub fn summarize_authenticated_ndmi_environmental_correlation<S>(
    query: &AuthenticatedEnvironmentalContext<'_, S>,
    site: &cultureops_green_tech::EnvironmentalSite,
    products: &[cultureops_green_tech::SatelliteNdmiProduct],
    provider: cultureops_green_tech::EnvironmentalProvider,
    parameter_code: &str,
    minimum_samples: usize,
) -> Result<SatelliteEnvironmentalCorrelation, EnvironmentalObservationRuntimeError<S::Error>>
where
    S: SessionAuthenticationPort,
{
    let AuthenticatedEnvironmentalContext {
        sessions,
        credential,
        store,
        sites,
    } = *query;
    if credential.is_empty() {
        return Err(EnvironmentalObservationRuntimeError::MissingCredential);
    }
    let context = sessions
        .authenticate(credential)
        .map_err(EnvironmentalObservationRuntimeError::Authentication)?;
    let scope = LocalStorageScope::from_context(&context);
    let transaction = store
        .begin_local(&scope)
        .map_err(EnvironmentalObservationRuntimeError::Storage)?;
    let register = transaction
        .load_environmental_observations(sites)
        .map_err(EnvironmentalObservationRuntimeError::Storage)?;
    let pairs = register.ndmi_environmental_pairs(site, products, provider, parameter_code);
    let result = summarize_satellite_environmental_correlation(&pairs, minimum_samples)
        .map_err(EnvironmentalObservationRuntimeError::Analysis);
    transaction
        .commit()
        .map_err(EnvironmentalObservationRuntimeError::Storage)?;
    result
}

/// Computes NDVI/environment correlation from satellite products and environmental
/// observations already persisted in the authenticated user's SQLite scope.
/// Both datasets are read in the same transaction; callers cannot mix another
/// user's cached scenes into the calculation.
pub fn summarize_authenticated_stored_ndvi_environmental_correlation<S>(
    query: &AuthenticatedEnvironmentalContext<'_, S>,
    site: &cultureops_green_tech::EnvironmentalSite,
    provider: cultureops_green_tech::EnvironmentalProvider,
    parameter_code: &str,
    minimum_samples: usize,
) -> Result<SatelliteEnvironmentalCorrelation, EnvironmentalObservationRuntimeError<S::Error>>
where
    S: SessionAuthenticationPort,
{
    let AuthenticatedEnvironmentalContext {
        sessions,
        credential,
        store,
        sites,
    } = *query;
    if credential.is_empty() {
        return Err(EnvironmentalObservationRuntimeError::MissingCredential);
    }
    let context = sessions
        .authenticate(credential)
        .map_err(EnvironmentalObservationRuntimeError::Authentication)?;
    let scope = LocalStorageScope::from_context(&context);
    let transaction = store
        .begin_local(&scope)
        .map_err(EnvironmentalObservationRuntimeError::Storage)?;
    let observations = transaction
        .load_environmental_observations(sites)
        .map_err(EnvironmentalObservationRuntimeError::Storage)?;
    let products = transaction
        .list_satellite_ndvi_products_chronological()
        .map_err(EnvironmentalObservationRuntimeError::Storage)?;
    let pairs = observations.ndvi_environmental_pairs(site, &products, provider, parameter_code);
    let result = summarize_satellite_environmental_correlation(&pairs, minimum_samples)
        .map_err(EnvironmentalObservationRuntimeError::Analysis);
    transaction
        .commit()
        .map_err(EnvironmentalObservationRuntimeError::Storage)?;
    result
}

/// Computes NDMI/environment correlation from the authenticated user's persisted
/// NDMI scenes and observations. NDMI is a canopy-water proxy, not direct soil moisture.
pub fn summarize_authenticated_stored_ndmi_environmental_correlation<S>(
    query: &AuthenticatedEnvironmentalContext<'_, S>,
    site: &cultureops_green_tech::EnvironmentalSite,
    provider: cultureops_green_tech::EnvironmentalProvider,
    parameter_code: &str,
    minimum_samples: usize,
) -> Result<SatelliteEnvironmentalCorrelation, EnvironmentalObservationRuntimeError<S::Error>>
where
    S: SessionAuthenticationPort,
{
    let AuthenticatedEnvironmentalContext {
        sessions,
        credential,
        store,
        sites,
    } = *query;
    if credential.is_empty() {
        return Err(EnvironmentalObservationRuntimeError::MissingCredential);
    }
    let context = sessions
        .authenticate(credential)
        .map_err(EnvironmentalObservationRuntimeError::Authentication)?;
    let scope = LocalStorageScope::from_context(&context);
    let transaction = store
        .begin_local(&scope)
        .map_err(EnvironmentalObservationRuntimeError::Storage)?;
    let observations = transaction
        .load_environmental_observations(sites)
        .map_err(EnvironmentalObservationRuntimeError::Storage)?;
    let products = transaction
        .list_satellite_ndmi_products_chronological()
        .map_err(EnvironmentalObservationRuntimeError::Storage)?;
    let pairs = observations.ndmi_environmental_pairs(site, &products, provider, parameter_code);
    let result = summarize_satellite_environmental_correlation(&pairs, minimum_samples)
        .map_err(EnvironmentalObservationRuntimeError::Analysis);
    transaction
        .commit()
        .map_err(EnvironmentalObservationRuntimeError::Storage)?;
    result
}

/// Loads authenticated environmental evidence aligned to a satellite scene's
/// acquisition instant and WGS84 footprint. The registered site must fall inside
/// the footprint; observation quality and units are returned without alteration.
pub fn load_authenticated_environmental_evidence_for_satellite<S>(
    query: &AuthenticatedEnvironmentalContext<'_, S>,
    site: &cultureops_green_tech::EnvironmentalSite,
    footprint_wgs84: [f64; 4],
    provider: cultureops_green_tech::EnvironmentalProvider,
    parameter_code: &str,
    acquired_at: i64,
) -> Result<
    Vec<cultureops_green_tech::ExternalEnvironmentalObservation>,
    EnvironmentalObservationRuntimeError<S::Error>,
>
where
    S: SessionAuthenticationPort,
{
    let AuthenticatedEnvironmentalContext {
        sessions,
        credential,
        store,
        sites,
    } = *query;
    if credential.is_empty() {
        return Err(EnvironmentalObservationRuntimeError::MissingCredential);
    }
    let context = sessions
        .authenticate(credential)
        .map_err(EnvironmentalObservationRuntimeError::Authentication)?;
    let scope = LocalStorageScope::from_context(&context);
    let transaction = store
        .begin_local(&scope)
        .map_err(EnvironmentalObservationRuntimeError::Storage)?;
    let register = transaction
        .load_environmental_observations(sites)
        .map_err(EnvironmentalObservationRuntimeError::Storage)?;
    let evidence = register
        .observations_aligned_with_satellite_footprint(
            site,
            footprint_wgs84,
            provider,
            parameter_code,
            acquired_at,
        )
        .into_iter()
        .cloned()
        .collect();
    transaction
        .commit()
        .map_err(EnvironmentalObservationRuntimeError::Storage)?;
    Ok(evidence)
}

/// Loads authenticated observations aligned directly to an NDVI product.
pub fn load_authenticated_environmental_evidence_for_ndvi<S>(
    query: &AuthenticatedEnvironmentalContext<'_, S>,
    site: &cultureops_green_tech::EnvironmentalSite,
    product: &cultureops_green_tech::SatelliteNdviProduct,
    provider: cultureops_green_tech::EnvironmentalProvider,
    parameter_code: &str,
) -> Result<
    Vec<cultureops_green_tech::ExternalEnvironmentalObservation>,
    EnvironmentalObservationRuntimeError<S::Error>,
>
where
    S: SessionAuthenticationPort,
{
    let AuthenticatedEnvironmentalContext {
        sessions,
        credential,
        store,
        sites,
    } = *query;
    load_authenticated_environmental_evidence_for_satellite(
        &AuthenticatedEnvironmentalContext {
            sessions,
            credential,
            store,
            sites,
        },
        site,
        product.bbox_wgs84(),
        provider,
        parameter_code,
        product.acquired_at(),
    )
}

/// Loads authenticated observations aligned directly to an NDMI product.
/// NDMI is retained as a canopy-water proxy, not a direct soil-moisture measure.
pub fn load_authenticated_environmental_evidence_for_ndmi<S>(
    query: &AuthenticatedEnvironmentalContext<'_, S>,
    site: &cultureops_green_tech::EnvironmentalSite,
    product: &cultureops_green_tech::SatelliteNdmiProduct,
    provider: cultureops_green_tech::EnvironmentalProvider,
    parameter_code: &str,
) -> Result<
    Vec<cultureops_green_tech::ExternalEnvironmentalObservation>,
    EnvironmentalObservationRuntimeError<S::Error>,
>
where
    S: SessionAuthenticationPort,
{
    let AuthenticatedEnvironmentalContext {
        sessions,
        credential,
        store,
        sites,
    } = *query;
    load_authenticated_environmental_evidence_for_satellite(
        &AuthenticatedEnvironmentalContext {
            sessions,
            credential,
            store,
            sites,
        },
        site,
        product.bbox_wgs84(),
        provider,
        parameter_code,
        product.acquired_at(),
    )
}

/// Loads authenticated provider observations covering one acquisition instant.
pub fn load_authenticated_environmental_evidence_at<S>(
    query: &AuthenticatedEnvironmentalContext<'_, S>,
    location_id: &cultureops_green_tech::EnvironmentalLocationId,
    provider: cultureops_green_tech::EnvironmentalProvider,
    parameter_code: &str,
    timestamp: i64,
) -> Result<
    Vec<cultureops_green_tech::ExternalEnvironmentalObservation>,
    EnvironmentalObservationRuntimeError<S::Error>,
>
where
    S: SessionAuthenticationPort,
{
    let AuthenticatedEnvironmentalContext {
        sessions,
        credential,
        store,
        sites,
    } = *query;
    if credential.is_empty() {
        return Err(EnvironmentalObservationRuntimeError::MissingCredential);
    }
    let context = sessions
        .authenticate(credential)
        .map_err(EnvironmentalObservationRuntimeError::Authentication)?;
    let scope = LocalStorageScope::from_context(&context);
    let transaction = store
        .begin_local(&scope)
        .map_err(EnvironmentalObservationRuntimeError::Storage)?;
    let register = transaction
        .load_environmental_observations(sites)
        .map_err(EnvironmentalObservationRuntimeError::Storage)?;
    let evidence = register
        .observations_covering_timestamp(location_id, provider, parameter_code, timestamp)
        .into_iter()
        .cloned()
        .collect();
    transaction
        .commit()
        .map_err(EnvironmentalObservationRuntimeError::Storage)?;
    Ok(evidence)
}

/// Loads the authenticated user's observations and revalidates their site references.
pub fn load_authenticated_environmental_observations<S>(
    sessions: &S,
    credential: &SessionCredential,
    store: &SqliteLocalStore,
    sites: &EnvironmentalSiteRegister,
) -> Result<EnvironmentalObservationRegister, EnvironmentalObservationRuntimeError<S::Error>>
where
    S: SessionAuthenticationPort,
{
    if credential.is_empty() {
        return Err(EnvironmentalObservationRuntimeError::MissingCredential);
    }
    let context = sessions
        .authenticate(credential)
        .map_err(EnvironmentalObservationRuntimeError::Authentication)?;
    let scope = LocalStorageScope::from_context(&context);
    let transaction = store
        .begin_local(&scope)
        .map_err(EnvironmentalObservationRuntimeError::Storage)?;
    let register = transaction
        .load_environmental_observations(sites)
        .map_err(EnvironmentalObservationRuntimeError::Storage)?;
    transaction
        .commit()
        .map_err(EnvironmentalObservationRuntimeError::Storage)?;
    Ok(register)
}

#[cfg(test)]
mod tests {
    use super::*;
    use cultureops_core::{ApplicationContext, OrganizationId, RequestId, UserId};
    use cultureops_green_tech::{
        EnvironmentalLocationId, EnvironmentalObservationId, EnvironmentalObservationKind,
        EnvironmentalProvider, EnvironmentalQuality, EnvironmentalSite,
        ExternalEnvironmentalObservation,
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

    #[test]
    fn authenticated_satellite_correlation_rejects_missing_pairs_without_leaking_scope() {
        use std::sync::atomic::{AtomicU64, Ordering};
        static NEXT_DATABASE: AtomicU64 = AtomicU64::new(0);
        let path = std::env::temp_dir().join(format!(
            "green-tech-correlation-{}-{}.sqlite",
            std::process::id(),
            NEXT_DATABASE.fetch_add(1, Ordering::Relaxed)
        ));
        let store = SqliteLocalStore::open(&path).unwrap();
        let context = ApplicationContext::new(
            UserId::parse("correlation-user").unwrap(),
            OrganizationId::parse("correlation-org").unwrap(),
            RequestId::parse("correlation-request").unwrap(),
        );
        let sessions = Sessions(context);
        let credential = SessionCredential::new("ok");
        let site = EnvironmentalSite::new(
            EnvironmentalLocationId::parse("correlation-plot").unwrap(),
            "Correlation plot",
            36.75,
            3.05,
            None,
        )
        .unwrap();
        let sites = EnvironmentalSiteRegister::new(vec![site.clone()]).unwrap();

        let result = summarize_authenticated_ndvi_environmental_correlation(
            &AuthenticatedEnvironmentalContext {
                sessions: &sessions,
                credential: &credential,
                store: &store,
                sites: &sites,
            },
            &site,
            &[],
            EnvironmentalProvider::NasaPower,
            "PRECTOTCORR",
            3,
        );
        assert!(matches!(
            result,
            Err(EnvironmentalObservationRuntimeError::Analysis(
                SatelliteEnvironmentalCorrelationError::InsufficientSamples
            ))
        ));

        let missing_credential = SessionCredential::new("");
        let unauthorized = summarize_authenticated_ndmi_environmental_correlation(
            &AuthenticatedEnvironmentalContext {
                sessions: &sessions,
                credential: &missing_credential,
                store: &store,
                sites: &sites,
            },
            &site,
            &[],
            EnvironmentalProvider::NasaPower,
            "PRECTOTCORR",
            3,
        );
        assert!(matches!(
            unauthorized,
            Err(EnvironmentalObservationRuntimeError::MissingCredential)
        ));

        drop(store);
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn stored_satellite_correlation_reads_only_authenticated_scope_and_reports_empty_pair_set() {
        use std::sync::atomic::{AtomicU64, Ordering};
        static NEXT_DATABASE: AtomicU64 = AtomicU64::new(0);
        let path = std::env::temp_dir().join(format!(
            "green-tech-stored-correlation-{}-{}.sqlite",
            std::process::id(),
            NEXT_DATABASE.fetch_add(1, Ordering::Relaxed)
        ));
        let store = SqliteLocalStore::open(&path).unwrap();
        let context = ApplicationContext::new(
            UserId::parse("stored-correlation-user").unwrap(),
            OrganizationId::parse("stored-correlation-org").unwrap(),
            RequestId::parse("stored-correlation-request").unwrap(),
        );
        let sessions = Sessions(context);
        let credential = SessionCredential::new("ok");
        let site = EnvironmentalSite::new(
            EnvironmentalLocationId::parse("stored-correlation-plot").unwrap(),
            "Stored correlation plot",
            36.75,
            3.05,
            None,
        )
        .unwrap();
        let sites = EnvironmentalSiteRegister::new(vec![site.clone()]).unwrap();

        let ndvi = summarize_authenticated_stored_ndvi_environmental_correlation(
            &AuthenticatedEnvironmentalContext {
                sessions: &sessions,
                credential: &credential,
                store: &store,
                sites: &sites,
            },
            &site,
            EnvironmentalProvider::NasaPower,
            "PRECTOTCORR",
            3,
        );
        assert!(matches!(
            ndvi,
            Err(EnvironmentalObservationRuntimeError::Analysis(
                SatelliteEnvironmentalCorrelationError::InsufficientSamples
            ))
        ));

        let ndmi = summarize_authenticated_stored_ndmi_environmental_correlation(
            &AuthenticatedEnvironmentalContext {
                sessions: &sessions,
                credential: &credential,
                store: &store,
                sites: &sites,
            },
            &site,
            EnvironmentalProvider::NasaPower,
            "PRECTOTCORR",
            3,
        );
        assert!(matches!(
            ndmi,
            Err(EnvironmentalObservationRuntimeError::Analysis(
                SatelliteEnvironmentalCorrelationError::InsufficientSamples
            ))
        ));

        drop(store);
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn authenticated_observation_batch_round_trips_and_stays_user_scoped() {
        use std::sync::atomic::{AtomicU64, Ordering};
        static NEXT_DATABASE: AtomicU64 = AtomicU64::new(0);
        let path = std::env::temp_dir().join(format!(
            "green-tech-observations-{}-{}.sqlite",
            std::process::id(),
            NEXT_DATABASE.fetch_add(1, Ordering::Relaxed)
        ));
        let store = SqliteLocalStore::open(&path).unwrap();
        let context = ApplicationContext::new(
            UserId::parse("env-user").unwrap(),
            OrganizationId::parse("env-org").unwrap(),
            RequestId::parse("env-request").unwrap(),
        );
        let sessions = Sessions(context);
        let credential = SessionCredential::new("ok");
        let sites = EnvironmentalSiteRegister::new(vec![EnvironmentalSite::new(
            EnvironmentalLocationId::parse("plot-1").unwrap(),
            "Plot 1",
            36.75,
            3.05,
            None,
        )
        .unwrap()])
        .unwrap();
        let observation = ExternalEnvironmentalObservation::new(
            EnvironmentalObservationId::parse("nasa-power-1").unwrap(),
            EnvironmentalLocationId::parse("plot-1").unwrap(),
            EnvironmentalProvider::NasaPower,
            "power-daily",
            "PRECTOTCORR",
            2.5,
            "mm",
            1_700_000_000,
            1_700_086_400,
            1_700_100_000,
            Some(25_000.0),
            EnvironmentalObservationKind::GriddedEstimate,
            EnvironmentalQuality::Accepted,
            "https://power.larc.nasa.gov/api/",
        )
        .unwrap();
        let register = EnvironmentalObservationRegister::new(vec![observation], &sites).unwrap();

        upsert_authenticated_environmental_observations(
            &sessions,
            &credential,
            &store,
            &sites,
            &register,
        )
        .unwrap();
        let restored =
            load_authenticated_environmental_observations(&sessions, &credential, &store, &sites)
                .unwrap();
        assert_eq!(restored.observations().len(), 1);
        assert_eq!(
            restored.observations()[0].provider(),
            EnvironmentalProvider::NasaPower
        );
        assert_eq!(
            restored.observations()[0].source_url(),
            "https://power.larc.nasa.gov/api/"
        );
        let windowed = load_authenticated_environmental_series_in_window(
            &AuthenticatedEnvironmentalContext {
                sessions: &sessions,
                credential: &credential,
                store: &store,
                sites: &sites,
            },
            &EnvironmentalLocationId::parse("plot-1").unwrap(),
            EnvironmentalProvider::NasaPower,
            "PRECTOTCORR",
            1_700_086_400,
            1_700_086_400,
        )
        .unwrap();
        assert_eq!(windowed.len(), 1);
        assert_eq!(windowed[0].unit_code(), "mm");

        let at_acquisition = load_authenticated_environmental_evidence_at(
            &AuthenticatedEnvironmentalContext {
                sessions: &sessions,
                credential: &credential,
                store: &store,
                sites: &sites,
            },
            &EnvironmentalLocationId::parse("plot-1").unwrap(),
            EnvironmentalProvider::NasaPower,
            "PRECTOTCORR",
            1_700_086_400,
        )
        .unwrap();
        assert_eq!(at_acquisition.len(), 1);
        assert_eq!(at_acquisition[0].id().as_str(), "nasa-power-1");
        assert_eq!(at_acquisition[0].unit_code(), "mm");
        let outside_interval = load_authenticated_environmental_evidence_at(
            &AuthenticatedEnvironmentalContext {
                sessions: &sessions,
                credential: &credential,
                store: &store,
                sites: &sites,
            },
            &EnvironmentalLocationId::parse("plot-1").unwrap(),
            EnvironmentalProvider::NasaPower,
            "PRECTOTCORR",
            1_700_086_401,
        )
        .unwrap();
        assert!(outside_interval.is_empty());

        let aligned = load_authenticated_environmental_evidence_for_satellite(
            &AuthenticatedEnvironmentalContext {
                sessions: &sessions,
                credential: &credential,
                store: &store,
                sites: &sites,
            },
            sites
                .site(&EnvironmentalLocationId::parse("plot-1").unwrap())
                .unwrap(),
            [3.0, 36.7, 3.1, 36.8],
            EnvironmentalProvider::NasaPower,
            "PRECTOTCORR",
            1_700_086_400,
        )
        .unwrap();
        assert_eq!(aligned.len(), 1);
        assert_eq!(aligned[0].id().as_str(), "nasa-power-1");
        let outside_footprint = load_authenticated_environmental_evidence_for_satellite(
            &AuthenticatedEnvironmentalContext {
                sessions: &sessions,
                credential: &credential,
                store: &store,
                sites: &sites,
            },
            sites
                .site(&EnvironmentalLocationId::parse("plot-1").unwrap())
                .unwrap(),
            [3.1, 36.7, 3.2, 36.8],
            EnvironmentalProvider::NasaPower,
            "PRECTOTCORR",
            1_700_086_400,
        )
        .unwrap();
        assert!(outside_footprint.is_empty());

        let other_context = ApplicationContext::new(
            UserId::parse("env-user-2").unwrap(),
            OrganizationId::parse("env-org").unwrap(),
            RequestId::parse("env-request-2").unwrap(),
        );
        let other_sessions = Sessions(other_context);
        let other_user_records = load_authenticated_environmental_observations(
            &other_sessions,
            &credential,
            &store,
            &sites,
        )
        .unwrap();
        assert!(other_user_records.observations().is_empty());

        drop(store);
        let _ = std::fs::remove_file(path);
    }
    #[test]
    fn authenticated_fao56_series_is_built_from_accepted_persisted_nasa_power_values() {
        use std::sync::atomic::{AtomicU64, Ordering};
        static NEXT_DATABASE: AtomicU64 = AtomicU64::new(0);
        let path = std::env::temp_dir().join(format!(
            "green-tech-fao56-{}-{}.sqlite",
            std::process::id(),
            NEXT_DATABASE.fetch_add(1, Ordering::Relaxed)
        ));
        let store = SqliteLocalStore::open(&path).unwrap();
        let context = ApplicationContext::new(
            UserId::parse("fao56-user").unwrap(),
            OrganizationId::parse("fao56-org").unwrap(),
            RequestId::parse("fao56-request").unwrap(),
        );
        let sessions = Sessions(context);
        let credential = SessionCredential::new("ok");
        let site = EnvironmentalSite::new(
            EnvironmentalLocationId::parse("fao56-field").unwrap(),
            "FAO56 field",
            36.75,
            3.05,
            Some(100.0),
        )
        .unwrap();
        let sites = EnvironmentalSiteRegister::new(vec![site.clone()]).unwrap();
        let observed_from = 1_782_691_200_i64;
        let records = [
            ("T2M", "C", 24.0),
            ("T2M_MIN", "C", 17.0),
            ("T2M_MAX", "C", 30.0),
            ("RH2M", "%", 55.0),
            ("WS10M", "m/s", 2.0),
            ("ALLSKY_SFC_SW_DWN", "kW-hr/m^2/day", 6.0),
        ]
        .into_iter()
        .enumerate()
        .map(|(index, (parameter, unit, value))| {
            ExternalEnvironmentalObservation::new(
                EnvironmentalObservationId::parse(format!("fao56-{index}")).unwrap(),
                EnvironmentalLocationId::parse("fao56-field").unwrap(),
                EnvironmentalProvider::NasaPower,
                "POWER",
                parameter,
                value,
                unit,
                observed_from,
                observed_from + 86_400,
                observed_from + 90_000,
                Some(25_000.0),
                EnvironmentalObservationKind::GriddedEstimate,
                EnvironmentalQuality::Accepted,
                "https://power.larc.nasa.gov/api/",
            )
            .unwrap()
        })
        .collect::<Vec<_>>();
        let register = EnvironmentalObservationRegister::new(records, &sites).unwrap();
        upsert_authenticated_environmental_observations(
            &sessions,
            &credential,
            &store,
            &sites,
            &register,
        )
        .unwrap();

        let series = load_authenticated_nasa_power_fao56_series(
            &sessions,
            &credential,
            &store,
            &sites,
            &site,
        )
        .unwrap();
        assert_eq!(series.day_count(), 1);
        assert!(series.reference_et0_mm_day().unwrap()[0] > 0.0);

        drop(store);
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn authenticated_nasa_power_weather_and_rainfall_feed_root_zone_water_balance() {
        use std::sync::atomic::{AtomicU64, Ordering};
        static NEXT_DATABASE: AtomicU64 = AtomicU64::new(0);
        let path = std::env::temp_dir().join(format!(
            "green-tech-crop-water-balance-{}-{}.sqlite",
            std::process::id(),
            NEXT_DATABASE.fetch_add(1, Ordering::Relaxed)
        ));
        let store = SqliteLocalStore::open(&path).unwrap();
        let context = ApplicationContext::new(
            UserId::parse("crop-water-user").unwrap(),
            OrganizationId::parse("crop-water-org").unwrap(),
            RequestId::parse("crop-water-request").unwrap(),
        );
        let sessions = Sessions(context);
        let credential = SessionCredential::new("ok");
        let site = EnvironmentalSite::new(
            EnvironmentalLocationId::parse("crop-water-field").unwrap(),
            "Crop water field",
            36.75,
            3.05,
            Some(100.0),
        )
        .unwrap();
        let sites = EnvironmentalSiteRegister::new(vec![site.clone()]).unwrap();
        let observed_from = 1_782_691_200_i64;
        let records = [
            ("T2M", "C", 24.0),
            ("T2M_MIN", "C", 17.0),
            ("T2M_MAX", "C", 30.0),
            ("RH2M", "%", 55.0),
            ("WS10M", "m/s", 2.0),
            ("ALLSKY_SFC_SW_DWN", "kW-hr/m^2/day", 6.0),
            ("PRECTOTCORR", "mm/day", 4.0),
        ]
        .into_iter()
        .enumerate()
        .map(|(index, (parameter, unit, value))| {
            ExternalEnvironmentalObservation::new(
                EnvironmentalObservationId::parse(format!("crop-water-{index}")).unwrap(),
                EnvironmentalLocationId::parse("crop-water-field").unwrap(),
                EnvironmentalProvider::NasaPower,
                "POWER",
                parameter,
                value,
                unit,
                observed_from,
                observed_from + 86_400,
                observed_from + 90_000,
                Some(25_000.0),
                EnvironmentalObservationKind::GriddedEstimate,
                EnvironmentalQuality::Accepted,
                "https://power.larc.nasa.gov/api/",
            )
            .unwrap()
        })
        .collect::<Vec<_>>();
        let register = EnvironmentalObservationRegister::new(records, &sites).unwrap();
        upsert_authenticated_environmental_observations(
            &sessions,
            &credential,
            &store,
            &sites,
            &register,
        )
        .unwrap();

        let duplicate_management = [
            DailyWaterManagementInput::new("20260629", 2.0, 0.0, 0.0),
            DailyWaterManagementInput::new("20260629", 1.0, 0.0, 0.0),
        ];
        assert!(matches!(
            load_authenticated_nasa_power_crop_water_balance(
                &sessions,
                &credential,
                &store,
                &sites,
                &site,
                1.15,
                &duplicate_management,
            ),
            Err(EnvironmentalObservationRuntimeError::WaterBalance(
                NasaPowerWaterBalanceError::DuplicateDate
            ))
        ));

        let water = load_authenticated_nasa_power_crop_water_balance(
            &sessions,
            &credential,
            &store,
            &sites,
            &site,
            1.15,
            &[DailyWaterManagementInput::new("20260629", 2.0, 0.0, 0.0)],
        )
        .unwrap();
        assert_eq!(water.day_count(), 1);
        assert_eq!(water.dates()[0], "20260629");
        let stress = water
            .assess_root_zone_stress(50.0, 0.30, 0.10, 600.0, 0.5)
            .unwrap();
        assert_eq!(stress.day_count(), 1);
        assert_eq!(stress.dates(), vec!["20260629"]);

        drop(store);
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn fao56_pipeline_does_not_use_suspect_weather_observations() {
        use std::sync::atomic::{AtomicU64, Ordering};
        static NEXT_DATABASE: AtomicU64 = AtomicU64::new(0);
        let path = std::env::temp_dir().join(format!(
            "green-tech-fao56-quality-{}-{}.sqlite",
            std::process::id(),
            NEXT_DATABASE.fetch_add(1, Ordering::Relaxed)
        ));
        let store = SqliteLocalStore::open(&path).unwrap();
        let context = ApplicationContext::new(
            UserId::parse("fao56-quality-user").unwrap(),
            OrganizationId::parse("fao56-quality-org").unwrap(),
            RequestId::parse("fao56-quality-request").unwrap(),
        );
        let sessions = Sessions(context);
        let credential = SessionCredential::new("ok");
        let site = EnvironmentalSite::new(
            EnvironmentalLocationId::parse("fao56-quality-field").unwrap(),
            "FAO56 quality field",
            36.75,
            3.05,
            Some(100.0),
        )
        .unwrap();
        let sites = EnvironmentalSiteRegister::new(vec![site.clone()]).unwrap();
        let observed_from = 1_782_691_200_i64;
        let records = [
            ("T2M", "C", 24.0, EnvironmentalQuality::Suspect),
            ("T2M_MIN", "C", 17.0, EnvironmentalQuality::Accepted),
            ("T2M_MAX", "C", 30.0, EnvironmentalQuality::Accepted),
            ("RH2M", "%", 55.0, EnvironmentalQuality::Accepted),
            ("WS10M", "m/s", 2.0, EnvironmentalQuality::Accepted),
            (
                "ALLSKY_SFC_SW_DWN",
                "kW-hr/m^2/day",
                6.0,
                EnvironmentalQuality::Accepted,
            ),
        ]
        .into_iter()
        .enumerate()
        .map(|(index, (parameter, unit, value, quality))| {
            ExternalEnvironmentalObservation::new(
                EnvironmentalObservationId::parse(format!("fao56-quality-{index}")).unwrap(),
                EnvironmentalLocationId::parse("fao56-quality-field").unwrap(),
                EnvironmentalProvider::NasaPower,
                "POWER",
                parameter,
                value,
                unit,
                observed_from,
                observed_from + 86_400,
                observed_from + 90_000,
                Some(25_000.0),
                EnvironmentalObservationKind::GriddedEstimate,
                quality,
                "https://power.larc.nasa.gov/api/",
            )
            .unwrap()
        })
        .collect::<Vec<_>>();
        let register = EnvironmentalObservationRegister::new(records, &sites).unwrap();
        upsert_authenticated_environmental_observations(
            &sessions,
            &credential,
            &store,
            &sites,
            &register,
        )
        .unwrap();

        let result = load_authenticated_nasa_power_fao56_series(
            &sessions,
            &credential,
            &store,
            &sites,
            &site,
        );
        assert!(matches!(
            result,
            Err(EnvironmentalObservationRuntimeError::Fao56(
                NasaPowerFao56Error::MissingParameter
            ))
        ));

        drop(store);
        let _ = std::fs::remove_file(path);
    }
    #[test]
    fn nasa_power_analyses_reject_site_metadata_that_differs_from_registered_site() {
        use std::sync::atomic::{AtomicU64, Ordering};
        static NEXT_DATABASE: AtomicU64 = AtomicU64::new(0);
        let path = std::env::temp_dir().join(format!(
            "green-tech-unregistered-site-{}-{}.sqlite",
            std::process::id(),
            NEXT_DATABASE.fetch_add(1, Ordering::Relaxed)
        ));
        let store = SqliteLocalStore::open(&path).unwrap();
        let context = ApplicationContext::new(
            UserId::parse("unregistered-site-user").unwrap(),
            OrganizationId::parse("unregistered-site-org").unwrap(),
            RequestId::parse("unregistered-site-request").unwrap(),
        );
        let sessions = Sessions(context);
        let credential = SessionCredential::new("ok");
        let registered = EnvironmentalSite::new(
            EnvironmentalLocationId::parse("registered-field").unwrap(),
            "Registered field",
            36.75,
            3.05,
            Some(100.0),
        )
        .unwrap();
        let sites = EnvironmentalSiteRegister::new(vec![registered]).unwrap();
        let forged = EnvironmentalSite::new(
            EnvironmentalLocationId::parse("registered-field").unwrap(),
            "Registered field",
            40.0,
            4.0,
            Some(900.0),
        )
        .unwrap();

        assert!(matches!(
            load_authenticated_nasa_power_fao56_series(
                &sessions,
                &credential,
                &store,
                &sites,
                &forged
            ),
            Err(EnvironmentalObservationRuntimeError::UnknownSite)
        ));
        assert!(matches!(
            load_authenticated_nasa_power_crop_water_balance(
                &sessions,
                &credential,
                &store,
                &sites,
                &forged,
                1.0,
                &[],
            ),
            Err(EnvironmentalObservationRuntimeError::UnknownSite)
        ));

        drop(store);
        let _ = std::fs::remove_file(path);
    }
    #[test]
    fn restores_nasa_power_parameter_and_unit_from_provider_metadata() {
        let observation = ExternalEnvironmentalObservation::new(
            EnvironmentalObservationId::parse("normalized-power").unwrap(),
            EnvironmentalLocationId::parse("normalized-field").unwrap(),
            EnvironmentalProvider::NasaPower,
            "POWER_DAILY_AGRO",
            "wind_speed_mean",
            2.0,
            "m/s",
            1_782_691_200,
            1_782_777_600,
            1_782_780_000,
            Some(55_000.0),
            EnvironmentalObservationKind::GriddedEstimate,
            EnvironmentalQuality::Accepted,
            "https://power.larc.nasa.gov/api/",
        )
        .unwrap()
        .with_source_metadata_json(r#"{"source_parameter":"WS2M"}"#)
        .unwrap();
        assert_eq!(
            nasa_power_daily_parameter(&observation),
            Some(("WS2M".to_owned(), "m/s".to_owned()))
        );

        let solar = ExternalEnvironmentalObservation::new(
            EnvironmentalObservationId::parse("normalized-solar").unwrap(),
            EnvironmentalLocationId::parse("normalized-field").unwrap(),
            EnvironmentalProvider::NasaPower,
            "POWER_DAILY_AGRO",
            "solar_radiation_all_sky",
            6.0,
            "kWh/m2/day",
            1_782_691_200,
            1_782_777_600,
            1_782_780_000,
            Some(111_000.0),
            EnvironmentalObservationKind::GriddedEstimate,
            EnvironmentalQuality::Accepted,
            "https://power.larc.nasa.gov/api/",
        )
        .unwrap()
        .with_source_metadata_json(r#"{"source_parameter":"ALLSKY_SFC_SW_DWN"}"#)
        .unwrap();
        assert_eq!(
            nasa_power_daily_parameter(&solar),
            Some((
                "ALLSKY_SFC_SW_DWN".to_owned(),
                "kW-hr/m^2/day".to_owned()
            ))
        );
    }


}
