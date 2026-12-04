//! Validated server capability metadata for synchronization negotiation.
//!
//! This module contains pure domain validation only. Fetching, caching and
//! authenticating the capability document belong to platform adapters.

use std::collections::HashSet;

/// Version of the capability-document schema understood by this core.
pub const SYNC_CAPABILITY_DOCUMENT_VERSION: u16 = 1;

/// One payload kind and the exact schema versions the server accepts.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct SyncPayloadSchemaCapability {
    payload_kind: String,
    supported_versions: Vec<u16>,
}

impl SyncPayloadSchemaCapability {
    pub fn new(
        payload_kind: impl Into<String>,
        supported_versions: Vec<u16>,
    ) -> Result<Self, SyncCapabilityValidationError> {
        let payload_kind = payload_kind.into();
        if payload_kind.trim().is_empty()
            || supported_versions.is_empty()
            || supported_versions.iter().any(|version| *version == 0)
        {
            return Err(SyncCapabilityValidationError::InvalidPayloadSchema);
        }
        let mut seen = HashSet::with_capacity(supported_versions.len());
        if supported_versions
            .iter()
            .any(|version| !seen.insert(*version))
        {
            return Err(SyncCapabilityValidationError::InvalidPayloadSchema);
        }
        Ok(Self {
            payload_kind,
            supported_versions,
        })
    }

    pub fn payload_kind(&self) -> &str {
        &self.payload_kind
    }

    pub fn supported_versions(&self) -> &[u16] {
        &self.supported_versions
    }

    pub fn supports(&self, version: u16) -> bool {
        self.supported_versions.contains(&version)
    }
}

/// Exact digest algorithm and canonicalization pair.
#[derive(Clone, Debug, Eq, Hash, PartialEq)]
pub struct SyncDigestCapability {
    algorithm: String,
    canonicalization: String,
}

impl SyncDigestCapability {
    pub fn new(
        algorithm: impl Into<String>,
        canonicalization: impl Into<String>,
    ) -> Result<Self, SyncCapabilityValidationError> {
        let algorithm = algorithm.into();
        let canonicalization = canonicalization.into();
        if algorithm.trim().is_empty() || canonicalization.trim().is_empty() {
            return Err(SyncCapabilityValidationError::InvalidDigestCapability);
        }
        Ok(Self {
            algorithm,
            canonicalization,
        })
    }

    pub fn algorithm(&self) -> &str {
        &self.algorithm
    }

    pub fn canonicalization(&self) -> &str {
        &self.canonicalization
    }
}

/// Validated capability document supplied by a synchronization server.
///
/// This value is metadata, not proof of identity, authorization, or reserved
/// server capacity. Adapters must still authenticate and authorize every
/// operation independently.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct SyncCapabilityDocument {
    document_version: u16,
    supported_protocol_versions: Vec<u16>,
    payload_schemas: Vec<SyncPayloadSchemaCapability>,
    batch_supported: bool,
    max_batch_operations: usize,
    max_batch_encoded_bytes: usize,
    max_operation_payload_bytes: usize,
    digest_capabilities: Vec<SyncDigestCapability>,
    response_features: Vec<String>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum SyncCapabilityValidationError {
    InvalidDocumentVersion,
    UnsupportedDocumentVersion,
    MissingProtocolVersions,
    InvalidProtocolVersion,
    DuplicateProtocolVersion,
    MissingPayloadSchemas,
    InvalidPayloadSchema,
    DuplicatePayloadKind,
    InvalidBatchLimits,
    MissingDigestCapabilities,
    InvalidDigestCapability,
    DuplicateDigestCapability,
    MissingResponseFeatures,
    InvalidResponseFeature,
    DuplicateResponseFeature,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum SyncCapabilityNegotiationError {
    NoCommonProtocolVersion,
}

impl SyncCapabilityDocument {
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        document_version: u16,
        supported_protocol_versions: Vec<u16>,
        payload_schemas: Vec<SyncPayloadSchemaCapability>,
        batch_supported: bool,
        max_batch_operations: usize,
        max_batch_encoded_bytes: usize,
        max_operation_payload_bytes: usize,
        digest_capabilities: Vec<SyncDigestCapability>,
        response_features: Vec<String>,
    ) -> Result<Self, SyncCapabilityValidationError> {
        if document_version == 0 {
            return Err(SyncCapabilityValidationError::InvalidDocumentVersion);
        }
        if document_version != SYNC_CAPABILITY_DOCUMENT_VERSION {
            return Err(SyncCapabilityValidationError::UnsupportedDocumentVersion);
        }
        if supported_protocol_versions.is_empty() {
            return Err(SyncCapabilityValidationError::MissingProtocolVersions);
        }
        if supported_protocol_versions
            .iter()
            .any(|version| *version == 0)
        {
            return Err(SyncCapabilityValidationError::InvalidProtocolVersion);
        }
        let mut protocol_versions = HashSet::with_capacity(supported_protocol_versions.len());
        if supported_protocol_versions
            .iter()
            .any(|version| !protocol_versions.insert(*version))
        {
            return Err(SyncCapabilityValidationError::DuplicateProtocolVersion);
        }

        if payload_schemas.is_empty() {
            return Err(SyncCapabilityValidationError::MissingPayloadSchemas);
        }
        let mut payload_kinds = HashSet::with_capacity(payload_schemas.len());
        if payload_schemas
            .iter()
            .any(|schema| !payload_kinds.insert(schema.payload_kind()))
        {
            return Err(SyncCapabilityValidationError::DuplicatePayloadKind);
        }

        if max_batch_operations == 0
            || max_batch_encoded_bytes == 0
            || max_operation_payload_bytes == 0
            || max_operation_payload_bytes > max_batch_encoded_bytes
            || (!batch_supported && max_batch_operations != 1)
        {
            return Err(SyncCapabilityValidationError::InvalidBatchLimits);
        }

        if digest_capabilities.is_empty() {
            return Err(SyncCapabilityValidationError::MissingDigestCapabilities);
        }
        let mut digest_pairs = HashSet::with_capacity(digest_capabilities.len());
        if digest_capabilities
            .iter()
            .any(|capability| !digest_pairs.insert(capability))
        {
            return Err(SyncCapabilityValidationError::DuplicateDigestCapability);
        }

        if response_features.is_empty() {
            return Err(SyncCapabilityValidationError::MissingResponseFeatures);
        }
        let mut features = HashSet::with_capacity(response_features.len());
        for feature in &response_features {
            if feature.trim().is_empty() {
                return Err(SyncCapabilityValidationError::InvalidResponseFeature);
            }
            if !features.insert(feature.as_str()) {
                return Err(SyncCapabilityValidationError::DuplicateResponseFeature);
            }
        }

        Ok(Self {
            document_version,
            supported_protocol_versions,
            payload_schemas,
            batch_supported,
            max_batch_operations,
            max_batch_encoded_bytes,
            max_operation_payload_bytes,
            digest_capabilities,
            response_features,
        })
    }

    pub fn document_version(&self) -> u16 {
        self.document_version
    }

    pub fn supported_protocol_versions(&self) -> &[u16] {
        &self.supported_protocol_versions
    }

    /// Selects the highest exact version shared by server and client.
    ///
    /// Versions are identifiers, not ranges: no intermediate version is
    /// inferred. Unknown server versions remain harmless until a client
    /// explicitly includes the same identifier in its supported set.
    pub fn negotiate_protocol(
        &self,
        client_supported_versions: &[u16],
    ) -> Result<u16, SyncCapabilityNegotiationError> {
        self.supported_protocol_versions
            .iter()
            .filter(|server_version| client_supported_versions.contains(server_version))
            .copied()
            .max()
            .ok_or(SyncCapabilityNegotiationError::NoCommonProtocolVersion)
    }

    pub fn supports_payload_schema(&self, payload_kind: &str, version: u16) -> bool {
        self.payload_schemas
            .iter()
            .any(|schema| schema.payload_kind() == payload_kind && schema.supports(version))
    }

    pub fn payload_schemas(&self) -> &[SyncPayloadSchemaCapability] {
        &self.payload_schemas
    }

    pub fn supports_digest(&self, digest: &SyncDigestCapability) -> bool {
        self.digest_capabilities.contains(digest)
    }

    pub fn digest_capabilities(&self) -> &[SyncDigestCapability] {
        &self.digest_capabilities
    }

    pub fn batch_supported(&self) -> bool {
        self.batch_supported
    }

    pub fn max_batch_operations(&self) -> usize {
        self.max_batch_operations
    }

    pub fn max_batch_encoded_bytes(&self) -> usize {
        self.max_batch_encoded_bytes
    }

    pub fn max_operation_payload_bytes(&self) -> usize {
        self.max_operation_payload_bytes
    }

    pub fn supports_response_feature(&self, feature: &str) -> bool {
        self.response_features
            .iter()
            .any(|supported| supported == feature)
    }

    pub fn response_features(&self) -> &[String] {
        &self.response_features
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn schema(kind: &str, versions: &[u16]) -> SyncPayloadSchemaCapability {
        SyncPayloadSchemaCapability::new(kind, versions.to_vec()).unwrap()
    }

    fn digest(algorithm: &str, canonicalization: &str) -> SyncDigestCapability {
        SyncDigestCapability::new(algorithm, canonicalization).unwrap()
    }

    fn document() -> SyncCapabilityDocument {
        SyncCapabilityDocument::new(
            1,
            vec![1, 3, 2],
            vec![schema("measurement", &[1, 2]), schema("production", &[1])],
            true,
            25,
            262_144,
            65_536,
            vec![digest("sha-256", "cultureops-canonical-json-v1")],
            vec!["per-item-results".into(), "not-processed-marker".into()],
        )
        .unwrap()
    }

    #[test]
    fn rejects_unknown_capability_document_version() {
        assert_eq!(
            SyncCapabilityDocument::new(
                2,
                vec![1],
                vec![schema("measurement", &[1])],
                false,
                1,
                1024,
                512,
                vec![digest("sha-256", "canonical-v1")],
                vec!["per-item-results".into()]
            ),
            Err(SyncCapabilityValidationError::UnsupportedDocumentVersion)
        );
    }

    #[test]
    fn rejects_empty_or_duplicate_protocol_versions() {
        assert_eq!(
            SyncCapabilityDocument::new(
                1,
                vec![],
                vec![schema("measurement", &[1])],
                false,
                1,
                1024,
                512,
                vec![digest("sha-256", "canonical-v1")],
                vec!["per-item-results".into()]
            ),
            Err(SyncCapabilityValidationError::MissingProtocolVersions)
        );
        assert_eq!(
            SyncCapabilityDocument::new(
                1,
                vec![1, 1],
                vec![schema("measurement", &[1])],
                false,
                1,
                1024,
                512,
                vec![digest("sha-256", "canonical-v1")],
                vec!["per-item-results".into()]
            ),
            Err(SyncCapabilityValidationError::DuplicateProtocolVersion)
        );
        assert_eq!(
            SyncCapabilityDocument::new(
                1,
                vec![0],
                vec![schema("measurement", &[1])],
                false,
                1,
                1024,
                512,
                vec![digest("sha-256", "canonical-v1")],
                vec!["per-item-results".into()]
            ),
            Err(SyncCapabilityValidationError::InvalidProtocolVersion)
        );
    }

    #[test]
    fn rejects_zero_limits_and_inconsistent_single_operation_mode() {
        let args = vec![schema("measurement", &[1])];
        let digests = vec![digest("sha-256", "canonical-v1")];
        assert_eq!(
            SyncCapabilityDocument::new(
                1,
                vec![1],
                args.clone(),
                false,
                0,
                1024,
                512,
                digests.clone(),
                vec!["per-item-results".into()]
            ),
            Err(SyncCapabilityValidationError::InvalidBatchLimits)
        );
        assert_eq!(
            SyncCapabilityDocument::new(
                1,
                vec![1],
                args,
                false,
                2,
                1024,
                512,
                digests,
                vec!["per-item-results".into()]
            ),
            Err(SyncCapabilityValidationError::InvalidBatchLimits)
        );
    }

    #[test]
    fn selects_highest_exact_protocol_version_shared_with_client() {
        let selected = document().negotiate_protocol(&[1, 3]).unwrap();
        assert_eq!(selected, 3);
    }

    #[test]
    fn fails_negotiation_when_no_exact_protocol_version_is_shared() {
        assert_eq!(
            document().negotiate_protocol(&[99]),
            Err(SyncCapabilityNegotiationError::NoCommonProtocolVersion)
        );
    }

    #[test]
    fn payload_schema_support_is_exact_and_kind_scoped() {
        let capabilities = document();
        assert!(capabilities.supports_payload_schema("measurement", 2));
        assert!(!capabilities.supports_payload_schema("measurement", 3));
        assert!(!capabilities.supports_payload_schema("production", 2));
        assert!(!capabilities.supports_payload_schema("unknown", 1));
    }

    #[test]
    fn digest_support_requires_exact_algorithm_and_canonicalization_pair() {
        let capabilities = document();
        assert!(capabilities.supports_digest(&digest("sha-256", "cultureops-canonical-json-v1")));
        assert!(!capabilities.supports_digest(&digest("sha-256", "other-canonicalization")));
        assert!(!capabilities.supports_digest(&digest("sha-512", "cultureops-canonical-json-v1")));
    }

    #[test]
    fn exposes_only_validated_batch_limits_and_feature_identifiers() {
        let capabilities = document();
        assert!(capabilities.batch_supported());
        assert_eq!(capabilities.max_batch_operations(), 25);
        assert_eq!(capabilities.max_batch_encoded_bytes(), 262_144);
        assert_eq!(capabilities.max_operation_payload_bytes(), 65_536);
        assert!(capabilities.supports_response_feature("per-item-results"));
        assert!(!capabilities.supports_response_feature("future-feature"));
    }

    #[test]
    fn rejects_invalid_payload_schema_and_digest_identifiers() {
        assert_eq!(
            SyncPayloadSchemaCapability::new("measurement", vec![0]),
            Err(SyncCapabilityValidationError::InvalidPayloadSchema)
        );
        assert_eq!(
            SyncPayloadSchemaCapability::new("measurement", vec![1, 1]),
            Err(SyncCapabilityValidationError::InvalidPayloadSchema)
        );
        assert_eq!(
            SyncPayloadSchemaCapability::new("   ", vec![1]),
            Err(SyncCapabilityValidationError::InvalidPayloadSchema)
        );
        assert_eq!(
            SyncDigestCapability::new("", "canonical-v1"),
            Err(SyncCapabilityValidationError::InvalidDigestCapability)
        );
    }

    #[test]
    fn operation_payload_limit_cannot_exceed_complete_batch_limit() {
        assert_eq!(
            SyncCapabilityDocument::new(
                1,
                vec![1],
                vec![schema("measurement", &[1])],
                true,
                2,
                1024,
                2048,
                vec![digest("sha-256", "canonical-v1")],
                vec!["per-item-results".into()],
            ),
            Err(SyncCapabilityValidationError::InvalidBatchLimits)
        );
    }

    #[test]
    fn rejects_duplicate_payload_kinds_digest_pairs_and_features() {
        assert_eq!(
            SyncCapabilityDocument::new(
                1,
                vec![1],
                vec![schema("measurement", &[1]), schema("measurement", &[2])],
                false,
                1,
                1024,
                512,
                vec![digest("sha-256", "canonical-v1")],
                vec!["per-item-results".into()]
            ),
            Err(SyncCapabilityValidationError::DuplicatePayloadKind)
        );
        assert_eq!(
            SyncCapabilityDocument::new(
                1,
                vec![1],
                vec![schema("measurement", &[1])],
                false,
                1,
                1024,
                512,
                vec![
                    digest("sha-256", "canonical-v1"),
                    digest("sha-256", "canonical-v1")
                ],
                vec!["per-item-results".into()]
            ),
            Err(SyncCapabilityValidationError::DuplicateDigestCapability)
        );
        assert_eq!(
            SyncCapabilityDocument::new(
                1,
                vec![1],
                vec![schema("measurement", &[1])],
                false,
                1,
                1024,
                512,
                vec![digest("sha-256", "canonical-v1")],
                vec!["per-item-results".into(), "per-item-results".into()]
            ),
            Err(SyncCapabilityValidationError::DuplicateResponseFeature)
        );
    }
}
