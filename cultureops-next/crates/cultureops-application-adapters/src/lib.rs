//! Concrete adapters for application ports.
//!
//! This crate is the composition boundary between Application contracts and
//! bounded-context implementations. Domain crates remain independent from it,
//! and Application remains independent from every domain crate.

mod biological_reference;
mod composed_relationships;
mod culture_composition;
mod environmental_devices;
mod environmental_ingestion;
mod laboratory_relationships;
mod material_catalog;
mod measurement_composition;
mod mycology_composition;
mod mycology_relationships;
mod nasa_power;
#[cfg(not(target_arch = "wasm32"))]
mod satellite_asset_storage;
mod stac_catalogue;
#[cfg(not(target_arch = "wasm32"))]
pub use satellite_asset_storage::{
    open_verified_satellite_asset, store_satellite_asset, SatelliteAssetStorageError,
    StoredSatelliteAsset,
};
pub use stac_catalogue::{
    build_stac_item_search_body, decode_stac_item_collection, decode_stac_item_record,
    decode_stac_item_records, search_and_persist_satellite_evidence,
    SatelliteEvidenceIngestionError, StacAssetDownloadError, StacAssetHttpResponse,
    StacAssetHttpTransport, StacAssetMetadata, StacClientError, StacDecodeError,
    StacDownloadedAsset, StacHttpTransport, StacItemSearchClient, StacProviderConfig,
    StacProviderConfigError, StacResolvedAsset, StacSceneRecord, StacSearchError,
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

#[cfg(not(target_arch = "wasm32"))]
pub use nasa_power::SystemNasaPowerClock;

#[cfg(not(target_arch = "wasm32"))]
pub use nasa_power::UreqNasaPowerHttpTransport;

#[cfg(not(target_arch = "wasm32"))]
pub use stac_catalogue::UreqStacHttpTransport;

#[cfg(not(target_arch = "wasm32"))]
pub use stac_catalogue::UreqStacAssetHttpTransport;
