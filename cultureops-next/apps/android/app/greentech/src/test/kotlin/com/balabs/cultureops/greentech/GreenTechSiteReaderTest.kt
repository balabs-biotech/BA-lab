package com.balabs.cultureops.greentech

import java.io.IOException
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test

class GreenTechSiteReaderTest {
    @Test
    fun listsOnlySitesInValidatedOrganizationAndParsesCoordinates() {
        val transport = RecordingTransport(
            GreenTechRestResponse(
                200,
                """[{"id":"site-1","name":"Parcelle Nord","code":"N-01","location_type":"plot","latitude":36.75,"longitude":5.08}]""",
            ),
        )
        val reader = GreenTechSiteReader("https://example.supabase.co/", "publishable", transport)

        val sites = reader.list("access-private", "org-1")

        assertEquals(1, sites.size)
        assertEquals("Parcelle Nord", sites.single().name)
        assertEquals(36.75, sites.single().latitude!!, 0.00001)
        assertEquals(5.08, sites.single().longitude!!, 0.00001)
        assertEquals("publishable", transport.apiKey)
        assertEquals("Bearer access-private", transport.authorization)
        assertEquals(true, transport.url?.contains("organization_id=eq.org-1"))
        assertEquals(true, transport.url?.contains("order=name.asc"))
    }

    @Test
    fun rejectsMissingSessionOrOrganizationBeforeNetwork() {
        val transport = RecordingTransport(GreenTechRestResponse(200, "[]"))
        val reader = GreenTechSiteReader("https://example.supabase.co", "publishable", transport)

        runCatching { reader.list("", "org-1") }.onSuccess { error("expected access token rejection") }
        runCatching { reader.list("access", "") }.onSuccess { error("expected organization rejection") }

        assertNull(transport.url)
    }

    @Test
    fun treatsRlsDenialAsAccessFailure() {
        val reader = GreenTechSiteReader(
            "https://example.supabase.co",
            "publishable",
            RecordingTransport(GreenTechRestResponse(403, """{"message":"RLS denied"}""")),
        )

        val failure = runCatching { reader.list("access", "org-1") }.exceptionOrNull()

        assertEquals(true, failure is IOException)
    }

    private class RecordingTransport(private val response: GreenTechRestResponse) : GreenTechRestTransport {
        var url: String? = null
        var apiKey: String? = null
        var authorization: String? = null

        override fun get(url: String, publishableKey: String, accessToken: String): GreenTechRestResponse {
            this.url = url
            apiKey = publishableKey
            authorization = "Bearer $accessToken"
            return response
        }
    }
}
