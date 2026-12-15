package ca.carlos.mycarlos.pdf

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
    fun shouldGiveASlowPhoneTimeToDraw_butStopAHungDrawWithinAMinute() {
        // A 12 MP page on an old phone takes a few seconds; a hung draw must not outlast a minute,
        // and the reader must look more than once within the limit.
        assertTrue(PdfReaderDialog.DRAW_TIMEOUT_MS in 10_000L..60_000L)
        assertTrue(PdfReaderDialog.WATCH_INTERVAL_MS * 4 <= PdfReaderDialog.DRAW_TIMEOUT_MS)
        assertTrue(PdfReaderDialog.MAX_STUCK_DRAWS >= 1)
    }
}
