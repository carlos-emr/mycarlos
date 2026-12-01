package ca.carlos.mycarlos.trust

import android.app.Activity
import android.util.Base64
import app.tauri.annotation.Command
import app.tauri.annotation.InvokeArg
import app.tauri.annotation.TauriPlugin
import app.tauri.plugin.Invoke
import app.tauri.plugin.JSObject
import app.tauri.plugin.Plugin

@InvokeArg
class NoticeWrapKeyArgs {
    /** The 32 bytes, standard base64. */
    var key: String = ""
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
 */
@TauriPlugin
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

    companion object {
        // Implemented in the app's own library (src-tauri/src/android_trust.rs). Static, so the
        // symbol is `Java_ca_carlos_mycarlos_trust_PortalTrustPlugin_nativeInit`.
        @JvmStatic
        external fun nativeInit(context: android.content.Context)
    }
}
