import { expect, test } from "@playwright/test";
import { translate } from "./support/fluent";
import {
  FAKE_PASSPHRASE,
  fakeCalls,
  fakeVaultWith,
  fillVaultUsername,
  myRecords,
  refusal,
  scriptFake,
} from "./support/vaultFake";

// Preferences > Time Machine on a Mac (#696): off unless turned on, saved by the native side, which
// is faked (support/vaultFake.ts). The folder's exclusion itself is native (Foundation) and covered
// by the Rust tests and a Mac; this covers what the screen asks and shows.

const en = (
  key: Parameters<typeof translate>[1],
  params?: Parameters<typeof translate>[2],
) => translate("en", key, params);

test.beforeEach(({}, testInfo) => {
  test.skip(testInfo.project.name === "phone", "a Mac setting");
});

async function openPreferences(page: import("@playwright/test").Page) {
  await page.goto("/");
  await page
    .getByRole("button", { name: en("sidebar.preferences"), exact: true })
    .click();
  await expect(
    page.getByRole("heading", { name: en("sidebar.preferences"), exact: true }),
  ).toBeVisible();
}
const box = (page: import("@playwright/test").Page) =>
  page.getByRole("checkbox", { name: en("timeMachine.include"), exact: true });

test("a Mac's Time Machine choice is off by default, says why, and turns on", async ({
  page,
}) => {
  await fakeVaultWith(page, { start: "unlocked", timeMachine: "off" });
  await openPreferences(page);
  await expect(box(page)).not.toBeChecked();
  await expect(page.getByText(en("timeMachine.summary"))).toBeVisible();
  await expect(page.getByText(en("timeMachine.help"))).toBeHidden();
  await page
    .getByText(en("preferences.moreTimeMachine"), { exact: true })
    .click();
  await expect(page.getByText(en("timeMachine.help"))).toBeVisible();
  await box(page).check();
  await expect(box(page)).toBeChecked();
  expect(await fakeCalls(page, "backup_set_time_machine")).toEqual([
    { enabled: true },
  ]);
  // Included for real: nothing to warn about.
  await expect(page.getByRole("alert")).toHaveCount(0);
});

test("turning it on when the folder stays excluded keeps the choice and says the vault is still left out", async ({
  page,
}) => {
  await fakeVaultWith(page, { start: "unlocked", timeMachine: "includeFails" });
  await openPreferences(page);
  await expect(box(page)).not.toBeChecked();
  await expect(page.getByRole("alert")).toHaveCount(0);
  await box(page).check();
  await expect(box(page)).toBeChecked();
  await expect(page.getByRole("alert")).toHaveText(en("timeMachine.leftOut"));
  expect(await fakeCalls(page, "backup_set_time_machine")).toEqual([
    { enabled: true },
  ]);
});

test("turning it off when the exclusion cannot be set shows off and says the vault stays closed", async ({
  page,
}) => {
  await fakeVaultWith(page, { start: "unlocked", timeMachine: "excludeFails" });
  await openPreferences(page);
  await expect(box(page)).toBeChecked();
  await box(page).uncheck();
  await expect(page.getByRole("alert")).toHaveText(
    en("timeMachine.excludeFailed"),
  );
  await expect(box(page)).not.toBeChecked();
});

// A Mac that cannot keep the vault out of Time Machine refuses to open it while the choice is off.
// The way out, turning the choice on, needs no open vault: the unlock screen offers it under the
// message, in the Mac's words, and the next unlock opens the vault.
async function unlockRefusedForTheExclusion(
  page: import("@playwright/test").Page,
  key: "timeMachine.excludeFailed" | "native.backupExclusionFailed",
) {
  await page.goto("/");
  await fillVaultUsername(page);
  await scriptFake(page, "vault_unlock_named", {
    reject: refusal("backup_exclusion_failed", key),
  });
  await page
    .getByLabel(en("passphrase.label"), { exact: true })
    .fill(FAKE_PASSPHRASE);
  await page.getByRole("button", { name: en("unlock.submit") }).click();
  await expect(page.getByText(en(key), { exact: true })).toBeVisible();
}

test("a Mac that cannot keep the vault out of Time Machine offers the switch on the unlock screen, and the vault then opens", async ({
  page,
}) => {
  await fakeVaultWith(page, { start: "locked", timeMachine: "off" });
  await unlockRefusedForTheExclusion(page, "timeMachine.excludeFailed");
  await expect(box(page)).toBeVisible();
  await expect(box(page)).not.toBeChecked();
  await expect(
    page.getByRole("heading", { name: en("unlock.title") }),
  ).toBeVisible();

  await box(page).check();
  await expect(box(page)).toBeChecked();
  expect(await fakeCalls(page, "backup_set_time_machine")).toEqual([
    { enabled: true },
  ]);
  // Still locked: turning it on opened nothing. The next unlock does.
  await expect(myRecords(page)).toHaveCount(0);
  await page
    .getByLabel(en("passphrase.label"), { exact: true })
    .fill(FAKE_PASSPHRASE);
  await page.getByRole("button", { name: en("unlock.submit") }).click();
  await expect(myRecords(page)).toBeVisible();
  await expect(box(page)).toHaveCount(0);
});

test("on a Mac the switch is not offered for any other refusal", async ({
  page,
}) => {
  await fakeVaultWith(page, { start: "locked", timeMachine: "off" });
  await page.goto("/");
  await fillVaultUsername(page);
  await scriptFake(page, "vault_unlock_named", {
    reject: refusal("storage", "native.error.35"),
  });
  await page
    .getByLabel(en("passphrase.label"), { exact: true })
    .fill(FAKE_PASSPHRASE);
  await page.getByRole("button", { name: en("unlock.submit") }).click();
  await expect(
    page.getByText(en("native.error.35"), { exact: true }),
  ).toBeVisible();
  await expect(box(page)).toHaveCount(0);
});

test("off a Mac the exclusion's refusal keeps the phone's words and offers no switch", async ({
  page,
}) => {
  await fakeVaultWith(page, { start: "locked" });
  await unlockRefusedForTheExclusion(page, "native.backupExclusionFailed");
  await expect(box(page)).toHaveCount(0);
  expect(await fakeCalls(page, "backup_set_time_machine")).toEqual([]);
});

test("off a Mac there is no Time Machine choice", async ({ page }) => {
  await fakeVaultWith(page, { start: "unlocked" });
  await openPreferences(page);
  await expect(box(page)).toHaveCount(0);
  expect(await fakeCalls(page, "backup_time_machine_status")).not.toEqual([]);
});
