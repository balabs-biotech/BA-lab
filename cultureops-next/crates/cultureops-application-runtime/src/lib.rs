//! Authenticated application composition for provider-backed environmental context.

mod environmental_observations;
pub use environmental_observations::*;

mod environmental_refresh;
pub use environmental_refresh::*;

mod environmental_timeline;
pub use environmental_timeline::*;

mod water_stress_runtime;
pub use water_stress_runtime::*;

mod satellite_catalogue;
pub use satellite_catalogue::*;

mod satellite_ndmi;
pub use satellite_ndmi::*;

mod satellite_ndvi;
pub use satellite_ndvi::*;

use cultureops_core::{
    ApplicationTransaction, CultureId, LocalStorageScope, MeasurementHistoryPort,
    MeasurementId as CoreMeasurementId, MeasurementRecord as CoreMeasurementRecord,
    ObservationTarget, SampleId, SessionAuthenticationPort, SessionCredential,
};
use cultureops_green_tech::{
    CropCycle, CropCycleId, CropCycleProgress, CultivationError, CultivationOperation,
    CultivationPlot, CultivationPlotId, CultivationProductionSummary, CultivationRegister,
    EnvironmentalContextError, EnvironmentalContextQuery, EnvironmentalContextSummary,
    EnvironmentalObservationRegister, EnvironmentalQueryError, EnvironmentalSiteRegister,
};
use cultureops_laboratory::{
    MeasurementRecord as LaboratoryMeasurementRecord,
    MeasurementRegister as LaboratoryMeasurementRegister, MeasurementSubject,
    MeasurementSubjectKind,
};
use cultureops_storage_sqlite::{SqliteLocalStore, SqliteStorageError};
use cultureops_supabase_adapter::{
    NasaPowerEdgeFunctionClient, NasaPowerEdgeFunctionError, SupabaseEdgeFunctionTransport,
    SupabaseEnvironmentalObservationReader, SupabaseNasaPowerEnvironmentalContextGateway,
    SupabaseNasaPowerGatewayError, SupabaseRestTransport,
};

/// SQLite transaction stages for authenticated cultivation-register access.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum CultivationRuntimeStorageStage {
    BeginRead,
    LoadRegister,
    CommitRead,
    BeginWrite,
    SaveRegister,
    CommitWrite,
    BeginUpdate,
    CommitUpdate,
}

/// A cultivation persistence failure annotated with its transaction stage.
#[derive(Debug)]
pub struct CultivationRuntimeStorageError {
    pub stage: CultivationRuntimeStorageStage,
    pub source: SqliteStorageError,
}

/// Authentication and scoped-storage failures for cultivation use cases.
#[derive(Debug)]
pub enum CultivationRuntimeError<AuthenticationError> {
    MissingCredential,
    Authentication(AuthenticationError),
    Domain(CultivationError),
    Storage(CultivationRuntimeStorageError),
}

/// Loads the authenticated user's cultivation register from the local SQLite scope.
/// This read path remains available offline and never contacts Supabase.
pub fn load_cultivation_register<S>(
    sessions: &S,
    credential: &SessionCredential,
    store: &SqliteLocalStore,
) -> Result<CultivationRegister, CultivationRuntimeError<S::Error>>
where
    S: SessionAuthenticationPort,
{
    if credential.is_empty() {
        return Err(CultivationRuntimeError::MissingCredential);
    }
    let context = sessions
        .authenticate(credential)
        .map_err(CultivationRuntimeError::Authentication)?;
    let scope = LocalStorageScope::from_context(&context);
    let transaction = store.begin_local(&scope).map_err(|source| {
        CultivationRuntimeError::Storage(CultivationRuntimeStorageError {
            stage: CultivationRuntimeStorageStage::BeginRead,
            source,
        })
    })?;
    let register = transaction.load_cultivation_register().map_err(|source| {
        CultivationRuntimeError::Storage(CultivationRuntimeStorageError {
            stage: CultivationRuntimeStorageStage::LoadRegister,
            source,
        })
    })?;
    transaction.commit().map_err(|source| {
        CultivationRuntimeError::Storage(CultivationRuntimeStorageError {
            stage: CultivationRuntimeStorageStage::CommitRead,
            source,
        })
    })?;
    Ok(register)
}

/// Reads deterministic crop-cycle indicators from the authenticated local register.
/// The explicit `as_of` timestamp keeps the query testable and usable offline.
pub fn get_cultivation_cycle_progress<S>(
    sessions: &S,
    credential: &SessionCredential,
    store: &SqliteLocalStore,
    cycle_id: &CropCycleId,
    as_of: i64,
) -> Result<CropCycleProgress, CultivationRuntimeError<S::Error>>
where
    S: SessionAuthenticationPort,
{
    let register = load_cultivation_register(sessions, credential, store)?;
    register
        .cycle_progress(cycle_id, as_of)
        .map_err(CultivationRuntimeError::Domain)
}

/// Reads one complete crop cycle, including its persisted operations and observations,
/// from the authenticated user's local SQLite scope.
pub fn get_cultivation_cycle<S>(
    sessions: &S,
    credential: &SessionCredential,
    store: &SqliteLocalStore,
    cycle_id: &CropCycleId,
) -> Result<CropCycle, CultivationRuntimeError<S::Error>>
where
    S: SessionAuthenticationPort,
{
    let register = load_cultivation_register(sessions, credential, store)?;
    register
        .cycle(cycle_id)
        .cloned()
        .map_err(CultivationRuntimeError::Domain)
}

/// Lists a plot's crop cycles in planting order from the authenticated local register.
/// The plot is validated even when it has no cycles; the query remains available offline.
pub fn get_cultivation_cycles_for_plot<S>(
    sessions: &S,
    credential: &SessionCredential,
    store: &SqliteLocalStore,
    plot_id: &CultivationPlotId,
) -> Result<Vec<CropCycle>, CultivationRuntimeError<S::Error>>
where
    S: SessionAuthenticationPort,
{
    let register = load_cultivation_register(sessions, credential, store)?;
    register
        .plot(plot_id)
        .map_err(CultivationRuntimeError::Domain)?;
    Ok(register
        .cycles_for_plot(plot_id)
        .into_iter()
        .cloned()
        .collect())
}

/// Lists registered plots from the authenticated local register.
pub fn get_cultivation_plots<S>(
    sessions: &S,
    credential: &SessionCredential,
    store: &SqliteLocalStore,
) -> Result<Vec<CultivationPlot>, CultivationRuntimeError<S::Error>>
where
    S: SessionAuthenticationPort,
{
    let register = load_cultivation_register(sessions, credential, store)?;
    Ok(register.plots().cloned().collect())
}

/// Reads the production indicators for one plot from the authenticated local register.
pub fn get_cultivation_production_summary_for_plot<S>(
    sessions: &S,
    credential: &SessionCredential,
    store: &SqliteLocalStore,
    plot_id: &CultivationPlotId,
) -> Result<CultivationProductionSummary, CultivationRuntimeError<S::Error>>
where
    S: SessionAuthenticationPort,
{
    let register = load_cultivation_register(sessions, credential, store)?;
    register
        .production_summary_for_plot(plot_id)
        .map_err(CultivationRuntimeError::Domain)
}

/// One crop cycle and its deterministic progress indicators for a plot dashboard.
#[derive(Clone, Debug, PartialEq)]
pub struct CultivationCycleDashboard {
    pub cycle: CropCycle,
    pub progress: CropCycleProgress,
}

/// A single authenticated, offline-ready snapshot for a cultivation plot.
#[derive(Clone, Debug, PartialEq)]
pub struct CultivationPlotDashboard {
    pub plot: CultivationPlot,
    pub cycles: Vec<CultivationCycleDashboard>,
    pub production: CultivationProductionSummary,
}

/// Reads plot metadata, cycle history, progress and production totals from one
/// authenticated local-register snapshot. No network or wall-clock access occurs.
pub fn get_cultivation_plot_dashboard<S>(
    sessions: &S,
    credential: &SessionCredential,
    store: &SqliteLocalStore,
    plot_id: &CultivationPlotId,
    as_of: i64,
) -> Result<CultivationPlotDashboard, CultivationRuntimeError<S::Error>>
where
    S: SessionAuthenticationPort,
{
    let register = load_cultivation_register(sessions, credential, store)?;
    let plot = register
        .plot(plot_id)
        .cloned()
        .map_err(CultivationRuntimeError::Domain)?;
    let production = register
        .production_summary_for_plot(plot_id)
        .map_err(CultivationRuntimeError::Domain)?;
    let cycles = register
        .cycles_for_plot(plot_id)
        .into_iter()
        .map(|cycle| {
            let progress = register
                .cycle_progress(cycle.id(), as_of)
                .map_err(CultivationRuntimeError::Domain)?;
            Ok(CultivationCycleDashboard {
                cycle: cycle.clone(),
                progress,
            })
        })
        .collect::<Result<Vec<_>, CultivationRuntimeError<S::Error>>>()?;

    Ok(CultivationPlotDashboard {
        plot,
        cycles,
        production,
    })
}

/// Saves the full cultivation register atomically in the authenticated user's
/// local SQLite scope. No caller-supplied user or organization identifiers are used.
pub fn save_cultivation_register<S>(
    sessions: &S,
    credential: &SessionCredential,
    store: &SqliteLocalStore,
    register: &CultivationRegister,
) -> Result<(), CultivationRuntimeError<S::Error>>
where
    S: SessionAuthenticationPort,
{
    if credential.is_empty() {
        return Err(CultivationRuntimeError::MissingCredential);
    }
    let context = sessions
        .authenticate(credential)
        .map_err(CultivationRuntimeError::Authentication)?;
    let scope = LocalStorageScope::from_context(&context);
    let mut transaction = store.begin_local(&scope).map_err(|source| {
        CultivationRuntimeError::Storage(CultivationRuntimeStorageError {
            stage: CultivationRuntimeStorageStage::BeginWrite,
            source,
        })
    })?;
    transaction
        .save_cultivation_register(register)
        .map_err(|source| {
            CultivationRuntimeError::Storage(CultivationRuntimeStorageError {
                stage: CultivationRuntimeStorageStage::SaveRegister,
                source,
            })
        })?;
    transaction.commit().map_err(|source| {
        CultivationRuntimeError::Storage(CultivationRuntimeStorageError {
            stage: CultivationRuntimeStorageStage::CommitWrite,
            source,
        })
    })?;
    Ok(())
}

/// Applies a domain operation and persists the resulting register in one
/// authenticated SQLite transaction. If the domain operation fails, no write
/// is committed and the stored register remains unchanged.
pub fn update_cultivation_register<S, F>(
    sessions: &S,
    credential: &SessionCredential,
    store: &SqliteLocalStore,
    update: F,
) -> Result<(), CultivationRuntimeError<S::Error>>
where
    S: SessionAuthenticationPort,
    F: FnOnce(&mut CultivationRegister) -> Result<(), CultivationError>,
{
    if credential.is_empty() {
        return Err(CultivationRuntimeError::MissingCredential);
    }
    let context = sessions
        .authenticate(credential)
        .map_err(CultivationRuntimeError::Authentication)?;
    let scope = LocalStorageScope::from_context(&context);
    let mut transaction = store.begin_local(&scope).map_err(|source| {
        CultivationRuntimeError::Storage(CultivationRuntimeStorageError {
            stage: CultivationRuntimeStorageStage::BeginUpdate,
            source,
        })
    })?;
    let mut register = transaction.load_cultivation_register().map_err(|source| {
        CultivationRuntimeError::Storage(CultivationRuntimeStorageError {
            stage: CultivationRuntimeStorageStage::LoadRegister,
            source,
        })
    })?;
    update(&mut register).map_err(CultivationRuntimeError::Domain)?;
    transaction
        .save_cultivation_register(&register)
        .map_err(|source| {
            CultivationRuntimeError::Storage(CultivationRuntimeStorageError {
                stage: CultivationRuntimeStorageStage::SaveRegister,
                source,
            })
        })?;
    transaction.commit().map_err(|source| {
        CultivationRuntimeError::Storage(CultivationRuntimeStorageError {
            stage: CultivationRuntimeStorageStage::CommitUpdate,
            source,
        })
    })?;
    Ok(())
}

/// A typed command that changes the authenticated Green Tech cultivation register.
pub enum CultivationCommand {
    RegisterPlot(CultivationPlot),
    UpdatePlot(CultivationPlot),
    StartCycle(CropCycle),
    RescheduleCycle {
        cycle_id: CropCycleId,
        expected_harvest_at: Option<i64>,
    },
    RecordOperation {
        cycle_id: CropCycleId,
        operation: CultivationOperation,
    },
    RecordObservation {
        cycle_id: CropCycleId,
        observation: cultureops_green_tech::AgronomicObservation,
    },
    CompleteCycle {
        cycle_id: CropCycleId,
        harvest_operation_id: cultureops_green_tech::CultivationOperationId,
        harvested_at: i64,
        yield_kg: f64,
    },
}

/// Applies one typed cultivation command and commits it atomically to the
/// authenticated user's local register.
pub fn apply_cultivation_command<S>(
    sessions: &S,
    credential: &SessionCredential,
    store: &SqliteLocalStore,
    command: CultivationCommand,
) -> Result<(), CultivationRuntimeError<S::Error>>
where
    S: SessionAuthenticationPort,
{
    update_cultivation_register(sessions, credential, store, move |register| match command {
        CultivationCommand::RegisterPlot(plot) => register.register_plot(plot),
        CultivationCommand::UpdatePlot(plot) => register.update_plot(plot),
        CultivationCommand::StartCycle(cycle) => register.start_cycle(cycle),
        CultivationCommand::RescheduleCycle {
            cycle_id,
            expected_harvest_at,
        } => register.reschedule_cycle(&cycle_id, expected_harvest_at),
        CultivationCommand::RecordOperation {
            cycle_id,
            operation,
        } => register.record_operation(&cycle_id, operation),
        CultivationCommand::RecordObservation {
            cycle_id,
            observation,
        } => register.record_observation(&cycle_id, observation),
        CultivationCommand::CompleteCycle {
            cycle_id,
            harvest_operation_id,
            harvested_at,
            yield_kg,
        } => register.complete_cycle(&cycle_id, harvest_operation_id, harvested_at, yield_kg),
    })
}

/// Transaction stages for authenticated laboratory measurement history reads.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum LaboratoryMeasurementStorageStage {
    BeginRead,
    LoadHistory,
    CommitRead,
}

/// Domain conversion failures while rebuilding Laboratory's canonical register.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum LaboratoryMeasurementDomainError {
    InvalidSubject,
    InvalidTarget,
    InvalidRecord,
    DuplicateMeasurementId,
}

/// Authentication, local persistence and domain failures for Laboratory measurements.
#[derive(Debug)]
pub enum LaboratoryMeasurementRuntimeError<AuthenticationError> {
    MissingCredential,
    Authentication(AuthenticationError),
    Storage {
        stage: LaboratoryMeasurementStorageStage,
        source: SqliteStorageError,
    },
    Domain(LaboratoryMeasurementDomainError),
}

/// Appends one validated Laboratory measurement using the target history's
/// optimistic revision. The write is authenticated, tenant-scoped and atomic.
pub fn record_laboratory_measurement<S>(
    sessions: &S,
    credential: &SessionCredential,
    store: &SqliteLocalStore,
    measurement: LaboratoryMeasurementRecord,
    expected_revision: u64,
) -> Result<u64, LaboratoryMeasurementRuntimeError<S::Error>>
where
    S: SessionAuthenticationPort,
{
    if credential.is_empty() {
        return Err(LaboratoryMeasurementRuntimeError::MissingCredential);
    }
    let context = sessions
        .authenticate(credential)
        .map_err(LaboratoryMeasurementRuntimeError::Authentication)?;
    let target = match measurement.subject().kind() {
        MeasurementSubjectKind::Culture => ObservationTarget::Culture(
            CultureId::parse(measurement.subject().reference().as_str()).map_err(|_| {
                LaboratoryMeasurementRuntimeError::Domain(
                    LaboratoryMeasurementDomainError::InvalidTarget,
                )
            })?,
        ),
        MeasurementSubjectKind::Sample => ObservationTarget::Sample(
            SampleId::parse(measurement.subject().reference().as_str()).map_err(|_| {
                LaboratoryMeasurementRuntimeError::Domain(
                    LaboratoryMeasurementDomainError::InvalidTarget,
                )
            })?,
        ),
    };
    let core_measurement = CoreMeasurementRecord::new(
        CoreMeasurementId::parse(measurement.id()).map_err(|_| {
            LaboratoryMeasurementRuntimeError::Domain(
                LaboratoryMeasurementDomainError::InvalidRecord,
            )
        })?,
        target,
        measurement.variable_code(),
        measurement.value(),
        measurement.unit_code(),
        measurement.measured_at(),
        measurement.method_code().map(str::to_owned),
        measurement.instrument_id().map(str::to_owned),
    )
    .map_err(|_| {
        LaboratoryMeasurementRuntimeError::Domain(LaboratoryMeasurementDomainError::InvalidRecord)
    })?;

    let scope = LocalStorageScope::from_context(&context);
    let mut transaction =
        store
            .begin_local(&scope)
            .map_err(|source| LaboratoryMeasurementRuntimeError::Storage {
                stage: LaboratoryMeasurementStorageStage::BeginRead,
                source,
            })?;
    let revision = MeasurementHistoryPort::append(
        store,
        &mut transaction,
        &context,
        core_measurement,
        expected_revision,
    )
    .map_err(|source| LaboratoryMeasurementRuntimeError::Storage {
        stage: LaboratoryMeasurementStorageStage::LoadHistory,
        source,
    })?;
    transaction
        .commit()
        .map_err(|source| LaboratoryMeasurementRuntimeError::Storage {
            stage: LaboratoryMeasurementStorageStage::CommitRead,
            source,
        })?;
    Ok(revision)
}

/// Reads one biological target's append-only measurement history from the
/// authenticated local SQLite scope and restores Laboratory-owned records.
/// This query is offline-capable and does not contact Supabase.
pub fn get_laboratory_measurements_for_target<S>(
    sessions: &S,
    credential: &SessionCredential,
    store: &SqliteLocalStore,
    target: &ObservationTarget,
) -> Result<LaboratoryMeasurementRegister, LaboratoryMeasurementRuntimeError<S::Error>>
where
    S: SessionAuthenticationPort,
{
    if credential.is_empty() {
        return Err(LaboratoryMeasurementRuntimeError::MissingCredential);
    }
    let context = sessions
        .authenticate(credential)
        .map_err(LaboratoryMeasurementRuntimeError::Authentication)?;
    let scope = LocalStorageScope::from_context(&context);
    let mut transaction =
        store
            .begin_local(&scope)
            .map_err(|source| LaboratoryMeasurementRuntimeError::Storage {
                stage: LaboratoryMeasurementStorageStage::BeginRead,
                source,
            })?;
    let snapshot =
        MeasurementHistoryPort::load_for_target(store, &mut transaction, &context, target)
            .map_err(|source| LaboratoryMeasurementRuntimeError::Storage {
                stage: LaboratoryMeasurementStorageStage::LoadHistory,
                source,
            })?;
    transaction
        .commit()
        .map_err(|source| LaboratoryMeasurementRuntimeError::Storage {
            stage: LaboratoryMeasurementStorageStage::CommitRead,
            source,
        })?;

    let subject = match target {
        ObservationTarget::Culture(id) => MeasurementSubject::culture(id.as_str()),
        ObservationTarget::Sample(id) => MeasurementSubject::sample(id.as_str()),
    }
    .map_err(|_| {
        LaboratoryMeasurementRuntimeError::Domain(LaboratoryMeasurementDomainError::InvalidSubject)
    })?;

    let records = snapshot
        .into_iter()
        .flat_map(|snapshot| snapshot.measurements().to_vec())
        .map(|measurement| {
            LaboratoryMeasurementRecord::new(
                measurement.id().as_str(),
                subject.clone(),
                measurement.variable_code(),
                measurement.value(),
                measurement.unit_code(),
                measurement.measured_at(),
                measurement.method_code().map(str::to_owned),
                measurement.instrument_id().map(str::to_owned),
            )
            .map_err(|_| {
                LaboratoryMeasurementRuntimeError::Domain(
                    LaboratoryMeasurementDomainError::InvalidRecord,
                )
            })
        })
        .collect::<Result<Vec<_>, _>>()?;

    LaboratoryMeasurementRegister::new(records).map_err(|_| {
        LaboratoryMeasurementRuntimeError::Domain(
            LaboratoryMeasurementDomainError::DuplicateMeasurementId,
        )
    })
}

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
    Gateway(SupabaseNasaPowerGatewayError),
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

/// Inputs that define one environmental-context refresh operation.
pub struct EnvironmentalContextRefreshRequest<'a> {
    pub query: &'a EnvironmentalContextQuery,
    pub sites: &'a EnvironmentalSiteRegister,
    pub force_refresh: bool,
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
    request: EnvironmentalContextRefreshRequest<'_>,
) -> Result<EnvironmentalContextRefreshResult, EnvironmentalRuntimeError<S::Error>>
where
    S: SessionAuthenticationPort,
    P: SupabaseEdgeFunctionTransport,
    R: SupabaseRestTransport,
{
    let EnvironmentalContextRefreshRequest {
        query,
        sites,
        force_refresh,
    } = request;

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
    let read_transaction = store.begin_local(&scope).map_err(|source| {
        EnvironmentalRuntimeError::Storage(EnvironmentalRuntimeStorageError {
            stage: EnvironmentalRuntimeStorageStage::BeginRead,
            source,
        })
    })?;
    let current = read_transaction
        .load_environmental_observations(sites)
        .map_err(|source| {
            EnvironmentalRuntimeError::Storage(EnvironmentalRuntimeStorageError {
                stage: EnvironmentalRuntimeStorageStage::LoadCache,
                source,
            })
        })?;
    read_transaction.commit().map_err(|source| {
        EnvironmentalRuntimeError::Storage(EnvironmentalRuntimeStorageError {
            stage: EnvironmentalRuntimeStorageStage::CommitRead,
            source,
        })
    })?;

    let gateway = SupabaseNasaPowerEnvironmentalContextGateway::new(
        refresher,
        reader,
        credential.expose_to_authenticator().to_owned(),
        force_refresh,
    )
    .map_err(EnvironmentalRuntimeError::ProviderConfiguration)?;

    let incoming = gateway
        .refresh_and_read(query)
        .map_err(EnvironmentalRuntimeError::Gateway)?;
    query
        .validate_results(&incoming)
        .map_err(EnvironmentalRuntimeError::Query)?;
    let register = current
        .upsert_batch(incoming, sites)
        .map_err(EnvironmentalRuntimeError::Register)?;

    let mut write_transaction = store.begin_local(&scope).map_err(|source| {
        EnvironmentalRuntimeError::Storage(EnvironmentalRuntimeStorageError {
            stage: EnvironmentalRuntimeStorageStage::BeginWrite,
            source,
        })
    })?;
    write_transaction
        .upsert_environmental_observations(&register)
        .map_err(|source| {
            EnvironmentalRuntimeError::Storage(EnvironmentalRuntimeStorageError {
                stage: EnvironmentalRuntimeStorageStage::UpsertObservations,
                source,
            })
        })?;
    write_transaction.commit().map_err(|source| {
        EnvironmentalRuntimeError::Storage(EnvironmentalRuntimeStorageError {
            stage: EnvironmentalRuntimeStorageStage::CommitWrite,
            source,
        })
    })?;

    Ok(EnvironmentalContextRefreshResult {
        cached_observation_count: register.observations().len(),
        register,
    })
}

/// Authenticates a caller and returns a quality-aware summary of locally cached
/// environmental evidence for one registered site and requested time window.
/// This is the read-side counterpart to `refresh_and_cache_nasa_power`: it
/// remains usable offline and never triggers a provider request.
pub fn summarize_cached_environmental_context<S>(
    sessions: &S,
    credential: &SessionCredential,
    store: &SqliteLocalStore,
    query: &EnvironmentalContextQuery,
    sites: &EnvironmentalSiteRegister,
) -> Result<EnvironmentalContextSummary, EnvironmentalRuntimeError<S::Error>>
where
    S: SessionAuthenticationPort,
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
    let transaction = store.begin_local(&scope).map_err(|source| {
        EnvironmentalRuntimeError::Storage(EnvironmentalRuntimeStorageError {
            stage: EnvironmentalRuntimeStorageStage::BeginRead,
            source,
        })
    })?;
    let register = transaction
        .load_environmental_observations(sites)
        .map_err(|source| {
            EnvironmentalRuntimeError::Storage(EnvironmentalRuntimeStorageError {
                stage: EnvironmentalRuntimeStorageStage::LoadCache,
                source,
            })
        })?;
    transaction.commit().map_err(|source| {
        EnvironmentalRuntimeError::Storage(EnvironmentalRuntimeStorageError {
            stage: EnvironmentalRuntimeStorageStage::CommitRead,
            source,
        })
    })?;

    let matching: Vec<_> = register
        .observations()
        .iter()
        .filter(|observation| {
            observation.location_id() == query.location_id()
                && observation.observed_from() >= query.observed_from()
                && observation.observed_from() < query.observed_until()
                && observation.observed_until() <= query.observed_until()
        })
        .cloned()
        .collect();

    query
        .validate_results(&matching)
        .map_err(EnvironmentalRuntimeError::Query)?;
    EnvironmentalContextSummary::build(query, &matching).map_err(EnvironmentalRuntimeError::Query)
}

/// Scheduled NASA POWER refresh outcome. A skipped run never contacts the provider.
#[derive(Clone, Debug, PartialEq)]
pub enum ScheduledEnvironmentalRefresh {
    NotDue,
    Refreshed {
        completed_at: i64,
        result: EnvironmentalContextRefreshResult,
    },
}

/// Durable success checkpoint for one authenticated site and exact query window.
const NASA_POWER_REFRESH_CHECKPOINT_TYPE: &str = "green-tech.nasa-power-refresh-checkpoint.v1";

fn nasa_power_refresh_checkpoint_id(query: &EnvironmentalContextQuery) -> String {
    let location = query.location_id().as_str();
    format!(
        "{}:{}:{}:{}",
        location.len(),
        location,
        query.observed_from(),
        query.observed_until()
    )
}

/// Reads a previously committed success timestamp from the caller's authenticated scope.
fn load_nasa_power_refresh_checkpoint(
    store: &SqliteLocalStore,
    scope: &LocalStorageScope,
    query: &EnvironmentalContextQuery,
) -> Result<Option<i64>, SqliteStorageError> {
    let transaction = store.begin_local(scope)?;
    let payload = transaction.get_record(
        NASA_POWER_REFRESH_CHECKPOINT_TYPE,
        &nasa_power_refresh_checkpoint_id(query),
    )?;
    transaction.commit()?;
    let Some(payload) = payload else {
        return Ok(None);
    };
    let value: serde_json::Value =
        serde_json::from_str(&payload).map_err(|_| SqliteStorageError::InvalidRecordId)?;
    value
        .get("completed_at")
        .and_then(serde_json::Value::as_i64)
        .filter(|timestamp| *timestamp >= 0)
        .map(Some)
        .ok_or(SqliteStorageError::InvalidRecordId)
}

/// Persists a success checkpoint only after the provider refresh and observation cache commit.
fn save_nasa_power_refresh_checkpoint(
    store: &SqliteLocalStore,
    scope: &LocalStorageScope,
    query: &EnvironmentalContextQuery,
    completed_at: i64,
) -> Result<(), SqliteStorageError> {
    let payload = serde_json::json!({
        "schema_version": 1,
        "completed_at": completed_at,
        "location_id": query.location_id().as_str(),
        "observed_from": query.observed_from(),
        "observed_until": query.observed_until(),
    })
    .to_string();
    let mut transaction = store.begin_local(scope)?;
    transaction.upsert_record(
        NASA_POWER_REFRESH_CHECKPOINT_TYPE,
        &nasa_power_refresh_checkpoint_id(query),
        &payload,
    )?;
    transaction.commit()
}

/// Errors from the refresh schedule or the underlying authenticated refresh.
#[derive(Debug)]
pub enum ScheduledEnvironmentalRefreshError<AuthenticationError> {
    MissingCredential,
    Authentication(AuthenticationError),
    Schedule(cultureops_green_tech::RefreshScheduleError),
    Refresh(EnvironmentalRuntimeError<AuthenticationError>),
    CheckpointStorage(SqliteStorageError),
}

/// Uses a durable, tenant-scoped SQLite checkpoint instead of caller-managed state.
/// The checkpoint key includes the location and exact half-open query window; only a
/// completed provider refresh advances it. Failed and not-due runs leave it unchanged.
#[allow(clippy::too_many_arguments)]
pub fn refresh_nasa_power_with_persisted_schedule<S, P, R>(
    sessions: &S,
    credential: &SessionCredential,
    refresher: NasaPowerEdgeFunctionClient<P>,
    reader: SupabaseEnvironmentalObservationReader<R>,
    store: &SqliteLocalStore,
    request: EnvironmentalContextRefreshRequest<'_>,
    schedule: cultureops_green_tech::EnvironmentalRefreshSchedule,
    now: i64,
) -> Result<ScheduledEnvironmentalRefresh, ScheduledEnvironmentalRefreshError<S::Error>>
where
    S: SessionAuthenticationPort,
    P: SupabaseEdgeFunctionTransport,
    R: SupabaseRestTransport,
{
    if credential.is_empty() {
        return Err(ScheduledEnvironmentalRefreshError::MissingCredential);
    }
    let context = sessions
        .authenticate(credential)
        .map_err(ScheduledEnvironmentalRefreshError::Authentication)?;
    request
        .sites
        .site(request.query.location_id())
        .map_err(|error| {
            ScheduledEnvironmentalRefreshError::Refresh(
                EnvironmentalRuntimeError::SiteNotRegistered(error),
            )
        })?;
    let scope = LocalStorageScope::from_context(&context);
    let query = request.query;
    let last_success = load_nasa_power_refresh_checkpoint(store, &scope, query)
        .map_err(ScheduledEnvironmentalRefreshError::CheckpointStorage)?;
    let result = refresh_nasa_power_when_due(
        sessions,
        credential,
        refresher,
        reader,
        store,
        request,
        schedule,
        now,
        last_success,
    )?;
    if matches!(result, ScheduledEnvironmentalRefresh::Refreshed { .. }) {
        save_nasa_power_refresh_checkpoint(store, &scope, query, now)
            .map_err(ScheduledEnvironmentalRefreshError::CheckpointStorage)?;
    }
    Ok(result)
}

/// Runs the existing refresh only when due. The caller supplies the last
/// successful completion for this user, site and query, and persists the
/// returned completion time only after a successful refresh. Failures never
/// advance the checkpoint. A forced refresh bypasses the interval, not clock
/// validation or authentication.
#[allow(clippy::too_many_arguments)]
pub fn refresh_nasa_power_when_due<S, P, R>(
    sessions: &S,
    credential: &SessionCredential,
    refresher: NasaPowerEdgeFunctionClient<P>,
    reader: SupabaseEnvironmentalObservationReader<R>,
    store: &SqliteLocalStore,
    request: EnvironmentalContextRefreshRequest<'_>,
    schedule: cultureops_green_tech::EnvironmentalRefreshSchedule,
    now: i64,
    last_success: Option<i64>,
) -> Result<ScheduledEnvironmentalRefresh, ScheduledEnvironmentalRefreshError<S::Error>>
where
    S: SessionAuthenticationPort,
    P: SupabaseEdgeFunctionTransport,
    R: SupabaseRestTransport,
{
    if credential.is_empty() {
        return Err(ScheduledEnvironmentalRefreshError::MissingCredential);
    }
    sessions
        .authenticate(credential)
        .map_err(ScheduledEnvironmentalRefreshError::Authentication)?;
    request
        .sites
        .site(request.query.location_id())
        .map_err(|error| {
            ScheduledEnvironmentalRefreshError::Refresh(
                EnvironmentalRuntimeError::SiteNotRegistered(error),
            )
        })?;
    let due = schedule
        .is_due(now, last_success)
        .map_err(ScheduledEnvironmentalRefreshError::Schedule)?;
    if !due && !request.force_refresh {
        return Ok(ScheduledEnvironmentalRefresh::NotDue);
    }
    let result =
        refresh_and_cache_nasa_power(sessions, credential, refresher, reader, store, request)
            .map_err(ScheduledEnvironmentalRefreshError::Refresh)?;
    Ok(ScheduledEnvironmentalRefresh::Refreshed {
        completed_at: now,
        result,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use cultureops_core::{ApplicationContext, OrganizationId, RequestId, UserId};
    use cultureops_green_tech::{
        CropCycle, CropCycleId, CropCycleStatus, CultivationOperation, CultivationOperationId,
        CultivationOperationKind, CultivationPlot, CultivationPlotId, CultivationRegister,
        EnvironmentalLocationId, EnvironmentalObservationId, EnvironmentalObservationKind,
        EnvironmentalObservationRegister, EnvironmentalProvider, EnvironmentalQuality,
        EnvironmentalSite, ExternalEnvironmentalObservation,
    };
    use cultureops_supabase_adapter::{SupabaseEdgeFunctionTransport, SupabaseRestTransport};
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
            let _ = (url, key, token, body);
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
        };
        let get = FakeGet {
            calls: Arc::clone(&get_calls),
        };
        (
            NasaPowerEdgeFunctionClient::new(post, "https://project.supabase.co", "publishable")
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
    fn scheduled_refresh_requires_authentication_before_skipping() {
        let path = database_path();
        let store = SqliteLocalStore::open(&path).unwrap();
        let sessions = FakeSessions {
            context: context(),
            reject: true,
        };
        let sites = sites();
        let query = query();
        let schedule = cultureops_green_tech::EnvironmentalRefreshSchedule::new(60).unwrap();
        let (refresher, reader, post, get) =
            clients(Arc::new(AtomicUsize::new(0)), Arc::new(AtomicUsize::new(0)));
        let result = refresh_nasa_power_when_due(
            &sessions,
            &SessionCredential::new("invalid-token"),
            refresher,
            reader,
            &store,
            EnvironmentalContextRefreshRequest {
                query: &query,
                sites: &sites,
                force_refresh: false,
            },
            schedule,
            101,
            Some(100),
        );
        assert!(matches!(
            result,
            Err(ScheduledEnvironmentalRefreshError::Authentication(_))
        ));
        assert_eq!(post.load(Ordering::SeqCst), 0);
        assert_eq!(get.load(Ordering::SeqCst), 0);
        drop(store);
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn scheduled_refresh_skips_then_runs_and_only_returns_success_checkpoint() {
        let path = database_path();
        let store = SqliteLocalStore::open(&path).unwrap();
        let sessions = FakeSessions {
            context: context(),
            reject: false,
        };
        let credential = SessionCredential::new("verified-token");
        let sites = sites();
        let query = query();
        let schedule = cultureops_green_tech::EnvironmentalRefreshSchedule::new(60).unwrap();
        let post = Arc::new(AtomicUsize::new(0));
        let get = Arc::new(AtomicUsize::new(0));
        let (refresher, reader, _, _) = clients(Arc::clone(&post), Arc::clone(&get));
        let result = refresh_nasa_power_when_due(
            &sessions,
            &credential,
            refresher,
            reader,
            &store,
            EnvironmentalContextRefreshRequest {
                query: &query,
                sites: &sites,
                force_refresh: false,
            },
            schedule,
            159,
            Some(100),
        )
        .unwrap();
        assert_eq!(result, ScheduledEnvironmentalRefresh::NotDue);
        assert_eq!(post.load(Ordering::SeqCst), 0);
        assert_eq!(get.load(Ordering::SeqCst), 0);

        let (refresher, reader, _, _) = clients(Arc::clone(&post), Arc::clone(&get));
        let result = refresh_nasa_power_when_due(
            &sessions,
            &credential,
            refresher,
            reader,
            &store,
            EnvironmentalContextRefreshRequest {
                query: &query,
                sites: &sites,
                force_refresh: false,
            },
            schedule,
            160,
            Some(100),
        )
        .unwrap();
        assert!(matches!(
            result,
            ScheduledEnvironmentalRefresh::Refreshed {
                completed_at: 160,
                ..
            }
        ));
        assert_eq!(post.load(Ordering::SeqCst), 1);
        assert_eq!(get.load(Ordering::SeqCst), 1);
        drop(store);
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn persisted_schedule_survives_reopen_and_skips_until_interval_expires() {
        let path = database_path();
        let sessions = FakeSessions {
            context: context(),
            reject: false,
        };
        let credential = SessionCredential::new("verified-token");
        let sites = sites();
        let query = query();
        let schedule = cultureops_green_tech::EnvironmentalRefreshSchedule::new(60).unwrap();
        let post = Arc::new(AtomicUsize::new(0));
        let get = Arc::new(AtomicUsize::new(0));
        {
            let store = SqliteLocalStore::open(&path).unwrap();
            let (refresher, reader, _, _) = clients(Arc::clone(&post), Arc::clone(&get));
            let result = refresh_nasa_power_with_persisted_schedule(
                &sessions,
                &credential,
                refresher,
                reader,
                &store,
                EnvironmentalContextRefreshRequest {
                    query: &query,
                    sites: &sites,
                    force_refresh: false,
                },
                schedule,
                160,
            )
            .unwrap();
            assert!(matches!(
                result,
                ScheduledEnvironmentalRefresh::Refreshed {
                    completed_at: 160,
                    ..
                }
            ));
        }
        {
            let store = SqliteLocalStore::open(&path).unwrap();
            let (refresher, reader, _, _) = clients(Arc::clone(&post), Arc::clone(&get));
            let result = refresh_nasa_power_with_persisted_schedule(
                &sessions,
                &credential,
                refresher,
                reader,
                &store,
                EnvironmentalContextRefreshRequest {
                    query: &query,
                    sites: &sites,
                    force_refresh: false,
                },
                schedule,
                200,
            )
            .unwrap();
            assert_eq!(result, ScheduledEnvironmentalRefresh::NotDue);
        }
        assert_eq!(post.load(Ordering::SeqCst), 1);
        assert_eq!(get.load(Ordering::SeqCst), 1);
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn scheduled_refresh_rejects_invalid_clock_even_when_forced() {
        let path = database_path();
        let store = SqliteLocalStore::open(&path).unwrap();
        let sessions = FakeSessions {
            context: context(),
            reject: false,
        };
        let credential = SessionCredential::new("verified-token");
        let sites = sites();
        let query = query();
        let schedule = cultureops_green_tech::EnvironmentalRefreshSchedule::new(60).unwrap();
        let (refresher, reader, post, get) =
            clients(Arc::new(AtomicUsize::new(0)), Arc::new(AtomicUsize::new(0)));
        let result = refresh_nasa_power_when_due(
            &sessions,
            &credential,
            refresher,
            reader,
            &store,
            EnvironmentalContextRefreshRequest {
                query: &query,
                sites: &sites,
                force_refresh: true,
            },
            schedule,
            99,
            Some(100),
        );
        assert!(matches!(
            result,
            Err(ScheduledEnvironmentalRefreshError::Schedule(
                cultureops_green_tech::RefreshScheduleError::ClockBeforeLastSuccess
            ))
        ));
        assert_eq!(post.load(Ordering::SeqCst), 0);
        assert_eq!(get.load(Ordering::SeqCst), 0);
        drop(store);
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn authenticated_cultivation_register_round_trips_through_local_sqlite() {
        let path = database_path();
        let store = SqliteLocalStore::open(&path).unwrap();
        let sessions = FakeSessions {
            context: context(),
            reject: false,
        };
        let mut register = CultivationRegister::new();
        register
            .register_plot(
                CultivationPlot::new(
                    CultivationPlotId::parse("runtime-greenhouse").unwrap(),
                    "Runtime greenhouse",
                    80.0,
                )
                .unwrap(),
            )
            .unwrap();

        save_cultivation_register(
            &sessions,
            &SessionCredential::new("verified-token"),
            &store,
            &register,
        )
        .unwrap();
        let restored =
            load_cultivation_register(&sessions, &SessionCredential::new("verified-token"), &store)
                .unwrap();

        assert_eq!(
            restored
                .plot(&CultivationPlotId::parse("runtime-greenhouse").unwrap())
                .unwrap()
                .area_m2(),
            80.0
        );

        let rejected = FakeSessions {
            context: context(),
            reject: true,
        };
        assert!(matches!(
            load_cultivation_register(&rejected, &SessionCredential::new("invalid-token"), &store,),
            Err(CultivationRuntimeError::Authentication(
                "invalid or expired session"
            ))
        ));

        drop(store);
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn authenticated_cultivation_commands_persist_the_green_tech_cycle() {
        let path = database_path();
        let store = SqliteLocalStore::open(&path).unwrap();
        let sessions = FakeSessions {
            context: context(),
            reject: false,
        };
        let credential = SessionCredential::new("verified-token");
        let plot_id = CultivationPlotId::parse("command-plot").unwrap();
        let cycle_id = CropCycleId::parse("command-cycle").unwrap();

        apply_cultivation_command(
            &sessions,
            &credential,
            &store,
            CultivationCommand::RegisterPlot(
                CultivationPlot::new(plot_id.clone(), "Command plot", 75.0).unwrap(),
            ),
        )
        .unwrap();
        apply_cultivation_command(
            &sessions,
            &credential,
            &store,
            CultivationCommand::UpdatePlot(
                CultivationPlot::new(plot_id.clone(), "Expanded command plot", 95.0).unwrap(),
            ),
        )
        .unwrap();
        apply_cultivation_command(
            &sessions,
            &credential,
            &store,
            CultivationCommand::StartCycle(
                CropCycle::new(
                    cycle_id.clone(),
                    plot_id.clone(),
                    "pepper",
                    1_700_000_000,
                    None,
                )
                .unwrap(),
            ),
        )
        .unwrap();
        apply_cultivation_command(
            &sessions,
            &credential,
            &store,
            CultivationCommand::RecordOperation {
                cycle_id: cycle_id.clone(),
                operation: CultivationOperation::new(
                    CultivationOperationId::parse("command-irrigation").unwrap(),
                    1_700_010_000,
                    CultivationOperationKind::Irrigation,
                    Some(8.0),
                    Some("L".to_owned()),
                    None,
                )
                .unwrap(),
            },
        )
        .unwrap();

        apply_cultivation_command(
            &sessions,
            &credential,
            &store,
            CultivationCommand::RecordObservation {
                cycle_id: cycle_id.clone(),
                observation: cultureops_green_tech::AgronomicObservation::new(
                    cultureops_green_tech::AgronomicObservationId::parse("command-observation")
                        .unwrap(),
                    1_700_020_000,
                    cultureops_green_tech::AgronomicObservationKind::Soil,
                    "soil_moisture",
                    31.5,
                    "%",
                    Some("After irrigation".to_owned()),
                )
                .unwrap(),
            },
        )
        .unwrap();

        apply_cultivation_command(
            &sessions,
            &credential,
            &store,
            CultivationCommand::RescheduleCycle {
                cycle_id: cycle_id.clone(),
                expected_harvest_at: Some(1_700_120_000),
            },
        )
        .unwrap();

        let restored = load_cultivation_register(&sessions, &credential, &store).unwrap();
        let registered_plots = get_cultivation_plots(&sessions, &credential, &store).unwrap();
        assert_eq!(registered_plots.len(), 1);
        assert_eq!(registered_plots[0].id(), &plot_id);
        assert_eq!(registered_plots[0].name(), "Expanded command plot");
        let cycle = restored.cycle(&cycle_id).unwrap();
        assert_eq!(cycle.crop_code(), "pepper");
        assert_eq!(cycle.expected_harvest_at(), Some(1_700_120_000));
        assert_eq!(cycle.operations().len(), 1);
        assert_eq!(cycle.observations().len(), 1);
        assert_eq!(cycle.observations()[0].parameter(), "soil_moisture");
        assert_eq!(cycle.observations()[0].value(), 31.5);
        let queried_cycle =
            get_cultivation_cycle(&sessions, &credential, &store, &cycle_id).unwrap();
        assert_eq!(queried_cycle.operations().len(), 1);
        assert_eq!(queried_cycle.observations().len(), 1);
        let plot_cycles =
            get_cultivation_cycles_for_plot(&sessions, &credential, &store, &plot_id).unwrap();
        assert_eq!(plot_cycles.len(), 1);
        assert_eq!(plot_cycles[0].id(), &cycle_id);
        let production_summary =
            get_cultivation_production_summary_for_plot(&sessions, &credential, &store, &plot_id)
                .unwrap();
        assert_eq!(production_summary.active_cycles(), 1);
        assert_eq!(production_summary.completed_cycles(), 0);
        assert_eq!(production_summary.total_harvest_kg(), 0.0);
        assert_eq!(production_summary.average_yield_kg_per_m2(), None);
        assert_eq!(
            queried_cycle.observations()[0].note(),
            Some("After irrigation")
        );
        assert_eq!(
            restored.plot(&plot_id).unwrap().name(),
            "Expanded command plot"
        );
        assert_eq!(restored.plot(&plot_id).unwrap().area_m2(), 95.0);

        let progress = get_cultivation_cycle_progress(
            &sessions,
            &credential,
            &store,
            &cycle_id,
            1_700_200_000,
        )
        .unwrap();
        assert_eq!(progress.days_since_planting(), 2);
        assert_eq!(progress.operation_count(), 1);
        assert_eq!(progress.overdue_days(), Some(1));

        drop(store);
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn authenticated_harvest_completion_persists_and_updates_plot_production_summary() {
        let path = database_path();
        let store = SqliteLocalStore::open(&path).unwrap();
        let sessions = FakeSessions {
            context: context(),
            reject: false,
        };
        let credential = SessionCredential::new("verified-token");
        let plot_id = CultivationPlotId::parse("harvest-plot").unwrap();
        let cycle_id = CropCycleId::parse("harvest-cycle").unwrap();

        apply_cultivation_command(
            &sessions,
            &credential,
            &store,
            CultivationCommand::RegisterPlot(
                CultivationPlot::new(plot_id.clone(), "Harvest plot", 100.0).unwrap(),
            ),
        )
        .unwrap();
        apply_cultivation_command(
            &sessions,
            &credential,
            &store,
            CultivationCommand::StartCycle(
                CropCycle::new(
                    cycle_id.clone(),
                    plot_id.clone(),
                    "tomato",
                    1_700_000_000,
                    Some(1_700_100_000),
                )
                .unwrap(),
            ),
        )
        .unwrap();
        apply_cultivation_command(
            &sessions,
            &credential,
            &store,
            CultivationCommand::CompleteCycle {
                cycle_id: cycle_id.clone(),
                harvest_operation_id: cultureops_green_tech::CultivationOperationId::parse(
                    "harvest-operation",
                )
                .unwrap(),
                harvested_at: 1_700_090_000,
                yield_kg: 45.0,
            },
        )
        .unwrap();

        let restored = get_cultivation_cycle(&sessions, &credential, &store, &cycle_id).unwrap();
        assert_eq!(
            restored.status(),
            cultureops_green_tech::CropCycleStatus::Completed
        );
        assert_eq!(restored.yield_kg(), Some(45.0));

        let summary =
            get_cultivation_production_summary_for_plot(&sessions, &credential, &store, &plot_id)
                .unwrap();
        assert_eq!(summary.active_cycles(), 0);
        assert_eq!(summary.completed_cycles(), 1);
        assert_eq!(summary.total_harvest_kg(), 45.0);
        assert_eq!(summary.average_yield_kg_per_m2(), Some(0.45));

        let rejected_sessions = FakeSessions {
            context: context(),
            reject: true,
        };
        assert!(matches!(
            get_cultivation_production_summary_for_plot(
                &rejected_sessions,
                &credential,
                &store,
                &plot_id,
            ),
            Err(CultivationRuntimeError::Authentication(
                "invalid or expired session"
            ))
        ));

        drop(store);
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn authenticated_plot_dashboard_returns_cycles_progress_and_production_from_one_snapshot() {
        let path = database_path();
        let store = SqliteLocalStore::open(&path).unwrap();
        let sessions = FakeSessions {
            context: context(),
            reject: false,
        };
        let credential = SessionCredential::new("verified-token");
        let plot_id = CultivationPlotId::parse("dashboard-plot").unwrap();
        let completed_id = CropCycleId::parse("dashboard-completed").unwrap();
        let active_id = CropCycleId::parse("dashboard-active").unwrap();

        apply_cultivation_command(
            &sessions,
            &credential,
            &store,
            CultivationCommand::RegisterPlot(
                CultivationPlot::new(plot_id.clone(), "Dashboard plot", 100.0).unwrap(),
            ),
        )
        .unwrap();
        apply_cultivation_command(
            &sessions,
            &credential,
            &store,
            CultivationCommand::StartCycle(
                CropCycle::new(
                    completed_id.clone(),
                    plot_id.clone(),
                    "tomato",
                    1_700_000_000,
                    Some(1_700_080_000),
                )
                .unwrap(),
            ),
        )
        .unwrap();
        apply_cultivation_command(
            &sessions,
            &credential,
            &store,
            CultivationCommand::CompleteCycle {
                cycle_id: completed_id,
                harvest_operation_id: cultureops_green_tech::CultivationOperationId::parse(
                    "dashboard-harvest",
                )
                .unwrap(),
                harvested_at: 1_700_090_000,
                yield_kg: 45.0,
            },
        )
        .unwrap();
        apply_cultivation_command(
            &sessions,
            &credential,
            &store,
            CultivationCommand::StartCycle(
                CropCycle::new(
                    active_id,
                    plot_id.clone(),
                    "pepper",
                    1_700_100_000,
                    Some(1_700_150_000),
                )
                .unwrap(),
            ),
        )
        .unwrap();

        let dashboard =
            get_cultivation_plot_dashboard(&sessions, &credential, &store, &plot_id, 1_700_200_000)
                .unwrap();

        assert_eq!(dashboard.plot.name(), "Dashboard plot");
        assert_eq!(dashboard.cycles.len(), 2);
        assert_eq!(dashboard.cycles[0].cycle.crop_code(), "tomato");
        assert_eq!(
            dashboard.cycles[0].progress.status(),
            CropCycleStatus::Completed
        );
        assert_eq!(dashboard.cycles[0].progress.yield_kg(), Some(45.0));
        assert_eq!(dashboard.cycles[1].cycle.crop_code(), "pepper");
        assert_eq!(dashboard.cycles[1].progress.overdue_days(), Some(1));
        assert_eq!(dashboard.production.active_cycles(), 1);
        assert_eq!(dashboard.production.completed_cycles(), 1);
        assert_eq!(dashboard.production.total_harvest_kg(), 45.0);
        assert_eq!(dashboard.production.average_yield_kg_per_m2(), Some(0.45));

        drop(store);
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn authenticated_cultivation_update_commits_domain_changes_atomically() {
        let path = database_path();
        let store = SqliteLocalStore::open(&path).unwrap();
        let sessions = FakeSessions {
            context: context(),
            reject: false,
        };
        let credential = SessionCredential::new("verified-token");

        update_cultivation_register(&sessions, &credential, &store, |register| {
            let plot_id = CultivationPlotId::parse("atomic-plot").unwrap();
            register.register_plot(CultivationPlot::new(plot_id.clone(), "Atomic plot", 50.0)?)?;
            register.start_cycle(CropCycle::new(
                CropCycleId::parse("atomic-cycle").unwrap(),
                plot_id,
                "tomato",
                1_700_000_000,
                None,
            )?)?;
            Ok(())
        })
        .unwrap();

        let restored = load_cultivation_register(&sessions, &credential, &store).unwrap();
        assert_eq!(
            restored
                .cycle(&CropCycleId::parse("atomic-cycle").unwrap())
                .unwrap()
                .crop_code(),
            "tomato"
        );

        let invalid = update_cultivation_register(&sessions, &credential, &store, |register| {
            register.record_operation(
                &CropCycleId::parse("atomic-cycle").unwrap(),
                CultivationOperation::new(
                    CultivationOperationId::parse("before-planting").unwrap(),
                    1_699_999_999,
                    CultivationOperationKind::Irrigation,
                    None,
                    None,
                    None,
                )?,
            )?;
            Ok(())
        });
        assert!(matches!(
            invalid,
            Err(CultivationRuntimeError::Domain(
                cultureops_green_tech::CultivationError::OperationBeforePlanting
            ))
        ));

        let unchanged = load_cultivation_register(&sessions, &credential, &store).unwrap();
        assert!(unchanged
            .cycle(&CropCycleId::parse("atomic-cycle").unwrap())
            .unwrap()
            .operations()
            .is_empty());

        drop(store);
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn authenticated_cached_summary_is_available_offline_and_excludes_other_quality_from_metrics() {
        let path = database_path();
        let store = SqliteLocalStore::open(&path).unwrap();
        let sites = sites();
        let query = query();
        let accepted = ExternalEnvironmentalObservation::new(
            EnvironmentalObservationId::parse("runtime-summary-accepted").unwrap(),
            EnvironmentalLocationId::parse("field-a").unwrap(),
            EnvironmentalProvider::NasaPower,
            "POWER",
            "air_temperature_mean",
            18.5,
            "degC",
            1_704_067_200,
            1_704_153_600,
            1_704_240_000,
            Some(55_000.0),
            EnvironmentalObservationKind::GriddedEstimate,
            EnvironmentalQuality::Accepted,
            "https://power.larc.nasa.gov/api/temporal/daily",
        )
        .unwrap();
        let suspect = ExternalEnvironmentalObservation::new(
            EnvironmentalObservationId::parse("runtime-summary-suspect").unwrap(),
            EnvironmentalLocationId::parse("field-a").unwrap(),
            EnvironmentalProvider::NasaPower,
            "POWER",
            "air_temperature_mean",
            99.0,
            "degC",
            1_704_153_600,
            1_704_240_000,
            1_704_240_000,
            Some(55_000.0),
            EnvironmentalObservationKind::GriddedEstimate,
            EnvironmentalQuality::Suspect,
            "https://power.larc.nasa.gov/api/temporal/daily",
        )
        .unwrap();
        let register =
            EnvironmentalObservationRegister::new(vec![accepted, suspect], &sites).unwrap();
        let scope = LocalStorageScope::from_context(&context());
        let mut write = store.begin_local(&scope).unwrap();
        write.save_environmental_observations(&register).unwrap();
        write.commit().unwrap();

        let sessions = FakeSessions {
            context: context(),
            reject: false,
        };
        let summary = summarize_cached_environmental_context(
            &sessions,
            &SessionCredential::new("verified-token"),
            &store,
            &query,
            &sites,
        )
        .unwrap();

        assert_eq!(summary.observation_count(), 2);
        assert_eq!(summary.accepted_count(), 1);
        assert_eq!(summary.suspect_count(), 1);
        assert_eq!(
            summary.accepted_mean_from(
                EnvironmentalProvider::NasaPower,
                "POWER",
                "air_temperature_mean",
                "degC",
                EnvironmentalObservationKind::GriddedEstimate,
            ),
            Some(18.5)
        );

        drop(store);
        let _ = std::fs::remove_file(path);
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
        let (refresher, reader, _, _) = clients(Arc::clone(&post_calls), Arc::clone(&get_calls));

        let result = refresh_and_cache_nasa_power(
            &sessions,
            &SessionCredential::new("verified-token"),
            refresher,
            reader,
            &store,
            EnvironmentalContextRefreshRequest {
                query: &query(),
                sites: &sites(),
                force_refresh: false,
            },
        )
        .unwrap();

        assert_eq!(result.cached_observation_count, 1);
        assert_eq!(post_calls.load(Ordering::SeqCst), 1);
        assert_eq!(get_calls.load(Ordering::SeqCst), 1);

        let scope = LocalStorageScope::from_context(&context());
        let read = store.begin_local(&scope).unwrap();
        let restored = read.load_environmental_observations(&sites()).unwrap();
        let observation = restored
            .observation(
                &EnvironmentalObservationId::parse("e7f6d9b0-32f0-4c12-9b50-8c4b7a43a2b1").unwrap(),
            )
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
        let (refresher, reader, _, _) = clients(Arc::clone(&post_calls), Arc::clone(&get_calls));

        let result = refresh_and_cache_nasa_power(
            &sessions,
            &SessionCredential::new("invalid-token"),
            refresher,
            reader,
            &store,
            EnvironmentalContextRefreshRequest {
                query: &query(),
                sites: &sites(),
                force_refresh: false,
            },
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

    #[test]
    fn authenticated_laboratory_measurement_query_restores_scoped_history_offline() {
        use cultureops_core::{
            CultureId, MeasurementHistoryPort, MeasurementId, MeasurementRecord, ObservationTarget,
        };

        let path = database_path();
        let store = SqliteLocalStore::open(&path).unwrap();
        let sessions = FakeSessions {
            context: context(),
            reject: false,
        };
        let target = ObservationTarget::Culture(CultureId::parse("lab-culture-1").unwrap());
        let measurement = MeasurementRecord::new(
            MeasurementId::parse("lab-measurement-1").unwrap(),
            target.clone(),
            "temperature",
            23.5,
            "Cel",
            1_704_067_200,
            Some("probe-method".to_owned()),
            Some("thermometer-01".to_owned()),
        )
        .unwrap();

        let scope = LocalStorageScope::from_context(&context());
        let mut write = store.begin_local(&scope).unwrap();
        assert_eq!(
            MeasurementHistoryPort::append(&store, &mut write, &context(), measurement, 0).unwrap(),
            1
        );
        write.commit().unwrap();

        let restored = get_laboratory_measurements_for_target(
            &sessions,
            &SessionCredential::new("verified-token"),
            &store,
            &target,
        )
        .unwrap();

        assert_eq!(restored.measurements().len(), 1);
        let record = &restored.measurements()[0];
        assert_eq!(record.id(), "lab-measurement-1");
        assert_eq!(record.variable_code(), "temperature");
        assert_eq!(record.value(), 23.5);
        assert_eq!(record.unit_code(), "Cel");
        assert_eq!(record.measured_at(), 1_704_067_200);
        assert_eq!(record.method_code(), Some("probe-method"));
        assert_eq!(record.instrument_id(), Some("thermometer-01"));

        drop(store);
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn authenticated_laboratory_measurement_command_appends_and_reads_revisioned_history() {
        use cultureops_laboratory::{MeasurementRecord, MeasurementSubject};

        let path = database_path();
        let store = SqliteLocalStore::open(&path).unwrap();
        let sessions = FakeSessions {
            context: context(),
            reject: false,
        };
        let measurement = MeasurementRecord::new(
            "lab-command-measurement-1",
            MeasurementSubject::culture("lab-command-culture").unwrap(),
            "humidity",
            61.0,
            "%",
            1_704_067_300,
            Some("gravimetric".to_owned()),
            Some("sensor-02".to_owned()),
        )
        .unwrap();

        let revision = record_laboratory_measurement(
            &sessions,
            &SessionCredential::new("verified-token"),
            &store,
            measurement,
            0,
        )
        .unwrap();
        assert_eq!(revision, 1);

        let target = ObservationTarget::Culture(CultureId::parse("lab-command-culture").unwrap());
        let restored = get_laboratory_measurements_for_target(
            &sessions,
            &SessionCredential::new("verified-token"),
            &store,
            &target,
        )
        .unwrap();
        assert_eq!(restored.measurements().len(), 1);
        assert_eq!(restored.measurements()[0].value(), 61.0);
        assert_eq!(restored.measurements()[0].variable_code(), "humidity");

        drop(store);
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn laboratory_measurement_query_rejects_an_unauthenticated_session() {
        use cultureops_core::{CultureId, ObservationTarget};

        let path = database_path();
        let store = SqliteLocalStore::open(&path).unwrap();
        let sessions = FakeSessions {
            context: context(),
            reject: true,
        };
        let target = ObservationTarget::Culture(CultureId::parse("lab-culture-auth").unwrap());

        assert!(matches!(
            get_laboratory_measurements_for_target(
                &sessions,
                &SessionCredential::new("invalid-token"),
                &store,
                &target,
            ),
            Err(LaboratoryMeasurementRuntimeError::Authentication(
                "invalid or expired session"
            ))
        ));

        drop(store);
        let _ = std::fs::remove_file(path);
    }
}
