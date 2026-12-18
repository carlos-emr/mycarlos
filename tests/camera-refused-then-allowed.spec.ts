import { expect, test, type Page } from "@playwright/test";
import AxeBuilder from "@axe-core/playwright";
import { expectOnlyFakedCommands } from "./support/a11y";
import { chooseAdd } from "./support/menus";
import { translate } from "./support/fluent";
import {
  FAKE_PASSPHRASE,
  fakeCalls,
  fakeVaultWith,
  fillVaultUsername,
  myRecords,
} from "./support/vaultFake";

// Playtest gap (#194, the camera permission flows): the camera is refused, the patient allows it
// in the system's settings, and then tries again. On a computer the window stays open while they
// do, so Try again in the same dialog must now open the camera. On a phone, going to the phone's
// Settings sends myCarlos to the background, which locks the vault: after unlocking, the camera
// must still be explained and asked for (a refusal is not a camera that has worked), and the
// photo is saved once. A large FAKE library (300 documents) is open throughout.
//
// Chromium's fake camera and the faked native side (support/vaultFake.ts) stand in for the real
// ones, as in camera-photo.spec.ts. This shows the dialog, the lock and the IPC wiring; it does
// NOT show what a real phone's camera, its permission screen or its Settings app do.
test.use({
  channel: "chromium",
  launchOptions: { args: ["--use-fake-device-for-media-stream"] },
});

const WCAG = ["wcag2a", "wcag2aa", "wcag21a", "wcag21aa", "wcag22aa"];
const MANY = 300;

const en = (
  key: Parameters<typeof translate>[1],
  params?: Parameters<typeof translate>[2],
) => translate("en", key, params);

/** The window sent to the background, or brought back: what the webview tells the page. */
async function shown(page: Page, visible: boolean) {
  await page.evaluate((visible) => {
    Object.defineProperty(document, "visibilityState", {
      configurable: true,
      get: () => (visible ? "visible" : "hidden"),
    });
    Object.defineProperty(document, "hidden", {
      configurable: true,
      get: () => !visible,
    });
    document.dispatchEvent(new Event("visibilitychange"));
  }, visible);
}

/** The one photo the vault was sent: its first bytes. */
async function savedPhotoStart(page: Page) {
  const calls = await fakeCalls(page, "vault_save_photo");
  expect(calls).toHaveLength(1);
  return (calls[0].photo as { start: number[] }).start;
}

async function takeAndUsePhoto(page: Page) {
  const camera = page.getByRole("dialog", { name: "Take a photo" });
  const shutter = camera.getByRole("button", { name: "Take photo" });
  await expect(shutter).toBeEnabled();
  await expect(shutter).toBeFocused();
  await expect(camera.getByLabel("Camera view")).toBeVisible();
  await shutter.click();
  await camera.getByRole("button", { name: "Use photo" }).click();
  // Saving encodes the JPEG and stores it: longer than a click on a loaded machine.
  await expect(
    page.getByRole("dialog", { name: /^Photo, .+\.jpg$/ }),
  ).toBeVisible({ timeout: 20_000 });
}

test("on a computer, a refused camera allowed in the system's settings opens on Try again in the same dialog, and the photo is saved once", async ({
  page,
  context,
}, testInfo) => {
  test.skip(
    testInfo.project.name === "phone",
    "a phone leaves myCarlos for its Settings: the test below",
  );
  await fakeVaultWith(page, { start: "unlocked", manyDocuments: MANY });
  await page.goto("/");
  await expect(myRecords(page)).toBeVisible();
  await chooseAdd(page, "Take photo");
  const camera = page.getByRole("dialog", { name: "Take a photo" });
  await camera.getByRole("button", { name: "Use the camera" }).click();
  const refused = en("interface.camera.denied", {
    help: en("interface.photo.inWindowsSettingsOpenPrivacySecurityThen"),
  });
  await expect(camera.getByRole("alert")).toHaveText(refused);
  const retry = camera.getByRole("button", { name: "Try again" });
  await expect(retry).toBeFocused();

  // Try again before allowing it: refused again, said again, nothing saved.
  await retry.click();
  await expect(camera.getByRole("alert")).toHaveText(refused);
  await expect(retry).toBeFocused();

  // The patient allows the camera in the system's settings (the window loses the focus while
  // they do, and gets it back) and chooses Try again in the dialog that stayed open.
  await page.evaluate(() => window.dispatchEvent(new Event("blur")));
  await context.grantPermissions(["camera"]);
  await page.evaluate(() => window.dispatchEvent(new Event("focus")));
  await expect(camera).toBeVisible();
  await retry.click();
  await expect(camera.getByRole("alert")).toHaveCount(0);
  await takeAndUsePhoto(page);
  expect(await savedPhotoStart(page)).toEqual([0xff, 0xd8, 0xff]);
  expect(await fakeCalls(page, "vault_lock")).toEqual([]);
  expect(
    (await new AxeBuilder({ page }).withTags(WCAG).analyze()).violations,
  ).toEqual([]);
  await expectOnlyFakedCommands(page);
});

test("on a phone, a refused camera allowed in the phone's Settings: leaving locks the vault, and after unlocking the camera is explained, asked for and the photo saved once", async ({
  page,
  context,
}, testInfo) => {
  test.skip(testInfo.project.name !== "phone", "a phone's own words");
  await fakeVaultWith(page, {
    start: "unlocked",
    platform: "android",
    manyDocuments: MANY,
  });
  await page.goto("/");
  await expect(myRecords(page)).toBeVisible();
  await chooseAdd(page, "Take photo");
  const camera = page.getByRole("dialog", { name: "Take a photo" });
  const explained = camera.getByText(
    "Your phone asks once whether myCarlos may use the camera. The camera is on only while you take the photo. It turns off when you take it, cancel, or myCarlos locks.",
  );
  await expect(explained).toBeVisible();
  await camera.getByRole("button", { name: "Use the camera" }).click();
  await expect(camera.getByRole("alert")).toHaveText(
    en("interface.camera.denied", {
      help: en("interface.photo.openYourPhonesSettingsThenAppsThen"),
    }),
  );
  await expect(camera.getByRole("button", { name: "Try again" })).toBeFocused();
  expect(
    await page.evaluate(
      () => document.documentElement.scrollWidth <= window.innerWidth,
    ),
  ).toBe(true);
  await page.screenshot({ path: testInfo.outputPath("phone-refused.png") });

  // Off to the phone's Settings: myCarlos goes to the background, which locks the vault at once
  // and closes the camera dialog. The camera is allowed there; then the patient comes back.
  await shown(page, false);
  await expect.poll(() => fakeCalls(page, "vault_lock")).toHaveLength(1);
  await context.grantPermissions(["camera"]);
  await shown(page, true);
  await expect(
    page.getByRole("heading", { name: en("unlock.title") }),
  ).toBeVisible();
  await expect(
    page.getByText(en("notice.lockedHidden"), { exact: true }),
  ).toBeVisible();
  await expect(camera).toHaveCount(0);
  expect(await fakeCalls(page, "vault_save_photo")).toEqual([]);

  await fillVaultUsername(page);
  await page
    .getByLabel(en("passphrase.label"), { exact: true })
    .fill(FAKE_PASSPHRASE);
  await page.getByRole("button", { name: en("unlock.submit") }).click();
  await expect(myRecords(page)).toBeVisible();

  // The camera never worked, so it is explained and asked for again, not opened straight away.
  await chooseAdd(page, "Take photo");
  await expect(explained).toBeVisible();
  await camera.getByRole("button", { name: "Use the camera" }).click();
  await takeAndUsePhoto(page);
  expect(await savedPhotoStart(page)).toEqual([0xff, 0xd8, 0xff]);
  expect(await fakeCalls(page, "vault_lock")).toHaveLength(1);
  expect(
    (await new AxeBuilder({ page }).withTags(WCAG).analyze()).violations,
  ).toEqual([]);
  await page.screenshot({ path: testInfo.outputPath("phone-saved.png") });
  await expectOnlyFakedCommands(page);
});
