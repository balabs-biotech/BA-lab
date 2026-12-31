package com.balabs.cultureops.shared

import java.util.ArrayDeque
import java.util.concurrent.Executor
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test

class SupabaseSessionOperationRunnerTest {
    @Test
    fun runsSessionWorkOnWorkerAndDeliversResultOnCallbackExecutor() {
        val worker = QueuedExecutor()
        val callbacks = QueuedExecutor()
        val coordinator = SupabaseSessionCoordinator(
            FakeVault("refresh"),
            FakeAuth(RefreshResult.Success(SessionTokens("access", "rotated"))),
            FakeValidator(SessionValidation.Valid("user", "org")),
            FakeLocalIdentityStore(),
        )
        val runner = SupabaseSessionOperationRunner(coordinator, worker, callbacks)
        var result: SessionOperationResult? = null

        runner.restore { result = it }

        assertEquals(null, result)
        assertEquals(1, worker.size)
        worker.runNext()
        assertEquals(null, result)
        assertEquals(1, callbacks.size)
        callbacks.runNext()

        assertEquals(
            SessionOperationResult.Success(SessionState.Authenticated("user", "org")),
            result,
        )
    }

    @Test
    fun reportsUnexpectedStorageFailureWithoutCrashingCallbackThread() {
        val worker = QueuedExecutor()
        val callbacks = QueuedExecutor()
        val coordinator = SupabaseSessionCoordinator(
            object : RefreshTokenStore {
                override fun save(refreshToken: String) = Unit
                override fun restore(): String? = error("keystore unavailable")
                override fun clear() = Unit
            },
            FakeAuth(),
            FakeValidator(),
            FakeLocalIdentityStore(),
        )
        val runner = SupabaseSessionOperationRunner(coordinator, worker, callbacks)
        var result: SessionOperationResult? = null

        runner.restore { result = it }
        worker.runNext()
        callbacks.runNext()

        assertTrue(result is SessionOperationResult.Failure)
        assertEquals("keystore unavailable", (result as SessionOperationResult.Failure).cause.message)
    }


    @Test
    fun authenticatedRequestReceivesAccessTokenOnlyInsideWorkerOperation() {
        val worker = QueuedExecutor()
        val callbacks = QueuedExecutor()
        val coordinator = SupabaseSessionCoordinator(
            FakeVault("refresh"),
            FakeAuth(RefreshResult.Success(SessionTokens("access-private", "rotated"))),
            FakeValidator(SessionValidation.Valid("user", "org")),
            FakeLocalIdentityStore(),
        )
        val runner = SupabaseSessionOperationRunner(coordinator, worker, callbacks)
        var sessionResult: SessionOperationResult? = null
        runner.restore { sessionResult = it }
        worker.runNext()
        callbacks.runNext()
        assertTrue(sessionResult is SessionOperationResult.Success)

        var protectedResult: ProtectedOperationResult<String>? = null
        runner.executeAuthenticated(
            operation = { accessToken -> if (accessToken == "access-private") "sites:2" else "wrong-scope" },
        ) { protectedResult = it }
        assertEquals(null, protectedResult)
        worker.runNext()
        callbacks.runNext()

        assertEquals(ProtectedOperationResult.Success("sites:2"), protectedResult)
    }

    @Test
    fun authenticatedRequestIsRejectedWhenNoAccessTokenExists() {
        val worker = QueuedExecutor()
        val callbacks = QueuedExecutor()
        val coordinator = SupabaseSessionCoordinator(
            FakeVault(null),
            FakeAuth(),
            FakeValidator(),
            FakeLocalIdentityStore(),
        )
        val runner = SupabaseSessionOperationRunner(coordinator, worker, callbacks)
        var protectedResult: ProtectedOperationResult<String>? = null

        runner.executeAuthenticated(operation = { "must-not-run" }) { protectedResult = it }
        worker.runNext()
        callbacks.runNext()

        assertEquals(ProtectedOperationResult.SessionUnavailable, protectedResult)
    }

    private class QueuedExecutor : Executor {
        private val tasks = ArrayDeque<Runnable>()
        val size: Int get() = tasks.size
        override fun execute(command: Runnable) { tasks.addLast(command) }
        fun runNext() = tasks.removeFirst().run()
    }

    private class FakeLocalIdentityStore(
        private var identity: LocalOperationIdentity? = null,
    ) : LocalOperationIdentityStore {
        override fun save(identity: LocalOperationIdentity) { this.identity = identity }
        override fun restore(): LocalOperationIdentity? = identity
        override fun clear() { identity = null }
    }

    private class FakeVault(private var token: String?) : RefreshTokenStore {
        override fun save(refreshToken: String) { token = refreshToken }
        override fun restore(): String? = token
        override fun clear() { token = null }
    }

    private class FakeAuth(private val result: RefreshResult = RefreshResult.NetworkFailure) :
        SupabaseRefreshClient {
        override fun refresh(refreshToken: String): RefreshResult = result
    }

    private class FakeValidator(private val result: SessionValidation = SessionValidation.Rejected) :
        SupabaseSessionValidator {
        override fun validate(accessToken: String): SessionValidation = result
    }
}
