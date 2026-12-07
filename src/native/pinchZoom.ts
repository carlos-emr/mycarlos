/** The arithmetic of a two-finger pinch on the reader's page (issue #48). Pure, so that it is
 * tested without a browser: the reader keeps the point between the fingers under the fingers
 * while the page grows or shrinks, and a pinch never takes the zoom outside the reader's range. */

export interface Point {
  x: number;
  y: number;
}

/** The distance between two touches. */
export function spread(a: Point, b: Point): number {
  return Math.hypot(a.x - b.x, a.y - b.y);
}

/** The point halfway between two touches. */
export function midpoint(a: Point, b: Point): Point {
  return { x: (a.x + b.x) / 2, y: (a.y + b.y) / 2 };
}

/** The zoom a pinch gives: the zoom when it began, times how much the fingers spread, kept in
 * `min`..`max`. A pinch that began with the fingers together (no spread to compare with) changes
 * nothing. */
export function pinchedZoom(
  startZoom: number,
  startSpread: number,
  nowSpread: number,
  min: number,
  max: number,
): number {
  if (!(startSpread > 0) || !(nowSpread >= 0) || !(startZoom > 0)) {
    return startZoom;
  }
  return Math.min(max, Math.max(min, startZoom * (nowSpread / startSpread)));
}

/** Where, as a share of the scrolled length, the point `offset` px into the view is. */
export function anchorShare(
  scrolled: number,
  offset: number,
  length: number,
): number {
  return length > 0 ? (scrolled + offset) / length : 0;
}

/** The scroll position that puts `share` of the (new) scrolled length `offset` px into the view,
 * so that the point that was between the fingers stays between them. */
export function scrollKeeping(
  share: number,
  offset: number,
  length: number,
): number {
  return Math.max(0, share * length - offset);
}

/** A zoom within this of 1 (the page fitted to the reader) is taken as 1 when the fingers lift,
 * so that a pinch back to the fitted size lands on it exactly. */
export const SNAP_TO_FIT = 0.04;

/** `zoom`, or 1 when it is within `SNAP_TO_FIT` of it. */
export function settledZoom(zoom: number): number {
  return Math.abs(zoom - 1) < SNAP_TO_FIT ? 1 : zoom;
}

// A double tap is the single-finger way to zoom (WCAG 2.5.1: a gesture that needs two fingers has
// a one-finger alternative): twice on the fitted page zooms in about the tap, twice on a zoomed
// page goes back to the fitted size, as in the Android reader.

/** What a double tap on the fitted page zooms to. */
export const DOUBLE_TAP_ZOOM = 2;
/** A tap moves its finger no further than this (px) between going down and lifting. */
export const TAP_SLOP = 20;
/** A tap lasts no longer than this (ms). */
export const TAP_MS = 300;
/** The second tap of a double tap follows the first within this (ms)... */
export const DOUBLE_TAP_MS = 300;
/** ...and lands within this many px of it. */
export const DOUBLE_TAP_SLOP = 40;

/** A touch point and when it was (ms, the event's own clock). */
export interface Tap extends Point {
  at: number;
}

/** Whether a touch that went down at `down` and lifted at `up` was a tap (short, and still). */
export function isTap(down: Tap, up: Tap): boolean {
  const lasted = up.at - down.at;
  return (
    lasted >= 0 &&
    lasted <= TAP_MS &&
    Math.hypot(up.x - down.x, up.y - down.y) <= TAP_SLOP
  );
}

/** Whether `now` is the second tap of a double tap that began with `previous`. */
export function isDoubleTap(previous: Tap | null, now: Tap): boolean {
  if (!previous) return false;
  const apart = now.at - previous.at;
  return (
    apart >= 0 &&
    apart <= DOUBLE_TAP_MS &&
    Math.hypot(now.x - previous.x, now.y - previous.y) <= DOUBLE_TAP_SLOP
  );
}

/** The zoom after a double tap at `zoom`: twice the fitted size from the fitted size (within the
 * range `min`..`max`), and the fitted size from anything else. */
export function doubleTapZoom(zoom: number, min: number, max: number): number {
  return Math.abs(zoom - 1) < SNAP_TO_FIT
    ? Math.min(max, Math.max(min, DOUBLE_TAP_ZOOM))
    : 1;
}
