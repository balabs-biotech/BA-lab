//! Authenticated runtime composition for daily root-zone evidence.

use cultureops_core::{
    ApplicationTransaction, LocalStorageScope, SessionAuthenticationPort, SessionCredential,
};
use cultureops_green_tech::{
    CanopyMoistureEvidenceSeries, EnvironmentalSite, EnvironmentalSiteRegister,
    NasaPowerRootZoneStressSeries, SoilSensorEvidence, SoilSensorEvidenceSeries,
    WaterEvidenceError, WaterStressEvidenceTimeline,
};
use cultureops_storage_sqlite::{SqliteLocalStore, SqliteStorageError};

#[derive(Clone, Copy)]
pub struct AuthenticatedEnvironmentalRuntime<'a, S> {
    pub sessions: &'a S,
    pub credential: &'a SessionCredential,
    pub store: &'a SqliteLocalStore,
    pub sites: &'a EnvironmentalSiteRegister,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SoilMoistureTelemetrySelection<'a> {
    pub sensor_id: &'a str,
    pub parameter_code: &'a str,
    pub unit_code: &'a str,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct WaterStressEvidencePolicy {
    pub maximum_age_seconds: i64,
    pub sensor_tolerance_m3_m3: f64,
}

pub struct WaterStressEvidenceRequest<'a> {
    pub site: &'a EnvironmentalSite,
    pub root_zone: &'a NasaPowerRootZoneStressSeries,
    pub telemetry_selection: SoilMoistureTelemetrySelection<'a>,
    pub policy: WaterStressEvidencePolicy,
}

#[derive(Debug)]
pub enum WaterStressEvidenceRuntimeError<E> {
    MissingCredential,
    Authentication(E),
    Storage(SqliteStorageError),
    UnknownSite,
    Evidence(WaterEvidenceError),
}

/// Builds the daily evidence timeline from the authenticated user's persisted
/// soil telemetry and stored Sentinel-2 NDMI products. Sensor parameter and
/// unit are explicit: arbitrary telemetry is never interpreted as soil water.
pub fn load_authenticated_water_stress_evidence_timeline<S>(
    runtime: AuthenticatedEnvironmentalRuntime<'_, S>,
    request: WaterStressEvidenceRequest<'_>,
) -> Result<WaterStressEvidenceTimeline, WaterStressEvidenceRuntimeError<S::Error>>
where
    S: SessionAuthenticationPort,
{
    let AuthenticatedEnvironmentalRuntime {
        sessions,
        credential,
        store,
        sites,
    } = runtime;
    let WaterStressEvidenceRequest {
        site,
        root_zone,
        telemetry_selection,
        policy,
    } = request;
    if credential.is_empty() {
        return Err(WaterStressEvidenceRuntimeError::MissingCredential);
    }
    let canonical_site = sites
        .site(site.id())
        .map_err(|_| WaterStressEvidenceRuntimeError::UnknownSite)?;
    if canonical_site != site {
        return Err(WaterStressEvidenceRuntimeError::UnknownSite);
    }

    let context = sessions
        .authenticate(credential)
        .map_err(WaterStressEvidenceRuntimeError::Authentication)?;
    let scope = LocalStorageScope::from_context(&context);
    let transaction = store
        .begin_local(&scope)
        .map_err(WaterStressEvidenceRuntimeError::Storage)?;
    let sensors = transaction
        .load_environmental_sensors(sites)
        .map_err(WaterStressEvidenceRuntimeError::Storage)?;
    let telemetry = transaction
        .load_environmental_telemetry(&sensors)
        .map_err(WaterStressEvidenceRuntimeError::Storage)?;
    let ndmi_products = transaction
        .list_satellite_ndmi_products_chronological()
        .map_err(WaterStressEvidenceRuntimeError::Storage)?;
    transaction
        .commit()
        .map_err(WaterStressEvidenceRuntimeError::Storage)?;

    let sensor_ids = sensors
        .sensors()
        .iter()
        .filter(|sensor| sensor.site_id() == site.id())
        .filter(|sensor| sensor.id().as_str() == telemetry_selection.sensor_id)
        .filter(|sensor| {
            sensor
                .parameter_codes()
                .iter()
                .any(|code| code == telemetry_selection.parameter_code)
        })
        .map(|sensor| sensor.id().as_str())
        .collect::<Vec<_>>();
    let mut soil_observations = telemetry
        .readings()
        .iter()
        .filter(|reading| {
            sensor_ids.contains(&reading.sensor_id().as_str())
                && reading.parameter_code() == telemetry_selection.parameter_code
                && reading.unit_code() == telemetry_selection.unit_code
        })
        .map(|reading| {
            SoilSensorEvidence::new(reading.observed_at(), reading.value())
                .map_err(WaterStressEvidenceRuntimeError::Evidence)
        })
        .collect::<Result<Vec<_>, _>>()?;
    soil_observations.sort_by_key(SoilSensorEvidence::observed_at);
    let soil_series = if soil_observations.is_empty() {
        None
    } else {
        Some(
            SoilSensorEvidenceSeries::new(soil_observations)
                .map_err(WaterStressEvidenceRuntimeError::Evidence)?,
        )
    };

    let site_ndmi = ndmi_products
        .into_iter()
        .filter(|product| {
            let [west, south, east, north] = product.bbox_wgs84();
            (west..=east).contains(&site.longitude()) && (south..=north).contains(&site.latitude())
        })
        .collect::<Vec<_>>();
    let canopy_series = if site_ndmi.is_empty() {
        None
    } else {
        Some(
            CanopyMoistureEvidenceSeries::from_products(&site_ndmi)
                .map_err(WaterStressEvidenceRuntimeError::Evidence)?,
        )
    };

    WaterStressEvidenceTimeline::from_root_zone_series(
        root_zone,
        soil_series.as_ref(),
        canopy_series.as_ref(),
        policy.maximum_age_seconds,
        policy.sensor_tolerance_m3_m3,
    )
    .map_err(WaterStressEvidenceRuntimeError::Evidence)
}

#[cfg(test)]
mod tests {
    use super::*;
    use cultureops_core::{
        ApplicationContext, ApplicationTransaction, OrganizationId, RequestId, UserId,
    };
    use cultureops_green_tech::{
        DailyWaterBalanceInputs, EnvironmentalLocationId, EnvironmentalSensor,
        EnvironmentalSensorRegister, EnvironmentalTelemetry, EnvironmentalTelemetryRegister,
        NasaPowerDailyValue, NasaPowerWaterBalanceSeries,
    };
    use std::sync::atomic::{AtomicU64, Ordering};

    static NEXT_DATABASE: AtomicU64 = AtomicU64::new(0);

    struct Sessions(ApplicationContext);

    impl SessionAuthenticationPort for Sessions {
        type Error = &'static str;

        fn authenticate(
            &self,
            credential: &SessionCredential,
        ) -> Result<ApplicationContext, Self::Error> {
            if credential.expose_to_authenticator() == "verified" {
                Ok(self.0.clone())
            } else {
                Err("invalid session")
            }
        }
    }

    fn site_register() -> (EnvironmentalSite, EnvironmentalSiteRegister) {
        let site = EnvironmentalSite::new(
            EnvironmentalLocationId::parse("water-runtime-field").unwrap(),
            "Water runtime field",
            36.75,
            3.05,
            Some(120.0),
        )
        .unwrap();
        let sites = EnvironmentalSiteRegister::new(vec![site.clone()]).unwrap();
        (site, sites)
    }

    fn root_zone_series() -> NasaPowerRootZoneStressSeries {
        let precipitation = [NasaPowerDailyValue::from_observation(
            "20260101",
            "PRECTOTCORR",
            "mm/day",
            Some(4.0),
        )];
        NasaPowerWaterBalanceSeries::from_daily_values(
            &precipitation,
            &[DailyWaterBalanceInputs::new("20260101", 0.0, 0.0, 0.0, 3.0)],
        )
        .unwrap()
        .assess_root_zone_stress(50.0, 0.30, 0.10, 600.0, 0.5)
        .unwrap()
    }

    #[test]
    fn authenticated_timeline_uses_persisted_site_soil_telemetry() {
        let path = std::env::temp_dir().join(format!(
            "cultureops-water-evidence-runtime-{}-{}.sqlite",
            std::process::id(),
            NEXT_DATABASE.fetch_add(1, Ordering::Relaxed)
        ));
        let store = SqliteLocalStore::open(&path).unwrap();
        let context = ApplicationContext::new(
            UserId::parse("water-runtime-user").unwrap(),
            OrganizationId::parse("water-runtime-org").unwrap(),
            RequestId::parse("water-runtime-request").unwrap(),
        );
        let sessions = Sessions(context.clone());
        let credential = SessionCredential::new("verified");
        let (site, sites) = site_register();
        let scope = LocalStorageScope::from_context(&context);
        let sensor = EnvironmentalSensor::new(
            "root-zone-probe",
            site.id().clone(),
            "soil-moisture-probe",
            vec!["soil_moisture_vwc".to_owned()],
            0,
            None,
        )
        .unwrap();
        let sensors = EnvironmentalSensorRegister::new(vec![sensor], &sites).unwrap();
        let reading = EnvironmentalTelemetry::new(
            "root-zone-reading",
            "root-zone-probe",
            "soil_moisture_vwc",
            0.16,
            "m3/m3",
            1_767_268_800,
        )
        .unwrap();
        let telemetry = EnvironmentalTelemetryRegister::new(vec![reading], &sensors).unwrap();
        let mut seed = store.begin_local(&scope).unwrap();
        seed.save_environmental_sensors(&sensors).unwrap();
        seed.save_environmental_telemetry(&telemetry).unwrap();
        seed.commit().unwrap();

        let timeline = load_authenticated_water_stress_evidence_timeline(
            AuthenticatedEnvironmentalRuntime {
                sessions: &sessions,
                credential: &credential,
                store: &store,
                sites: &sites,
            },
            WaterStressEvidenceRequest {
                site: &site,
                root_zone: &root_zone_series(),
                telemetry_selection: SoilMoistureTelemetrySelection {
                    sensor_id: "root-zone-probe",
                    parameter_code: "soil_moisture_vwc",
                    unit_code: "m3/m3",
                },
                policy: WaterStressEvidencePolicy {
                    maximum_age_seconds: 86_400,
                    sensor_tolerance_m3_m3: 0.01,
                },
            },
        )
        .unwrap();

        assert_eq!(timeline.day_count(), 1);
        assert_eq!(
            timeline.days()[0].evidence().sensor_observed_at(),
            Some(1_767_268_800)
        );
        assert_eq!(
            timeline.days()[0].evidence().sensor_water_content_m3_m3(),
            Some(0.16)
        );

        drop(store);
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn authenticated_timeline_does_not_interpret_unrelated_sensor_parameters_as_soil_water() {
        let path = std::env::temp_dir().join(format!(
            "cultureops-water-evidence-empty-{}-{}.sqlite",
            std::process::id(),
            NEXT_DATABASE.fetch_add(1, Ordering::Relaxed)
        ));
        let store = SqliteLocalStore::open(&path).unwrap();
        let context = ApplicationContext::new(
            UserId::parse("water-empty-user").unwrap(),
            OrganizationId::parse("water-empty-org").unwrap(),
            RequestId::parse("water-empty-request").unwrap(),
        );
        let sessions = Sessions(context);
        let credential = SessionCredential::new("verified");
        let (site, sites) = site_register();
        let sensor = EnvironmentalSensor::new(
            "root-zone-probe",
            site.id().clone(),
            "combined-field-probe",
            vec!["air_temperature".to_owned()],
            0,
            None,
        )
        .unwrap();
        let sensors = EnvironmentalSensorRegister::new(vec![sensor], &sites).unwrap();
        let reading = EnvironmentalTelemetry::new(
            "air-temperature-reading",
            "root-zone-probe",
            "air_temperature",
            24.0,
            "Cel",
            1_767_268_800,
        )
        .unwrap();
        let telemetry = EnvironmentalTelemetryRegister::new(vec![reading], &sensors).unwrap();
        let scope = LocalStorageScope::from_context(&sessions.0);
        let mut seed = store.begin_local(&scope).unwrap();
        seed.save_environmental_sensors(&sensors).unwrap();
        seed.save_environmental_telemetry(&telemetry).unwrap();
        seed.commit().unwrap();

        let timeline = load_authenticated_water_stress_evidence_timeline(
            AuthenticatedEnvironmentalRuntime {
                sessions: &sessions,
                credential: &credential,
                store: &store,
                sites: &sites,
            },
            WaterStressEvidenceRequest {
                site: &site,
                root_zone: &root_zone_series(),
                telemetry_selection: SoilMoistureTelemetrySelection {
                    sensor_id: "root-zone-probe",
                    parameter_code: "soil_moisture_vwc",
                    unit_code: "m3/m3",
                },
                policy: WaterStressEvidencePolicy {
                    maximum_age_seconds: 86_400,
                    sensor_tolerance_m3_m3: 0.01,
                },
            },
        )
        .unwrap();

        assert_eq!(timeline.day_count(), 1);
        assert_eq!(timeline.days()[0].evidence().sensor_observed_at(), None);
        assert_eq!(timeline.days()[0].evidence().satellite_acquired_at(), None);

        drop(store);
        let _ = std::fs::remove_file(path);
    }
}
