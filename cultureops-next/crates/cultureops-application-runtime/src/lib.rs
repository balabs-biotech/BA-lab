//! Authenticated application composition for provider-backed environmental context.

use cultureops_application_adapters::{
    ingest_and_upsert_persist_environmental_context, EnvironmentalIngestionPersistenceError,
};
use cultureops_core::{LocalStorageScope, SessionAuthenticationPort, SessionCredential};
use cultureops_green_tech::{
    EnvironmentalContextError, EnvironmentalContextQuery, EnvironmentalObservationRegister,
    EnvironmentalQueryError, EnvironmentalSiteRegister,
};
use cultureops_storage_sqlite::{SqliteLocalStore, SqliteStorageError};
use cultureops_supabase_adapter::{
    NasaPowerEdgeFunctionClient, NasaPowerEdgeFunctionError,
    SupabaseEdgeFunctionTransport, SupabaseEnvironmentalObservationReader,
    SupabaseNasaPowerEnvironmentalContextProvider, SupabaseNasaPowerProviderError,
    SupabaseRestTransport,
};

/// SQLite transaction phase that failed during local cache refresh.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum EnvironmentalRuntimeStorageStage {
    BeginRead,
    LoadCache,
    CommitRead,
    BeginWrite,
    UpsertObservations,
    CommitWrite,
}

/// A scoped local persistence failure with its exact transaction stage.
#[derive(Debug)]
pub struct EnvironmentalRuntimeStorageError {
    pub stage: EnvironmentalRuntimeStorageStage,
    pub source: SqliteStorageError,
}

/// Failure stages for authenticated NASA POWER refresh and local caching.
#[derive(Debug)]
pub enum EnvironmentalRuntimeError<AuthenticationError> {
    MissingCredential,
    Authentication(AuthenticationError),
    SiteNotRegistered(EnvironmentalContextError),
    ProviderConfiguration(NasaPowerEdgeFunctionError),
    Provider(SupabaseNasaPowerProviderError),
    Query(EnvironmentalQueryError),
    Register(EnvironmentalContextError),
    Storage(EnvironmentalRuntimeStorageError),
}

/// Validated local register after one authenticated remote refresh/read cycle.
#[derive(Clone, Debug, PartialEq)]
pub struct EnvironmentalContextRefreshResult {
    pub register: EnvironmentalObservationRegister,
    pub cached_observation_count: usize,
}

/// Authenticates the supplied session, refreshes NASA POWER through the existing
/// Edge Function, reads the RLS-protected rows, then atomically upserts the
/// validated register into the user's local SQLite scope.
///
/// Authentication is completed before any remote or local data operation.
/// The user and organization scope is derived exclusively from the authenticated
/// session context. The same opaque credential is sent to the Edge Function and
/// PostgREST so server-side authorization and RLS remain authoritative.
pub fn refresh_and_cache_nasa_power<S, P, R>(
    sessions: &S,
    credential: &SessionCredential,
    refresher: NasaPowerEdgeFunctionClient<P>,
    reader: SupabaseEnvironmentalObservationReader<R>,
    store: &SqliteLocalStore,
    query: &EnvironmentalContextQuery,
    sites: &EnvironmentalSiteRegister,
    force_refresh: bool,
) -> Result<
    EnvironmentalContextRefreshResult,
    EnvironmentalRuntimeError<S::Error>,
>
where
    S: SessionAuthenticationPort,
    P: SupabaseEdgeFunctionTransport,
    R: SupabaseRestTransport,
{
    if credential.is_empty() {
        return Err(EnvironmentalRuntimeError::MissingCredential);
    }

    let context = sessions
        .authenticate(credential)
        .map_err(EnvironmentalRuntimeError::Authentication)?;
    sites
        .site(query.location_id())
        .map_err(EnvironmentalRuntimeError::SiteNotRegistered)?;

    let scope = LocalStorageScope::from_context(&context);
    let mut read_transaction = store
        .begin_local(&scope)
        .map_err(|source| EnvironmentalRuntimeError::Storage(EnvironmentalRuntimeStorageError {
            stage: EnvironmentalRuntimeStorageStage::BeginRead,
            source,
        }))?;
    let current = read_transaction
        .load_environmental_observations(sites)
        .map_err(|source| EnvironmentalRuntimeError::Storage(EnvironmentalRuntimeStorageError {
            stage: EnvironmentalRuntimeStorageStage::LoadCache,
            source,
        }))?;
    read_transaction
        .commit()
        .map_err(|source| EnvironmentalRuntimeError::Storage(EnvironmentalRuntimeStorageError {
            stage: EnvironmentalRuntimeStorageStage::CommitRead,
            source,
        }))?;

    let provider = SupabaseNasaPowerEnvironmentalContextProvider::new(
        refresher,
        reader,
        credential.expose_to_authenticator().to_owned(),
        force_refresh,
    )
    .map_err(EnvironmentalRuntimeError::ProviderConfiguration)?;

    let updated = ingest_and_upsert_persist_environmental_context(
        &provider,
        query,
        &current,
        sites,
        |register| {
            let mut write_transaction = store.begin_local(&scope).map_err(|source| {
                EnvironmentalRuntimeStorageError {
                    stage: EnvironmentalRuntimeStorageStage::BeginWrite,
                    source,
                }
            })?;
            write_transaction
                .upsert_environmental_observations(register)
                .map_err(|source| EnvironmentalRuntimeStorageError {
                    stage: EnvironmentalRuntimeStorageStage::UpsertObservations,
                    source,
                })?;
            write_transaction.commit().map_err(|source| {
                EnvironmentalRuntimeStorageError {
                    stage: EnvironmentalRuntimeStorageStage::CommitWrite,
                    source,
                }
            })
        },
    );

    let register = match updated {
        Ok(register) => register,
        Err(EnvironmentalIngestionPersistenceError::Provider(error)) => {
            return Err(EnvironmentalRuntimeError::Provider(error));
        }
        Err(EnvironmentalIngestionPersistenceError::Query(error)) => {
            return Err(EnvironmentalRuntimeError::Query(error));
        }
        Err(EnvironmentalIngestionPersistenceError::Register(error)) => {
            return Err(EnvironmentalRuntimeError::Register(error));
        }
        Err(EnvironmentalIngestionPersistenceError::Persistence(error)) => {
            return Err(EnvironmentalRuntimeError::Storage(error));
        }
    };

    Ok(EnvironmentalContextRefreshResult {
        cached_observation_count: register.observations().len(),
        register,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use cultureops_core::{
        ApplicationContext, OrganizationId, RequestId, UserId,
    };
    use cultureops_green_tech::{EnvironmentalLocationId, EnvironmentalObservationId, EnvironmentalSite};
    use cultureops_supabase_adapter::{
        SupabaseEdgeFunctionTransport, SupabaseRestTransport,
    };
    use serde_json::Value;
    use std::cell::RefCell;
    use std::sync::{
        atomic::{AtomicU64, AtomicUsize, Ordering},
        Arc,
    };

    static NEXT_DATABASE: AtomicU64 = AtomicU64::new(0);

    fn database_path() -> std::path::PathBuf {
        std::env::temp_dir().join(format!(
            "cultureops-application-runtime-{}-{}.sqlite",
            std::process::id(),
            NEXT_DATABASE.fetch_add(1, Ordering::Relaxed)
        ))
    }

    fn context() -> ApplicationContext {
        ApplicationContext::new(
            UserId::parse("runtime-user").unwrap(),
            OrganizationId::parse("runtime-org").unwrap(),
            RequestId::parse("runtime-request").unwrap(),
        )
    }

    fn sites() -> EnvironmentalSiteRegister {
        EnvironmentalSiteRegister::new(vec![EnvironmentalSite::new(
            EnvironmentalLocationId::parse("field-a").unwrap(),
            "Field A",
            36.75,
            3.05,
            Some(120.0),
        )
        .unwrap()])
        .unwrap()
    }

    fn query() -> EnvironmentalContextQuery {
        EnvironmentalContextQuery::new(
            EnvironmentalLocationId::parse("field-a").unwrap(),
            1_704_067_200,
            1_704_240_000,
        )
        .unwrap()
    }

    struct FakeSessions {
        context: ApplicationContext,
        reject: bool,
    }

    impl SessionAuthenticationPort for FakeSessions {
        type Error = &'static str;

        fn authenticate(
            &self,
            credential: &SessionCredential,
        ) -> Result<ApplicationContext, Self::Error> {
            if self.reject || credential.expose_to_authenticator() != "verified-token" {
                return Err("invalid or expired session");
            }
            Ok(self.context.clone())
        }
    }

    struct FakePost {
        calls: Arc<AtomicUsize>,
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
            self.calls.fetch_add(1, Ordering::SeqCst);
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

    struct FakeGet {
        calls: Arc<AtomicUsize>,
    }

    impl SupabaseRestTransport for FakeGet {
        type Error = &'static str;

        fn get_json(
            &self,
            _url: &str,
            _key: &str,
            token: &str,
        ) -> Result<(u16, String), Self::Error> {
            self.calls.fetch_add(1, Ordering::SeqCst);
            assert_eq!(token, "verified-token");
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
                }]"#
                    .to_owned(),
            ))
        }
    }

    fn clients(
        post_calls: Arc<AtomicUsize>,
        get_calls: Arc<AtomicUsize>,
    ) -> (
        NasaPowerEdgeFunctionClient<FakePost>,
        SupabaseEnvironmentalObservationReader<FakeGet>,
        Arc<AtomicUsize>,
        Arc<AtomicUsize>,
    ) {
        let post = FakePost {
            calls: Arc::clone(&post_calls),
            request: RefCell::new(None),
        };
        let get = FakeGet {
            calls: Arc::clone(&get_calls),
        };
        (
            NasaPowerEdgeFunctionClient::new(
                post,
                "https://project.supabase.co",
                "publishable",
            )
            .unwrap(),
            SupabaseEnvironmentalObservationReader::new(
                get,
                "https://project.supabase.co",
                "publishable",
            )
            .unwrap(),
            post_calls,
            get_calls,
        )
    }

    #[test]
    fn authenticated_refresh_reads_rls_rows_and_persists_complete_metadata_to_sqlite() {
        let path = database_path();
        let store = SqliteLocalStore::open(&path).unwrap();
        let sessions = FakeSessions {
            context: context(),
            reject: false,
        };
        let post_calls = Arc::new(AtomicUsize::new(0));
        let get_calls = Arc::new(AtomicUsize::new(0));
        let (refresher, reader, _, _) =
            clients(Arc::clone(&post_calls), Arc::clone(&get_calls));

        let result = refresh_and_cache_nasa_power(
            &sessions,
            &SessionCredential::new("verified-token"),
            refresher,
            reader,
            &store,
            &query(),
            &sites(),
            false,
        )
        .unwrap();

        assert_eq!(result.cached_observation_count, 1);
        assert_eq!(post_calls.load(Ordering::SeqCst), 1);
        assert_eq!(get_calls.load(Ordering::SeqCst), 1);

        let scope = LocalStorageScope::from_context(&context());
        let read = store.begin_local(&scope).unwrap();
        let restored = read.load_environmental_observations(&sites()).unwrap();
        let observation = restored
            .observation(&EnvironmentalObservationId::parse("e7f6d9b0-32f0-4c12-9b50-8c4b7a43a2b1").unwrap())
            .unwrap();
        assert_eq!(observation.value(), 18.5);
        assert!(observation.source_metadata_json().unwrap().contains("T2M"));

        drop(read);
        drop(store);
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn rejected_session_stops_before_remote_refresh_or_postgrest_read() {
        let path = database_path();
        let store = SqliteLocalStore::open(&path).unwrap();
        let sessions = FakeSessions {
            context: context(),
            reject: true,
        };
        let post_calls = Arc::new(AtomicUsize::new(0));
        let get_calls = Arc::new(AtomicUsize::new(0));
        let (refresher, reader, _, _) =
            clients(Arc::clone(&post_calls), Arc::clone(&get_calls));

        let result = refresh_and_cache_nasa_power(
            &sessions,
            &SessionCredential::new("invalid-token"),
            refresher,
            reader,
            &store,
            &query(),
            &sites(),
            false,
        );

        assert!(matches!(
            result,
            Err(EnvironmentalRuntimeError::Authentication(
                "invalid or expired session"
            ))
        ));
        assert_eq!(post_calls.load(Ordering::SeqCst), 0);
        assert_eq!(get_calls.load(Ordering::SeqCst), 0);

        drop(store);
        let _ = std::fs::remove_file(path);
    }
}
