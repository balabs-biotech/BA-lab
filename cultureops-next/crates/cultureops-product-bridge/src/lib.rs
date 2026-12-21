//! Stable C ABI for native shells to query their product-scoped Rust runtime.

#[cfg(test)]
mod tests {
    use super::{profile_json, ProductIdCode};

    #[test]
    fn mycology_profile_json_contains_only_its_own_domain_capability() {
        let json = profile_json(ProductIdCode::Mycology).expect("valid product profile");
        let profile: serde_json::Value = serde_json::from_str(&json).unwrap();

        assert_eq!(profile["display_name"], "CultureOps Mycology");
        assert_eq!(profile["android_application_id"], "com.balabs.cultureops.mycology");
        assert_eq!(
            profile["capabilities"],
            serde_json::json!(["authentication", "offline_storage", "synchronization", "mycology"])
        );
    }

    #[test]
    fn laboratory_profile_json_does_not_expose_other_domain_capabilities() {
        let json = profile_json(ProductIdCode::Laboratory).expect("valid product profile");
        let profile: serde_json::Value = serde_json::from_str(&json).unwrap();

        assert_eq!(profile["display_name"], "CultureOps Laboratory");
        assert_eq!(
            profile["capabilities"],
            serde_json::json!(["authentication", "offline_storage", "synchronization", "laboratory"])
        );
    }

    #[test]
    fn greentech_profile_json_does_not_expose_other_domain_capabilities() {
        let json = profile_json(ProductIdCode::GreenTech).expect("valid product profile");
        let profile: serde_json::Value = serde_json::from_str(&json).unwrap();

        assert_eq!(profile["display_name"], "CultureOps GreenTech");
        assert_eq!(
            profile["capabilities"],
            serde_json::json!(["authentication", "offline_storage", "synchronization", "greentech"])
        );
    }
}
