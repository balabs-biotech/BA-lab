//! NASA AppEEARS request construction for bounded MODIS area extraction.
//!
//! AppEEARS performs the HDF4 extraction and reprojection server-side and can
//! return GeoTIFF layers. This keeps the mobile Rust runtime independent from
//! the legacy native HDF4 library while preserving the MODIS science products.

use serde_json::{json, Value};

/// Invalid inputs while constructing an AppEEARS MODIS area task.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum AppeearsTaskRequestError {
    InvalidTaskName,
    InvalidDate,
    ReversedDateRange,
    InvalidBoundingBox,
    Serialization,
}

/// Builds an AppEEARS area task for the MCD43A4 red/NIR reflectance bands and
/// the matching MCD43A2 per-band BRDF inversion quality layers.
///
/// Dates are supplied as ISO-8601 calendar dates and converted to AppEEARS'
/// required MM-DD-YYYY representation. The bounding box is WGS84 in
/// [west, south, east, north] order. AppEEARS returns separate GeoTIFF assets
/// for the four requested layers, reprojected to geographic WGS84 GeoTIFF.
pub fn build_mcd43a4_area_task(
    task_name: &str,
    start_date: &str,
    end_date: &str,
    bbox_wgs84: [f64; 4],
) -> Result<String, AppeearsTaskRequestError> {
    if task_name.is_empty()
        || task_name.len() > 64
        || !task_name
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || byte == b'-' || byte == b'_')
    {
        return Err(AppeearsTaskRequestError::InvalidTaskName);
    }

    let start = parse_iso_date(start_date).ok_or(AppeearsTaskRequestError::InvalidDate)?;
    let end = parse_iso_date(end_date).ok_or(AppeearsTaskRequestError::InvalidDate)?;
    if start.0 > end.0 {
        return Err(AppeearsTaskRequestError::ReversedDateRange);
    }

    let [west, south, east, north] = bbox_wgs84;
    if bbox_wgs84.iter().any(|value| !value.is_finite())
        || !(-180.0..=180.0).contains(&west)
        || !(-180.0..=180.0).contains(&east)
        || !(-90.0..=90.0).contains(&south)
        || !(-90.0..=90.0).contains(&north)
        || west >= east
        || south >= north
    {
        return Err(AppeearsTaskRequestError::InvalidBoundingBox);
    }

    let ring = json!([[
        [west, south],
        [east, south],
        [east, north],
        [west, north],
        [west, south]
    ]]);
    let layers = [
        ("MCD43A4.061", "Nadir_Reflectance_Band1"),
        ("MCD43A4.061", "Nadir_Reflectance_Band2"),
        ("MCD43A2.061", "BRDF_Albedo_Band_Quality_Band1"),
        ("MCD43A2.061", "BRDF_Albedo_Band_Quality_Band2"),
    ]
    .into_iter()
    .map(|(product, layer)| json!({"product": product, "layer": layer}))
    .collect::<Vec<Value>>();

    let request = json!({
        "params": {
            "dates": [{
                "startDate": start.1,
                "endDate": end.1
            }],
            "layers": layers,
            "output": {
                "format": {"type": "geotiff"},
                "projection": "geographic"
            },
            "geo": {
                "type": "FeatureCollection",
                "features": [{
                    "type": "Feature",
                    "properties": {},
                    "geometry": {
                        "type": "Polygon",
                        "coordinates": ring
                    }
                }]
            }
        },
        "task_name": task_name,
        "task_type": "area"
    });

    serde_json::to_string(&request).map_err(|_| AppeearsTaskRequestError::Serialization)
}

/// Returns (YYYYMMDD, MM-DD-YYYY) after strict Gregorian calendar validation.
fn parse_iso_date(value: &str) -> Option<(u32, String)> {
    if value.len() != 10
        || value.as_bytes().get(4) != Some(&b'-')
        || value.as_bytes().get(7) != Some(&b'-')
        || !value.bytes().enumerate().all(|(index, byte)| {
            matches!(index, 4 | 7) && byte == b'-'
                || !matches!(index, 4 | 7) && byte.is_ascii_digit()
        })
    {
        return None;
    }
    let mut parts = value.split('-');
    let year = parts.next()?.parse::<u32>().ok()?;
    let month = parts.next()?.parse::<u32>().ok()?;
    let day = parts.next()?.parse::<u32>().ok()?;
    if parts.next().is_some() || !(1..=9999).contains(&year) || !(1..=12).contains(&month) {
        return None;
    }
    let leap = year.is_multiple_of(4) && (!year.is_multiple_of(100) || year.is_multiple_of(400));
    let days_in_month = match month {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 if leap => 29,
        2 => 28,
        _ => return None,
    };
    if day == 0 || day > days_in_month {
        return None;
    }
    Some((
        year * 10_000 + month * 100 + day,
        format!("{month:02}-{day:02}-{year:04}"),
    ))
}

/// Bounded HTTP response returned by an AppEEARS transport.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct AppeearsHttpResponse {
    pub status: u16,
    pub body: Vec<u8>,
}

impl AppeearsHttpResponse {
    pub fn new(status: u16, body: Vec<u8>) -> Self {
        Self { status, body }
    }
}

/// Earthdata Login credentials. Deliberately not Debug or Clone.
pub struct AppeearsCredentials {
    username: String,
    password: String,
}

impl AppeearsCredentials {
    pub fn new(
        username: impl Into<String>,
        password: impl Into<String>,
    ) -> Result<Self, AppeearsTaskClientError> {
        let username = username.into();
        let password = password.into();
        if username.trim().is_empty() || password.trim().is_empty() {
            return Err(AppeearsTaskClientError::MissingCredentials);
        }
        Ok(Self { username, password })
    }
}

/// Minimal injectable HTTP boundary for AppEEARS authentication and task operations.
pub trait AppeearsHttpTransport: Send + Sync {
    fn login(&self, username: &str, password: &str) -> Result<AppeearsHttpResponse, String>;
    fn post_task(&self, token: &str, body: &str) -> Result<AppeearsHttpResponse, String>;
    fn get_task(&self, token: &str, task_id: &str) -> Result<AppeearsHttpResponse, String>;
    fn get_bundle(&self, token: &str, task_id: &str) -> Result<AppeearsHttpResponse, String>;
    fn download_bundle_file(
        &self,
        token: &str,
        task_id: &str,
        file_id: &str,
    ) -> Result<AppeearsHttpResponse, String>;
}

/// Stable task identifier returned by the AppEEARS task service.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct AppeearsTaskId(String);

impl AppeearsTaskId {
    pub fn as_str(&self) -> &str {
        &self.0
    }

    fn parse(value: &str) -> Result<Self, AppeearsTaskClientError> {
        if value.is_empty()
            || value.len() > 128
            || !value
                .bytes()
                .all(|byte| byte.is_ascii_alphanumeric() || byte == b'-')
        {
            return Err(AppeearsTaskClientError::InvalidTaskResponse);
        }
        Ok(Self(value.to_owned()))
    }
}

/// Normalized AppEEARS task lifecycle state.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum AppeearsTaskStatus {
    Queued,
    Processing,
    Done,
    Failed,
    Other(String),
}

/// One downloadable output listed by an AppEEARS completed task bundle.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct AppeearsBundleFile {
    pub file_id: String,
    pub file_name: String,
}

/// One AppEEARS acquisition with all four downloaded GeoTIFF payloads.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct AppeearsModisSceneEvidenceIds {
    pub reflectance_scene_id: String,
    pub quality_scene_id: String,
}

/// One AppEEARS acquisition with all four downloaded GeoTIFF payloads.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct AppeearsModisDownloadedAcquisition {
    pub date: String,
    pub scene_id: String,
    pub quality_scene_id: String,
    pub red: crate::StacDownloadedAsset,
    pub nir: crate::StacDownloadedAsset,
    pub red_quality: crate::StacDownloadedAsset,
    pub nir_quality: crate::StacDownloadedAsset,
}

/// Failure while resolving and downloading a complete AppEEARS MODIS series.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum AppeearsModisBundleDownloadError {
    InvalidBundle(AppeearsModisSeriesError),
    MissingSceneId(String),
    DuplicateSceneId,
    Download(AppeearsTaskClientError),
}

/// Errors from AppEEARS authentication and task lifecycle operations.
/// Error values never contain usernames, passwords, bearer tokens, or response bodies.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum AppeearsTaskClientError {
    MissingCredentials,
    AuthenticationRejected(u16),
    InvalidTokenResponse,
    TaskSubmissionRejected(u16),
    TaskStatusRejected(u16),
    InvalidTaskResponse,
    InvalidTaskStatusResponse,
    InvalidBundleResponse,
    InvalidBundleFile,
    BundleRejected(u16),
    BundleDownloadRejected(u16),
    ResponseTooLarge,
    Transport,
    TokenCachePoisoned,
}

struct CachedAppeearsToken {
    value: String,
    refresh_at: std::time::Instant,
}

/// Authenticated AppEEARS task client. A token is refreshed with a 1-hour safety
/// margin against the documented ~48-hour session lifetime.
pub struct AppeearsAuthenticatedClient<T> {
    transport: T,
    credentials: AppeearsCredentials,
    token: std::sync::Mutex<Option<CachedAppeearsToken>>,
}

impl<T: AppeearsHttpTransport> AppeearsAuthenticatedClient<T> {
    pub fn new(transport: T, credentials: AppeearsCredentials) -> Self {
        Self {
            transport,
            credentials,
            token: std::sync::Mutex::new(None),
        }
    }

    pub fn submit_area_task(
        &self,
        task_body: &str,
    ) -> Result<AppeearsTaskId, AppeearsTaskClientError> {
        let _: Value = serde_json::from_str(task_body)
            .map_err(|_| AppeearsTaskClientError::InvalidTaskResponse)?;
        let token = self.access_token()?;
        let response = self
            .transport
            .post_task(&token, task_body)
            .map_err(|_| AppeearsTaskClientError::Transport)?;
        if !(200..300).contains(&response.status) {
            return Err(AppeearsTaskClientError::TaskSubmissionRejected(
                response.status,
            ));
        }
        let document: Value = serde_json::from_slice(&response.body)
            .map_err(|_| AppeearsTaskClientError::InvalidTaskResponse)?;
        // AppEEARS returns a one-element JSON array containing the task id.
        // Accept the object form as a compatibility fallback for API gateways.
        let task_id = document
            .as_array()
            .and_then(|items| items.first())
            .and_then(Value::as_str)
            .or_else(|| document.get("task_id").and_then(Value::as_str))
            .ok_or(AppeearsTaskClientError::InvalidTaskResponse)?;
        AppeearsTaskId::parse(task_id)
    }

    pub fn task_status(
        &self,
        task_id: &AppeearsTaskId,
    ) -> Result<AppeearsTaskStatus, AppeearsTaskClientError> {
        let token = self.access_token()?;
        let response = self
            .transport
            .get_task(&token, task_id.as_str())
            .map_err(|_| AppeearsTaskClientError::Transport)?;
        if !(200..300).contains(&response.status) {
            return Err(AppeearsTaskClientError::TaskStatusRejected(response.status));
        }
        let document: Value = serde_json::from_slice(&response.body)
            .map_err(|_| AppeearsTaskClientError::InvalidTaskStatusResponse)?;
        let status = document
            .get("status")
            .and_then(Value::as_str)
            .ok_or(AppeearsTaskClientError::InvalidTaskStatusResponse)?;
        Ok(match status.to_ascii_lowercase().as_str() {
            "queued" | "pending" => AppeearsTaskStatus::Queued,
            "processing" | "running" => AppeearsTaskStatus::Processing,
            "done" => AppeearsTaskStatus::Done,
            "error" | "failed" => AppeearsTaskStatus::Failed,
            _ => AppeearsTaskStatus::Other(status.to_owned()),
        })
    }

    pub fn bundle_files(
        &self,
        task_id: &AppeearsTaskId,
    ) -> Result<Vec<AppeearsBundleFile>, AppeearsTaskClientError> {
        let token = self.access_token()?;
        let response = self
            .transport
            .get_bundle(&token, task_id.as_str())
            .map_err(|_| AppeearsTaskClientError::Transport)?;
        if !(200..300).contains(&response.status) {
            return Err(AppeearsTaskClientError::BundleRejected(response.status));
        }
        let document: Value = serde_json::from_slice(&response.body)
            .map_err(|_| AppeearsTaskClientError::InvalidBundleResponse)?;
        let entries = document
            .get("files")
            .and_then(Value::as_array)
            .ok_or(AppeearsTaskClientError::InvalidBundleResponse)?;
        let mut files = Vec::with_capacity(entries.len());
        for entry in entries {
            let file_id = entry
                .get("file_id")
                .and_then(Value::as_str)
                .ok_or(AppeearsTaskClientError::InvalidBundleResponse)?;
            let file_name = entry
                .get("file_name")
                .and_then(Value::as_str)
                .ok_or(AppeearsTaskClientError::InvalidBundleResponse)?;
            validate_bundle_file_id(file_id)?;
            if file_name.is_empty()
                || file_name.len() > 512
                || file_name.bytes().any(|byte| byte == 0 || byte == 92)
            {
                return Err(AppeearsTaskClientError::InvalidBundleResponse);
            }
            files.push(AppeearsBundleFile {
                file_id: file_id.to_owned(),
                file_name: file_name.to_owned(),
            });
        }
        Ok(files)
    }

    pub fn download_bundle_file(
        &self,
        task_id: &AppeearsTaskId,
        file: &AppeearsBundleFile,
    ) -> Result<Vec<u8>, AppeearsTaskClientError> {
        validate_bundle_file_id(&file.file_id)?;
        let token = self.access_token()?;
        let response = self
            .transport
            .download_bundle_file(&token, task_id.as_str(), &file.file_id)
            .map_err(|_| AppeearsTaskClientError::Transport)?;
        if !(200..300).contains(&response.status) {
            return Err(AppeearsTaskClientError::BundleDownloadRejected(
                response.status,
            ));
        }
        const MAX_BUNDLE_FILE_BYTES: usize = 64 * 1024 * 1024;
        if response.body.len() > MAX_BUNDLE_FILE_BYTES {
            return Err(AppeearsTaskClientError::ResponseTooLarge);
        }
        Ok(response.body)
    }

    /// Resolves the completed bundle into chronological acquisitions and downloads
    /// every GeoTIFF with a bounded response. Scene ids must be supplied from the
    /// caller's independently persisted acquisition evidence, one per date.
    pub fn download_mcd43a4_bundle_series(
        &self,
        task_id: &AppeearsTaskId,
        files: &[AppeearsBundleFile],
        scene_ids_by_date: &std::collections::BTreeMap<String, AppeearsModisSceneEvidenceIds>,
    ) -> Result<Vec<AppeearsModisDownloadedAcquisition>, AppeearsModisBundleDownloadError> {
        use std::collections::BTreeSet;

        let dated_layers = resolve_mcd43a4_bundle_series(files)
            .map_err(AppeearsModisBundleDownloadError::InvalidBundle)?;
        let mut seen_scene_ids = BTreeSet::new();
        let mut seen_quality_scene_ids = BTreeSet::new();
        let mut acquisitions = Vec::with_capacity(dated_layers.len());

        for dated in dated_layers {
            let evidence_ids = scene_ids_by_date
                .get(&dated.date)
                .filter(|ids| {
                    !ids.reflectance_scene_id.trim().is_empty()
                        && !ids.quality_scene_id.trim().is_empty()
                })
                .ok_or_else(|| {
                    AppeearsModisBundleDownloadError::MissingSceneId(dated.date.clone())
                })?;
            let scene_id = evidence_ids.reflectance_scene_id.clone();
            let quality_scene_id = evidence_ids.quality_scene_id.clone();
            if !seen_scene_ids.insert(scene_id.clone())
                || !seen_quality_scene_ids.insert(quality_scene_id.clone())
                || scene_id == quality_scene_id
            {
                return Err(AppeearsModisBundleDownloadError::DuplicateSceneId);
            }

            let download = |file: &AppeearsBundleFile, key: &str| {
                self.download_bundle_file(task_id, file)
                    .map(|bytes| crate::StacDownloadedAsset {
                        scene_id: scene_id.clone(),
                        key: key.to_owned(),
                        media_type: Some("image/tiff; application=geotiff".to_owned()),
                        content_type: None,
                        bytes,
                    })
                    .map_err(AppeearsModisBundleDownloadError::Download)
            };

            acquisitions.push(AppeearsModisDownloadedAcquisition {
                date: dated.date,
                scene_id: scene_id.clone(),
                quality_scene_id,
                red: download(&dated.layers.red, "red")?,
                nir: download(&dated.layers.nir, "nir")?,
                red_quality: download(&dated.layers.red_quality, "red_quality")?,
                nir_quality: download(&dated.layers.nir_quality, "nir_quality")?,
            });
        }
        Ok(acquisitions)
    }

    fn access_token(&self) -> Result<String, AppeearsTaskClientError> {
        let mut cached = self
            .token
            .lock()
            .map_err(|_| AppeearsTaskClientError::TokenCachePoisoned)?;
        if let Some(token) = cached.as_ref() {
            if std::time::Instant::now() < token.refresh_at {
                return Ok(token.value.clone());
            }
        }

        let response = self
            .transport
            .login(&self.credentials.username, &self.credentials.password)
            .map_err(|_| AppeearsTaskClientError::Transport)?;
        if !(200..300).contains(&response.status) {
            return Err(AppeearsTaskClientError::AuthenticationRejected(
                response.status,
            ));
        }
        let document: Value = serde_json::from_slice(&response.body)
            .map_err(|_| AppeearsTaskClientError::InvalidTokenResponse)?;
        let value = document
            .get("token")
            .and_then(Value::as_str)
            .filter(|token| !token.trim().is_empty())
            .ok_or(AppeearsTaskClientError::InvalidTokenResponse)?
            .to_owned();
        *cached = Some(CachedAppeearsToken {
            value: value.clone(),
            refresh_at: std::time::Instant::now() + std::time::Duration::from_secs(47 * 60 * 60),
        });
        Ok(value)
    }
}

fn validate_bundle_file_id(value: &str) -> Result<(), AppeearsTaskClientError> {
    if value.is_empty()
        || value.len() > 128
        || !value
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || byte == b'-')
    {
        return Err(AppeearsTaskClientError::InvalidBundleFile);
    }
    Ok(())
}

fn earthdata_basic_authorization(username: &str, password: &str) -> String {
    use base64::Engine;
    let credentials = format!("{username}:{password}");
    format!(
        "Basic {}",
        base64::engine::general_purpose::STANDARD.encode(credentials.as_bytes())
    )
}

/// Native blocking AppEEARS transport. Invoke it off the UI thread.
#[cfg(not(target_arch = "wasm32"))]
pub struct UreqAppeearsHttpTransport {
    agent: ureq::Agent,
}

#[cfg(not(target_arch = "wasm32"))]
impl Default for UreqAppeearsHttpTransport {
    fn default() -> Self {
        Self {
            agent: ureq::AgentBuilder::new()
                .timeout(std::time::Duration::from_secs(60))
                .build(),
        }
    }
}

#[cfg(not(target_arch = "wasm32"))]
impl UreqAppeearsHttpTransport {
    fn capture(
        result: Result<ureq::Response, ureq::Error>,
    ) -> Result<AppeearsHttpResponse, String> {
        Self::capture_with_limit(result, 8 * 1024 * 1024)
    }

    fn capture_with_limit(
        result: Result<ureq::Response, ureq::Error>,
        max_response_bytes: u64,
    ) -> Result<AppeearsHttpResponse, String> {
        use std::io::Read;
        let response = match result {
            Ok(response) => response,
            Err(ureq::Error::Status(_, response)) => response,
            Err(ureq::Error::Transport(_)) => return Err("transport failure".to_owned()),
        };
        let status = response.status();
        let mut body = Vec::new();
        response
            .into_reader()
            .take(max_response_bytes + 1)
            .read_to_end(&mut body)
            .map_err(|_| "response read failure".to_owned())?;
        if body.len() as u64 > max_response_bytes {
            return Err("response exceeds configured limit".to_owned());
        }
        Ok(AppeearsHttpResponse::new(status, body))
    }
}

#[cfg(not(target_arch = "wasm32"))]
impl AppeearsHttpTransport for UreqAppeearsHttpTransport {
    fn login(&self, username: &str, password: &str) -> Result<AppeearsHttpResponse, String> {
        Self::capture(
            self.agent
                .post("https://appeears.earthdatacloud.nasa.gov/api/login")
                .set(
                    "Authorization",
                    &earthdata_basic_authorization(username, password),
                )
                .set(
                    "Content-Type",
                    "application/x-www-form-urlencoded;charset=UTF-8",
                )
                .send_string("grant_type=client_credentials"),
        )
    }

    fn post_task(&self, token: &str, body: &str) -> Result<AppeearsHttpResponse, String> {
        Self::capture(
            self.agent
                .post("https://appeears.earthdatacloud.nasa.gov/api/task")
                .set("Authorization", &format!("Bearer {token}"))
                .set("Content-Type", "application/json")
                .send_string(body),
        )
    }

    fn get_task(&self, token: &str, task_id: &str) -> Result<AppeearsHttpResponse, String> {
        let url = format!(
            "https://appeears.earthdatacloud.nasa.gov/api/task/{}",
            url::form_urlencoded::byte_serialize(task_id.as_bytes()).collect::<String>()
        );
        Self::capture(
            self.agent
                .get(&url)
                .set("Authorization", &format!("Bearer {token}"))
                .call(),
        )
    }

    fn get_bundle(&self, token: &str, task_id: &str) -> Result<AppeearsHttpResponse, String> {
        let url = format!(
            "https://appeears.earthdatacloud.nasa.gov/api/bundle/{}",
            url::form_urlencoded::byte_serialize(task_id.as_bytes()).collect::<String>()
        );
        Self::capture(
            self.agent
                .get(&url)
                .set("Authorization", &format!("Bearer {token}"))
                .call(),
        )
    }

    fn download_bundle_file(
        &self,
        token: &str,
        task_id: &str,
        file_id: &str,
    ) -> Result<AppeearsHttpResponse, String> {
        validate_bundle_file_id(file_id).map_err(|_| "invalid bundle file id".to_owned())?;
        let url = format!(
            "https://appeears.earthdatacloud.nasa.gov/api/bundle/{}/{}",
            url::form_urlencoded::byte_serialize(task_id.as_bytes()).collect::<String>(),
            file_id
        );
        Self::capture_with_limit(
            self.agent
                .get(&url)
                .set("Authorization", &format!("Bearer {token}"))
                .call(),
            64 * 1024 * 1024,
        )
    }
}

#[cfg(test)]
mod tests {
    use super::{build_mcd43a4_area_task, earthdata_basic_authorization, AppeearsTaskRequestError};

    #[test]
    fn earthdata_basic_auth_encodes_username_and_password_as_rfc7617_credentials() {
        assert_eq!(
            earthdata_basic_authorization("earthdata-user", "p@ss:word"),
            "Basic ZWFydGhkYXRhLXVzZXI6cEBzczp3b3Jk"
        );
    }
    use serde_json::Value;

    #[test]
    fn mcd43a4_area_task_requests_red_nir_and_matching_band_quality_as_geotiff() {
        let request = build_mcd43a4_area_task(
            "cultureops-setif-plot-1",
            "2024-01-01",
            "2024-12-31",
            [-1.9, 35.0, -1.7, 35.2],
        )
        .unwrap();
        let json: Value = serde_json::from_str(&request).unwrap();

        assert_eq!(json["task_type"], "area");
        assert_eq!(json["task_name"], "cultureops-setif-plot-1");
        assert_eq!(json["params"]["dates"][0]["startDate"], "01-01-2024");
        assert_eq!(json["params"]["dates"][0]["endDate"], "12-31-2024");
        assert_eq!(json["params"]["output"]["format"]["type"], "geotiff");
        assert_eq!(json["params"]["output"]["projection"], "geographic");
        let layers = json["params"]["layers"].as_array().unwrap();
        assert_eq!(layers.len(), 4);
        assert!(layers.iter().any(|layer| {
            layer["product"] == "MCD43A4.061" && layer["layer"] == "Nadir_Reflectance_Band1"
        }));
        assert!(layers.iter().any(|layer| {
            layer["product"] == "MCD43A4.061" && layer["layer"] == "Nadir_Reflectance_Band2"
        }));
        assert!(layers.iter().any(|layer| {
            layer["product"] == "MCD43A2.061" && layer["layer"] == "BRDF_Albedo_Band_Quality_Band1"
        }));
        assert!(layers.iter().any(|layer| {
            layer["product"] == "MCD43A2.061" && layer["layer"] == "BRDF_Albedo_Band_Quality_Band2"
        }));
        let ring = json["params"]["geo"]["features"][0]["geometry"]["coordinates"][0]
            .as_array()
            .unwrap();
        assert_eq!(ring.len(), 5);
        assert_eq!(ring[0], ring[4]);
    }

    #[test]
    fn mcd43a4_area_task_rejects_invalid_dates_and_reversed_ranges() {
        assert_eq!(
            build_mcd43a4_area_task(
                "plot-1",
                "2023-02-29",
                "2023-03-01",
                [-1.9, 35.0, -1.7, 35.2]
            ),
            Err(AppeearsTaskRequestError::InvalidDate)
        );
        assert_eq!(
            build_mcd43a4_area_task(
                "plot-1",
                "2024-12-31",
                "2024-01-01",
                [-1.9, 35.0, -1.7, 35.2]
            ),
            Err(AppeearsTaskRequestError::ReversedDateRange)
        );
    }

    #[test]
    fn mcd43a4_area_task_requires_zero_padded_iso_calendar_dates() {
        assert_eq!(
            build_mcd43a4_area_task(
                "plot-1",
                "2024-1-01",
                "2024-01-02",
                [-1.9, 35.0, -1.7, 35.2]
            ),
            Err(AppeearsTaskRequestError::InvalidDate)
        );
        assert_eq!(
            build_mcd43a4_area_task("plot-1", "2024-01-01", "2024-1-2", [-1.9, 35.0, -1.7, 35.2]),
            Err(AppeearsTaskRequestError::InvalidDate)
        );
    }

    #[test]
    fn mcd43a4_area_task_rejects_invalid_bounds_and_task_names() {
        assert_eq!(
            build_mcd43a4_area_task(
                "plot-1",
                "2024-01-01",
                "2024-01-02",
                [-1.9, 35.2, -1.7, 35.0]
            ),
            Err(AppeearsTaskRequestError::InvalidBoundingBox)
        );
        assert_eq!(
            build_mcd43a4_area_task(
                "bad task name",
                "2024-01-01",
                "2024-01-02",
                [-1.9, 35.0, -1.7, 35.2]
            ),
            Err(AppeearsTaskRequestError::InvalidTaskName)
        );
    }
}

#[cfg(test)]
mod client_contract_tests {
    use super::{
        AppeearsAuthenticatedClient, AppeearsCredentials, AppeearsHttpResponse,
        AppeearsHttpTransport, AppeearsTaskClientError, AppeearsTaskStatus,
    };
    use std::sync::{Arc, Mutex};

    #[derive(Clone, Default)]
    struct FakeTransport {
        calls: Arc<Mutex<Vec<String>>>,
    }

    impl AppeearsHttpTransport for FakeTransport {
        fn login(&self, username: &str, password: &str) -> Result<AppeearsHttpResponse, String> {
            self.calls
                .lock()
                .unwrap()
                .push(format!("login:{username}:{password}"));
            Ok(AppeearsHttpResponse::new(
                200,
                br#"{"token":"earthdata-session-token"}"#.to_vec(),
            ))
        }

        fn post_task(&self, token: &str, body: &str) -> Result<AppeearsHttpResponse, String> {
            self.calls
                .lock()
                .unwrap()
                .push(format!("submit:{token}:{body}"));
            Ok(AppeearsHttpResponse::new(202, br#"["task-123"]"#.to_vec()))
        }

        fn get_task(&self, token: &str, task_id: &str) -> Result<AppeearsHttpResponse, String> {
            self.calls
                .lock()
                .unwrap()
                .push(format!("status:{token}:{task_id}"));
            Ok(AppeearsHttpResponse::new(
                200,
                br#"{"task_id":"task-123","status":"done"}"#.to_vec(),
            ))
        }

        fn get_bundle(&self, token: &str, task_id: &str) -> Result<AppeearsHttpResponse, String> {
            self.calls
                .lock()
                .unwrap()
                .push(format!("bundle:{token}:{task_id}"));
            Ok(AppeearsHttpResponse::new(
                200,
                br#"{"files":[{"file_id":"file-1","file_name":"MCD43A4_Band1.tif"},{"file_id":"file-2","file_name":"MCD43A4_Band2.tif"}]}"#.to_vec(),
            ))
        }

        fn download_bundle_file(
            &self,
            token: &str,
            task_id: &str,
            file_id: &str,
        ) -> Result<AppeearsHttpResponse, String> {
            self.calls
                .lock()
                .unwrap()
                .push(format!("download:{token}:{task_id}:{file_id}"));
            Ok(AppeearsHttpResponse::new(
                200,
                b"II*\\0test-geotiff".to_vec(),
            ))
        }
    }

    #[test]
    fn authenticated_client_logs_in_submits_area_task_and_reads_status() {
        let transport = FakeTransport::default();
        let client = AppeearsAuthenticatedClient::new(
            transport.clone(),
            AppeearsCredentials::new("earthdata-user", "earthdata-password").unwrap(),
        );
        let task_body = super::build_mcd43a4_area_task(
            "plot-1",
            "2024-01-01",
            "2024-01-02",
            [-1.9, 35.0, -1.7, 35.2],
        )
        .unwrap();

        let task_id = client.submit_area_task(&task_body).unwrap();
        assert_eq!(task_id.as_str(), "task-123");
        let status = client.task_status(&task_id).unwrap();
        assert_eq!(status, AppeearsTaskStatus::Done);
        let files = client.bundle_files(&task_id).unwrap();
        assert_eq!(files.len(), 2);
        assert_eq!(files[0].file_name, "MCD43A4_Band1.tif");
        let downloaded = client.download_bundle_file(&task_id, &files[0]).unwrap();
        assert_eq!(downloaded, b"II*\\0test-geotiff");

        let calls = transport.calls.lock().unwrap();
        assert_eq!(calls.len(), 5);
        assert!(calls[0].starts_with("login:earthdata-user:earthdata-password"));
        assert!(calls[1].starts_with("submit:earthdata-session-token:"));
        assert!(calls[2].contains("status:earthdata-session-token:task-123"));
        assert!(calls[3].contains("bundle:earthdata-session-token:task-123"));
        assert!(calls[4].contains("download:earthdata-session-token:task-123:file-1"));
    }

    #[test]
    fn authenticated_client_downloads_every_layer_for_each_sorted_acquisition() {
        let transport = FakeTransport::default();
        let client = AppeearsAuthenticatedClient::new(
            transport.clone(),
            AppeearsCredentials::new("earthdata-user", "earthdata-password").unwrap(),
        );
        let task_id = super::AppeearsTaskId::parse("task-123").unwrap();
        let files = vec![
            super::AppeearsBundleFile {
                file_id: "d2-q2".into(),
                file_name: "MCD43A2_BRDF_Albedo_Band_Quality_Band2_doy2024002.tif".into(),
            },
            super::AppeearsBundleFile {
                file_id: "d1-r1".into(),
                file_name: "MCD43A4_Nadir_Reflectance_Band1_doy2024001.tif".into(),
            },
            super::AppeearsBundleFile {
                file_id: "d2-r1".into(),
                file_name: "MCD43A4_Nadir_Reflectance_Band1_doy2024002.tif".into(),
            },
            super::AppeearsBundleFile {
                file_id: "d1-q1".into(),
                file_name: "MCD43A2_BRDF_Albedo_Band_Quality_Band1_doy2024001.tif".into(),
            },
            super::AppeearsBundleFile {
                file_id: "d2-r2".into(),
                file_name: "MCD43A4_Nadir_Reflectance_Band2_doy2024002.tif".into(),
            },
            super::AppeearsBundleFile {
                file_id: "d1-q2".into(),
                file_name: "MCD43A2_BRDF_Albedo_Band_Quality_Band2_doy2024001.tif".into(),
            },
            super::AppeearsBundleFile {
                file_id: "d2-q1".into(),
                file_name: "MCD43A2_BRDF_Albedo_Band_Quality_Band1_doy2024002.tif".into(),
            },
            super::AppeearsBundleFile {
                file_id: "d1-r2".into(),
                file_name: "MCD43A4_Nadir_Reflectance_Band2_doy2024001.tif".into(),
            },
        ];
        let scene_ids = std::collections::BTreeMap::from([
            (
                "2024-01-01".to_owned(),
                super::AppeearsModisSceneEvidenceIds {
                    reflectance_scene_id: "modis-2024-01-01".into(),
                    quality_scene_id: "modis-qa-2024-01-01".into(),
                },
            ),
            (
                "2024-01-02".to_owned(),
                super::AppeearsModisSceneEvidenceIds {
                    reflectance_scene_id: "modis-2024-01-02".into(),
                    quality_scene_id: "modis-qa-2024-01-02".into(),
                },
            ),
        ]);

        let series = client
            .download_mcd43a4_bundle_series(&task_id, &files, &scene_ids)
            .unwrap();

        assert_eq!(series.len(), 2);
        assert_eq!(series[0].date, "2024-01-01");
        assert_eq!(series[1].date, "2024-01-02");
        assert_eq!(series[0].scene_id, "modis-2024-01-01");
        assert_eq!(series[1].scene_id, "modis-2024-01-02");
        assert_eq!(series[0].quality_scene_id, "modis-qa-2024-01-01");
        assert_eq!(series[1].quality_scene_id, "modis-qa-2024-01-02");
        for acquisition in series {
            assert_eq!(acquisition.red.scene_id, acquisition.scene_id);
            assert_eq!(acquisition.nir.scene_id, acquisition.scene_id);
            assert_eq!(acquisition.red_quality.scene_id, acquisition.scene_id);
            assert_eq!(acquisition.nir_quality.scene_id, acquisition.scene_id);
            assert!(!acquisition.red.bytes.is_empty());
            assert!(!acquisition.nir.bytes.is_empty());
            assert!(!acquisition.red_quality.bytes.is_empty());
            assert!(!acquisition.nir_quality.bytes.is_empty());
        }
        let calls = transport.calls.lock().unwrap();
        assert_eq!(
            calls
                .iter()
                .filter(|call| call.starts_with("download:"))
                .count(),
            8
        );
    }

    #[test]
    fn bundle_file_ids_reject_path_injection() {
        let transport = FakeTransport::default();
        let client = AppeearsAuthenticatedClient::new(
            transport,
            AppeearsCredentials::new("earthdata-user", "earthdata-password").unwrap(),
        );
        let task_id = super::AppeearsTaskId::parse("task-123").unwrap();
        let malicious = super::AppeearsBundleFile {
            file_id: "../outside".to_owned(),
            file_name: "safe.tif".to_owned(),
        };
        assert_eq!(
            client.download_bundle_file(&task_id, &malicious),
            Err(AppeearsTaskClientError::InvalidBundleFile)
        );
    }

    #[test]
    fn authentication_errors_do_not_echo_credentials_or_token() {
        #[derive(Clone)]
        struct RejectedLogin;
        impl AppeearsHttpTransport for RejectedLogin {
            fn login(&self, _: &str, _: &str) -> Result<AppeearsHttpResponse, String> {
                Ok(AppeearsHttpResponse::new(401, b"unauthorized".to_vec()))
            }
            fn post_task(&self, _: &str, _: &str) -> Result<AppeearsHttpResponse, String> {
                unreachable!()
            }
            fn get_task(&self, _: &str, _: &str) -> Result<AppeearsHttpResponse, String> {
                unreachable!()
            }
            fn get_bundle(&self, _: &str, _: &str) -> Result<AppeearsHttpResponse, String> {
                unreachable!()
            }
            fn download_bundle_file(
                &self,
                _: &str,
                _: &str,
                _: &str,
            ) -> Result<AppeearsHttpResponse, String> {
                unreachable!()
            }
        }

        let client = AppeearsAuthenticatedClient::new(
            RejectedLogin,
            AppeearsCredentials::new("private-user", "private-password").unwrap(),
        );
        assert_eq!(
            client.submit_area_task("{}"),
            Err(AppeearsTaskClientError::AuthenticationRejected(401))
        );
    }
}

#[cfg(test)]
mod modis_bundle_selection_tests {
    use super::{resolve_mcd43a4_bundle_layers, AppeearsBundleFile, AppeearsModisBundleError};

    fn file(id: &str, name: &str) -> AppeearsBundleFile {
        AppeearsBundleFile {
            file_id: id.into(),
            file_name: name.into(),
        }
    }

    #[test]
    fn selects_the_four_required_layers_independently_of_filename_case_and_order() {
        let files = vec![
            file(
                "q2",
                "MCD43A2.061_BRDF_Albedo_Band_Quality_Band2_20240101.tif",
            ),
            file("r1", "MCD43A4.061_Nadir_Reflectance_Band1_20240101.tif"),
            file(
                "q1",
                "MCD43A2.061_BRDF_Albedo_Band_Quality_Band1_20240101.TIF",
            ),
            file("r2", "MCD43A4.061_Nadir_Reflectance_Band2_20240101.tif"),
        ];
        let layers = resolve_mcd43a4_bundle_layers(&files).unwrap();
        assert_eq!(layers.red.file_id, "r1");
        assert_eq!(layers.nir.file_id, "r2");
        assert_eq!(layers.red_quality.file_id, "q1");
        assert_eq!(layers.nir_quality.file_id, "q2");
    }

    #[test]
    fn rejects_a_bundle_missing_any_required_layer() {
        let files = vec![
            file("r1", "MCD43A4_Nadir_Reflectance_Band1.tif"),
            file("r2", "MCD43A4_Nadir_Reflectance_Band2.tif"),
            file("q1", "MCD43A2_BRDF_Albedo_Band_Quality_Band1.tif"),
        ];
        assert_eq!(
            resolve_mcd43a4_bundle_layers(&files),
            Err(AppeearsModisBundleError::MissingLayer("nir_quality"))
        );
    }

    #[test]
    fn rejects_ambiguous_duplicate_layer_files_instead_of_picking_arbitrarily() {
        let files = vec![
            file("r1", "MCD43A4_Nadir_Reflectance_Band1_a.tif"),
            file("r1b", "MCD43A4_Nadir_Reflectance_Band1_b.tif"),
            file("r2", "MCD43A4_Nadir_Reflectance_Band2.tif"),
            file("q1", "MCD43A2_BRDF_Albedo_Band_Quality_Band1.tif"),
            file("q2", "MCD43A2_BRDF_Albedo_Band_Quality_Band2.tif"),
        ];
        assert_eq!(
            resolve_mcd43a4_bundle_layers(&files),
            Err(AppeearsModisBundleError::AmbiguousLayer("red"))
        );
    }
}

/// Four distinct AppEEARS GeoTIFF outputs required for quality-filtered MCD43A4 NDVI.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct AppeearsModisBundleLayers {
    pub red: AppeearsBundleFile,
    pub nir: AppeearsBundleFile,
    pub red_quality: AppeearsBundleFile,
    pub nir_quality: AppeearsBundleFile,
}

/// A bundle is unusable when a required layer is absent or appears more than once.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum AppeearsModisBundleError {
    MissingLayer(&'static str),
    AmbiguousLayer(&'static str),
}

/// Resolves each science layer by its AppEEARS layer identifier, not bundle order.
/// Matching is case-insensitive because file extensions and service naming may vary.
pub fn resolve_mcd43a4_bundle_layers(
    files: &[AppeearsBundleFile],
) -> Result<AppeearsModisBundleLayers, AppeearsModisBundleError> {
    fn select(
        files: &[AppeearsBundleFile],
        layer_token: &'static str,
        role: &'static str,
    ) -> Result<AppeearsBundleFile, AppeearsModisBundleError> {
        let mut matches = files.iter().filter(|file| {
            file.file_name
                .to_ascii_lowercase()
                .contains(&layer_token.to_ascii_lowercase())
        });
        let selected = matches
            .next()
            .ok_or(AppeearsModisBundleError::MissingLayer(role))?;
        if matches.next().is_some() {
            return Err(AppeearsModisBundleError::AmbiguousLayer(role));
        }
        Ok(selected.clone())
    }

    Ok(AppeearsModisBundleLayers {
        red: select(files, "Nadir_Reflectance_Band1", "red")?,
        nir: select(files, "Nadir_Reflectance_Band2", "nir")?,
        red_quality: select(files, "BRDF_Albedo_Band_Quality_Band1", "red_quality")?,
        nir_quality: select(files, "BRDF_Albedo_Band_Quality_Band2", "nir_quality")?,
    })
}

#[cfg(test)]
mod modis_bundle_series_tests {
    use super::{resolve_mcd43a4_bundle_series, AppeearsBundleFile, AppeearsModisSeriesError};

    fn file(id: &str, name: &str) -> AppeearsBundleFile {
        AppeearsBundleFile {
            file_id: id.into(),
            file_name: name.into(),
        }
    }

    fn daily_files(day: &str, suffix: &str) -> Vec<AppeearsBundleFile> {
        vec![
            file(
                "r1",
                &format!("MCD43A4.061_Nadir_Reflectance_Band1_{day}_{suffix}.tif"),
            ),
            file(
                "r2",
                &format!("MCD43A4.061_Nadir_Reflectance_Band2_{day}_{suffix}.tif"),
            ),
            file(
                "q1",
                &format!("MCD43A2.061_BRDF_Albedo_Band_Quality_Band1_{day}_{suffix}.tif"),
            ),
            file(
                "q2",
                &format!("MCD43A2.061_BRDF_Albedo_Band_Quality_Band2_{day}_{suffix}.tif"),
            ),
        ]
    }

    #[test]
    fn groups_each_four_layer_set_by_doy_and_calendar_filename_dates() {
        let mut files = daily_files("doy2024001", "aid0001");
        files.extend(daily_files("20240102T124530", "aid0001"));

        let series = resolve_mcd43a4_bundle_series(&files).unwrap();

        assert_eq!(series.len(), 2);
        assert_eq!(series[0].date, "2024-01-01");
        assert_eq!(series[1].date, "2024-01-02");
        assert_eq!(series[0].layers.red.file_id, "r1");
        assert_eq!(series[0].layers.nir.file_id, "r2");
        assert_eq!(series[0].layers.red_quality.file_id, "q1");
        assert_eq!(series[0].layers.nir_quality.file_id, "q2");
    }

    #[test]
    fn reports_a_missing_layer_for_its_specific_date_without_hiding_other_dates() {
        let mut files = daily_files("doy2024001", "aid0001");
        let mut incomplete = daily_files("doy2024002", "aid0001");
        incomplete.retain(|item| !item.file_name.contains("Nadir_Reflectance_Band2"));
        files.extend(incomplete);

        assert_eq!(
            resolve_mcd43a4_bundle_series(&files),
            Err(AppeearsModisSeriesError::MissingLayerForDate(
                "2024-01-02".into(),
                "nir"
            ))
        );
    }

    #[test]
    fn rejects_duplicate_layer_for_one_date_as_ambiguous() {
        let mut files = daily_files("doy2024001", "aid0001");
        files.push(file(
            "r1-duplicate",
            "MCD43A4.061_Nadir_Reflectance_Band1_doy2024001_aid0001_copy.tif",
        ));

        assert_eq!(
            resolve_mcd43a4_bundle_series(&files),
            Err(AppeearsModisSeriesError::AmbiguousLayerForDate(
                "2024-01-01".into(),
                "red"
            ))
        );
    }

    #[test]
    fn rejects_invalid_doy_instead_of_normalizing_to_another_year() {
        let files = daily_files("doy2023366", "aid0001");
        assert_eq!(
            resolve_mcd43a4_bundle_series(&files),
            Err(AppeearsModisSeriesError::InvalidAcquisitionDate)
        );
    }
}

/// One complete four-layer MODIS acquisition in an AppEEARS time series.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct AppeearsModisDatedLayers {
    /// ISO calendar date (YYYY-MM-DD) represented by the AppEEARS filename.
    pub date: String,
    pub layers: AppeearsModisBundleLayers,
}

/// Errors while grouping a multi-date AppEEARS bundle into complete acquisitions.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum AppeearsModisSeriesError {
    EmptySeries,
    MissingAcquisitionDate,
    InvalidAcquisitionDate,
    MissingLayerForDate(String, &'static str),
    AmbiguousLayerForDate(String, &'static str),
}

/// Groups AppEEARS outputs by their acquisition date, then resolves all four
/// required MCD43A4/MCD43A2 layers independently for each date.
///
/// Supported filename date markers:
/// - default AppEEARS form: `doyYYYYDDD` (optional time suffix ignored);
/// - calendar form: `YYYYMMDD` or `YYYYMMDDTHHMMSS`.
///
/// Results are returned in ascending ISO date order. Non-target bundle files
/// (metadata, CSV summaries, etc.) are ignored.
pub fn resolve_mcd43a4_bundle_series(
    files: &[AppeearsBundleFile],
) -> Result<Vec<AppeearsModisDatedLayers>, AppeearsModisSeriesError> {
    use std::collections::BTreeMap;

    const LAYERS: [(&str, &str); 4] = [
        ("Nadir_Reflectance_Band1", "red"),
        ("Nadir_Reflectance_Band2", "nir"),
        ("BRDF_Albedo_Band_Quality_Band1", "red_quality"),
        ("BRDF_Albedo_Band_Quality_Band2", "nir_quality"),
    ];

    let mut by_date: BTreeMap<String, Vec<AppeearsBundleFile>> = BTreeMap::new();
    for file in files {
        let lower = file.file_name.to_ascii_lowercase();
        if !LAYERS
            .iter()
            .any(|(token, _)| lower.contains(&token.to_ascii_lowercase()))
        {
            continue;
        }
        let date = parse_appeears_filename_date(&file.file_name)?;
        by_date.entry(date).or_default().push(file.clone());
    }

    if by_date.is_empty() {
        return Err(AppeearsModisSeriesError::EmptySeries);
    }

    let mut series = Vec::with_capacity(by_date.len());
    for (date, date_files) in by_date {
        fn select(
            files: &[AppeearsBundleFile],
            token: &str,
            date: &str,
            role: &'static str,
        ) -> Result<AppeearsBundleFile, AppeearsModisSeriesError> {
            let mut matches = files.iter().filter(|file| {
                file.file_name
                    .to_ascii_lowercase()
                    .contains(&token.to_ascii_lowercase())
            });
            let selected = matches.next().ok_or_else(|| {
                AppeearsModisSeriesError::MissingLayerForDate(date.to_owned(), role)
            })?;
            if matches.next().is_some() {
                return Err(AppeearsModisSeriesError::AmbiguousLayerForDate(
                    date.to_owned(),
                    role,
                ));
            }
            Ok(selected.clone())
        }

        series.push(AppeearsModisDatedLayers {
            date: date.clone(),
            layers: AppeearsModisBundleLayers {
                red: select(&date_files, LAYERS[0].0, &date, "red")?,
                nir: select(&date_files, LAYERS[1].0, &date, "nir")?,
                red_quality: select(&date_files, LAYERS[2].0, &date, "red_quality")?,
                nir_quality: select(&date_files, LAYERS[3].0, &date, "nir_quality")?,
            },
        });
    }
    Ok(series)
}

fn parse_appeears_filename_date(file_name: &str) -> Result<String, AppeearsModisSeriesError> {
    let lower = file_name.to_ascii_lowercase();
    if let Some(index) = lower.find("doy") {
        let digits: String = lower[index + 3..]
            .chars()
            .take_while(|character| character.is_ascii_digit())
            .collect();
        if digits.len() < 7 {
            return Err(AppeearsModisSeriesError::InvalidAcquisitionDate);
        }
        let year = digits[..4]
            .parse::<u32>()
            .map_err(|_| AppeearsModisSeriesError::InvalidAcquisitionDate)?;
        let day = digits[4..7]
            .parse::<u32>()
            .map_err(|_| AppeearsModisSeriesError::InvalidAcquisitionDate)?;
        return ordinal_date_to_iso(year, day)
            .ok_or(AppeearsModisSeriesError::InvalidAcquisitionDate);
    }

    for token in file_name.split(|character: char| !character.is_ascii_alphanumeric()) {
        let date_part = token.split('T').next().unwrap_or(token);
        if date_part.len() == 8 && date_part.bytes().all(|byte| byte.is_ascii_digit()) {
            let year = date_part[..4]
                .parse::<u32>()
                .map_err(|_| AppeearsModisSeriesError::InvalidAcquisitionDate)?;
            let month = date_part[4..6]
                .parse::<u32>()
                .map_err(|_| AppeearsModisSeriesError::InvalidAcquisitionDate)?;
            let day = date_part[6..8]
                .parse::<u32>()
                .map_err(|_| AppeearsModisSeriesError::InvalidAcquisitionDate)?;
            if valid_calendar_date(year, month, day) {
                return Ok(format!("{year:04}-{month:02}-{day:02}"));
            }
            return Err(AppeearsModisSeriesError::InvalidAcquisitionDate);
        }
    }
    Err(AppeearsModisSeriesError::MissingAcquisitionDate)
}

fn ordinal_date_to_iso(year: u32, ordinal: u32) -> Option<String> {
    if !(1..=9999).contains(&year) {
        return None;
    }
    let leap = is_leap_year(year);
    let max_day = if leap { 366 } else { 365 };
    if ordinal == 0 || ordinal > max_day {
        return None;
    }
    let mut remaining = ordinal;
    let mut month = 1_u32;
    while month <= 12 {
        let days = days_in_month(year, month)?;
        if remaining <= days {
            return Some(format!("{year:04}-{month:02}-{remaining:02}"));
        }
        remaining -= days;
        month += 1;
    }
    None
}

fn valid_calendar_date(year: u32, month: u32, day: u32) -> bool {
    (1..=9999).contains(&year)
        && days_in_month(year, month).is_some_and(|days| (1..=days).contains(&day))
}

fn days_in_month(year: u32, month: u32) -> Option<u32> {
    Some(match month {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 if is_leap_year(year) => 29,
        2 => 28,
        _ => return None,
    })
}

fn is_leap_year(year: u32) -> bool {
    year.is_multiple_of(4) && (!year.is_multiple_of(100) || year.is_multiple_of(400))
}
