package com.balabs.cultureops.shared

import org.junit.Assert.assertEquals
import org.junit.Test

class SupabaseHttpRefreshClientTest {
    @Test
    fun sendsRefreshGrantAndReturnsRotatedTokens() {
        val transport = RecordingTransport(
            HttpResult(200, """{"access_token":"access-new","refresh_token":"refresh-new"}"""),
        )
        val client = SupabaseHttpRefreshClient(
            "https://example.supabase.co/",
            "publishable-key",
            transport,
        )

        assertEquals(
            RefreshResult.Success(SessionTokens("access-new", "refresh-new")),
            client.refresh("refresh-old"),
        )
        assertEquals("https://example.supabase.co/auth/v1/token?grant_type=refresh_token", transport.url)
        assertEquals("publishable-key", transport.apiKey)
        assertEquals("""{"refresh_token":"refresh-old"}""", transport.body)
    }

    @Test
    fun rejectsUnauthorizedOrRevokedRefreshTokens() {
        val client = SupabaseHttpRefreshClient(
            "https://example.supabase.co",
            "publishable-key",
            RecordingTransport(HttpResult(401, """{"msg":"invalid refresh token"}""")),
        )

        assertEquals(RefreshResult.Rejected, client.refresh("revoked"))
    }

    @Test
    fun treatsServerErrorsAsNetworkFailureAndKeepsStoredRefreshToken() {
        val client = SupabaseHttpRefreshClient(
            "https://example.supabase.co",
            "publishable-key",
            RecordingTransport(HttpResult(503, "unavailable")),
        )

        assertEquals(RefreshResult.NetworkFailure, client.refresh("still-valid"))
    }

    @Test
    fun rateLimitedRefreshIsTransientAndDoesNotInvalidateStoredCredential() {
        val client = SupabaseHttpRefreshClient(
            "https://example.supabase.co",
            "publishable-key",
            RecordingTransport(HttpResult(429, """{"message":"rate limited"}""")),
        )

        assertEquals(RefreshResult.NetworkFailure, client.refresh("keep-this-refresh-token"))
    }

    @Test
    fun malformedSuccessfulResponseFailsClosed() {
        val client = SupabaseHttpRefreshClient(
            "https://example.supabase.co",
            "publishable-key",
            RecordingTransport(HttpResult(200, """{"access_token":"only-access"}""")),
        )

        assertEquals(RefreshResult.Rejected, client.refresh("refresh"))
    }

    @Test
    fun invalidConfigurationAndBlankRefreshTokenAreRejectedBeforeTransport() {
        val transport = RecordingTransport(HttpResult(200, "{}"))
        val invalidUrl = SupabaseHttpRefreshClient("http://example.supabase.co", "key", transport)
        val valid = SupabaseHttpRefreshClient("https://example.supabase.co", "key", transport)

        assertEquals(RefreshResult.Rejected, invalidUrl.refresh("refresh"))
        assertEquals(RefreshResult.Rejected, valid.refresh(" "))
        assertEquals(null, transport.url)
    }

    @Test
    fun transportExceptionIsReportedAsNetworkFailure() {
        val transport = object : SupabaseHttpTransport {
            override fun post(url: String, publishableKey: String, jsonBody: String): HttpResult {
                throw java.io.IOException("offline")
            }
        }
        val client = SupabaseHttpRefreshClient("https://example.supabase.co", "key", transport)

        assertEquals(RefreshResult.NetworkFailure, client.refresh("refresh"))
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
