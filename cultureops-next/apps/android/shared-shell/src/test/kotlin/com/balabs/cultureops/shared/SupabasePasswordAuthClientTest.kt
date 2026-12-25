package com.balabs.cultureops.shared

import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.json.JSONObject
import org.junit.Test

class SupabasePasswordAuthClientTest {
    @Test
    fun sendsPasswordGrantAndReturnsTokensForSessionValidation() {
        val transport = RecordingTransport(
            HttpResult(200, """{"access_token":"access-1","refresh_token":"refresh-1"}"""),
        )
        val client = SupabasePasswordAuthClient("https://example.supabase.co/", "publishable-key", transport)

        assertEquals(
            PasswordSignInResult.Success(SessionTokens("access-1", "refresh-1")),
            client.signIn(" field@example.test ", "correct-horse"),
        )
        assertEquals(
            "https://example.supabase.co/auth/v1/token?grant_type=password",
            transport.url,
        )
        assertEquals("publishable-key", transport.apiKey)
        val requestBody = JSONObject(requireNotNull(transport.body))
        assertEquals("field@example.test", requestBody.getString("email"))
        assertEquals("correct-horse", requestBody.getString("password"))
    }

    @Test
    fun rejectsInvalidCredentialsWithoutReturningTokens() {
        val client = SupabasePasswordAuthClient(
            "https://example.supabase.co",
            "publishable-key",
            RecordingTransport(HttpResult(401, """{"error":"invalid_credentials"}""")),
        )

        assertEquals(PasswordSignInResult.Rejected, client.signIn("field@example.test", "wrong"))
    }

    @Test
    fun treatsRateLimitAndServerErrorsAsTransient() {
        val rateLimited = SupabasePasswordAuthClient(
            "https://example.supabase.co",
            "key",
            RecordingTransport(HttpResult(429, "slow down")),
        )
        val unavailable = SupabasePasswordAuthClient(
            "https://example.supabase.co",
            "key",
            RecordingTransport(HttpResult(503, "unavailable")),
        )

        assertEquals(PasswordSignInResult.NetworkFailure, rateLimited.signIn("a@b.test", "secret"))
        assertEquals(PasswordSignInResult.NetworkFailure, unavailable.signIn("a@b.test", "secret"))
    }

    @Test
    fun rejectsMalformedTokenResponse() {
        val client = SupabasePasswordAuthClient(
            "https://example.supabase.co",
            "key",
            RecordingTransport(HttpResult(200, """{"access_token":"access-only"}""")),
        )

        assertEquals(PasswordSignInResult.Rejected, client.signIn("a@b.test", "secret"))
    }

    @Test
    fun rejectsInvalidConfigurationAndBlankCredentialsBeforeTransport() {
        val transport = RecordingTransport(HttpResult(200, "{}"))
        val insecure = SupabasePasswordAuthClient("http://example.supabase.co", "key", transport)
        val valid = SupabasePasswordAuthClient("https://example.supabase.co", "key", transport)

        assertEquals(PasswordSignInResult.Rejected, insecure.signIn("a@b.test", "secret"))
        assertEquals(PasswordSignInResult.Rejected, valid.signIn(" ", "secret"))
        assertEquals(PasswordSignInResult.Rejected, valid.signIn("a@b.test", " "))
        assertNull(transport.url)
    }

    @Test
    fun reportsTransportFailureWithoutLeakingCredentialMaterial() {
        val transport = object : SupabaseHttpTransport {
            override fun post(url: String, publishableKey: String, jsonBody: String): HttpResult {
                throw java.io.IOException("offline")
            }
        }
        val client = SupabasePasswordAuthClient("https://example.supabase.co", "key", transport)

        assertEquals(
            PasswordSignInResult.NetworkFailure,
            client.signIn("field@example.test", "secret-password"),
        )
    }

    private class RecordingTransport(private val response: HttpResult) : SupabaseHttpTransport {
        var url: String? = null
        var apiKey: String? = null
        var body: String? = null

        override fun post(url: String, publishableKey: String, jsonBody: String): HttpResult {
            this.url = url
            apiKey = publishableKey
            body = jsonBody
            return response
        }
    }
}
