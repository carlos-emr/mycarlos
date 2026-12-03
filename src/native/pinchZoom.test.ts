import { describe, expect, it } from "vitest";
import {
  anchorShare,
  doubleTapZoom,
  isDoubleTap,
  isTap,
  midpoint,
  pinchedZoom,
  scrollKeeping,
  settledZoom,
  spread,
} from "./pinchZoom";

describe("pinchZoom", () => {
  it("shouldMeasureSpreadAndMidpoint_betweenTwoTouches", () => {
    expect(spread({ x: 0, y: 0 }, { x: 3, y: 4 })).toBe(5);
    expect(midpoint({ x: 10, y: 20 }, { x: 30, y: 60 })).toEqual({
      x: 20,
      y: 40,
    });
  });

  it("shouldScaleTheStartZoom_byHowMuchTheFingersSpread", () => {
    expect(pinchedZoom(1, 100, 200, 0.5, 4)).toBe(2);
    expect(pinchedZoom(2, 100, 50, 0.5, 4)).toBe(1);
  });

  it("shouldKeepTheZoomInRange_whenThePinchGoesFurther", () => {
    expect(pinchedZoom(1, 100, 900, 0.5, 4)).toBe(4);
    expect(pinchedZoom(1, 100, 1, 0.5, 4)).toBe(0.5);
  });

  it("shouldChangeNothing_whenThePinchBeganWithNoSpread", () => {
    expect(pinchedZoom(1.5, 0, 80, 0.5, 4)).toBe(1.5);
    expect(pinchedZoom(1.5, Number.NaN, 80, 0.5, 4)).toBe(1.5);
    expect(pinchedZoom(1.5, 100, Number.NaN, 0.5, 4)).toBe(1.5);
  });

  it("shouldKeepThePointUnderTheFingers_whenThePageDoubles", () => {
    // A 1000px long page scrolled 200px, the fingers 100px into the view: the point is at
    // (200 + 100) / 1000 = 30% of the page. The page is now 2000px long.
    const share = anchorShare(200, 100, 1000);
    expect(share).toBeCloseTo(0.3);
    expect(scrollKeeping(share, 100, 2000)).toBeCloseTo(500);
  });

  it("shouldNotScrollBeforeTheStart_andNotDivideByNothing", () => {
    expect(scrollKeeping(0.01, 300, 1000)).toBe(0);
    expect(anchorShare(0, 50, 0)).toBe(0);
  });

  it("shouldSnapToTheFittedSize_whenTheFingersLiftNearIt", () => {
    expect(settledZoom(1.03)).toBe(1);
    expect(settledZoom(0.97)).toBe(1);
    expect(settledZoom(1.2)).toBe(1.2);
  });

  it("shouldTakeAShortStillTouchAsATap_andNothingElse", () => {
    const down = { x: 100, y: 100, at: 1000 };
    expect(isTap(down, { x: 105, y: 96, at: 1120 })).toBe(true);
    // Held too long, moved too far (a scroll), or a clock that went backwards.
    expect(isTap(down, { x: 100, y: 100, at: 1400 })).toBe(false);
    expect(isTap(down, { x: 100, y: 160, at: 1100 })).toBe(false);
    expect(isTap(down, { x: 100, y: 100, at: 900 })).toBe(false);
  });

  it("shouldTakeASecondTapCloseInTimeAndPlace_asADoubleTap", () => {
    const first = { x: 100, y: 100, at: 1000 };
    expect(isDoubleTap(first, { x: 112, y: 104, at: 1200 })).toBe(true);
    expect(isDoubleTap(null, { x: 100, y: 100, at: 1200 })).toBe(false);
    // Too late, too far away, or out of order.
    expect(isDoubleTap(first, { x: 100, y: 100, at: 1500 })).toBe(false);
    expect(isDoubleTap(first, { x: 180, y: 100, at: 1200 })).toBe(false);
    expect(isDoubleTap(first, { x: 100, y: 100, at: 900 })).toBe(false);
  });

  it("shouldZoomToTwiceFromTheFittedSize_andBackFromAnyOther", () => {
    expect(doubleTapZoom(1, 0.5, 4)).toBe(2);
    expect(doubleTapZoom(1.03, 0.5, 4)).toBe(2);
    expect(doubleTapZoom(2, 0.5, 4)).toBe(1);
    expect(doubleTapZoom(0.5, 0.5, 4)).toBe(1);
    expect(doubleTapZoom(4, 0.5, 4)).toBe(1);
    // A range that does not reach 2 gives the nearest end.
    expect(doubleTapZoom(1, 0.5, 1.5)).toBe(1.5);
  });
});
