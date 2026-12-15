package ca.carlos.mycarlos.pdf

import java.util.concurrent.atomic.AtomicInteger

/**
 * The time limit on drawing a page (issue #48). `PdfRenderer` (pdfium) has none and cannot be
 * cancelled, so a hostile page could keep the reader's worker drawing for ever. The worker says when
 * a draw starts and ends; the reader asks on a timer whether the draw in progress has run past the
 * limit. Pure, so it is tested without a device; times are `SystemClock.elapsedRealtime()`
 * milliseconds.
 */
class DrawWatchdog(private val limitMs: Long) {
    /** When the draw in progress began, or [IDLE] when the worker is not drawing. */
    @Volatile private var startedAt = IDLE
    private var tripped = false

    /** Worker thread: a draw begins. */
    fun started(now: Long) {
        startedAt = now
    }

    /** Worker thread: the draw has ended (drawn, failed or thrown). */
    fun finished() {
        startedAt = IDLE
    }

    /**
     * UI thread: true once, the first time the draw in progress has run for the limit or longer.
     * A reader trips at most once: after that it is being closed.
     */
    fun overdue(now: Long): Boolean {
        val began = startedAt
        if (tripped || began == IDLE || now - began < limitMs) return false
        tripped = true
        return true
    }

    private companion object {
        /** Not a time `elapsedRealtime` gives (it counts up from 0 at boot). */
        const val IDLE = -1L
    }
}

/**
 * The draws in this process that ran past the limit and never ended. Each leaves a worker thread
 * busy in pdfium, with the page it was drawing, until the process ends; past [limit] of them the
 * reader refuses to open another document until the app is restarted, rather than pile up more.
 */
class StuckDraws(private val limit: Int) {
    private val count = AtomicInteger()

    /** A draw has run past the time limit; returns how many have, in this process. */
    fun record(): Int = count.incrementAndGet()

    /** Whether another reader may open. */
    fun allowAnotherReader(): Boolean = count.get() < limit
}
