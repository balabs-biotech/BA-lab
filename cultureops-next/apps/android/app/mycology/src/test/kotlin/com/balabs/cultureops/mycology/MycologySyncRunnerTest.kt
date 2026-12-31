package com.balabs.cultureops.mycology

import com.balabs.cultureops.shared.LocalOperationIdentity
import java.util.ArrayDeque
import java.util.concurrent.Executor
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test

class MycologySyncRunnerTest {
    @Test
    fun runsNativeSyncOnBackgroundWorkerWithValidatedSessionToken() {
        val worker = QueuedExecutor()
        val callbacks = QueuedExecutor()
        val sessions = FakeSessionPort(worker, callbacks, "private-access")
        var nativeCall: List<String>? = null
        var result: MycologySyncResult? = null
        val runner = MycologySyncRunner(
            sessions, "/private/app/cultureops.sqlite",
            "https://project.supabase.co", "publishable-key",
            nativeBridge = { path, url, key, token ->
                nativeCall = listOf(path, url, key, token)
                """{"ok":true,"outcome":"delivered"}"""
            },
        )

        runner.runOnce { result = it }
        assertEquals(null, result)
        assertEquals(1, worker.size)
        worker.runNext()
        assertEquals(null, result)
        callbacks.runNext()

        assertEquals(
            listOf("/private/app/cultureops.sqlite", "https://project.supabase.co", "publishable-key", "private-access"),
            nativeCall,
        )
        assertEquals(MycologySyncResult.Completed("delivered"), result)
    }

    @Test
    fun refreshesExpiredSessionAndRetriesTheWorkerOnlyOnce() {
        val worker = QueuedExecutor()
        val callbacks = QueuedExecutor()
        val sessions = FakeSessionPort(worker, callbacks, "expired-access", "rotated-access")
        val observedTokens = mutableListOf<String>()
        var nativeCalls = 0
        var result: MycologySyncResult? = null
        val runner = MycologySyncRunner(
            sessions, "/private/app/cultureops.sqlite",
            "https://project.supabase.co", "publishable-key",
            nativeBridge = { _, _, _, token ->
                observedTokens += token
                nativeCalls += 1
                if (nativeCalls == 1) """{"ok":false,"error":"session_expired"}"""
                else """{"ok":true,"outcome":"delivered"}"""
            },
        )

        runner.runOnce { result = it }
        worker.runNext()
        callbacks.runNext()
        worker.runNext()
        callbacks.runNext()
        worker.runNext()
        callbacks.runNext()

        assertEquals(listOf("expired-access", "rotated-access"), observedTokens)
        assertEquals(MycologySyncResult.Completed("delivered"), result)
    }

    @Test
    fun doesNotCallNativeWorkerWhenSessionIsUnavailable() {
        val worker = QueuedExecutor()
        val callbacks = QueuedExecutor()
        val sessions = FakeSessionPort(worker, callbacks, null)
        var invoked = false
        var result: MycologySyncResult? = null
        val runner = MycologySyncRunner(
            sessions, "/private/app/cultureops.sqlite",
            "https://project.supabase.co", "publishable-key",
            nativeBridge = { _, _, _, _ ->
                invoked = true
                """{"ok":true,"outcome":"idle"}"""
            },
        )

        runner.runOnce { result = it }
        worker.runNext()
        callbacks.runNext()

        assertTrue(!invoked)
        assertEquals(MycologySyncResult.SessionUnavailable, result)
    }

    @Test
    fun surfacesNativeWorkerRejectionAsStableErrorCode() {
        val worker = QueuedExecutor()
        val callbacks = QueuedExecutor()
        val sessions = FakeSessionPort(worker, callbacks, "access")
        var result: MycologySyncResult? = null
        val runner = MycologySyncRunner(
            sessions, "/private/app/cultureops.sqlite",
            "https://project.supabase.co", "publishable-key",
            nativeBridge = { _, _, _, _ ->
                """{"ok":false,"error":"organization_membership_missing"}"""
            },
        )

        runner.runOnce { result = it }
        worker.runNext()
        callbacks.runNext()

        assertEquals(MycologySyncResult.Rejected("organization_membership_missing"), result)
    }

    private class FakeSessionPort(
        private val worker: QueuedExecutor,
        private val callbacks: QueuedExecutor,
        initialToken: String?,
        private val refreshedToken: String? = null,
    ) : MycologySessionPort {
        private var token = initialToken

        override fun executeAuthenticated(
            operation: (String) -> MycologySyncResult,
            callback: (MycologyProtectedResult<MycologySyncResult>) -> Unit,
        ) {
            worker.execute {
                val outcome = token?.let { MycologyProtectedResult.Success(operation(it)) }
                    ?: MycologyProtectedResult.SessionUnavailable
                callbacks.execute { callback(outcome) }
            }
        }

        override fun restore(callback: (MycologySessionRestoreResult) -> Unit) {
            worker.execute {
                token = refreshedToken
                callbacks.execute {
                    callback(
                        if (token == null) MycologySessionRestoreResult.SignedOut
                        else MycologySessionRestoreResult.Authenticated,
                    )
                }
            }
        }

        override fun localOperationIdentity(callback: (LocalOperationIdentity?) -> Unit) {
            worker.execute { callbacks.execute { callback(null) } }
        }
    }

    private class QueuedExecutor : Executor {
        private val tasks = ArrayDeque<Runnable>()
        val size: Int get() = tasks.size
        override fun execute(command: Runnable) { tasks.addLast(command) }
        fun runNext() = tasks.removeFirst().run()
    }
}
