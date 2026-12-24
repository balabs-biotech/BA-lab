package com.balabs.cultureops.greentech

import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

class GreenTechFieldNoteRequestTest {
    @Test
    fun currentRequestForAnAvailableSiteAndOrganizationCanBeApplied() {
        assertTrue(shouldApplyGreenTechFieldNotesResult(4, 4, "org-a", "org-a", "site-a", listOf("site-a")))
    }

    @Test
    fun olderRequestCannotReplaceNewerJournalSelection() {
        assertFalse(shouldApplyGreenTechFieldNotesResult(3, 4, "org-a", "org-a", "site-a", listOf("site-a")))
    }

    @Test
    fun responseFromPreviousOrganizationIsIgnored() {
        assertFalse(shouldApplyGreenTechFieldNotesResult(4, 4, "org-a", "org-b", "site-a", listOf("site-a")))
    }

    @Test
    fun responseForRemovedSiteIsIgnored() {
        assertFalse(shouldApplyGreenTechFieldNotesResult(4, 4, "org-a", "org-a", "site-a", listOf("site-b")))
    }

    @Test
    fun blankSiteIdCannotReceiveJournalResponse() {
        assertFalse(shouldApplyGreenTechFieldNotesResult(4, 4, "org-a", "org-a", " ", listOf("site-a")))
    }
}
