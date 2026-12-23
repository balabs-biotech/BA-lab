package com.balabs.cultureops.shared

/**
 * Narrow JNI boundary to the shared Rust product runtime.
 * Product codes are stable ABI values: 1 Mycology, 2 Laboratory, 3 GreenTech.
 */
internal object NativeProductBridge {
    init {
        System.loadLibrary("cultureops_product_bridge")
    }

    external fun nativeProfileJson(productCode: Int): String?
    external fun nativeCanAccess(productCode: Int, capabilityCode: Int): Boolean
    /** Validates a Supabase access token and returns derived user/organization scope as JSON. */
    external fun nativeAuthenticateSupabaseSession(
        projectUrl: String,
        publishableKey: String,
        accessToken: String,
    ): String?

    external fun nativeOpenLocalStore(path: String): Boolean
    external fun nativeAuthenticateSupabaseSession(
        projectUrl: String,
        publishableKey: String,
        accessToken: String,
    ): String?
}
