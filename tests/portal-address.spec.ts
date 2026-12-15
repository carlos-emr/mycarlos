import AxeBuilder from "@axe-core/playwright";
import { expect, test, type Page, type TestInfo } from "@playwright/test";
import { WCAG_TAGS } from "./support/a11y";
import { translate } from "./support/fluent";
import { atLargeText } from "./support/textSize";
import { fakeVaultWith, myRecords } from "./support/vaultFake";

// #707: a document delivered through a portal shows that portal's address, so that a patient can
// spot a clinic name another portal copied: a "Portal address" row in Details, under Source, and
// a line in the reader after "Verified" and the clinic. A large library (hundreds of FAKE clinic
// documents, a host of more than 60 characters) on a 390px phone-sized window and a computer
// window, at the usual text size and at 200%: "Verified" stays whole and first, and the whole
// address is in view, wrapped, never cut short. The native side is faked (support/vaultFake.ts).

const en = (
  key: Parameters<typeof translate>[1],
  params?: Parameters<typeof translate>[2],
) => translate("en", key, params);

const LONG_HOST =
  "patient-portal.fake-northern-riverside-family-health-team.example:8443";
const DOCUMENT = "FAKE Clinic note 1.pdf";

test.beforeEach(({}, testInfo) => {
  test.skip(
    testInfo.project.name === "phone",
    "the windows are sized here; the PDF reader opens on a computer",
  );
});

async function openDetails(page: Page) {
  await page
    .getByRole("button", {
      name: new RegExp(`^${DOCUMENT.replace(".", "\\.")}`),
    })
    .click();
  const details = page.getByRole("dialog", { name: DOCUMENT, exact: true });
  await expect(details).toBeVisible();
  return details;
}

/** No WCAG failure (contrast above all) in the part of the page that shows the address. */
async function expectReadable(page: Page, selector: string) {
  const results = await new AxeBuilder({ page })
    .include(selector)
    .withTags(WCAG_TAGS)
    .analyze();
  expect(
    results.violations.map((violation) => violation.id),
    selector,
  ).toEqual([]);
}

/** A screenshot for review, kept in the test's output folder under its own name and attached to
 * the report. */
async function shoot(page: Page, testInfo: TestInfo, name: string) {
  const path = testInfo.outputPath(`${name}.png`);
  await page.screenshot({ path });
  await testInfo.attach(name, { path, contentType: "image/png" });
}

/** Fails unless all of the element is drawn inside the window and inside every box around it that
 * clips, with no sideways scrolling inside it. */
async function expectWhollyInView(page: Page, selector: string) {
  const problems = await page
    .locator(selector)
    .first()
    .evaluate((element) => {
      const found: string[] = [];
      const shown = element.getBoundingClientRect();
      if (element.scrollWidth > element.clientWidth + 0.5)
        found.push("cut short inside itself");
      if (shown.right > window.innerWidth + 0.5) found.push("past the window");
      for (
        let box = element.parentElement;
        box && box !== document.body;
        box = box.parentElement
      ) {
        const style = getComputedStyle(box);
        if (style.overflowX !== "visible") {
          const edges = box.getBoundingClientRect();
          if (shown.left < edges.left - 0.5 || shown.right > edges.right + 0.5)
            found.push(`clipped by ${box.className}`);
        }
        if (style.position === "fixed") break;
      }
      return found;
    });
  expect(problems).toEqual([]);
}

for (const [width, height] of [
  [390, 844],
  [1280, 800],
] as const)
  for (const large of [false, true])
    test(`shows the whole portal address in Details and the reader at ${width}px${large ? " and 200% text" : ""}, in a large library`, async ({
      page,
    }, testInfo) => {
      await page.setViewportSize({ width, height });
      if (large) await atLargeText(page);
      await fakeVaultWith(page, {
        start: "unlocked",
        newClinicDocuments: 300,
        seenClinicDocuments: 300,
        clinicPortalHost: LONG_HOST,
      });
      await page.goto("/");
      await expect(myRecords(page)).toBeVisible();
      await expect(page.locator(".record-open").first()).toBeVisible();
      // The list keeps its one-line source: the address is not in a row.
      await expect(page.locator(".native-filelist")).not.toContainText(
        LONG_HOST,
      );

      const details = await openDetails(page);
      const label = details.getByText(en("library.portalAddress"), {
        exact: true,
      });
      await expect(label).toBeVisible();
      await expect(details.locator(".record-portal-address")).toHaveText(
        LONG_HOST,
      );
      await expectWhollyInView(page, ".record-portal-address");
      // Under Source, which still starts with Verified.
      const source = details.getByText(en("library.column.source"), {
        exact: true,
      });
      expect((await source.boundingBox())!.y).toBeLessThan(
        (await label.boundingBox())!.y,
      );
      await expectReadable(page, ".native-portal-row");
      // The row may be below the dialog's fold on a phone: centre the whole address for the shot.
      await details
        .locator(".record-portal-address")
        .evaluate((value) => value.scrollIntoView({ block: "center" }));
      await shoot(page, testInfo, `details-${width}${large ? "-200" : ""}`);

      await details
        .getByRole("button", {
          name: en("interface.RecordDetails.read"),
          exact: true,
        })
        .click();
      const trust = page.locator("#reader-trust");
      await expect(trust).toBeVisible();
      const status = trust.getByText(en("library.status.verified"), {
        exact: true,
      });
      const address = trust.locator(".record-portal");
      await expect(address).toHaveText(
        en("library.source.portal", { host: LONG_HOST }),
      );
      await expectWhollyInView(page, "#reader-trust .record-status");
      await expectWhollyInView(page, "#reader-trust .record-portal");
      // Verified first: on the line above the address, or to its left on the same line.
      const at = (await status.boundingBox())!;
      const to = (await address.boundingBox())!;
      expect(at.y < to.y || (at.y === to.y && at.x < to.x)).toBe(true);
      await expectReadable(page, "#reader-trust");
      await shoot(page, testInfo, `reader-${width}${large ? "-200" : ""}`);
    });

test("shows no portal address row when the vault gives none", async ({
  page,
}) => {
  await fakeVaultWith(page, { start: "unlocked", seenClinicDocuments: 2 });
  await page.goto("/");
  await expect(myRecords(page)).toBeVisible();
  await page
    .getByRole("button", { name: /^FAKE Seen clinic note 1\.pdf/ })
    .click();
  const details = page.getByRole("dialog", {
    name: "FAKE Seen clinic note 1.pdf",
    exact: true,
  });
  await expect(details).toBeVisible();
  await expect(
    details.getByText(en("library.status.verified"), { exact: true }),
  ).toBeVisible();
  // Seeded without an address, as a vault from before #707 or a handover.
  await expect(
    details.getByText(en("library.portalAddress"), { exact: true }),
  ).toHaveCount(0);
});
