package com.balabs.cultureops.shared

import org.json.JSONObject

/** Result of one shared-runtime Mycology sync invocation. */
sealed interface MycologySyncResult {
    data class Completed(val outcome: String) : MycologySyncResult
    data class Rejected(val code: String) : MycologySyncResult
    data object SessionUnavailable : MycologySyncResult
    data class Failure(val cause: Exception) : MycologySyncResult
}

/** Injectable JNI boundary so the session and callback lifecycle can be unit-tested. */
internal fun interface MycologySyncNativeBridge {
    fun run(
        databasePath: String,
        projectUrl: String,
        publishableKey: String,
        accessToken: String,
    ): String?
}

/**
 * Runs one native Mycology sync invocation through the validated session boundary.
 * The SupabaseSessionOperationRunner executes the blocking JNI/HTTP call on its
 * background Executor and returns only a token-free result to the callback.
 */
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
        sessionRunner.executeAuthenticated(
            operation = { accessToken ->
                val response = nativeBridge.run(
                    databasePath,
                    projectUrl,
                    publishableKey,
                    accessToken,
                ) ?: return@executeAuthenticated MycologySyncResult.Rejected(
                    "native_bridge_unavailable",
                )
                val payload = JSONObject(response)
                if (payload.optBoolean("ok")) {
                    MycologySyncResult.Completed(
                        payload.optString("outcome").ifBlank { "unknown_outcome" },
                    )
                } else {
                    MycologySyncResult.Rejected(
                        payload.optString("error").ifBlank { "sync_worker_rejected" },
                    )
                }
            },
        ) { result ->
            callback(
                when (result) {
                    is ProtectedOperationResult.Success -> result.value
                    ProtectedOperationResult.SessionUnavailable ->
                        MycologySyncResult.SessionUnavailable
                    is ProtectedOperationResult.Failure ->
                        MycologySyncResult.Failure(result.cause)
                },
            )
        }
    }
}
