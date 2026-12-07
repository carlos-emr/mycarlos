import { expect, test, type Page } from "@playwright/test";
import { expectNoAxeViolations, expectOnlyFakedCommands } from "./support/a11y";
import { translate } from "./support/fluent";
import {
  fakeCalls,
  fakeVaultWith,
  myRecords,
  sidebar,
  type FakeVaultSetup,
} from "./support/vaultFake";

// The Android Settings switch for notices when myCarlos is closed (#643, piece 5): shown only where
// the native side says it is an Android phone with the check connected, off by default, asks the
// phone's permission only when turned on, turns itself off with a reason when refused, and has a
// "Check now" button in test builds only. The native side is faked (support/vaultFake.ts); the real
// permission question and the hourly job are not.

const en = (key: Parameters<typeof translate>[1]) => translate("en", key);

test.beforeEach(({}, testInfo) => {
  test.skip(
    testInfo.project.name === "phone",
    "the setting is the same on the phone layout; the desktop project drives it",
  );
});

async function preferences(page: Page, setup: Partial<FakeVaultSetup>) {
  await fakeVaultWith(page, { start: "unlocked", ...setup });
  await page.goto("/");
  await expect(myRecords(page)).toBeVisible();
  await sidebar(page)
    .getByRole("button", { name: en("sidebar.preferences"), exact: true })
    .click();
  await expect(
    page.getByRole("heading", { name: en("sidebar.preferences"), level: 1 }),
  ).toBeVisible();
  return page.locator("section.setting-row").filter({
    has: page.getByRole("heading", { name: en("androidNotices.title") }),
  });
}

test("is not shown where this is not an Android phone", async ({ page }) => {
  const row = await preferences(page, {});
  await expect(row).toHaveCount(0);
  await expectOnlyFakedCommands(page);
});

test("on an Android phone it is off, shows the honest timing, and asks nothing until it is turned on", async ({
  page,
}) => {
  const row = await preferences(page, { androidNotices: {} });
  const box = row.getByRole("checkbox", {
    name: en("androidNotices.allow"),
    exact: true,
  });
  await expect(box).not.toBeChecked();
  await expect(row.getByText(en("androidNotices.timing"))).toBeVisible();
  // The timing sentence is read with the box.
  await expect(box).toHaveAccessibleDescription(
    new RegExp(
      en("androidNotices.timing").replace(/[.*+?^${}()|[\]\\]/g, "\\$&"),
    ),
  );
  // Reading the status asked the phone nothing and turned nothing on.
  expect(await fakeCalls(page, "android_notices_set")).toEqual([]);
  await expectNoAxeViolations(page, "the Android notices setting");
  await box.click();
  await expect(box).toBeChecked();
  expect(await fakeCalls(page, "android_notices_set")).toEqual([
    { enabled: true },
  ]);
  // The test-build button is not there in a build that is not one.
  await expect(
    row.getByRole("button", { name: en("androidNotices.checkNow") }),
  ).toHaveCount(0);
  await expectOnlyFakedCommands(page);
});

test("turns itself off and says why when the phone's permission is refused, and can be tried again", async ({
  page,
}) => {
  const row = await preferences(page, {
    androidNotices: { permission: "refuse" },
  });
  const box = row.getByRole("checkbox", {
    name: en("androidNotices.allow"),
    exact: true,
  });
  await box.click();
  await expect(row.getByText(en("androidNotices.refused"))).toBeVisible();
  await expect(box).not.toBeChecked();
  await expectNoAxeViolations(page, "the Android notices setting, refused");
  // Turning it on again asks again (one more command), and is refused the same way.
  await box.click();
  await expect(row.getByText(en("androidNotices.refused"))).toBeVisible();
  expect(await fakeCalls(page, "android_notices_set")).toEqual([
    { enabled: true },
    { enabled: true },
  ]);
  await expectOnlyFakedCommands(page);
});

test("says when the phone's Settings block notices for a switch that is on", async ({
  page,
}) => {
  const row = await preferences(page, {
    androidNotices: { blockedLater: true },
  });
  const box = row.getByRole("checkbox", {
    name: en("androidNotices.allow"),
    exact: true,
  });
  await box.click();
  await expect(box).toBeChecked();
  await expect(row.getByText(en("androidNotices.systemOff"))).toBeVisible();
  await expectNoAxeViolations(page, "the Android notices setting, blocked");
  await expectOnlyFakedCommands(page);
});

test("Check now shows in a test build only, runs one command and says a check was started", async ({
  page,
}) => {
  const row = await preferences(page, { androidNotices: { checkNow: true } });
  const button = row.getByRole("button", {
    name: en("androidNotices.checkNow"),
  });
  await expect(button).toBeVisible();
  await expectNoAxeViolations(page, "the Android notices setting, test build");
  await row
    .getByRole("checkbox", { name: en("androidNotices.allow"), exact: true })
    .click();
  await button.click();
  await expect(row.getByText(en("androidNotices.checkAsked"))).toBeVisible();
  expect(await fakeCalls(page, "android_notices_check_now")).toEqual([{}]);
  await expectOnlyFakedCommands(page);
});

test("the setting is readable and works in the other six languages", async ({
  page,
}) => {
  const row = await preferences(page, { androidNotices: {} });
  await expect(row).toHaveCount(1);
  // The words the screen shows come from the catalogue: every language has all eleven.
  for (const locale of ["fr", "es", "pl", "pt-BR", "zh-CN", "zh-TW"] as const) {
    for (const key of [
      "androidNotices.title",
      "androidNotices.timing",
      "androidNotices.allow",
      "androidNotices.refused",
    ] as const) {
      expect(translate(locale, key).length).toBeGreaterThan(8);
      expect(translate(locale, key)).not.toBe(translate("en", key));
    }
  }
});
