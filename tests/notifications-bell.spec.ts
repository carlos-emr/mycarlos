import { expect, test, type Page } from "@playwright/test";
import { expectNoAxeViolations } from "./support/a11y";
import { translate } from "./support/fluent";
import { fakeCalls, fakeVaultWith } from "./support/vaultFake";

// The Notifications bell and page: what waits for the patient (a person's details, a backup, the
// recovery key, new clinic documents) is one number on the bell and one page, not a stack of
// notes above the list of documents. FAKE data throughout.

const bell = (page: Page) =>
  page.getByRole("button", { name: /^Notifications/ });
const heading = (page: Page) =>
  page.getByRole("heading", { level: 1, name: "Notifications" });

// A phone's title bar is one line: the logo, the bell with its number, and the lock icon with
// "Lock now". The words "myCarlos" and "Unlocked" leave the screen but not the page, so a screen
// reader still hears them. With text at 200% it may wrap, but nothing leaves the window.
for (const [width, height] of [
  [390, 844],
  [360, 780],
] as const) {
  test(`the title bar is one line at ${width}x${height}, and nothing leaves the window at 200% text`, async ({
    page,
  }) => {
    await page.setViewportSize({ width, height });
    await fakeVaultWith(page, { start: "unlocked", newClinicDocuments: 3 });
    await page.goto("/");
    await expect(page.locator(".record-open").first()).toBeVisible();
    const pill = page.locator(".native-lock-pill");
    await expect(pill).toBeInViewport({ ratio: 1 });
    await expect(bell(page)).toBeInViewport({ ratio: 1 });
    const middle = async (selector: string) => {
      const box = await page.locator(selector).first().boundingBox();
      return (box?.y ?? 0) + (box?.height ?? 0) / 2;
    };
    const logo = await middle(".titlebar-logo");
    expect(Math.abs((await middle(".native-bell-button")) - logo)).toBeLessThan(
      8,
    );
    expect(Math.abs((await middle(".native-lock-pill")) - logo)).toBeLessThan(
      8,
    );
    // Off the screen, still named: the title and the vault's state.
    await expect(page.locator(".titlebar")).toMatchAriaSnapshot(
      `- text: myCarlos`,
    );
    await expect(pill).toMatchAriaSnapshot(`- text: Unlocked`);
    await expect(
      pill.getByRole("button", { name: "Lock now", exact: true }),
    ).toBeVisible();
    await page.locator("html").evaluate((element) => {
      element.style.fontSize = "200%";
    });
    await expect(pill).toBeInViewport({ ratio: 1 });
    await expect(bell(page)).toBeInViewport({ ratio: 1 });
  });
}

for (const [label, width, height] of [
  ["1280x800", 1280, 800],
  ["390x844", 390, 844],
] as const) {
  test(`the bell counts what waits, the page lists it, and both pass axe at ${label}`, async ({
    page,
  }, info) => {
    test.skip(
      info.project.name === "phone" && width > 500,
      "a wide window is measured on the desktop project",
    );
    await page.setViewportSize({ width, height });
    await fakeVaultWith(page, { start: "unlocked", newClinicDocuments: 3 });
    await page.goto("/");
    await expect(page.locator(".record-open").first()).toBeVisible();

    // Above the list: the documents, with their New tags, and no reminder and no strip. (The
    // synthetic-data banner above the window is a note too, so only the list's own area counts.)
    await expect(page.locator("main").getByRole("note")).toHaveCount(0);
    await expect(page.locator(".clinic-new-strip")).toHaveCount(0);

    // Three new documents, one missing-details reminder and the due first-backup reminder wait.
    await expect(bell(page)).toHaveAttribute(
      "aria-label",
      translate("en", "notificationsPage.bellWaiting", { count: 5 }),
    );
    await expect(bell(page).locator(".native-bell-count")).toHaveText("5");
    const box = await bell(page).boundingBox();
    expect(box?.width ?? 0).toBeGreaterThanOrEqual(44);
    expect(box?.height ?? 0).toBeGreaterThanOrEqual(44);
    // The bell must not push the lock pill off the window (at 390 px it once did).
    await expect(page.locator(".native-lock-pill")).toBeInViewport({
      ratio: 1,
    });
    await expectNoAxeViolations(page, `the library with the bell at ${label}`);

    await bell(page).click();
    await expect(heading(page)).toBeFocused();
    await expect(bell(page)).toHaveAttribute("aria-current", "page");
    // Needs you, and one row per new clinic document; the strip is not drawn on the page.
    await expect(page.getByRole("region", { name: "Needs you" })).toBeVisible();
    await expect(
      page
        .getByRole("region", { name: "New from your clinic" })
        .getByRole("listitem"),
    ).toHaveCount(3);
    await expect(page.locator(".clinic-new-strip")).toHaveCount(0);
    expect(
      await page.evaluate(
        () => document.documentElement.scrollWidth <= innerWidth,
      ),
    ).toBe(true);
    await expectNoAxeViolations(page, `the Notifications page at ${label}`);

    // 200% text: still nothing runs off the page.
    await page.locator("html").evaluate((element) => {
      element.style.fontSize = "200%";
    });
    await expect(heading(page)).toBeVisible();
    expect(
      await page.evaluate(
        () => document.documentElement.scrollWidth <= innerWidth,
      ),
    ).toBe(true);
    await expectNoAxeViolations(
      page,
      `the Notifications page at ${label}, 200% text`,
    );
  });
}

for (const [label, width, height] of [
  ["1280x800", 1280, 800],
  ["390x844", 390, 844],
] as const) {
  test(`clearing, opening from Cleared and putting the backup off, at ${label}`, async ({
    page,
  }, info) => {
    test.skip(
      info.project.name === "phone" && width > 500,
      "a wide window is measured on the desktop project",
    );
    await page.setViewportSize({ width, height });
    await fakeVaultWith(page, { start: "unlocked", newClinicDocuments: 2 });
    await page.goto("/");
    await expect(page.locator(".record-open").first()).toBeVisible();
    const waiting = async () =>
      Number(
        /\d+/.exec((await bell(page).getAttribute("aria-label")) ?? "")?.[0] ??
          0,
      );
    const before = await waiting();
    await bell(page).click();
    await expect(heading(page)).toBeFocused();

    // Clear one delivery: the vault is asked to mark that one seen, and the bell falls by one.
    // (Each row's button names carry Fluent's isolation marks around the action and the name.)
    await page
      .getByRole("button", {
        name: /^\u2068?Clear\u2069?, \u2068?FAKE Clinic note 1\.pdf/,
      })
      .click();
    expect(await fakeCalls(page, "vault_mark_seen")).toHaveLength(1);
    await expect.poll(waiting).toBe(before - 1);
    await expect(
      page
        .getByRole("region", { name: "New from your clinic" })
        .getByRole("listitem"),
    ).toHaveCount(1);

    // It is under Cleared now, and still opens.
    const cleared = page.locator(".native-notifications-cleared");
    await cleared.getByText("Cleared", { exact: true }).click();
    await cleared
      .getByRole("button", {
        name: /^\u2068?Open\u2069?, \u2068?FAKE Clinic note 1\.pdf/,
      })
      .click();
    const details = page.getByRole("dialog", {
      name: /FAKE Clinic note 1\.pdf/,
    });
    await expect(details).toBeVisible();
    await details
      .getByRole("button", { name: "Close document details", exact: true })
      .click();

    // The backup reminder's Not now asks the vault to put it off, and says so.
    await bell(page).click();
    await page
      .getByRole("note", { name: "Backup reminder" })
      .getByRole("button", { name: "Not now" })
      .click();
    expect(await fakeCalls(page, "vault_backup_reminder_snooze")).toHaveLength(
      1,
    );
    expect(
      await page.evaluate(
        () => document.documentElement.scrollWidth <= innerWidth,
      ),
    ).toBe(true);
    await expectNoAxeViolations(
      page,
      `the Notifications page after acting on it at ${label}`,
    );
  });
}

test("Clear all lowers the number by every new document, and Back to your documents leaves it", async ({
  page,
}) => {
  await fakeVaultWith(page, { start: "unlocked", newClinicDocuments: 2 });
  await page.goto("/");
  await expect(page.locator(".record-open").first()).toBeVisible();
  const before = Number(
    /\d+/.exec((await bell(page).getAttribute("aria-label")) ?? "")?.[0],
  );
  await bell(page).click();
  await page.getByRole("button", { name: "Clear all", exact: true }).click();
  expect(await fakeCalls(page, "vault_mark_all_seen")).toHaveLength(1);
  // Two documents fewer waiting: the number on the bell fell by two.
  await expect(bell(page)).toHaveAttribute(
    "aria-label",
    new RegExp(`${before - 2}`),
  );
  await page.getByRole("button", { name: /Back to your documents/ }).click();
  await expect(page.locator(".record-open").first()).toBeVisible();
  await expect(bell(page)).not.toHaveAttribute("aria-current", "page");
});

// The page's rows share one layout: on a wide window each row's buttons end at the same right
// edge, with the date before them; on a phone the buttons sit under the document's name.
for (const [label, width, height] of [
  ["1280x800", 1280, 800],
  ["390x844", 390, 844],
] as const) {
  test(`the page's rows line up at ${label}`, async ({ page }) => {
    await page.setViewportSize({ width, height });
    await fakeVaultWith(page, { start: "unlocked", newClinicDocuments: 3 });
    await page.goto("/");
    await bell(page).click();
    await expect(heading(page)).toBeVisible();
    const rows = page
      .getByRole("region", { name: "New from your clinic", exact: true })
      .getByRole("listitem");
    await expect(rows).toHaveCount(3);
    const boxes = await rows.evaluateAll((items) =>
      items.map((item) => {
        const box = (selector: string) =>
          item.querySelector(selector)!.getBoundingClientRect();
        const title = box(".native-notifications-title");
        const actions = box(".native-notifications-row-actions");
        return {
          titleBottom: title.bottom,
          actionsTop: actions.top,
          actionsRight: Math.round(actions.right),
        };
      }),
    );
    if (width > 600) {
      // One right edge for every row's buttons.
      expect(new Set(boxes.map((box) => box.actionsRight)).size).toBe(1);
    } else {
      for (const box of boxes)
        expect(box.actionsTop).toBeGreaterThanOrEqual(box.titleBottom);
    }
    // Nothing runs off the window.
    expect(
      await page.evaluate(
        () => document.documentElement.scrollWidth <= innerWidth,
      ),
    ).toBe(true);
  });
}

// A long list (Ben, 10 Dec: "add pagination and test with a large amount of notifications"):
// 500 new and 500 already-seen clinic documents. Each list draws one page of 20 rows, with
// Previous and Next, and the counts stay the totals. A wide window gives each entry one line.
for (const [label, width, height] of [
  ["1280x800", 1280, 800],
  ["390x844", 390, 844],
] as const) {
  test(`500 new and 500 cleared documents: one page of rows at a time, at ${label}`, async ({
    page,
  }, info) => {
    test.skip(
      info.project.name === "phone" && width > 500,
      "a wide window is measured on the desktop project",
    );
    await page.setViewportSize({ width, height });
    await fakeVaultWith(page, {
      start: "unlocked",
      newClinicDocuments: 500,
      seenClinicDocuments: 500,
    });
    await page.goto("/");
    await expect(page.locator(".record-open").first()).toBeVisible();

    // The badge stops at 99+; the bell's name keeps the real number.
    await expect(bell(page).locator(".native-bell-count")).toHaveText("99+");
    // The 500 new documents plus the same two reminders are counted exactly; the 500 seen
    // documents live under Cleared and do not add to what waits.
    await expect(bell(page)).toHaveAttribute(
      "aria-label",
      translate("en", "notificationsPage.bellWaiting", { count: 502 }),
    );

    const opened = Date.now();
    await bell(page).click();
    const fresh = page.getByRole("region", {
      name: "New from your clinic",
      exact: true,
    });
    await expect(fresh.getByRole("listitem")).toHaveCount(20);
    const renderMs = Date.now() - opened;
    info.annotations.push({
      type: "render",
      description: `${renderMs} ms from the bell to 20 rows of 500`,
    });
    // Generous: it is about half a second on a development machine, and a slow runner must not
    // fail it. A page that drew all 500 rows would be far slower and fail the count above.
    expect(renderMs).toBeLessThan(5_000);
    await expect(fresh.locator(".native-notifications-count")).toHaveText(
      "500",
    );
    // Only one page of each list is in the document, Cleared included while it is closed.
    await expect(
      page.locator(".native-notifications-cleared .native-notifications-row"),
    ).toHaveCount(20);
    const pageLabel = (page: number) =>
      translate("en", "notificationsPage.pageOf", { page, pages: 25 });
    const pages = fresh.getByRole("navigation");
    await expect(pages).toContainText(pageLabel(1));
    await expect(
      pages.getByRole("button", { name: "Previous page" }),
    ).toBeDisabled();

    // One line a row on a wide window, two on a phone; nothing runs off the window sideways.
    const heights = await fresh
      .locator(".native-notifications-row")
      .evaluateAll((rows) =>
        rows.map((row) => row.getBoundingClientRect().height),
      );
    expect(Math.max(...heights)).toBeLessThan(width > 600 ? 60 : 100);
    const noSideways = () =>
      page.evaluate(() => document.documentElement.scrollWidth <= innerWidth);
    expect(await noSideways()).toBe(true);

    // The page heading and the vault's chrome stay put while the patient reads a long list.
    const region = page.getByRole("region", {
      name: "Notifications",
      exact: true,
    });
    const title = heading(page);
    await expect(title).toBeInViewport();
    const titleY = await title.evaluate((el) => el.getBoundingClientRect().top);
    const scrollTop = () => region.evaluate((el) => el.scrollTop);
    expect(
      await page.evaluate(() => {
        const outer = document.scrollingElement!;
        return outer.scrollHeight - outer.clientHeight;
      }),
    ).toBeLessThanOrEqual(1);
    const expectStationaryPage = async () => {
      expect(
        await title.evaluate((el) => el.getBoundingClientRect().top),
      ).toBeCloseTo(titleY, 1);
      expect(
        await page.evaluate(() => document.scrollingElement!.scrollTop),
      ).toBe(0);
    };
    await page.locator(".native-notifications > .breadcrumb").focus();
    await page.keyboard.press("Tab");
    await expect(region).toBeFocused();
    await page.keyboard.press("PageDown");
    await expect.poll(scrollTop).toBeGreaterThan(0);
    await expectStationaryPage();
    await page.keyboard.press("Home");
    await expect.poll(scrollTop).toBe(0);
    // Paging leaves an overlap for reading, and the next key takes effect immediately.
    await page.keyboard.press("PageDown");
    const afterPageDown = await scrollTop();
    expect(afterPageDown).toBeGreaterThan(0);
    expect(afterPageDown).toBeLessThan(
      await region.evaluate((el) => el.clientHeight),
    );
    await page.keyboard.press("PageUp");
    await expect.poll(scrollTop).toBeLessThanOrEqual(1);
    await page.keyboard.press("End");
    await expect
      .poll(() =>
        region.evaluate(
          (el) => el.scrollHeight - el.clientHeight - el.scrollTop,
        ),
      )
      .toBeLessThanOrEqual(1);
    await page.keyboard.press("Home");
    await expect.poll(scrollTop).toBe(0);
    await expect(region).toBeFocused();
    await expectStationaryPage();
    await region.hover();
    await page.mouse.wheel(0, 480);
    await expect.poll(scrollTop).toBeGreaterThan(0);
    await expectStationaryPage();

    // Next: the second 20, the page number, and the focus on the list's heading.
    await pages.getByRole("button", { name: "Next page" }).click();
    await expect(pages).toContainText(pageLabel(2));
    await expect(
      fresh.locator(".native-notifications-title").first(),
    ).toHaveText("FAKE Clinic note 21.pdf");
    await expect(
      page.getByRole("heading", { name: "New from your clinic", exact: true }),
    ).toBeFocused();
    await expect(fresh.getByRole("listitem")).toHaveCount(20);

    // Cleared: newest first, 20 at a time, its count the total.
    const cleared = page.locator(".native-notifications-cleared");
    await expect(cleared.locator(".native-notifications-count")).toHaveText(
      "500",
    );
    await cleared.getByText("Cleared", { exact: true }).click();
    await expect(
      cleared.locator(".native-notifications-title").first(),
    ).toHaveText("FAKE Seen clinic note 500.pdf");
    const clearedPages = cleared.getByRole("navigation");
    await expect(clearedPages).toContainText(pageLabel(1));
    await clearedPages.getByRole("button", { name: "Next page" }).click();
    await expect(clearedPages).toContainText(pageLabel(2));
    await expect(
      cleared.locator(".native-notifications-title").first(),
    ).toHaveText("FAKE Seen clinic note 480.pdf");
    expect(await noSideways()).toBe(true);
    await expectStationaryPage();
    await expectNoAxeViolations(page, `Notifications with 500 at ${label}`);
  });
}
