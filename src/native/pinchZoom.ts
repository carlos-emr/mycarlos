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
