package com.balabs.cultureops.mycology

import com.balabs.cultureops.shared.LocalOperationIdentity
import com.balabs.cultureops.shared.ProtectedOperationResult
import com.balabs.cultureops.shared.SessionOperationResult
import com.balabs.cultureops.shared.SessionState
import com.balabs.cultureops.shared.SupabaseSessionOperationRunner

/** Mycology-owned contract for the shared identity/session capability. */
internal interface MycologySessionPort {
    fun executeAuthenticated(
        operation: (accessToken: String) -> MycologySyncResult,
        callback: (MycologyProtectedResult<MycologySyncResult>) -> Unit,
    )
    fun restore(callback: (MycologySessionRestoreResult) -> Unit)

    /** Last server-validated identity, usable only as a local SQLite partition key. */
    fun localOperationIdentity(callback: (LocalOperationIdentity?) -> Unit)
}

internal sealed interface MycologyProtectedResult<out T> {
    data class Success<T>(val value: T) : MycologyProtectedResult<T>
    data object SessionUnavailable : MycologyProtectedResult<Nothing>
    data class Failure(val cause: Exception) : MycologyProtectedResult<Nothing>
}

internal sealed interface MycologySessionRestoreResult {
    data object Authenticated : MycologySessionRestoreResult
    data object Offline : MycologySessionRestoreResult
    data object ReauthenticationRequired : MycologySessionRestoreResult
    data object SignedOut : MycologySessionRestoreResult
    data class Failure(val cause: Exception) : MycologySessionRestoreResult
}

/** Adapter from the shared authentication capability to Mycology's own session port. */
internal class AndroidMycologySessionPort(
    private val delegate: SupabaseSessionOperationRunner,
) : MycologySessionPort {
    override fun executeAuthenticated(
        operation: (String) -> MycologySyncResult,
        callback: (MycologyProtectedResult<MycologySyncResult>) -> Unit,
    ) {
        delegate.executeAuthenticated(operation) { result ->
            callback(
                when (result) {
                    is ProtectedOperationResult.Success -> MycologyProtectedResult.Success(result.value)
                    ProtectedOperationResult.SessionUnavailable -> MycologyProtectedResult.SessionUnavailable
                    is ProtectedOperationResult.Failure -> MycologyProtectedResult.Failure(result.cause)
                },
            )
        }
    }

    override fun restore(callback: (MycologySessionRestoreResult) -> Unit) {
        delegate.restore { result ->
            callback(
                when (result) {
                    is SessionOperationResult.Failure -> MycologySessionRestoreResult.Failure(result.cause)
                    is SessionOperationResult.Success -> when (result.state) {
                        is SessionState.Authenticated -> MycologySessionRestoreResult.Authenticated
                        SessionState.Offline -> MycologySessionRestoreResult.Offline
                        SessionState.ReauthenticationRequired -> MycologySessionRestoreResult.ReauthenticationRequired
                        SessionState.SignedOut -> MycologySessionRestoreResult.SignedOut
                    }
                },
            )
        }
    }

    override fun localOperationIdentity(callback: (LocalOperationIdentity?) -> Unit) {
        delegate.localOperationIdentity(callback)
    }
}
