package ca.carlos.mycarlos.pdf

import android.app.Activity
import android.app.Application
import android.net.Uri
import android.os.Bundle
import android.os.ParcelFileDescriptor
import android.provider.OpenableColumns
import app.tauri.annotation.Command
import app.tauri.annotation.InvokeArg
import app.tauri.annotation.TauriPlugin
import app.tauri.plugin.Channel
import app.tauri.plugin.Invoke
import app.tauri.plugin.JSObject
import app.tauri.plugin.Plugin

@InvokeArg
class LabelArgs {
    var close: String = ""
    var previous: String = ""
    var next: String = ""
    var zoomIn: String = ""
    var zoomOut: String = ""
    var page: String = ""
    var pageStatus: String = ""
    var pageFailed: String = ""
}

@InvokeArg
class OpenArgs {
    var generation: Long = 0
    var epoch: Long = 0
    var fd: Int = -1
    var size: Long = 0
    var title: String = ""
    lateinit var labels: LabelArgs
    lateinit var activity: Channel
}

@InvokeArg
class CloseArgs {
    var generation: Long = 0
}

@InvokeArg
class DisplayNameArgs {
    var url: String = ""
}

/**
 * The native PDF reader (#358). The document is a sealed in-memory file of this process, handed
 * over as a descriptor number: it is duplicated here and drawn with PdfRenderer in a dialog of
 * its own (no WebView, no JavaScript bridge, no network). Nothing is written to any
 * path. Backgrounding the app closes the reader, and so do the app's own close and lock
 * commands, through `close(generation)`.
 *
 * `epoch` changes whenever the app goes to the background, so an export that began before cannot
 * show a reader after the person has returned. `minGeneration` is the newest cancel the app has
 * sent: an open older than it is refused, and so cannot reappear from a queue.
 */
@TauriPlugin
class PdfReaderPlugin(private val activity: Activity) : Plugin(activity) {
    private val lock = Any()
    private var epoch = 0L
    private var minGeneration = 0L
    private var current: PdfReaderDialog? = null

    init {
        activity.application.registerActivityLifecycleCallbacks(
            object : Application.ActivityLifecycleCallbacks {
                override fun onActivityPaused(paused: Activity) = background(paused)
                override fun onActivityStopped(stopped: Activity) = background(stopped)
                override fun onActivityCreated(a: Activity, state: Bundle?) {}
                override fun onActivityStarted(a: Activity) {}
                override fun onActivityResumed(a: Activity) {}
                override fun onActivitySaveInstanceState(a: Activity, state: Bundle) {}
                override fun onActivityDestroyed(a: Activity) {}
            },
        )
    }

    private fun background(changed: Activity) {
        if (changed !== activity) return
        val open: PdfReaderDialog?
        synchronized(lock) {
            epoch += 1
            open = current
            current = null
        }
        open?.let { reader -> activity.runOnUiThread { reader.dismissFor("background") } }
    }

    @Command
    fun begin(invoke: Invoke) {
        val result = JSObject()
        synchronized(lock) { result.put("epoch", epoch) }
        invoke.resolve(result)
    }

    @Command
    fun open(invoke: Invoke) {
        val args = try {
            invoke.parseArgs(OpenArgs::class.java)
        } catch (error: Exception) {
            invoke.reject("bad arguments")
            return
        }
        if (args.fd < 0 || args.size <= 0 || args.size > MAX_BYTES) {
            invoke.reject("bad document")
            return
        }
        // Earlier documents left draws stuck in pdfium (each holds a thread and its page until the
        // app ends): no more readers until the app is restarted.
        if (!PdfReaderDialog.stuckDraws.allowAnotherReader()) {
            invoke.reject("cannot show the document")
            return
        }
        activity.runOnUiThread {
            // Checked on the UI thread, where a reader is shown and dismissed.
            val duplicate: ParcelFileDescriptor
            synchronized(lock) {
                if (args.generation < minGeneration || args.epoch != epoch) {
                    invoke.reject("cancelled")
                    return@runOnUiThread
                }
                // An older open can no longer get in after this one.
                if (args.generation > minGeneration) minGeneration = args.generation
                duplicate = try {
                    ParcelFileDescriptor.fromFd(args.fd)
                } catch (error: Exception) {
                    invoke.reject("cannot adopt the document")
                    return@runOnUiThread
                }
                current?.dismissFor("replaced")
                current = null
            }
            val reader = try {
                PdfReaderDialog(
                    activity = activity,
                    document = duplicate,
                    generation = args.generation,
                    title = args.title,
                    labels = args.labels,
                    events = { event ->
                        val message = JSObject()
                        message.put("event", event)
                        args.activity.send(message)
                    },
                    onClosed = { reader, reason ->
                        synchronized(lock) {
                            if (current === reader) current = null
                        }
                        // "timeout": a page draw ran past the time limit (PdfReaderDialog.stuck).
                        if (reason == "failed" || reason == "timeout") invoke.reject("cannot show the document")
                        else invoke.resolve()
                    },
                )
            } catch (error: Exception) {
                // PdfRenderer refused it (a password, damage): the duplicate is already closed.
                invoke.reject("cannot show the document")
                return@runOnUiThread
            }
            synchronized(lock) {
                if (args.generation < minGeneration || args.epoch != epoch) {
                    reader.dismissFor("cancelled")
                    return@runOnUiThread
                }
                current = reader
            }
            try {
                reader.show()
            } catch (error: Exception) {
                // A window that cannot be added (BadTokenException: the activity is going away):
                // closed as a failure, which rejects this call.
                reader.dismissFor("failed")
            }
        }
    }

    @Command
    fun close(invoke: Invoke) {
        val args = try {
            invoke.parseArgs(CloseArgs::class.java)
        } catch (error: Exception) {
            invoke.reject("bad request")
            return
        }
        val open: PdfReaderDialog?
        synchronized(lock) {
            if (args.generation > minGeneration) minGeneration = args.generation
            // A reader of this generation or an older one; a newer one (opened after this cancel
            // was sent) stays.
            open = current?.takeIf { it.generation < args.generation }
            if (open != null) current = null
        }
        activity.runOnUiThread { open?.dismissFor("cancelled") }
        invoke.resolve()
    }

    /**
     * The name a document provider gives a picked `content://` document
     * (`OpenableColumns.DISPLAY_NAME`): the id of such a document is often opaque ("msf:31"), and
     * the provider's name ("clip.mp4") is what says what it is. Answers `{}` (no name) for a
     * `content://` document that has none, for any other scheme, and for any failure (a revoked
     * grant, a provider that is gone or throws, an unreadable column): it never rejects, so a name
     * that cannot be had never stops a pick. The name is another app's text and is checked by the
     * caller; only its length is bounded here, so that nothing large crosses to Rust.
     */
    @Command
    fun displayName(invoke: Invoke) {
        val result = JSObject()
        try {
            val args = invoke.parseArgs(DisplayNameArgs::class.java)
            val uri = Uri.parse(args.url)
            if (uri.scheme == "content") {
                activity.contentResolver
                    .query(uri, arrayOf(OpenableColumns.DISPLAY_NAME), null, null, null)
                    ?.use { cursor ->
                        val column = cursor.getColumnIndex(OpenableColumns.DISPLAY_NAME)
                        if (column >= 0 && cursor.moveToFirst() && !cursor.isNull(column)) {
                            val name = cursor.getString(column)
                            if (!name.isNullOrBlank() && name.length <= MAX_NAME_CHARS) {
                                result.put("name", name)
                            }
                        }
                    }
            }
        } catch (error: Exception) {
            // No name: the caller falls back to the tail of the id.
        }
        invoke.resolve(result)
    }

    companion object {
        /** More than any file name: a longer answer is not used (the Rust side checks 255). */
        const val MAX_NAME_CHARS = 1024

        /** The same bound as the Rust side (`android_pdf::MAX_BYTES`). */
        const val MAX_BYTES = 20L * 1024 * 1024
    }
}
