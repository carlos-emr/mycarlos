import { expect, test } from "@playwright/test";
import { LOCALES } from "../src/i18n/types";
import { expectNoAxeViolations } from "./support/a11y";
import { translate } from "./support/fluent";
import { fakeVaultWith } from "./support/vaultFake";

// The unlock screen's waiting-document line with the day to unlock by (#726), in every language,
// at a computer's width, a phone's, and a small phone with 200% text. FAKE data only.

const SIZES = [
  { name: "desktop", width: 1280, height: 800, font: 16, phone: false },
  { name: "phone", width: 390, height: 844, font: 16, phone: true },
  { name: "phone-200", width: 320, height: 900, font: 32, phone: true },
];

for (const size of SIZES)
  test(`the unlock screen names the day to unlock by, ${size.name}`, async ({
    browser,
  }, info) => {
    test.skip(info.project.name !== "desktop", "sets its own sizes");
    for (const locale of LOCALES) {
      const context = await browser.newContext({
        baseURL: info.project.use.baseURL,
        viewport: { width: size.width, height: size.height },
        ...(size.phone ? { isMobile: true, hasTouch: true } : {}),
      });
      try {
        const page = await context.newPage();
        await page.addInitScript(
          (locale) => localStorage.setItem("mycarlos.language.v1", locale),
          locale,
        );
        await fakeVaultWith(page, {
          start: "locked",
          background: "available",
          trayWaiting: { unlockBy: "2026-12-25" },
        });
        if (size.font !== 16) {
          const cdp = await context.newCDPSession(page);
          await cdp.send("Page.setFontSizes", {
            fontSizes: { standard: size.font },
          });
        }
        await page.goto("/");
        await expect(page.locator("html")).toHaveAttribute("lang", locale);
        const date = new Intl.DateTimeFormat(locale, {
          day: "numeric",
          month: "short",
        }).format(new Date(2026, 11, 25));
        const line = page.getByRole("status").filter({ hasText: date });
        await expect(line).toBeVisible();
        await expect(line).toContainText("myCarlos");
        await expect(
          page.getByText(translate(locale, "native.tray.waiting")),
        ).toHaveCount(0);
        // The sentence wraps inside the window: nothing to scroll sideways to.
        expect(
          await page.evaluate(
            () =>
              document.documentElement.scrollWidth -
              document.documentElement.clientWidth,
          ),
          `${locale} scrolls sideways`,
        ).toBeLessThanOrEqual(0);
        await line.scrollIntoViewIfNeeded();
        await page.screenshot({
          path: info.outputPath(`unlock-${size.name}-${locale}.png`),
        });
        await expectNoAxeViolations(page, `unlock ${size.name} ${locale}`);
      } finally {
        await context.close();
      }
    }
  });
