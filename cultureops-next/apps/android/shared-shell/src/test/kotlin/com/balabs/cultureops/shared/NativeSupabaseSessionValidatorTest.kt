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
    fun mapsTransportFailureAndTransientHttpStatusesToUnavailable() {
        val transportFailure = NativeSupabaseSessionValidator(
            "https://project.supabase.co",
            "public-key",
        ) { _, _, _ ->
            SupabaseSessionValidationResult.Rejected(
                "Supabase authentication transport failed: connection timed out",
            )
        }
        val rateLimited = NativeSupabaseSessionValidator(
            "https://project.supabase.co",
            "public-key",
        ) { _, _, _ ->
            SupabaseSessionValidationResult.Rejected(
                "unexpected Supabase authentication status: 429",
            )
        }

        assertEquals(SessionValidation.Unavailable, transportFailure.validate("access"))
        assertEquals(SessionValidation.Unavailable, rateLimited.validate("access"))
    }

    @Test
    fun keepsRevokedAndForbiddenSessionsAsPermanentRejections() {
        val revoked = NativeSupabaseSessionValidator(
            "https://project.supabase.co",
            "public-key",
        ) { _, _, _ ->
            SupabaseSessionValidationResult.Rejected("Supabase rejected or expired the user session")
        }
        val forbidden = NativeSupabaseSessionValidator(
            "https://project.supabase.co",
            "public-key",
        ) { _, _, _ ->
            SupabaseSessionValidationResult.Rejected("the authenticated user cannot resolve organization membership")
        }

        assertEquals(SessionValidation.Rejected, revoked.validate("access"))
        assertEquals(SessionValidation.Rejected, forbidden.validate("access"))
    }


    @Test
    fun treatsUnavailableNativeBridgeAndMalformedTransportResponseAsTransient() {
        val bridgeUnavailable = NativeSupabaseSessionValidator(
            "https://project.supabase.co",
            "public-key",
        ) { _, _, _ ->
            SupabaseSessionValidationResult.Rejected("native_bridge_unavailable")
        }
        val malformedResponse = NativeSupabaseSessionValidator(
            "https://project.supabase.co",
            "public-key",
        ) { _, _, _ ->
            SupabaseSessionValidationResult.Rejected("invalid_native_auth_response")
        }

        assertEquals(SessionValidation.Unavailable, bridgeUnavailable.validate("access"))
        assertEquals(SessionValidation.Unavailable, malformedResponse.validate("access"))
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
