package ca.carlos.mycarlos.trust

import android.content.Context
import androidx.work.Constraints
import androidx.work.ExistingPeriodicWorkPolicy
import androidx.work.ExistingWorkPolicy
import androidx.work.NetworkType
import androidx.work.OneTimeWorkRequest
import androidx.work.PeriodicWorkRequest
import androidx.work.WorkManager
import java.util.concurrent.TimeUnit

/**
 * When the periodic check runs (#643). WorkManager is ONE trigger of [NoticeRun]; it decides only WHEN.
 *
 * - Every hour, flexible over the last quarter hour (the floor Android allows a periodic job is 15
 *   minutes; "about every hour" is what the setting promises, and Doze, Battery saver and some makers'
 *   power managers can delay or stop it, which an app cannot fix), only with a network connection.
 * - Unique: turning the setting on twice, or a reboot, never makes two schedules (`KEEP`).
 * - Survives a reboot (WorkManager re-schedules itself). Nothing here needs a boot receiver, a foreground
 *   service, an exact alarm or any Google service: WorkManager, the Keystore and `HttpsURLConnection`
 *   only, so the same build works from Google Play and as a direct APK.
 *
 * PUSH PLUGS IN HERE (not built): a push wake-up would call [runNow], which runs the same worker once;
 * it must not show a notice itself and its payload must carry no document data (see `NOTICES-DESIGN.md`).
 */
internal object NoticeScheduler {
    private const val PERIODIC = "mycarlos-notice-check-v1"
    private const val ONCE = "mycarlos-notice-check-now-v1"

    private val online = Constraints.Builder().setRequiredNetworkType(NetworkType.CONNECTED).build()

    /** Schedules the hourly check (kept if it is already scheduled). */
    fun enable(context: Context) {
        val request = PeriodicWorkRequest.Builder(NoticeWorker::class.java, 60, TimeUnit.MINUTES, 15, TimeUnit.MINUTES)
            .setConstraints(online)
            .build()
        WorkManager.getInstance(context).enqueueUniquePeriodicWork(PERIODIC, ExistingPeriodicWorkPolicy.KEEP, request)
    }

    /** Stops the hourly check, and a pending immediate one. */
    fun cancel(context: Context) {
        val work = WorkManager.getInstance(context)
        work.cancelUniqueWork(PERIODIC)
        work.cancelUniqueWork(ONCE)
    }

    /** Runs the check once, as soon as there is a network connection (the debug "Check now"; a push, later). */
    fun runNow(context: Context) {
        val request = OneTimeWorkRequest.Builder(NoticeWorker::class.java).setConstraints(online).build()
        WorkManager.getInstance(context).enqueueUniqueWork(ONCE, ExistingWorkPolicy.REPLACE, request)
    }
}
