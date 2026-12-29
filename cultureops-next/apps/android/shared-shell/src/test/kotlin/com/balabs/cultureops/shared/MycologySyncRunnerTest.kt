package com.balabs.cultureops.shared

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
        val coordinator = SupabaseSessionCoordinator(
            FakeVault(),
            FakeAuth(),
            FakeValidator(),
        )
        val sessionRunner = SupabaseSessionOperationRunner(coordinator, worker, callbacks)
        sessionRunner.establish(SessionTokens("private-access", "private-refresh")) {}
        worker.runNext()
        callbacks.runNext()

        var nativeCall: List<String>? = null
        var result: MycologySyncResult? = null
        val runner = MycologySyncRunner(
            sessionRunner = sessionRunner,
            databasePath = "/private/app/cultureops.sqlite",
            projectUrl = "https://project.supabase.co",
            publishableKey = "publishable-key",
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
        assertEquals(1, callbacks.size)
        callbacks.runNext()

        assertEquals(
            listOf(
                "/private/app/cultureops.sqlite",
                "https://project.supabase.co",
                "publishable-key",
                "private-access",
            ),
            nativeCall,
        )
        assertEquals(MycologySyncResult.Completed("delivered"), result)
    }

    @Test
    fun refreshesExpiredSessionAndRetriesTheWorkerOnlyOnce() {
        val worker = QueuedExecutor()
        val callbacks = QueuedExecutor()
        val coordinator = SupabaseSessionCoordinator(
            FakeVault(),
            FakeAuth(SessionTokens("rotated-access", "rotated-refresh")),
            FakeValidator(),
        )
        val sessionRunner = SupabaseSessionOperationRunner(coordinator, worker, callbacks)
        sessionRunner.establish(SessionTokens("expired-access", "refresh-token")) {}
        worker.runNext()
        callbacks.runNext()

        val observedTokens = mutableListOf<String>()
        var nativeCalls = 0
        var result: MycologySyncResult? = null
        val runner = MycologySyncRunner(
            sessionRunner,
            "/private/app/cultureops.sqlite",
            "https://project.supabase.co",
            "publishable-key",
            nativeBridge = { _, _, _, token ->
                observedTokens += token
                nativeCalls += 1
                if (nativeCalls == 1) {
                    """{"ok":false,"error":"session_expired"}"""
                } else {
                    """{"ok":true,"outcome":"delivered"}"""
                }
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
        val sessionRunner = SupabaseSessionOperationRunner(
            SupabaseSessionCoordinator(FakeVault(), FakeAuth(), FakeValidator()),
            worker,
            callbacks,
        )
        var invoked = false
        var result: MycologySyncResult? = null
        val runner = MycologySyncRunner(
            sessionRunner,
            "/private/app/cultureops.sqlite",
            "https://project.supabase.co",
            "publishable-key",
            nativeBridge = { _, _, _, _ ->
                invoked = true
                """{"ok":true,"outcome":"Idle"}"""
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
        val sessionRunner = SupabaseSessionOperationRunner(
            SupabaseSessionCoordinator(
                FakeVault(),
                FakeAuth(),
                FakeValidator(SessionValidation.Valid("user", "org")),
            ),
            worker,
            callbacks,
        )
        sessionRunner.establish(SessionTokens("access", "refresh")) {}
        worker.runNext()
        callbacks.runNext()

        var result: MycologySyncResult? = null
        val runner = MycologySyncRunner(
            sessionRunner,
            "/private/app/cultureops.sqlite",
            "https://project.supabase.co",
            "publishable-key",
            nativeBridge = { _, _, _, _ ->
                """{"ok":false,"error":"organization_membership_missing"}"""
            },
        )

        runner.runOnce { result = it }
        worker.runNext()
        callbacks.runNext()

        assertEquals(MycologySyncResult.Rejected("organization_membership_missing"), result)
    }

    private class QueuedExecutor : Executor {
        private val tasks = ArrayDeque<Runnable>()
        val size: Int get() = tasks.size
        override fun execute(command: Runnable) { tasks.addLast(command) }
        fun runNext() = tasks.removeFirst().run()
    }

    private class FakeVault : RefreshTokenStore {
        private var token: String? = null
        override fun save(refreshToken: String) { token = refreshToken }
        override fun restore(): String? = token
        override fun clear() { token = null }
    }

    private class FakeAuth(
        private val tokens: SessionTokens =
            SessionTokens("private-access", "private-refresh"),
    ) : SupabaseRefreshClient {
        override fun refresh(refreshToken: String) = RefreshResult.Success(tokens)
    }

    private class FakeValidator(
        private val result: SessionValidation = SessionValidation.Valid("user", "org"),
    ) : SupabaseSessionValidator {
        override fun validate(accessToken: String) = result
    }
}
