import { expect, test, type Page } from "@playwright/test";
import { expectOnlyFakedCommands } from "./support/a11y";
import { translate } from "./support/fluent";
import {
  FAKE_CLINIC,
  fakeVaultWith,
  myRecords,
  sidebar,
} from "./support/vaultFake";

// Removing a clinic's link (#160): "Remove this link" asks first, naming the clinic and the device;
// Cancel and Escape keep the link and give the focus back; confirming removes it, says so and
// writes it to the history; and a link whose clinic has documents saved here, or that has document
// notices on, offers no removal but says why. The native side is faked (support/vaultFake.ts); what
// the vault checks before it removes is covered by the Rust tests. Names are FAKE.

const en = (
  key: Parameters<typeof translate>[1],
  params?: Parameters<typeof translate>[2],
) => translate("en", key, params);

/** Opens Security: from the sidebar on a computer, from the section tabs on a phone. */
async function openClinics(page: Page, project: string) {
  await page.goto("/");
  await expect(myRecords(page)).toBeVisible();
  const entry =
    project === "phone"
      ? page.getByRole("navigation", {
          name: en("interface.VaultLibrary.section"),
          exact: true,
        })
      : sidebar(page);
  await entry
    .getByRole("button", { name: en("security.title"), exact: true })
    .click();
  await expect(
    page.getByRole("heading", { name: en("portal.title"), exact: true }),
  ).toBeVisible();
}

const removeButton = (page: Page) =>
  page.getByRole("button", { name: en("portal.removeLink"), exact: true });
const confirmation = (page: Page) =>
  page.getByRole("alertdialog", { name: en("portal.removeTitle") });
const clinicHeading = (page: Page) =>
  page.getByRole("heading", { name: FAKE_CLINIC, exact: true });

test("Remove this link asks first, naming the clinic and the device, and Cancel keeps the link", async ({
  page,
}, testInfo) => {
  await fakeVaultWith(page, { start: "unlocked", portal: "linked" });
  await openClinics(page, testInfo.project.name);
  await removeButton(page).click();

  const dialog = confirmation(page);
  await expect(dialog).toBeVisible();
  await expect(dialog).toContainText(FAKE_CLINIC);
  await expect(dialog).toContainText("FAKE device");
  // What removing does and does not undo is said before the patient decides.
  await expect(dialog).toContainText(/saved device keys are erased/);
  await expect(dialog).toContainText(
    /Earlier backups of your vault still hold/,
  );
  // The safe answer has the focus: Enter cannot remove.
  const cancel = dialog.getByRole("button", { name: en("common.cancel") });
  await expect(cancel).toBeFocused();
  await cancel.click();

  await expect(dialog).toHaveCount(0);
  await expect(clinicHeading(page)).toBeVisible();
  await expect(page.getByText(en("portal.removed"))).toHaveCount(0);
  // The focus goes back to the button that opened the question.
  await expect(removeButton(page)).toBeFocused();
  await expectOnlyFakedCommands(page);
});

test("Escape keeps the link too, and Enter on the first focus cancels rather than removes", async ({
  page,
}, testInfo) => {
  await fakeVaultWith(page, { start: "unlocked", portal: "linked" });
  await openClinics(page, testInfo.project.name);

  await removeButton(page).click();
  await expect(confirmation(page)).toBeVisible();
  await page.keyboard.press("Escape");
  await expect(confirmation(page)).toHaveCount(0);
  await expect(clinicHeading(page)).toBeVisible();
  // As for Cancel, the focus goes back to the button that opened the question.
  await expect(removeButton(page)).toBeFocused();

  await removeButton(page).click();
  await expect(confirmation(page)).toBeVisible();
  await page.keyboard.press("Enter");
  await expect(confirmation(page)).toHaveCount(0);
  await expect(clinicHeading(page)).toBeVisible();
  await expect(removeButton(page)).toBeFocused();
  await expect(page.getByText(en("portal.removed"))).toHaveCount(0);
  await expectOnlyFakedCommands(page);
});

test("confirming removes the link, says so, puts the focus on the panel's heading and offers the link form again", async ({
  page,
}, testInfo) => {
  await fakeVaultWith(page, { start: "unlocked", portal: "linked" });
  await openClinics(page, testInfo.project.name);
  await removeButton(page).click();
  await confirmation(page)
    .getByRole("button", { name: en("portal.removeConfirm"), exact: true })
    .click();

  await expect(
    page.getByText(en("portal.removed"), { exact: true }),
  ).toBeVisible();
  await expect(clinicHeading(page)).toHaveCount(0);
  await expect(removeButton(page)).toHaveCount(0);
  // With no clinic left, the form to link one is on the panel, and the panel's heading has the
  // focus (the rule for removing the last working clinic, #382).
  await expect(page.getByLabel(en("portal.address"))).toBeVisible();
  await expect(
    page.getByRole("heading", { name: en("portal.title"), exact: true }),
  ).toBeFocused();
  await expectOnlyFakedCommands(page);
});

test("the removal is written to the audit history", async ({
  page,
}, testInfo) => {
  test.skip(
    testInfo.project.name === "phone",
    "the history is checked on the desktop project only (history.spec.ts)",
  );
  await fakeVaultWith(page, { start: "unlocked", portal: "linked" });
  await openClinics(page, testInfo.project.name);
  await removeButton(page).click();
  await confirmation(page)
    .getByRole("button", { name: en("portal.removeConfirm"), exact: true })
    .click();
  await expect(
    page.getByText(en("portal.removed"), { exact: true }),
  ).toBeVisible();

  await page
    .getByRole("button", { name: en("interface.history.title"), exact: true })
    .click();
  const entries = page.locator("ol.audit-history-list > li");
  await expect(entries.first()).toContainText(
    en("interface.history.event.portalLinkRemoved"),
  );
  await expectOnlyFakedCommands(page);
});

test("a clinic with documents saved here keeps its link, and says why instead of offering to remove it", async ({
  page,
}, testInfo) => {
  await fakeVaultWith(page, {
    start: "unlocked",
    portal: "linked",
    linkKeeps: "documents",
  });
  await openClinics(page, testInfo.project.name);
  await expect(clinicHeading(page)).toBeVisible();
  await expect(
    page.getByText(en("portal.removeKept"), { exact: true }),
  ).toBeVisible();
  await expect(removeButton(page)).toHaveCount(0);
  await expectOnlyFakedCommands(page);
});

test("a clinic with document notices on keeps its link until they are off, and says so", async ({
  page,
}, testInfo) => {
  await fakeVaultWith(page, {
    start: "unlocked",
    portal: "linked",
    linkKeeps: "notices",
  });
  await openClinics(page, testInfo.project.name);
  await expect(clinicHeading(page)).toBeVisible();
  await expect(
    page.getByText(en("portal.removeNotices"), { exact: true }),
  ).toBeVisible();
  await expect(removeButton(page)).toHaveCount(0);
  await expectOnlyFakedCommands(page);
});
