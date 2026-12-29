package com.balabs.cultureops.shared

import android.content.Context
import java.util.concurrent.Executor

/** The session lifecycle and Mycology worker composed for the installed Mycology app. */
data class AndroidMycologySyncComponents(
    val sessions: SupabaseSessionOperationRunner,
    val sync: MycologySyncRunner,
)

/**
 * Builds the production Android Mycology sync path.
 *
 * The caller supplies Supabase public configuration and owns executor lifecycle.
 * Access/refresh tokens remain inside the session coordinator and the native call.
 */
object AndroidMycologySyncFactory {
    fun create(
        context: Context,
        projectUrl: String,
        publishableKey: String,
        worker: Executor,
        callbackExecutor: Executor,
    ): AndroidMycologySyncComponents {
        val applicationContext = context.applicationContext
        val sessions = AndroidSupabaseSessionFactory.create(
            applicationContext,
            projectUrl,
            publishableKey,
            worker,
            callbackExecutor,
        )
        val databasePath = applicationContext.filesDir
            .resolve("cultureops-next.sqlite")
            .absolutePath
        val sync = MycologySyncRunner(
            sessions,
            databasePath,
            projectUrl,
            publishableKey,
        )
        return AndroidMycologySyncComponents(sessions, sync)
    }
}
