import { describe, expect, it } from "vitest";
import {
  anchorShare,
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
});
