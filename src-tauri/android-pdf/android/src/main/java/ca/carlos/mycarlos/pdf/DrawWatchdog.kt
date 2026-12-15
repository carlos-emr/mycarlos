package ca.carlos.mycarlos.pdf

import java.util.concurrent.atomic.AtomicInteger
import java.util.concurrent.atomic.AtomicLong

/**
 * The time limit on drawing a page (issue #48). `PdfRenderer` (pdfium) has none and cannot be
 * cancelled, so a hostile page could keep the reader's worker drawing for ever. The worker says when
 * a draw starts and ends; the reader asks on a timer whether the draw in progress has run past the
 * limit. Pure, so it is tested without a device; times are `SystemClock.elapsedRealtime()`
 * milliseconds.
 */
class DrawWatchdog(private val limitMs: Long) {
    /**
     * When the draw in progress began; [IDLE] when the worker is not drawing, [TRIPPED] once the
     * reader has declared it stuck. The reader and the worker settle a draw that ends just as it
     * trips with one compare-and-set, so exactly one of them wins: the draw was stuck, or it was not.
     */
    private val startedAt = AtomicLong(IDLE)

    /** UI thread only. */
    private var tripped = false

    /** Worker thread: a draw begins. */
    fun started(now: Long) {
        startedAt.set(now)
    }

    /**
     * Worker thread: the draw has ended (drawn, failed or thrown). True when it is the draw the
     * reader declared stuck, which has ended after all: what was counted for it in [StuckDraws] is
     * given back, since its worker thread is free again.
     */
    fun finished(): Boolean = startedAt.getAndSet(IDLE) == TRIPPED

    /**
     * UI thread: true once, the first time the draw in progress has run for the limit or longer.
     * A reader trips at most once: after that it is being closed, and a draw still queued that runs
     * long is not counted again.
     */
    fun overdue(now: Long): Boolean {
        if (tripped) return false
        val began = startedAt.get()
        // IDLE and TRIPPED are both negative: no draw in progress to time.
        if (began < 0 || now - began < limitMs) return false
        // The draw ended (or the next began) since it was read: not stuck after all.
        if (!startedAt.compareAndSet(began, TRIPPED)) return false
        tripped = true
        return true
    }

    /** What the reader's timer does at a tick: see [step]. */
    enum class Step {
        /** Look again at the next tick. */
        AGAIN,

        /** The draw in progress is stuck: count it, and close the reader if it is still open. */
        STUCK,

        /** Nothing is left to time: no further tick. */
        STOP,
    }

    /**
     * UI thread: the reader's timer at a tick. A reader that has closed keeps timing the draw it
     * closed under (#48): closing cannot stop pdfium, so a draw that hangs after an early close (the
     * person pressing Back at a frozen page, the app going to the background) is still found stuck at
     * the limit and counted in [StuckDraws]. The timer stops once the reader has tripped, or once it has
     * closed and its worker has finished everything queued on it, after which no draw can begin.
     */
    fun step(now: Long, closed: Boolean, workerDone: Boolean): Step = when {
        overdue(now) -> Step.STUCK
        tripped || (closed && workerDone) -> Step.STOP
        else -> Step.AGAIN
    }

    private companion object {
        /** Neither is a time `elapsedRealtime` gives (it counts up from 0 at boot). */
        const val IDLE = -1L
        const val TRIPPED = -2L
    }
}

/**
 * The draws in this process that ran past the limit and have not ended. Each leaves a worker thread
 * busy in pdfium, with the page it was drawing, until it ends, if ever; while [limit] of them are
 * outstanding the reader refuses to open another document, rather than pile up more. A draw that
 * was only slow ends and is [released], so slow pages on a slow phone do not shut the reader for
 * good.
 */
class StuckDraws(private val limit: Int) {
    private val count = AtomicInteger()

    /** A draw has run past the time limit; returns how many are outstanding, in this process. */
    fun record(): Int = count.incrementAndGet()

    /**
     * A recorded draw has ended after all. The worker may report it a moment before the reader
     * records it; the count is then briefly one lower, never lower once both have run.
     */
    fun released() {
        count.decrementAndGet()
    }

    /** Whether another reader may open. */
    fun allowAnotherReader(): Boolean = count.get() < limit
}
