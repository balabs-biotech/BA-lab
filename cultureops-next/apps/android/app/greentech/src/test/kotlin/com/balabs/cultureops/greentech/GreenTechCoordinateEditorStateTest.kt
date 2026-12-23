package com.balabs.cultureops.greentech

import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

class GreenTechCoordinateEditorStateTest {
    @Test
    fun coordinateEditorStartsCollapsedAndTogglesIndependentlyPerSite() {
        val state = GreenTechCoordinateEditorState()

        assertFalse(state.isExpanded("site-a"))
        assertTrue(state.toggle("site-a"))
        assertTrue(state.isExpanded("site-a"))
        assertFalse(state.isExpanded("site-b"))
        assertFalse(state.toggle("site-a"))
        assertFalse(state.isExpanded("site-a"))
    }

    @Test
    fun closingOneEditorDoesNotCloseAnother() {
        val state = GreenTechCoordinateEditorState()
        state.toggle("site-a")
        state.toggle("site-b")

        state.close("site-a")

        assertFalse(state.isExpanded("site-a"))
        assertTrue(state.isExpanded("site-b"))
    }
}
