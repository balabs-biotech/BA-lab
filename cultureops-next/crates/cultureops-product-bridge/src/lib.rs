//! Stable C ABI for native shells to query their product-scoped Rust runtime.
//!
//! Product codes are stable ABI values: 1 = Mycology, 2 = Laboratory, 3 = GreenTech.
//! Returned strings are allocated by Rust and must be released with
//! `cultureops_string_free`. A null pointer indicates an invalid product code.

use cultureops_core::{SessionAuthenticationPort, SessionCredential};
use cultureops_product_config::{Capability, ProductId, ProductProfile};
use cultureops_product_runtime::ProductRuntimePolicy;
use cultureops_storage_sqlite::SqliteLocalStore;
use cultureops_supabase_adapter::{
    SupabaseSessionAuthenticationAdapter, UreqSupabaseEdgeFunctionTransport,
};
use std::ffi::{c_char, CStr, CString};
use std::path::Path;

/// Stable numeric product identifiers shared with native clients.
#[repr(u32)]
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ProductIdCode {
    Mycology = 1,
    Laboratory = 2,
    GreenTech = 3,
}

impl ProductIdCode {
    fn product_id(self) -> ProductId {
        match self {
            Self::Mycology => ProductId::Mycology,
            Self::Laboratory => ProductId::Laboratory,
            Self::GreenTech => ProductId::GreenTech,
        }
    }

    fn from_code(code: u32) -> Option<Self> {
        match code {
            1 => Some(Self::Mycology),
            2 => Some(Self::Laboratory),
            3 => Some(Self::GreenTech),
            _ => None,
        }
    }
}

/// Stable numeric capability identifiers shared with native clients.
#[repr(u32)]
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum CapabilityCode {
    Authentication = 1,
    OfflineStorage = 2,
    Synchronization = 3,
    Mycology = 4,
    Laboratory = 5,
    GreenTech = 6,
}

impl CapabilityCode {
    fn capability(self) -> Capability {
        match self {
            Self::Authentication => Capability::Authentication,
            Self::OfflineStorage => Capability::OfflineStorage,
            Self::Synchronization => Capability::Synchronization,
            Self::Mycology => Capability::Mycology,
            Self::Laboratory => Capability::Laboratory,
            Self::GreenTech => Capability::GreenTech,
        }
    }

    fn from_code(code: u32) -> Option<Self> {
        match code {
            1 => Some(Self::Authentication),
            2 => Some(Self::OfflineStorage),
            3 => Some(Self::Synchronization),
            4 => Some(Self::Mycology),
            5 => Some(Self::Laboratory),
            6 => Some(Self::GreenTech),
            _ => None,
        }
    }
}

fn capability_name(capability: Capability) -> &'static str {
    match capability {
        Capability::Authentication => "authentication",
        Capability::OfflineStorage => "offline_storage",
        Capability::Synchronization => "synchronization",
        Capability::Mycology => "mycology",
        Capability::Laboratory => "laboratory",
        Capability::GreenTech => "greentech",
    }
}

fn profile_json(code: ProductIdCode) -> Option<String> {
    let product = code.product_id();
    let profile = ProductProfile::for_product(product);
    let policy = ProductRuntimePolicy::for_product(product);
    let capabilities = policy
        .capabilities()
        .iter()
        .copied()
        .map(capability_name)
        .collect::<Vec<_>>();

    serde_json::to_string(&serde_json::json!({
        "product_id": match product {
            ProductId::Mycology => "mycology",
            ProductId::Laboratory => "laboratory",
            ProductId::GreenTech => "greentech",
        },
        "display_name": profile.display_name,
        "android_application_id": profile.android_application_id,
        "web_base_path": profile.web_base_path,
        "capabilities": capabilities,
    }))
    .ok()
}

/// Returns the canonical product profile as UTF-8 JSON.
///
/// The caller owns the returned string and must pass it to `cultureops_string_free`.
/// Returns null when `product_code` is not one of 1, 2, or 3.
#[no_mangle]
pub extern "C" fn cultureops_product_profile_json(product_code: u32) -> *mut c_char {
    let Some(code) = ProductIdCode::from_code(product_code) else {
        return std::ptr::null_mut();
    };
    let Some(json) = profile_json(code) else {
        return std::ptr::null_mut();
    };
    CString::new(json)
        .map(CString::into_raw)
        .unwrap_or(std::ptr::null_mut())
}

/// Returns 1 when a product is allowed to use a capability, otherwise 0.
///
/// Unknown product or capability codes are denied. A byte-sized result keeps
/// the C ABI independent of Rust's bool representation.
#[no_mangle]
pub extern "C" fn cultureops_product_can_access(product_code: u32, capability_code: u32) -> u8 {
    let Some(product) = ProductIdCode::from_code(product_code) else {
        return 0;
    };
    let Some(capability) = CapabilityCode::from_code(capability_code) else {
        return 0;
    };
    u8::from(
        ProductRuntimePolicy::for_product(product.product_id())
            .require(capability.capability())
            .is_ok(),
    )
}

/// Opens or initializes the product's private local SQLite database.
///
/// The host must provide a path inside its private application-data directory.
/// Returns 1 on success and 0 for invalid paths or storage errors.
fn open_local_store(path: &str) -> bool {
    !path.trim().is_empty() && SqliteLocalStore::open(Path::new(path)).is_ok()
}

/// C ABI for initializing the device-local SQLite store.
///
/// # Safety
/// `path` must be null or point to a valid NUL-terminated UTF-8 string.
#[no_mangle]
pub unsafe extern "C" fn cultureops_sqlite_open(path: *const c_char) -> u8 {
    if path.is_null() {
        return 0;
    }
    // SAFETY: the caller guarantees a valid NUL-terminated string.
    let Ok(path) = unsafe { CStr::from_ptr(path) }.to_str() else {
        return 0;
    };
    u8::from(open_local_store(path))
}

/// Releases a string allocated by this library.
///
/// # Safety
/// `value` must be null or a pointer previously returned by
/// `cultureops_product_profile_json` and not already released.
#[no_mangle]
pub unsafe extern "C" fn cultureops_string_free(value: *mut c_char) {
    if !value.is_null() {
        // SAFETY: upheld by the caller contract documented above.
        drop(unsafe { CString::from_raw(value) });
    }
}

/// Validates a Supabase user session and returns only the derived identity scope.
#[cfg_attr(not(target_os = "android"), allow(dead_code))]
/// The access token is used for this request only and is never persisted or logged.
fn authenticate_supabase_session_json(
    project_url: &str,
    publishable_key: &str,
    access_token: &str,
) -> String {
    let result = (|| {
        let adapter = SupabaseSessionAuthenticationAdapter::new(
            UreqSupabaseEdgeFunctionTransport::default(),
            project_url,
            publishable_key,
        )
        .map_err(|_| "invalid_configuration".to_owned())?;
        let context = adapter
            .authenticate(&SessionCredential::new(access_token))
            .map_err(|error| error.to_string())?;
        Ok::<_, String>(serde_json::json!({
            "ok": true,
            "user_id": context.user_id().as_str(),
            "organization_id": context.organization_id().as_str(),
        }))
    })();

    match result {
        Ok(payload) => payload.to_string(),
        Err(error) => serde_json::json!({ "ok": false, "error": error }).to_string(),
    }
}

/// JNI entry point that initializes SQLite in the app-private files directory.
#[cfg(target_os = "android")]
#[no_mangle]
pub extern "system" fn Java_com_balabs_cultureops_shared_NativeProductBridge_nativeOpenLocalStore(
    mut env: jni::JNIEnv<'_>,
    _this: jni::objects::JObject<'_>,
    path: jni::objects::JString<'_>,
) -> jni::sys::jboolean {
    let Ok(path) = env.get_string(&path) else {
        return jni::sys::jboolean::from(false);
    };
    let path: String = path.into();
    jni::sys::jboolean::from(open_local_store(&path))
}

/// JNI capability check used by native Android product clients.
#[cfg(target_os = "android")]
#[no_mangle]
pub extern "system" fn Java_com_balabs_cultureops_shared_NativeProductBridge_nativeCanAccess(
    _env: jni::JNIEnv<'_>,
    _this: jni::objects::JObject<'_>,
    product_code: jni::sys::jint,
    capability_code: jni::sys::jint,
) -> jni::sys::jboolean {
    let allowed = u32::try_from(product_code)
        .ok()
        .zip(u32::try_from(capability_code).ok())
        .map(|(product, capability)| cultureops_product_can_access(product, capability) == 1)
        .unwrap_or(false);
    jni::sys::jboolean::from(allowed)
}

#[cfg(test)]
mod tests {
    use super::{profile_json, ProductIdCode};

    #[test]
    fn native_capability_check_allows_shared_and_own_domain_but_denies_other_domains() {
        use super::cultureops_product_can_access;

        assert_eq!(cultureops_product_can_access(1, 1), 1);
        assert_eq!(cultureops_product_can_access(1, 2), 1);
        assert_eq!(cultureops_product_can_access(1, 3), 1);
        assert_eq!(cultureops_product_can_access(1, 4), 1);
        assert_eq!(cultureops_product_can_access(1, 5), 0);
        assert_eq!(cultureops_product_can_access(1, 6), 0);
        assert_eq!(cultureops_product_can_access(2, 5), 1);
        assert_eq!(cultureops_product_can_access(2, 4), 0);
        assert_eq!(cultureops_product_can_access(3, 6), 1);
        assert_eq!(cultureops_product_can_access(3, 4), 0);
    }

    #[test]
    fn native_capability_check_denies_unknown_product_and_capability_codes() {
        use super::cultureops_product_can_access;

        assert_eq!(cultureops_product_can_access(0, 1), 0);
        assert_eq!(cultureops_product_can_access(4, 1), 0);
        assert_eq!(cultureops_product_can_access(1, 0), 0);
        assert_eq!(cultureops_product_can_access(1, 7), 0);
    }

    #[test]
    fn mycology_profile_json_contains_only_its_own_domain_capability() {
        let json = profile_json(ProductIdCode::Mycology).expect("valid product profile");
        let profile: serde_json::Value = serde_json::from_str(&json).unwrap();

        assert_eq!(profile["display_name"], "CultureOps Mycology");
        assert_eq!(
            profile["android_application_id"],
            "com.balabs.cultureops.mycology"
        );
        assert_eq!(
            profile["capabilities"],
            serde_json::json!([
                "authentication",
                "offline_storage",
                "synchronization",
                "mycology"
            ])
        );
    }

    #[test]
    fn laboratory_profile_json_does_not_expose_other_domain_capabilities() {
        let json = profile_json(ProductIdCode::Laboratory).expect("valid product profile");
        let profile: serde_json::Value = serde_json::from_str(&json).unwrap();

        assert_eq!(profile["display_name"], "CultureOps Laboratory");
        assert_eq!(
            profile["capabilities"],
            serde_json::json!([
                "authentication",
                "offline_storage",
                "synchronization",
                "laboratory"
            ])
        );
    }

    #[test]
    fn greentech_profile_json_does_not_expose_other_domain_capabilities() {
        let json = profile_json(ProductIdCode::GreenTech).expect("valid product profile");
        let profile: serde_json::Value = serde_json::from_str(&json).unwrap();

        assert_eq!(profile["display_name"], "CultureOps GreenTech");
        assert_eq!(
            profile["capabilities"],
            serde_json::json!([
                "authentication",
                "offline_storage",
                "synchronization",
                "greentech"
            ])
        );
    }

    #[test]
    fn exported_c_abi_returns_owned_json_and_releases_it_with_the_matching_function() {
        use super::{cultureops_product_profile_json, cultureops_string_free};
        use std::ffi::CStr;

        let pointer = cultureops_product_profile_json(1);
        assert!(!pointer.is_null());

        // SAFETY: the pointer is a live, NUL-terminated string returned by the bridge.
        let json = unsafe { CStr::from_ptr(pointer) }.to_str().unwrap();
        let profile: serde_json::Value = serde_json::from_str(json).unwrap();
        assert_eq!(profile["product_id"], "mycology");

        // SAFETY: pointer was returned by cultureops_product_profile_json and is freed once.
        unsafe { cultureops_string_free(pointer) };
    }

    #[test]
    fn exported_c_abi_rejects_unknown_product_codes_with_null() {
        assert!(super::cultureops_product_profile_json(0).is_null());
        assert!(super::cultureops_product_profile_json(4).is_null());
    }

    #[test]
    fn sqlite_bridge_creates_and_reopens_the_requested_local_database() {
        let path = std::env::temp_dir().join(format!(
            "cultureops-native-bridge-{}.sqlite",
            std::process::id()
        ));
        let _ = std::fs::remove_file(&path);
        let path_string = path.to_string_lossy();

        assert!(super::open_local_store(&path_string));
        assert!(path.exists());
        assert!(super::open_local_store(&path_string));

        drop(path_string);
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn sqlite_bridge_rejects_empty_or_whitespace_paths() {
        assert!(!super::open_local_store(""));
        assert!(!super::open_local_store("   "));
    }
}
/// JNI entry point that initializes SQLite in the app-private files directory.
#[cfg(target_os = "android")]
#[no_mangle]
pub extern "system" fn Java_com_balabs_cultureops_shared_NativeProductBridge_nativeOpenLocalStore(
    mut env: jni::JNIEnv<'_>,
    _this: jni::objects::JObject<'_>,
    path: jni::objects::JString<'_>,
) -> jni::sys::jboolean {
    let Ok(path) = env.get_string(&path) else {
        return jni::sys::jboolean::from(false);
    };
    let path: String = path.into();
    jni::sys::jboolean::from(open_local_store(&path))
}

/// JNI capability check used by native Android product clients.
#[cfg(target_os = "android")]
#[no_mangle]
pub extern "system" fn Java_com_balabs_cultureops_shared_NativeProductBridge_nativeCanAccess(
    _env: jni::JNIEnv<'_>,
    _this: jni::objects::JObject<'_>,
    product_code: jni::sys::jint,
    capability_code: jni::sys::jint,
) -> jni::sys::jboolean {
    let allowed = u32::try_from(product_code)
        .ok()
        .zip(u32::try_from(capability_code).ok())
        .map(|(product, capability)| cultureops_product_can_access(product, capability) == 1)
        .unwrap_or(false);
    jni::sys::jboolean::from(allowed)
}

#[cfg(test)]
mod tests {
    use super::{profile_json, ProductIdCode};

    #[test]
    fn native_capability_check_allows_shared_and_own_domain_but_denies_other_domains() {
        use super::cultureops_product_can_access;

        assert_eq!(cultureops_product_can_access(1, 1), 1);
        assert_eq!(cultureops_product_can_access(1, 2), 1);
        assert_eq!(cultureops_product_can_access(1, 3), 1);
        assert_eq!(cultureops_product_can_access(1, 4), 1);
        assert_eq!(cultureops_product_can_access(1, 5), 0);
        assert_eq!(cultureops_product_can_access(1, 6), 0);
        assert_eq!(cultureops_product_can_access(2, 5), 1);
        assert_eq!(cultureops_product_can_access(2, 4), 0);
        assert_eq!(cultureops_product_can_access(3, 6), 1);
        assert_eq!(cultureops_product_can_access(3, 4), 0);
    }

    #[test]
    fn native_capability_check_denies_unknown_product_and_capability_codes() {
        use super::cultureops_product_can_access;

        assert_eq!(cultureops_product_can_access(0, 1), 0);
        assert_eq!(cultureops_product_can_access(4, 1), 0);
        assert_eq!(cultureops_product_can_access(1, 0), 0);
        assert_eq!(cultureops_product_can_access(1, 7), 0);
    }

    #[test]
    fn mycology_profile_json_contains_only_its_own_domain_capability() {
        let json = profile_json(ProductIdCode::Mycology).expect("valid product profile");
        let profile: serde_json::Value = serde_json::from_str(&json).unwrap();

        assert_eq!(profile["display_name"], "CultureOps Mycology");
        assert_eq!(
            profile["android_application_id"],
            "com.balabs.cultureops.mycology"
        );
        assert_eq!(
            profile["capabilities"],
            serde_json::json!([
                "authentication",
                "offline_storage",
                "synchronization",
                "mycology"
            ])
        );
    }

    #[test]
    fn laboratory_profile_json_does_not_expose_other_domain_capabilities() {
        let json = profile_json(ProductIdCode::Laboratory).expect("valid product profile");
        let profile: serde_json::Value = serde_json::from_str(&json).unwrap();

        assert_eq!(profile["display_name"], "CultureOps Laboratory");
        assert_eq!(
            profile["capabilities"],
            serde_json::json!([
                "authentication",
                "offline_storage",
                "synchronization",
                "laboratory"
            ])
        );
    }

    #[test]
    fn greentech_profile_json_does_not_expose_other_domain_capabilities() {
        let json = profile_json(ProductIdCode::GreenTech).expect("valid product profile");
        let profile: serde_json::Value = serde_json::from_str(&json).unwrap();

        assert_eq!(profile["display_name"], "CultureOps GreenTech");
        assert_eq!(
            profile["capabilities"],
            serde_json::json!([
                "authentication",
                "offline_storage",
                "synchronization",
                "greentech"
            ])
        );
    }

    #[test]
    fn exported_c_abi_returns_owned_json_and_releases_it_with_the_matching_function() {
        use super::{cultureops_product_profile_json, cultureops_string_free};
        use std::ffi::CStr;

        let pointer = cultureops_product_profile_json(1);
        assert!(!pointer.is_null());

        // SAFETY: the pointer is a live, NUL-terminated string returned by the bridge.
        let json = unsafe { CStr::from_ptr(pointer) }.to_str().unwrap();
        let profile: serde_json::Value = serde_json::from_str(json).unwrap();
        assert_eq!(profile["product_id"], "mycology");

        // SAFETY: pointer was returned by cultureops_product_profile_json and is freed once.
        unsafe { cultureops_string_free(pointer) };
    }

    #[test]
    fn exported_c_abi_rejects_unknown_product_codes_with_null() {
        assert!(super::cultureops_product_profile_json(0).is_null());
        assert!(super::cultureops_product_profile_json(4).is_null());
    }

    #[test]
    fn sqlite_bridge_creates_and_reopens_the_requested_local_database() {
        let path = std::env::temp_dir().join(format!(
            "cultureops-native-bridge-{}.sqlite",
            std::process::id()
        ));
        let _ = std::fs::remove_file(&path);
        let path_string = path.to_string_lossy();

        assert!(super::open_local_store(&path_string));
        assert!(path.exists());
        assert!(super::open_local_store(&path_string));

        drop(path_string);
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn sqlite_bridge_rejects_empty_or_whitespace_paths() {
        assert!(!super::open_local_store(""));
        assert!(!super::open_local_store("   "));
    }
}
