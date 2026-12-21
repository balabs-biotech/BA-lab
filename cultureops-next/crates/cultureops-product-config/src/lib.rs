//! Shared, platform-neutral identity and capability contracts for the three CultureOps products.
//!
//! Product shells consume this contract to keep their install identities distinct while
//! reusing authentication, offline persistence and synchronization infrastructure.

/// Independently installable CultureOps product.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ProductId {
    Mycology,
    Laboratory,
    GreenTech,
}

/// Capability that a product client is allowed to expose.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Capability {
    Authentication,
    OfflineStorage,
    Synchronization,
    Mycology,
    Laboratory,
    GreenTech,
}

/// Immutable product metadata consumed by platform-specific application shells.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct ProductProfile {
    pub id: ProductId,
    pub display_name: &'static str,
    pub android_application_id: &'static str,
    pub web_base_path: &'static str,
    pub capabilities: &'static [Capability],
}

const MYCOLOGY_CAPABILITIES: &[Capability] = &[
    Capability::Authentication,
    Capability::OfflineStorage,
    Capability::Synchronization,
    Capability::Mycology,
];

const LABORATORY_CAPABILITIES: &[Capability] = &[
    Capability::Authentication,
    Capability::OfflineStorage,
    Capability::Synchronization,
    Capability::Laboratory,
];

const GREENTECH_CAPABILITIES: &[Capability] = &[
    Capability::Authentication,
    Capability::OfflineStorage,
    Capability::Synchronization,
    Capability::GreenTech,
];

impl ProductProfile {
    /// Returns the stable distribution identity and enabled capabilities for a product.
    pub const fn for_product(id: ProductId) -> Self {
        match id {
            ProductId::Mycology => Self {
                id,
                display_name: "CultureOps Mycology",
                android_application_id: "com.balabs.cultureops.mycology",
                web_base_path: "/mycology/",
                capabilities: MYCOLOGY_CAPABILITIES,
            },
            ProductId::Laboratory => Self {
                id,
                display_name: "CultureOps Laboratory",
                android_application_id: "com.balabs.cultureops.laboratory",
                web_base_path: "/laboratory/",
                capabilities: LABORATORY_CAPABILITIES,
            },
            ProductId::GreenTech => Self {
                id,
                display_name: "CultureOps GreenTech",
                android_application_id: "com.balabs.cultureops.greentech",
                web_base_path: "/greentech/",
                capabilities: GREENTECH_CAPABILITIES,
            },
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{Capability, ProductId, ProductProfile};

    #[test]
    fn each_product_has_a_distinct_install_identity_and_domain_capabilities() {
        let mycology = ProductProfile::for_product(ProductId::Mycology);
        let laboratory = ProductProfile::for_product(ProductId::Laboratory);
        let greentech = ProductProfile::for_product(ProductId::GreenTech);

        assert_ne!(
            mycology.android_application_id,
            laboratory.android_application_id
        );
        assert_ne!(
            mycology.android_application_id,
            greentech.android_application_id
        );
        assert_ne!(
            laboratory.android_application_id,
            greentech.android_application_id
        );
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
        for product in [
            ProductId::Mycology,
            ProductId::Laboratory,
            ProductId::GreenTech,
        ] {
            let profile = ProductProfile::for_product(product);
            assert!(profile.capabilities.contains(&Capability::Authentication));
            assert!(profile.capabilities.contains(&Capability::OfflineStorage));
            assert!(profile.capabilities.contains(&Capability::Synchronization));
        }
    }
}
