package com.balabs.cultureops.mycology

import com.balabs.cultureops.shared.NativeProductBridge
import com.balabs.cultureops.shared.ProtectedOperationResult
import com.balabs.cultureops.shared.SessionOperationResult
import com.balabs.cultureops.shared.SessionState
import com.balabs.cultureops.shared.SupabaseSessionOperationRunner
import org.json.JSONObject

/** Result of one Mycology-specific synchronization invocation. */
sealed interface MycologySyncResult {
    data class Completed(val outcome: String) : MycologySyncResult
    data class Rejected(val code: String) : MycologySyncResult
    data object SessionUnavailable : MycologySyncResult
    data object ReauthenticationRequired : MycologySyncResult
    data object Offline : MycologySyncResult
    data class Failure(val cause: Exception) : MycologySyncResult
}

/** Injectable native boundary; tests can verify token handling without loading JNI. */
internal fun interface MycologySyncNativeBridge {
    fun run(databasePath: String, projectUrl: String, publishableKey: String, accessToken: String): String?
}

/** Mycology owns its worker policy; the shared shell supplies only the authenticated session boundary. */
class MycologySyncRunner internal constructor(
    private val sessionRunner: SupabaseSessionOperationRunner,
    private val databasePath: String,
    private val projectUrl: String,
    private val publishableKey: String,
    private val nativeBridge: MycologySyncNativeBridge =
        MycologySyncNativeBridge { path, url, key, token ->
            NativeProductBridge.nativeRunMycologySyncOnce(path, url, key, token)
        },
) {
    fun runOnce(callback: (MycologySyncResult) -> Unit) {
        runAttempt(0, callback)
    }

    private fun runAttempt(attempt: Int, callback: (MycologySyncResult) -> Unit) {
        sessionRunner.executeAuthenticated(
            operation = { accessToken ->
                val response = nativeBridge.run(databasePath, projectUrl, publishableKey, accessToken)
                    ?: return@executeAuthenticated MycologySyncResult.Rejected("native_bridge_unavailable")
                val payload = JSONObject(response)
                if (payload.optBoolean("ok")) {
                    MycologySyncResult.Completed(payload.optString("outcome").ifBlank { "unknown_outcome" })
                } else {
                    MycologySyncResult.Rejected(payload.optString("error").ifBlank { "sync_worker_rejected" })
                }
            },
        ) { protectedResult ->
            val result = when (protectedResult) {
                is ProtectedOperationResult.Success -> protectedResult.value
                ProtectedOperationResult.SessionUnavailable -> MycologySyncResult.SessionUnavailable
                is ProtectedOperationResult.Failure -> MycologySyncResult.Failure(protectedResult.cause)
            }
            val expired = result == MycologySyncResult.Rejected("session_expired") ||
                result == MycologySyncResult.Completed("reauthentication_required")
            if (expired && attempt == 0) refreshSessionAndRetry(callback)
            else if (expired) callback(MycologySyncResult.ReauthenticationRequired)
            else callback(result)
        }
    }

    private fun refreshSessionAndRetry(callback: (MycologySyncResult) -> Unit) {
        sessionRunner.restore { refreshResult ->
            when (refreshResult) {
                is SessionOperationResult.Failure -> callback(MycologySyncResult.Failure(refreshResult.cause))
                is SessionOperationResult.Success -> when (refreshResult.state) {
                    is SessionState.Authenticated -> runAttempt(1, callback)
                    SessionState.Offline -> callback(MycologySyncResult.Offline)
                    SessionState.ReauthenticationRequired -> callback(MycologySyncResult.ReauthenticationRequired)
                    SessionState.SignedOut -> callback(MycologySyncResult.SessionUnavailable)
                }
            }
        }
    }
}
