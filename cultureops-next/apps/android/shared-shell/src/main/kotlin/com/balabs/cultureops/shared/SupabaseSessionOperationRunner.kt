package com.balabs.cultureops.shared

import java.util.concurrent.Executor

/** Result delivered to the UI without exposing either session token. */
sealed interface SessionOperationResult {
    data class Success(val state: SessionState) : SessionOperationResult
    data class Failure(val cause: Exception) : SessionOperationResult
}

/**
 * Keeps synchronous HTTP, Keystore and JNI work off the Android main thread.
 * The caller supplies a worker executor and an executor appropriate for UI callbacks.
 */
class SupabaseSessionOperationRunner internal constructor(
    private val coordinator: SupabaseSessionCoordinator,
    private val worker: Executor,
    private val callbackExecutor: Executor,
) {
    fun restore(callback: (SessionOperationResult) -> Unit) =
        submit(coordinator::restore, callback)

    fun establish(tokens: SessionTokens, callback: (SessionOperationResult) -> Unit) =
        submit({ coordinator.establish(tokens) }, callback)

    fun logout(callback: (SessionOperationResult) -> Unit) =
        submit(coordinator::logout, callback)

    private fun submit(
        operation: () -> SessionState,
        callback: (SessionOperationResult) -> Unit,
    ) {
        worker.execute {
            val result = try {
                SessionOperationResult.Success(operation())
            } catch (error: Exception) {
                SessionOperationResult.Failure(error)
            }
            callbackExecutor.execute { callback(result) }
        }
    }
}
