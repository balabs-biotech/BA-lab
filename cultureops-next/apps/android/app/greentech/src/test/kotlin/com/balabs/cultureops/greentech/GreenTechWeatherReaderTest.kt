package com.balabs.cultureops.greentech

import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test

class GreenTechWeatherReaderTest {
    @Test
    fun refreshesNasaPowerThenReadsOrganizationScopedObservations() {
        val transport = RecordingTransport(
            postResponse = GreenTechRestResponse(200, """{"ok":true,"cached":false}"""),
            getResponse = GreenTechRestResponse(
                200,
                """[{"id":"obs-1","variable_code":"air_temperature_mean","value":18.2,"unit_code":"degC","observed_at":"2026-12-10T12:00:00Z","quality_flag":"gridded_estimate","spatial_resolution_m":55000,"metadata":{"source_parameter":"T2M"}}]""",
            ),
        )
        val reader = GreenTechWeatherReader("https://example.supabase.co", "publishable", transport)

        val observations = reader.load(
            accessToken = "access-private",
            locationId = "site-1",
            startDate = "2026-12-01",
            endDate = "2026-12-10",
        )

        assertEquals(1, observations.size)
        assertEquals("air_temperature_mean", observations.single().variableCode)
        assertEquals(18.2, observations.single().value!!, 0.00001)
        assertEquals("degC", observations.single().unitCode)
        assertEquals("T2M", observations.single().sourceParameter)
        assertTrue(transport.postUrl?.endsWith("/functions/v1/nasa-power-agroclimate") == true)
        assertTrue(transport.postBody?.contains("\"location_id\":\"site-1\"") == true)
        assertTrue(transport.getUrl?.contains("provider_code=eq.NASA_POWER") == true)
        assertTrue(transport.getUrl?.contains("dataset_code=eq.POWER_DAILY_AGRO") == true)
        assertEquals("Bearer access-private", transport.authorization)
    }

    @Test
    fun doesNotReadObservationsWhenEdgeFunctionRejectsRefresh() {
        val transport = RecordingTransport(
            postResponse = GreenTechRestResponse(403, """{"error":"write_permission_required"}"""),
            getResponse = GreenTechRestResponse(200, "[]"),
        )
        val reader = GreenTechWeatherReader("https://example.supabase.co", "publishable", transport)

        assertTrue(runCatching {
            reader.load("access", "site-1", "2026-12-01", "2026-12-10")
        }.isFailure)
        assertEquals(null, transport.getUrl)
    }

    @Test
    fun rejectsInvalidDateWindowBeforeNetwork() {
        val transport = RecordingTransport(
            GreenTechRestResponse(200, """{"ok":true}"""),
            GreenTechRestResponse(200, "[]"),
        )
        val reader = GreenTechWeatherReader("https://example.supabase.co", "publishable", transport)

        assertTrue(runCatching {
            reader.load("access", "site-1", "2025-01-01", "2026-12-10")
        }.isFailure)
        assertEquals(null, transport.postUrl)
    }

    private class RecordingTransport(
        private val postResponse: GreenTechRestResponse,
        private val getResponse: GreenTechRestResponse,
    ) : GreenTechRestTransport {
        var postUrl: String? = null
        var getUrl: String? = null
        var postBody: String? = null
        var authorization: String? = null

        override fun post(
            url: String,
            publishableKey: String,
            accessToken: String,
            jsonBody: String,
        ): GreenTechRestResponse {
            postUrl = url
            postBody = jsonBody
            authorization = "Bearer $accessToken"
            return postResponse
        }

        override fun get(url: String, publishableKey: String, accessToken: String): GreenTechRestResponse {
            getUrl = url
            authorization = "Bearer $accessToken"
            return getResponse
        }
    }
}
