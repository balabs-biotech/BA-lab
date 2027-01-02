package com.balabs.cultureops.mycology

import androidx.work.ExistingPeriodicWorkPolicy
import org.junit.Assert.assertEquals
import org.junit.Test

class MycologyPeriodicSyncTest {
    @Test
    fun schedulerUpdatesAnExistingPeriodicRequestWhenConfigurationChanges() {
        assertEquals(ExistingPeriodicWorkPolicy.UPDATE, mycologyPeriodicWorkPolicy())
    }

    @Test
    fun offlineAndTransientFailuresAreRetried() {
        assertEquals(MycologyPeriodicDisposition.RETRY, periodicDisposition(MycologySyncResult.Offline))
        assertEquals(
            MycologyPeriodicDisposition.RETRY,
            periodicDisposition(MycologySyncResult.Failure(IllegalStateException("temporary"))),
        )
        listOf(
            "sync_worker_failed",
            "authentication_unavailable",
            "local_storage_unavailable",
            "secure_random_unavailable",
            "secure_random_encoding_failed",
            "invalid_delivery_owner_token",
            "session_validation_failed",
        ).forEach { code ->
            assertEquals(
                "$code must be retried",
                MycologyPeriodicDisposition.RETRY,
                periodicDisposition(MycologySyncResult.Rejected(code)),
            )
        }
    }

    @Test
    fun completedOrUserActionRequiredDoesNotCreateAnAggressiveRetryLoop() {
        assertEquals(
            MycologyPeriodicDisposition.COMPLETE,
            periodicDisposition(MycologySyncResult.Completed("synced")),
        )
        listOf("permanent_rejection", "invalid_configuration", "invalid_rpc_configuration").forEach { code ->
            assertEquals(
                "$code is a terminal configuration or domain rejection",
                MycologyPeriodicDisposition.COMPLETE,
                periodicDisposition(MycologySyncResult.Rejected(code)),
            )
        }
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
