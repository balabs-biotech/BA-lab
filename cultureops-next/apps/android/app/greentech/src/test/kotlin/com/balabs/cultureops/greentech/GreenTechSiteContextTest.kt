package com.balabs.cultureops.greentech

import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

class GreenTechSiteContextTest {
    @Test
    fun selectingTheCurrentSiteDoesNotResetItsContext() {
        assertFalse(shouldSwitchGreenTechSiteContext("site-a", "site-a"))
    }

    @Test
    fun selectingAnotherSiteResetsTheSharedContext() {
        assertTrue(shouldSwitchGreenTechSiteContext("site-a", "site-b"))
    }

    @Test
    fun aMissingSelectionDoesNotReplaceTheActiveSite() {
        assertFalse(shouldSwitchGreenTechSiteContext("site-a", null))
        assertFalse(shouldSwitchGreenTechSiteContext("site-a", ""))
    }

    @Test
    fun theFirstValidSiteCanBecomeActive() {
        assertTrue(shouldSwitchGreenTechSiteContext(null, "site-a"))
    }
}
