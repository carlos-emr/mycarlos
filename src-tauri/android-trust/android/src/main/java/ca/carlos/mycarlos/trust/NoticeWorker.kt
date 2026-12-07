package ca.carlos.mycarlos.trust

import android.content.Context
import androidx.work.Worker
import androidx.work.WorkerParameters

/**
 * The WorkManager job of the periodic check (#643): a thin shell over [NoticeRun], which holds all of
 * what it does. WorkManager creates it by name (the class is kept by `consumer-rules.pro`), in a cold
 * process with no Tauri and no vault.
 *
 * A run that could not start because the phone is not ready (the first unlock after a boot has not
 * happened, the Keystore is busy) asks to be retried with WorkManager's back-off; every other outcome,
 * including a failed request, is a finished run: the next one is an hour away and Rust has already
 * recorded the back-off for a Portal that did not answer. An unexpected exception is a retry too, and
 * is never logged (it could carry a value).
 */
class NoticeWorker(context: Context, parameters: WorkerParameters) : Worker(context, parameters) {
    override fun doWork(): Result =
        try {
            when (NoticeRun.once(applicationContext)) {
                NoticeRun.Next.DONE -> Result.success()
                NoticeRun.Next.RETRY -> Result.retry()
            }
        } catch (_: Throwable) {
            Result.retry()
        }
}
