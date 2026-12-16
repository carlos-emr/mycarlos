import { expect, test, type Page } from "@playwright/test";
import {
  expectEveryControlNamed,
  expectOnlyFakedCommands,
} from "./support/a11y";
import { fakeVaultWith, myRecords } from "./support/vaultFake";

// Keyboard only (#70), a library of 2,000 FAKE documents. Each row is three Tab stops (Select, its
// name, Details), so a full Tab round (walk() in support/a11y.ts, which gives up after 150 presses)
// is not possible here; the short screens are walked in keyboard-walk.spec.ts. This checks what a
// long list adds: Tab goes into the list from the search field, then on through the rows in order,
// and Shift+Tab back; every stop is inside the list's own scrolling region, not covered by
// anything, and shows its focus ring; the list has scrolled to follow the focus; and every one of
// the list's controls has a name. The native side is faked. English only.

const MANY = 2000;
/** Tab stops walked into the list, and back: well past the first screen of rows. */
const STOPS = 90;

test.beforeEach(({}, testInfo) => {
  test.skip(
    testInfo.project.name === "phone",
    "a phone has no keyboard Tab order to walk",
  );
  test.setTimeout(240_000);
});

/**
 * Where focus is, measured against the scrolling region and the rows' own controls in page order.
 * The region also holds the search row, which sticks to its top: a row focused from below must
 * scroll to just under it, not behind it (WCAG 2.4.11), which the `covered` check sees.
 */
async function focusInList(page: Page) {
  return page.evaluate(() => {
    const list = document.querySelector<HTMLElement>(".library-list-scroll")!;
    const focused = document.activeElement as HTMLElement | null;
    const controls = Array.from(
      list.querySelectorAll<HTMLElement>(
        "article button, article a[href], article input, article select",
      ),
    ).filter(
      (element) => element.tabIndex >= 0 && !element.matches(":disabled"),
    );
    if (!focused || !controls.includes(focused))
      return {
        inList: false,
        index: -1,
        inView: false,
        covered: false,
        ring: false,
        top: list.scrollTop,
      };
    const box = focused.getBoundingClientRect();
    const region = list.getBoundingClientRect();
    const inView =
      box.top >= region.top - 1 &&
      box.bottom <= region.bottom + 1 &&
      box.bottom <= innerHeight + 1 &&
      box.top >= -1;
    const hit = document.elementFromPoint(
      box.left + box.width / 2,
      box.top + box.height / 2,
    );
    const style = getComputedStyle(focused);
    return {
      inList: true,
      index: controls.indexOf(focused),
      inView,
      covered: !(hit && (hit === focused || focused.contains(hit))),
      ring: style.outlineStyle !== "none" && parseFloat(style.outlineWidth) > 0,
      top: list.scrollTop,
    };
  });
}

test("a 2,000-document library: Tab and Shift+Tab go through the rows in order, each in view with its focus shown", async ({
  page,
}) => {
  await page.setViewportSize({ width: 1280, height: 800 });
  await fakeVaultWith(page, { start: "unlocked", manyDocuments: MANY });
  await page.goto("/");
  await expect(myRecords(page)).toBeVisible();
  const list = page.locator(".library-list-scroll");
  await expect(
    list.getByRole("button", { name: "FAKE Document 2000.pdf", exact: true }),
  ).toHaveCount(1);

  // From the search field, Tab reaches the first row within a few presses (the search row's
  // other controls sit between).
  await page.getByRole("searchbox").first().focus();
  let at = await focusInList(page);
  for (let press = 0; press < 20 && !at.inList; press++) {
    await page.keyboard.press("Tab");
    at = await focusInList(page);
  }
  expect(at.inList, "Tab from the search field reaches the list").toBe(true);
  expect(at.index, "the first stop in the list is its first control").toBe(0);

  const problems: string[] = [];
  const check = (step: string, expected: number) => {
    if (!at.inList) problems.push(`${step}: focus left the list`);
    else {
      if (at.index !== expected)
        problems.push(`${step}: focus on control ${at.index}, not ${expected}`);
      if (!at.inView)
        problems.push(`${step}: control ${at.index} is out of view`);
      if (at.covered) problems.push(`${step}: control ${at.index} is covered`);
      if (!at.ring)
        problems.push(`${step}: control ${at.index} shows no focus ring`);
    }
  };
  check("first stop", 0);
  for (let stop = 1; stop <= STOPS; stop++) {
    await page.keyboard.press("Tab");
    at = await focusInList(page);
    check(`Tab ${stop}`, stop);
  }
  expect(at.top, "the list scrolled to follow the focus").toBeGreaterThan(0);
  for (let stop = STOPS - 1; stop >= 0; stop--) {
    await page.keyboard.press("Shift+Tab");
    at = await focusInList(page);
    check(`Shift+Tab back to ${stop}`, stop);
  }
  expect(problems, "a 2,000-document list from the keyboard").toEqual([]);

  // A screen reader reads a name for every control in the region: over 6,000 of them.
  await expectEveryControlNamed(list, "a 2,000-document library");
  await expectOnlyFakedCommands(page);
});
