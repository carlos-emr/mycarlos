package ca.carlos.mycarlos.trust

import android.Manifest
import android.app.Notification
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.content.Context
import android.content.Intent
import android.content.pm.PackageManager
import android.os.Build
import android.text.format.DateFormat
import java.text.ParseException
import java.text.SimpleDateFormat
import java.util.Locale

/**
 * The ONE notice of the periodic check (#643): "A new document is waiting. Unlock myCarlos to see it."
 * (the desktop tray's sentence, `native-tray-waiting`, in the phone's language; a test keeps the seven
 * string files equal to Fluent).
 *
 * Fixed words, no placeholder: it names no clinic, person or document and carries no extra, so there is
 * nothing a bystander, the notification log or another app can learn from it but "something is
 * waiting". Ben's decision (1 Dec 2026): the text is SHOWN on the lock screen unless the patient's own
 * phone settings say otherwise: the notice is `VISIBILITY_PRIVATE` with a public version carrying the
 * SAME generic sentence, so "hide sensitive content" and per-app lock-screen settings decide, and there
 * is no toggle of ours. A tap opens the app through its ordinary launch intent (no extras): the vault
 * stays locked until the patient unlocks it.
 *
 * One notification id: a newer notice replaces an older one, and nothing is posted when the phone's
 * Settings block notices (no permission, notices off for the app, the channel switched off): then it
 * returns false and the check simply has nothing to show. Nothing here asks for a permission: the
 * setting does, when the patient turns it on.
 *
 * PUSH PLUGS IN HERE (not built): a push wake-up runs the same worker, which comes here; no other place
 * builds this notice (see `NOTICES-DESIGN.md`).
 */
internal object NoticeNotifier {
    private const val CHANNEL = "mycarlos-waiting-v1"
    private const val TAG = "mycarlos-waiting"
    private const val ID = 1

    private fun manager(context: Context) =
        context.getSystemService(Context.NOTIFICATION_SERVICE) as NotificationManager

    /** Whether the phone would show a notice from this app right now. */
    fun allowed(context: Context): Boolean {
        if (Build.VERSION.SDK_INT >= 33 &&
            context.checkSelfPermission(Manifest.permission.POST_NOTIFICATIONS) != PackageManager.PERMISSION_GRANTED
        ) return false
        val notifications = manager(context)
        if (!notifications.areNotificationsEnabled()) return false
        if (Build.VERSION.SDK_INT >= 26) {
            val channel = notifications.getNotificationChannel(CHANNEL)
            // A channel that is not there yet is made on first use; one the patient switched off is not ours to turn on.
            if (channel != null && channel.importance == NotificationManager.IMPORTANCE_NONE) return false
        }
        return true
    }

    private fun builder(context: Context): Notification.Builder =
        if (Build.VERSION.SDK_INT >= 26) Notification.Builder(context, CHANNEL) else Notification.Builder(context)

    /** Rust's `unlockBy` (`YYYY-MM-DD`, the patient's own day) as this phone words a day and month. */
    private fun day(context: Context, unlockBy: String): String? {
        val parsed = try {
            SimpleDateFormat("yyyy-MM-dd", Locale.US).apply { isLenient = false }.parse(unlockBy)
        } catch (_: ParseException) {
            null
        } ?: return null
        val locale = context.resources.configuration.locales[0]
        return SimpleDateFormat(DateFormat.getBestDateTimePattern(locale, "dMMM"), locale).format(parsed)
    }

    /**
     * Shows the notice, naming the date to unlock by when there is one (#726): a date, nothing about
     * a document. False when the phone would not show it (nothing was posted).
     */
    fun show(context: Context, unlockBy: String = ""): Boolean {
        if (!allowed(context)) return false
        val notifications = manager(context)
        if (Build.VERSION.SDK_INT >= 26) {
            notifications.createNotificationChannel(
                NotificationChannel(CHANNEL, context.getString(R.string.mycarlos_notice_title), NotificationManager.IMPORTANCE_DEFAULT)
                    .apply { lockscreenVisibility = Notification.VISIBILITY_PRIVATE },
            )
        }
        val launch = context.packageManager.getLaunchIntentForPackage(context.packageName)
            ?.addFlags(Intent.FLAG_ACTIVITY_NEW_TASK or Intent.FLAG_ACTIVITY_CLEAR_TOP)
            ?: return false
        val pending = PendingIntent.getActivity(
            context, 0, launch, PendingIntent.FLAG_UPDATE_CURRENT or PendingIntent.FLAG_IMMUTABLE,
        )
        val title = context.getString(R.string.mycarlos_notice_title)
        val text = day(context, unlockBy)
            ?.let { context.getString(R.string.mycarlos_notice_waiting_by, it) }
            ?: context.getString(R.string.mycarlos_notice_waiting)
        // What a locked screen shows when the patient's settings hide sensitive content: the same sentence.
        val publicVersion = builder(context)
            .setSmallIcon(R.drawable.mycarlos_notice)
            .setContentTitle(title)
            .setContentText(text)
            .build()
        val notice = builder(context)
            .setSmallIcon(R.drawable.mycarlos_notice)
            .setContentTitle(title)
            .setContentText(text)
            // The dated sentence is longer than one line: opened, the notice shows all of it.
            .setStyle(Notification.BigTextStyle().bigText(text))
            .setVisibility(Notification.VISIBILITY_PRIVATE)
            .setPublicVersion(publicVersion)
            .setAutoCancel(true)
            .setOnlyAlertOnce(true)
            .setContentIntent(pending)
            .build()
        notifications.notify(TAG, ID, notice)
        return true
    }
}
