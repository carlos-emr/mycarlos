package ca.carlos.mycarlos.trust

import android.app.ActivityManager

/**
 * Whether the app is in front of the patient right now. The periodic check must not run then: the
 * patient is looking at myCarlos (it asks nothing and keeps nothing; the next run, an interval away,
 * does it). `mayRun` of `NoticeCheck.prepare` / `finish` is the opposite of this.
 *
 * Read from this process's own importance, which needs no permission. "Foreground" is an activity the
 * patient is using; "visible" is one on the screen but not focused (a dialog over it, split screen). A
 * background job's process is neither, so the worker itself does not look like the app in front.
 * UNPROVEN on a phone: the process importance a WorkManager job runs under is what CI's emulator job
 * (and a real phone) has to confirm; if it ever read as "in front" the check would never run, which
 * fails closed (no request is made).
 */
internal object NoticeProcess {
    fun inFront(): Boolean {
        val me = ActivityManager.RunningAppProcessInfo()
        ActivityManager.getMyMemoryState(me)
        return me.importance == ActivityManager.RunningAppProcessInfo.IMPORTANCE_FOREGROUND ||
            me.importance == ActivityManager.RunningAppProcessInfo.IMPORTANCE_VISIBLE
    }
}
