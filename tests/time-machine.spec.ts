import { expect, test } from "@playwright/test";
import { translate } from "./support/fluent";
import { fakeCalls, fakeVaultWith } from "./support/vaultFake";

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

test("off a Mac there is no Time Machine choice", async ({ page }) => {
  await fakeVaultWith(page, { start: "unlocked" });
  await openPreferences(page);
  await expect(box(page)).toHaveCount(0);
  expect(await fakeCalls(page, "backup_time_machine_status")).not.toEqual([]);
});
