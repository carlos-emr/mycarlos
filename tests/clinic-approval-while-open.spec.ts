import { expect, test, type Page } from "@playwright/test";
import { expectOnlyFakedCommands } from "./support/a11y";
import { translate } from "./support/fluent";
import {
  FAKE_CLINIC,
  FAKE_IDS,
  fakeCalls,
  fakeSnapshot,
  fakeVaultWith,
  myRecords,
} from "./support/vaultFake";

// #194: what the person sees when the clinic acts while Connected clinics is
// open. The device is linked and its approval request is waiting; the clinic
// view's own read-only checks (#137) then find the request approved, or find
// the device removed from the portal account. Nothing is pressed in between:
// the page changes by itself. The native side is the shared fake
// (support/vaultFake.ts, `approval.checks`); the approval protocol itself is
// covered by the Rust tests and the portal's own checks.

const en = (
  key: Parameters<typeof translate>[1],
  params?: Parameters<typeof translate>[2],
) => translate("en", key, params);

// The checks run on the page's real timers: the first a few seconds after the
// panel opens, the next on its backoff.
test.setTimeout(120_000);
const BY_A_LATER_CHECK = { timeout: 75_000 };

async function openConnectedClinics(page: Page) {
  await page.goto("/");
  await expect(myRecords(page)).toBeVisible();
  // A wide window has the sections as buttons, a phone as one picker.
  const security = en("security.title");
  const picker = page.getByRole("combobox", {
    name: en("interface.VaultLibrary.section"),
  });
  const button = page.getByRole("button", { name: new RegExp(`^${security}`) });
  await expect(picker.or(button).first()).toBeVisible();
  if (await picker.isVisible()) await picker.selectOption({ label: security });
  else await button.first().click();
  await expect(
    page.getByRole("heading", { name: en("portal.title"), exact: true }),
  ).toBeVisible();
}

const checks = (page: Page) => fakeCalls(page, "vault_refresh_device_approval");

const fitsWindow = (page: Page) =>
  page.evaluate(
    () => document.documentElement.scrollWidth <= window.innerWidth,
  );

test("a device waiting for its clinic is said approved when a check finds the approval, with nothing pressed", async ({
  page,
}) => {
  await fakeVaultWith(page, {
    start: "unlocked",
    portal: "linked",
    approval: { status: "pending", checks: ["pending", "accepted"] },
  });
  await openConnectedClinics(page);
  const approved = page.getByText(en("portal.approved"), { exact: true });
  const waiting = page.getByText(en("portal.awaitingClinic"), { exact: true });

  // The first check finds the request still with the clinic.
  await expect(waiting).toBeVisible({ timeout: 20_000 });
  await expect(approved).toHaveCount(0);
  await expect(
    page.getByRole("heading", { name: FAKE_CLINIC, exact: true }),
  ).toBeVisible();

  // A later check finds the approval: said on the card and in the panel's
  // status line, and the waiting words are gone.
  await expect(approved.first()).toBeVisible(BY_A_LATER_CHECK);
  await expect(approved).toHaveCount(2);
  await expect(waiting).toHaveCount(0);
  await expect(page.locator("#portal-status")).toHaveText(
    en("portal.approved"),
  );
  // An approved device has no request left to send or start.
  await expect(
    page.getByRole("button", { name: en("portal.retryApproval"), exact: true }),
  ).toHaveCount(0);
  await expect(
    page.getByRole("button", {
      name: en("portal.restartApproval"),
      exact: true,
    }),
  ).toHaveCount(0);
  // The clinic is still listed, as a working link.
  await expect(
    page.getByRole("heading", { name: FAKE_CLINIC, exact: true }),
  ).toBeVisible();
  // Two checks found it, each for this link; the approval needs no more.
  const made = await checks(page);
  expect(made).toEqual([{ linkId: FAKE_IDS.link }, { linkId: FAKE_IDS.link }]);
  await page.waitForTimeout(8_000);
  expect(await checks(page)).toHaveLength(2);
  expect(await fitsWindow(page)).toBe(true);
  await expectOnlyFakedCommands(page);
});

test("a device removed from the portal account while the page is open is said removed, and the link form comes back", async ({
  page,
}) => {
  await fakeVaultWith(page, {
    start: "unlocked",
    portal: "linked",
    approval: { status: "pending", checks: ["pending", "removed"] },
  });
  await openConnectedClinics(page);
  const removed = page.getByText(en("portal.deviceRemoved"), { exact: true });
  const clinic = page.getByRole("heading", { name: FAKE_CLINIC, exact: true });

  await expect(
    page.getByText(en("portal.awaitingClinic"), { exact: true }),
  ).toBeVisible({ timeout: 20_000 });
  await expect(clinic).toBeVisible();
  await expect(removed).toHaveCount(0);

  // A later check finds the device removed: said once, in the panel; the
  // clinic is no longer a working link, and never called approved.
  await expect(removed.first()).toBeVisible(BY_A_LATER_CHECK);
  await expect(removed).toHaveCount(1);
  await expect(clinic).toHaveCount(0);
  await expect(
    page.getByText(en("portal.approved"), { exact: true }),
  ).toHaveCount(0);
  // With no working link left, the link form is on the panel again (#293),
  // not behind Link another clinic.
  await expect(page.getByLabel(en("portal.address"))).toBeVisible();
  await expect(
    page.getByRole("button", { name: en("portal.linkAnother"), exact: true }),
  ).toHaveCount(0);

  // The removed device is kept with the earlier attempts, where it says why
  // and offers no request.
  await page
    .getByRole("button", {
      name: en("portal.earlierShow", { count: 1 }),
      exact: true,
    })
    .click();
  await expect(clinic).toBeVisible();
  // Said on the device's own card as well as in the panel.
  await expect.poll(() => removed.count()).toBeGreaterThan(1);
  await expect(
    page.getByRole("button", { name: en("portal.retryApproval"), exact: true }),
  ).toBeDisabled();

  // The vault keeps the link, marked removed by its clinic; checking again
  // cannot help, so no further check is made.
  const links = (
    (await fakeSnapshot(page)) as unknown as {
      portalLinks: { id: string; clinicRemoved?: boolean }[];
    }
  ).portalLinks;
  expect(links).toHaveLength(1);
  expect(links[0]).toMatchObject({ id: FAKE_IDS.link, clinicRemoved: true });
  expect(await checks(page)).toHaveLength(2);
  await page.waitForTimeout(8_000);
  expect(await checks(page)).toHaveLength(2);
  expect(await fitsWindow(page)).toBe(true);
  await expectOnlyFakedCommands(page);
});
