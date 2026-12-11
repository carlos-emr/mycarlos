/**
 * Pages of a Notifications list (Ben, 10 Dec: a long list is paged, not scrolled forever).
 *
 * - A list shows {@link NOTIFICATIONS_PAGE_SIZE} entries a page; an empty list is one empty page.
 * - The page asked for is kept inside the pages there are: after the last entry of the last page
 *   is cleared, the list shows the page before it rather than an empty page.
 * - Only the entries of the page shown are returned, so a list of thousands draws one page of rows.
 */
export const NOTIFICATIONS_PAGE_SIZE = 20;

export interface NotificationPage<T> {
  /** The entries of the page shown. */
  items: T[];
  /** The page shown, from 1, after keeping it inside the pages there are. */
  page: number;
  /** How many pages the list has; at least 1. */
  pageCount: number;
}

/** How many pages `total` entries take, never fewer than 1. */
export function notificationPageCount(
  total: number,
  size: number = NOTIFICATIONS_PAGE_SIZE,
): number {
  if (!(size >= 1)) throw new RangeError("page size must be at least 1");
  return Math.max(1, Math.ceil(Math.max(0, total) / Math.floor(size)));
}

/** The entries of page `page` (from 1), with the page kept between 1 and the last page. */
export function notificationPage<T>(
  items: readonly T[],
  page: number,
  size: number = NOTIFICATIONS_PAGE_SIZE,
): NotificationPage<T> {
  const pageCount = notificationPageCount(items.length, size);
  const asked = Number.isFinite(page) ? Math.floor(page) : 1;
  const shown = Math.min(Math.max(1, asked), pageCount);
  const start = (shown - 1) * Math.floor(size);
  return {
    items: items.slice(start, start + Math.floor(size)),
    page: shown,
    pageCount,
  };
}

/** The number on the bell: the count up to 99, then "99+" so the badge keeps its size. */
export function bellCountText(count: number): string {
  return count > 99 ? "99+" : String(Math.max(0, Math.floor(count)));
}
