package com.balabs.cultureops.greentech

import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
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
}
