//! Concrete adapters for application ports.
//!
//! This crate is the composition boundary between Application contracts and
//! bounded-context implementations. Domain crates remain independent from it,
//! and Application remains independent from every domain crate.

mod appeears;
#[cfg(not(target_arch = "wasm32"))]
mod appeears_modis_geotiff;
#[cfg(not(target_arch = "wasm32"))]
pub use appeears::UreqAppeearsHttpTransport;
pub use appeears::{
    build_mcd43a4_area_task, resolve_mcd43a4_bundle_layers, resolve_mcd43a4_bundle_series,
    AppeearsAuthenticatedClient, AppeearsBundleFile, AppeearsCredentials, AppeearsHttpResponse,
    AppeearsHttpTransport, AppeearsModisBundleDownloadError, AppeearsModisBundleError,
    AppeearsModisBundleLayers, AppeearsModisDatedLayers, AppeearsModisDownloadedAcquisition,
    AppeearsModisSceneEvidenceIds, AppeearsModisSeriesError, AppeearsTaskClientError,
    AppeearsTaskId, AppeearsTaskRequestError, AppeearsTaskStatus,
};
#[cfg(not(target_arch = "wasm32"))]
pub use appeears_modis_geotiff::{
    calculate_mcd43a4_ndvi_from_appeears_assets, AppeearsModisGeoTiffWindowDecoder,
};
mod biological_reference;
mod composed_relationships;
mod culture_composition;
mod environmental_devices;
mod gibs_layers;
pub use gibs_layers::{GibsLayerError, GibsRegionalLayer};
mod environmental_ingestion;
mod laboratory_relationships;
mod material_catalog;
mod measurement_composition;
mod modis_mcd43a4;
mod mycology_composition;
mod mycology_relationships;
mod nasa_power;
#[cfg(not(target_arch = "wasm32"))]
mod sentinel2_geotiff_decoder;
#[cfg(not(target_arch = "wasm32"))]
mod sentinel2_jp2_decoder;
mod sentinel2_ndmi;
mod sentinel2_ndvi;
pub(crate) use sentinel2_ndvi::build_sentinel2_ndvi_product_from_statistics;
mod sentinel2_asset_pipeline;
mod sentinel2_tile_topology;
#[cfg(not(target_arch = "wasm32"))]
mod sentinelhub_geotiff;
mod sentinelhub_process;
#[cfg(not(target_arch = "wasm32"))]
mod sentinelhub_transport;
#[cfg(not(target_arch = "wasm32"))]
pub use sentinelhub_geotiff::{
    inspect_sentinelhub_ndvi_geotiff, read_sentinelhub_ndvi_window,
    summarize_sentinelhub_ndvi_geotiff, SentinelHubGeoTiffError, SentinelHubNdviGeoTiffMetadata,
    SentinelHubNdviStatistics,
};
pub use sentinelhub_process::{
    build_sentinelhub_ndvi_process_body, SentinelHubBbox, SentinelHubNdviRequest,
    SentinelHubRequestError,
};
#[cfg(not(target_arch = "wasm32"))]
pub use sentinelhub_transport::{
    SentinelHubCredentials, SentinelHubGeoTiffResponse, SentinelHubNativeClient,
    SentinelHubOAuthError,
};
mod stac_catalogue;
#[cfg(not(target_arch = "wasm32"))]
pub use sentinel2_geotiff_decoder::Sentinel2GeoTiffWindowDecoder;
#[cfg(not(target_arch = "wasm32"))]
pub use sentinel2_jp2_decoder::Sentinel2Jp2RasterDecoder;

pub use sentinel2_asset_pipeline::{
    calculate_sentinel2_ndvi_from_assets, calculate_sentinel2_ndvi_from_assets_with_limits,
    calculate_sentinel2_ndvi_from_assets_with_stac_metadata,
    calculate_sentinel2_ndvi_from_downloaded_assets, calculate_sentinel2_ndvi_from_windowed_assets,
    Sentinel2AssetPipelineError, Sentinel2RasterDecodeLimits, Sentinel2RasterDecoder,
    Sentinel2RasterWindowDecodeLimits, Sentinel2RasterWindowDecoder,
    Sentinel2RasterWindowStreamError,
};

pub use sentinel2_ndmi::{
    build_sentinel2_ndmi_product_from_statistics, calculate_sentinel2_ndmi_from_bands,
    Sentinel2NdmiError, Sentinel2NdmiStatistics,
};

pub use sentinel2_ndvi::{
    calculate_sentinel2_ndvi, calculate_sentinel2_ndvi_from_bands,
    calculate_sentinel2_ndvi_from_windows, calculate_sentinel2_ndvi_product,
    compare_sentinel2_ndvi_rasters, decode_sentinel2_reflectance_samples,
    export_satellite_ndvi_change_record_wgs84, Sentinel2NdviAccumulator,
    Sentinel2NdviChangeAccumulator, Sentinel2NdviChangeMap, Sentinel2NdviChangeSummary,
    Sentinel2NdviChangeTileFootprint, Sentinel2NdviChangeTileSummary, Sentinel2NdviError,
    Sentinel2NdviProductError, Sentinel2NdviRaster, Sentinel2NdviStatistics, Sentinel2RasterBand,
    Sentinel2RasterEncoding, Sentinel2RasterEncodingError, Sentinel2RasterGrid,
    Sentinel2TemporalChangeError,
};

pub use biological_reference::MycologyBiologicalReferenceResolver;
pub use composed_relationships::{
    CompositeCrossDomainReferenceResolver, ResolvedCrossDomainLinkValidator,
};
pub use culture_composition::{build_validated_mycology_culture_register, CultureCompositionError};
pub use environmental_devices::{
    upsert_environmental_device_state, EnvironmentalDeviceUpdateError,
};
pub use environmental_ingestion::{
    ingest_and_persist_environmental_context, ingest_and_upsert_persist_environmental_context,
    ingest_environmental_context, EnvironmentalIngestionError,
    EnvironmentalIngestionPersistenceError,
};
pub use laboratory_relationships::LaboratoryCrossDomainReferenceResolver;
pub use material_catalog::LaboratoryMaterialCatalogResolver;
pub use measurement_composition::{
    build_validated_measurement_register, MeasurementCompositionError,
};
pub use modis_mcd43a4::{
    calculate_mcd43a4_ndvi, calibrate_mcd43a4_nbar, Mcd43a4Band, Mcd43a4NdviAccumulationError,
    Mcd43a4NdviAccumulator, Mcd43a4NdviStatistics,
};
pub use modis_mcd43a4::{
    calculate_mcd43a4_ndvi_from_downloaded_asset, calculate_mcd43a4_ndvi_with_quality,
    Mcd43a2BandQuality, Mcd43a2QualityInput, Mcd43a2QualityPolicy, Mcd43a2QualityRasterWindow,
    Mcd43a2QualityWindowReader, Mcd43a4AssetPipelineError, Mcd43a4QualityFilteredProduct,
    Mcd43a4RasterSceneLayout, Mcd43a4RasterWindow, Mcd43a4RasterWindowDecodeLimits,
    Mcd43a4RasterWindowDecoder, Mcd43a4RasterWindowStreamError,
};
pub use mycology_composition::{
    build_mycology_composition, MycologyComposition, MycologyCompositionError,
    MycologyObservationEventLinkError, MycologyTimelineEntry,
};
pub use mycology_relationships::MycologyCrossDomainReferenceResolver;
pub use nasa_power::{
    build_nasa_power_daily_query, decode_nasa_power_daily_response, NasaPowerClientError,
    NasaPowerClock, NasaPowerDailyClient, NasaPowerDecodeError,
    NasaPowerEnvironmentalContextProvider, NasaPowerHttpTransport, NasaPowerProviderError,
    NasaPowerQueryError, NasaPowerSiteResolver,
};
pub use stac_catalogue::{
    build_stac_item_search_body, decode_stac_item_collection, decode_stac_item_record,
    decode_stac_item_records, search_and_persist_satellite_evidence, select_mcd43a4_data_asset,
    SatelliteEvidenceIngestionError, StacAssetDownloadError, StacAssetHttpResponse,
    StacAssetHttpTransport, StacAssetMetadata, StacAssetProjectionMetadata, StacClientError,
    StacDecodeError, StacDownloadedAsset, StacDownloadedAssetWithMetadata, StacHttpTransport,
    StacItemSearchClient, StacProviderConfig, StacProviderConfigError, StacRasterBandMetadata,
    StacResolvedAsset, StacSceneRecord, StacSearchError,
};

#[cfg(not(target_arch = "wasm32"))]
pub use nasa_power::SystemNasaPowerClock;

#[cfg(not(target_arch = "wasm32"))]
pub use nasa_power::UreqNasaPowerHttpTransport;

#[cfg(not(target_arch = "wasm32"))]
pub use stac_catalogue::UreqStacHttpTransport;

#[cfg(not(target_arch = "wasm32"))]
pub use stac_catalogue::UreqStacAssetHttpTransport;

pub use sentinel2_tile_topology::{
    compare_sentinel2_tile_component_lineage, Sentinel2NdviTemporalObservation,
    Sentinel2NdviTemporalSeries, Sentinel2NdviTemporalTileObservation,
    Sentinel2NdviTileComponentSummary, Sentinel2NdviTileTopology, Sentinel2TileComponentLineage,
    Sentinel2TileComponentLineageEdge, Sentinel2TileComponentPriority,
    Sentinel2TileComponentRelationship, Sentinel2TileSurfaceError, Sentinel2TileSurfaceSummary,
};
