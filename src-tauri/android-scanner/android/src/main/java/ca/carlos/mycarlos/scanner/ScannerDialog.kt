package ca.carlos.mycarlos.scanner

import android.app.Activity
import android.app.Dialog
import android.graphics.Color
import android.os.Handler
import android.os.Looper
import android.view.Gravity
import android.view.View
import android.view.ViewGroup
import android.widget.Button
import android.widget.FrameLayout
import android.widget.TextView
import androidx.camera.core.CameraSelector
import androidx.camera.core.ImageAnalysis
import androidx.camera.core.ImageProxy
import androidx.camera.core.Preview
import androidx.camera.lifecycle.ProcessCameraProvider
import androidx.camera.view.PreviewView
import androidx.core.content.ContextCompat
import androidx.core.view.ViewCompat
import androidx.lifecycle.LifecycleOwner
import com.google.zxing.BarcodeFormat
import com.google.zxing.BinaryBitmap
import com.google.zxing.DecodeHintType
import com.google.zxing.PlanarYUVLuminanceSource
import com.google.zxing.common.HybridBinarizer
import com.google.zxing.qrcode.QRCodeReader
import java.util.concurrent.ExecutorService
import java.util.concurrent.Executors

/**
 * The scan window: a full-screen camera preview with a title, a line saying what it looks for and
 * a Cancel button. CameraX hands frames to a ZXing QR reader on one worker thread; the first QR code
 * read closes the window with its text. A frame is read where it arrives and dropped: nothing is
 * saved, shown again or sent, and the camera is released the moment the window closes.
 *
 * `onClosed(window, text)` is called once, on the main thread, with the text of the QR code, or null
 * when the window was closed without one.
 */
class ScannerDialog(
    private val activity: Activity,
    private val title: String,
    private val hint: String,
    private val cancel: String,
    private val onClosed: (ScannerDialog, String?) -> Unit,
) {
    private val main = Handler(Looper.getMainLooper())
    private val worker: ExecutorService = Executors.newSingleThreadExecutor()
    private val dialog = Dialog(activity, android.R.style.Theme_Black_NoTitleBar_Fullscreen)
    private val preview = PreviewView(activity)
    private var provider: ProcessCameraProvider? = null
    private var finished = false

    init {
        val root = FrameLayout(activity)
        root.setBackgroundColor(Color.BLACK)
        preview.contentDescription = hint
        root.addView(
            preview,
            FrameLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.MATCH_PARENT),
        )
        val heading = TextView(activity).apply {
            text = title
            setTextColor(Color.WHITE)
            textSize = 20f
            setPadding(PAD, PAD, PAD, PAD)
            setBackgroundColor(SCRIM)
        }
        // A heading for TalkBack (the call that works on API 24 and up).
        ViewCompat.setAccessibilityHeading(heading, true)
        root.addView(
            heading,
            FrameLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT, Gravity.TOP),
        )
        val bottom = FrameLayout(activity)
        bottom.setBackgroundColor(SCRIM)
        val line = TextView(activity).apply {
            text = hint
            setTextColor(Color.WHITE)
            textSize = 16f
            setPadding(PAD, PAD, PAD, PAD * 4)
        }
        bottom.addView(
            line,
            FrameLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT, Gravity.TOP),
        )
        val button = Button(activity).apply {
            text = cancel
            minHeight = MIN_TARGET
            setOnClickListener { dismissWith(null) }
        }
        bottom.addView(
            button,
            FrameLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT, Gravity.BOTTOM)
                .apply { setMargins(PAD, PAD, PAD, PAD) },
        )
        root.addView(
            bottom,
            FrameLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.WRAP_CONTENT, Gravity.BOTTOM),
        )
        dialog.setContentView(root)
        dialog.setCancelable(true)
        dialog.setOnCancelListener { dismissWith(null) }
    }

    fun show() {
        dialog.show()
        startCamera()
    }

    private fun startCamera() {
        val future = ProcessCameraProvider.getInstance(activity)
        future.addListener(
            {
                if (finished) return@addListener
                try {
                    val camera = future.get()
                    provider = camera
                    val picture = Preview.Builder().build()
                    picture.setSurfaceProvider(preview.surfaceProvider)
                    val analysis = ImageAnalysis.Builder()
                        .setBackpressureStrategy(ImageAnalysis.STRATEGY_KEEP_ONLY_LATEST)
                        .build()
                    analysis.setAnalyzer(worker, QrAnalyzer { text -> main.post { dismissWith(text) } })
                    camera.unbindAll()
                    camera.bindToLifecycle(
                        activity as LifecycleOwner,
                        CameraSelector.DEFAULT_BACK_CAMERA,
                        picture,
                        analysis,
                    )
                } catch (error: Exception) {
                    // No camera, or it is in use: closed without a scan, and typing still works.
                    dismissWith(null)
                }
            },
            ContextCompat.getMainExecutor(activity),
        )
    }

    /** Closes the window once, releases the camera and reports `text` (null: no scan). */
    fun dismissWith(text: String?) {
        if (finished) return
        finished = true
        try {
            provider?.unbindAll()
        } catch (error: Exception) {
            // Already released.
        }
        worker.shutdown()
        try {
            dialog.dismiss()
        } catch (error: Exception) {
            // Already gone with its activity.
        }
        onClosed(this, text)
    }

    /** Reads QR codes, and only QR codes, from CameraX's frames. */
    private class QrAnalyzer(private val onText: (String) -> Unit) : ImageAnalysis.Analyzer {
        private val reader = QRCodeReader()
        private val hints = mapOf<DecodeHintType, Any>(
            DecodeHintType.TRY_HARDER to true,
            DecodeHintType.POSSIBLE_FORMATS to listOf(BarcodeFormat.QR_CODE),
            // The portal's link QR is UTF-8 (its frozen format); say so instead of leaving ZXing to guess a charset.
            DecodeHintType.CHARACTER_SET to "UTF-8",
        )

        @Volatile
        private var done = false

        override fun analyze(image: ImageProxy) {
            try {
                if (done) return
                val plane = image.planes[0]
                val buffer = plane.buffer
                val data = ByteArray(buffer.remaining())
                buffer.get(data)
                // The luminance plane is read where it is; a row may be longer than the picture is wide.
                val source = PlanarYUVLuminanceSource(
                    data,
                    plane.rowStride,
                    image.height,
                    0,
                    0,
                    image.width,
                    image.height,
                    false,
                )
                val result = reader.decode(BinaryBitmap(HybridBinarizer(source)), hints)
                done = true
                onText(result.text)
            } catch (notThere: Exception) {
                // No QR code in this frame (not found, a checksum or a format error): the next one.
            } finally {
                reader.reset()
                image.close()
            }
        }
    }

    private companion object {
        const val PAD = 32
        const val MIN_TARGET = 168
        const val SCRIM = 0x99000000.toInt()
    }
}
