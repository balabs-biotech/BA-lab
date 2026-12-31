package com.balabs.cultureops.mycology

import org.junit.Assert.assertEquals
import org.junit.Test

class MycologyHarvestFormatterTest {
    @Test
    fun formatsHarvestsChronologicallyWithCycleAndFlushContext() {
        val result = MycologyHarvestFormatter.format(
            listOf(
                MycologyHarvestRecord("cycle-b", 2, 95.0, 200L),
                MycologyHarvestRecord("cycle-a", 1, 120.0, 100L),
            ),
        )

        assertEquals(
            listOf(
                "cycle-a · Flush 1 · 120.0 g · 1970-01-01 00:01 UTC",
                "cycle-b · Flush 2 · 95.0 g · 1970-01-01 00:03 UTC",
            ),
            result,
        )
    }

    @Test
    fun explainsWhenNoHarvestsAreRecorded() {
        assertEquals(
            listOf("Aucune récolte enregistrée."),
            MycologyHarvestFormatter.format(emptyList()),
        )
    }
}
