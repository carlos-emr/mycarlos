import { expect, test } from "@playwright/test";
import { fakeVaultWith } from "./support/vaultFake";

// The head of the library: the heading, the count ("2 folders · 4 documents in this location") and
// the chip saying where this is ("Top level", "Inside a folder"). The chip is a pill with its own
// padding; laid out as running text, its background rode up over the count line. Each part keeps
// its own box at every width and text size. FAKE data.

const box = async (locator: import("@playwright/test").Locator) => {
  const found = await locator.boundingBox();
  expect(found, String(locator)).not.toBeNull();
  return found!;
};
const overlap = (
  a: { x: number; y: number; width: number; height: number },
  b: { x: number; y: number; width: number; height: number },
) =>
  Math.max(0, Math.min(a.y + a.height, b.y + b.height) - Math.max(a.y, b.y)) *
  Math.max(0, Math.min(a.x + a.width, b.x + b.width) - Math.max(a.x, b.x));

for (const [width, height] of [
  [1280, 800],
  [390, 844],
] as const) {
  test(`the location chip covers neither the count nor the heading at ${width}x${height}, at 100% and 200% text`, async ({
    page,
  }) => {
    await page.setViewportSize({ width, height });
    await fakeVaultWith(page, { start: "unlocked" });
    await page.goto("/");
    await expect(page.locator(".native-location-chip")).toBeVisible();
    for (const size of ["100%", "200%"]) {
      await page.locator("html").evaluate((element, fontSize) => {
        element.style.fontSize = fontSize;
      }, size);
      const chip = await box(page.locator(".native-location-chip"));
      // The visible count line (the head also holds a one-pixel line for screen readers).
      const count = await box(
        page.locator(".main-head p", { hasText: "in this location" }),
      );
      expect(count.height).toBeGreaterThan(10);
      const heading = await box(page.locator(".main-head h1"));
      expect(overlap(chip, count), `chip over the count at ${size}`).toBe(0);
      expect(overlap(chip, heading), `chip over the heading at ${size}`).toBe(
        0,
      );
    }
  });
}
