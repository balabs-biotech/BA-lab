package com.balabs.cultureops.greentech

import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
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

    @Test
    fun registryRefreshKeepsTheActiveSiteWhenItStillExists() {
        assertEquals("site-b", resolveGreenTechActiveSiteId("site-b", listOf("site-a", "site-b")))
    }

    @Test
    fun registryRefreshMovesToTheFirstRemainingSiteWhenTheActiveSiteDisappears() {
        assertEquals("site-a", resolveGreenTechActiveSiteId("site-b", listOf("site-a", "site-c")))
    }

    @Test
    fun anEmptyRegistryClearsTheActiveSite() {
        assertNull(resolveGreenTechActiveSiteId("site-b", emptyList()))
    }

    @Test
    fun registryRefreshNeverKeepsOrSelectsBlankSiteIds() {
        assertEquals("site-a", resolveGreenTechActiveSiteId("", listOf("", "site-a")))
        assertNull(resolveGreenTechActiveSiteId(null, listOf("", "  ")))
    }

    @Test
    fun aNewRegistrySelectsItsFirstSiteWhenThereWasNoActiveSite() {
        assertEquals("site-a", resolveGreenTechActiveSiteId(null, listOf("site-a", "site-b")))
    }
}
