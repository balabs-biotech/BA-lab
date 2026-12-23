package com.balabs.cultureops.shared

import org.junit.Assert.assertEquals
import org.junit.Test

class NativeSupabaseSessionValidatorTest {
    @Test
    fun mapsRustValidatedIdentityAndOrganizationIntoSessionScope() {
        val validator = NativeSupabaseSessionValidator("https://project.supabase.co", "public-key") {
                _, _, token ->
            assertEquals("issued-access-token", token)
            SupabaseSessionValidationResult.Authenticated("user-123", "org-456")
        }

        assertEquals(
            SessionValidation.Valid("user-123", "org-456"),
            validator.validate("issued-access-token"),
        )
    }

    @Test
    fun mapsRustRejectionToFailClosedSessionResult() {
        val validator = NativeSupabaseSessionValidator("https://project.supabase.co", "public-key") {
                _, _, _ ->
            SupabaseSessionValidationResult.Rejected("invalid_session")
        }

        assertEquals(SessionValidation.Rejected, validator.validate("expired-token"))
    }

    @Test
    fun blankAccessTokenIsRejectedWithoutCallingNativeBridge() {
        var called = false
        val validator = NativeSupabaseSessionValidator("https://project.supabase.co", "public-key") {
                _, _, _ ->
            called = true
            SupabaseSessionValidationResult.Authenticated("user", "org")
        }

        assertEquals(SessionValidation.Rejected, validator.validate(" "))
        assertEquals(false, called)
    }
}
