package ca.carlos.mycarlos.pdf

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

/** Plain JVM tests of the reader's zoom arithmetic (issue #48): no device, no Android classes. */
class ZoomMathTest {
    private val steps = floatArrayOf(1f, 1.5f, 2f, 3f, 4f)

    @Test
    fun shouldKeepAPinchInRange_whenTheFingersGoFurther() {
        assertEquals(4f, ZoomMath.pinched(2f, 9f), 0f)
        assertEquals(1f, ZoomMath.pinched(2f, 0.1f), 0f)
        assertEquals(3f, ZoomMath.pinched(1.5f, 2f), 0f)
    }

    @Test
    fun shouldChangeNothing_whenTheFactorIsNotAPositiveNumber() {
        assertEquals(2f, ZoomMath.pinched(2f, 0f), 0f)
        assertEquals(2f, ZoomMath.pinched(2f, -1f), 0f)
        assertEquals(2f, ZoomMath.pinched(2f, Float.NaN), 0f)
        assertEquals(2f, ZoomMath.pinched(2f, Float.POSITIVE_INFINITY), 0f)
    }

    @Test
    fun shouldSnapToTheFittedSize_whenTheFingersLiftNearIt() {
        assertEquals(1f, ZoomMath.settle(1.03f), 0f)
        assertEquals(1.2f, ZoomMath.settle(1.2f), 0f)
        assertEquals(1f, ZoomMath.settle(0.5f), 0f)
        assertEquals(1f, ZoomMath.settle(Float.NaN), 0f)
    }

    @Test
    fun shouldLimitTheLivePinch_toWhatKeepsTheZoomInRange() {
        val range = ZoomMath.allowedFactor(2f)
        assertEquals(0.5f, range.start, 0.0001f)
        assertEquals(2f, range.endInclusive, 0.0001f)
        assertTrue(1f in range)
        assertFalse(3f in range)
    }

    @Test
    fun shouldStepThroughTheButtonSteps_inBothDirections() {
        assertEquals(1.5f, ZoomMath.stepUp(1f, steps), 0f)
        assertEquals(3f, ZoomMath.stepUp(2.4f, steps), 0f)
        assertEquals(4f, ZoomMath.stepUp(4f, steps), 0f)
        assertEquals(2f, ZoomMath.stepDown(2.4f, steps), 0f)
        assertEquals(1f, ZoomMath.stepDown(1.2f, steps), 0f)
        assertEquals(1f, ZoomMath.stepDown(1f, steps), 0f)
    }

    @Test
    fun shouldPutThePageSoThePointStaysUnderTheFingers() {
        // The point 30% along a picture 2000 long is to be 100 into the view.
        val origin = ZoomMath.origin(0.3f, 100f, 2000f)
        assertEquals(-500f, origin, 0.001f)
        assertEquals(-500f, ZoomMath.keepInside(origin, 800f, 2000f), 0.001f)
    }

    @Test
    fun shouldNotLeaveEmptySpace_besideAPictureBiggerThanTheView() {
        assertEquals(0f, ZoomMath.keepInside(120f, 800f, 2000f), 0f)
        assertEquals(-1200f, ZoomMath.keepInside(-5000f, 800f, 2000f), 0f)
    }

    @Test
    fun shouldCentreAPictureSmallerThanTheView_onThatAxis() {
        assertEquals(100f, ZoomMath.keepInside(-30f, 800f, 600f), 0f)
    }

    @Test
    fun shouldTakeNearlyEqualZoomsAsTheSame() {
        assertTrue(ZoomMath.same(2f, 2.001f))
        assertFalse(ZoomMath.same(2f, 2.1f))
    }

    @Test
    fun shouldKeepTheAskedZoom_whenThePictureWasDrawnAtItsFullWidth() {
        // 1080 * 3 = 3240 exactly; a page 3239 wide is a pixel of rounding, not the pixel cap.
        assertEquals(3f, ZoomMath.drawn(3f, 3240, 1080), 0f)
        assertEquals(3f, ZoomMath.drawn(3f, 3239, 1080), 0f)
        assertEquals(1.5f, ZoomMath.drawn(1.5f, 1620, 1080), 0f)
    }

    @Test
    fun shouldTakeTheRealZoom_whenThePixelCapDrewThePictureSmaller() {
        // Letter page, 1080 px phone, zoom 4 asked: the cap leaves it about 2.8 wide.
        val size = PageSize.of(1080, 4f, 612, 792, PdfReaderDialog.MAX_PIXELS)!!
        val real = ZoomMath.drawn(4f, size.first, 1080)
        assertEquals(size.first / 1080f, real, 0.0001f)
        assertTrue("$real", real in 2.5f..3.1f)
        // The next pinch in by 0.7 starts from the real zoom, so it reports what the picture shows.
        assertEquals(real * 0.7f, ZoomMath.pinched(real, 0.7f), 0.0001f)
    }

    @Test
    fun shouldNeverReportAZoomOutsideTheRange_fromADrawnWidth() {
        assertEquals(1f, ZoomMath.drawn(2f, 100, 1080), 0f)
        assertEquals(4f, ZoomMath.drawn(4f, 9000, 1080), 0f)
        assertEquals(2f, ZoomMath.drawn(2f, 0, 1080), 0f)
        assertEquals(2f, ZoomMath.drawn(2f, 2160, 0), 0f)
    }

    @Test
    fun shouldKeepTheZoomAndAPinchWithinThePagesOwnCeiling() {
        assertEquals(2.8f, ZoomMath.clamp(4f, 2.8f), 0f)
        assertEquals(1f, ZoomMath.clamp(0.2f, 2.8f), 0f)
        assertEquals(4f, ZoomMath.clamp(9f), 0f)
        // A ceiling outside the range or not a number is the plain range.
        assertEquals(4f, ZoomMath.clamp(9f, 99f), 0f)
        assertEquals(4f, ZoomMath.clamp(9f, Float.NaN), 0f)
        assertEquals(1f, ZoomMath.clamp(9f, 0.3f), 0f)
        // From 2, a pinch may spread to 2.8 / 2 = 1.4 at most.
        assertEquals(1.4f, ZoomMath.allowedFactor(2f, 2.8f).endInclusive, 0.0001f)
        assertEquals(0.5f, ZoomMath.allowedFactor(2f, 2.8f).start, 0.0001f)
        assertEquals(2f, ZoomMath.allowedFactor(2f).endInclusive, 0.0001f)
    }
}
