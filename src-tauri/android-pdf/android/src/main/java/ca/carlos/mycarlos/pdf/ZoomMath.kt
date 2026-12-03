package ca.carlos.mycarlos.pdf

import kotlin.math.abs

/**
 * The arithmetic of zooming the reader's page (issue #48). Pure, so it is tested without a
 * device: the zoom range, what a pinch makes of the zoom, the steps the buttons and the keys move
 * through, and where a page is put so that the point between the fingers stays between them.
 */
object ZoomMath {
    /** The page fitted to the width of the reader. */
    const val MIN = 1f

    /** The most the page is zoomed, as a multiple of the width of the reader. */
    const val MAX = 4f

    /** A zoom this close to the fitted size is taken as the fitted size when the fingers lift. */
    const val SNAP = 0.04f

    /** Two zooms closer than this are the same zoom (no new drawing for a hair's difference). */
    const val SAME = 0.005f

    /** `zoom` kept within [MIN] and `max` (the page's own ceiling under the pixel cap, [MAX] at most). */
    fun clamp(zoom: Float, max: Float = MAX): Float {
        val ceiling = if (max.isNaN()) MAX else max.coerceIn(MIN, MAX)
        return if (zoom.isNaN()) MIN else zoom.coerceIn(MIN, ceiling)
    }

    /** `zoom`, or the fitted size when it is within [SNAP] of it. */
    fun settle(zoom: Float): Float = clamp(if (abs(zoom - MIN) < SNAP) MIN else zoom)

    /**
     * The zoom a drawn picture really has: `bitmapWidth` over the view's width. The width is a whole
     * number of pixels, so within a pixel of `asked` it is `asked`; further off, the pixel cap drew the
     * page smaller than asked and the real zoom is what a pinch must start from (issue #48 review).
     */
    fun drawn(asked: Float, bitmapWidth: Int, viewWidth: Int): Float {
        if (bitmapWidth <= 0 || viewWidth <= 0) return clamp(asked)
        val real = bitmapWidth.toFloat() / viewWidth
        return if (abs(real - asked) * viewWidth <= 1.5f) clamp(asked) else clamp(real)
    }

    fun same(a: Float, b: Float): Boolean = abs(a - b) < SAME

    /**
     * The zoom after a pinch: the zoom the shown picture stands for, times how much the fingers
     * spread, kept in range. A factor that is not a positive number changes nothing.
     */
    fun pinched(zoom: Float, factor: Float): Float =
        if (factor.isNaN() || factor <= 0f || factor.isInfinite()) clamp(zoom) else clamp(zoom * factor)

    /** The factor a pinch may still apply: it never takes the zoom outside [MIN]..[MAX]. */
    fun allowedFactor(zoom: Float, max: Float = MAX): ClosedFloatingPointRange<Float> {
        val z = clamp(zoom, max)
        val ceiling = if (max.isNaN()) MAX else max.coerceIn(MIN, MAX)
        return (MIN / z)..(ceiling / z)
    }

    /** The next step above `zoom` (the last step when there is none). */
    fun stepUp(zoom: Float, steps: FloatArray): Float {
        for (step in steps) if (step > zoom + SAME) return step
        return steps.last()
    }

    /** The next step below `zoom` (the first step when there is none). */
    fun stepDown(zoom: Float, steps: FloatArray): Float {
        for (index in steps.indices.reversed()) if (steps[index] < zoom - SAME) return steps[index]
        return steps.first()
    }

    /**
     * Where the picture's near edge goes on one axis so that the point that is `share` of the way
     * along the picture lies at `focus` in the view; the picture is `length` long. The caller
     * keeps the picture inside the view with [keepInside].
     */
    fun origin(share: Float, focus: Float, length: Float): Float = focus - share * length

    /** The picture's near edge, kept so that no empty space shows beside a picture bigger than the
     * view, and a picture smaller than the view is centred on that axis. */
    fun keepInside(origin: Float, viewLength: Float, shownLength: Float): Float =
        if (shownLength <= viewLength) (viewLength - shownLength) / 2f
        else origin.coerceIn(viewLength - shownLength, 0f)
}

/**
 * The point of a page a gesture is on and where in the view it is: `fx` and `fy` are shares of
 * the picture (0 to 1), `x` and `y` are view coordinates. The page drawn at the new zoom is put
 * so that this point stays where it was.
 */
class Anchor(val fx: Float, val fy: Float, val x: Float, val y: Float)
