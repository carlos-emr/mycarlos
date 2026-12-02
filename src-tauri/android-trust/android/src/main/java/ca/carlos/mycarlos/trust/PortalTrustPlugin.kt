package ca.carlos.mycarlos.trust

import android.Manifest
import android.app.Activity
import android.os.Build
import android.util.Base64
import app.tauri.annotation.Command
import app.tauri.annotation.InvokeArg
import app.tauri.annotation.Permission
import app.tauri.annotation.PermissionCallback
import app.tauri.annotation.TauriPlugin
import app.tauri.plugin.Invoke
import app.tauri.plugin.JSObject
import app.tauri.plugin.Plugin

@InvokeArg
class NoticeWrapKeyArgs {
    /** The 32 bytes, standard base64. */
    var key: String = ""
}

@InvokeArg
class NoticeScheduleArgs {
    /** Turn the periodic check on or off. */
    var on: Boolean = false

    /** The app's data folder (where `notice-keys.v1` is), kept with the choice for the worker. */
    var dir: String = ""
}

/**
 * Gives the Rust side what the platform certificate verifier needs: the application Context (and
 * through it the app's class loader, which finds the verifier's Kotlin classes from a native
 * thread). Runs once, when the plugin loads. The application context is passed, never the
 * activity, so nothing keeps an activity alive. Nothing is sent anywhere and nothing is logged.
 *
 * It is also the native bridge to the notice wrap key's Keystore home ([NoticeWrapKey]): three
 * commands, called only from the app's own Rust code (`notice_store_android.rs`), never from the page:
 * no permission or capability is granted for them. A value is never logged.
 *
 * And it is the native bridge of the notices setting (#643, `android_notices.rs`): `noticeState`,
 * `noticeRequestPermission`, `noticeSchedule` and `noticeRunNow`, the phone's half of
 * [NoticeSetting] / [NoticeNotifier] / [NoticeScheduler]. The notification permission is asked only by
 * `noticeRequestPermission`, which Rust calls only when the patient turns the switch on.
 */
@TauriPlugin(
    permissions = [Permission(strings = [Manifest.permission.POST_NOTIFICATIONS], alias = "notices")],
)
class PortalTrustPlugin(private val activity: Activity) : Plugin(activity) {
    init {
        nativeInit(activity.applicationContext)
    }

    /** `{state: "none" | "key" | "damaged" | "unavailable", key?}`; the key is standard base64. */
    @Command
    fun noticeWrapKeyGet(invoke: Invoke) {
        val result = JSObject()
        when (val read = NoticeWrapKey.get(activity.applicationContext)) {
            is NoticeWrapKey.Read.None -> result.put("state", "none")
            is NoticeWrapKey.Read.Key -> {
                result.put("state", "key")
                result.put("key", Base64.encodeToString(read.bytes, Base64.NO_WRAP))
                read.bytes.fill(0)
            }
            is NoticeWrapKey.Read.Damaged -> result.put("state", "damaged")
            is NoticeWrapKey.Read.Unavailable -> result.put("state", "unavailable")
        }
        invoke.resolve(result)
    }

    /** Keeps the 32 bytes; `{state: "ok" | "failed"}`. */
    @Command
    fun noticeWrapKeyPut(invoke: Invoke) {
        val result = JSObject()
        val bytes = try {
            Base64.decode(invoke.parseArgs(NoticeWrapKeyArgs::class.java).key, Base64.DEFAULT)
        } catch (_: Exception) {
            null
        }
        val kept = bytes != null && bytes.size == 32 && NoticeWrapKey.put(activity.applicationContext, bytes)
        bytes?.fill(0)
        result.put("state", if (kept) "ok" else "failed")
        invoke.resolve(result)
    }

    /** Removes what is kept; nothing kept is fine; `{state: "ok" | "failed"}`. */
    @Command
    fun noticeWrapKeyDelete(invoke: Invoke) {
        val result = JSObject()
        result.put("state", if (NoticeWrapKey.delete(activity.applicationContext)) "ok" else "failed")
        invoke.resolve(result)
    }

    private fun answer(invoke: Invoke, state: String) {
        val result = JSObject()
        result.put("state", state)
        invoke.resolve(result)
    }

    /** `{enabled, allowed}`: the saved choice, and whether the phone would show a notice now. Asks nothing. */
    @Command
    fun noticeState(invoke: Invoke) {
        val context = activity.applicationContext
        val result = JSObject()
        result.put("enabled", NoticeSetting.read(context).on)
        result.put("allowed", NoticeNotifier.allowed(context))
        invoke.resolve(result)
    }

    /**
     * Asks the phone for the notification permission (Android 13 and later; earlier ones need none and
     * a phone that already allows notices is not asked): `{state: "granted" | "refused"}`.
     */
    @Command
    fun noticeRequestPermission(invoke: Invoke) {
        if (Build.VERSION.SDK_INT < 33 || NoticeNotifier.allowed(activity.applicationContext)) {
            answer(invoke, "granted")
            return
        }
        requestPermissionForAlias("notices", invoke, "noticePermissionResult")
    }

    @PermissionCallback
    fun noticePermissionResult(invoke: Invoke) {
        answer(invoke, if (NoticeNotifier.allowed(activity.applicationContext)) "granted" else "refused")
    }

    /**
     * Saves the choice and (un)schedules the hourly check together; `{state: "ok" | "failed"}`. On: the
     * choice (with the data folder) is kept first, then the job is scheduled; if scheduling fails the
     * earlier choice is put back, so the two never disagree. Off: the choice is kept as off, then the job
     * is cancelled (a worker that still wakes sees "off" and cancels itself).
     */
    @Command
    fun noticeSchedule(invoke: Invoke) {
        val context = activity.applicationContext
        val args = try {
            invoke.parseArgs(NoticeScheduleArgs::class.java)
        } catch (_: Exception) {
            answer(invoke, "failed")
            return
        }
        val before = NoticeSetting.read(context)
        val done = try {
            if (args.on) {
                if (!NoticeSetting.write(context, true, args.dir)) {
                    false
                } else {
                    try {
                        NoticeScheduler.enable(context)
                        true
                    } catch (_: Exception) {
                        NoticeSetting.write(context, before.on, before.dir)
                        false
                    }
                }
            } else {
                val kept = NoticeSetting.write(context, false, "")
                if (kept) NoticeScheduler.cancel(context)
                kept
            }
        } catch (_: Exception) {
            false
        }
        answer(invoke, if (done) "ok" else "failed")
    }

    /** Runs one check at once (test builds); `{state: "ok" | "failed"}`. */
    @Command
    fun noticeRunNow(invoke: Invoke) {
        val started = try {
            NoticeScheduler.runNow(activity.applicationContext)
            true
        } catch (_: Exception) {
            false
        }
        answer(invoke, if (started) "ok" else "failed")
    }

    companion object {
        // Implemented in the app's own library (src-tauri/src/android_trust.rs). Static, so the
        // symbol is `Java_ca_carlos_mycarlos_trust_PortalTrustPlugin_nativeInit`.
        @JvmStatic
        external fun nativeInit(context: android.content.Context)
    }
}
