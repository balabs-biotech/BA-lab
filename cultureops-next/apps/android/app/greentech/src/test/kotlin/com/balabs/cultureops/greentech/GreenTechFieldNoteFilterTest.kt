package com.balabs.cultureops.greentech

import org.junit.Assert.assertEquals
import org.junit.Test

class GreenTechFieldNoteFilterTest {
    private val notes = listOf(
        GreenTechFieldNote("1", "Sol humide", "Description", "soil", "2026-12-22", "manual"),
        GreenTechFieldNote("2", "Feuilles jaunes", "Description", "crop", "2026-12-21", "external_llm"),
        GreenTechFieldNote("3", "Pluie", "Description", "weather", null, "manual"),
    )

    @Test
    fun categoryAndOriginFiltersCanBeCombined() {
        val result = filterGreenTechFieldNotes(notes, category = "soil", origin = "manual")
        assertEquals(listOf("1"), result.map { it.id })
    }

    @Test
    fun allFiltersPreserveEveryNoteAndUnknownFilterMatchesNothing() {
        assertEquals(notes, filterGreenTechFieldNotes(notes))
        assertEquals(emptyList<GreenTechFieldNote>(), filterGreenTechFieldNotes(notes, category = "unknown"))
        assertEquals(emptyList<GreenTechFieldNote>(), filterGreenTechFieldNotes(notes, origin = "sensor"))
    }

    @Test
    fun externalAssistantFilterDoesNotMislabelManualNotes() {
        val result = filterGreenTechFieldNotes(notes, origin = "external_llm")
        assertEquals(listOf("2"), result.map { it.id })
    }
}
