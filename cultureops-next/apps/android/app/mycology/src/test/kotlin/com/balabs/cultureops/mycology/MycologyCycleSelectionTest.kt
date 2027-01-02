package com.balabs.cultureops.mycology

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

class MycologyCycleSelectionTest {
    @Test
    fun selectsTrimmedCycleIdentifier() {
        val selection = MycologyCycleSelection()

        assertTrue(selection.select("  cycle-001  "))
        assertEquals("cycle-001", selection.selectedCycleId)
    }

    @Test
    fun rejectsBlankIdentifierWithoutReplacingCurrentSelection() {
        val selection = MycologyCycleSelection()
        selection.select("cycle-001")

        assertFalse(selection.select("   "))
        assertEquals("cycle-001", selection.selectedCycleId)
    }

    @Test
    fun clearRemovesCurrentSelection() {
        val selection = MycologyCycleSelection()
        selection.select("cycle-001")

        selection.clear()

        assertEquals(null, selection.selectedCycleId)
    }
}
