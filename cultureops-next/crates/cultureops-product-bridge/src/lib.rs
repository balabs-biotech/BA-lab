//! Stable C ABI for native shells to query their product-scoped Rust runtime.
//!
//! Product codes are stable ABI values: 1 = Mycology, 2 = Laboratory, 3 = GreenTech.
//! Returned strings are allocated by Rust and must be released with
//! `cultureops_string_free`. A null pointer indicates an invalid product code.

use cultureops_core::{
    SessionAuthenticationPort, SessionCredential, SyncCapabilityDocument, SyncDeliveryOwnerToken,
    SyncDigestCapability, SyncPayloadSchemaCapability, SyncRetryPolicy,
};
use cultureops_product_config::{Capability, ProductId, ProductProfile};
use cultureops_product_runtime::ProductRuntimePolicy;
use cultureops_storage_sqlite::SqliteLocalStore;
use cultureops_supabase_adapter::{
    run_one_mycology_cultivation_sync_worker, MycologyCultivationRpcTransport,
    SupabaseSessionAuthenticationAdapter, SupabaseSessionAuthenticationError,
    UreqSupabaseEdgeFunctionTransport, UreqSupabaseRpcTransport,
};
use cultureops_sync_runtime::{
    SyncRuntimeApplyResult, SyncRuntimePolicy, SyncRuntimeWorkerOutcome,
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

/// Runs one authenticated Mycology outbox delivery using the existing shared runtime.
///
/// This function is synchronous because the native ureq transport performs blocking
/// HTTP. Android must call it from its background Executor, not from the UI thread.
#[cfg_attr(not(any(target_os = "android", test)), allow(dead_code))]
fn run_mycology_sync_once_json(
    database_path: &str,
    project_url: &str,
    publishable_key: &str,
    access_token: &str,
) -> String {
    let result = (|| {
        if access_token.trim().is_empty() {
            return Err("missing_access_token");
        }
        if ProductRuntimePolicy::for_product(ProductId::Mycology)
            .require(Capability::Mycology)
            .is_err()
        {
            return Err("product_capability_denied");
        }

        let auth = SupabaseSessionAuthenticationAdapter::new(
            UreqSupabaseEdgeFunctionTransport::default(),
            project_url,
            publishable_key,
        )
        .map_err(|_| "invalid_configuration")?;
        let session = auth
            .authenticate_session(&SessionCredential::new(access_token))
            .map_err(|error| match error {
                SupabaseSessionAuthenticationError::InvalidSession => "session_expired",
                SupabaseSessionAuthenticationError::Transport(_) => "authentication_unavailable",
                SupabaseSessionAuthenticationError::Forbidden => "session_forbidden",
                SupabaseSessionAuthenticationError::NoOrganizationMembership => {
                    "organization_membership_missing"
                }
                SupabaseSessionAuthenticationError::AmbiguousOrganizationMembership => {
                    "organization_selection_required"
                }
                _ => "session_validation_failed",
            })?;
        let context = session.context().clone();

        let store = SqliteLocalStore::open(Path::new(database_path))
            .map_err(|_| "local_storage_unavailable")?;
        let transport = MycologyCultivationRpcTransport::new(
            UreqSupabaseRpcTransport::default(),
            project_url,
            publishable_key,
            session,
        )
        .map_err(|_| "invalid_rpc_configuration")?;

        let capabilities = SyncCapabilityDocument::new(
            1,
            vec![1],
            vec![
                SyncPayloadSchemaCapability::new("mycology.cultivation-event", vec![1])
                    .map_err(|_| "invalid_sync_capabilities")?,
            ],
            false,
            1,
            4096,
            2048,
            vec![SyncDigestCapability::new("sha256", "rfc8785-jcs")
                .map_err(|_| "invalid_sync_capabilities")?],
            vec!["per-item-results".into()],
        )
        .map_err(|_| "invalid_sync_capabilities")?;
        let retry_policy = SyncRetryPolicy::new(5, 60).map_err(|_| "invalid_sync_retry_policy")?;
        let runtime_policy =
            SyncRuntimePolicy::new(120, 60, 10).map_err(|_| "invalid_sync_runtime_policy")?;
        let now = unix_time_seconds();
        let owner = format!(
            "myco-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap_or_default()
                .as_nanos()
        );
        let owner =
            SyncDeliveryOwnerToken::parse(owner).map_err(|_| "invalid_delivery_owner_token")?;

        let outcome = block_on(run_one_mycology_cultivation_sync_worker(
            &store,
            &store,
            &store,
            &transport,
            &context,
            &capabilities,
            8,
            now,
            &retry_policy,
            None,
            &runtime_policy,
            90,
            || Ok::<_, &'static str>(owner),
            unix_time_seconds,
        ))
        .map_err(|_| "sync_worker_failed")?;

        let (outcome_code, reauthentication_required) = match &outcome {
            SyncRuntimeWorkerOutcome::Idle => ("idle", false),
            SyncRuntimeWorkerOutcome::WaitUntil(_) => ("wait_until", false),
            SyncRuntimeWorkerOutcome::ClaimUnavailable => ("claim_unavailable", false),
            SyncRuntimeWorkerOutcome::Delivered(SyncRuntimeApplyResult::Accepted { .. }) => {
                ("delivered", false)
            }
            SyncRuntimeWorkerOutcome::Delivered(SyncRuntimeApplyResult::ConflictRecorded {
                ..
            }) => ("conflict_recorded", false),
            SyncRuntimeWorkerOutcome::Delivered(SyncRuntimeApplyResult::Unauthorized {
                reauthentication_required,
                ..
            }) => (
                if *reauthentication_required {
                    "reauthentication_required"
                } else {
                    "unauthorized"
                },
                *reauthentication_required,
            ),
            SyncRuntimeWorkerOutcome::Delivered(SyncRuntimeApplyResult::RetryableFailure {
                ..
            }) => ("retry_scheduled", false),
            SyncRuntimeWorkerOutcome::Delivered(SyncRuntimeApplyResult::Rejected { .. }) => {
                ("rejected", false)
            }
            SyncRuntimeWorkerOutcome::Delivered(SyncRuntimeApplyResult::PayloadMismatch) => {
                ("payload_mismatch", false)
            }
            SyncRuntimeWorkerOutcome::RecoveredAcknowledgement => {
                ("recovered_acknowledgement", false)
            }
            SyncRuntimeWorkerOutcome::RecoveredRetrySchedule => ("recovered_retry_schedule", false),
            SyncRuntimeWorkerOutcome::ReevaluateQueue => ("reevaluate_queue", false),
            SyncRuntimeWorkerOutcome::Paused => ("paused", false),
        };
        Ok::<_, &'static str>(serde_json::json!({
            "ok": true,
            "outcome": outcome_code,
            "reauthentication_required": reauthentication_required,
        }))
    })();

    match result {
        Ok(payload) => payload.to_string(),
        Err(code) => serde_json::json!({ "ok": false, "error": code }).to_string(),
    }
}

#[cfg_attr(not(any(target_os = "android", test)), allow(dead_code))]
fn unix_time_seconds() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
        .min(i64::MAX as u64) as i64
}

#[cfg_attr(not(any(target_os = "android", test)), allow(dead_code))]
fn block_on<F: std::future::Future>(future: F) -> F::Output {
    use std::task::{Context, Poll, Waker};
    let waker = Waker::noop().clone();
    let mut context = Context::from_waker(&waker);
    let mut future = std::pin::pin!(future);
    loop {
        match future.as_mut().poll(&mut context) {
            Poll::Ready(output) => return output,
            Poll::Pending => std::thread::yield_now(),
        }
    }
}

#[cfg(test)]
mod session_bridge_tests {
    use super::authenticate_supabase_session_json;

    #[test]
    fn native_mycology_worker_rejects_missing_token_before_opening_storage_or_network() {
        let result = super::run_mycology_sync_once_json(
            "",
            "https://project.supabase.co",
            "publishable-key",
            "",
        );
        let payload: serde_json::Value = serde_json::from_str(&result).unwrap();
        assert_eq!(payload["ok"], false);
        assert_eq!(payload["error"], "missing_access_token");
    }

    #[test]
    fn native_mycology_worker_rejects_invalid_configuration_before_network_access() {
        let result = super::run_mycology_sync_once_json(
            "/tmp/mycology-bridge-test.sqlite",
            "http://remote.example",
            "publishable-key",
            "opaque-user-token",
        );
        let payload: serde_json::Value = serde_json::from_str(&result).unwrap();
        assert_eq!(payload["ok"], false);
        assert_eq!(payload["error"], "invalid_configuration");
    }

    #[test]
    fn rejects_empty_access_token_without_claiming_an_authenticated_session() {
        let result = authenticate_supabase_session_json(
            "https://project.supabase.co",
            "publishable-key",
            "",
        );
        let payload: serde_json::Value = serde_json::from_str(&result).unwrap();
        assert_eq!(payload["ok"], false);
        assert_eq!(payload["error"], "a Supabase access token is required");
    }

    #[test]
    fn rejects_invalid_project_configuration_before_network_access() {
        let result = authenticate_supabase_session_json(
            "http://remote.example",
            "publishable-key",
            "opaque-user-token",
        );
        let payload: serde_json::Value = serde_json::from_str(&result).unwrap();
        assert_eq!(payload["ok"], false);
        assert_eq!(payload["error"], "invalid_configuration");
    }
}

/// JNI entry point used by the shared Android shell.
///
/// The Kotlin declaration lives in
/// `com.balabs.cultureops.shared.NativeProductBridge`.
#[cfg(target_os = "android")]
#[no_mangle]
pub extern "system" fn Java_com_balabs_cultureops_shared_NativeProductBridge_nativeProfileJson(
    env: jni::JNIEnv<'_>,
    _this: jni::objects::JObject<'_>,
    product_code: jni::sys::jint,
) -> jni::sys::jstring {
    let Some(code) = u32::try_from(product_code)
        .ok()
        .and_then(ProductIdCode::from_code)
    else {
        return std::ptr::null_mut();
    };
    let Some(json) = profile_json(code) else {
        return std::ptr::null_mut();
    };
    match env.new_string(json) {
        Ok(value) => value.into_raw(),
        Err(_) => std::ptr::null_mut(),
    }
}

/// JNI entry point for validating an existing Supabase access token.
/// The host obtains and refreshes the token through its sign-in flow; Rust
/// validates it and derives organization scope without trusting a client org ID.
#[cfg(target_os = "android")]
#[no_mangle]
pub extern "system" fn Java_com_balabs_cultureops_shared_NativeProductBridge_nativeAuthenticateSupabaseSession(
    mut env: jni::JNIEnv<'_>,
    _this: jni::objects::JObject<'_>,
    project_url: jni::objects::JString<'_>,
    publishable_key: jni::objects::JString<'_>,
    access_token: jni::objects::JString<'_>,
) -> jni::sys::jstring {
    let Ok(project_url) = env.get_string(&project_url) else {
        return std::ptr::null_mut();
    };
    let Ok(publishable_key) = env.get_string(&publishable_key) else {
        return std::ptr::null_mut();
    };
    let Ok(access_token) = env.get_string(&access_token) else {
        return std::ptr::null_mut();
    };
    let project_url: String = project_url.into();
    let publishable_key: String = publishable_key.into();
    let access_token: String = access_token.into();
    let result = authenticate_supabase_session_json(&project_url, &publishable_key, &access_token);
    match env.new_string(result) {
        Ok(value) => value.into_raw(),
        Err(_) => std::ptr::null_mut(),
    }
}

/// JNI entry point for one authenticated Mycology outbox delivery.
///
/// The call performs bounded blocking HTTP and must be dispatched by Kotlin
/// through SupabaseSessionOperationRunner's background Executor.
#[cfg(target_os = "android")]
#[no_mangle]
pub extern "system" fn Java_com_balabs_cultureops_shared_NativeProductBridge_nativeRunMycologySyncOnce(
    mut env: jni::JNIEnv<'_>,
    _this: jni::objects::JObject<'_>,
    database_path: jni::objects::JString<'_>,
    project_url: jni::objects::JString<'_>,
    publishable_key: jni::objects::JString<'_>,
    access_token: jni::objects::JString<'_>,
) -> jni::sys::jstring {
    let Ok(database_path) = env.get_string(&database_path) else {
        return std::ptr::null_mut();
    };
    let Ok(project_url) = env.get_string(&project_url) else {
        return std::ptr::null_mut();
    };
    let Ok(publishable_key) = env.get_string(&publishable_key) else {
        return std::ptr::null_mut();
    };
    let Ok(access_token) = env.get_string(&access_token) else {
        return std::ptr::null_mut();
    };
    let database_path: String = database_path.into();
    let project_url: String = project_url.into();
    let publishable_key: String = publishable_key.into();
    let access_token: String = access_token.into();
    let result = run_mycology_sync_once_json(
        &database_path,
        &project_url,
        &publishable_key,
        &access_token,
    );
    match env.new_string(result) {
        Ok(value) => value.into_raw(),
        Err(_) => std::ptr::null_mut(),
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
