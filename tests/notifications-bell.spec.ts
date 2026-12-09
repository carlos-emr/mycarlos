import { expect, test, type Page } from "@playwright/test";
import { expectNoAxeViolations } from "./support/a11y";
import { fakeCalls, fakeVaultWith } from "./support/vaultFake";

// The Notifications bell and page: what waits for the patient (a person's details, a backup, the
// recovery key, new clinic documents) is one number on the bell and one page, not a stack of
// notes above the list of documents. FAKE data throughout; no name or document is on the page.

const bell = (page: Page) =>
  page.getByRole("button", { name: /^Notifications/ });
const heading = (page: Page) =>
  page.getByRole("heading", { level: 1, name: "Notifications" });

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

    // Above the list: the documents, with their New tags, and no note and no strip.
    await expect(page.getByRole("note")).toHaveCount(0);
    await expect(page.locator(".clinic-new-strip")).toHaveCount(0);

    // The bell's name carries the number; the badge shows the same one.
    const name = (await bell(page).getAttribute("aria-label")) ?? "";
    const count = Number(/\d+/.exec(name)?.[0]);
    expect(count).toBeGreaterThanOrEqual(3);
    await expect(bell(page).locator(".native-bell-count")).toHaveText(
      String(count),
    );
    const box = await bell(page).boundingBox();
    expect(box?.width ?? 0).toBeGreaterThanOrEqual(44);
    expect(box?.height ?? 0).toBeGreaterThanOrEqual(44);
    await expectNoAxeViolations(page, `the library with the bell at ${label}`);

    await bell(page).click();
    await expect(heading(page)).toBeFocused();
    await expect(bell(page)).toHaveAttribute("aria-current", "page");
    // Needs you, and the clinic strip, with nothing of anyone's name.
    await expect(page.getByRole("region", { name: "Needs you" })).toBeVisible();
    await expect(page.locator(".clinic-new-strip")).toBeVisible();
    await expect(page.locator(".native-notifications")).not.toContainText(
      "FAKE Clinic",
    );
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

test("acting on the page lowers the number, and Back to your documents leaves it", async ({
  page,
}) => {
  await fakeVaultWith(page, { start: "unlocked", newClinicDocuments: 2 });
  await page.goto("/");
  await expect(page.locator(".record-open").first()).toBeVisible();
  const before = Number(
    /\d+/.exec((await bell(page).getAttribute("aria-label")) ?? "")?.[0],
  );
  await bell(page).click();
  await page
    .getByRole("button", { name: /Mark all as seen.*2.*new from your clinic/ })
    .click();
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
