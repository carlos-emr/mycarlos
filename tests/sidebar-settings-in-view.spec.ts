import { expect, test, type Page } from "@playwright/test";
import { translate } from "./support/fluent";
import { fakeVaultWith, myRecords, sidebar } from "./support/vaultFake";

// The sidebar's Settings group (Security, Preferences, AI helper) stays in view on a wide window: the
// page beside it scrolls on its own and the window does not, so a long page such as Security cannot
// push the group below the bottom of the window (where the only way to another settings page was to
// scroll to the end of the page). Narrow windows have no sidebar and scroll as before.

const en = (key: Parameters<typeof translate>[1]) => translate("en", key);
const WIDE = [
  { width: 1280, height: 800 },
  { width: 1440, height: 900 },
];

const settings = (page: Page) =>
  sidebar(page).getByRole("group", {
    name: en("sidebar.settings"),
    exact: true,
  });

/** The group's box against the window, after the page beside it is scrolled to its end. */
async function groupInWindow(page: Page) {
  const box = await settings(page).boundingBox();
  const height = page.viewportSize()!.height;
  return {
    box,
    inside: box !== null && box.y >= 0 && box.y + box.height <= height,
  };
}

async function scrollPageToEnd(page: Page) {
  // Every way the content could scroll: the pane itself, and the window.
  await page.evaluate(() => {
    document.querySelector(".library-main")?.scrollTo(0, 1e7);
    window.scrollTo(0, 1e7);
  });
}

test.beforeEach(({}, testInfo) => {
  test.skip(
    testInfo.project.name === "phone",
    "a phone has no sidebar (the tabs above the page)",
  );
});

for (const size of WIDE) {
  test(`the Settings group and the title bar stay in view on Security, Preferences and the records at ${size.width} x ${size.height}`, async ({
    page,
  }) => {
    await page.setViewportSize(size);
    await fakeVaultWith(page, { start: "unlocked" });
    await page.goto("/");
    await expect(myRecords(page)).toBeVisible();
    const pages: [string, () => Promise<void>][] = [
      ["records", async () => {}],
      [
        "Security",
        async () => {
          await settings(page)
            .getByRole("button", { name: en("security.title"), exact: true })
            .click();
          await expect(
            page.getByRole("heading", { name: en("security.title"), level: 1 }),
          ).toBeVisible();
        },
      ],
      [
        "Preferences",
        async () => {
          await settings(page)
            .getByRole("button", {
              name: en("sidebar.preferences"),
              exact: true,
            })
            .click();
          await expect(
            page.getByRole("heading", {
              name: en("sidebar.preferences"),
              level: 1,
            }),
          ).toBeVisible();
        },
      ],
    ];
    for (const [name, open] of pages) {
      await open();
      const before = await groupInWindow(page);
      expect(
        before.inside,
        `${name}: Settings group at y ${before.box?.y} of ${size.height}`,
      ).toBe(true);
      await scrollPageToEnd(page);
      const after = await groupInWindow(page);
      expect(
        after.inside,
        `${name}, scrolled to the end: Settings group at y ${after.box?.y}`,
      ).toBe(true);
      // The window itself does not scroll, so the title bar (and Lock now) stays at the top.
      expect(
        await page.evaluate(() => window.scrollY),
        `${name}: the window scrolled`,
      ).toBe(0);
      await page.evaluate(() =>
        document.querySelector(".library-main")?.scrollTo(0, 0),
      );
      // The keyboard still reaches the end of the page: the last control, when it takes the
      // focus, is scrolled into view inside the pane.
      const last = page
        .locator(".library-main")
        .locator(
          "button:visible, a[href]:visible, input:visible, summary:visible",
        )
        .last();
      await last.focus();
      await expect(
        last,
        `${name}: the last control after it takes the focus`,
      ).toBeInViewport();
      await page.evaluate(() =>
        document.querySelector(".library-main")?.scrollTo(0, 0),
      );
    }
  });
}
