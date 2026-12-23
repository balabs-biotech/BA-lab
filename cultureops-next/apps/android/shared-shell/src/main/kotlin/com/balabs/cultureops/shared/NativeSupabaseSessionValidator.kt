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
            is SupabaseSessionValidationResult.Rejected -> SessionValidation.Rejected
        }
    }
}
