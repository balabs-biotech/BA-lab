package com.balabs.cultureops.shared

import android.content.Context
import java.util.concurrent.Executor

/** Assembles the production Android session components without owning executor lifecycle. */
internal object AndroidSupabaseSessionFactory {
    fun create(
        context: Context,
        projectUrl: String,
        publishableKey: String,
        worker: Executor,
        callbackExecutor: Executor,
    ): SupabaseSessionOperationRunner {
        val coordinator = SupabaseSessionCoordinator(
            refreshTokens = AndroidKeystoreRefreshTokenVault(context.applicationContext),
            refreshClient = SupabaseHttpRefreshClient(projectUrl, publishableKey),
            validator = NativeSupabaseSessionValidator(projectUrl, publishableKey),
        )
        return SupabaseSessionOperationRunner(coordinator, worker, callbackExecutor)
    }
}
