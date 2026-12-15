package ca.carlos.mycarlos.pdf

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

/** Plain JVM tests of the page-draw time limit (issue #48): no device, no Android classes. */
class DrawWatchdogTest {
    private val limit = 20_000L

    @Test
    fun shouldNotTrip_whenNoDrawIsInProgress() {
        val watchdog = DrawWatchdog(limit)
        assertFalse(watchdog.overdue(1_000_000L))
    }

    @Test
    fun shouldNotTrip_beforeTheLimitIsReached() {
        val watchdog = DrawWatchdog(limit)
        watchdog.started(5_000L)
        assertFalse(watchdog.overdue(5_000L))
        assertFalse(watchdog.overdue(5_000L + limit - 1))
    }

    @Test
    fun shouldTripOnce_whenADrawRunsForTheLimit() {
        val watchdog = DrawWatchdog(limit)
        watchdog.started(5_000L)
        assertTrue(watchdog.overdue(5_000L + limit))
        // The reader is being closed: a later tick does not trip it again.
        assertFalse(watchdog.overdue(5_000L + limit + 1_000L))
        assertFalse(watchdog.overdue(5_000L + 10 * limit))
    }

    @Test
    fun shouldNotTrip_whenTheDrawEndedInTime() {
        val watchdog = DrawWatchdog(limit)
        watchdog.started(5_000L)
        watchdog.finished()
        assertFalse(watchdog.overdue(5_000L + 10 * limit))
    }

    @Test
    fun shouldTimeEachDraw_fromItsOwnStart() {
        val watchdog = DrawWatchdog(limit)
        watchdog.started(0L)
        watchdog.finished()
        watchdog.started(15_000L)
        // 25 s after the first draw began, but only 10 s into this one.
        assertFalse(watchdog.overdue(25_000L))
        assertTrue(watchdog.overdue(15_000L + limit))
    }

    @Test
    fun shouldTimeTheNewestDraw_whenAnEarlierOneNeverSaidItEnded() {
        val watchdog = DrawWatchdog(limit)
        watchdog.started(0L)
        watchdog.started(15_000L)
        assertFalse(watchdog.overdue(25_000L))
        assertTrue(watchdog.overdue(15_000L + limit))
    }

    @Test
    fun shouldSayTheStuckDrawEnded_whenADrawThatTrippedFinishesAfterAll() {
        val watchdog = DrawWatchdog(limit)
        watchdog.started(0L)
        assertTrue(watchdog.overdue(limit))
        // Only slow: it ends after the reader declared it stuck.
        assertTrue(watchdog.finished())
    }

    @Test
    fun shouldNotSayAStuckDrawEnded_whenTheDrawFinishedInTime() {
        val watchdog = DrawWatchdog(limit)
        watchdog.started(0L)
        assertFalse(watchdog.overdue(limit - 1))
        assertFalse(watchdog.finished())
    }

    @Test
    fun shouldNotTripAgain_whenALaterDrawOfTheClosingReaderRunsLong() {
        val watchdog = DrawWatchdog(limit)
        watchdog.started(0L)
        assertTrue(watchdog.overdue(limit))
        assertTrue(watchdog.finished())
        // A draw still queued runs while the reader closes: it is not counted a second time.
        watchdog.started(30_000L)
        assertFalse(watchdog.overdue(30_000L + 10 * limit))
        assertFalse(watchdog.finished())
    }

    @Test
    fun shouldAllowAnotherReader_whenSlowDrawsThatTrippedFinish() {
        val stuck = StuckDraws(2)
        // Two slow pages on a slow phone, each past the limit, each ending after all.
        repeat(2) {
            val watchdog = DrawWatchdog(limit)
            watchdog.started(0L)
            assertTrue(watchdog.overdue(limit))
            stuck.record()
            if (watchdog.finished()) stuck.released()
        }
        assertTrue(stuck.allowAnotherReader())
    }

    @Test
    fun shouldAllowAnotherReader_whenTheWorkerReportsTheEndBeforeTheReaderRecordsIt() {
        val stuck = StuckDraws(1)
        stuck.released()
        stuck.record()
        assertTrue(stuck.allowAnotherReader())
    }

    @Test
    fun shouldRefuseAnotherReader_onceTheLimitOfStuckDrawsIsReached() {
        val stuck = StuckDraws(2)
        assertTrue(stuck.allowAnotherReader())
        stuck.record()
        assertTrue(stuck.allowAnotherReader())
        stuck.record()
        assertFalse(stuck.allowAnotherReader())
        stuck.record()
        assertFalse(stuck.allowAnotherReader())
    }

    @Test
    fun shouldCountADrawThatHangs_whenTheReaderClosedEarlyWhileItDrew() {
        // The person presses Back 5 s into a frozen page (#48): the reader closes, its worker is
        // still in pdfium, and the timer keeps going until the draw reaches the limit.
        val watchdog = DrawWatchdog(limit)
        val stuck = StuckDraws(1)
        watchdog.started(0L)
        assertEquals(DrawWatchdog.Step.AGAIN, watchdog.step(5_000L, closed = true, workerDone = false))
        assertEquals(DrawWatchdog.Step.AGAIN, watchdog.step(limit - 1, closed = true, workerDone = false))
        assertEquals(DrawWatchdog.Step.STUCK, watchdog.step(limit, closed = true, workerDone = false))
        stuck.record()
        // Counted: the next document is refused while it is outstanding, and counted once.
        assertFalse(stuck.allowAnotherReader())
        assertEquals(DrawWatchdog.Step.STOP, watchdog.step(limit + 1_000L, closed = true, workerDone = false))
        // If it ends after all, it gives its place back.
        assertTrue(watchdog.finished())
        stuck.released()
        assertTrue(stuck.allowAnotherReader())
    }

    @Test
    fun shouldStopTiming_onceAClosedReadersWorkerIsDone() {
        val watchdog = DrawWatchdog(limit)
        watchdog.started(0L)
        watchdog.finished()
        // Closed, but the renderer's close is still queued: keep looking.
        assertEquals(DrawWatchdog.Step.AGAIN, watchdog.step(1_000L, closed = true, workerDone = false))
        assertEquals(DrawWatchdog.Step.STOP, watchdog.step(2_000L, closed = true, workerDone = true))
    }

    @Test
    fun shouldKeepTimingAnOpenReader_untilItsDrawTrips() {
        val watchdog = DrawWatchdog(limit)
        // Open and idle: nothing to count, but a draw may start at any moment.
        assertEquals(DrawWatchdog.Step.AGAIN, watchdog.step(1_000L, closed = false, workerDone = false))
        watchdog.started(1_000L)
        assertEquals(DrawWatchdog.Step.AGAIN, watchdog.step(1_000L + limit - 1, closed = false, workerDone = false))
        assertEquals(DrawWatchdog.Step.STUCK, watchdog.step(1_000L + limit, closed = false, workerDone = false))
        // Tripped: the reader is being closed, and the timer stops.
        assertEquals(DrawWatchdog.Step.STOP, watchdog.step(2_000L + limit, closed = false, workerDone = false))
    }

    @Test
    fun shouldGiveASlowPhoneTimeToDraw_butStopAHungDrawWithinAMinute() {
        // A 12 MP page on an old phone takes a few seconds; a hung draw must not outlast a minute,
        // and the reader must look more than once within the limit.
        assertTrue(PdfReaderDialog.DRAW_TIMEOUT_MS in 10_000L..60_000L)
        assertTrue(PdfReaderDialog.WATCH_INTERVAL_MS * 4 <= PdfReaderDialog.DRAW_TIMEOUT_MS)
        assertTrue(PdfReaderDialog.MAX_STUCK_DRAWS >= 1)
    }
}
