package ca.carlos.mycarlos.scanner

import android.Manifest
import android.app.Activity
import android.app.Application
import android.content.pm.PackageManager
import android.os.Bundle
import app.tauri.annotation.Command
import app.tauri.annotation.InvokeArg
import app.tauri.annotation.TauriPlugin
import app.tauri.plugin.Invoke
import app.tauri.plugin.JSObject
import app.tauri.plugin.Plugin

@InvokeArg
class ScanArgs {
    var title: String = ""
    var hint: String = ""
    var cancel: String = ""
}

/**
 * The QR scanner (#639): the app's Rust code asks for one scan, the person sees a camera window of
 * its own, and what comes back is the text of the first QR code read, "denied" or "cancelled". There is
 * no renderer command for it (the plugin has no permission set), no Google Play services, no ML Kit and no
 * network: CameraX shows the preview and ZXing decodes the frames, and a frame is never kept.
 *
 * The camera permission is asked for here, when a scan is asked for (that is, from the person's tap),
 * never at install. Android answers the request in another window, which pauses this activity: when it
 * resumes the permission is read again, granted or not, and that is the answer. A scan that is under
 * way when the app goes to the background is closed as "cancelled".
 */
@TauriPlugin
class ScannerPlugin(private val activity: Activity) : Plugin(activity) {
    private val lock = Any()
    private var current: ScannerDialog? = null

    /** A scan that is waiting for the permission window to close. */
    private var awaiting: Pair<Invoke, ScanArgs>? = null

    init {
        activity.application.registerActivityLifecycleCallbacks(
            object : Application.ActivityLifecycleCallbacks {
                override fun onActivityResumed(resumed: Activity) = resumedAgain(resumed)
                override fun onActivityStopped(stopped: Activity) = background(stopped)
                override fun onActivityCreated(a: Activity, state: Bundle?) {}
                override fun onActivityStarted(a: Activity) {}
                override fun onActivityPaused(a: Activity) {}
                override fun onActivitySaveInstanceState(a: Activity, state: Bundle) {}
                override fun onActivityDestroyed(a: Activity) {}
            },
        )
    }

    private fun granted(): Boolean =
        activity.checkSelfPermission(Manifest.permission.CAMERA) == PackageManager.PERMISSION_GRANTED

    private fun outcome(status: String, text: String? = null): JSObject {
        val result = JSObject()
        result.put("status", status)
        if (text != null) result.put("text", text)
        return result
    }

    /** The permission window has closed: whatever the person chose is now what the system says. */
    private fun resumedAgain(resumed: Activity) {
        if (resumed !== activity) return
        val waiting: Pair<Invoke, ScanArgs>
        synchronized(lock) {
            waiting = awaiting ?: return
            awaiting = null
        }
        activity.runOnUiThread {
            if (granted()) show(waiting.first, waiting.second)
            else waiting.first.resolve(outcome("denied"))
        }
    }

    private fun background(stopped: Activity) {
        if (stopped !== activity) return
        val open: ScannerDialog?
        synchronized(lock) {
            open = current
            current = null
        }
        open?.let { dialog -> activity.runOnUiThread { dialog.dismissWith(null) } }
    }

    @Command
    fun scan(invoke: Invoke) {
        val args = try {
            invoke.parseArgs(ScanArgs::class.java)
        } catch (error: Exception) {
            invoke.reject("bad arguments")
            return
        }
        activity.runOnUiThread {
            synchronized(lock) {
                // One scan at a time: a second tap while one is open or waiting for the permission is
                // answered at once, and changes nothing.
                if (current != null || awaiting != null) {
                    invoke.resolve(outcome("cancelled"))
                    return@runOnUiThread
                }
                if (!granted()) {
                    awaiting = Pair(invoke, args)
                    activity.requestPermissions(arrayOf(Manifest.permission.CAMERA), REQUEST_CODE)
                    return@runOnUiThread
                }
            }
            show(invoke, args)
        }
    }

    private fun show(invoke: Invoke, args: ScanArgs) {
        val dialog = try {
            ScannerDialog(
                activity = activity,
                title = args.title,
                hint = args.hint,
                cancel = args.cancel,
                onClosed = { closed, text ->
                    synchronized(lock) {
                        if (current === closed) current = null
                    }
                    invoke.resolve(if (text != null) outcome("text", text) else outcome("cancelled"))
                },
            )
        } catch (error: Exception) {
            invoke.resolve(outcome("cancelled"))
            return
        }
        synchronized(lock) { current = dialog }
        try {
            dialog.show()
        } catch (error: Exception) {
            // A window that cannot be added (the activity is going away): closed without a scan.
            dialog.dismissWith(null)
        }
    }

    private companion object {
        const val REQUEST_CODE = 7413
    }
}
