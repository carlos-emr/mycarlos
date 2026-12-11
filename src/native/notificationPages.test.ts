import { describe, expect, it } from "vitest";
import {
  bellCountText,
  NOTIFICATIONS_PAGE_SIZE,
  notificationPage,
  notificationPageCount,
} from "./notificationPages";

const entries = (n: number) => Array.from({ length: n }, (_, i) => i + 1);

describe("Notifications pages", () => {
  it("shows 20 entries a page", () => {
    expect(NOTIFICATIONS_PAGE_SIZE).toBe(20);
  });

  it.each([
    [0, 1, 0, 0],
    [1, 1, 1, 1],
    [20, 1, 20, 20],
    [21, 2, 1, 21],
    [500, 25, 20, 500],
    [2000, 100, 20, 2000],
  ])(
    "%i entries take %i page(s); the last page holds %i, and every entry is on exactly one page",
    (total, pages, onLast, seenOnce) => {
      const items = entries(total);
      expect(notificationPageCount(total)).toBe(pages);
      expect(notificationPage(items, pages).items).toHaveLength(onLast);
      const all = Array.from(
        { length: pages },
        (_, i) => notificationPage(items, i + 1).items,
      ).flat();
      expect(all).toHaveLength(seenOnce);
      expect(new Set(all).size).toBe(seenOnce);
      expect(all).toEqual(items);
    },
  );

  it("gives the entries of the page asked for, in order", () => {
    const page = notificationPage(entries(500), 2);
    expect(page).toMatchObject({ page: 2, pageCount: 25 });
    expect(page.items[0]).toBe(21);
    expect(page.items.at(-1)).toBe(40);
  });

  it("keeps the page asked for inside the pages there are", () => {
    const items = entries(45);
    expect(notificationPage(items, 0).page).toBe(1);
    expect(notificationPage(items, -3).page).toBe(1);
    expect(notificationPage(items, 99).page).toBe(3);
    expect(notificationPage(items, Number.NaN).page).toBe(1);
    expect(notificationPage(items, 2.7).page).toBe(2);
    expect(notificationPage([], 5)).toEqual({
      items: [],
      page: 1,
      pageCount: 1,
    });
  });

  it("shows the page before once the last entry of the last page is cleared", () => {
    // 21 entries: page 2 holds one. Clearing it leaves 20, one page, and the page shown is 1.
    const before = notificationPage(entries(21), 2);
    expect(before).toMatchObject({ page: 2, pageCount: 2, items: [21] });
    const after = notificationPage(entries(20), 2);
    expect(after).toMatchObject({ page: 1, pageCount: 1 });
    expect(after.items).toHaveLength(20);
    // The same at 2,000: clearing the one entry on page 101 shows page 100.
    expect(notificationPage(entries(2001), 101).items).toEqual([2001]);
    expect(notificationPage(entries(2000), 101).page).toBe(100);
  });

  it("refuses a page size below one", () => {
    expect(() => notificationPageCount(10, 0)).toThrow(RangeError);
    expect(() => notificationPage(entries(10), 1, Number.NaN)).toThrow(
      RangeError,
    );
  });
});

describe("The bell's number", () => {
  it.each([
    [0, "0"],
    [1, "1"],
    [99, "99"],
    [100, "99+"],
    [500, "99+"],
    [2000, "99+"],
  ])("%i shows as %s", (count, shown) => {
    expect(bellCountText(count)).toBe(shown);
  });
});
