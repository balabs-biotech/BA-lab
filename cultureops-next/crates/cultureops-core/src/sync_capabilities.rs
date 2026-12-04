//! Validated server capability metadata for synchronization negotiation.

#[cfg(test)]
mod tests {
    use super::*;
    use crate::SyncProtocolVersion;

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
        ).unwrap()
    }

    #[test]
    fn rejects_unknown_capability_document_version() {
        assert_eq!(
            SyncCapabilityDocument::new(2, vec![1], vec![schema("measurement", &[1])], false, 1, 1024, 512, vec![digest("sha-256", "canonical-v1")], vec!["per-item-results".into()]),
            Err(SyncCapabilityValidationError::UnsupportedDocumentVersion)
        );
    }

    #[test]
    fn rejects_empty_or_duplicate_protocol_versions() {
        assert_eq!(
            SyncCapabilityDocument::new(1, vec![], vec![schema("measurement", &[1])], false, 1, 1024, 512, vec![digest("sha-256", "canonical-v1")], vec!["per-item-results".into()]),
            Err(SyncCapabilityValidationError::MissingProtocolVersions)
        );
        assert_eq!(
            SyncCapabilityDocument::new(1, vec![1, 1], vec![schema("measurement", &[1])], false, 1, 1024, 512, vec![digest("sha-256", "canonical-v1")], vec!["per-item-results".into()]),
            Err(SyncCapabilityValidationError::DuplicateProtocolVersion)
        );
    }

    #[test]
    fn rejects_zero_limits_and_inconsistent_single_operation_mode() {
        let args = vec![schema("measurement", &[1])];
        let digests = vec![digest("sha-256", "canonical-v1")];
        assert_eq!(
            SyncCapabilityDocument::new(1, vec![1], args.clone(), false, 0, 1024, 512, digests.clone(), vec!["per-item-results".into()]),
            Err(SyncCapabilityValidationError::InvalidBatchLimits)
        );
        assert_eq!(
            SyncCapabilityDocument::new(1, vec![1], args, false, 2, 1024, 512, digests, vec!["per-item-results".into()]),
            Err(SyncCapabilityValidationError::InvalidBatchLimits)
        );
    }

    #[test]
    fn selects_highest_exact_protocol_version_shared_with_client() {
        let selected = document().negotiate_protocol(&[
            SyncProtocolVersion::parse(1).unwrap(),
            SyncProtocolVersion::parse(3).unwrap(),
        ]).unwrap();
        assert_eq!(selected.as_u16(), 3);
    }

    #[test]
    fn fails_negotiation_when_no_exact_protocol_version_is_shared() {
        assert_eq!(
            document().negotiate_protocol(&[]),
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
    fn rejects_duplicate_payload_kinds_digest_pairs_and_features() {
        assert_eq!(
            SyncCapabilityDocument::new(1, vec![1], vec![schema("measurement", &[1]), schema("measurement", &[2])], false, 1, 1024, 512, vec![digest("sha-256", "canonical-v1")], vec!["per-item-results".into()]),
            Err(SyncCapabilityValidationError::DuplicatePayloadKind)
        );
        assert_eq!(
            SyncCapabilityDocument::new(1, vec![1], vec![schema("measurement", &[1])], false, 1, 1024, 512, vec![digest("sha-256", "canonical-v1"), digest("sha-256", "canonical-v1")], vec!["per-item-results".into()]),
            Err(SyncCapabilityValidationError::DuplicateDigestCapability)
        );
        assert_eq!(
            SyncCapabilityDocument::new(1, vec![1], vec![schema("measurement", &[1])], false, 1, 1024, 512, vec![digest("sha-256", "canonical-v1")], vec!["per-item-results".into(), "per-item-results".into()]),
            Err(SyncCapabilityValidationError::DuplicateResponseFeature)
        );
    }
}
