import { expect, test, type Page } from "@playwright/test";
import AxeBuilder from "@axe-core/playwright";
import { expectOnlyFakedCommands } from "./support/a11y";
import { translate } from "./support/fluent";
import {
  FAKE_PASSPHRASE,
  fakeCalls,
  fakeVaultWith,
  fillVaultUsername,
  myRecords,
  scriptFake,
} from "./support/vaultFake";

// Playtest gap (#194, the camera permission flows), for the portal's link QR (#639): the patient
// taps Scan the QR code and refuses the camera. The typed address stays, and the form still works
// by hand. They go to the phone's Settings to allow the camera, which sends myCarlos to the
// background and locks the vault. After unlocking, Scan works: the address and code are filled in,
// and nothing is sent until they tap Connect. A large FAKE library (300 documents) is open.
//
// The scanner and the QR reader are native (vault_scan_link_qr, vault_portal_parse_link_qr); here
// the faked native side answers them, so this shows the form, the lock and the IPC wiring, NOT a
// real camera, its permission screen or the phone's Settings app.

const WCAG = ["wcag2a", "wcag2aa", "wcag21a", "wcag21aa", "wcag22aa"];
const MANY = 300;
const TYPED = "https://portal.example.test/typed";
const SCANNED = {
  portalUrl: "https://portal.example.test/",
  code: "FAKE0001-FAKE7-Q2M4K",
};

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

async function openConnectedClinics(page: Page) {
  await page
    .getByRole("button", { name: en("security.title"), exact: true })
    .first()
    .click();
  await expect(
    page.getByRole("heading", { name: en("portal.title"), exact: true }),
  ).toBeVisible();
}

const address = (page: Page) =>
  page.getByLabel(en("portal.address"), { exact: true });
const code = (page: Page) =>
  page.getByLabel(en("portal.code"), { exact: true });
const scanButton = (page: Page) =>
  page.getByRole("button", { name: en("portal.scan"), exact: true });

test("on a phone, a QR scan refused, then allowed in the phone's Settings: leaving locks the vault, and after unlocking the scan fills the form and nothing is sent before Connect", async ({
  page,
}, testInfo) => {
  test.skip(testInfo.project.name !== "phone", "the scanner is on a phone");
  await fakeVaultWith(page, {
    start: "unlocked",
    platform: "android",
    portal: "unlinked",
    manyDocuments: MANY,
  });
  await page.goto("/");
  await expect(myRecords(page)).toBeVisible();
  await openConnectedClinics(page);
  await address(page).fill(TYPED);

  // The camera is refused: the form says so, and what was typed stays.
  await scriptFake(page, "vault_scan_link_qr", {
    resolve: { status: "denied" },
  });
  await scanButton(page).click();
  await expect(
    page.getByText(en("portal.scanDenied"), { exact: true }),
  ).toBeVisible();
  await expect(address(page)).toHaveValue(TYPED);
  await expect(scanButton(page)).toBeEnabled();
  expect(await fakeCalls(page, "vault_portal_parse_link_qr")).toEqual([]);
  expect(
    await page.evaluate(
      () => document.documentElement.scrollWidth <= window.innerWidth,
    ),
  ).toBe(true);
  await page.screenshot({ path: testInfo.outputPath("phone-refused.png") });

  // Off to the phone's Settings to allow the camera: myCarlos goes to the background, which
  // locks the vault at once. Then the patient comes back and unlocks.
  await shown(page, false);
  await expect.poll(() => fakeCalls(page, "vault_lock")).toHaveLength(1);
  await shown(page, true);
  await expect(
    page.getByRole("heading", { name: en("unlock.title") }),
  ).toBeVisible();
  await fillVaultUsername(page);
  await page
    .getByLabel(en("passphrase.label"), { exact: true })
    .fill(FAKE_PASSPHRASE);
  await page.getByRole("button", { name: en("unlock.submit") }).click();
  await expect(myRecords(page)).toBeVisible();

  // The camera is allowed now: the scan reads the portal's QR, and native gives back only the
  // address and the code, which fill the form.
  await openConnectedClinics(page);
  await scriptFake(page, "vault_scan_link_qr", {
    resolve: { status: "text", text: "FAKE-LINK-QR-PAYLOAD" },
  });
  await scriptFake(page, "vault_portal_parse_link_qr", { resolve: SCANNED });
  await scanButton(page).click();
  await expect(
    page.getByText(en("portal.scanFilled"), { exact: true }),
  ).toBeVisible();
  await expect(address(page)).toHaveValue(SCANNED.portalUrl);
  await expect(code(page)).toHaveValue(SCANNED.code);
  // Two scans, the refused one and this one; the QR's text read once; nothing sent yet.
  expect(await fakeCalls(page, "vault_scan_link_qr")).toHaveLength(2);
  expect(
    (await fakeCalls(page, "vault_portal_parse_link_qr")).map(
      (call) => call.payload,
    ),
  ).toEqual(["FAKE-LINK-QR-PAYLOAD"]);
  expect(await fakeCalls(page, "vault_portal_connect")).toEqual([]);
  expect(
    (await new AxeBuilder({ page }).withTags(WCAG).analyze()).violations,
  ).toEqual([]);
  await page.screenshot({ path: testInfo.outputPath("phone-filled.png") });

  // Only the patient's tap on Connect sends the scanned address and code.
  await page
    .getByRole("button", { name: en("portal.link"), exact: true })
    .click();
  await expect
    .poll(async () =>
      (await fakeCalls(page, "vault_portal_connect")).map((call) => {
        const request = call.request as { portalBase: string; code: string };
        return [request.portalBase, request.code];
      }),
    )
    .toEqual([[SCANNED.portalUrl, SCANNED.code]]);
  expect(await fakeCalls(page, "vault_lock")).toHaveLength(1);
  await expectOnlyFakedCommands(page);
});
