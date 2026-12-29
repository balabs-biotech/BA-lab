package com.balabs.cultureops.mycology

import com.balabs.cultureops.shared.MycologySyncResult
import org.junit.Assert.assertEquals
import org.junit.Test

class MycologyPeriodicSyncTest {
    @Test
    fun offlineAndTransientFailuresAreRetried() {
        assertEquals(MycologyPeriodicDisposition.RETRY, periodicDisposition(MycologySyncResult.Offline))
        assertEquals(
            MycologyPeriodicDisposition.RETRY,
            periodicDisposition(MycologySyncResult.Failure(IllegalStateException("temporary"))),
        )
    }

    @Test
    fun completedOrUserActionRequiredDoesNotCreateAnAggressiveRetryLoop() {
        assertEquals(
            MycologyPeriodicDisposition.COMPLETE,
            periodicDisposition(MycologySyncResult.Completed("synced")),
        )
        assertEquals(
            MycologyPeriodicDisposition.COMPLETE,
            periodicDisposition(MycologySyncResult.Rejected("permanent_rejection")),
        )
        assertEquals(
            MycologyPeriodicDisposition.COMPLETE,
            periodicDisposition(MycologySyncResult.SessionUnavailable),
        )
        assertEquals(
            MycologyPeriodicDisposition.COMPLETE,
            periodicDisposition(MycologySyncResult.ReauthenticationRequired),
        )
    }
}
