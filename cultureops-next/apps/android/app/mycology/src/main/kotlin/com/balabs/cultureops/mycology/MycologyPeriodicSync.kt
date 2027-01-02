package com.balabs.cultureops.mycology

import android.content.Context
import androidx.work.BackoffPolicy
import androidx.work.Constraints
import androidx.work.ExistingPeriodicWorkPolicy
import androidx.work.NetworkType
import androidx.work.PeriodicWorkRequestBuilder
import androidx.work.WorkManager
import androidx.work.Worker
import androidx.work.WorkerParameters
import com.balabs.cultureops.shared.SessionOperationResult
import com.balabs.cultureops.shared.SessionState
import java.util.concurrent.CountDownLatch
import java.util.concurrent.Executor
import java.util.concurrent.Executors
import java.util.concurrent.TimeUnit
import java.util.concurrent.atomic.AtomicReference

private const val UNIQUE_WORK_NAME = "balabs.mycology.periodic-sync"
private const val RESULT_TIMEOUT_SECONDS = 45L

internal fun mycologyPeriodicWorkPolicy(): ExistingPeriodicWorkPolicy =
    ExistingPeriodicWorkPolicy.UPDATE

/** Installs one OS-managed sync job; Android enforces the 15-minute periodic minimum. */
object MycologyPeriodicSyncScheduler {
    fun ensureScheduled(context: Context, projectUrl: String, publishableKey: String) {
        if (projectUrl.isBlank() || publishableKey.isBlank()) return

        val constraints = Constraints.Builder()
            .setRequiredNetworkType(NetworkType.CONNECTED)
            .build()
        val request = PeriodicWorkRequestBuilder<MycologyPeriodicSyncWorker>(15, TimeUnit.MINUTES)
            .setConstraints(constraints)
            .setBackoffCriteria(BackoffPolicy.EXPONENTIAL, 30, TimeUnit.SECONDS)
            .setInputData(
                androidx.work.Data.Builder()
                    .putString(MycologyPeriodicSyncWorker.INPUT_PROJECT_URL, projectUrl)
                    .putString(MycologyPeriodicSyncWorker.INPUT_PUBLISHABLE_KEY, publishableKey)
                    .build(),
            )
            .build()

        WorkManager.getInstance(context.applicationContext).enqueueUniquePeriodicWork(
            UNIQUE_WORK_NAME,
            mycologyPeriodicWorkPolicy(),
            request,
        )
    }
}

/**
 * Reuses the exact same session coordinator and Rust sync runner as the foreground action.
 * It never reads or writes the outbox directly and does not create a second queue.
 */
class MycologyPeriodicSyncWorker(
    context: Context,
    parameters: WorkerParameters,
) : Worker(context, parameters) {
    override fun doWork(): Result {
        val projectUrl = inputData.getString(INPUT_PROJECT_URL).orEmpty()
        val publishableKey = inputData.getString(INPUT_PUBLISHABLE_KEY).orEmpty()
        if (projectUrl.isBlank() || publishableKey.isBlank()) return Result.failure()

        val worker = Executors.newSingleThreadExecutor()
        val directExecutor = Executor { command -> command.run() }
        return try {
            val components = AndroidMycologySyncFactory.create(
                applicationContext,
                projectUrl,
                publishableKey,
                worker,
                directExecutor,
            )
            val restored = awaitCallback<SessionOperationResult> { callback ->
                components.sessions.restore(callback)
            } ?: return Result.retry()

            when (restored) {
                is SessionOperationResult.Failure -> return Result.retry()
                is SessionOperationResult.Success -> when (restored.state) {
                    is SessionState.Authenticated -> Unit
                    SessionState.Offline -> return Result.retry()
                    SessionState.SignedOut,
                    SessionState.ReauthenticationRequired -> return Result.success()
                }
            }

            val syncResult = awaitCallback<MycologySyncResult> { callback ->
                components.sync.runOnce(callback)
            } ?: return Result.retry()

            when (periodicDisposition(syncResult)) {
                MycologyPeriodicDisposition.COMPLETE -> Result.success()
                MycologyPeriodicDisposition.RETRY -> Result.retry()
            }
        } catch (_: InterruptedException) {
            Thread.currentThread().interrupt()
            Result.retry()
        } catch (_: Exception) {
            Result.retry()
        } finally {
            worker.shutdown()
        }
    }

    private fun <T> awaitCallback(register: ((T) -> Unit) -> Unit): T? {
        val result = AtomicReference<T?>()
        val latch = CountDownLatch(1)
        register { value ->
            result.set(value)
            latch.countDown()
        }
        return if (latch.await(RESULT_TIMEOUT_SECONDS, TimeUnit.SECONDS)) result.get() else null
    }

    companion object {
        const val INPUT_PROJECT_URL = "supabase_project_url"
        const val INPUT_PUBLISHABLE_KEY = "supabase_publishable_key"
    }
}

internal enum class MycologyPeriodicDisposition { COMPLETE, RETRY }

internal fun periodicDisposition(result: MycologySyncResult): MycologyPeriodicDisposition =
    when (result) {
        MycologySyncResult.Offline,
        is MycologySyncResult.Failure -> MycologyPeriodicDisposition.RETRY
        is MycologySyncResult.Rejected -> when (result.code) {
            "authentication_unavailable",
            "local_storage_unavailable",
            "secure_random_unavailable",
            "secure_random_encoding_failed",
            "invalid_delivery_owner_token",
            "session_validation_failed",
            "sync_worker_failed" -> MycologyPeriodicDisposition.RETRY
            else -> MycologyPeriodicDisposition.COMPLETE
        }
        is MycologySyncResult.Completed,
        MycologySyncResult.SessionUnavailable,
        MycologySyncResult.ReauthenticationRequired -> MycologyPeriodicDisposition.COMPLETE
    }
