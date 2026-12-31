package com.balabs.cultureops.mycology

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
        assertEquals(
            MycologyPeriodicDisposition.RETRY,
            periodicDisposition(MycologySyncResult.Rejected("sync_worker_failed")),
        )
        assertEquals(
            MycologyPeriodicDisposition.RETRY,
            periodicDisposition(MycologySyncResult.Rejected("authentication_unavailable")),
        )
        assertEquals(
            MycologyPeriodicDisposition.RETRY,
            periodicDisposition(MycologySyncResult.Rejected("local_storage_unavailable")),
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
            periodicDisposition(MycologySyncResult.Rejected("invalid_configuration")),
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
