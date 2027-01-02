package com.balabs.cultureops.shared

/**
 * Adapts the existing Rust/JNI session validator to the session coordinator.
 * Rust remains authoritative for user identity and RLS-derived organization scope.
 */
internal class NativeSupabaseSessionValidator(
    private val projectUrl: String,
    private val publishableKey: String,
    private val authenticate: (String, String, String) -> SupabaseSessionValidationResult =
        { url, key, token -> NativeProductBridge.validateSupabaseSession(url, key, token) },
) : SupabaseSessionValidator {
    override fun validate(accessToken: String): SessionValidation {
        if (accessToken.isBlank()) return SessionValidation.Rejected
        return when (val result = authenticate(projectUrl, publishableKey, accessToken)) {
            is SupabaseSessionValidationResult.Authenticated ->
                if (result.userId.isBlank() || result.organizationId.isBlank()) {
                    SessionValidation.Rejected
                } else {
                    SessionValidation.Valid(result.userId, result.organizationId)
                }
            is SupabaseSessionValidationResult.Rejected ->
                if (result.reason.isTransientValidationFailure()) {
                    SessionValidation.Unavailable
                } else {
                    SessionValidation.Rejected
                }
        }
    }
}


/** Distinguishes transient validation transport failures from revoked/unauthorized sessions. */
private fun String.isTransientValidationFailure(): Boolean {
    if (this == "native_bridge_unavailable" || this == "invalid_native_auth_response") return true
    if (startsWith("Supabase authentication transport failed:")) return true
    val status = substringAfter(
        "unexpected Supabase authentication status:",
        missingDelimiterValue = "",
    ).trim().toIntOrNull() ?: return false
    return status == 408 || status == 425 || status == 429 || status in 500..599
}
