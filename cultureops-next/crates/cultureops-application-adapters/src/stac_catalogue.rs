//! Read-only STAC ItemSearch adapter for satellite scene metadata.

use cultureops_green_tech::{
    EnvironmentalProvider, SatelliteCatalogueError, SatelliteScene, SatelliteSceneCatalogue,
    SatelliteSceneQuery,
};
use serde_json::Value;

/// Failures while decoding a STAC ItemCollection into validated scene metadata.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum StacDecodeError {
    InvalidJson,
    InvalidCollection,
    InvalidItem,
    InvalidDateTime,
    InvalidCatalogue,
    InvalidAssetRasterMetadata,
    InvalidAssetProjectionMetadata,
    InvalidScene(SatelliteCatalogueError),
}

impl From<SatelliteCatalogueError> for StacDecodeError {
    fn from(error: SatelliteCatalogueError) -> Self {
        Self::InvalidScene(error)
    }
}

/// A validated link to one STAC asset, kept distinct from the Item URL.
#[derive(Clone, Debug, PartialEq)]
pub struct StacAssetMetadata {
    pub key: String,
    pub href: String,
    pub media_type: Option<String>,
    pub roles: Vec<String>,
    /// Optional STAC Raster Extension metadata, one entry per raster band.
    pub raster_bands: Option<Vec<StacRasterBandMetadata>>,
    /// Optional STAC Projection Extension metadata for the asset grid.
    pub projection: Option<StacAssetProjectionMetadata>,
}

/// Calibration and storage metadata for one STAC raster band.
#[derive(Clone, Debug, PartialEq)]
pub struct StacRasterBandMetadata {
    pub data_type: Option<String>,
    pub nodata: Option<f64>,
    pub scale: Option<f64>,
    pub offset: Option<f64>,
    pub unit: Option<String>,
}

impl StacRasterBandMetadata {
    /// Converts one raw raster sample into physical reflectance using the
    /// STAC Raster Extension calibration. NoData is tested before scaling;
    /// non-finite input or output samples are returned as absent.
    ///
    /// A decoder must call this only when the raster's own tags have not
    /// already applied an equivalent calibration.
    pub fn calibrate_sample(&self, raw: f64) -> Option<f64> {
        if self.nodata.is_some_and(|nodata| {
            if nodata.is_nan() {
                raw.is_nan()
            } else {
                raw == nodata
            }
        }) {
            return None;
        }
        if !raw.is_finite()
            || self.scale.is_some_and(|scale| !scale.is_finite())
            || self.offset.is_some_and(|offset| !offset.is_finite())
        {
            return None;
        }
        let calibrated = raw * self.scale.unwrap_or(1.0) + self.offset.unwrap_or(0.0);
        calibrated.is_finite().then_some(calibrated)
    }

    /// Applies the same NoData and scale/offset rules to row-major f32 samples.
    ///
    /// JPEG 2000 decoders commonly expose component planes as f32. Converting
    /// each sample to f64 before calibration avoids an unnecessary 8-bit
    /// display-image conversion and keeps the decoder's component precision.
    pub fn calibrate_f32_samples(&self, raw: &[f32]) -> Vec<Option<f64>> {
        raw.iter()
            .map(|sample| self.calibrate_sample(f64::from(*sample)))
            .collect()
    }

    /// Applies the same NoData and scale/offset rules to a row-major sample slice.
    pub fn calibrate_samples(&self, raw: &[f64]) -> Vec<Option<f64>> {
        raw.iter()
            .map(|sample| self.calibrate_sample(*sample))
            .collect()
    }
}

/// Spatial metadata advertised by the STAC Projection Extension.
/// Shape is [rows, columns]; transform accepts affine (6) or matrix (9) form.
#[derive(Clone, Debug, PartialEq)]
pub struct StacAssetProjectionMetadata {
    pub shape: Option<[u32; 2]>,
    pub transform: Option<Vec<f64>>,
    pub epsg: Option<u32>,
    pub code: Option<String>,
    pub wkt2: Option<String>,
}

impl StacAssetProjectionMetadata {
    /// Converts only an unambiguous six-coefficient affine transform into the
    /// NDVI grid contract. Nine-coefficient matrices require a dedicated
    /// matrix-to-affine interpretation and are deliberately not guessed.
    pub fn to_sentinel2_raster_grid(&self) -> Option<super::Sentinel2RasterGrid> {
        let transform = self.transform.as_ref()?;
        if transform.len() != 6 || transform.iter().any(|value| !value.is_finite()) {
            return None;
        }
        let crs = self
            .epsg
            .map(|code| format!("EPSG:{code}"))
            .or_else(|| {
                self.code
                    .as_ref()
                    .filter(|value| !value.trim().is_empty())
                    .cloned()
            })
            .or_else(|| {
                self.wkt2
                    .as_ref()
                    .filter(|value| !value.trim().is_empty())
                    .cloned()
            })?;
        let transform: [f64; 6] = transform.as_slice().try_into().ok()?;
        Some(super::Sentinel2RasterGrid::new(crs, transform))
    }
}

/// A freshly resolved asset link. The href is transient and must not be persisted.
#[derive(Clone, Debug, PartialEq)]
pub struct StacResolvedAsset {
    pub scene_id: String,
    pub asset: StacAssetMetadata,
}

/// Scene catalogue metadata together with its separately addressable assets.
#[derive(Clone, Debug, PartialEq)]
pub struct StacSceneRecord {
    pub scene: SatelliteScene,
    pub assets: Vec<StacAssetMetadata>,
}

impl StacSceneRecord {
    /// Converts transient STAC search output into durable domain evidence.
    ///
    /// Asset hrefs remain transient and are intentionally discarded; callers
    /// must resolve them again from the provider when an asset is requested.
    pub fn into_evidence(
        self,
    ) -> Result<cultureops_green_tech::SatelliteSceneEvidence, StacDecodeError> {
        let assets = self
            .assets
            .into_iter()
            .map(|asset| {
                cultureops_green_tech::SatelliteAssetDescriptor::new(
                    asset.key,
                    asset.media_type,
                    asset.roles,
                )
                .map_err(StacDecodeError::InvalidScene)
            })
            .collect::<Result<Vec<_>, _>>()?;

        cultureops_green_tech::SatelliteSceneEvidence::new(self.scene, assets)
            .map_err(StacDecodeError::InvalidScene)
    }
}

/// Selects the native HDF data asset for the supported MODIS MCD43A4 product.
/// The product exposes one container asset; its spectral bands live inside the
/// HDF4 Nadir_Reflectance SDS and must not be fabricated as separate STAC assets.
pub fn select_mcd43a4_data_asset(
    record: &StacSceneRecord,
) -> Result<&StacAssetMetadata, StacClientError> {
    if record.scene.provider() != EnvironmentalProvider::NasaModis
        || !matches!(
            record.scene.collection(),
            "MCD43A4.v061" | "MCD43A4_061"
        )
    {
        return Err(StacClientError::UnsupportedProvider);
    }
    record
        .assets
        .iter()
        .find(|asset| asset.key == "data")
        .ok_or(StacClientError::AssetNotFound)
}

/// Minimal transport boundary for STAC ItemSearch and GET/POST pagination requests.
pub trait StacHttpTransport {
    fn post_json(&self, url: &str, body: &str) -> Result<String, String>;
    fn get_json(&self, url: &str) -> Result<String, String>;
}

/// Failures while executing a STAC ItemSearch request.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum StacClientError {
    InvalidEndpoint,
    Search(StacSearchError),
    Transport(String),
    Decode(StacDecodeError),
    InvalidPaginationLink,
    AssetNotFound,
    PaginationLimitExceeded,
    UnsupportedProvider,
}

impl From<StacSearchError> for StacClientError {
    fn from(error: StacSearchError) -> Self {
        Self::Search(error)
    }
}

impl From<StacDecodeError> for StacClientError {
    fn from(error: StacDecodeError) -> Self {
        Self::Decode(error)
    }
}

/// Executes STAC ItemSearch through an injected transport and follows
/// validated same-origin GET and POST pagination links.
pub struct StacItemSearchClient<T> {
    endpoint: String,
    provider: EnvironmentalProvider,
    collections: Vec<String>,
    transport: T,
}

impl<T: StacHttpTransport> StacItemSearchClient<T> {
    /// Builds a client with the maintained public endpoint and Sentinel-2 L2A
    /// collection defaults for a supported imagery provider.
    pub fn for_provider(
        provider: EnvironmentalProvider,
        transport: T,
    ) -> Result<Self, StacClientError> {
        let config = StacProviderConfig::for_provider(provider)
            .map_err(|_| StacClientError::UnsupportedProvider)?;
        Self::new(
            config.endpoint(),
            provider,
            config.collections().to_vec(),
            transport,
        )
    }

    pub fn new(
        endpoint: impl Into<String>,
        provider: EnvironmentalProvider,
        collections: Vec<String>,
        transport: T,
    ) -> Result<Self, StacClientError> {
        let endpoint = endpoint.into();
        if !is_valid_https_url(&endpoint) {
            return Err(StacClientError::InvalidEndpoint);
        }
        if collections.is_empty()
            || collections
                .iter()
                .any(|collection| collection.trim().is_empty())
        {
            return Err(StacClientError::Search(StacSearchError::EmptyCollections));
        }

        Ok(Self {
            endpoint,
            provider,
            collections,
            transport,
        })
    }

    pub fn search(
        &self,
        query: &SatelliteSceneQuery,
        limit: u32,
    ) -> Result<Vec<SatelliteScene>, StacClientError> {
        Ok(self.search_catalogue(query, limit)?.scenes().to_vec())
    }

    /// Retrieves scene and asset metadata from every page, preserving the
    /// distinction between the Item self link and each downloadable asset.
    pub fn search_records(
        &self,
        query: &SatelliteSceneQuery,
        limit: u32,
    ) -> Result<Vec<StacSceneRecord>, StacClientError> {
        const MAX_PAGES: usize = 100;

        let body = build_stac_item_search_body(&self.collections, query, limit)?;
        let mut response = self
            .transport
            .post_json(&self.endpoint, &body)
            .map_err(StacClientError::Transport)?;
        let mut visited = std::collections::HashSet::new();
        let mut records = Vec::new();

        for page_index in 0..MAX_PAGES {
            let next = next_page_url(&response, &self.endpoint)?;
            let page_records = decode_stac_item_records(self.provider, &response)?;
            records.extend(page_records);

            let Some(next_page) = next else {
                let scenes = records.iter().map(|record| record.scene.clone()).collect();
                SatelliteSceneCatalogue::new(scenes)
                    .map_err(|_| StacClientError::Decode(StacDecodeError::InvalidCatalogue))?;
                return Ok(records);
            };

            let visit_key = format!("{}:{}", next_page.method, next_page.href);
            if !visited.insert(visit_key) {
                return Err(StacClientError::InvalidPaginationLink);
            }
            if page_index + 1 == MAX_PAGES {
                return Err(StacClientError::PaginationLimitExceeded);
            }
            response = match next_page.method {
                StacPaginationMethod::Get => self.transport.get_json(&next_page.href),
                StacPaginationMethod::Post => self.transport.post_json(
                    &next_page.href,
                    next_page
                        .body
                        .as_deref()
                        .ok_or(StacClientError::InvalidPaginationLink)?,
                ),
            }
            .map_err(StacClientError::Transport)?;
        }

        Err(StacClientError::PaginationLimitExceeded)
    }

    /// Re-fetches a known Item to resolve current asset links on demand.
    /// The item must remain on the configured provider origin and its validated
    /// scene metadata must still match the durable record.
    pub fn refresh_scene_assets(
        &self,
        scene: &SatelliteScene,
    ) -> Result<StacSceneRecord, StacClientError> {
        if !is_same_https_origin(scene.source_url(), &self.endpoint) {
            return Err(StacClientError::InvalidPaginationLink);
        }
        let response = self
            .transport
            .get_json(scene.source_url())
            .map_err(StacClientError::Transport)?;
        let record = decode_stac_item_record(self.provider, &response)?;
        if record.scene != *scene {
            return Err(StacClientError::Decode(StacDecodeError::InvalidItem));
        }
        Ok(record)
    }

    /// Resolves one allow-listed asset key from a freshly fetched Item.
    /// Returned hrefs are short-lived transport data, not durable evidence.
    pub fn resolve_scene_asset(
        &self,
        scene: &SatelliteScene,
        asset_key: &str,
    ) -> Result<StacResolvedAsset, StacClientError> {
        if asset_key.trim().is_empty() || asset_key.chars().any(char::is_control) {
            return Err(StacClientError::AssetNotFound);
        }
        let record = self.refresh_scene_assets(scene)?;
        let asset = record
            .assets
            .into_iter()
            .find(|asset| asset.key == asset_key)
            .ok_or(StacClientError::AssetNotFound)?;
        Ok(StacResolvedAsset {
            scene_id: scene.id().as_str().to_owned(),
            asset,
        })
    }

    /// Searches all pages and converts the transient STAC records into
    /// durable Green Tech evidence, discarding provider asset hrefs.
    pub fn search_evidence(
        &self,
        query: &SatelliteSceneQuery,
        limit: u32,
    ) -> Result<Vec<cultureops_green_tech::SatelliteSceneEvidence>, StacClientError> {
        self.search_records(query, limit)?
            .into_iter()
            .map(|record| record.into_evidence().map_err(StacClientError::Decode))
            .collect()
    }

    /// Retrieves and validates every page into the Green Tech domain catalogue.
    /// Asset metadata remains available through search_records.
    pub fn search_catalogue(
        &self,
        query: &SatelliteSceneQuery,
        limit: u32,
    ) -> Result<SatelliteSceneCatalogue, StacClientError> {
        let records = self.search_records(query, limit)?;
        let scenes = records.into_iter().map(|record| record.scene).collect();
        SatelliteSceneCatalogue::new(scenes)
            .map_err(|_| StacClientError::Decode(StacDecodeError::InvalidCatalogue))
    }

    /// Fetches a page set and appends it atomically to an existing in-memory
    /// catalogue. Duplicate scene IDs reject the complete append operation.
    pub fn search_and_append(
        &self,
        catalogue: &SatelliteSceneCatalogue,
        query: &SatelliteSceneQuery,
        limit: u32,
    ) -> Result<SatelliteSceneCatalogue, StacClientError> {
        let incoming = self.search_catalogue(query, limit)?;
        catalogue
            .append_batch(incoming.scenes().to_vec())
            .map_err(|_| StacClientError::Decode(StacDecodeError::InvalidCatalogue))
    }

    pub fn transport(&self) -> &T {
        &self.transport
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum StacPaginationMethod {
    Get,
    Post,
}

impl std::fmt::Display for StacPaginationMethod {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(match self {
            Self::Get => "GET",
            Self::Post => "POST",
        })
    }
}

struct StacNextPage {
    method: StacPaginationMethod,
    href: String,
    body: Option<String>,
}

/// Returns the sole validated STAC next-page request, if present.
/// POST bodies must be JSON objects; GET links must not carry a body.
fn next_page_url(
    response_json: &str,
    endpoint: &str,
) -> Result<Option<StacNextPage>, StacClientError> {
    let document: Value = serde_json::from_str(response_json)
        .map_err(|_| StacClientError::Decode(StacDecodeError::InvalidJson))?;
    let Some(links) = document.get("links").and_then(Value::as_array) else {
        return Ok(None);
    };

    let mut next_page = None;
    for link in links {
        if link.get("rel").and_then(Value::as_str) != Some("next") {
            continue;
        }
        if next_page.is_some() {
            return Err(StacClientError::InvalidPaginationLink);
        }
        let method = match link.get("method") {
            None => StacPaginationMethod::Get,
            Some(Value::String(value)) if value.eq_ignore_ascii_case("GET") => {
                StacPaginationMethod::Get
            }
            Some(Value::String(value)) if value.eq_ignore_ascii_case("POST") => {
                StacPaginationMethod::Post
            }
            _ => return Err(StacClientError::InvalidPaginationLink),
        };
        let href = link
            .get("href")
            .and_then(Value::as_str)
            .ok_or(StacClientError::InvalidPaginationLink)?;
        if !is_same_https_origin(endpoint, href) {
            return Err(StacClientError::InvalidPaginationLink);
        }
        let body = match method {
            StacPaginationMethod::Get => {
                if link.get("body").is_some() {
                    return Err(StacClientError::InvalidPaginationLink);
                }
                None
            }
            StacPaginationMethod::Post => {
                let value = link
                    .get("body")
                    .filter(|value| value.is_object())
                    .ok_or(StacClientError::InvalidPaginationLink)?;
                Some(
                    serde_json::to_string(value)
                        .map_err(|_| StacClientError::InvalidPaginationLink)?,
                )
            }
        };
        next_page = Some(StacNextPage {
            method,
            href: href.to_owned(),
            body,
        });
    }
    Ok(next_page)
}

/// Failure stages for searching, validating and persisting a satellite evidence batch.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum SatelliteEvidenceIngestionError<PersistenceError> {
    Search(StacClientError),
    Persistence(PersistenceError),
}

/// Searches every STAC result page, converts the complete result into durable
/// domain evidence, then invokes one persistence boundary for the whole batch.
///
/// The persistence callback owns the transaction and must commit only after
/// every evidence record has been written successfully.
pub fn search_and_persist_satellite_evidence<T, Persist, PersistenceError>(
    client: &StacItemSearchClient<T>,
    query: &SatelliteSceneQuery,
    limit: u32,
    persist: Persist,
) -> Result<
    Vec<cultureops_green_tech::SatelliteSceneEvidence>,
    SatelliteEvidenceIngestionError<PersistenceError>,
>
where
    T: StacHttpTransport,
    Persist:
        FnOnce(&[cultureops_green_tech::SatelliteSceneEvidence]) -> Result<(), PersistenceError>,
{
    let evidence = client
        .search_evidence(query, limit)
        .map_err(SatelliteEvidenceIngestionError::Search)?;
    persist(&evidence).map_err(SatelliteEvidenceIngestionError::Persistence)?;
    Ok(evidence)
}

/// Accepts absolute HTTPS URLs with a non-empty authority and no credentials.
fn is_valid_https_url(value: &str) -> bool {
    let Some(remainder) = value.strip_prefix("https://") else {
        return false;
    };
    let authority_end = remainder.find(['/', '?', '#']).unwrap_or(remainder.len());
    let authority = &remainder[..authority_end];
    if authority.is_empty()
        || authority.contains('@')
        || authority.contains('\\')
        || value.chars().any(char::is_control)
        || value.chars().any(char::is_whitespace)
    {
        return false;
    }
    let Ok(url) = url::Url::parse(value) else {
        return false;
    };
    url.scheme() == "https"
        && url.host().is_some()
        && url.username().is_empty()
        && url.password().is_none()
}

/// Accepts absolute HTTPS asset links with a valid authority and no credentials.
fn is_valid_asset_href(value: &str) -> bool {
    if !is_valid_https_url(value) {
        return false;
    }
    let Ok(url) = url::Url::parse(value) else {
        return false;
    };
    let Some(host) = url.host() else {
        return false;
    };
    match host {
        url::Host::Domain(domain) => {
            let domain = domain.trim_end_matches('.').to_ascii_lowercase();
            domain.contains('.')
                && ![
                    ".localhost",
                    ".local",
                    ".internal",
                    ".home.arpa",
                    ".example",
                    ".test",
                    ".invalid",
                ]
                .iter()
                .any(|suffix| domain.ends_with(suffix))
                && domain != "localhost"
        }
        url::Host::Ipv4(address) => is_public_asset_ipv4(address),
        url::Host::Ipv6(address) => is_public_asset_ipv6(address),
    }
}

fn is_public_asset_ipv4(address: std::net::Ipv4Addr) -> bool {
    let octets = address.octets();
    let in_range = |network: [u8; 4], prefix: u8| {
        let mask = u32::MAX.checked_shl((32 - prefix) as u32).unwrap_or(0);
        (u32::from(address) & mask) == (u32::from(std::net::Ipv4Addr::from(network)) & mask)
    };

    !(address.is_unspecified()
        || address.is_loopback()
        || address.is_private()
        || address.is_link_local()
        || address.is_broadcast()
        || address.is_multicast()
        || octets[0] == 0
        || octets[0] >= 240
        || in_range([100, 64, 0, 0], 10)
        || in_range([192, 0, 0, 0], 24)
        || in_range([192, 0, 2, 0], 24)
        || in_range([192, 88, 99, 0], 24)
        || in_range([198, 18, 0, 0], 15)
        || in_range([198, 51, 100, 0], 24)
        || in_range([203, 0, 113, 0], 24))
}

fn are_public_asset_socket_addresses(addresses: &[std::net::SocketAddr]) -> bool {
    !addresses.is_empty()
        && addresses.iter().all(|address| match address.ip() {
            std::net::IpAddr::V4(ip) => is_public_asset_ipv4(ip),
            std::net::IpAddr::V6(ip) => is_public_asset_ipv6(ip),
        })
}

#[cfg(not(target_arch = "wasm32"))]
fn resolve_public_asset_socket_addresses(
    address: &str,
) -> std::io::Result<Vec<std::net::SocketAddr>> {
    use std::net::ToSocketAddrs;

    let addresses = address.to_socket_addrs()?.collect::<Vec<_>>();
    if !are_public_asset_socket_addresses(&addresses) {
        return Err(std::io::Error::new(
            std::io::ErrorKind::PermissionDenied,
            "asset host resolved to an empty or non-public address set",
        ));
    }
    Ok(addresses)
}

fn is_public_asset_ipv6(address: std::net::Ipv6Addr) -> bool {
    let segments = address.segments();
    let global_unicast = segments[0] & 0xe000 == 0x2000;
    !(!global_unicast
        || address.is_unspecified()
        || address.is_loopback()
        || address.is_multicast()
        || segments[0] & 0xfe00 == 0xfc00
        || segments[0] & 0xffc0 == 0xfe80
        || (segments[0] == 0x2001 && segments[1] == 0x0db8)
        || (segments[0] == 0x2001 && segments[1] & 0xfe00 == 0)
        || segments[0] == 0x2002
        || (segments[0] == 0x3fff && segments[1] & 0xf000 == 0))
}

/// Pagination is restricted to the configured HTTPS origin to prevent a
/// catalogue response from redirecting the client to an unrelated host.
fn is_same_https_origin(endpoint: &str, candidate: &str) -> bool {
    if !is_valid_https_url(endpoint) || !is_valid_https_url(candidate) {
        return false;
    }
    let Ok(expected) = url::Url::parse(endpoint) else {
        return false;
    };
    let Ok(actual) = url::Url::parse(candidate) else {
        return false;
    };
    expected.host() == actual.host()
        && expected.port_or_known_default() == actual.port_or_known_default()
}

/// Official public STAC search configuration for supported satellite providers.
///
/// The Copernicus endpoint points to the replacement OpenSearch catalogue
/// announced for migration before 12 January 2027. Earth Search is a
/// best-effort public API and does not provide a production SLA.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum StacProviderConfigError {
    UnsupportedProvider,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct StacProviderConfig {
    endpoint: &'static str,
    collections: Vec<String>,
}

impl StacProviderConfig {
    pub fn for_provider(provider: EnvironmentalProvider) -> Result<Self, StacProviderConfigError> {
        let (endpoint, collection) = match provider {
            EnvironmentalProvider::CopernicusSentinel2 => (
                "https://stac.opensearch.dataspace.copernicus.eu/v1/search",
                "sentinel-2-l2a",
            ),
            EnvironmentalProvider::EarthSearchAws => (
                "https://earth-search.aws.element84.com/v1/search",
                "sentinel-2-l2a",
            ),
            EnvironmentalProvider::NasaPower => {
                return Err(StacProviderConfigError::UnsupportedProvider);
            }
            EnvironmentalProvider::NasaModis => (
                "https://cmr.earthdata.nasa.gov/stac/LPCLOUD/search",
                "MCD43A4_061",
            ),
        };
        Ok(Self {
            endpoint,
            collections: vec![collection.to_owned()],
        })
    }

    pub fn endpoint(&self) -> &'static str {
        self.endpoint
    }

    pub fn collections(&self) -> &[String] {
        &self.collections
    }
}

/// Native blocking STAC transport backed by ureq and Rustls.
#[cfg(not(target_arch = "wasm32"))]
pub struct UreqStacHttpTransport {
    agent: ureq::Agent,
}

#[cfg(not(target_arch = "wasm32"))]
impl Default for UreqStacHttpTransport {
    fn default() -> Self {
        Self {
            agent: ureq::AgentBuilder::new()
                .timeout(std::time::Duration::from_secs(30))
                .build(),
        }
    }
}

#[cfg(not(target_arch = "wasm32"))]
impl StacHttpTransport for UreqStacHttpTransport {
    fn post_json(&self, url: &str, body: &str) -> Result<String, String> {
        let response = self
            .agent
            .post(url)
            .set("Content-Type", "application/json")
            .send_string(body)
            .map_err(|error| error.to_string())?;
        response.into_string().map_err(|error| error.to_string())
    }

    fn get_json(&self, url: &str) -> Result<String, String> {
        let response = self
            .agent
            .get(url)
            .call()
            .map_err(|error| error.to_string())?;
        response.into_string().map_err(|error| error.to_string())
    }
}

/// Validation failures while constructing a STAC ItemSearch request.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum StacSearchError {
    EmptyCollections,
    InvalidCollection,
    DuplicateCollection(String),
    InvalidLimit,
}

/// Builds a deterministic STAC ItemSearch JSON body from domain-level filters.
/// The endpoint URL and HTTP transport remain outside this pure request builder.
pub fn build_stac_item_search_body(
    collections: &[String],
    query: &SatelliteSceneQuery,
    limit: u32,
) -> Result<String, StacSearchError> {
    if collections.is_empty() {
        return Err(StacSearchError::EmptyCollections);
    }
    if !(1..=1_000).contains(&limit) {
        return Err(StacSearchError::InvalidLimit);
    }

    let mut normalized = collections.to_vec();
    for collection in &normalized {
        if collection.trim().is_empty() || collection.chars().any(char::is_control) {
            return Err(StacSearchError::InvalidCollection);
        }
    }
    normalized.sort();
    for pair in normalized.windows(2) {
        if pair[0] == pair[1] {
            return Err(StacSearchError::DuplicateCollection(pair[0].clone()));
        }
    }

    let mut body = serde_json::Map::new();
    body.insert("collections".to_owned(), serde_json::json!(normalized));
    body.insert("limit".to_owned(), serde_json::json!(limit));
    if let Some(bbox) = query.bbox_wgs84() {
        body.insert("bbox".to_owned(), serde_json::json!(bbox));
    }
    if query.acquired_from().is_some() || query.acquired_until().is_some() {
        let start = query
            .acquired_from()
            .map(format_unix_seconds)
            .unwrap_or_else(|| "..".to_owned());
        let end = query
            .acquired_until()
            .map(format_unix_seconds)
            .unwrap_or_else(|| "..".to_owned());
        body.insert(
            "datetime".to_owned(),
            serde_json::json!(format!("{start}/{end}")),
        );
    }
    if let Some(maximum) = query.max_cloud_cover_pct() {
        body.insert(
            "query".to_owned(),
            serde_json::json!({"eo:cloud_cover": {"lte": maximum}}),
        );
    }

    serde_json::to_string(&serde_json::Value::Object(body))
        .map_err(|_| StacSearchError::InvalidCollection)
}

/// Formats Unix seconds as a UTC RFC3339 timestamp with whole-second precision.
fn format_unix_seconds(timestamp: i64) -> String {
    let days = timestamp.div_euclid(86_400);
    let seconds = timestamp.rem_euclid(86_400);
    let shifted = days + 719_468;
    let era = shifted.div_euclid(146_097);
    let day_of_era = shifted - era * 146_097;
    let year_of_era =
        (day_of_era - day_of_era / 1_460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let mut year = year_of_era + era * 400;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let month_prime = (5 * day_of_year + 2) / 153;
    let day = day_of_year - (153 * month_prime + 2) / 5 + 1;
    let month = month_prime + if month_prime < 10 { 3 } else { -9 };
    year += i64::from(month <= 2);
    let hour = seconds / 3_600;
    let minute = (seconds % 3_600) / 60;
    let second = seconds % 60;
    format!("{year:04}-{month:02}-{day:02}T{hour:02}:{minute:02}:{second:02}Z")
}

/// Decodes STAC FeatureCollection metadata only; asset URLs and raster content
/// are deliberately not fetched or interpreted.
pub fn decode_stac_item_collection(
    provider: EnvironmentalProvider,
    response_json: &str,
) -> Result<Vec<SatelliteScene>, StacDecodeError> {
    let document: Value =
        serde_json::from_str(response_json).map_err(|_| StacDecodeError::InvalidJson)?;
    if document.get("type").and_then(Value::as_str) != Some("FeatureCollection") {
        return Err(StacDecodeError::InvalidCollection);
    }
    let features = document
        .get("features")
        .and_then(Value::as_array)
        .ok_or(StacDecodeError::InvalidCollection)?;

    let mut scenes = Vec::with_capacity(features.len());
    for feature in features {
        if feature.get("type").and_then(Value::as_str) != Some("Feature") {
            return Err(StacDecodeError::InvalidItem);
        }
        let id = feature
            .get("id")
            .and_then(Value::as_str)
            .ok_or(StacDecodeError::InvalidItem)?;
        let collection = feature
            .get("collection")
            .and_then(Value::as_str)
            .ok_or(StacDecodeError::InvalidItem)?;
        let bbox_values = feature
            .get("bbox")
            .and_then(Value::as_array)
            .filter(|values| values.len() == 4)
            .ok_or(StacDecodeError::InvalidItem)?;
        let mut bbox = [0.0; 4];
        for (index, value) in bbox_values.iter().enumerate() {
            bbox[index] = value.as_f64().ok_or(StacDecodeError::InvalidItem)?;
        }

        let properties = feature
            .get("properties")
            .and_then(Value::as_object)
            .ok_or(StacDecodeError::InvalidItem)?;
        let datetime = properties
            .get("datetime")
            .and_then(Value::as_str)
            .ok_or(StacDecodeError::InvalidItem)?;
        let acquired_at =
            parse_rfc3339_unix_seconds(datetime).ok_or(StacDecodeError::InvalidDateTime)?;
        let cloud_cover_pct = match properties.get("eo:cloud_cover") {
            None | Some(Value::Null) => None,
            Some(value) => Some(value.as_f64().ok_or(StacDecodeError::InvalidItem)?),
        };
        let source_url = feature
            .get("links")
            .and_then(Value::as_array)
            .and_then(|links| {
                links
                    .iter()
                    .find(|link| link.get("rel").and_then(Value::as_str) == Some("self"))
            })
            .and_then(|link| link.get("href"))
            .and_then(Value::as_str)
            .ok_or(StacDecodeError::InvalidItem)?;

        scenes.push(SatelliteScene::new(
            id,
            provider,
            collection,
            acquired_at,
            cloud_cover_pct,
            bbox,
            source_url,
        )?);
    }

    SatelliteSceneCatalogue::new(scenes.clone()).map_err(|_| StacDecodeError::InvalidCatalogue)?;
    Ok(scenes)
}

/// Decodes scene metadata and asset links without downloading or interpreting raster data.
/// Decodes optional STAC Raster Extension metadata without accepting
/// malformed types or non-finite calibration values.
/// Decodes optional STAC Projection Extension fields from an asset.
fn decode_stac_asset_projection(
    asset: &Value,
) -> Result<Option<StacAssetProjectionMetadata>, StacDecodeError> {
    let has_projection = [
        "proj:shape",
        "proj:transform",
        "proj:epsg",
        "proj:code",
        "proj:wkt2",
    ]
    .iter()
    .any(|key| asset.get(*key).is_some_and(|value| !value.is_null()));
    if !has_projection {
        return Ok(None);
    }

    let shape = match asset.get("proj:shape") {
        None | Some(Value::Null) => None,
        Some(value) => {
            let dimensions = value
                .as_array()
                .filter(|dimensions| dimensions.len() == 2)
                .ok_or(StacDecodeError::InvalidAssetProjectionMetadata)?;
            let rows = dimensions[0]
                .as_u64()
                .filter(|value| *value > 0 && *value <= u32::MAX as u64)
                .ok_or(StacDecodeError::InvalidAssetProjectionMetadata)?;
            let columns = dimensions[1]
                .as_u64()
                .filter(|value| *value > 0 && *value <= u32::MAX as u64)
                .ok_or(StacDecodeError::InvalidAssetProjectionMetadata)?;
            Some([rows as u32, columns as u32])
        }
    };
    let transform = match asset.get("proj:transform") {
        None | Some(Value::Null) => None,
        Some(value) => {
            let values = value
                .as_array()
                .filter(|values| values.len() == 6 || values.len() == 9)
                .ok_or(StacDecodeError::InvalidAssetProjectionMetadata)?;
            let values = values
                .iter()
                .map(|value| {
                    value
                        .as_f64()
                        .filter(|number| number.is_finite())
                        .ok_or(StacDecodeError::InvalidAssetProjectionMetadata)
                })
                .collect::<Result<Vec<_>, _>>()?;
            Some(values)
        }
    };
    let epsg = match asset.get("proj:epsg") {
        None | Some(Value::Null) => None,
        Some(value) => Some(
            value
                .as_u64()
                .filter(|code| *code > 0 && *code <= u32::MAX as u64)
                .ok_or(StacDecodeError::InvalidAssetProjectionMetadata)? as u32,
        ),
    };
    let optional_crs_text = |key: &str| -> Result<Option<String>, StacDecodeError> {
        match asset.get(key) {
            None | Some(Value::Null) => Ok(None),
            Some(Value::String(value)) if !value.trim().is_empty() => Ok(Some(value.clone())),
            _ => Err(StacDecodeError::InvalidAssetProjectionMetadata),
        }
    };

    Ok(Some(StacAssetProjectionMetadata {
        shape,
        transform,
        epsg,
        code: optional_crs_text("proj:code")?,
        wkt2: optional_crs_text("proj:wkt2")?,
    }))
}

fn decode_stac_raster_bands(
    asset: &Value,
) -> Result<Option<Vec<StacRasterBandMetadata>>, StacDecodeError> {
    let Some(value) = asset.get("raster:bands") else {
        return Ok(None);
    };
    let bands = value
        .as_array()
        .filter(|bands| !bands.is_empty())
        .ok_or(StacDecodeError::InvalidAssetRasterMetadata)?;

    bands
        .iter()
        .map(|band| {
            if !band.is_object() {
                return Err(StacDecodeError::InvalidAssetRasterMetadata);
            }
            let optional_string = |key: &str| -> Result<Option<String>, StacDecodeError> {
                match band.get(key) {
                    None | Some(Value::Null) => Ok(None),
                    Some(Value::String(value)) if !value.trim().is_empty() => {
                        Ok(Some(value.clone()))
                    }
                    _ => Err(StacDecodeError::InvalidAssetRasterMetadata),
                }
            };
            let optional_number = |key: &str| -> Result<Option<f64>, StacDecodeError> {
                match band.get(key) {
                    None | Some(Value::Null) => Ok(None),
                    Some(value) => value
                        .as_f64()
                        .filter(|number| number.is_finite())
                        .map(Some)
                        .ok_or(StacDecodeError::InvalidAssetRasterMetadata),
                }
            };

            Ok(StacRasterBandMetadata {
                data_type: optional_string("data_type")?,
                nodata: optional_number("nodata")?,
                scale: optional_number("scale")?,
                offset: optional_number("offset")?,
                unit: optional_string("unit")?,
            })
        })
        .collect::<Result<Vec<_>, _>>()
        .map(Some)
}

pub fn decode_stac_item_records(
    provider: EnvironmentalProvider,
    response_json: &str,
) -> Result<Vec<StacSceneRecord>, StacDecodeError> {
    let scenes = decode_stac_item_collection(provider, response_json)?;
    let document: Value =
        serde_json::from_str(response_json).map_err(|_| StacDecodeError::InvalidJson)?;
    let features = document
        .get("features")
        .and_then(Value::as_array)
        .ok_or(StacDecodeError::InvalidCollection)?;

    scenes
        .into_iter()
        .zip(features)
        .map(|(scene, feature)| {
            let mut assets = Vec::new();
            if let Some(value) = feature.get("assets") {
                let object = value.as_object().ok_or(StacDecodeError::InvalidItem)?;
                for (key, asset) in object {
                    if key.trim().is_empty() {
                        return Err(StacDecodeError::InvalidItem);
                    }
                    let href = asset
                        .get("href")
                        .and_then(Value::as_str)
                        .filter(|href| is_valid_asset_href(href))
                        .ok_or(StacDecodeError::InvalidItem)?;
                    let media_type = match asset.get("type") {
                        None | Some(Value::Null) => None,
                        Some(Value::String(value)) => Some(value.clone()),
                        _ => return Err(StacDecodeError::InvalidItem),
                    };
                    let roles = match asset.get("roles") {
                        None => Vec::new(),
                        Some(Value::Array(values)) => values
                            .iter()
                            .map(|value| {
                                value
                                    .as_str()
                                    .map(str::to_owned)
                                    .ok_or(StacDecodeError::InvalidItem)
                            })
                            .collect::<Result<Vec<_>, _>>()?,
                        _ => return Err(StacDecodeError::InvalidItem),
                    };
                    let raster_bands = decode_stac_raster_bands(asset)?;
                    let projection = decode_stac_asset_projection(asset)?;
                    assets.push(StacAssetMetadata {
                        key: key.clone(),
                        href: href.to_owned(),
                        media_type,
                        roles,
                        raster_bands,
                        projection,
                    });
                }
            }
            Ok(StacSceneRecord { scene, assets })
        })
        .collect()
}

/// Decodes one STAC Item and its current asset links.
pub fn decode_stac_item_record(
    provider: EnvironmentalProvider,
    response_json: &str,
) -> Result<StacSceneRecord, StacDecodeError> {
    let item: Value =
        serde_json::from_str(response_json).map_err(|_| StacDecodeError::InvalidJson)?;
    if item.get("type").and_then(Value::as_str) != Some("Feature") {
        return Err(StacDecodeError::InvalidItem);
    }
    let collection = serde_json::json!({
        "type": "FeatureCollection",
        "features": [item],
    });
    decode_stac_item_records(provider, &collection.to_string())?
        .into_iter()
        .next()
        .ok_or(StacDecodeError::InvalidItem)
}

/// Parses RFC3339 timestamps into Unix seconds without a platform date library.
fn parse_rfc3339_unix_seconds(value: &str) -> Option<i64> {
    let bytes = value.as_bytes();
    if bytes.len() < 20
        || bytes.get(4) != Some(&b'-')
        || bytes.get(7) != Some(&b'-')
        || bytes.get(10) != Some(&b'T')
        || bytes.get(13) != Some(&b':')
        || bytes.get(16) != Some(&b':')
    {
        return None;
    }

    let year = value.get(0..4)?.parse::<i64>().ok()?;
    let month = value.get(5..7)?.parse::<i64>().ok()?;
    let day = value.get(8..10)?.parse::<i64>().ok()?;
    let hour = value.get(11..13)?.parse::<i64>().ok()?;
    let minute = value.get(14..16)?.parse::<i64>().ok()?;
    let second = value.get(17..19)?.parse::<i64>().ok()?;
    if !(1..=12).contains(&month)
        || !(0..=23).contains(&hour)
        || !(0..=59).contains(&minute)
        || !(0..=59).contains(&second)
    {
        return None;
    }

    let leap_year = year % 4 == 0 && (year % 100 != 0 || year % 400 == 0);
    let days_in_month = match month {
        2 if leap_year => 29,
        2 => 28,
        4 | 6 | 9 | 11 => 30,
        _ => 31,
    };
    if !(1..=days_in_month).contains(&day) {
        return None;
    }

    let mut offset = 19;
    if bytes.get(offset) == Some(&b'.') {
        offset += 1;
        let fraction_start = offset;
        while bytes.get(offset).is_some_and(u8::is_ascii_digit) {
            offset += 1;
        }
        if offset == fraction_start {
            return None;
        }
    }

    let timezone_offset = match bytes.get(offset)? {
        b'Z' if offset + 1 == bytes.len() => 0_i64,
        sign @ (b'+' | b'-')
            if offset + 6 == bytes.len() && bytes.get(offset + 3) == Some(&b':') =>
        {
            let hours = value.get(offset + 1..offset + 3)?.parse::<i64>().ok()?;
            let minutes = value.get(offset + 4..offset + 6)?.parse::<i64>().ok()?;
            if hours > 23 || minutes > 59 {
                return None;
            }
            let magnitude = hours * 3_600 + minutes * 60;
            if *sign == b'+' {
                magnitude
            } else {
                -magnitude
            }
        }
        _ => return None,
    };

    let adjusted_year = year - i64::from(month <= 2);
    let era = adjusted_year.div_euclid(400);
    let year_of_era = adjusted_year - era * 400;
    let adjusted_month = month + if month > 2 { -3 } else { 9 };
    let day_of_year = (153 * adjusted_month + 2) / 5 + day - 1;
    let day_of_era = year_of_era * 365 + year_of_era / 4 - year_of_era / 100 + day_of_year;
    let days_since_epoch = era * 146_097 + day_of_era - 719_468;

    Some(days_since_epoch * 86_400 + hour * 3_600 + minute * 60 + second - timezone_offset)
}

/// Binary response returned by a bounded satellite asset transport.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct StacAssetHttpResponse {
    pub content_type: Option<String>,
    pub bytes: Vec<u8>,
}

/// Asset transports must enforce max_bytes while reading the response stream,
/// not after buffering an unbounded body.
pub trait StacAssetHttpTransport {
    fn get_asset(&self, url: &str, max_bytes: usize) -> Result<StacAssetHttpResponse, String>;
}

/// A validated, bounded raster/thumbnail payload. The transient provider URL
/// is deliberately not retained in this value.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct StacDownloadedAsset {
    pub scene_id: String,
    pub key: String,
    pub media_type: Option<String>,
    pub content_type: Option<String>,
    pub bytes: Vec<u8>,
}

/// A downloaded asset paired with the exact STAC metadata used to resolve it.
/// The metadata is retained in memory for validation, never as durable evidence.
#[derive(Clone, Debug, PartialEq)]
pub struct StacDownloadedAssetWithMetadata {
    pub downloaded: StacDownloadedAsset,
    pub metadata: StacAssetMetadata,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum StacAssetDownloadError {
    InvalidLimit,
    Transport(String),
    EmptyBody,
    BodyTooLarge,
    ContentTypeMismatch,
}

impl<T: StacHttpTransport> StacItemSearchClient<T> {
    /// Resolves and downloads one asset. The transport receives the byte cap
    /// and is responsible for enforcing it during streaming.
    pub fn download_scene_asset<A: StacAssetHttpTransport>(
        &self,
        scene: &SatelliteScene,
        asset_key: &str,
        transport: &A,
        max_bytes: usize,
    ) -> Result<StacDownloadedAsset, StacAssetDownloadError> {
        self.download_scene_asset_with_metadata(scene, asset_key, transport, max_bytes)
            .map(|asset| asset.downloaded)
    }

    /// Downloads an asset while preserving its freshly resolved STAC projection
    /// and calibration metadata alongside the bytes for downstream validation.
    pub fn download_scene_asset_with_metadata<A: StacAssetHttpTransport>(
        &self,
        scene: &SatelliteScene,
        asset_key: &str,
        transport: &A,
        max_bytes: usize,
    ) -> Result<StacDownloadedAssetWithMetadata, StacAssetDownloadError> {
        if max_bytes == 0 {
            return Err(StacAssetDownloadError::InvalidLimit);
        }
        let resolved = self
            .resolve_scene_asset(scene, asset_key)
            .map_err(|error| StacAssetDownloadError::Transport(format!("{error:?}")))?;
        let response = transport
            .get_asset(&resolved.asset.href, max_bytes)
            .map_err(StacAssetDownloadError::Transport)?;
        if response.bytes.is_empty() {
            return Err(StacAssetDownloadError::EmptyBody);
        }
        if response.bytes.len() > max_bytes {
            return Err(StacAssetDownloadError::BodyTooLarge);
        }
        if !stac_asset_content_type_matches(
            resolved.asset.media_type.as_deref(),
            response.content_type.as_deref(),
        ) {
            return Err(StacAssetDownloadError::ContentTypeMismatch);
        }
        Ok(StacDownloadedAssetWithMetadata {
            downloaded: StacDownloadedAsset {
                scene_id: resolved.scene_id,
                key: resolved.asset.key.clone(),
                media_type: resolved.asset.media_type.clone(),
                content_type: response.content_type,
                bytes: response.bytes,
            },
            metadata: resolved.asset,
        })
    }
}

/// Native bounded asset transport. Redirects are disabled so a provider asset
/// URL cannot silently redirect this client to an unreviewed destination.
#[cfg(not(target_arch = "wasm32"))]
pub struct UreqStacAssetHttpTransport {
    agent: ureq::Agent,
}

#[cfg(not(target_arch = "wasm32"))]
impl Default for UreqStacAssetHttpTransport {
    fn default() -> Self {
        Self {
            agent: ureq::AgentBuilder::new()
                .redirects(0)
                .timeout(std::time::Duration::from_secs(60))
                .resolver(|address: &str| resolve_public_asset_socket_addresses(address))
                .build(),
        }
    }
}

#[cfg(not(target_arch = "wasm32"))]
impl StacAssetHttpTransport for UreqStacAssetHttpTransport {
    fn get_asset(&self, url: &str, max_bytes: usize) -> Result<StacAssetHttpResponse, String> {
        use std::io::Read;

        if !is_valid_asset_href(url) || max_bytes == 0 {
            return Err("invalid asset URL or byte limit".to_owned());
        }
        let response = self
            .agent
            .get(url)
            .call()
            .map_err(|error| error.to_string())?;
        let content_type = response.header("Content-Type").map(str::to_owned);
        let mut bytes = Vec::new();
        response
            .into_reader()
            .take(max_bytes.saturating_add(1) as u64)
            .read_to_end(&mut bytes)
            .map_err(|error| error.to_string())?;
        if bytes.len() > max_bytes {
            return Err("asset response exceeds configured byte limit".to_owned());
        }
        Ok(StacAssetHttpResponse {
            content_type,
            bytes,
        })
    }
}

/// Accepts missing or generic transport MIME types, otherwise requires the
/// STAC-declared media type to match the response MIME type (parameters ignored).
fn stac_asset_content_type_matches(expected: Option<&str>, actual: Option<&str>) -> bool {
    let Some(actual) = actual.map(|value| value.split(';').next().unwrap_or("").trim()) else {
        return true;
    };
    if actual.is_empty() || actual.eq_ignore_ascii_case("application/octet-stream") {
        return true;
    }
    let Some(expected) = expected else {
        return true;
    };
    let expected = expected.split(';').next().unwrap_or("").trim();
    expected.is_empty() || expected.eq_ignore_ascii_case(actual)
}

#[cfg(test)]
mod tests {
    use super::{decode_stac_item_collection, StacDecodeError};
    use cultureops_green_tech::EnvironmentalProvider;

    const FEATURE_COLLECTION: &str = r#"{
        "type": "FeatureCollection",
        "features": [
            {
                "type": "Feature",
                "id": "S2A_20260101T103421",
                "collection": "sentinel-2-l2a",
                "bbox": [1.0, 35.0, 2.0, 36.0],
                "properties": {
                    "datetime": "2026-01-01T10:34:21Z",
                    "eo:cloud_cover": 12.5
                },
                "links": [
                    {"rel": "self", "href": "https://catalogue.example/items/S2A_20260101T103421"}
                ]
            }
        ]
    }"#;

    #[test]
    fn modis_item_preserves_its_single_hdf_data_asset_without_inventing_band_assets() {
        let response = FEATURE_COLLECTION
            .replace("S2A_20260101T103421", "MCD43A4.A2024071.h25v07.061.2024085192330")
            .replace("sentinel-2-l2a", "MCD43A4.v061")
            .replace(
                r##""links": ["##,
                r##""assets": {
                    "data": {
                        "href": "https://data.lpdaac.earthdatacloud.nasa.gov/lp-prod-protected/MCD43A4.061/granule/MCD43A4.hdf",
                        "title": "Download MCD43A4 HDF"
                    },
                    "browse": {
                        "href": "https://data.lpdaac.earthdatacloud.nasa.gov/lp-prod-public/MCD43A4.061/granule/BROWSE.jpg",
                        "type": "image/jpeg",
                        "roles": ["overview"]
                    }
                },
                "links": ["##,
            );

        let records =
            super::decode_stac_item_records(EnvironmentalProvider::NasaModis, &response).unwrap();

        assert_eq!(records.len(), 1);
        assert_eq!(records[0].scene.collection(), "MCD43A4.v061");
        assert_eq!(records[0].assets.len(), 2);
        assert_eq!(records[0].assets[0].key, "browse");
        assert_eq!(records[0].assets[1].key, "data");
        let data_asset = super::select_mcd43a4_data_asset(&records[0]).unwrap();
        assert_eq!(data_asset.key, "data");

        // CMR-STAC's current collection ID uses an underscore; older Items can
        // still carry the legacy dotted identifier in their collection field.
        let current_id_response = response.replace("MCD43A4.v061", "MCD43A4_061");
        let current_id_records =
            super::decode_stac_item_records(EnvironmentalProvider::NasaModis, &current_id_response)
                .unwrap();
        assert_eq!(current_id_records[0].scene.collection(), "MCD43A4_061");
        assert_eq!(
            super::select_mcd43a4_data_asset(&current_id_records[0])
                .unwrap()
                .key,
            "data"
        );
        assert!(records[0]
            .assets
            .iter()
            .all(|asset| { asset.key != "B04" && asset.key != "B08" }));

        let mut missing_data_asset = records[0].clone();
        missing_data_asset.assets.retain(|asset| asset.key != "data");
        assert!(matches!(
            super::select_mcd43a4_data_asset(&missing_data_asset),
            Err(super::StacClientError::AssetNotFound)
        ));

        let unsupported_collection_response = response.replace("MCD43A4.v061", "MCD43A4_062");
        let unsupported_collection_records = super::decode_stac_item_records(
            EnvironmentalProvider::NasaModis,
            &unsupported_collection_response,
        )
        .unwrap();
        assert!(matches!(
            super::select_mcd43a4_data_asset(&unsupported_collection_records[0]),
            Err(super::StacClientError::UnsupportedProvider)
        ));

        let sentinel_response = FEATURE_COLLECTION.to_owned();
        let sentinel_records = super::decode_stac_item_records(
            EnvironmentalProvider::CopernicusSentinel2,
            &sentinel_response,
        )
        .unwrap();
        assert!(matches!(
            super::select_mcd43a4_data_asset(&sentinel_records[0]),
            Err(super::StacClientError::UnsupportedProvider)
        ));
    }

    #[test]
    fn decodes_raster_band_calibration_metadata_from_stac_assets() {
        let response = FEATURE_COLLECTION.replace(
            "\"links\": [",
            "\"assets\": {
                \"B04\": {
                    \"href\": \"https://assets.example.com/B04.tif\",
                    \"type\": \"image/tiff\",
                    \"roles\": [\"data\"],
                    \"raster:bands\": [{
                        \"data_type\": \"uint16\",
                        \"nodata\": 0,
                        \"scale\": 0.0001,
                        \"offset\": 0.0,
                        \"unit\": \"reflectance\"
                    }]
                }
            },
            \"links\": [",
        );
        let records =
            super::decode_stac_item_records(EnvironmentalProvider::CopernicusSentinel2, &response)
                .unwrap();

        let bands = records[0].assets[0].raster_bands.as_ref().unwrap();
        assert_eq!(bands.len(), 1);
        assert_eq!(bands[0].data_type.as_deref(), Some("uint16"));
        assert_eq!(bands[0].nodata, Some(0.0));
        assert_eq!(bands[0].scale, Some(0.0001));
        assert_eq!(bands[0].offset, Some(0.0));
        assert_eq!(bands[0].unit.as_deref(), Some("reflectance"));
    }

    #[test]
    fn rejects_malformed_stac_raster_calibration_metadata() {
        let response = FEATURE_COLLECTION.replace(
            "\"links\": [",
            "\"assets\": {
                \"B04\": {
                    \"href\": \"https://assets.example.com/B04.tif\",
                    \"raster:bands\": [{\"scale\": \"not-a-number\"}]
                }
            },
            \"links\": [",
        );
        assert_eq!(
            super::decode_stac_item_records(EnvironmentalProvider::CopernicusSentinel2, &response),
            Err(StacDecodeError::InvalidAssetRasterMetadata)
        );
    }

    #[test]
    fn decodes_asset_projection_shape_transform_and_epsg() {
        let response = FEATURE_COLLECTION.replace(
            "\"links\": [",
            "\"assets\": {
                \"B04\": {
                    \"href\": \"https://assets.example.com/B04.tif\",
                    \"proj:shape\": [10980, 10980],
                    \"proj:transform\": [10.0, 0.0, 600000.0, 0.0, -10.0, 5100000.0],
                    \"proj:epsg\": 32631
                }
            },
            \"links\": [",
        );
        let records =
            super::decode_stac_item_records(EnvironmentalProvider::CopernicusSentinel2, &response)
                .unwrap();
        let projection = records[0].assets[0].projection.as_ref().unwrap();
        assert_eq!(projection.shape, Some([10980, 10980]));
        assert_eq!(
            projection.transform.as_deref(),
            Some([10.0, 0.0, 600000.0, 0.0, -10.0, 5100000.0].as_slice())
        );
        assert_eq!(projection.epsg, Some(32631));
    }

    #[test]
    fn converts_six_coefficient_stac_projection_to_ndvi_grid() {
        let projection = super::StacAssetProjectionMetadata {
            shape: Some([10980, 10980]),
            transform: Some(vec![10.0, 0.0, 600000.0, 0.0, -10.0, 5100000.0]),
            epsg: Some(32631),
            code: None,
            wkt2: None,
        };
        let grid = projection.to_sentinel2_raster_grid().unwrap();
        assert_eq!(grid.crs(), "EPSG:32631");
        assert_eq!(
            grid.transform(),
            &[10.0, 0.0, 600000.0, 0.0, -10.0, 5100000.0]
        );
    }

    #[test]
    fn does_not_guess_affine_grid_from_nine_coefficient_projection() {
        let projection = super::StacAssetProjectionMetadata {
            shape: Some([10980, 10980]),
            transform: Some(vec![1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0]),
            epsg: Some(32631),
            code: None,
            wkt2: None,
        };
        assert!(projection.to_sentinel2_raster_grid().is_none());
    }

    #[test]
    fn rejects_invalid_stac_projection_dimensions() {
        let response = FEATURE_COLLECTION.replace(
            "\"links\": [",
            "\"assets\": {
                \"B04\": {
                    \"href\": \"https://assets.example.com/B04.tif\",
                    \"proj:shape\": [10980, 0]
                }
            },
            \"links\": [",
        );
        assert_eq!(
            super::decode_stac_item_records(EnvironmentalProvider::CopernicusSentinel2, &response),
            Err(StacDecodeError::InvalidAssetProjectionMetadata)
        );
    }

    #[test]
    fn decodes_asset_hrefs_separately_from_the_scene_metadata_url() {
        let response = FEATURE_COLLECTION.replace(
            "\"links\": [",
            "\"assets\": {
                \"visual\": {
                    \"href\": \"https://assets.example.com/preview.tif\",
                    \"type\": \"image/tiff; application=geotiff\",
                    \"roles\": [\"overview\"]
                }
            },
            \"links\": [",
        );
        let records =
            super::decode_stac_item_records(EnvironmentalProvider::CopernicusSentinel2, &response)
                .unwrap();

        assert_eq!(records.len(), 1);
        assert_eq!(
            records[0].scene.source_url(),
            "https://catalogue.example/items/S2A_20260101T103421"
        );
        assert_eq!(records[0].assets.len(), 1);
        assert_eq!(records[0].assets[0].key, "visual");
        assert_eq!(
            records[0].assets[0].href,
            "https://assets.example.com/preview.tif"
        );
        assert_eq!(
            records[0].assets[0].media_type.as_deref(),
            Some("image/tiff; application=geotiff")
        );
        assert_eq!(records[0].assets[0].roles, vec!["overview"]);
    }

    #[test]
    fn rejects_malformed_https_asset_authorities() {
        for href in [
            "https:///missing-host.tif",
            "https://user@assets.example/private.tif",
            "https://",
            "https://assets.example:99999/overflow.tif",
            "https://bad host.example/space.tif",
        ] {
            let mut response: serde_json::Value = serde_json::from_str(FEATURE_COLLECTION).unwrap();
            response["features"][0]["assets"] = serde_json::json!({
                "visual": {"href": href}
            });
            assert!(
                matches!(
                    super::decode_stac_item_records(
                        EnvironmentalProvider::CopernicusSentinel2,
                        &response.to_string(),
                    ),
                    Err(super::StacDecodeError::InvalidItem)
                ),
                "accepted malformed asset URL: {href}"
            );
        }
    }

    #[test]
    fn asset_dns_resolution_rejects_private_or_mixed_destinations() {
        use std::net::{Ipv4Addr, Ipv6Addr, SocketAddr};
        use std::str::FromStr;

        let public = [
            SocketAddr::from((Ipv4Addr::new(93, 184, 216, 34), 443)),
            SocketAddr::from((Ipv6Addr::LOCALHOST, 443)),
        ];
        assert!(!super::are_public_asset_socket_addresses(&public));

        let global_v6 = Ipv6Addr::from_str("2001:4860:4860::8888").unwrap();
        let public = [
            SocketAddr::from((Ipv4Addr::new(93, 184, 216, 34), 443)),
            SocketAddr::from((global_v6, 443)),
        ];
        assert!(super::are_public_asset_socket_addresses(&public));
        assert!(!super::are_public_asset_socket_addresses(&[]));

        let mixed = [
            SocketAddr::from((Ipv4Addr::new(93, 184, 216, 34), 443)),
            SocketAddr::from((Ipv4Addr::new(10, 0, 0, 8), 443)),
        ];
        assert!(!super::are_public_asset_socket_addresses(&mixed));
    }

    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn asset_dns_resolver_rejects_localhost_before_connecting() {
        assert!(super::resolve_public_asset_socket_addresses("localhost:443").is_err());
    }

    #[test]
    fn asset_dns_filter_rejects_reserved_ipv4_and_ipv6_ranges() {
        use std::net::{Ipv4Addr, Ipv6Addr, SocketAddr};

        for address in [Ipv4Addr::new(240, 0, 0, 1), Ipv4Addr::new(192, 88, 99, 1)] {
            assert!(
                !super::are_public_asset_socket_addresses(&[SocketAddr::from((address, 443))]),
                "accepted reserved IPv4 address: {address}"
            );
        }

        for address in [
            "2001:20::1".parse::<Ipv6Addr>().unwrap(),
            "2002:0808:0808::1".parse::<Ipv6Addr>().unwrap(),
            "3fff::1".parse::<Ipv6Addr>().unwrap(),
        ] {
            assert!(
                !super::are_public_asset_socket_addresses(&[SocketAddr::from((address, 443))]),
                "accepted reserved IPv6 address: {address}"
            );
        }
    }

    #[test]
    fn asset_href_rejects_local_and_private_network_destinations() {
        for url in [
            "https://localhost/asset.tif",
            "https://127.0.0.1/asset.tif",
            "https://10.0.0.8/asset.tif",
            "https://172.16.0.2/asset.tif",
            "https://192.168.1.4/asset.tif",
            "https://169.254.169.254/latest/meta-data/",
            "https://[::1]/asset.tif",
            "https://[fd00::1]/asset.tif",
            "https://[fe80::1]/asset.tif",
            "https://storage.local/asset.tif",
            "https://storage.internal/asset.tif",
        ] {
            assert!(
                !super::is_valid_asset_href(url),
                "accepted unsafe URL: {url}"
            );
        }
    }

    #[test]
    fn asset_href_accepts_public_https_hosts_and_rejects_reserved_test_domains() {
        assert!(super::is_valid_asset_href(
            "https://sentinel-assets.example.com/scene.tif"
        ));
        assert!(super::is_valid_asset_href(
            "https://[2001:4860:4860::8888]/scene.tif"
        ));
        assert!(!super::is_valid_asset_href(
            "https://asset.example/scene.tif"
        ));
        assert!(!super::is_valid_asset_href("https://asset.test/scene.tif"));
    }

    #[test]
    fn rejects_non_https_asset_hrefs() {
        let response = FEATURE_COLLECTION.replace(
            "\"links\": [",
            "\"assets\": {\"visual\": {\"href\": \"s3://bucket/preview.tif\"}},
            \"links\": [",
        );
        assert_eq!(
            super::decode_stac_item_records(EnvironmentalProvider::CopernicusSentinel2, &response,),
            Err(StacDecodeError::InvalidItem)
        );
    }

    #[test]
    fn decodes_stac_item_metadata_without_interpreting_raster_assets() {
        let scenes = decode_stac_item_collection(
            EnvironmentalProvider::CopernicusSentinel2,
            FEATURE_COLLECTION,
        )
        .unwrap();

        assert_eq!(scenes.len(), 1);
        assert_eq!(scenes[0].id().as_str(), "S2A_20260101T103421");
        assert_eq!(scenes[0].collection(), "sentinel-2-l2a");
        assert_eq!(scenes[0].acquired_at(), 1_767_263_661);
        assert_eq!(scenes[0].cloud_cover_pct(), Some(12.5));
        assert_eq!(scenes[0].bbox_wgs84(), [1.0, 35.0, 2.0, 36.0]);
        assert_eq!(
            scenes[0].source_url(),
            "https://catalogue.example/items/S2A_20260101T103421"
        );
    }

    #[test]
    fn keeps_missing_cloud_cover_as_unknown() {
        let response =
            FEATURE_COLLECTION.replace(",\n                    \"eo:cloud_cover\": 12.5", "");
        let scenes =
            decode_stac_item_collection(EnvironmentalProvider::EarthSearchAws, &response).unwrap();

        assert_eq!(scenes[0].cloud_cover_pct(), None);
        assert_eq!(scenes[0].provider(), EnvironmentalProvider::EarthSearchAws);
    }

    #[test]
    fn rejects_malformed_collection_and_invalid_item_metadata() {
        assert_eq!(
            decode_stac_item_collection(
                EnvironmentalProvider::CopernicusSentinel2,
                r#"{"type":"FeatureCollection","features":[{"type":"Feature"}]}"#,
            )
            .unwrap_err(),
            StacDecodeError::InvalidItem
        );
        assert_eq!(
            decode_stac_item_collection(EnvironmentalProvider::CopernicusSentinel2, "{",)
                .unwrap_err(),
            StacDecodeError::InvalidJson
        );
    }

    #[test]
    fn rejects_duplicate_scene_ids_in_one_response() {
        let duplicate = FEATURE_COLLECTION.replace(
            "        ]\n    }",
            "            ,\n            {\n                \"type\": \"Feature\",\n                \"id\": \"S2A_20260101T103421\",\n                \"collection\": \"sentinel-2-l2a\",\n                \"bbox\": [1.0, 35.0, 2.0, 36.0],\n                \"properties\": {\"datetime\": \"2026-01-01T10:34:21Z\"},\n                \"links\": [{\"rel\": \"self\", \"href\": \"https://catalogue.example/items/duplicate\"}]\n            }\n        ]\n    }",
        );
        assert_eq!(
            decode_stac_item_collection(EnvironmentalProvider::CopernicusSentinel2, &duplicate,)
                .unwrap_err(),
            StacDecodeError::InvalidCatalogue
        );
    }
    #[test]
    fn parses_rfc3339_fractional_seconds_and_timezone_offsets() {
        assert_eq!(
            super::parse_rfc3339_unix_seconds("2026-01-01T11:34:21.250+01:00"),
            Some(1_767_263_661)
        );
        assert_eq!(
            super::parse_rfc3339_unix_seconds("2026-01-01T10:34:21Z"),
            Some(1_767_263_661)
        );
    }

    #[test]
    fn rejects_invalid_calendar_dates_and_timezone_offsets() {
        assert_eq!(
            super::parse_rfc3339_unix_seconds("2026-02-30T10:34:21Z"),
            None
        );
        assert_eq!(
            super::parse_rfc3339_unix_seconds("2026-01-01T10:34:21+25:00"),
            None
        );
    }

    #[test]
    fn builds_stac_search_body_from_validated_domain_filters() {
        let query = cultureops_green_tech::SatelliteSceneQuery::new(
            Some([-1.0, 35.0, 2.0, 37.0]),
            Some(1_767_263_661),
            Some(1_767_350_061),
            Some(20.0),
        )
        .unwrap();
        let body =
            super::build_stac_item_search_body(&["sentinel-2-l2a".to_owned()], &query, 50).unwrap();
        let json: serde_json::Value = serde_json::from_str(&body).unwrap();

        assert_eq!(json["collections"][0], "sentinel-2-l2a");
        assert_eq!(json["bbox"], serde_json::json!([-1.0, 35.0, 2.0, 37.0]));
        assert_eq!(
            json["datetime"],
            "2026-01-01T10:34:21Z/2026-01-02T10:34:21Z"
        );
        assert_eq!(json["query"]["eo:cloud_cover"]["lte"], 20.0);
        assert_eq!(json["limit"], 50);
    }

    #[test]
    fn stac_search_body_omits_unspecified_filters_and_rejects_invalid_inputs() {
        let query =
            cultureops_green_tech::SatelliteSceneQuery::new(None, None, None, None).unwrap();
        let body = super::build_stac_item_search_body(&["sentinel-2-l2a".to_owned()], &query, 100)
            .unwrap();
        let json: serde_json::Value = serde_json::from_str(&body).unwrap();

        assert!(json.get("bbox").is_none());
        assert!(json.get("datetime").is_none());
        assert!(json.get("query").is_none());
        assert_eq!(
            super::build_stac_item_search_body(&[], &query, 100),
            Err(super::StacSearchError::EmptyCollections)
        );
        assert_eq!(
            super::build_stac_item_search_body(&["sentinel-2-l2a".to_owned()], &query, 0),
            Err(super::StacSearchError::InvalidLimit)
        );
    }

    fn test_stac_client(response: &str) -> super::StacItemSearchClient<FakeStacTransport> {
        super::StacItemSearchClient::new(
            "https://catalogue.example/search",
            EnvironmentalProvider::CopernicusSentinel2,
            vec!["sentinel-2-l2a".to_owned()],
            FakeStacTransport {
                response: response.to_owned(),
                next_response: None,
                post_next_response: None,
                requests: std::cell::RefCell::new(Vec::new()),
                get_requests: std::cell::RefCell::new(Vec::new()),
            },
        )
        .unwrap()
    }

    #[test]
    fn search_and_persist_satellite_evidence_persists_only_a_complete_validated_batch() {
        let response = FEATURE_COLLECTION.replace(
            "\"links\": [",
            "\"assets\": {
                \"visual\": {
                    \"href\": \"https://assets.example.com/image.tif?token=temporary\",
                    \"type\": \"image/tiff\",
                    \"roles\": [\"visual\"]
                }
            },
            \"links\": [",
        );
        let client = test_stac_client(&response);
        let query =
            cultureops_green_tech::SatelliteSceneQuery::new(None, None, None, None).unwrap();
        let mut persisted = Vec::new();

        let result = super::search_and_persist_satellite_evidence(&client, &query, 10, |batch| {
            persisted = batch.to_vec();
            Ok::<(), &'static str>(())
        })
        .unwrap();

        assert_eq!(result, persisted);
        assert_eq!(persisted.len(), 1);
        assert_eq!(persisted[0].scene().id().as_str(), "S2A_20260101T103421");
        assert_eq!(persisted[0].assets()[0].key(), "visual");
    }

    #[test]
    fn search_and_persist_satellite_evidence_does_not_persist_when_search_fails() {
        let client = test_stac_client("{invalid-json");
        let query =
            cultureops_green_tech::SatelliteSceneQuery::new(None, None, None, None).unwrap();
        let mut persist_called = false;

        let result = super::search_and_persist_satellite_evidence(&client, &query, 10, |_| {
            persist_called = true;
            Ok::<(), &'static str>(())
        });

        assert!(matches!(
            result,
            Err(super::SatelliteEvidenceIngestionError::Search(
                super::StacClientError::Decode(super::StacDecodeError::InvalidJson)
            ))
        ));
        assert!(!persist_called);
    }

    #[test]
    fn search_and_persist_satellite_evidence_reports_persistence_failure() {
        let client = test_stac_client(FEATURE_COLLECTION);
        let query =
            cultureops_green_tech::SatelliteSceneQuery::new(None, None, None, None).unwrap();

        let result = super::search_and_persist_satellite_evidence(&client, &query, 10, |_| {
            Err::<(), _>("disk-full")
        });

        assert_eq!(
            result,
            Err(super::SatelliteEvidenceIngestionError::Persistence(
                "disk-full"
            ))
        );
    }

    struct FakeStacTransport {
        response: String,
        next_response: Option<String>,
        post_next_response: Option<String>,
        requests: std::cell::RefCell<Vec<(String, String)>>,
        get_requests: std::cell::RefCell<Vec<String>>,
    }

    impl super::StacHttpTransport for FakeStacTransport {
        fn post_json(&self, url: &str, body: &str) -> Result<String, String> {
            let is_pagination = !self.requests.borrow().is_empty();
            self.requests
                .borrow_mut()
                .push((url.to_owned(), body.to_owned()));
            if is_pagination {
                self.post_next_response
                    .clone()
                    .ok_or_else(|| "unexpected POST pagination request".to_owned())
            } else {
                Ok(self.response.clone())
            }
        }

        fn get_json(&self, url: &str) -> Result<String, String> {
            self.get_requests.borrow_mut().push(url.to_owned());
            self.next_response
                .clone()
                .ok_or_else(|| "unexpected pagination request".to_owned())
        }
    }

    #[test]
    fn provider_defaults_use_current_official_stac_search_endpoints() {
        let copernicus =
            super::StacProviderConfig::for_provider(EnvironmentalProvider::CopernicusSentinel2)
                .unwrap();
        assert_eq!(
            copernicus.endpoint(),
            "https://stac.opensearch.dataspace.copernicus.eu/v1/search"
        );
        assert_eq!(copernicus.collections(), &["sentinel-2-l2a".to_owned()]);

        let earth_search =
            super::StacProviderConfig::for_provider(EnvironmentalProvider::EarthSearchAws).unwrap();
        assert_eq!(
            earth_search.endpoint(),
            "https://earth-search.aws.element84.com/v1/search"
        );
        assert_eq!(earth_search.collections(), &["sentinel-2-l2a".to_owned()]);
        assert_eq!(
            super::StacProviderConfig::for_provider(EnvironmentalProvider::NasaPower),
            Err(super::StacProviderConfigError::UnsupportedProvider)
        );
    }

    #[test]
    fn provider_client_uses_official_defaults_and_rejects_non_catalogue_providers() {
        let transport = FakeStacTransport {
            response: FEATURE_COLLECTION.to_owned(),
            next_response: None,
            post_next_response: None,
            requests: std::cell::RefCell::new(Vec::new()),
            get_requests: std::cell::RefCell::new(Vec::new()),
        };
        let client = super::StacItemSearchClient::for_provider(
            EnvironmentalProvider::CopernicusSentinel2,
            transport,
        )
        .unwrap();
        let query =
            cultureops_green_tech::SatelliteSceneQuery::new(None, None, None, None).unwrap();

        client.search(&query, 10).unwrap();

        let requests = client.transport().requests.borrow();
        assert_eq!(
            requests[0].0,
            "https://stac.opensearch.dataspace.copernicus.eu/v1/search"
        );

        let unsupported = FakeStacTransport {
            response: FEATURE_COLLECTION.to_owned(),
            next_response: None,
            post_next_response: None,
            requests: std::cell::RefCell::new(Vec::new()),
            get_requests: std::cell::RefCell::new(Vec::new()),
        };
        assert!(matches!(
            super::StacItemSearchClient::for_provider(
                EnvironmentalProvider::NasaPower,
                unsupported,
            ),
            Err(super::StacClientError::UnsupportedProvider)
        ));
    }

    #[test]
    fn search_client_posts_validated_filters_and_decodes_the_catalogue() {
        let transport = FakeStacTransport {
            response: FEATURE_COLLECTION.to_owned(),
            next_response: None,
            post_next_response: None,
            requests: std::cell::RefCell::new(Vec::new()),
            get_requests: std::cell::RefCell::new(Vec::new()),
        };
        let client = super::StacItemSearchClient::new(
            "https://catalogue.example/search",
            EnvironmentalProvider::CopernicusSentinel2,
            vec!["sentinel-2-l2a".to_owned()],
            transport,
        )
        .unwrap();
        let query =
            cultureops_green_tech::SatelliteSceneQuery::new(None, None, None, None).unwrap();
        let scenes = client.search(&query, 25).unwrap();

        assert_eq!(scenes.len(), 1);
        let requests = client.transport().requests.borrow();
        assert_eq!(requests.len(), 1);
        assert_eq!(requests[0].0, "https://catalogue.example/search");
        let body: serde_json::Value = serde_json::from_str(&requests[0].1).unwrap();
        assert_eq!(body["limit"], 25);
        assert_eq!(body["collections"][0], "sentinel-2-l2a");
    }

    #[test]
    fn search_client_follows_same_origin_next_page_links_and_combines_scenes() {
        let mut first_page_json: serde_json::Value =
            serde_json::from_str(FEATURE_COLLECTION).unwrap();
        first_page_json["links"] = serde_json::json!([{
            "rel": "next",
            "href": "https://catalogue.example/search?page=2"
        }]);
        let first_page = first_page_json.to_string();
        let second_page = FEATURE_COLLECTION
            .replace("S2A_20260101T103421", "S2B_20260102T103421")
            .replace("2026-01-01T10:34:21Z", "2026-01-02T10:34:21Z")
            .replace(
                "https://catalogue.example/items/S2A_20260101T103421",
                "https://catalogue.example/items/S2B_20260102T103421",
            );
        let transport = FakeStacTransport {
            response: first_page,
            next_response: Some(second_page),
            post_next_response: None,
            requests: std::cell::RefCell::new(Vec::new()),
            get_requests: std::cell::RefCell::new(Vec::new()),
        };
        let client = super::StacItemSearchClient::new(
            "https://catalogue.example/search",
            EnvironmentalProvider::CopernicusSentinel2,
            vec!["sentinel-2-l2a".to_owned()],
            transport,
        )
        .unwrap();
        let query =
            cultureops_green_tech::SatelliteSceneQuery::new(None, None, None, None).unwrap();

        let scenes = client.search(&query, 25).unwrap();

        assert_eq!(scenes.len(), 2);
        assert_eq!(scenes[0].id().as_str(), "S2A_20260101T103421");
        assert_eq!(scenes[1].id().as_str(), "S2B_20260102T103421");
        assert_eq!(
            client.transport().get_requests.borrow().as_slice(),
            &["https://catalogue.example/search?page=2".to_owned()]
        );
    }

    #[test]
    fn search_client_follows_same_origin_post_pagination_with_the_link_body() {
        let mut first_page_json: serde_json::Value =
            serde_json::from_str(FEATURE_COLLECTION).unwrap();
        first_page_json["links"] = serde_json::json!([{
            "rel": "next",
            "method": "POST",
            "href": "https://catalogue.example/search",
            "body": {"token": "page-2", "limit": 17}
        }]);
        let second_page = FEATURE_COLLECTION
            .replace("S2A_20260101T103421", "S2B_20260102T103421")
            .replace("2026-01-01T10:34:21Z", "2026-01-02T10:34:21Z")
            .replace(
                "https://catalogue.example/items/S2A_20260101T103421",
                "https://catalogue.example/items/S2B_20260102T103421",
            );
        let transport = FakeStacTransport {
            response: first_page_json.to_string(),
            next_response: None,
            post_next_response: Some(second_page),
            requests: std::cell::RefCell::new(Vec::new()),
            get_requests: std::cell::RefCell::new(Vec::new()),
        };
        let client = super::StacItemSearchClient::new(
            "https://catalogue.example/search",
            EnvironmentalProvider::CopernicusSentinel2,
            vec!["sentinel-2-l2a".to_owned()],
            transport,
        )
        .unwrap();
        let query =
            cultureops_green_tech::SatelliteSceneQuery::new(None, None, None, None).unwrap();

        let scenes = client.search(&query, 25).unwrap();

        assert_eq!(scenes.len(), 2);
        let requests = client.transport().requests.borrow();
        assert_eq!(requests.len(), 2);
        assert_eq!(requests[1].0, "https://catalogue.example/search");
        let pagination_body: serde_json::Value = serde_json::from_str(&requests[1].1).unwrap();
        assert_eq!(pagination_body["token"], "page-2");
        assert_eq!(pagination_body["limit"], 17);
        assert!(client.transport().get_requests.borrow().is_empty());
    }

    struct FakeStacItemTransport {
        item_response: String,
    }

    impl super::StacHttpTransport for FakeStacItemTransport {
        fn post_json(&self, _url: &str, _body: &str) -> Result<String, String> {
            Err("unexpected ItemSearch request".to_owned())
        }

        fn get_json(&self, _url: &str) -> Result<String, String> {
            Ok(self.item_response.clone())
        }
    }

    #[test]
    fn refresh_scene_assets_reloads_current_hrefs_for_the_known_scene() {
        let mut collection: serde_json::Value = serde_json::from_str(FEATURE_COLLECTION).unwrap();
        collection["features"][0]["assets"] = serde_json::json!({
            "visual": {
                "href": "https://assets.example.com/refreshed.tif?token=current",
                "type": "image/tiff",
                "roles": ["visual"]
            }
        });
        let item = collection["features"][0].clone().to_string();
        let scene = super::decode_stac_item_collection(
            EnvironmentalProvider::CopernicusSentinel2,
            FEATURE_COLLECTION,
        )
        .unwrap()
        .remove(0);
        let client = super::StacItemSearchClient::new(
            "https://catalogue.example/search",
            EnvironmentalProvider::CopernicusSentinel2,
            vec!["sentinel-2-l2a".to_owned()],
            FakeStacItemTransport {
                item_response: item,
            },
        )
        .unwrap();

        let refreshed = client.refresh_scene_assets(&scene).unwrap();

        assert_eq!(refreshed.scene, scene);
        assert_eq!(refreshed.assets.len(), 1);
        assert_eq!(
            refreshed.assets[0].href,
            "https://assets.example.com/refreshed.tif?token=current"
        );
    }

    struct FakeAssetTransport {
        response: super::StacAssetHttpResponse,
        requested: std::cell::RefCell<Vec<(String, usize)>>,
    }

    impl super::StacAssetHttpTransport for FakeAssetTransport {
        fn get_asset(
            &self,
            url: &str,
            max_bytes: usize,
        ) -> Result<super::StacAssetHttpResponse, String> {
            self.requested
                .borrow_mut()
                .push((url.to_owned(), max_bytes));
            Ok(self.response.clone())
        }
    }

    #[test]
    fn asset_download_resolves_fresh_href_and_enforces_size_and_content_type() {
        let mut collection: serde_json::Value = serde_json::from_str(FEATURE_COLLECTION).unwrap();
        collection["features"][0]["assets"] = serde_json::json!({
            "visual": {
                "href": "https://assets.example.com/refreshed.tif?token=temporary",
                "type": "image/tiff",
                "roles": ["data"]
            }
        });
        let item = collection["features"][0].clone().to_string();
        let scene = super::decode_stac_item_collection(
            EnvironmentalProvider::CopernicusSentinel2,
            FEATURE_COLLECTION,
        )
        .unwrap()
        .remove(0);
        let client = super::StacItemSearchClient::new(
            "https://catalogue.example/search",
            EnvironmentalProvider::CopernicusSentinel2,
            vec!["sentinel-2-l2a".to_owned()],
            FakeStacItemTransport {
                item_response: item,
            },
        )
        .unwrap();
        let transport = FakeAssetTransport {
            response: super::StacAssetHttpResponse {
                content_type: Some("image/tiff; application=geotiff".to_owned()),
                bytes: vec![1, 2, 3, 4],
            },
            requested: std::cell::RefCell::new(Vec::new()),
        };

        let downloaded = client
            .download_scene_asset(&scene, "visual", &transport, 4)
            .unwrap();

        assert_eq!(downloaded.key, "visual");
        assert_eq!(downloaded.bytes, vec![1, 2, 3, 4]);
        assert_eq!(
            transport.requested.borrow().as_slice(),
            &[(
                "https://assets.example.com/refreshed.tif?token=temporary".to_owned(),
                4
            )]
        );
    }

    #[test]
    fn asset_download_rejects_oversized_and_mismatched_payloads() {
        let mut collection: serde_json::Value = serde_json::from_str(FEATURE_COLLECTION).unwrap();
        collection["features"][0]["assets"] = serde_json::json!({
            "visual": {
                "href": "https://assets.example.com/refreshed.tif?token=temporary",
                "type": "image/tiff",
                "roles": ["data"]
            }
        });
        let item = collection["features"][0].clone().to_string();
        let scene = super::decode_stac_item_collection(
            EnvironmentalProvider::CopernicusSentinel2,
            FEATURE_COLLECTION,
        )
        .unwrap()
        .remove(0);
        let client = super::StacItemSearchClient::new(
            "https://catalogue.example/search",
            EnvironmentalProvider::CopernicusSentinel2,
            vec!["sentinel-2-l2a".to_owned()],
            FakeStacItemTransport {
                item_response: item,
            },
        )
        .unwrap();

        let oversized = FakeAssetTransport {
            response: super::StacAssetHttpResponse {
                content_type: Some("image/tiff".to_owned()),
                bytes: vec![0; 5],
            },
            requested: std::cell::RefCell::new(Vec::new()),
        };
        assert_eq!(
            client.download_scene_asset(&scene, "visual", &oversized, 4),
            Err(super::StacAssetDownloadError::BodyTooLarge)
        );

        let wrong_type = FakeAssetTransport {
            response: super::StacAssetHttpResponse {
                content_type: Some("image/jpeg".to_owned()),
                bytes: vec![1, 2, 3],
            },
            requested: std::cell::RefCell::new(Vec::new()),
        };
        assert_eq!(
            client.download_scene_asset(&scene, "visual", &wrong_type, 4),
            Err(super::StacAssetDownloadError::ContentTypeMismatch)
        );
        assert_eq!(
            client.download_scene_asset(&scene, "visual", &wrong_type, 0),
            Err(super::StacAssetDownloadError::InvalidLimit)
        );
    }

    #[test]
    fn resolve_scene_asset_returns_only_the_requested_fresh_asset_key() {
        let mut collection: serde_json::Value = serde_json::from_str(FEATURE_COLLECTION).unwrap();
        collection["features"][0]["assets"] = serde_json::json!({
            "visual": {
                "href": "https://assets.example.com/refreshed.tif?token=short-lived",
                "type": "image/tiff",
                "roles": ["visual", "data"]
            },
            "thumbnail": {
                "href": "https://assets.example.com/thumbnail.jpg",
                "type": "image/jpeg",
                "roles": ["thumbnail"]
            }
        });
        let item = collection["features"][0].clone().to_string();
        let scene = super::decode_stac_item_collection(
            EnvironmentalProvider::CopernicusSentinel2,
            FEATURE_COLLECTION,
        )
        .unwrap()
        .remove(0);
        let client = super::StacItemSearchClient::new(
            "https://catalogue.example/search",
            EnvironmentalProvider::CopernicusSentinel2,
            vec!["sentinel-2-l2a".to_owned()],
            FakeStacItemTransport {
                item_response: item,
            },
        )
        .unwrap();

        let resolved = client.resolve_scene_asset(&scene, "visual").unwrap();

        assert_eq!(resolved.scene_id, scene.id().as_str());
        assert_eq!(resolved.asset.key, "visual");
        assert_eq!(
            resolved.asset.href,
            "https://assets.example.com/refreshed.tif?token=short-lived"
        );
        assert_eq!(resolved.asset.roles, vec!["visual", "data"]);
        assert_eq!(
            client.resolve_scene_asset(&scene, "missing"),
            Err(super::StacClientError::AssetNotFound)
        );
        assert_eq!(
            client.resolve_scene_asset(&scene, "  "),
            Err(super::StacClientError::AssetNotFound)
        );
    }

    #[test]
    fn refresh_scene_assets_rejects_changed_scene_identity() {
        let scene = super::decode_stac_item_collection(
            EnvironmentalProvider::CopernicusSentinel2,
            FEATURE_COLLECTION,
        )
        .unwrap()
        .remove(0);
        let changed_item = FEATURE_COLLECTION.replace("S2A_20260101T103421", "S2B_20260101T103421");
        let item: serde_json::Value = serde_json::from_str(&changed_item).unwrap();
        let client = super::StacItemSearchClient::new(
            "https://catalogue.example/search",
            EnvironmentalProvider::CopernicusSentinel2,
            vec!["sentinel-2-l2a".to_owned()],
            FakeStacItemTransport {
                item_response: item["features"][0].to_string(),
            },
        )
        .unwrap();

        assert_eq!(
            client.refresh_scene_assets(&scene).unwrap_err(),
            super::StacClientError::Decode(super::StacDecodeError::InvalidItem)
        );
    }

    #[test]
    fn refresh_scene_assets_rejects_an_item_from_another_origin() {
        let scene = super::decode_stac_item_collection(
            EnvironmentalProvider::CopernicusSentinel2,
            FEATURE_COLLECTION,
        )
        .unwrap()
        .remove(0);
        let client = super::StacItemSearchClient::new(
            "https://other-catalogue.example/search",
            EnvironmentalProvider::CopernicusSentinel2,
            vec!["sentinel-2-l2a".to_owned()],
            FakeStacItemTransport {
                item_response: "{}".to_owned(),
            },
        )
        .unwrap();

        assert_eq!(
            client.refresh_scene_assets(&scene).unwrap_err(),
            super::StacClientError::InvalidPaginationLink
        );
    }

    #[test]
    fn stac_record_conversion_keeps_stable_asset_metadata_and_discards_hrefs() {
        let response = FEATURE_COLLECTION.replace(
            "\"links\": [",
            "\"assets\": {
                \"visual\": {
                    \"href\": \"https://assets.example.com/temporary.tif?token=secret\",
                    \"type\": \"image/tiff\",
                    \"roles\": [\"visual\", \"data\"]
                }
            },
            \"links\": [",
        );
        let record =
            super::decode_stac_item_records(EnvironmentalProvider::CopernicusSentinel2, &response)
                .unwrap()
                .into_iter()
                .next()
                .unwrap();

        let evidence = record.into_evidence().unwrap();
        assert_eq!(evidence.scene().id().as_str(), "S2A_20260101T103421");
        assert_eq!(evidence.assets().len(), 1);
        assert_eq!(evidence.assets()[0].key(), "visual");
        assert_eq!(evidence.assets()[0].media_type(), Some("image/tiff"));
        assert_eq!(
            evidence.assets()[0].roles(),
            &["visual".to_owned(), "data".to_owned()]
        );
    }

    #[test]
    fn search_evidence_returns_durable_domain_records_without_asset_hrefs() {
        let mut page: serde_json::Value = serde_json::from_str(FEATURE_COLLECTION).unwrap();
        page["features"][0]["assets"] = serde_json::json!({
            "visual": {
                "href": "https://assets.example.com/visual.tif?token=temporary",
                "type": "image/tiff",
                "roles": ["visual"]
            },
            "thumbnail": {
                "href": "https://assets.example.com/thumbnail.jpg?signature=temporary",
                "type": "image/jpeg",
                "roles": ["thumbnail"]
            }
        });
        let transport = FakeStacTransport {
            response: page.to_string(),
            next_response: None,
            post_next_response: None,
            requests: std::cell::RefCell::new(Vec::new()),
            get_requests: std::cell::RefCell::new(Vec::new()),
        };
        let client = super::StacItemSearchClient::new(
            "https://catalogue.example/search",
            EnvironmentalProvider::CopernicusSentinel2,
            vec!["sentinel-2-l2a".to_owned()],
            transport,
        )
        .unwrap();
        let query =
            cultureops_green_tech::SatelliteSceneQuery::new(None, None, None, None).unwrap();

        let evidence = client.search_evidence(&query, 20).unwrap();

        assert_eq!(evidence.len(), 1);
        assert_eq!(evidence[0].scene().id().as_str(), "S2A_20260101T103421");
        assert_eq!(evidence[0].assets().len(), 2);
        assert_eq!(evidence[0].assets()[0].key(), "thumbnail");
        assert_eq!(evidence[0].assets()[1].key(), "visual");
    }

    #[test]
    fn search_records_preserves_asset_metadata_across_post_pagination() {
        let mut first_page: serde_json::Value = serde_json::from_str(FEATURE_COLLECTION).unwrap();
        first_page["features"][0]["assets"] = serde_json::json!({
            "visual": {
                "href": "https://assets.example.com/first.tif",
                "type": "image/tiff",
                "roles": ["overview"]
            }
        });
        first_page["links"] = serde_json::json!([{
            "rel": "next",
            "method": "POST",
            "href": "https://catalogue.example/search",
            "body": {"page": 2}
        }]);

        let mut second_page: serde_json::Value = serde_json::from_str(
            &FEATURE_COLLECTION
                .replace("S2A_20260101T103421", "S2B_20260102T103421")
                .replace("2026-01-01T10:34:21Z", "2026-01-02T10:34:21Z")
                .replace(
                    "https://catalogue.example/items/S2A_20260101T103421",
                    "https://catalogue.example/items/S2B_20260102T103421",
                ),
        )
        .unwrap();
        second_page["features"][0]["assets"] = serde_json::json!({
            "visual": {
                "href": "https://assets.example.com/second.tif",
                "type": "image/tiff",
                "roles": ["data"]
            }
        });

        let transport = FakeStacTransport {
            response: first_page.to_string(),
            next_response: None,
            post_next_response: Some(second_page.to_string()),
            requests: std::cell::RefCell::new(Vec::new()),
            get_requests: std::cell::RefCell::new(Vec::new()),
        };
        let client = super::StacItemSearchClient::new(
            "https://catalogue.example/search",
            EnvironmentalProvider::CopernicusSentinel2,
            vec!["sentinel-2-l2a".to_owned()],
            transport,
        )
        .unwrap();
        let query =
            cultureops_green_tech::SatelliteSceneQuery::new(None, None, None, None).unwrap();

        let records = client.search_records(&query, 25).unwrap();

        assert_eq!(records.len(), 2);
        assert_eq!(
            records[0].scene.source_url(),
            "https://catalogue.example/items/S2A_20260101T103421"
        );
        assert_eq!(
            records[0].assets[0].href,
            "https://assets.example.com/first.tif"
        );
        assert_eq!(
            records[1].scene.source_url(),
            "https://catalogue.example/items/S2B_20260102T103421"
        );
        assert_eq!(
            records[1].assets[0].href,
            "https://assets.example.com/second.tif"
        );
        assert_eq!(records[1].assets[0].roles, vec!["data"]);
    }

    #[test]
    fn rejects_post_pagination_without_object_body() {
        let mut response: serde_json::Value = serde_json::from_str(FEATURE_COLLECTION).unwrap();
        response["links"] = serde_json::json!([{
            "rel": "next",
            "method": "POST",
            "href": "https://catalogue.example/search",
            "body": "not-an-object"
        }]);
        assert!(matches!(
            super::next_page_url(&response.to_string(), "https://catalogue.example/search"),
            Err(super::StacClientError::InvalidPaginationLink)
        ));
    }

    #[test]
    fn search_and_append_integrates_provider_results_into_green_tech_catalogue() {
        let transport = FakeStacTransport {
            response: FEATURE_COLLECTION.to_owned(),
            next_response: None,
            post_next_response: None,
            requests: std::cell::RefCell::new(Vec::new()),
            get_requests: std::cell::RefCell::new(Vec::new()),
        };
        let client = super::StacItemSearchClient::new(
            "https://catalogue.example/search",
            EnvironmentalProvider::CopernicusSentinel2,
            vec!["sentinel-2-l2a".to_owned()],
            transport,
        )
        .unwrap();
        let query =
            cultureops_green_tech::SatelliteSceneQuery::new(None, None, None, None).unwrap();
        let existing_scene = cultureops_green_tech::SatelliteScene::new(
            "previous-scene",
            EnvironmentalProvider::EarthSearchAws,
            "sentinel-2-l2a",
            1_767_263_660,
            None,
            [1.0, 35.0, 2.0, 36.0],
            "https://earth-search.example/items/previous-scene",
        )
        .unwrap();
        let existing =
            cultureops_green_tech::SatelliteSceneCatalogue::new(vec![existing_scene]).unwrap();

        let updated = client.search_and_append(&existing, &query, 25).unwrap();

        assert_eq!(existing.scenes().len(), 1);
        assert_eq!(updated.scenes().len(), 2);
        assert_eq!(updated.scenes()[0].id().as_str(), "previous-scene");
        assert_eq!(updated.scenes()[1].id().as_str(), "S2A_20260101T103421");
        assert_eq!(
            updated.scenes()[1].provider(),
            EnvironmentalProvider::CopernicusSentinel2
        );
        assert_eq!(updated.scenes()[1].collection(), "sentinel-2-l2a");
        assert_eq!(
            updated.scenes()[1].source_url(),
            "https://catalogue.example/items/S2A_20260101T103421"
        );
    }

    #[test]
    fn rejects_unsafe_or_malformed_pagination_links() {
        let mut cross_origin: serde_json::Value = serde_json::from_str(FEATURE_COLLECTION).unwrap();
        cross_origin["links"] = serde_json::json!([{
            "rel": "next",
            "method": "POST",
            "href": "https://attacker.example/search",
            "body": {"page": 2}
        }]);
        assert!(matches!(
            super::next_page_url(
                &cross_origin.to_string(),
                "https://catalogue.example/search"
            ),
            Err(super::StacClientError::InvalidPaginationLink)
        ));

        let mut invalid_method: serde_json::Value =
            serde_json::from_str(FEATURE_COLLECTION).unwrap();
        invalid_method["links"] = serde_json::json!([{
            "rel": "next",
            "method": 42,
            "href": "https://catalogue.example/search"
        }]);
        assert!(matches!(
            super::next_page_url(
                &invalid_method.to_string(),
                "https://catalogue.example/search"
            ),
            Err(super::StacClientError::InvalidPaginationLink)
        ));
    }

    #[test]
    fn search_client_rejects_invalid_https_authorities_and_credentials() {
        for endpoint in [
            "https:///missing-host/search",
            "https://user@catalogue.example/search",
            "https://catalogue.example:99999/search",
            "https://bad host.example/search",
        ] {
            let transport = FakeStacTransport {
                response: FEATURE_COLLECTION.to_owned(),
                next_response: None,
                post_next_response: None,
                requests: std::cell::RefCell::new(Vec::new()),
                get_requests: std::cell::RefCell::new(Vec::new()),
            };
            assert!(
                matches!(
                    super::StacItemSearchClient::new(
                        endpoint,
                        EnvironmentalProvider::CopernicusSentinel2,
                        vec!["sentinel-2-l2a".to_owned()],
                        transport,
                    ),
                    Err(super::StacClientError::InvalidEndpoint)
                ),
                "accepted invalid STAC endpoint: {endpoint}"
            );
        }
    }

    #[test]
    fn pagination_origin_compares_normalized_default_ports() {
        assert!(super::is_same_https_origin(
            "https://catalogue.example/search",
            "https://catalogue.example:443/page-2"
        ));
        assert!(!super::is_same_https_origin(
            "https://catalogue.example/search",
            "https://catalogue.example:8443/page-2"
        ));
    }

    #[test]
    fn search_client_rejects_non_https_endpoint_before_transport() {
        let transport = FakeStacTransport {
            response: FEATURE_COLLECTION.to_owned(),
            next_response: None,
            post_next_response: None,
            requests: std::cell::RefCell::new(Vec::new()),
            get_requests: std::cell::RefCell::new(Vec::new()),
        };
        assert!(matches!(
            super::StacItemSearchClient::new(
                "http://catalogue.example/search",
                EnvironmentalProvider::CopernicusSentinel2,
                vec!["sentinel-2-l2a".to_owned()],
                transport,
            ),
            Err(super::StacClientError::InvalidEndpoint)
        ));
    }
    #[test]
    fn raster_band_calibration_applies_nodata_before_scale_and_offset() {
        let metadata = super::StacRasterBandMetadata {
            data_type: Some("uint16".to_owned()),
            nodata: Some(0.0),
            scale: Some(0.0001),
            offset: Some(-0.1),
            unit: Some("reflectance".to_owned()),
        };

        assert_eq!(
            metadata.calibrate_samples(&[0.0, 1000.0, 2000.0]),
            vec![None, Some(0.0), Some(0.1)]
        );
    }

    #[test]
    fn raster_band_calibration_accepts_jpeg2000_f32_component_samples_without_8_bit_quantization() {
        let metadata = super::StacRasterBandMetadata {
            data_type: Some("uint16".to_owned()),
            nodata: Some(0.0),
            scale: Some(0.0001),
            offset: Some(0.0),
            unit: Some("reflectance".to_owned()),
        };

        let calibrated = metadata.calibrate_f32_samples(&[0.0, 1.0, 32768.0, 65535.0, f32::NAN]);
        assert_eq!(calibrated.len(), 5);
        assert_eq!(calibrated[0], None);
        assert!((calibrated[1].unwrap() - 0.0001).abs() < 1e-12);
        assert!((calibrated[2].unwrap() - 3.2768).abs() < 1e-12);
        assert!((calibrated[3].unwrap() - 6.5535).abs() < 1e-12);
        assert_eq!(calibrated[4], None);
    }

    #[test]
    fn raster_band_calibration_handles_nan_nodata_and_rejects_non_finite_results() {
        let nan_nodata = super::StacRasterBandMetadata {
            data_type: None,
            nodata: Some(f64::NAN),
            scale: None,
            offset: None,
            unit: None,
        };
        assert_eq!(
            nan_nodata.calibrate_samples(&[f64::NAN, 0.25]),
            vec![None, Some(0.25)]
        );

        let overflow = super::StacRasterBandMetadata {
            data_type: None,
            nodata: None,
            scale: Some(f64::MAX),
            offset: None,
            unit: None,
        };
        assert_eq!(overflow.calibrate_sample(2.0), None);
    }

    #[test]
    fn modis_uses_the_nasa_lpcloud_stac_catalogue_and_reflectance_collection() {
        let config =
            super::StacProviderConfig::for_provider(EnvironmentalProvider::NasaModis).unwrap();

        assert_eq!(
            config.endpoint(),
            "https://cmr.earthdata.nasa.gov/stac/LPCLOUD/search"
        );
        assert_eq!(config.collections(), &["MCD43A4_061".to_owned()]);
    }
}
