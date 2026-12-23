package com.balabs.cultureops.greentech

import java.io.IOException
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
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

        assertTrue(runCatching { reader.list("", "org-1") }.isFailure)
        assertTrue(runCatching { reader.list("access", "") }.isFailure)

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

 
    @Test
    fun createsSiteWithoutCoordinatesAndReturnsSavedSite() {
        val transport = RecordingTransport(
            GreenTechRestResponse(
                201,
                """[{"id":"site-new","name":"Ferme pilote","code":"F-01","location_type":"farm","latitude":null,"longitude":null}]""",
            ),
        )
        val reader = GreenTechSiteReader("https://example.supabase.co", "publishable", transport)

        val site = reader.create(
            "access-private",
            "org-1",
            code = "F-01",
            name = "Ferme pilote",
            locationType = "farm",
        )

        assertEquals("site-new", site.id)
        assertNull(site.latitude)
        assertNull(site.longitude)
        assertTrue(transport.postUrl?.contains("/rest/v1/locations?select=") == true)
        assertTrue(transport.postBody?.contains("\"organization_id\":\"org-1\"") == true)
        assertTrue(transport.postBody?.contains("\"coordinate_source\":null") == true)
    }

    @Test
    fun createsAssistantImportedSiteWithConfirmedCoordinatesAndMetadata() {
        val transport = RecordingTransport(
            GreenTechRestResponse(
                201,
                """[{"id":"site-imported","name":"Verger","code":"V-01","location_type":"farm","latitude":36.75,"longitude":5.08}]""",
            ),
        )
        val reader = GreenTechSiteReader("https://example.supabase.co", "publishable", transport)

        reader.create(
            "access-private", "org-1", "V-01", "Verger", "farm",
            latitude = 36.75,
            longitude = 5.08,
            metadata = org.json.JSONObject().put("crop", "olivier").put("area_ha", 2.5),
        )

        assertTrue(transport.postBody?.contains("\"coordinate_source\":\"user_confirmed\"") == true)
        assertTrue(transport.postBody?.contains("\"crop\":\"olivier\"") == true)
        assertTrue(transport.postBody?.contains("\"area_ha\":2.5") == true)
    }

    @Test
    fun rejectsPartialCoordinatesWhenCreatingSite() {
        val transport = RecordingTransport(GreenTechRestResponse(201, "[]"))
        val reader = GreenTechSiteReader("https://example.supabase.co", "publishable", transport)
        val failure = runCatching {
            reader.create("access-private", "org-1", "F-02", "Ferme", latitude = 36.75)
        }.exceptionOrNull()
        assertEquals(true, failure is IllegalArgumentException)
        assertNull(transport.postBody)
    }

    @Test
    fun confirmsCoordinatesOnlyAsAPairAndScopesUpdateToOrganizationAndSite() {
        val transport = RecordingTransport(
            GreenTechRestResponse(
                200,
                """[{"id":"site-1","name":"Parcelle Nord","code":"N-01","location_type":"plot","latitude":36.75,"longitude":5.08}]""",
            ),
        )
        val reader = GreenTechSiteReader("https://example.supabase.co", "publishable", transport)

        val failure = runCatching {
            reader.updateCoordinates("access-private", "org-1", "site-1", 36.75, null)
        }.exceptionOrNull()
        assertTrue(failure is IllegalArgumentException)
        assertNull(transport.patchUrl)

        val updated = reader.updateCoordinates("access-private", "org-1", "site-1", 36.75, 5.08)

        assertEquals(36.75, updated.latitude!!, 0.00001)
        assertEquals(5.08, updated.longitude!!, 0.00001)
        assertTrue(transport.patchUrl?.contains("organization_id=eq.org-1") == true)
        assertTrue(transport.patchUrl?.contains("id=eq.site-1") == true)
        assertTrue(transport.patchBody?.contains("\"coordinate_source\":\"user_confirmed\"") == true)
    }

    private class RecordingTransport(private val response: GreenTechRestResponse) : GreenTechRestTransport {
        var url: String? = null
        var apiKey: String? = null
        var authorization: String? = null
        var postUrl: String? = null
        var patchUrl: String? = null
        var postBody: String? = null
        var patchBody: String? = null
        var preference: String? = null

        override fun post(url: String, publishableKey: String, accessToken: String, jsonBody: String): GreenTechRestResponse {
            postUrl = url
            postBody = jsonBody
            preference = "return=representation"
            authorization = "Bearer $accessToken"
            return response
        }

        override fun patch(url: String, publishableKey: String, accessToken: String, jsonBody: String): GreenTechRestResponse {
            patchUrl = url
            patchBody = jsonBody
            authorization = "Bearer $accessToken"
            return response
        }

        override fun get(url: String, publishableKey: String, accessToken: String): GreenTechRestResponse {
            this.url = url
            apiKey = publishableKey
            authorization = "Bearer $accessToken"
            return response
        }
    }
}
