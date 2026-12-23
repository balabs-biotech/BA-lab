package com.balabs.cultureops.greentech

import org.json.JSONObject
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test

class GreenTechSatelliteReaderTest {
    @Test
    fun searchesCopernicusCatalogueWithValidatedSiteAndFilters() {
        val transport = RecordingTransport(
            GreenTechRestResponse(
                200,
                """{"ok":true,"provider":"Copernicus Data Space STAC","scenes_found":1,"scenes":[{"id":"S2A_20261210","acquired_at":"2026-12-10T10:30:00Z","cloud_cover_percent":12.5,"platform":"sentinel-2a","browser_url":"https://browser.dataspace.copernicus.eu/?date=2026-12-10"}]}""",
            ),
        )
        val reader = GreenTechSatelliteReader("https://example.supabase.co", "publishable", transport)

        val scenes = reader.search(
            "access-token",
            "site-1",
            "2026-10-01",
            "2026-12-10",
            maxCloudCover = 40.0,
            limit = 8,
        )

        assertEquals(1, scenes.size)
        assertEquals("S2A_20261210", scenes.single().id)
        assertEquals(12.5, scenes.single().cloudCoverPercent!!, 0.00001)
        assertTrue(transport.url?.endsWith("/functions/v1/copernicus-sentinel-catalogue") == true)
        val request = JSONObject(transport.body!!)
        assertEquals(40.0, request.optDouble("max_cloud_cover"), 0.00001)
        assertEquals(8, request.optInt("limit"))
    }


    @Test
    fun requestsAndParsesNdviPngPreviewWithStatistics() {
        val transport = RecordingTransport(
            GreenTechRestResponse(200, """{"ok":true,"scenes":[]}"""),
            binaryResponse = GreenTechBinaryRestResponse(
                200,
                byteArrayOf(0x89.toByte(), 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A, 1, 2),
                "image/png",
                mapOf(
                    "X-NDVI-Stats" to """{"mean_ndvi":0.42,"valid_pixel_percent":91.5,"cloud_mask_applied":true}""",
                    "X-Image-Date" to "2026-12-10T10:30:00Z",
                ),
            ),
        )
        val reader = GreenTechSatelliteReader("https://example.supabase.co", "publishable", transport)

        val preview = reader.previewNdvi("access-token", "site-1", "2026-12-10")

        assertEquals(10, preview.png.size)
        assertEquals(0.42, preview.meanNdvi!!, 0.00001)
        assertEquals(91.5, preview.validPixelPercent!!, 0.00001)
        assertEquals(true, preview.cloudMaskApplied)
        assertTrue(transport.binaryUrl?.endsWith("/functions/v1/earth-search-sentinel2-ndvi-preview") == true)
        assertTrue(transport.binaryBody?.contains("\"mode\":\"ndvi\"") == true)
    }

    @Test
    fun rejectsInvalidWindowAndCloudFiltersBeforeNetwork() {
        val transport = RecordingTransport(GreenTechRestResponse(200, """{"ok":true,"scenes":[]}"""))
        val reader = GreenTechSatelliteReader("https://example.supabase.co", "publishable", transport)

        assertTrue(runCatching {
            reader.search("access", "site-1", "2025-01-01", "2026-12-10")
        }.isFailure)
        assertTrue(runCatching {
            reader.search("access", "site-1", "2026-12-01", "2026-12-10", maxCloudCover = 120.0)
        }.isFailure)
        assertEquals(null, transport.url)
    }

    @Test
    fun reportsCatalogueAccessFailure() {
        val transport = RecordingTransport(GreenTechRestResponse(403, """{"error":"not_allowed"}"""))
        val reader = GreenTechSatelliteReader("https://example.supabase.co", "publishable", transport)

        assertTrue(runCatching {
            reader.search("access", "site-1", "2026-12-01", "2026-12-10")
        }.isFailure)
    }

    private class RecordingTransport(
        private val response: GreenTechRestResponse,
        private val binaryResponse: GreenTechBinaryRestResponse? = null,
    ) : GreenTechRestTransport {
        var url: String? = null
        var body: String? = null
        var binaryUrl: String? = null
        var binaryBody: String? = null

        override fun post(
            url: String,
            publishableKey: String,
            accessToken: String,
            jsonBody: String,
        ): GreenTechRestResponse {
            this.url = url
            body = jsonBody
            return response
        }

        override fun postBinary(
            url: String,
            publishableKey: String,
            accessToken: String,
            jsonBody: String,
        ): GreenTechBinaryRestResponse {
            binaryUrl = url
            binaryBody = jsonBody
            return binaryResponse ?: GreenTechBinaryRestResponse(500, byteArrayOf(), "application/json", emptyMap())
        }

        override fun get(url: String, publishableKey: String, accessToken: String) =
            GreenTechRestResponse(200, "[]")
    }
}
