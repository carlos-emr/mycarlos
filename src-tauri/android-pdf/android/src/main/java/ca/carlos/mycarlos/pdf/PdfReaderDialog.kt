package ca.carlos.mycarlos.pdf

import android.app.Activity
import android.app.Dialog
import android.graphics.Bitmap
import android.graphics.Color
import android.graphics.Matrix
import android.graphics.pdf.PdfRenderer
import android.os.Build
import android.os.Handler
import android.os.Looper
import android.os.ParcelFileDescriptor
import android.os.SystemClock
import android.system.Os
import android.system.OsConstants
import android.view.Gravity
import android.view.KeyEvent
import android.view.MotionEvent
import android.view.ScaleGestureDetector
import android.view.View
import android.view.ViewGroup
import android.view.WindowInsets
import android.widget.Button
import android.widget.FrameLayout
import android.widget.ImageView
import android.widget.LinearLayout
import android.widget.TextView
import java.util.concurrent.ExecutorService
import java.util.concurrent.Executors

/**
 * The reader window: one page at a time, drawn with PdfRenderer from the in-memory document.
 *
 * - Its own Dialog (screenshots are allowed, by the owner's decision); the app's
 *   WebView is not involved, and nothing here reaches the network or a JavaScript bridge.
 * - At most the current page and its two neighbours are kept as bitmaps; the rest are recycled.
 *   The current page is drawn again, from a capped scale, when the person zooms.
 * - A single worker thread draws (PdfRenderer allows one open page at a time) and is the only
 *   thread that touches the renderer; it also closes it.
 * - Opening and drawing a page has a time limit ([DRAW_TIMEOUT_MS], [DrawWatchdog]): a draw that
 *   runs past it closes the reader as a failure (see [stuck]). Every close detaches the document
 *   ([detach]), and a draw still running after an earlier close is timed and counted all the same.
 * - Pages are pictures, so TalkBack can say which page it is but cannot read the letter's text:
 *   each page image says "Page n of N, picture of the letter".
 */
class PdfReaderDialog(
    private val activity: Activity,
    private val document: ParcelFileDescriptor,
    val generation: Long,
    private val title: String,
    private val labels: LabelArgs,
    private val events: (String) -> Unit,
    private val onClosed: (PdfReaderDialog, String) -> Unit,
) {
    private val renderer: PdfRenderer
    private val pageCount: Int
    private val worker: ExecutorService = Executors.newSingleThreadExecutor()
    private val main = Handler(Looper.getMainLooper())
    /** The time limit on every page draw (#48): see [watch] and [stuck]. */
    private val watchdog = DrawWatchdog(DRAW_TIMEOUT_MS)
    /** Runs while the reader is open, and after it closes while its worker still has a draw (#48). */
    private val watch = object : Runnable {
        override fun run() {
            when (watchdog.step(SystemClock.elapsedRealtime(), closed, worker.isTerminated)) {
                DrawWatchdog.Step.STUCK -> stuck()
                DrawWatchdog.Step.STOP -> Unit
                DrawWatchdog.Step.AGAIN -> main.postDelayed(this, WATCH_INTERVAL_MS)
            }
        }
    }
    private val dialog: Dialog
    private val imageView: ZoomImageView
    private val status: TextView
    private val previous: Button
    private val next: Button
    private val zoomIn: Button
    private val zoomOut: Button

    /** Bumped for every draw request: a late result of an older one is thrown away. */
    @Volatile private var drawId = 0
    private var page = 0
    /** The zoom the page is being drawn at (or is drawn at), as a multiple of the view's width. */
    private var zoom = ZoomMath.MIN

    /**
     * The most this page can be drawn at within the pixel cap (a Letter page on a 1080 px phone stops
     * short of 4), known once the page is drawn; the zoom, the buttons and a pinch never go past it, so
     * the zoom asked for is the zoom shown and the next pinch starts from what is on the screen.
     */
    private var maxZoom = ZoomMath.MAX
    @Volatile private var closed = false
    private var firstShown = false
    private var lastActivity = 0L

    /** The bitmaps kept: the current page and its neighbours, at the base scale. */
    private val kept = LinkedHashMap<Int, Bitmap>()

    init {
        try {
            renderer = PdfRenderer(document)
        } catch (error: Exception) {
            try {
                document.close()
            } catch (ignored: Exception) {
            }
            throw error
        }
        pageCount = renderer.pageCount
        if (pageCount < 1 || pageCount > MAX_PAGES) {
            renderer.close()
            throw IllegalArgumentException("page count out of bounds")
        }

        dialog = object : Dialog(activity, android.R.style.Theme_DeviceDefault_NoActionBar) {
            override fun dispatchTouchEvent(event: MotionEvent): Boolean {
                reportActivity()
                return super.dispatchTouchEvent(event)
            }

            override fun dispatchKeyEvent(event: KeyEvent): Boolean {
                reportActivity()
                // A keyboard on the phone: "+" and "-" zoom, as the buttons do (issue #48).
                if (event.action == KeyEvent.ACTION_DOWN && !event.isCtrlPressed && !event.isAltPressed) {
                    when (event.keyCode) {
                        KeyEvent.KEYCODE_PLUS, KeyEvent.KEYCODE_EQUALS, KeyEvent.KEYCODE_NUMPAD_ADD -> {
                            zoomBy(1)
                            return true
                        }
                        KeyEvent.KEYCODE_MINUS, KeyEvent.KEYCODE_NUMPAD_SUBTRACT -> {
                            zoomBy(-1)
                            return true
                        }
                    }
                }
                return super.dispatchKeyEvent(event)
            }
        }
        // No FLAG_SECURE, on purpose: screenshots and the recent-apps picture are the patient's
        // choice (owner decision, 20 Nov 2026; THREAT_MODEL.md, "Android PDF reader boundary").
        dialog.setCancelable(true)
        dialog.setOnCancelListener { dismissFor("closed") }

        val root = LinearLayout(activity)
        root.orientation = LinearLayout.VERTICAL
        root.setBackgroundColor(Color.rgb(32, 33, 36))
        // Issue #48: from Android 15 an app draws edge to edge, a dialog too, so the header sat
        // under the status bar (the time and battery) and the footer under the navigation bar.
        // The root takes the system bars' and the display cutout's insets as padding, and its
        // background shows behind them. On an older phone the window is already inside the bars,
        // the insets arrive as zero and nothing changes.
        root.setOnApplyWindowInsetsListener { view, insets ->
            val bars = systemBarInsets(insets)
            view.setPadding(bars[0], bars[1], bars[2], bars[3])
            insets
        }

        val header = LinearLayout(activity)
        header.orientation = LinearLayout.HORIZONTAL
        header.gravity = Gravity.CENTER_VERTICAL
        header.setPadding(dp(16), dp(8), dp(8), dp(8))
        val heading = TextView(activity)
        heading.text = title
        heading.setTextColor(Color.WHITE)
        heading.textSize = 18f
        heading.maxLines = 2
        if (Build.VERSION.SDK_INT >= 28) heading.isAccessibilityHeading = true
        header.addView(heading, LinearLayout.LayoutParams(0, ViewGroup.LayoutParams.WRAP_CONTENT, 1f))
        // Issue #48: the page is zoomed by pinching it, so the size buttons are small ones in the
        // header (a minus and a plus, 48 dp targets, named for TalkBack) instead of a row of their
        // own that took a button's height from the page.
        zoomOut = button("−", labels.zoomOut) { zoomBy(-1) }
        zoomIn = button("+", labels.zoomIn) { zoomBy(1) }
        header.addView(zoomOut)
        header.addView(zoomIn)
        val close = button(labels.close) { dismissFor("closed") }
        header.addView(close)
        root.addView(header)

        imageView = ZoomImageView(activity)
        root.addView(imageView, LinearLayout.LayoutParams(ViewGroup.LayoutParams.MATCH_PARENT, 0, 1f))

        val footer = LinearLayout(activity)
        footer.orientation = LinearLayout.HORIZONTAL
        footer.gravity = Gravity.CENTER
        footer.setPadding(dp(8), dp(4), dp(8), dp(8))
        previous = button(labels.previous) { goTo(page - 1) }
        next = button(labels.next) { goTo(page + 1) }
        status = TextView(activity)
        status.setTextColor(Color.WHITE)
        status.gravity = Gravity.CENTER
        status.accessibilityLiveRegion = View.ACCESSIBILITY_LIVE_REGION_POLITE
        footer.addView(previous)
        footer.addView(status, LinearLayout.LayoutParams(0, ViewGroup.LayoutParams.WRAP_CONTENT, 1f))
        footer.addView(next)
        root.addView(footer)

        dialog.setContentView(root)
        root.requestApplyInsets()
        imageView.onPinchEnd = { shownZoom, anchor -> zoomTo(ZoomMath.settle(shownZoom), anchor) }
        imageView.onDoubleTap = { x, y ->
            if (ZoomMath.same(zoom, ZoomMath.MIN)) zoomTo(DOUBLE_TAP_ZOOM, imageView.anchorAt(x, y)) else zoomTo(ZoomMath.MIN)
        }
        imageView.onSwipe = { forward -> goTo(if (forward) page + 1 else page - 1) }
    }

    /** The left, top, right and bottom insets of the system bars and the display cutout. */
    @Suppress("DEPRECATION")
    private fun systemBarInsets(insets: WindowInsets): IntArray {
        if (Build.VERSION.SDK_INT >= 30) {
            val bars = insets.getInsets(WindowInsets.Type.systemBars() or WindowInsets.Type.displayCutout())
            return intArrayOf(bars.left, bars.top, bars.right, bars.bottom)
        }
        return intArrayOf(
            insets.systemWindowInsetLeft, insets.systemWindowInsetTop,
            insets.systemWindowInsetRight, insets.systemWindowInsetBottom,
        )
    }

    fun show() {
        dialog.show()
        dialog.window?.setLayout(ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.MATCH_PARENT)
        // The size of the picture area is known after layout.
        imageView.post { draw(page) }
        main.postDelayed(watch, WATCH_INTERVAL_MS)
    }

    /**
     * A draw has run past [DRAW_TIMEOUT_MS]. pdfium cannot be stopped, so the worker stays in it. It
     * is counted in [StuckDraws], which bounds how many there are; a draw that was only slow gives its
     * place back in [render]. A reader still open closes as a failure, so the person is told, the
     * document is detached ([detach]) and Rust drops its own descriptor. A reader that closed earlier,
     * while this draw was running, detached the document then (#48).
     */
    private fun stuck() {
        stuckDraws.record()
        dismissFor("timeout")
    }

    /**
     * Points this reader's descriptor at /dev/null, so it no longer holds the decrypted document's
     * memfd, and the number stays taken: a read pdfium still makes finds nothing, never a file opened
     * later under the same number. Done at every close, not only at the time limit (#48): a draw in
     * progress at close may be one that never ends, and nothing needs the document after close. A
     * draw that was going to end reads nothing and fails, and its page is not wanted. What stays until
     * a stuck draw ends, if it ever does: the stuck thread, pdfium's parsed copy of the document and
     * the page it was drawing, and any duplicate the platform renderer keeps of its own. UI thread,
     * from [dismissFor], before the renderer's close is queued: the only close of [document] is that
     * one, so the number cannot have been reused yet.
     */
    private fun detach() {
        try {
            val nothing = Os.open("/dev/null", OsConstants.O_RDONLY or OsConstants.O_CLOEXEC, 0)
            try {
                Os.dup2(nothing, document.fd)
            } finally {
                Os.close(nothing)
            }
        } catch (ignored: Exception) {
            // Already closed: nothing is left to detach.
        }
    }

    /**
     * Closes the reader, once, for the reason given: "closed", "background", "cancelled"... The
     * time limit's [watch] keeps running until the worker is done, so a draw still in progress that
     * hangs is counted at the limit (#48).
     */
    fun dismissFor(reason: String) {
        if (closed) return
        closed = true
        drawId += 1
        detach()
        try {
            dialog.dismiss()
        } catch (ignored: Exception) {
        }
        synchronized(kept) {
            for (bitmap in kept.values) bitmap.recycle()
            kept.clear()
        }
        imageView.setImageBitmap(null)
        // The renderer is closed by the worker that uses it, after any draw in progress.
        worker.execute {
            try {
                renderer.close()
            } catch (ignored: Exception) {
            }
        }
        worker.shutdown()
        events("closed")
        onClosed(this, reason)
    }

    private fun reportActivity() {
        val now = SystemClock.elapsedRealtime()
        if (now - lastActivity < ACTIVITY_INTERVAL_MS) return
        lastActivity = now
        events("activity")
    }

    private fun goTo(target: Int) {
        if (closed || target < 0 || target >= pageCount) return
        page = target
        zoom = ZoomMath.MIN
        maxZoom = ZoomMath.MAX
        draw(page)
    }

    /** The buttons and the "+" and "-" keys: the next step of [ZOOMS] up or down from the zoom now. */
    private fun zoomBy(step: Int) =
        zoomTo(if (step > 0) ZoomMath.stepUp(zoom, ZOOMS) else ZoomMath.stepDown(zoom, ZOOMS), imageView.anchorAtCentre())

    /**
     * Draws the page again at `target` (a pinch, a button, a double tap): sharp at the new size,
     * with the point of `anchor` kept where it was in the view. Until the new picture is ready the
     * old one stays, scaled by the pinch as the fingers moved it.
     */
    private fun zoomTo(target: Float, anchor: Anchor? = null) {
        val next = ZoomMath.clamp(target, maxZoom)
        if (closed || ZoomMath.same(next, zoom)) {
            // A pinch that ended where it began: the picture goes back to its own size.
            if (!closed) imageView.restore()
            return
        }
        zoom = next
        draw(page, anchor)
    }

    private fun updateControls() {
        val label = labels.pageStatus.fill(page + 1, pageCount)
        status.text = label
        previous.isEnabled = page > 0
        next.isEnabled = page < pageCount - 1
        zoomOut.isEnabled = zoom > ZoomMath.MIN + ZoomMath.SAME
        zoomIn.isEnabled = zoom < maxZoom - ZoomMath.SAME
        imageView.contentDescription = labels.page.fill(page + 1, pageCount)
    }

    /** Draws `index` at the current zoom, then its neighbours at the base scale. */
    private fun draw(index: Int, anchor: Anchor? = null) {
        if (closed) return
        val viewWidth = imageView.width
        val viewHeight = imageView.height
        if (viewWidth <= 0 || viewHeight <= 0) {
            imageView.post { draw(index, anchor) }
            return
        }
        updateControls()
        val id = ++drawId
        // The base scale is exactly 1f: a pinch that settles on the fitted size is taken as it.
        val drawZoom = if (ZoomMath.same(zoom, ZoomMath.MIN)) ZoomMath.MIN else zoom
        worker.execute {
            if (isStale(id)) return@execute
            // Throwable, not Exception: a bitmap that does not fit is an OutOfMemoryError, and on
            // an older phone even an ordinary tall page can be one. It is the recoverable error.
            val rendered = try {
                render(index, viewWidth, drawZoom)
            } catch (error: OutOfMemoryError) {
                // Free the neighbours kept for speed (not the one on screen) and try once more.
                freeNeighbours()
                try {
                    render(index, viewWidth, drawZoom)
                } catch (again: Throwable) {
                    null
                }
            } catch (error: Throwable) {
                null
            }
            val bitmap = rendered?.bitmap
            main.post {
                if (closed || id != drawId) {
                    if (drawZoom != 1f) bitmap?.recycle()
                    return@post
                }
                if (rendered == null || bitmap == null) {
                    if (!firstShown) {
                        dismissFor("failed")
                    } else {
                        // This page cannot be drawn: never leave the previous page on screen under
                        // this page's number. The picture goes and the status and TalkBack say so.
                        imageView.clear()
                        val failed = labels.pageFailed.fill(index + 1, pageCount)
                        status.text = failed
                        imageView.contentDescription = failed
                    }
                    return@post
                }
                firstShown = true
                if (drawZoom == 1f) keep(index, bitmap)
                val previous = imageView.current()
                // The zoom the picture really has: the pixel cap may have drawn it smaller than asked.
                maxZoom = rendered.maxZoom
                imageView.maxZoom = maxZoom
                zoom = imageView.show(bitmap, drawZoom, anchor)
                updateControls()
                // A zoomed picture is not kept for later: free the one it replaces (up to 48 MB) now
                // rather than leaving it to the garbage collector, unless it is a kept page.
                // Not in the same breath as setImageBitmap: on some older API levels a bitmap recycled
                // before the view has drawn its replacement raises "trying to use a recycled bitmap".
                if (previous != null && previous !== bitmap && !previous.isRecycled && synchronized(kept) { !kept.containsValue(previous) }) {
                    imageView.postDelayed({
                        if (!imageView.shows(previous) && !previous.isRecycled && synchronized(kept) { !kept.containsValue(previous) }) {
                            previous.recycle()
                        }
                    }, RECYCLE_DELAY_MS)
                }
            }
            if (drawZoom == 1f) prefetch(id, index - 1, viewWidth)
            if (drawZoom == 1f) prefetch(id, index + 1, viewWidth)
        }
    }

    /** Recycles every kept page that is not the one on screen. */
    private fun freeNeighbours() {
        synchronized(kept) {
            val iterator = kept.entries.iterator()
            while (iterator.hasNext()) {
                val entry = iterator.next()
                if (!isShown(entry.value)) {
                    entry.value.recycle()
                    iterator.remove()
                }
            }
        }
    }

    private fun isStale(id: Int) = closed || id != drawId

    private fun prefetch(id: Int, index: Int, viewWidth: Int) {
        if (index < 0 || index >= pageCount || isStale(id)) return
        val have = synchronized(kept) { kept.containsKey(index) }
        if (have) return
        val bitmap = try {
            render(index, viewWidth, 1f).bitmap
        } catch (error: Throwable) {
            return
        }
        main.post {
            if (closed || id != drawId) bitmap.recycle() else keep(index, bitmap)
        }
    }

    /** Keeps `bitmap` for `index` and recycles every page farther than one from the current. */
    private fun keep(index: Int, bitmap: Bitmap) {
        synchronized(kept) {
            kept.put(index, bitmap)?.let { if (it !== bitmap && !isShown(it)) it.recycle() }
            val iterator = kept.entries.iterator()
            while (iterator.hasNext()) {
                val entry = iterator.next()
                if (Math.abs(entry.key - page) > 1 && !isShown(entry.value)) {
                    entry.value.recycle()
                    iterator.remove()
                }
            }
        }
    }

    private fun isShown(bitmap: Bitmap) = imageView.shows(bitmap)

    /** One page as a bitmap `viewWidth * zoom` wide, within the pixel cap. Worker thread only. */
    private fun render(index: Int, viewWidth: Int, zoom: Float): Rendered {
        // Opening a page parses it, so the time limit covers the open as well as the draw.
        watchdog.started(SystemClock.elapsedRealtime())
        try {
            return renderOpened(index, viewWidth, zoom)
        } finally {
            if (watchdog.finished()) {
                // Declared stuck, but only slow: the worker thread is free again (#48).
                stuckDraws.released()
            }
        }
    }

    private fun renderOpened(index: Int, viewWidth: Int, zoom: Float): Rendered {
        val pdfPage = renderer.openPage(index)
        try {
            // The most this page can be zoomed to within the pixel cap: asking for more draws a
            // smaller picture than the zoom says, and the next pinch would jump.
            val limit = PageSize.zoomLimit(viewWidth, pdfPage.width, pdfPage.height, MAX_PIXELS, ZoomMath.MAX)
            val cached = synchronized(kept) { kept[index] }
            if (zoom == 1f && cached != null && !cached.isRecycled) return Rendered(cached, limit)
            // Never more than MAX_PIXELS, and an extreme shape is refused (the caller shows the
            // recoverable error): a MediaBox of [0 0 1 2e9] must not become a bitmap.
            val (width, height) = PageSize.of(viewWidth, zoom, pdfPage.width, pdfPage.height, MAX_PIXELS)
                ?: throw IllegalArgumentException("page shape")
            val bitmap = Bitmap.createBitmap(width, height, Bitmap.Config.ARGB_8888)
            bitmap.eraseColor(Color.WHITE)
            pdfPage.render(bitmap, null, null, PdfRenderer.Page.RENDER_MODE_FOR_DISPLAY)
            return Rendered(bitmap, limit)
        } finally {
            pdfPage.close()
        }
    }

    /** A drawn page and the most its zoom can reach within the pixel cap. */
    private class Rendered(val bitmap: Bitmap, val maxZoom: Float)

    /** A button showing `text`; `description`, when given, is what TalkBack says (a "+" is not a word). */
    private fun button(text: String, description: String? = null, action: () -> Unit): Button {
        val button = Button(activity)
        button.text = text
        if (description != null) button.contentDescription = description
        button.minimumHeight = dp(48)
        button.minimumWidth = dp(48)
        button.setOnClickListener { action() }
        return button
    }

    private fun dp(value: Int) = (value * activity.resources.displayMetrics.density).toInt()

    /** The text with {page} and {total} filled in; the isolation marks Fluent adds are dropped. */
    private fun String.fill(page: Int, total: Int) =
        replace("⁨", "").replace("⁩", "")
            .replace("{page}", page.toString()).replace("{total}", total.toString())

    /** A page picture that is panned when it is bigger than the view, and pinched or tapped. */
    class ZoomImageView(activity: Activity) : ImageView(activity) {
        /** A pinch ended: the zoom the shown picture now stands for, and the page point between the fingers. */
        var onPinchEnd: (Float, Anchor) -> Unit = { _, _ -> }
        var onDoubleTap: (Float, Float) -> Unit = { _, _ -> }
        var onSwipe: (Boolean) -> Unit = {}
        private var shown: Bitmap? = null
        private var scale = 1f

        /** `scale` right after [show]: the picture at the size it was drawn for. */
        private var baseScale = 1f

        /** The zoom the shown picture really has: its width over the view's, which the pixel cap can leave below the asked zoom. */
        private var shownZoom = 1f

        /** The most a pinch may zoom this page to (the dialog sets it from the pixel cap). */
        var maxZoom = ZoomMath.MAX
        private var tx = 0f
        private var ty = 0f
        private val matrix = Matrix()
        private var downX = 0f
        private var downY = 0f
        private var lastX = 0f
        private var lastY = 0f
        private var lastTap = 0L
        private var pinching = false

        /** After a pinch the fingers that are left must not pan, swipe or tap until all are lifted. */
        private var pinchedSinceDown = false
        private var pinchStartScale = 1f
        private var pinchFactor = 1f
        private var pinchShareX = 0.5f
        private var pinchShareY = 0.5f
        private var pinchFocusX = 0f
        private var pinchFocusY = 0f

        // Issue #48: a pinch scales the picture on the screen as the fingers move (about the point
        // between them, which follows them); when the fingers lift the page is drawn again, sharp,
        // at the zoom reached, with that point kept where it was.
        private val scaleDetector = ScaleGestureDetector(
            activity,
            object : ScaleGestureDetector.SimpleOnScaleGestureListener() {
                override fun onScaleBegin(detector: ScaleGestureDetector): Boolean {
                    val bitmap = shown ?: return false
                    pinching = true
                    pinchedSinceDown = true
                    pinchStartScale = scale
                    pinchFactor = 1f
                    pinchFocusX = detector.focusX
                    pinchFocusY = detector.focusY
                    val shownWidth = bitmap.width * scale
                    val shownHeight = bitmap.height * scale
                    pinchShareX = if (shownWidth > 0f) ((detector.focusX - tx) / shownWidth).coerceIn(0f, 1f) else 0.5f
                    pinchShareY = if (shownHeight > 0f) ((detector.focusY - ty) / shownHeight).coerceIn(0f, 1f) else 0.5f
                    return true
                }

                override fun onScale(detector: ScaleGestureDetector): Boolean {
                    val bitmap = shown ?: return false
                    val startZoom = shownZoom * pinchStartScale / baseScale
                    val allowed = ZoomMath.allowedFactor(startZoom, maxZoom)
                    pinchFactor = (pinchFactor * detector.scaleFactor).coerceIn(allowed.start, allowed.endInclusive)
                    scale = pinchStartScale * pinchFactor
                    pinchFocusX = detector.focusX
                    pinchFocusY = detector.focusY
                    tx = ZoomMath.origin(pinchShareX, pinchFocusX, bitmap.width * scale)
                    ty = ZoomMath.origin(pinchShareY, pinchFocusY, bitmap.height * scale)
                    apply()
                    return true
                }

                override fun onScaleEnd(detector: ScaleGestureDetector) {
                    pinching = false
                    if (shown == null) return
                    val zoom = ZoomMath.clamp(shownZoom * scale / baseScale, maxZoom)
                    onPinchEnd(zoom, Anchor(pinchShareX, pinchShareY, pinchFocusX, pinchFocusY))
                }
            },
        )

        init {
            scaleType = ScaleType.MATRIX
            setBackgroundColor(Color.rgb(32, 33, 36))
            importantForAccessibility = View.IMPORTANT_FOR_ACCESSIBILITY_YES
        }

        fun shows(bitmap: Bitmap) = shown === bitmap

        /** The picture on show now, or null. */
        fun current(): Bitmap? = shown

        /** Shows nothing: the page being asked for could not be drawn. */
        fun clear() {
            shown = null
            setImageDrawable(null)
        }

        /**
         * Shows `bitmap`, drawn for `zoom`: a base-scale page (zoom 1) is fitted to the width, a
         * zoomed one is shown as drawn. With an `anchor` (a pinch, a double tap) the page is put so
         * that the point of it the fingers were on is where they were; without one it starts at
         * its top.
         */
        fun show(bitmap: Bitmap, zoom: Float, anchor: Anchor?): Float {
            shown = bitmap
            setImageBitmap(bitmap)
            // Its zoom is what was drawn, not what was asked: the pixel cap can draw less.
            shownZoom = if (zoom != 1f) ZoomMath.drawn(zoom, bitmap.width, width) else zoom
            scale = if (zoom != 1f) 1f else width.toFloat() / bitmap.width
            baseScale = scale
            if (anchor != null && zoom != 1f) {
                tx = ZoomMath.origin(anchor.fx, anchor.x, bitmap.width * scale)
                ty = ZoomMath.origin(anchor.fy, anchor.y, bitmap.height * scale)
            } else {
                tx = 0f
                ty = 0f
            }
            apply()
            return shownZoom
        }

        /** A pinch that ended at the zoom it began at: the picture goes back to its drawn size. */
        fun restore() {
            val bitmap = shown ?: return
            if (scale == baseScale) return
            scale = baseScale
            tx = ZoomMath.origin(pinchShareX, pinchFocusX, bitmap.width * scale)
            ty = ZoomMath.origin(pinchShareY, pinchFocusY, bitmap.height * scale)
            apply()
        }

        /** The point of the shown picture that is at view position `x`, `y`; null with no picture. */
        fun anchorAt(x: Float, y: Float): Anchor? {
            val bitmap = shown ?: return null
            val shownWidth = bitmap.width * scale
            val shownHeight = bitmap.height * scale
            if (shownWidth <= 0f || shownHeight <= 0f) return null
            return Anchor(((x - tx) / shownWidth).coerceIn(0f, 1f), ((y - ty) / shownHeight).coerceIn(0f, 1f), x, y)
        }

        /** The point of the shown picture that is in the middle of the view (the buttons zoom about it). */
        fun anchorAtCentre(): Anchor? = anchorAt(width / 2f, height / 2f)

        private fun apply() {
            val bitmap = shown ?: return
            val shownWidth = bitmap.width * scale
            val shownHeight = bitmap.height * scale
            tx = ZoomMath.keepInside(tx, width.toFloat(), shownWidth)
            ty = if (shownHeight <= height) 0f else ty.coerceIn(height - shownHeight, 0f)
            matrix.setScale(scale, scale)
            matrix.postTranslate(tx, ty)
            imageMatrix = matrix
        }

        private fun widerThanView() = (shown?.let { it.width * scale } ?: 0f) > width

        override fun onTouchEvent(event: MotionEvent): Boolean {
            scaleDetector.onTouchEvent(event)
            when (event.actionMasked) {
                MotionEvent.ACTION_DOWN -> {
                    downX = event.x
                    downY = event.y
                    lastX = event.x
                    lastY = event.y
                    pinchedSinceDown = false
                }
                // One finger stays after a pinch: it moves the page from where it is now.
                MotionEvent.ACTION_POINTER_UP -> if (event.pointerCount == 2) {
                    val remaining = if (event.actionIndex == 0) 1 else 0
                    lastX = event.getX(remaining)
                    lastY = event.getY(remaining)
                }
                MotionEvent.ACTION_MOVE -> if (!pinching && event.pointerCount == 1) {
                    tx += event.x - lastX
                    ty += event.y - lastY
                    lastX = event.x
                    lastY = event.y
                    apply()
                }
                MotionEvent.ACTION_UP -> {
                    val movedX = event.x - downX
                    val movedY = event.y - downY
                    val now = SystemClock.elapsedRealtime()
                    if (!pinchedSinceDown && !widerThanView() && Math.abs(movedX) > SWIPE_PIXELS &&
                        Math.abs(movedX) > 2 * Math.abs(movedY)
                    ) {
                        onSwipe(movedX < 0)
                    } else if (!pinchedSinceDown && Math.abs(movedX) < TAP_SLOP_PIXELS &&
                        Math.abs(movedY) < TAP_SLOP_PIXELS
                    ) {
                        if (now - lastTap < DOUBLE_TAP_MS) {
                            onDoubleTap(event.x, event.y)
                            lastTap = 0
                        } else {
                            lastTap = now
                        }
                    }
                }
            }
            return true
        }
    }

    companion object {
        /** The most pages a document may have (a larger one is refused, not partly shown). */
        const val MAX_PAGES = 1000
        /** The most pixels one drawn page may have (about 48 MB as ARGB_8888). */
        const val MAX_PIXELS = 12_000_000L
        /** Zoom steps as a multiple of the width of the view. */
        val ZOOMS = floatArrayOf(1f, 1.5f, 2f, 3f, 4f)
        /** A double tap on the fitted page zooms to this (a second one goes back). */
        const val DOUBLE_TAP_ZOOM = 2f
        const val ACTIVITY_INTERVAL_MS = 5_000L
        const val SWIPE_PIXELS = 160f
        const val TAP_SLOP_PIXELS = 20f
        const val DOUBLE_TAP_MS = 300L
        /** How long a replaced zoomed picture is left before it is recycled (the view has drawn its replacement by then). */
        const val RECYCLE_DELAY_MS = 1_000L
        /** The time limit on opening and drawing one page: past it the reader closes as a failure. */
        const val DRAW_TIMEOUT_MS = 20_000L
        /** How often the reader looks at the draw in progress. */
        const val WATCH_INTERVAL_MS = 1_000L
        /** Stuck draws this process may hold before the reader refuses to open while they last. */
        const val MAX_STUCK_DRAWS = 2
        /** Process-wide: a stuck worker thread outlives its reader. */
        val stuckDraws = StuckDraws(MAX_STUCK_DRAWS)
    }
}
