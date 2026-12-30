package com.balabs.cultureops.mycology

import android.content.Context
import com.balabs.cultureops.shared.AndroidSupabaseSessionFactory
import com.balabs.cultureops.shared.SupabaseSessionOperationRunner
import java.util.concurrent.Executor

/** Mycology-specific composition; Laboratory and GreenTech do not depend on this factory. */
data class AndroidMycologySyncComponents(
    val sessions: SupabaseSessionOperationRunner,
    val sync: MycologySyncRunner,
)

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
            applicationContext, projectUrl, publishableKey, worker, callbackExecutor,
        )
        val databasePath = applicationContext.filesDir.resolve("cultureops-mycology.sqlite").absolutePath
        return AndroidMycologySyncComponents(
            sessions,
            MycologySyncRunner(AndroidMycologySessionPort(sessions), databasePath, projectUrl, publishableKey),
        )
    }
}
