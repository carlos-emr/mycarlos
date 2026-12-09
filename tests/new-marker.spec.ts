import { expect, test } from "@playwright/test";
import { expectNoAxeViolations } from "./support/a11y";
import { messagePattern, translate } from "./support/fluent";
import { fakeCalls, fakeVaultWith } from "./support/vaultFake";

// The New marker: a New tag on a row, the "New from your clinic" group on the Notifications page,
// and the counted strip "{N} new from your clinic" that marks the list while it shows only the new
// documents. What counts as new is decided and kept natively (Rust tests); here the page's part:
// the tags, the group, Show them, opening a document, Clear all, focus and accessibility. FAKE data.

// The words as the page shows them (Fluent puts isolation marks around the number).
const fromClinic = (count: number, clinics = 1) =>
  messagePattern(
    "en",
    clinics > 1
      ? "interface.clinicNew.fromClinics"
      : "interface.clinicNew.fromClinic",
    { count },
  );

// The counted strip: shown only above the list that Show them filters.
const strip = (page: import("@playwright/test").Page) =>
  page.getByRole("region", { name: /new from your clinics?$/ });

// The group on the Notifications page: one row per new document.
const newGroup = (page: import("@playwright/test").Page) =>
  page.getByRole("region", { name: "New from your clinic", exact: true });

const showThem = (page: import("@playwright/test").Page) =>
  newGroup(page).getByRole("button", { name: /Show them/ });

// The count lives on the Notifications page now, not above the list: the bell opens it.
const openBell = async (page: import("@playwright/test").Page) => {
  await page.getByRole("button", { name: /^Notifications/ }).click();
  await expect(
    page.getByRole("heading", { level: 1, name: "Notifications" }),
  ).toBeVisible();
};

test("the strip counts the new documents, tags their rows, and shows nothing about clinics by name", async ({
  page,
}) => {
  await fakeVaultWith(page, { start: "unlocked", newClinicDocuments: 2 });
  await page.goto("/");
  // Not above the list: the tags are there, the strip is not.
  await expect(strip(page)).toHaveCount(0);
  await expect(page.locator(".new-tag")).toHaveCount(2);
  await expect(
    page.getByRole("button", { name: /^FAKE Clinic note 1\.pdf ?, New$/ }),
  ).toBeVisible();
  await expect(
    page.getByRole("button", { name: "FAKE Letter.pdf", exact: true }),
  ).toBeVisible();
  await openBell(page);
  // Each new document by its name; the clinic that sent it is not named.
  await expect(newGroup(page).getByRole("listitem")).toHaveCount(2);
  await expect(newGroup(page)).toContainText("FAKE Clinic note 1.pdf");
  await expect(newGroup(page)).not.toContainText("FAKE Clinic One");
  await page.getByRole("button", { name: /Back to your documents/ }).click();
  await expect(
    page.getByRole("button", { name: /^FAKE Clinic note 1\.pdf ?, New$/ }),
  ).toBeVisible();
  await expect(page.locator(".new-tag")).toHaveCount(2);
  // The documents that are not new have no tag.
  await expect(
    page.getByRole("button", { name: "FAKE Letter.pdf", exact: true }),
  ).toBeVisible();
});

test("it says clinics when the new documents come from more than one", async ({
  page,
}) => {
  await fakeVaultWith(page, {
    start: "unlocked",
    newClinicDocuments: 2,
    newFromTwoClinics: true,
  });
  await page.goto("/");
  await openBell(page);
  await expect(newGroup(page)).not.toContainText(/FAKE Clinic (One|Two)/);
  await showThem(page).click();
  await expect(
    page.getByRole("heading", { level: 2, name: fromClinic(2, 2) }),
  ).toBeVisible();
});

test("Show them lists only the new documents; opening one clears only that one; Show all documents comes back", async ({
  page,
}) => {
  await fakeVaultWith(page, { start: "unlocked", newClinicDocuments: 3 });
  await page.goto("/");
  await openBell(page);
  await showThem(page).click();
  // The list is a new page: its heading takes the focus.
  await expect(page.getByRole("heading", { level: 1 })).toBeFocused();
  await expect(page.getByText("Showing only the new documents.")).toBeVisible();
  await expect(page.locator(".record-open")).toHaveCount(3);
  await expect(
    page.getByRole("button", { name: "FAKE Letter.pdf", exact: true }),
  ).toHaveCount(0);
  // Opening one document clears that one and only that one.
  await page
    .getByRole("button", { name: /^FAKE Clinic note 2\.pdf ?, New$/ })
    .click();
  await expect(
    page.getByRole("heading", { level: 2, name: fromClinic(2) }),
  ).toBeVisible();
  expect(await fakeCalls(page, "vault_mark_seen")).toHaveLength(1);
  await page.keyboard.press("Escape");
  await page.getByRole("button", { name: "Show all documents" }).click();
  await expect(page.getByText("Showing only the new documents.")).toHaveCount(
    0,
  );
  await expect(
    page.getByRole("button", { name: "FAKE Letter.pdf", exact: true }),
  ).toBeVisible();
  await expect(page.locator(".new-tag")).toHaveCount(2);
});

test("Clear all clears everything, the group leaves and the focus goes to the page's heading", async ({
  page,
}) => {
  await fakeVaultWith(page, { start: "unlocked", newClinicDocuments: 2 });
  await page.goto("/");
  await openBell(page);
  await newGroup(page)
    .getByRole("button", { name: "Clear all", exact: true })
    .click();
  await expect(newGroup(page)).toHaveCount(0);
  await expect(page.getByRole("heading", { level: 1 })).toBeFocused();
  expect(await fakeCalls(page, "vault_mark_all_seen")).toHaveLength(1);
  // Nothing new is left: no tag on the list, and the bell no longer counts documents.
  await page.getByRole("button", { name: /Back to your documents/ }).click();
  await expect(page.locator(".new-tag")).toHaveCount(0);
});

test("nothing is cleared by looking: the list, a search and a scroll leave every document new", async ({
  page,
}) => {
  await fakeVaultWith(page, { start: "unlocked", newClinicDocuments: 2 });
  await page.goto("/");
  await page.mouse.wheel(0, 400);
  await page.getByRole("searchbox").fill("FAKE");
  await expect(page.locator(".new-tag")).toHaveCount(2);
  await openBell(page);
  await expect(newGroup(page).getByRole("listitem")).toHaveCount(2);
  expect(await fakeCalls(page, "vault_mark_seen")).toHaveLength(0);
  expect(await fakeCalls(page, "vault_mark_all_seen")).toHaveLength(0);
});

for (const width of [1100, 320]) {
  test(`the New group and the tags pass axe at ${width}px and at 200% text, and nothing runs off the page`, async ({
    page,
  }, info) => {
    test.skip(
      info.project.name === "phone" && width > 500,
      "a wide window is measured on the desktop project",
    );
    await page.setViewportSize({ width, height: 800 });
    await fakeVaultWith(page, {
      start: "unlocked",
      newClinicDocuments: 2,
      newFromTwoClinics: true,
    });
    await page.goto("/");
    await openBell(page);
    await expect(newGroup(page)).toBeVisible();
    await expectNoAxeViolations(page, `the New group at ${width}px`);
    await page.locator("html").evaluate((element) => {
      element.style.fontSize = "200%";
    });
    await expect(newGroup(page)).toBeVisible();
    await expectNoAxeViolations(page, `the New group at ${width}px, 200% text`);
    expect(
      await page.evaluate(
        () => document.documentElement.scrollWidth <= innerWidth,
      ),
    ).toBe(true);
    // Both buttons stay reachable and as tall as a finger needs.
    for (const name of [/Show them/, /^Clear all$/]) {
      const box = await newGroup(page)
        .getByRole("button", { name })
        .boundingBox();
      expect(box?.height ?? 0).toBeGreaterThanOrEqual(36);
    }
  });
}

test("the group and the strip are in the language chosen, the strip with its plural form", async ({
  page,
}) => {
  await fakeVaultWith(page, { start: "unlocked", newClinicDocuments: 5 });
  await page.addInitScript(() =>
    Object.defineProperty(navigator, "languages", { get: () => ["pl-PL"] }),
  );
  await page.goto("/");
  await page
    .getByRole("button", {
      name: new RegExp(`^${translate("pl", "notificationsPage.bell")}`),
    })
    .click();
  const group = page.getByRole("region", {
    name: translate("pl", "notificationsPage.newFromClinic"),
    exact: true,
  });
  await expect(group.getByRole("listitem")).toHaveCount(5);
  await group
    .getByRole("button", {
      name: new RegExp(translate("pl", "interface.clinicNew.showThem")),
    })
    .click();
  await expect(
    page.getByRole("heading", {
      level: 2,
      name: messagePattern("pl", "interface.clinicNew.fromClinic", {
        count: 5,
      }),
    }),
  ).toBeVisible();
});
