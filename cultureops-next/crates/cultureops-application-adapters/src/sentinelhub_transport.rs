//! Native OAuth2 + Process API transport for Copernicus Data Space Sentinel Hub.

use crate::{
    build_sentinelhub_ndvi_process_body, inspect_sentinelhub_ndvi_geotiff,
    SentinelHubNdviGeoTiffMetadata, SentinelHubNdviRequest,
};
use serde_json::Value;
use std::io::Read;
use std::sync::Mutex;
use std::time::{Duration, Instant};

const TOKEN_URL: &str =
    "https://identity.dataspace.copernicus.eu/auth/realms/CDSE/protocol/openid-connect/token";
const PROCESS_URL: &str = "https://sh.dataspace.copernicus.eu/process/v1";
const MAX_TOKEN_RESPONSE_BYTES: u64 = 1024 * 1024;
const MAX_GEOTIFF_RESPONSE_BYTES: u64 = 64 * 1024 * 1024;

/// OAuth client credentials. Values are intentionally neither Debug nor Clone.
pub struct SentinelHubCredentials {
    client_id: String,
    client_secret: String,
}

impl SentinelHubCredentials {
    pub fn new(
        client_id: impl Into<String>,
        client_secret: impl Into<String>,
    ) -> Result<Self, SentinelHubOAuthError> {
        let client_id = client_id.into();
        let client_secret = client_secret.into();
        if client_id.trim().is_empty() || client_secret.trim().is_empty() {
            return Err(SentinelHubOAuthError::MissingCredentials);
        }
        Ok(Self {
            client_id,
            client_secret,
        })
    }
}

/// Authentication or provider transport failures. Never contains credentials or tokens.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum SentinelHubOAuthError {
    MissingCredentials,
    InvalidTokenResponse,
    InvalidGeoTiffResponse,
    InvalidGeoTiff(crate::SentinelHubGeoTiffError),
    TokenRequestFailed(u16),
    ProcessRequestFailed(u16),
    ResponseTooLarge,
    Transport,
    InvalidRequest(crate::SentinelHubRequestError),
    TokenCachePoisoned,
}

impl From<crate::SentinelHubRequestError> for SentinelHubOAuthError {
    fn from(error: crate::SentinelHubRequestError) -> Self {
        Self::InvalidRequest(error)
    }
}

/// Process result containing the provider-produced GeoTIFF bytes.
pub struct SentinelHubGeoTiffResponse {
    pub bytes: Vec<u8>,
    pub metadata: SentinelHubNdviGeoTiffMetadata,
}

/// Cached bearer token with a safety margin before expiry.
struct CachedToken {
    value: String,
    refresh_at: Instant,
}

/// Blocking native client. Run it away from UI threads.
pub struct SentinelHubNativeClient {
    agent: ureq::Agent,
    credentials: SentinelHubCredentials,
    token: Mutex<Option<CachedToken>>,
}

impl SentinelHubNativeClient {
    pub fn new(credentials: SentinelHubCredentials) -> Self {
        Self {
            agent: ureq::AgentBuilder::new()
                .timeout(Duration::from_secs(60))
                .build(),
            credentials,
            token: Mutex::new(None),
        }
    }

    /// Fetches an AOI NDVI GeoTIFF, reusing the OAuth token until shortly before expiry.
    pub fn fetch_ndvi_geotiff(
        &self,
        request: &SentinelHubNdviRequest,
    ) -> Result<SentinelHubGeoTiffResponse, SentinelHubOAuthError> {
        let body = build_sentinelhub_ndvi_process_body(request)?;
        let token = self.access_token()?;
        let response = self
            .agent
            .post(PROCESS_URL)
            .set("Authorization", &format!("Bearer {token}"))
            .set("Content-Type", "application/json")
            .set("Accept", "image/tiff")
            .send_string(&body)
            .map_err(|error| match error {
                ureq::Error::Status(code, _) => SentinelHubOAuthError::ProcessRequestFailed(code),
                ureq::Error::Transport(_) => SentinelHubOAuthError::Transport,
            })?;

        let mut bytes = Vec::new();
        response
            .into_reader()
            .take(MAX_GEOTIFF_RESPONSE_BYTES + 1)
            .read_to_end(&mut bytes)
            .map_err(|_| SentinelHubOAuthError::Transport)?;
        if bytes.len() as u64 > MAX_GEOTIFF_RESPONSE_BYTES {
            return Err(SentinelHubOAuthError::ResponseTooLarge);
        }
        if !has_tiff_signature(&bytes) {
            return Err(SentinelHubOAuthError::InvalidGeoTiffResponse);
        }
        let metadata = inspect_sentinelhub_ndvi_geotiff(&bytes)
            .map_err(SentinelHubOAuthError::InvalidGeoTiff)?;
        Ok(SentinelHubGeoTiffResponse { bytes, metadata })
    }

    fn access_token(&self) -> Result<String, SentinelHubOAuthError> {
        let mut cached = self
            .token
            .lock()
            .map_err(|_| SentinelHubOAuthError::TokenCachePoisoned)?;
        if let Some(token) = cached.as_ref() {
            if Instant::now() < token.refresh_at {
                return Ok(token.value.clone());
            }
        }

        let form = build_sentinelhub_oauth_form(
            &self.credentials.client_id,
            &self.credentials.client_secret,
        )?;
        let response = self
            .agent
            .post(TOKEN_URL)
            .set("Content-Type", "application/x-www-form-urlencoded")
            .send_string(&form)
            .map_err(|error| match error {
                ureq::Error::Status(code, _) => SentinelHubOAuthError::TokenRequestFailed(code),
                ureq::Error::Transport(_) => SentinelHubOAuthError::Transport,
            })?;

        let mut raw = Vec::new();
        response
            .into_reader()
            .take(MAX_TOKEN_RESPONSE_BYTES + 1)
            .read_to_end(&mut raw)
            .map_err(|_| SentinelHubOAuthError::Transport)?;
        if raw.len() as u64 > MAX_TOKEN_RESPONSE_BYTES {
            return Err(SentinelHubOAuthError::ResponseTooLarge);
        }
        let value: Value = serde_json::from_slice(&raw)
            .map_err(|_| SentinelHubOAuthError::InvalidTokenResponse)?;
        let access_token = value
            .get("access_token")
            .and_then(Value::as_str)
            .filter(|token| !token.trim().is_empty())
            .ok_or(SentinelHubOAuthError::InvalidTokenResponse)?;
        let expires_in = value
            .get("expires_in")
            .and_then(Value::as_u64)
            .ok_or(SentinelHubOAuthError::InvalidTokenResponse)?;
        if expires_in <= 30 {
            return Err(SentinelHubOAuthError::InvalidTokenResponse);
        }
        let refresh_at = Instant::now() + Duration::from_secs(expires_in - 30);
        let access_token = access_token.to_owned();
        *cached = Some(CachedToken {
            value: access_token.clone(),
            refresh_at,
        });
        Ok(access_token)
    }
}

fn has_tiff_signature(bytes: &[u8]) -> bool {
    matches!(
        bytes,
        [b'I', b'I', 42, 0, ..]
            | [b'M', b'M', 0, 42, ..]
            | [b'I', b'I', 43, 0, 8, 0, 0, 0, ..]
            | [b'M', b'M', 0, 43, 0, 8, 0, 0, 0, ..]
    )
}

/// Creates an RFC 3986 form body without exposing the credentials in errors.
fn build_sentinelhub_oauth_form(
    client_id: &str,
    client_secret: &str,
) -> Result<String, SentinelHubOAuthError> {
    if client_id.trim().is_empty() || client_secret.trim().is_empty() {
        return Err(SentinelHubOAuthError::MissingCredentials);
    }
    Ok(url::form_urlencoded::Serializer::new(String::new())
        .append_pair("grant_type", "client_credentials")
        .append_pair("client_id", client_id)
        .append_pair("client_secret", client_secret)
        .finish())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn oauth_form_encodes_credentials_and_uses_client_credentials_grant() {
        let form = build_sentinelhub_oauth_form("client id", "s+e&cret").unwrap();
        let fields: std::collections::HashMap<_, _> = url::form_urlencoded::parse(form.as_bytes())
            .into_owned()
            .collect();
        assert_eq!(
            fields.get("grant_type").map(String::as_str),
            Some("client_credentials")
        );
        assert_eq!(
            fields.get("client_id").map(String::as_str),
            Some("client id")
        );
        assert_eq!(
            fields.get("client_secret").map(String::as_str),
            Some("s+e&cret")
        );
    }

    #[test]
    fn rejects_empty_oauth_credentials_without_echoing_them() {
        assert_eq!(
            build_sentinelhub_oauth_form("", "secret"),
            Err(SentinelHubOAuthError::MissingCredentials)
        );
        assert_eq!(
            build_sentinelhub_oauth_form("client", ""),
            Err(SentinelHubOAuthError::MissingCredentials)
        );
    }

    #[test]
    fn accepts_classic_and_bigtiff_signatures_only() {
        assert!(has_tiff_signature(b"II*\0payload"));
        assert!(has_tiff_signature(b"MM\0*payload"));
        assert!(has_tiff_signature(b"II+\0\x08\0\0\0payload"));
        assert!(has_tiff_signature(b"MM\0+\0\x08\0\0\0payload"));
        assert!(!has_tiff_signature(b"{\"error\":\"not a tiff\"}"));
        assert!(!has_tiff_signature(b""));
    }

    #[test]
    fn credentials_constructor_rejects_whitespace_only_values() {
        assert!(matches!(
            SentinelHubCredentials::new(" ", "secret"),
            Err(SentinelHubOAuthError::MissingCredentials)
        ));
        assert!(matches!(
            SentinelHubCredentials::new("client", " "),
            Err(SentinelHubOAuthError::MissingCredentials)
        ));
    }
}
