package com.balabs.cultureops.greentech

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

class GreenTechEnvironmentalTimelineTest {
    @Test
    fun mergesFieldReportsAndGridEstimatesNewestFirstWithoutLosingProvenance() {
        val entries = buildGreenTechEnvironmentalTimeline(
            fieldNotes = listOf(
                GreenTechFieldNote("note-1", "Sol humide", "Après pluie", "soil", "2026-12-10T08:00:00Z", "manual"),
                GreenTechFieldNote("note-2", "Feuilles jaunes", "Observation assistée", "crop", "2026-12-12T08:00:00Z", "external_llm"),
            ),
            weatherObservations = listOf(
                GreenTechWeatherObservation("air_temperature_mean", 18.2, "degC", "2026-12-11T12:00:00Z", "gridded_estimate", 55000.0, "T2M"),
            ),
        )

        assertEquals(listOf("note-2", "weather-air_temperature_mean-2026-12-11T12:00:00Z", "note-1"), entries.map { it.id })
        assertEquals(GreenTechTimelineProvenance.USER_REPORT_MANUAL, entries[2].provenance)
        assertEquals(GreenTechTimelineProvenance.USER_REPORT_EXTERNAL_ASSISTANT, entries[0].provenance)
        assertEquals(GreenTechTimelineProvenance.GRIDDED_ESTIMATE, entries[1].provenance)
        assertEquals(18.2, entries[1].value!!, 0.00001)
        assertEquals(55000.0, entries[1].spatialResolutionMeters!!, 0.00001)
    }

    @Test
    fun fieldNoteWithoutObservationDateUsesCreatedAtAndMarksDateBasis() {
        val entries = buildGreenTechEnvironmentalTimeline(
            fieldNotes = listOf(
                GreenTechFieldNote("note-1", "Pluie", "Déclarée", "weather", null, "manual", "2026-12-13T09:00:00Z"),
            ),
        )

        assertEquals(1, entries.size)
        assertEquals("recorded_at", entries.single().dateBasis)
        assertEquals(GreenTechTimelineProvenance.USER_REPORT_MANUAL, entries.single().provenance)
        assertNull(entries.single().value)
    }

    @Test
    fun invalidOrMissingProviderTimestampsAreExcludedAndWeatherNotesRemainHumanReports() {
        val entries = buildGreenTechEnvironmentalTimeline(
            fieldNotes = listOf(
                GreenTechFieldNote("note-1", "Pluie", "Déclarée", "weather", "invalid", "manual", "invalid"),
            ),
            weatherObservations = listOf(
                GreenTechWeatherObservation("rainfall", 4.0, "mm", "", "gridded_estimate", null, "PRECTOTCORR"),
            ),
        )

        assertEquals(0, entries.size)
    }

    @Test
    fun satelliteCatalogueResultsKeepAcquisitionMetadataAndRemainExplicitlyEphemeral() {
        val entries = buildGreenTechEnvironmentalTimeline(
            satelliteScenes = listOf(
                GreenTechSatelliteScene(
                    id = "S2A_MSIL2A_20261212T103021",
                    acquiredAt = "2026-12-12T10:30:21Z",
                    cloudCoverPercent = 12.5,
                    platform = "Sentinel-2A",
                    browserUrl = "https://browser.dataspace.copernicus.eu/?id=scene",
                ),
            ),
        )

        assertEquals(1, entries.size)
        assertEquals("satellite_scene", entries.single().type)
        assertEquals("2026-12-12T10:30:21Z", entries.single().timestamp)
        assertEquals(GreenTechTimelineProvenance.SATELLITE_CATALOGUE_RESULT, entries.single().provenance)
        assertEquals(12.5, entries.single().value!!, 0.00001)
        assertEquals("https://browser.dataspace.copernicus.eu/?id=scene", entries.single().sourceUrl)
        assertEquals("catalogue_result_not_persisted", entries.single().quality)
    }

    @Test
    fun satelliteDateOnlyAcquisitionIsPlacedAtUtcStartOfDayWithoutInventingTime() {
        val entries = buildGreenTechEnvironmentalTimeline(
            satelliteScenes = listOf(
                GreenTechSatelliteScene("scene-1", "2026-12-12", null, "Sentinel-2", ""),
            ),
        )

        assertEquals("2026-12-12T00:00:00Z", entries.single().timestamp)
        assertEquals("acquisition_date", entries.single().dateBasis)
    }


    @Test
    fun satelliteSceneLinkRejectsLookalikeCopernicusHostnames() {
        val entries = buildGreenTechEnvironmentalTimeline(
            satelliteScenes = listOf(
                GreenTechSatelliteScene(
                    "scene-spoofed",
                    "2026-12-12",
                    null,
                    "Sentinel-2",
                    "https://browser.dataspace.copernicus.eu.attacker.example/scene",
                ),
            ),
        )

        assertNull(entries.single().sourceUrl)
    }


    @Test
    fun malformedSatelliteTimestampIsNotDowngradedToDateOnly() {
        val entries = buildGreenTechEnvironmentalTimeline(
            satelliteScenes = listOf(
                GreenTechSatelliteScene("scene-invalid-time", "2026-12-12Tnot-a-time", null, "Sentinel-2", ""),
            ),
        )

        assertEquals(0, entries.size)
    }


    @Test
    fun trustedCopernicusBrowserLinkRequiresExactHttpsOriginWithoutCredentials() {
        assertTrue(isTrustedCopernicusBrowserUrl("https://browser.dataspace.copernicus.eu/?id=scene"))
        assertFalse(isTrustedCopernicusBrowserUrl("http://browser.dataspace.copernicus.eu/"))
        assertFalse(isTrustedCopernicusBrowserUrl("https://browser.dataspace.copernicus.eu.attacker.example/scene"))
        assertFalse(isTrustedCopernicusBrowserUrl("https://attacker@browser.dataspace.copernicus.eu/scene"))
    }

}
