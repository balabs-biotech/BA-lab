package com.balabs.cultureops.mycology

import com.balabs.cultureops.shared.LocalOperationIdentity
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test

class MycologyLocalIdentityPortTest {
    @Test
    fun exposesLastValidatedIdentityForLocalPartitioning() {
        val identity = LocalOperationIdentity("user-1", "org-1")
        val port = FakeMycologySessionPort(identity)
        var observed: LocalOperationIdentity? = null

        port.localOperationIdentity { observed = it }

        assertEquals(identity, observed)
    }

    @Test
    fun keepsLocalOperationsLockedWhenNoValidatedIdentityExists() {
        val port = FakeMycologySessionPort(null)
        var observed: LocalOperationIdentity? = LocalOperationIdentity("stale", "stale")

        port.localOperationIdentity { observed = it }

        assertNull(observed)
    }

    private class FakeMycologySessionPort(
        private val identity: LocalOperationIdentity?,
    ) : MycologySessionPort {
        override fun executeAuthenticated(
            operation: (accessToken: String) -> MycologySyncResult,
            callback: (MycologyProtectedResult<MycologySyncResult>) -> Unit,
        ) = callback(MycologyProtectedResult.SessionUnavailable)

        override fun restore(callback: (MycologySessionRestoreResult) -> Unit) =
            callback(MycologySessionRestoreResult.Offline)

        override fun localOperationIdentity(callback: (LocalOperationIdentity?) -> Unit) =
            callback(identity)
    }
}
