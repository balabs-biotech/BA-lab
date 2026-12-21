#[cfg(test)]
mod tests {
    use super::{Capability, ProductId, ProductProfile};

    #[test]
    fn each_product_has_a_distinct_install_identity_and_domain_capabilities() {
        let mycology = ProductProfile::for_product(ProductId::Mycology);
        let laboratory = ProductProfile::for_product(ProductId::Laboratory);
        let greentech = ProductProfile::for_product(ProductId::GreenTech);

        assert_ne!(mycology.android_application_id, laboratory.android_application_id);
        assert_ne!(mycology.android_application_id, greentech.android_application_id);
        assert_ne!(laboratory.android_application_id, greentech.android_application_id);
        assert_ne!(mycology.web_base_path, laboratory.web_base_path);
        assert_ne!(mycology.web_base_path, greentech.web_base_path);

        assert!(mycology.capabilities.contains(&Capability::Mycology));
        assert!(!mycology.capabilities.contains(&Capability::Laboratory));
        assert!(!mycology.capabilities.contains(&Capability::GreenTech));

        assert!(laboratory.capabilities.contains(&Capability::Laboratory));
        assert!(!laboratory.capabilities.contains(&Capability::Mycology));
        assert!(!laboratory.capabilities.contains(&Capability::GreenTech));

        assert!(greentech.capabilities.contains(&Capability::GreenTech));
        assert!(!greentech.capabilities.contains(&Capability::Mycology));
        assert!(!greentech.capabilities.contains(&Capability::Laboratory));
    }

    #[test]
    fn products_share_identity_and_offline_sync_capabilities_without_sharing_domain_features() {
        for product in [ProductId::Mycology, ProductId::Laboratory, ProductId::GreenTech] {
            let profile = ProductProfile::for_product(product);
            assert!(profile.capabilities.contains(&Capability::Authentication));
            assert!(profile.capabilities.contains(&Capability::OfflineStorage));
            assert!(profile.capabilities.contains(&Capability::Synchronization));
        }
    }
}
