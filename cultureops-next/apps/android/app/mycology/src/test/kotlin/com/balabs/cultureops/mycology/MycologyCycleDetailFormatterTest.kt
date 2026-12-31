package com.balabs.cultureops.mycology

import org.junit.Assert.assertEquals
import org.junit.Test

class MycologyCycleDetailFormatterTest {
    @Test
    fun formatsCycleMetadataAndChronologicalEvents() {
        val result = MycologyCycleDetailFormatter.format(
            cycleId = "cycle-001",
            status = "Fructification",
            culture = "pleurotus-ostreatus",
            material = "straw-01",
            eventCount = 3,
            lastFlush = 2,
            eventDescriptions = listOf("Inoculation", "Récolte · flush 1, 120.0 g", "Récolte · flush 2, 95.0 g"),
        )

        assertEquals(
            listOf(
                "cycle-001",
                "Statut : Fructification",
                "Culture : pleurotus-ostreatus",
                "Substrat : straw-01",
                "Événements : 3 · Récoltes : 2",
                "Historique",
                "• Inoculation",
                "• Récolte · flush 1, 120.0 g",
                "• Récolte · flush 2, 95.0 g",
            ),
            result,
        )
    }

    @Test
    fun formatsEmptyHistoryExplicitly() {
        val result = MycologyCycleDetailFormatter.format(
            cycleId = "cycle-002",
            status = "Incubation",
            culture = "strain-02",
            material = "substrate-02",
            eventCount = 0,
            lastFlush = 0,
            eventDescriptions = emptyList(),
        )

        assertEquals("Aucun événement enregistré.", result.last())
    }
}
