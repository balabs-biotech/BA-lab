//! Authenticated runtime access to locally persisted satellite NDVI products.

use cultureops_application_adapters::{
    compare_sentinel2_ndvi_rasters, export_satellite_ndvi_change_record_wgs84,
    Sentinel2NdviChangeMap, Sentinel2NdviRaster, Sentinel2TemporalChangeError,
};
use cultureops_core::{
    ApplicationTransaction, LocalStorageScope, SessionAuthenticationPort, SessionCredential,
};
use cultureops_green_tech::{
    compare_ndvi_products, SatelliteNdviChangeRecord, SatelliteNdviProduct, SatelliteSceneEvidence,
};
use cultureops_storage_sqlite::{SqliteLocalStore, SqliteStorageError};

/// Failure stages for authenticated local satellite-index access.
#[derive(Debug)]
pub enum SatelliteNdviRuntimeError<AuthenticationError> {
    MissingCredential,
    Authentication(AuthenticationError),
    Storage(SqliteStorageError),
}

/// Saves a validated NDVI product in the authenticated user's local SQLite scope.
/// Source scene evidence must already exist in that same scope.
pub fn save_satellite_ndvi_product<S>(
    sessions: &S,
    credential: &SessionCredential,
    store: &SqliteLocalStore,
    product: &SatelliteNdviProduct,
) -> Result<(), SatelliteNdviRuntimeError<S::Error>>
where
    S: SessionAuthenticationPort,
{
    if credential.is_empty() {
        return Err(SatelliteNdviRuntimeError::MissingCredential);
    }
    let context = sessions
        .authenticate(credential)
        .map_err(SatelliteNdviRuntimeError::Authentication)?;
    let scope = LocalStorageScope::from_context(&context);
    let mut transaction = store
        .begin_local(&scope)
        .map_err(SatelliteNdviRuntimeError::Storage)?;
    transaction
        .put_satellite_ndvi_product(product)
        .map_err(SatelliteNdviRuntimeError::Storage)?;
    transaction
        .commit()
        .map_err(SatelliteNdviRuntimeError::Storage)
}

/// Loads and revalidates one NDVI product in the authenticated user's local scope.
/// Returns None when the scene has no calculated product in that scope.
pub fn load_satellite_ndvi_product<S>(
    sessions: &S,
    credential: &SessionCredential,
    store: &SqliteLocalStore,
    scene_id: &str,
) -> Result<Option<SatelliteNdviProduct>, SatelliteNdviRuntimeError<S::Error>>
where
    S: SessionAuthenticationPort,
{
    if credential.is_empty() {
        return Err(SatelliteNdviRuntimeError::MissingCredential);
    }
    let context = sessions
        .authenticate(credential)
        .map_err(SatelliteNdviRuntimeError::Authentication)?;
    let scope = LocalStorageScope::from_context(&context);
    let transaction = store
        .begin_local(&scope)
        .map_err(SatelliteNdviRuntimeError::Storage)?;
    let product = transaction
        .load_satellite_ndvi_product(scene_id)
        .map_err(SatelliteNdviRuntimeError::Storage)?;
    transaction
        .commit()
        .map_err(SatelliteNdviRuntimeError::Storage)?;
    Ok(product)
}

/// Persists a compact geospatial change record after authenticating the caller.
pub fn save_satellite_ndvi_change_record<S>(
    sessions: &S,
    credential: &SessionCredential,
    store: &SqliteLocalStore,
    record: &SatelliteNdviChangeRecord,
) -> Result<(), SatelliteNdviRuntimeError<S::Error>>
where
    S: SessionAuthenticationPort,
{
    if credential.is_empty() {
        return Err(SatelliteNdviRuntimeError::MissingCredential);
    }
    let context = sessions
        .authenticate(credential)
        .map_err(SatelliteNdviRuntimeError::Authentication)?;
    let scope = LocalStorageScope::from_context(&context);
    let mut transaction = store
        .begin_local(&scope)
        .map_err(SatelliteNdviRuntimeError::Storage)?;
    transaction
        .put_satellite_ndvi_change_record(record)
        .map_err(SatelliteNdviRuntimeError::Storage)?;
    transaction
        .commit()
        .map_err(SatelliteNdviRuntimeError::Storage)
}

/// Loads a compact change record from the authenticated user's local scope.
pub fn load_satellite_ndvi_change_record<S>(
    sessions: &S,
    credential: &SessionCredential,
    store: &SqliteLocalStore,
    earlier_scene_id: &str,
    later_scene_id: &str,
) -> Result<Option<SatelliteNdviChangeRecord>, SatelliteNdviRuntimeError<S::Error>>
where
    S: SessionAuthenticationPort,
{
    if credential.is_empty() {
        return Err(SatelliteNdviRuntimeError::MissingCredential);
    }
    let context = sessions
        .authenticate(credential)
        .map_err(SatelliteNdviRuntimeError::Authentication)?;
    let scope = LocalStorageScope::from_context(&context);
    let transaction = store
        .begin_local(&scope)
        .map_err(SatelliteNdviRuntimeError::Storage)?;
    let record = transaction
        .load_satellite_ndvi_change_record(earlier_scene_id, later_scene_id)
        .map_err(SatelliteNdviRuntimeError::Storage)?;
    transaction
        .commit()
        .map_err(SatelliteNdviRuntimeError::Storage)?;
    Ok(record)
}

/// Failures while downloading, decoding and persisting one authenticated Sentinel-2 NDVI product.
#[derive(Debug)]
pub enum Sentinel2NdviProcessingRuntimeError<AuthenticationError> {
    MissingCredential,
    Authentication(AuthenticationError),
    SceneNotInLocalScope,
    UnsupportedProvider,
    Storage(SqliteStorageError),
    Provider(cultureops_application_adapters::StacClientError),
    AssetDownload {
        asset_key: &'static str,
        source: cultureops_application_adapters::StacAssetDownloadError,
    },
    Pipeline(cultureops_application_adapters::Sentinel2AssetPipelineError),
}

/// Resolves fresh B04/B08 links, downloads both assets under a caller-supplied
/// byte cap, calculates NDVI through a bounded streaming window decoder, and
/// persists only a validated result in the authenticated user's SQLite scope.
///
/// Authentication and local scene lookup happen before any provider request.
/// Provider URLs remain transient and are never written to local storage.
#[allow(clippy::too_many_arguments)]
pub fn calculate_and_save_authenticated_sentinel2_ndvi<S, T, A, D>(
    sessions: &S,
    credential: &SessionCredential,
    store: &SqliteLocalStore,
    client: &cultureops_application_adapters::StacItemSearchClient<T>,
    asset_transport: &A,
    decoder: &D,
    scene_id: &str,
    max_asset_bytes: usize,
    limits: cultureops_application_adapters::Sentinel2RasterWindowDecodeLimits,
) -> Result<SatelliteNdviProduct, Sentinel2NdviProcessingRuntimeError<S::Error>>
where
    S: SessionAuthenticationPort,
    T: cultureops_application_adapters::StacHttpTransport,
    A: cultureops_application_adapters::StacAssetHttpTransport,
    D: cultureops_application_adapters::Sentinel2RasterWindowDecoder,
{
    if credential.is_empty() {
        return Err(Sentinel2NdviProcessingRuntimeError::MissingCredential);
    }
    let context = sessions
        .authenticate(credential)
        .map_err(Sentinel2NdviProcessingRuntimeError::Authentication)?;
    let scope = LocalStorageScope::from_context(&context);

    let read = store
        .begin_local(&scope)
        .map_err(Sentinel2NdviProcessingRuntimeError::Storage)?;
    let evidence = read
        .load_satellite_scene_evidence(scene_id)
        .map_err(Sentinel2NdviProcessingRuntimeError::Storage)?;
    read.commit()
        .map_err(Sentinel2NdviProcessingRuntimeError::Storage)?;
    let evidence = evidence.ok_or(Sentinel2NdviProcessingRuntimeError::SceneNotInLocalScope)?;
    if evidence.scene().provider()
        != cultureops_green_tech::EnvironmentalProvider::CopernicusSentinel2
    {
        return Err(Sentinel2NdviProcessingRuntimeError::UnsupportedProvider);
    }

    let red = client
        .download_scene_asset_with_metadata(
            evidence.scene(),
            "B04",
            asset_transport,
            max_asset_bytes,
        )
        .map_err(
            |source| Sentinel2NdviProcessingRuntimeError::AssetDownload {
                asset_key: "B04",
                source,
            },
        )?;
    let nir = client
        .download_scene_asset_with_metadata(
            evidence.scene(),
            "B08",
            asset_transport,
            max_asset_bytes,
        )
        .map_err(
            |source| Sentinel2NdviProcessingRuntimeError::AssetDownload {
                asset_key: "B08",
                source,
            },
        )?;
    let product = cultureops_application_adapters::calculate_sentinel2_ndvi_from_windowed_assets(
        &evidence,
        &red.downloaded,
        Some(&red.metadata),
        &nir.downloaded,
        Some(&nir.metadata),
        decoder,
        limits,
    )
    .map_err(Sentinel2NdviProcessingRuntimeError::Pipeline)?;

    let mut write = store
        .begin_local(&scope)
        .map_err(Sentinel2NdviProcessingRuntimeError::Storage)?;
    write
        .put_satellite_ndvi_product(&product)
        .map_err(Sentinel2NdviProcessingRuntimeError::Storage)?;
    write
        .commit()
        .map_err(Sentinel2NdviProcessingRuntimeError::Storage)?;
    Ok(product)
}

/// Native convenience entry point using the concrete GeoTIFF/COG window decoder.
///
/// This composes the authenticated scene lookup, transient B04/B08 download,
/// bounded raster-window decode, NDVI calculation and scoped persistence.
#[cfg(not(target_arch = "wasm32"))]
#[allow(clippy::too_many_arguments)]
pub fn calculate_and_save_authenticated_sentinel2_ndvi_geotiff<S, T, A>(
    sessions: &S,
    credential: &SessionCredential,
    store: &SqliteLocalStore,
    client: &cultureops_application_adapters::StacItemSearchClient<T>,
    asset_transport: &A,
    scene_id: &str,
    max_asset_bytes: usize,
    limits: cultureops_application_adapters::Sentinel2RasterWindowDecodeLimits,
) -> Result<SatelliteNdviProduct, Sentinel2NdviProcessingRuntimeError<S::Error>>
where
    S: SessionAuthenticationPort,
    T: cultureops_application_adapters::StacHttpTransport,
    A: cultureops_application_adapters::StacAssetHttpTransport,
{
    calculate_and_save_authenticated_sentinel2_ndvi(
        sessions,
        credential,
        store,
        client,
        asset_transport,
        &cultureops_application_adapters::Sentinel2GeoTiffWindowDecoder,
        scene_id,
        max_asset_bytes,
        limits,
    )
}

/// Failures while comparing and persisting two authenticated NDVI rasters.
#[derive(Debug)]
pub enum SatelliteNdviPersistRuntimeError<AuthenticationError> {
    MissingCredential,
    Authentication(AuthenticationError),
    Raster(Sentinel2TemporalChangeError),
    InvalidChangeRecord(cultureops_green_tech::SatelliteNdviChangeRecordError),
    Storage(SqliteStorageError),
}

/// Compares aligned rasters and persists their compact result in the caller's local scope.
/// The two scene proofs and their acquisition timestamps are revalidated by SQLite.
#[allow(clippy::too_many_arguments)]
pub fn compare_and_save_authenticated_satellite_ndvi_change<S>(
    sessions: &S,
    credential: &SessionCredential,
    store: &SqliteLocalStore,
    earlier_scene_id: &str,
    later_scene_id: &str,
    earlier: &Sentinel2NdviRaster,
    later: &Sentinel2NdviRaster,
    stable_threshold: f64,
) -> Result<SatelliteNdviChangeRecord, SatelliteNdviPersistRuntimeError<S::Error>>
where
    S: SessionAuthenticationPort,
{
    if credential.is_empty() {
        return Err(SatelliteNdviPersistRuntimeError::MissingCredential);
    }
    let context = sessions
        .authenticate(credential)
        .map_err(SatelliteNdviPersistRuntimeError::Authentication)?;
    let change = compare_sentinel2_ndvi_rasters(earlier, later, stable_threshold)
        .map_err(SatelliteNdviPersistRuntimeError::Raster)?;
    let record = SatelliteNdviChangeRecord::new(
        earlier_scene_id,
        change.earlier_acquired_at(),
        later_scene_id,
        change.later_acquired_at(),
        change.grid().crs(),
        change.width(),
        change.height(),
        *change.grid().transform(),
        stable_threshold,
        change.improved_pixels(),
        change.degraded_pixels(),
        change.stable_pixels(),
        change.no_data_pixels(),
    )
    .map_err(SatelliteNdviPersistRuntimeError::InvalidChangeRecord)?;
    let scope = LocalStorageScope::from_context(&context);
    let mut transaction = store
        .begin_local(&scope)
        .map_err(SatelliteNdviPersistRuntimeError::Storage)?;
    transaction
        .put_satellite_ndvi_change_record(&record)
        .map_err(SatelliteNdviPersistRuntimeError::Storage)?;
    transaction
        .commit()
        .map_err(SatelliteNdviPersistRuntimeError::Storage)?;
    Ok(record)
}

/// Lists validated NDVI change records chronologically in the authenticated user's local scope.
pub fn list_authenticated_satellite_ndvi_change_history<S>(
    sessions: &S,
    credential: &SessionCredential,
    store: &SqliteLocalStore,
) -> Result<Vec<SatelliteNdviChangeRecord>, SatelliteNdviRuntimeError<S::Error>>
where
    S: SessionAuthenticationPort,
{
    if credential.is_empty() {
        return Err(SatelliteNdviRuntimeError::MissingCredential);
    }
    let context = sessions
        .authenticate(credential)
        .map_err(SatelliteNdviRuntimeError::Authentication)?;
    let scope = LocalStorageScope::from_context(&context);
    let transaction = store
        .begin_local(&scope)
        .map_err(SatelliteNdviRuntimeError::Storage)?;
    let records = transaction
        .list_satellite_ndvi_change_records_chronological()
        .map_err(SatelliteNdviRuntimeError::Storage)?;
    transaction
        .commit()
        .map_err(SatelliteNdviRuntimeError::Storage)?;
    Ok(records)
}

/// Failures while exporting the authenticated user's persisted NDVI history for web maps.
#[derive(Debug)]
pub enum SatelliteNdviHistoryMapRuntimeError<AuthenticationError> {
    MissingCredential,
    Authentication(AuthenticationError),
    Storage(SqliteStorageError),
    Projection(Sentinel2TemporalChangeError),
}

/// Lists persisted NDVI changes in chronological order and exports each footprint
/// as WGS84 GeoJSON. Only compact records and scene provenance are loaded from SQLite.
pub fn list_authenticated_satellite_ndvi_change_history_wgs84<S>(
    sessions: &S,
    credential: &SessionCredential,
    store: &SqliteLocalStore,
) -> Result<Vec<serde_json::Value>, SatelliteNdviHistoryMapRuntimeError<S::Error>>
where
    S: SessionAuthenticationPort,
{
    if credential.is_empty() {
        return Err(SatelliteNdviHistoryMapRuntimeError::MissingCredential);
    }
    let context = sessions
        .authenticate(credential)
        .map_err(SatelliteNdviHistoryMapRuntimeError::Authentication)?;
    let scope = LocalStorageScope::from_context(&context);
    let transaction = store
        .begin_local(&scope)
        .map_err(SatelliteNdviHistoryMapRuntimeError::Storage)?;
    let records = transaction
        .list_satellite_ndvi_change_records_chronological()
        .map_err(SatelliteNdviHistoryMapRuntimeError::Storage)?;
    transaction
        .commit()
        .map_err(SatelliteNdviHistoryMapRuntimeError::Storage)?;
    records
        .iter()
        .map(|record| {
            export_satellite_ndvi_change_record_wgs84(record)
                .map_err(SatelliteNdviHistoryMapRuntimeError::Projection)
        })
        .collect()
}

/// One authenticated, offline-ready scene card for the GreenTech dashboard.
/// The derived product is optional until NDVI processing has completed.
#[derive(Clone, Debug, PartialEq)]
pub struct SatelliteNdviDashboard {
    pub evidence: SatelliteSceneEvidence,
    pub product: Option<SatelliteNdviProduct>,
}

/// Loads scene provenance and its optional NDVI result from one authenticated
/// local SQLite scope. Returns None when the scene is not stored on this device.
pub fn get_satellite_ndvi_dashboard<S>(
    sessions: &S,
    credential: &SessionCredential,
    store: &SqliteLocalStore,
    scene_id: &str,
) -> Result<Option<SatelliteNdviDashboard>, SatelliteNdviRuntimeError<S::Error>>
where
    S: SessionAuthenticationPort,
{
    if credential.is_empty() {
        return Err(SatelliteNdviRuntimeError::MissingCredential);
    }
    let context = sessions
        .authenticate(credential)
        .map_err(SatelliteNdviRuntimeError::Authentication)?;
    let scope = LocalStorageScope::from_context(&context);
    let transaction = store
        .begin_local(&scope)
        .map_err(SatelliteNdviRuntimeError::Storage)?;
    let Some(evidence) = transaction
        .load_satellite_scene_evidence(scene_id)
        .map_err(SatelliteNdviRuntimeError::Storage)?
    else {
        transaction
            .commit()
            .map_err(SatelliteNdviRuntimeError::Storage)?;
        return Ok(None);
    };
    let product = transaction
        .load_satellite_ndvi_product(scene_id)
        .map_err(SatelliteNdviRuntimeError::Storage)?;
    transaction
        .commit()
        .map_err(SatelliteNdviRuntimeError::Storage)?;
    Ok(Some(SatelliteNdviDashboard { evidence, product }))
}

/// Lists the authenticated user's locally available satellite scenes, newest first,
/// and attaches each scene's optional NDVI summary for an offline dashboard.
pub fn list_satellite_ndvi_dashboard<S>(
    sessions: &S,
    credential: &SessionCredential,
    store: &SqliteLocalStore,
) -> Result<Vec<SatelliteNdviDashboard>, SatelliteNdviRuntimeError<S::Error>>
where
    S: SessionAuthenticationPort,
{
    if credential.is_empty() {
        return Err(SatelliteNdviRuntimeError::MissingCredential);
    }
    let context = sessions
        .authenticate(credential)
        .map_err(SatelliteNdviRuntimeError::Authentication)?;
    let scope = LocalStorageScope::from_context(&context);
    let transaction = store
        .begin_local(&scope)
        .map_err(SatelliteNdviRuntimeError::Storage)?;
    let evidence = transaction
        .list_satellite_scene_evidence()
        .map_err(SatelliteNdviRuntimeError::Storage)?;
    let mut dashboard = Vec::with_capacity(evidence.len());
    for scene in evidence {
        let product = transaction
            .load_satellite_ndvi_product(scene.scene().id().as_str())
            .map_err(SatelliteNdviRuntimeError::Storage)?;
        dashboard.push(SatelliteNdviDashboard {
            evidence: scene,
            product,
        });
    }
    transaction
        .commit()
        .map_err(SatelliteNdviRuntimeError::Storage)?;
    Ok(dashboard)
}

/// Result of comparing two chronological NDVI acquisitions for the same area.
/// Positive values indicate a higher later mean; negative values indicate a lower one.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SatelliteNdviTemporalComparison {
    pub earlier_acquired_at: i64,
    pub later_acquired_at: i64,
    pub earlier_mean: f64,
    pub later_mean: f64,
    pub mean_change: f64,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum SatelliteNdviComparisonError {
    NonChronologicalAcquisitions,
    IncompatibleProducts,
}

/// Authenticated raster-comparison failures, including explicit grid/data validation.
#[derive(Debug)]
pub enum SatelliteNdviRasterRuntimeError<AuthenticationError> {
    MissingCredential,
    Authentication(AuthenticationError),
    Raster(Sentinel2TemporalChangeError),
}

/// Authenticates the caller before comparing decoded, georeferenced NDVI rasters.
/// Decoding remains the adapter's responsibility; this function validates chronology,
/// grid identity and pixel deltas without persisting raster data.
pub fn compare_authenticated_satellite_ndvi_rasters<S>(
    sessions: &S,
    credential: &SessionCredential,
    earlier: &Sentinel2NdviRaster,
    later: &Sentinel2NdviRaster,
    stable_threshold: f64,
) -> Result<Sentinel2NdviChangeMap, SatelliteNdviRasterRuntimeError<S::Error>>
where
    S: SessionAuthenticationPort,
{
    if credential.is_empty() {
        return Err(SatelliteNdviRasterRuntimeError::MissingCredential);
    }
    sessions
        .authenticate(credential)
        .map_err(SatelliteNdviRasterRuntimeError::Authentication)?;
    compare_sentinel2_ndvi_rasters(earlier, later, stable_threshold)
        .map_err(SatelliteNdviRasterRuntimeError::Raster)
}

/// Compares scene-level NDVI means. This does not claim per-pixel change detection:
/// that requires spatially aligned raster products, not only aggregate statistics.
/// Authenticates the caller, compares aligned NDVI rasters, and exports the
/// resulting tile footprints as WGS84 GeoJSON coordinates for web-map consumers.
/// Unsupported source projections are returned as explicit raster errors.
pub fn compare_authenticated_satellite_ndvi_rasters_wgs84<S>(
    sessions: &S,
    credential: &SessionCredential,
    earlier: &Sentinel2NdviRaster,
    later: &Sentinel2NdviRaster,
    stable_threshold: f64,
) -> Result<serde_json::Value, SatelliteNdviRasterRuntimeError<S::Error>>
where
    S: SessionAuthenticationPort,
{
    let change = compare_authenticated_satellite_ndvi_rasters(
        sessions,
        credential,
        earlier,
        later,
        stable_threshold,
    )?;
    change
        .to_wgs84_feature_collection()
        .map_err(SatelliteNdviRasterRuntimeError::Raster)
}

pub fn compare_satellite_ndvi_products(
    earlier: &SatelliteNdviProduct,
    later: &SatelliteNdviProduct,
) -> Result<SatelliteNdviTemporalComparison, SatelliteNdviComparisonError> {
    if later.acquired_at() <= earlier.acquired_at() {
        return Err(SatelliteNdviComparisonError::NonChronologicalAcquisitions);
    }
    let change = compare_ndvi_products(earlier, later)
        .map_err(|_| SatelliteNdviComparisonError::IncompatibleProducts)?;
    Ok(SatelliteNdviTemporalComparison {
        earlier_acquired_at: earlier.acquired_at(),
        later_acquired_at: later.acquired_at(),
        earlier_mean: earlier.mean(),
        later_mean: later.mean(),
        mean_change: change.mean_delta(),
    })
}

/// Lists the authenticated user's validated NDVI products in acquisition order.
/// Products are reloaded against their own durable scene evidence; this is the
/// chronological data source for historical satellite charts and comparisons.
pub fn list_authenticated_satellite_ndvi_products_chronological<S>(
    sessions: &S,
    credential: &SessionCredential,
    store: &SqliteLocalStore,
) -> Result<Vec<SatelliteNdviProduct>, SatelliteNdviRuntimeError<S::Error>>
where
    S: SessionAuthenticationPort,
{
    if credential.is_empty() {
        return Err(SatelliteNdviRuntimeError::MissingCredential);
    }
    let context = sessions
        .authenticate(credential)
        .map_err(SatelliteNdviRuntimeError::Authentication)?;
    let scope = LocalStorageScope::from_context(&context);
    let transaction = store
        .begin_local(&scope)
        .map_err(SatelliteNdviRuntimeError::Storage)?;
    let products = transaction
        .list_satellite_ndvi_products_chronological()
        .map_err(SatelliteNdviRuntimeError::Storage)?;
    transaction
        .commit()
        .map_err(SatelliteNdviRuntimeError::Storage)?;
    Ok(products)
}

/// Summarizes the authenticated local NDVI time series.
/// The storage layer revalidates every product and requires at least two
/// compatible acquisitions; no provider call or raster download is performed.
pub fn summarize_authenticated_satellite_ndvi_trend<S>(
    sessions: &S,
    credential: &SessionCredential,
    store: &SqliteLocalStore,
) -> Result<Option<cultureops_green_tech::SatelliteNdviTrend>, SatelliteNdviRuntimeError<S::Error>>
where
    S: SessionAuthenticationPort,
{
    if credential.is_empty() {
        return Err(SatelliteNdviRuntimeError::MissingCredential);
    }
    let context = sessions
        .authenticate(credential)
        .map_err(SatelliteNdviRuntimeError::Authentication)?;
    let scope = LocalStorageScope::from_context(&context);
    let transaction = store
        .begin_local(&scope)
        .map_err(SatelliteNdviRuntimeError::Storage)?;
    let trend = transaction
        .summarize_satellite_ndvi_trend_chronological()
        .map_err(SatelliteNdviRuntimeError::Storage)?;
    transaction
        .commit()
        .map_err(SatelliteNdviRuntimeError::Storage)?;
    Ok(trend)
}


/// One downloaded four-layer AppEEARS acquisition with its independent MCD43A2 evidence.
pub struct AuthenticatedAppeearsModisAcquisition<'a> {
    /// ISO date from the AppEEARS bundle filename (YYYY-MM-DD).
    pub date: &'a str,
    /// Scene evidence id for the MCD43A2 quality product for the same date.
    pub quality_scene_id: &'a str,
    pub red: &'a cultureops_application_adapters::StacDownloadedAsset,
    pub nir: &'a cultureops_application_adapters::StacDownloadedAsset,
    pub red_quality: &'a cultureops_application_adapters::StacDownloadedAsset,
    pub nir_quality: &'a cultureops_application_adapters::StacDownloadedAsset,
}

/// Failures in the authenticated MODIS download-to-local-product use case.
#[derive(Debug)]
pub enum ModisNdviRuntimeError<AuthenticationError> {
    MissingCredential,
    Authentication(AuthenticationError),
    SceneNotInLocalScope,
    EmptySeries,
    InvalidAcquisitionDate,
    AssetSceneMismatch,
    SceneDateMismatch,
    Storage(SqliteStorageError),
    Pipeline(cultureops_application_adapters::Mcd43a4AssetPipelineError),
}

/// Processes a complete AppEEARS multi-date bundle in one authenticated scope.
///
/// Each date requires four downloaded GeoTIFFs sharing one MCD43A4 scene id and
/// a separate MCD43A2 scene-evidence record for quality provenance. All products
/// and their quality provenance are committed atomically after every date passes.
pub fn calculate_and_save_authenticated_appeears_modis_series<S>(
    sessions: &S,
    credential: &SessionCredential,
    store: &SqliteLocalStore,
    acquisitions: &[AuthenticatedAppeearsModisAcquisition<'_>],
    limits: cultureops_application_adapters::Mcd43a4RasterWindowDecodeLimits,
    policy: cultureops_application_adapters::Mcd43a2QualityPolicy,
) -> Result<
    Vec<cultureops_application_adapters::Mcd43a4QualityFilteredProduct>,
    ModisNdviRuntimeError<S::Error>,
>
where
    S: SessionAuthenticationPort,
{
    if credential.is_empty() {
        return Err(ModisNdviRuntimeError::MissingCredential);
    }
    if acquisitions.is_empty() {
        return Err(ModisNdviRuntimeError::EmptySeries);
    }
    let context = sessions
        .authenticate(credential)
        .map_err(ModisNdviRuntimeError::Authentication)?;
    let scope = LocalStorageScope::from_context(&context);

    let read = store
        .begin_local(&scope)
        .map_err(ModisNdviRuntimeError::Storage)?;
    let mut evidence_pairs = Vec::with_capacity(acquisitions.len());
    let mut seen_scenes = std::collections::BTreeSet::new();
    let mut previous_date: Option<&str> = None;
    for acquisition in acquisitions {
        if previous_date.is_some_and(|previous| previous >= acquisition.date) {
            return Err(ModisNdviRuntimeError::InvalidAcquisitionDate);
        }
        previous_date = Some(acquisition.date);
        let (day_start, day_end) = appeears_utc_day_bounds(acquisition.date)
            .ok_or(ModisNdviRuntimeError::InvalidAcquisitionDate)?;
        let scene_id = &acquisition.red.scene_id;
        if !seen_scenes.insert(scene_id.as_str()) {
            return Err(ModisNdviRuntimeError::AssetSceneMismatch);
        }
        if [
            acquisition.nir,
            acquisition.red_quality,
            acquisition.nir_quality,
        ]
        .iter()
        .any(|asset| asset.scene_id != *scene_id)
            || acquisition.red.key != "red"
            || acquisition.nir.key != "nir"
            || acquisition.red_quality.key != "red_quality"
            || acquisition.nir_quality.key != "nir_quality"
        {
            return Err(ModisNdviRuntimeError::AssetSceneMismatch);
        }
        let evidence = read
            .load_satellite_scene_evidence(scene_id)
            .map_err(ModisNdviRuntimeError::Storage)?
            .ok_or(ModisNdviRuntimeError::SceneNotInLocalScope)?;
        let quality_evidence = read
            .load_satellite_scene_evidence(acquisition.quality_scene_id)
            .map_err(ModisNdviRuntimeError::Storage)?
            .ok_or(ModisNdviRuntimeError::SceneNotInLocalScope)?;
        let scene = evidence.scene();
        let quality_scene = quality_evidence.scene();
        if scene.provider() != cultureops_green_tech::EnvironmentalProvider::NasaModis
            || !matches!(scene.collection(), "MCD43A4.v061" | "MCD43A4_061")
            || scene.acquired_at() < day_start
            || scene.acquired_at() >= day_end
            || quality_scene.provider() != cultureops_green_tech::EnvironmentalProvider::NasaModis
            || !matches!(quality_scene.collection(), "MCD43A2.v061" | "MCD43A2_061")
            || quality_scene.acquired_at() != scene.acquired_at()
            || quality_scene.bbox_wgs84() != scene.bbox_wgs84()
        {
            return Err(ModisNdviRuntimeError::SceneDateMismatch);
        }
        evidence_pairs.push((evidence, quality_evidence));
    }
    read.commit().map_err(ModisNdviRuntimeError::Storage)?;

    let mut results = Vec::with_capacity(acquisitions.len());
    for (acquisition, (evidence, _quality_evidence)) in
        acquisitions.iter().zip(evidence_pairs.iter())
    {
        let result = cultureops_application_adapters::calculate_mcd43a4_ndvi_from_appeears_assets(
            evidence,
            acquisition.red,
            acquisition.nir,
            acquisition.red_quality,
            acquisition.nir_quality,
            limits,
            policy,
        )
        .map_err(ModisNdviRuntimeError::Pipeline)?;
        results.push(result);
    }

    let mut write = store
        .begin_local(&scope)
        .map_err(ModisNdviRuntimeError::Storage)?;
    for (acquisition, result) in acquisitions.iter().zip(results.iter()) {
        write
            .put_satellite_ndvi_product(&result.product)
            .map_err(ModisNdviRuntimeError::Storage)?;
        write
            .put_modis_ndvi_quality_provenance(
                &cultureops_storage_sqlite::ModisNdviQualityProvenance {
                    scene_id: acquisition.red.scene_id.clone(),
                    quality_scene_id: acquisition.quality_scene_id.to_owned(),
                    quality_asset_key: "data".to_owned(),
                    policy: match policy {
                        cultureops_application_adapters::Mcd43a2QualityPolicy::FullInversionsOnly => {
                            "full-inversions-only".to_owned()
                        }
                    },
                    rejected_pixels: result.quality_rejected_pixels,
                },
            )
            .map_err(ModisNdviRuntimeError::Storage)?;
    }
    write.commit().map_err(ModisNdviRuntimeError::Storage)?;
    Ok(results)
}

/// Sends the adapter's downloaded AppEEARS series directly through authenticated
/// evidence validation, NDVI calculation and atomic SQLite persistence.
pub fn calculate_and_save_authenticated_appeears_downloaded_modis_series<S>(
    sessions: &S,
    credential: &SessionCredential,
    store: &SqliteLocalStore,
    downloaded: &[cultureops_application_adapters::AppeearsModisDownloadedAcquisition],
    limits: cultureops_application_adapters::Mcd43a4RasterWindowDecodeLimits,
    policy: cultureops_application_adapters::Mcd43a2QualityPolicy,
) -> Result<
    Vec<cultureops_application_adapters::Mcd43a4QualityFilteredProduct>,
    ModisNdviRuntimeError<S::Error>,
>
where
    S: SessionAuthenticationPort,
{
    let acquisitions: Vec<_> = downloaded
        .iter()
        .map(|item| AuthenticatedAppeearsModisAcquisition {
            date: &item.date,
            quality_scene_id: &item.quality_scene_id,
            red: &item.red,
            nir: &item.nir,
            red_quality: &item.red_quality,
            nir_quality: &item.nir_quality,
        })
        .collect();

    calculate_and_save_authenticated_appeears_modis_series(
        sessions,
        credential,
        store,
        &acquisitions,
        limits,
        policy,
    )
}

/// Returns inclusive UTC-day start and exclusive next-day start for an ISO date.
fn appeears_utc_day_bounds(date: &str) -> Option<(i64, i64)> {
    let bytes = date.as_bytes();
    if bytes.len() != 10
        || bytes[4] != b'-'
        || bytes[7] != b'-'
        || bytes
            .iter()
            .enumerate()
            .any(|(index, byte)| !matches!(index, 4 | 7) && !byte.is_ascii_digit())
    {
        return None;
    }
    let mut parts = date.split('-');
    let year: i64 = parts.next()?.parse().ok()?;
    let month: i64 = parts.next()?.parse().ok()?;
    let day: i64 = parts.next()?.parse().ok()?;
    if parts.next().is_some() || !(1..=12).contains(&month) || year < 1 {
        return None;
    }
    let leap_year = year as u64;
    let leap = leap_year.is_multiple_of(4)
        && (!leap_year.is_multiple_of(100) || leap_year.is_multiple_of(400));
    let month_days = match month {
        2 if leap => 29,
        2 => 28,
        4 | 6 | 9 | 11 => 30,
        _ => 31,
    };
    if !(1..=month_days).contains(&day) {
        return None;
    }
    let adjusted_year = year - if month <= 2 { 1 } else { 0 };
    let era = if adjusted_year >= 0 {
        adjusted_year
    } else {
        adjusted_year - 399
    } / 400;
    let year_of_era = adjusted_year - era * 400;
    let adjusted_month = month + if month > 2 { -3 } else { 9 };
    let day_of_year = (153 * adjusted_month + 2) / 5 + day - 1;
    let day_of_era = year_of_era * 365 + year_of_era / 4 - year_of_era / 100 + day_of_year;
    let unix_days = era * 146_097 + day_of_era - 719_468;
    let start = unix_days.checked_mul(86_400)?;
    Some((start, start.checked_add(86_400)?))
}

/// Calculates a MODIS NDVI product using the scene evidence already stored in
/// the caller's scope. Authentication and evidence lookup precede decoding.
/// Only a successfully completed product is written to the local store.
pub fn calculate_and_save_authenticated_modis_ndvi<S, D>(
    sessions: &S,
    credential: &SessionCredential,
    store: &SqliteLocalStore,
    asset: &cultureops_application_adapters::StacDownloadedAsset,
    decoder: &D,
    limits: cultureops_application_adapters::Mcd43a4RasterWindowDecodeLimits,
) -> Result<SatelliteNdviProduct, ModisNdviRuntimeError<S::Error>>
where
    S: SessionAuthenticationPort,
    D: cultureops_application_adapters::Mcd43a4RasterWindowDecoder,
{
    if credential.is_empty() {
        return Err(ModisNdviRuntimeError::MissingCredential);
    }
    let context = sessions
        .authenticate(credential)
        .map_err(ModisNdviRuntimeError::Authentication)?;
    let scope = LocalStorageScope::from_context(&context);
    let read = store
        .begin_local(&scope)
        .map_err(ModisNdviRuntimeError::Storage)?;
    let evidence = read
        .load_satellite_scene_evidence(&asset.scene_id)
        .map_err(ModisNdviRuntimeError::Storage)?;
    read.commit().map_err(ModisNdviRuntimeError::Storage)?;
    let evidence = evidence.ok_or(ModisNdviRuntimeError::SceneNotInLocalScope)?;
    let product = cultureops_application_adapters::calculate_mcd43a4_ndvi_from_downloaded_asset(
        &evidence, asset, decoder, limits,
    )
    .map_err(ModisNdviRuntimeError::Pipeline)?;
    let mut write = store
        .begin_local(&scope)
        .map_err(ModisNdviRuntimeError::Storage)?;
    write
        .put_satellite_ndvi_product(&product)
        .map_err(ModisNdviRuntimeError::Storage)?;
    write.commit().map_err(ModisNdviRuntimeError::Storage)?;
    Ok(product)
}

/// Inputs for authenticated MODIS NDVI processing with paired quality evidence.
pub struct AuthenticatedModisQualityRequest<'a, D, Q> {
    pub asset: &'a cultureops_application_adapters::StacDownloadedAsset,
    pub quality_asset: &'a cultureops_application_adapters::StacDownloadedAsset,
    pub decoder: &'a D,
    pub quality_reader: &'a Q,
    pub limits: cultureops_application_adapters::Mcd43a4RasterWindowDecodeLimits,
    pub policy: cultureops_application_adapters::Mcd43a2QualityPolicy,
}

/// Processes paired MODIS reflectance and quality evidence in the caller's scope.
/// The returned rejection count is not stored separately by the current product schema.
pub fn calculate_and_save_authenticated_modis_ndvi_with_quality<S, D, Q>(
    sessions: &S,
    credential: &SessionCredential,
    store: &SqliteLocalStore,
    request: AuthenticatedModisQualityRequest<'_, D, Q>,
) -> Result<
    cultureops_application_adapters::Mcd43a4QualityFilteredProduct,
    ModisNdviRuntimeError<S::Error>,
>
where
    S: SessionAuthenticationPort,
    D: cultureops_application_adapters::Mcd43a4RasterWindowDecoder,
    Q: cultureops_application_adapters::Mcd43a2QualityWindowReader,
{
    if credential.is_empty() {
        return Err(ModisNdviRuntimeError::MissingCredential);
    }
    let context = sessions
        .authenticate(credential)
        .map_err(ModisNdviRuntimeError::Authentication)?;
    let scope = LocalStorageScope::from_context(&context);
    let read = store
        .begin_local(&scope)
        .map_err(ModisNdviRuntimeError::Storage)?;
    let evidence = read
        .load_satellite_scene_evidence(&request.asset.scene_id)
        .map_err(ModisNdviRuntimeError::Storage)?;
    let quality_evidence = read
        .load_satellite_scene_evidence(&request.quality_asset.scene_id)
        .map_err(ModisNdviRuntimeError::Storage)?;
    read.commit().map_err(ModisNdviRuntimeError::Storage)?;
    let evidence = evidence.ok_or(ModisNdviRuntimeError::SceneNotInLocalScope)?;
    let quality_evidence = quality_evidence.ok_or(ModisNdviRuntimeError::SceneNotInLocalScope)?;
    let quality = cultureops_application_adapters::Mcd43a2QualityInput::new(
        &quality_evidence,
        request.quality_asset,
        request.quality_reader,
        request.policy,
    );
    let result = cultureops_application_adapters::calculate_mcd43a4_ndvi_with_quality(
        &evidence,
        request.asset,
        request.decoder,
        request.limits,
        quality,
    )
    .map_err(ModisNdviRuntimeError::Pipeline)?;
    let mut write = store
        .begin_local(&scope)
        .map_err(ModisNdviRuntimeError::Storage)?;
    write
        .put_satellite_ndvi_product(&result.product)
        .map_err(ModisNdviRuntimeError::Storage)?;
    let provenance = cultureops_storage_sqlite::ModisNdviQualityProvenance {
        scene_id: request.asset.scene_id.clone(),
        quality_scene_id: request.quality_asset.scene_id.clone(),
        quality_asset_key: request.quality_asset.key.clone(),
        policy: match request.policy {
            cultureops_application_adapters::Mcd43a2QualityPolicy::FullInversionsOnly => {
                "full-inversions-only".to_owned()
            }
        },
        rejected_pixels: result.quality_rejected_pixels,
    };
    write
        .put_modis_ndvi_quality_provenance(&provenance)
        .map_err(ModisNdviRuntimeError::Storage)?;
    write.commit().map_err(ModisNdviRuntimeError::Storage)?;
    Ok(result)
}


#[cfg(test)]
mod tests {
    use super::*;
    use cultureops_core::{
        ApplicationContext, ApplicationTransaction, LocalStorageScope, OrganizationId, RequestId,
        SessionAuthenticationPort, SessionCredential, UserId,
    };
    use cultureops_green_tech::{
        EnvironmentalProvider, SatelliteAssetDescriptor, SatelliteNdviProduct, SatelliteScene,
        SatelliteSceneEvidence,
    };
    use cultureops_storage_sqlite::SqliteLocalStore;
    use std::sync::atomic::{AtomicU64, Ordering};

    static NEXT_DATABASE: AtomicU64 = AtomicU64::new(0);

    fn database_path() -> std::path::PathBuf {
        std::env::temp_dir().join(format!(
            "cultureops-runtime-satellite-ndvi-{}-{}.sqlite",
            std::process::id(),
            NEXT_DATABASE.fetch_add(1, Ordering::Relaxed)
        ))
    }

    fn context(user: &str) -> ApplicationContext {
        ApplicationContext::new(
            UserId::parse(user).unwrap(),
            OrganizationId::parse("satellite-runtime-org").unwrap(),
            RequestId::parse("satellite-runtime-request").unwrap(),
        )
    }

    struct FakeSessions {
        context: ApplicationContext,
    }

    impl SessionAuthenticationPort for FakeSessions {
        type Error = &'static str;

        fn authenticate(
            &self,
            credential: &SessionCredential,
        ) -> Result<ApplicationContext, Self::Error> {
            if credential.expose_to_authenticator() != "verified-token" {
                return Err("invalid session");
            }
            Ok(self.context.clone())
        }
    }

    fn evidence() -> SatelliteSceneEvidence {
        let scene = SatelliteScene::new(
            "runtime-ndvi-scene",
            EnvironmentalProvider::CopernicusSentinel2,
            "sentinel-2-l2a",
            1_800_000_000,
            Some(4.0),
            [-1.0, 35.0, 2.0, 37.0],
            "https://catalogue.example/items/runtime-ndvi-scene",
        )
        .unwrap();
        SatelliteSceneEvidence::new(
            scene,
            vec![
                SatelliteAssetDescriptor::new(
                    "B04",
                    Some("image/tiff".to_owned()),
                    vec!["data".to_owned()],
                )
                .unwrap(),
                SatelliteAssetDescriptor::new(
                    "B08",
                    Some("image/tiff".to_owned()),
                    vec!["data".to_owned()],
                )
                .unwrap(),
            ],
        )
        .unwrap()
    }

    fn product() -> SatelliteNdviProduct {
        SatelliteNdviProduct::new(&evidence(), "B04", "B08", 80, 10, 2, -0.2, 0.8, 0.35).unwrap()
    }

    struct ModisDecoder;

    impl cultureops_application_adapters::Mcd43a4RasterWindowDecoder for ModisDecoder {
        fn scene_layout(
            &self,
            _: &cultureops_application_adapters::StacDownloadedAsset,
            _: cultureops_application_adapters::Mcd43a4RasterWindowDecodeLimits,
        ) -> Result<cultureops_application_adapters::Mcd43a4RasterSceneLayout, String> {
            cultureops_application_adapters::Mcd43a4RasterSceneLayout::new(
                1,
                1,
                cultureops_application_adapters::Sentinel2RasterGrid::new(
                    "SR-ORG:6974",
                    [500.0, 0.0, 1000.0, 0.0, -500.0, 2000.0],
                ),
            )
            .map_err(|error| format!("{error:?}"))
        }

        fn decode_aligned_windows<F>(
            &self,
            _: &cultureops_application_adapters::StacDownloadedAsset,
            _: cultureops_application_adapters::Mcd43a4RasterWindowDecodeLimits,
            mut consume: F,
        ) -> Result<(), cultureops_application_adapters::Mcd43a4RasterWindowStreamError>
        where
            F: FnMut(
                cultureops_application_adapters::Mcd43a4RasterWindow,
            )
                -> Result<(), cultureops_application_adapters::Mcd43a4RasterWindowStreamError>,
        {
            let window = cultureops_application_adapters::Mcd43a4RasterWindow::new(
                1,
                1,
                vec![2000],
                vec![6000],
                cultureops_application_adapters::Sentinel2RasterGrid::new(
                    "SR-ORG:6974",
                    [500.0, 0.0, 1000.0, 0.0, -500.0, 2000.0],
                ),
            )
            .map_err(cultureops_application_adapters::Mcd43a4RasterWindowStreamError::Consumer)?;
            consume(window)
        }
    }

    struct ModisQualityReader;

    impl cultureops_application_adapters::Mcd43a2QualityWindowReader for ModisQualityReader {
        fn read_quality_window(
            &self,
            _: &cultureops_application_adapters::StacDownloadedAsset,
            _: &cultureops_application_adapters::Mcd43a4RasterWindow,
            _: cultureops_application_adapters::Mcd43a4RasterWindowDecodeLimits,
        ) -> Result<cultureops_application_adapters::Mcd43a2QualityRasterWindow, String> {
            cultureops_application_adapters::Mcd43a2QualityRasterWindow::new(
                1,
                1,
                vec![0],
                vec![1],
                cultureops_application_adapters::Sentinel2RasterGrid::new(
                    "SR-ORG:6974",
                    [500.0, 0.0, 1000.0, 0.0, -500.0, 2000.0],
                ),
            )
            .map_err(|e| format!("{e:?}"))
        }
    }

    struct NeverStacTransport;

    impl cultureops_application_adapters::StacHttpTransport for NeverStacTransport {
        fn post_json(&self, _: &str, _: &str) -> Result<String, String> {
            Err("provider request must not occur".to_owned())
        }

        fn get_json(&self, _: &str) -> Result<String, String> {
            Err("provider request must not occur".to_owned())
        }
    }

    struct NeverAssetTransport;

    impl cultureops_application_adapters::StacAssetHttpTransport for NeverAssetTransport {
        fn get_asset(
            &self,
            _: &str,
            _: usize,
        ) -> Result<cultureops_application_adapters::StacAssetHttpResponse, String> {
            Err("asset request must not occur".to_owned())
        }
    }

    struct NeverRasterDecoder;

    impl cultureops_application_adapters::Sentinel2RasterWindowDecoder for NeverRasterDecoder {
        fn decode_aligned_windows<F>(
            &self,
            _: &cultureops_application_adapters::StacDownloadedAsset,
            _: Option<&cultureops_application_adapters::StacAssetMetadata>,
            _: &cultureops_application_adapters::StacDownloadedAsset,
            _: Option<&cultureops_application_adapters::StacAssetMetadata>,
            _: cultureops_application_adapters::Sentinel2RasterWindowDecodeLimits,
            _: F,
        ) -> Result<(), cultureops_application_adapters::Sentinel2RasterWindowStreamError>
        where
            F: FnMut(
                cultureops_application_adapters::Sentinel2RasterBand,
                cultureops_application_adapters::Sentinel2RasterBand,
            )
                -> Result<(), cultureops_application_adapters::Sentinel2AssetPipelineError>,
        {
            Err(
                cultureops_application_adapters::Sentinel2RasterWindowStreamError::Decode(
                    "decoder must not be called".to_owned(),
                ),
            )
        }
    }

    #[test]
    fn authenticated_sentinel2_processing_rejects_empty_credentials_before_provider_access() {
        use cultureops_application_adapters::StacItemSearchClient;

        let path = database_path();
        let store = SqliteLocalStore::open(&path).unwrap();
        let sessions = FakeSessions {
            context: context("sentinel2-auth-owner"),
        };
        let client = StacItemSearchClient::new(
            "https://catalogue.example/search",
            EnvironmentalProvider::CopernicusSentinel2,
            vec!["sentinel-2-l2a".to_owned()],
            NeverStacTransport,
        )
        .unwrap();

        assert!(matches!(
            calculate_and_save_authenticated_sentinel2_ndvi(
                &sessions,
                &SessionCredential::new(""),
                &store,
                &client,
                &NeverAssetTransport,
                &NeverRasterDecoder,
                "not-requested",
                1024,
                cultureops_application_adapters::Sentinel2RasterWindowDecodeLimits::default(),
            ),
            Err(Sentinel2NdviProcessingRuntimeError::MissingCredential)
        ));

        drop(store);
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn authenticated_ndvi_product_history_is_chronological_and_scope_bound() {
        let path = database_path();
        let store = SqliteLocalStore::open(&path).unwrap();
        let sessions = FakeSessions {
            context: context("ndvi-history-owner"),
        };
        let credential = SessionCredential::new("verified-token");
        let scope = LocalStorageScope::from_context(&context("ndvi-history-owner"));
        let make_evidence = |id: &str, acquired_at: i64| {
            let scene = SatelliteScene::new(
                id,
                EnvironmentalProvider::NasaModis,
                "MCD43A4.v061",
                acquired_at,
                None,
                [-1.0, 35.0, 2.0, 37.0],
                format!("https://catalogue.example/items/{id}"),
            )
            .unwrap();
            SatelliteSceneEvidence::new(
                scene,
                vec![SatelliteAssetDescriptor::new("data", None, vec!["data".to_owned()]).unwrap()],
            )
            .unwrap()
        };
        let older = make_evidence("ndvi-history-older", 1_700_000_000);
        let newer = make_evidence("ndvi-history-newer", 1_800_000_000);
        let mut seed = store.begin_local(&scope).unwrap();
        seed.put_satellite_scene_evidence(&newer).unwrap();
        seed.put_satellite_scene_evidence(&older).unwrap();
        seed.put_satellite_ndvi_product(
            &SatelliteNdviProduct::new_from_shared_asset(
                &newer, "data", "red", "nir", 8, 1, 0, 0.1, 0.8, 0.5,
            )
            .unwrap(),
        )
        .unwrap();
        seed.put_satellite_ndvi_product(
            &SatelliteNdviProduct::new_from_shared_asset(
                &older, "data", "red", "nir", 8, 1, 0, 0.0, 0.7, 0.3,
            )
            .unwrap(),
        )
        .unwrap();
        seed.commit().unwrap();

        let history = list_authenticated_satellite_ndvi_products_chronological(
            &sessions,
            &credential,
            &store,
        )
        .unwrap();

        assert_eq!(
            history
                .iter()
                .map(SatelliteNdviProduct::scene_id)
                .collect::<Vec<_>>(),
            vec!["ndvi-history-older", "ndvi-history-newer"]
        );
        assert!(matches!(
            list_authenticated_satellite_ndvi_products_chronological(
                &sessions,
                &SessionCredential::new(""),
                &store,
            ),
            Err(SatelliteNdviRuntimeError::MissingCredential)
        ));

        drop(store);
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn authenticated_ndvi_trend_is_absent_until_two_acquisitions_exist() {
        let path = database_path();
        let store = SqliteLocalStore::open(&path).unwrap();
        let sessions = FakeSessions {
            context: context("ndvi-trend-owner"),
        };
        let credential = SessionCredential::new("verified-token");
        let scope = LocalStorageScope::from_context(&context("ndvi-trend-owner"));
        let mut seed = store.begin_local(&scope).unwrap();
        seed.put_satellite_scene_evidence(&evidence()).unwrap();
        seed.commit().unwrap();
        save_satellite_ndvi_product(&sessions, &credential, &store, &product()).unwrap();

        assert!(
            summarize_authenticated_satellite_ndvi_trend(&sessions, &credential, &store)
                .unwrap()
                .is_none()
        );
        assert!(matches!(
            summarize_authenticated_satellite_ndvi_trend(
                &sessions,
                &SessionCredential::new(""),
                &store
            ),
            Err(SatelliteNdviRuntimeError::MissingCredential)
        ));

        drop(store);
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn authenticated_modis_quality_persists_both_scene_proofs() {
        use cultureops_application_adapters::{
            Mcd43a2QualityPolicy, Mcd43a4RasterWindowDecodeLimits, StacDownloadedAsset,
        };

        let path = database_path();
        let store = SqliteLocalStore::open(&path).unwrap();
        let sessions = FakeSessions {
            context: context("quality-owner"),
        };
        let credential = SessionCredential::new("verified-token");
        let make_evidence = |id: &str, collection: &str| {
            let scene = SatelliteScene::new(
                id,
                EnvironmentalProvider::NasaModis,
                collection,
                1_800_000_000,
                None,
                [-1.0, 35.0, 2.0, 37.0],
                "https://catalogue.example/items/test",
            )
            .unwrap();
            SatelliteSceneEvidence::new(
                scene,
                vec![SatelliteAssetDescriptor::new("data", None, vec!["data".to_owned()]).unwrap()],
            )
            .unwrap()
        };
        let asset = StacDownloadedAsset {
            scene_id: "reflectance".to_owned(),
            key: "data".to_owned(),
            media_type: None,
            content_type: None,
            bytes: vec![1],
        };
        let mut quality_asset = asset.clone();
        quality_asset.scene_id = "quality".to_owned();
        let limits = Mcd43a4RasterWindowDecodeLimits::default();
        let policy = Mcd43a2QualityPolicy::FullInversionsOnly;
        assert!(matches!(
            calculate_and_save_authenticated_modis_ndvi_with_quality(
                &sessions,
                &credential,
                &store,
                AuthenticatedModisQualityRequest {
                    asset: &asset,
                    quality_asset: &quality_asset,
                    decoder: &ModisDecoder,
                    quality_reader: &ModisQualityReader,
                    limits,
                    policy,
                },
            ),
            Err(ModisNdviRuntimeError::SceneNotInLocalScope)
        ));
        let scope = LocalStorageScope::from_context(&context("quality-owner"));
        let mut tx = store.begin_local(&scope).unwrap();
        tx.put_satellite_scene_evidence(&make_evidence("reflectance", "MCD43A4_061"))
            .unwrap();
        tx.put_satellite_scene_evidence(&make_evidence("quality", "MCD43A2_061"))
            .unwrap();
        tx.commit().unwrap();
        let result = calculate_and_save_authenticated_modis_ndvi_with_quality(
            &sessions,
            &credential,
            &store,
            AuthenticatedModisQualityRequest {
                asset: &asset,
                quality_asset: &quality_asset,
                decoder: &ModisDecoder,
                quality_reader: &ModisQualityReader,
                limits,
                policy,
            },
        )
        .unwrap();
        assert_eq!(result.product.valid_pixels(), 1);
        let mut tx = store.begin_local(&scope).unwrap();
        let provenance = tx
            .load_modis_ndvi_quality_provenance("reflectance")
            .unwrap()
            .unwrap();
        assert_eq!(provenance.quality_scene_id, "quality");
        assert_eq!(provenance.policy, "full-inversions-only");
        assert_eq!(provenance.rejected_pixels, 0);
        tx.commit().unwrap();
        let other = LocalStorageScope::from_context(&context("quality-other"));
        let mut tx = store.begin_local(&other).unwrap();
        assert!(tx
            .load_modis_ndvi_quality_provenance("reflectance")
            .unwrap()
            .is_none());
        tx.commit().unwrap();
        drop(store);
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn modis_processing_requires_scoped_evidence_and_persists_product() {
        use cultureops_application_adapters::{
            Mcd43a4RasterWindowDecodeLimits, StacDownloadedAsset,
        };

        let path = database_path();
        let store = SqliteLocalStore::open(&path).unwrap();
        let sessions = FakeSessions {
            context: context("modis-owner"),
        };
        let credential = SessionCredential::new("verified-token");
        let asset = StacDownloadedAsset {
            scene_id: "modis-scene".to_owned(),
            key: "data".to_owned(),
            media_type: None,
            content_type: None,
            bytes: vec![1],
        };
        let limits = Mcd43a4RasterWindowDecodeLimits::default();
        assert!(matches!(
            calculate_and_save_authenticated_modis_ndvi(
                &sessions,
                &SessionCredential::new(""),
                &store,
                &asset,
                &ModisDecoder,
                limits,
            ),
            Err(ModisNdviRuntimeError::MissingCredential)
        ));
        assert!(matches!(
            calculate_and_save_authenticated_modis_ndvi(
                &sessions,
                &credential,
                &store,
                &asset,
                &ModisDecoder,
                limits,
            ),
            Err(ModisNdviRuntimeError::SceneNotInLocalScope)
        ));
        let scene = SatelliteScene::new(
            "modis-scene",
            EnvironmentalProvider::NasaModis,
            "MCD43A4.v061",
            1_800_000_000,
            None,
            [-1.0, 35.0, 2.0, 37.0],
            "https://catalogue.example/items/modis-scene",
        )
        .unwrap();
        let evidence = SatelliteSceneEvidence::new(
            scene,
            vec![SatelliteAssetDescriptor::new("data", None, vec!["data".to_owned()]).unwrap()],
        )
        .unwrap();
        let scope = LocalStorageScope::from_context(&context("modis-owner"));
        let mut seed = store.begin_local(&scope).unwrap();
        seed.put_satellite_scene_evidence(&evidence).unwrap();
        seed.commit().unwrap();
        let product = calculate_and_save_authenticated_modis_ndvi(
            &sessions,
            &credential,
            &store,
            &asset,
            &ModisDecoder,
            limits,
        )
        .unwrap();
        assert_eq!(product.valid_pixels(), 1);
        assert!((product.mean() - 0.5).abs() < 1e-12);
        assert_eq!(
            load_satellite_ndvi_product(&sessions, &credential, &store, "modis-scene").unwrap(),
            Some(product)
        );
        let other = FakeSessions {
            context: context("modis-other"),
        };
        assert!(matches!(
            calculate_and_save_authenticated_modis_ndvi(
                &other,
                &credential,
                &store,
                &asset,
                &ModisDecoder,
                limits,
            ),
            Err(ModisNdviRuntimeError::SceneNotInLocalScope)
        ));
        drop(store);
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn authenticated_runtime_saves_and_loads_ndvi_product_in_local_scope() {
        let path = database_path();
        let store = SqliteLocalStore::open(&path).unwrap();
        let sessions = FakeSessions {
            context: context("satellite-runtime-user"),
        };
        let credential = SessionCredential::new("verified-token");
        let scope = LocalStorageScope::from_context(&context("satellite-runtime-user"));
        let mut seed = store.begin_local(&scope).unwrap();
        seed.put_satellite_scene_evidence(&evidence()).unwrap();
        seed.commit().unwrap();

        save_satellite_ndvi_product(&sessions, &credential, &store, &product()).unwrap();
        let restored =
            load_satellite_ndvi_product(&sessions, &credential, &store, "runtime-ndvi-scene")
                .unwrap()
                .unwrap();
        assert_eq!(restored, product());

        drop(store);
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn authenticated_runtime_does_not_expose_another_users_ndvi_product() {
        let path = database_path();
        let store = SqliteLocalStore::open(&path).unwrap();
        let owner = FakeSessions {
            context: context("satellite-owner"),
        };
        let other = FakeSessions {
            context: context("satellite-other"),
        };
        let credential = SessionCredential::new("verified-token");
        let scope = LocalStorageScope::from_context(&context("satellite-owner"));
        let mut seed = store.begin_local(&scope).unwrap();
        seed.put_satellite_scene_evidence(&evidence()).unwrap();
        seed.commit().unwrap();
        save_satellite_ndvi_product(&owner, &credential, &store, &product()).unwrap();

        assert!(
            load_satellite_ndvi_product(&other, &credential, &store, "runtime-ndvi-scene",)
                .unwrap()
                .is_none()
        );

        drop(store);
        let _ = std::fs::remove_file(path);
    }
    #[test]
    fn authenticated_dashboard_returns_scene_provenance_and_optional_ndvi_product() {
        let path = database_path();
        let store = SqliteLocalStore::open(&path).unwrap();
        let sessions = FakeSessions {
            context: context("satellite-dashboard-user"),
        };
        let credential = SessionCredential::new("verified-token");
        let scope = LocalStorageScope::from_context(&context("satellite-dashboard-user"));
        let mut seed = store.begin_local(&scope).unwrap();
        seed.put_satellite_scene_evidence(&evidence()).unwrap();
        seed.commit().unwrap();

        let without_product =
            get_satellite_ndvi_dashboard(&sessions, &credential, &store, "runtime-ndvi-scene")
                .unwrap()
                .unwrap();
        assert_eq!(
            without_product.evidence.scene().id().as_str(),
            "runtime-ndvi-scene"
        );
        assert!(without_product.product.is_none());

        save_satellite_ndvi_product(&sessions, &credential, &store, &product()).unwrap();
        let with_product =
            get_satellite_ndvi_dashboard(&sessions, &credential, &store, "runtime-ndvi-scene")
                .unwrap()
                .unwrap();
        assert_eq!(with_product.product, Some(product()));

        drop(store);
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn authenticated_dashboard_returns_none_for_unknown_scene() {
        let path = database_path();
        let store = SqliteLocalStore::open(&path).unwrap();
        let sessions = FakeSessions {
            context: context("satellite-dashboard-empty"),
        };
        let result = get_satellite_ndvi_dashboard(
            &sessions,
            &SessionCredential::new("verified-token"),
            &store,
            "missing-scene",
        )
        .unwrap();
        assert!(result.is_none());
        drop(store);
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn authenticated_runtime_compares_georeferenced_ndvi_pixels_and_rejects_bad_sessions() {
        use cultureops_application_adapters::{Sentinel2NdviRaster, Sentinel2RasterGrid};

        let grid = Sentinel2RasterGrid::new(
            "EPSG:32631",
            [10.0, 0.0, 500_000.0, 0.0, -10.0, 4_100_000.0],
        );
        let earlier = Sentinel2NdviRaster::new(
            1_700_000_000,
            3,
            1,
            vec![Some(0.2), Some(0.6), None],
            grid.clone(),
        )
        .unwrap();
        let later = Sentinel2NdviRaster::new(
            1_800_000_000,
            3,
            1,
            vec![Some(0.5), Some(0.4), Some(0.7)],
            grid,
        )
        .unwrap();
        let sessions = FakeSessions {
            context: context("satellite-raster-user"),
        };

        let change = compare_authenticated_satellite_ndvi_rasters(
            &sessions,
            &SessionCredential::new("verified-token"),
            &earlier,
            &later,
            0.05,
        )
        .unwrap();

        assert_eq!(change.improved_pixels(), 1);
        assert_eq!(change.degraded_pixels(), 1);
        assert_eq!(change.no_data_pixels(), 1);
        let deltas = change.deltas();
        assert!((deltas[0].unwrap() - 0.3).abs() < 1e-12);
        assert!((deltas[1].unwrap() + 0.2).abs() < 1e-12);
        assert_eq!(deltas[2], None);

        assert!(matches!(
            compare_authenticated_satellite_ndvi_rasters(
                &sessions,
                &SessionCredential::new(""),
                &earlier,
                &later,
                0.05,
            ),
            Err(SatelliteNdviRasterRuntimeError::MissingCredential)
        ));
    }

    #[test]
    fn ndvi_temporal_comparison_reports_signed_mean_change_between_acquisitions() {
        let earlier =
            SatelliteNdviProduct::new(&evidence(), "B04", "B08", 100, 0, 0, 0.1, 0.7, 0.30)
                .unwrap();
        let later_scene = SatelliteScene::new(
            "runtime-ndvi-scene-later",
            EnvironmentalProvider::CopernicusSentinel2,
            "sentinel-2-l2a",
            1_900_000_000,
            Some(4.0),
            [-1.0, 35.0, 2.0, 37.0],
            "https://catalogue.example/items/runtime-ndvi-scene-later",
        )
        .unwrap();
        let later_evidence =
            SatelliteSceneEvidence::new(later_scene, evidence().assets().to_vec()).unwrap();
        let later =
            SatelliteNdviProduct::new(&later_evidence, "B04", "B08", 100, 0, 0, 0.1, 0.8, 0.42)
                .unwrap();
        let comparison = compare_satellite_ndvi_products(&earlier, &later).unwrap();
        assert_eq!(comparison.earlier_acquired_at, earlier.acquired_at());
        assert_eq!(comparison.later_acquired_at, later.acquired_at());
        assert!((comparison.mean_change - 0.12).abs() < 1e-12);
    }

    #[test]
    fn ndvi_temporal_comparison_rejects_incompatible_band_contracts() {
        let earlier =
            SatelliteNdviProduct::new(&evidence(), "B04", "B08", 100, 0, 0, 0.1, 0.7, 0.30)
                .unwrap();
        let later_scene = SatelliteScene::new(
            "runtime-ndvi-scene-different-bands",
            EnvironmentalProvider::CopernicusSentinel2,
            "sentinel-2-l2a",
            1_900_000_000,
            Some(4.0),
            [-1.0, 35.0, 2.0, 37.0],
            "https://catalogue.example/items/runtime-ndvi-scene-different-bands",
        )
        .unwrap();
        let later_evidence = SatelliteSceneEvidence::new(
            later_scene,
            vec![
                SatelliteAssetDescriptor::new(
                    "B03",
                    Some("image/tiff".to_owned()),
                    vec!["data".to_owned()],
                )
                .unwrap(),
                SatelliteAssetDescriptor::new(
                    "B11",
                    Some("image/tiff".to_owned()),
                    vec!["data".to_owned()],
                )
                .unwrap(),
            ],
        )
        .unwrap();
        let later =
            SatelliteNdviProduct::new(&later_evidence, "B03", "B11", 100, 0, 0, 0.1, 0.8, 0.42)
                .unwrap();

        assert_eq!(
            compare_satellite_ndvi_products(&earlier, &later),
            Err(SatelliteNdviComparisonError::IncompatibleProducts)
        );
    }

    #[test]
    fn ndvi_temporal_comparison_rejects_non_chronological_inputs() {
        let earlier =
            SatelliteNdviProduct::new(&evidence(), "B04", "B08", 1, 0, 0, 0.1, 0.7, 0.3).unwrap();
        assert!(matches!(
            compare_satellite_ndvi_products(&earlier, &earlier),
            Err(SatelliteNdviComparisonError::NonChronologicalAcquisitions)
        ));
    }

    #[test]
    fn authenticated_runtime_exports_ndvi_change_as_wgs84_for_web_mapping() {
        use cultureops_application_adapters::{Sentinel2NdviRaster, Sentinel2RasterGrid};

        let grid = Sentinel2RasterGrid::new(
            "EPSG:32631",
            [10.0, 0.0, 500_000.0, 0.0, -10.0, 4_100_000.0],
        );
        let earlier = Sentinel2NdviRaster::new(
            1_700_000_000,
            2,
            1,
            vec![Some(0.2), Some(0.6)],
            grid.clone(),
        )
        .unwrap();
        let later = Sentinel2NdviRaster::new(1_800_000_000, 2, 1, vec![Some(0.5), Some(0.4)], grid)
            .unwrap();
        let sessions = FakeSessions {
            context: context("satellite-wgs84-user"),
        };

        let feature_collection = compare_authenticated_satellite_ndvi_rasters_wgs84(
            &sessions,
            &SessionCredential::new("verified-token"),
            &earlier,
            &later,
            0.05,
        )
        .unwrap();

        assert_eq!(feature_collection["type"], "FeatureCollection");
        assert_eq!(
            feature_collection["coordinate_reference_system"],
            "EPSG:4326"
        );
        assert_eq!(
            feature_collection["features"][0]["properties"]["improved_pixels"],
            1
        );
        assert_eq!(
            feature_collection["features"][0]["properties"]["degraded_pixels"],
            1
        );
        assert!(feature_collection["bbox"].is_array());
    }

    #[test]
    fn authenticated_wgs84_export_rejects_missing_credentials() {
        use cultureops_application_adapters::{Sentinel2NdviRaster, Sentinel2RasterGrid};

        let grid = Sentinel2RasterGrid::new(
            "EPSG:32631",
            [10.0, 0.0, 500_000.0, 0.0, -10.0, 4_100_000.0],
        );
        let earlier =
            Sentinel2NdviRaster::new(1_700_000_000, 1, 1, vec![Some(0.2)], grid.clone()).unwrap();
        let later = Sentinel2NdviRaster::new(1_800_000_000, 1, 1, vec![Some(0.4)], grid).unwrap();
        let sessions = FakeSessions {
            context: context("satellite-wgs84-auth-user"),
        };

        assert!(matches!(
            compare_authenticated_satellite_ndvi_rasters_wgs84(
                &sessions,
                &SessionCredential::new(""),
                &earlier,
                &later,
                0.05,
            ),
            Err(SatelliteNdviRasterRuntimeError::MissingCredential)
        ));
    }

    #[test]
    fn authenticated_comparison_persists_change_record_with_both_scene_proofs() {
        use cultureops_application_adapters::{Sentinel2NdviRaster, Sentinel2RasterGrid};

        let path = database_path();
        let store = SqliteLocalStore::open(&path).unwrap();
        let sessions = FakeSessions {
            context: context("satellite-change-comparison-user"),
        };
        let credential = SessionCredential::new("verified-token");
        let scope = LocalStorageScope::from_context(&context("satellite-change-comparison-user"));
        let mut seed = store.begin_local(&scope).unwrap();
        seed.put_satellite_scene_evidence(&evidence()).unwrap();
        let later_scene = SatelliteScene::new(
            "runtime-ndvi-scene-later-change",
            EnvironmentalProvider::CopernicusSentinel2,
            "sentinel-2-l2a",
            1_900_000_000,
            Some(4.0),
            [-1.0, 35.0, 2.0, 37.0],
            "https://catalogue.example/items/runtime-ndvi-scene-later-change",
        )
        .unwrap();
        let later_evidence =
            SatelliteSceneEvidence::new(later_scene, evidence().assets().to_vec()).unwrap();
        seed.put_satellite_scene_evidence(&later_evidence).unwrap();
        seed.commit().unwrap();

        let grid = Sentinel2RasterGrid::new(
            "EPSG:32631",
            [10.0, 0.0, 500_000.0, 0.0, -10.0, 4_100_000.0],
        );
        let earlier = Sentinel2NdviRaster::new(
            1_800_000_000,
            2,
            1,
            vec![Some(0.2), Some(0.6)],
            grid.clone(),
        )
        .unwrap();
        let later = Sentinel2NdviRaster::new(1_900_000_000, 2, 1, vec![Some(0.5), Some(0.4)], grid)
            .unwrap();

        let saved = compare_and_save_authenticated_satellite_ndvi_change(
            &sessions,
            &credential,
            &store,
            "runtime-ndvi-scene",
            "runtime-ndvi-scene-later-change",
            &earlier,
            &later,
            0.05,
        )
        .unwrap();

        assert_eq!(saved.improved_pixels(), 1);
        assert_eq!(saved.degraded_pixels(), 1);
        assert_eq!(
            load_satellite_ndvi_change_record(
                &sessions,
                &credential,
                &store,
                "runtime-ndvi-scene",
                "runtime-ndvi-scene-later-change",
            )
            .unwrap(),
            Some(saved)
        );

        drop(store);
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn authenticated_runtime_exports_persisted_ndvi_change_history_as_wgs84_maps() {
        use cultureops_green_tech::SatelliteNdviChangeRecord;

        let path = database_path();
        let store = SqliteLocalStore::open(&path).unwrap();
        let sessions = FakeSessions {
            context: context("satellite-change-map-user"),
        };
        let credential = SessionCredential::new("verified-token");
        let scope = LocalStorageScope::from_context(&context("satellite-change-map-user"));
        let mut seed = store.begin_local(&scope).unwrap();
        seed.put_satellite_scene_evidence(&evidence()).unwrap();
        let later_scene = SatelliteScene::new(
            "runtime-ndvi-scene-map-later",
            EnvironmentalProvider::CopernicusSentinel2,
            "sentinel-2-l2a",
            1_900_000_000,
            Some(4.0),
            [-1.0, 35.0, 2.0, 37.0],
            "https://catalogue.example/items/runtime-ndvi-scene-map-later",
        )
        .unwrap();
        let later_evidence =
            SatelliteSceneEvidence::new(later_scene, evidence().assets().to_vec()).unwrap();
        seed.put_satellite_scene_evidence(&later_evidence).unwrap();
        seed.commit().unwrap();

        let record = SatelliteNdviChangeRecord::new(
            "runtime-ndvi-scene",
            evidence().scene().acquired_at(),
            "runtime-ndvi-scene-map-later",
            1_900_000_000,
            "EPSG:32631",
            1,
            1,
            [10.0, 0.0, 500_000.0, 0.0, -10.0, 4_100_000.0],
            0.05,
            1,
            0,
            0,
            0,
        )
        .unwrap();
        save_satellite_ndvi_change_record(&sessions, &credential, &store, &record).unwrap();

        let maps =
            list_authenticated_satellite_ndvi_change_history_wgs84(&sessions, &credential, &store)
                .unwrap();
        assert_eq!(maps.len(), 1);
        assert_eq!(maps[0]["coordinate_reference_system"], "EPSG:4326");
        assert_eq!(maps[0]["features"][0]["properties"]["improved_pixels"], 1);
        assert_eq!(
            maps[0]["features"][0]["properties"]["algorithm_version"],
            "ndvi-change-v1"
        );
        assert!(maps[0]["bbox"].is_array());

        drop(store);
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn authenticated_runtime_lists_validated_ndvi_change_history_in_user_scope() {
        use cultureops_green_tech::SatelliteNdviChangeRecord;

        let path = database_path();
        let store = SqliteLocalStore::open(&path).unwrap();
        let sessions = FakeSessions {
            context: context("satellite-change-history-user"),
        };
        let credential = SessionCredential::new("verified-token");
        let scope = LocalStorageScope::from_context(&context("satellite-change-history-user"));
        let mut seed = store.begin_local(&scope).unwrap();
        seed.put_satellite_scene_evidence(&evidence()).unwrap();
        let later_scene = SatelliteScene::new(
            "runtime-ndvi-scene-history-later",
            EnvironmentalProvider::CopernicusSentinel2,
            "sentinel-2-l2a",
            1_900_000_000,
            Some(4.0),
            [-1.0, 35.0, 2.0, 37.0],
            "https://catalogue.example/items/runtime-ndvi-scene-history-later",
        )
        .unwrap();
        let later_evidence =
            SatelliteSceneEvidence::new(later_scene, evidence().assets().to_vec()).unwrap();
        seed.put_satellite_scene_evidence(&later_evidence).unwrap();
        seed.commit().unwrap();

        let record = SatelliteNdviChangeRecord::new(
            "runtime-ndvi-scene",
            evidence().scene().acquired_at(),
            "runtime-ndvi-scene-history-later",
            1_900_000_000,
            "EPSG:32631",
            1,
            1,
            [10.0, 0.0, 500_000.0, 0.0, -10.0, 4_100_000.0],
            0.05,
            1,
            0,
            0,
            0,
        )
        .unwrap();
        save_satellite_ndvi_change_record(&sessions, &credential, &store, &record).unwrap();

        assert_eq!(
            list_authenticated_satellite_ndvi_change_history(&sessions, &credential, &store)
                .unwrap(),
            vec![record]
        );
        assert!(list_authenticated_satellite_ndvi_change_history(
            &FakeSessions {
                context: context("satellite-change-history-other-user"),
            },
            &credential,
            &store,
        )
        .unwrap()
        .is_empty());

        drop(store);
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn authenticated_runtime_persists_compact_ndvi_change_record_in_user_scope() {
        use cultureops_green_tech::SatelliteNdviChangeRecord;

        let path = database_path();
        let store = SqliteLocalStore::open(&path).unwrap();
        let sessions = FakeSessions {
            context: context("satellite-change-runtime-user"),
        };
        let credential = SessionCredential::new("verified-token");
        let scope = LocalStorageScope::from_context(&context("satellite-change-runtime-user"));
        let mut seed = store.begin_local(&scope).unwrap();
        seed.put_satellite_scene_evidence(&evidence()).unwrap();
        let later_scene = SatelliteScene::new(
            "runtime-ndvi-scene-later-change",
            EnvironmentalProvider::CopernicusSentinel2,
            "sentinel-2-l2a",
            1_900_000_000,
            Some(4.0),
            [-1.0, 35.0, 2.0, 37.0],
            "https://catalogue.example/items/runtime-ndvi-scene-later-change",
        )
        .unwrap();
        let later_evidence =
            SatelliteSceneEvidence::new(later_scene, evidence().assets().to_vec()).unwrap();
        seed.put_satellite_scene_evidence(&later_evidence).unwrap();
        seed.commit().unwrap();

        let record = SatelliteNdviChangeRecord::new(
            "runtime-ndvi-scene",
            1_800_000_000,
            "runtime-ndvi-scene-later-change",
            1_900_000_000,
            "EPSG:32631",
            2,
            1,
            [10.0, 0.0, 500_000.0, 0.0, -10.0, 4_100_000.0],
            0.05,
            1,
            1,
            0,
            0,
        )
        .unwrap();

        save_satellite_ndvi_change_record(&sessions, &credential, &store, &record).unwrap();
        assert_eq!(
            load_satellite_ndvi_change_record(
                &sessions,
                &credential,
                &store,
                "runtime-ndvi-scene",
                "runtime-ndvi-scene-later-change",
            )
            .unwrap(),
            Some(record)
        );

        drop(store);
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn appeears_date_bounds_require_canonical_valid_iso_calendar_dates() {
        assert_eq!(
            appeears_utc_day_bounds("2024-01-01"),
            Some((1_704_067_200, 1_704_153_600))
        );
        assert_eq!(appeears_utc_day_bounds("2024-02-30"), None);
        assert_eq!(appeears_utc_day_bounds("2024-2-01"), None);
        assert_eq!(appeears_utc_day_bounds("2023-02-29"), None);
    }

    #[test]
    fn appeears_series_processing_requires_each_acquisition_evidence_before_decode() {
        use cultureops_application_adapters::{
            Mcd43a2QualityPolicy, Mcd43a4RasterWindowDecodeLimits, StacDownloadedAsset,
        };

        let path = database_path();
        let store = SqliteLocalStore::open(&path).unwrap();
        let sessions = FakeSessions {
            context: context("appeears-series-owner"),
        };
        let credential = SessionCredential::new("verified-token");
        let asset = |key: &str| StacDownloadedAsset {
            scene_id: "appeears-2024-01-01".to_owned(),
            key: key.to_owned(),
            media_type: Some("image/tiff".to_owned()),
            content_type: Some("image/tiff".to_owned()),
            bytes: vec![1],
        };
        let red = asset("red");
        let nir = asset("nir");
        let red_quality = asset("red_quality");
        let nir_quality = asset("nir_quality");
        let acquisitions = [AuthenticatedAppeearsModisAcquisition {
            date: "2024-01-01",
            quality_scene_id: "appeears-qa-2024-01-01",
            red: &red,
            nir: &nir,
            red_quality: &red_quality,
            nir_quality: &nir_quality,
        }];

        assert!(matches!(
            calculate_and_save_authenticated_appeears_modis_series(
                &sessions,
                &credential,
                &store,
                &acquisitions,
                Mcd43a4RasterWindowDecodeLimits::default(),
                Mcd43a2QualityPolicy::FullInversionsOnly,
            ),
            Err(ModisNdviRuntimeError::SceneNotInLocalScope)
        ));

        drop(store);
        let _ = std::fs::remove_file(path);
    }
}
