package com.balabs.cultureops.shared

import java.util.concurrent.Executor

/** Result delivered to the UI without exposing either session token. */
sealed interface ProtectedOperationResult<out T> {
    data class Success<T>(val value: T) : ProtectedOperationResult<T>
    data object SessionUnavailable : ProtectedOperationResult<Nothing>
    data class Failure(val cause: Exception) : ProtectedOperationResult<Nothing>
}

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

    /**
     * Reads the last server-validated local partition for offline database scoping.
     * This value is not a credential and must never be used for remote authorization.
     */
    fun localOperationIdentity(callback: (LocalOperationIdentity?) -> Unit) {
        worker.execute {
            val identity = runCatching { coordinator.localOperationIdentity() }.getOrNull()
            callbackExecutor.execute { callback(identity) }
        }
    }

    /**
     * Executes a protected request on the worker while keeping the access token inside
     * the operation boundary. The callback receives only the operation result.
     */
    fun <T> executeAuthenticated(
        operation: (accessToken: String) -> T,
        callback: (ProtectedOperationResult<T>) -> Unit,
    ) {
        worker.execute {
            val token = coordinator.accessTokenForProtectedRequest()
            val result: ProtectedOperationResult<T> = if (token.isNullOrBlank()) {
                ProtectedOperationResult.SessionUnavailable
            } else {
                try {
                    ProtectedOperationResult.Success(operation(token))
                } catch (error: Exception) {
                    ProtectedOperationResult.Failure(error)
                }
            }
            callbackExecutor.execute { callback(result) }
        }
    }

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
