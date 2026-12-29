package com.balabs.cultureops.shared

import org.json.JSONObject

/**
 * Narrow JNI boundary to the shared Rust product runtime.
 * Product codes are stable ABI values: 1 Mycology, 2 Laboratory, 3 GreenTech.
 */
object NativeProductBridge {
    init {
        System.loadLibrary("cultureops_product_bridge")
    }

    external fun nativeProfileJson(productCode: Int): String?
    external fun nativeCanAccess(productCode: Int, capabilityCode: Int): Boolean
    external fun nativeOpenLocalStore(path: String): Boolean

    /**
     * Validates an already-issued Supabase access token.
     * The caller remains responsible for sign-in and secure token lifecycle.
     */
    external fun nativeAuthenticateSupabaseSession(
        projectUrl: String,
        publishableKey: String,
        accessToken: String,
    ): String?

    /** Performs one bounded Mycology outbox delivery; call only on a background Executor. */
    external fun nativeRunMycologySyncOnce(
        databasePath: String,
        projectUrl: String,
        publishableKey: String,
        accessToken: String,
    ): String?

    internal fun validateSupabaseSession(
        projectUrl: String,
        publishableKey: String,
        accessToken: String,
    ): SupabaseSessionValidationResult {
        val response = nativeAuthenticateSupabaseSession(projectUrl, publishableKey, accessToken)
            ?: return SupabaseSessionValidationResult.Rejected("native_bridge_unavailable")
        return runCatching {
            val payload = JSONObject(response)
            if (payload.optBoolean("ok")) {
                val userId = payload.optString("user_id").takeIf(String::isNotBlank)
                    ?: return SupabaseSessionValidationResult.Rejected("invalid_user_scope")
                val organizationId = payload.optString("organization_id").takeIf(String::isNotBlank)
                    ?: return SupabaseSessionValidationResult.Rejected("invalid_organization_scope")
                SupabaseSessionValidationResult.Authenticated(userId, organizationId)
            } else {
                SupabaseSessionValidationResult.Rejected(
                    payload.optString("error").ifBlank { "session_validation_failed" },
                )
            }
        }.getOrElse {
            SupabaseSessionValidationResult.Rejected("invalid_native_auth_response")
        }
    }
}

internal sealed interface SupabaseSessionValidationResult {
    data class Authenticated(val userId: String, val organizationId: String) : SupabaseSessionValidationResult
    data class Rejected(val reason: String) : SupabaseSessionValidationResult
}
