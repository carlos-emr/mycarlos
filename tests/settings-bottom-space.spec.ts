import { expect, test, type Page } from "@playwright/test";
import { expectOnlyFakedCommands } from "./support/a11y";
import { fakeAiWith } from "./support/aiFake";
import { translate } from "./support/fluent";
import { atLargeText } from "./support/textSize";
import { fakeVaultWith, myRecords } from "./support/vaultFake";

// Scrolled to the end, the last section of a settings screen has clear space below it, at least
// as much as between two sections (#725): About myCarlos in Preferences, and Speed on this
// computer in AI helper. FAKE data only.

const en = (key: Parameters<typeof translate>[1]) => translate("en", key);

const SCREENS = [
  {
    screen: "Preferences",
    value: "preferences",
    button: en("sidebar.preferences"),
    last: en("notices.about.title"),
  },
  {
    screen: "AI helper",
    value: "ai",
    button: en("ai.preferences.title"),
    last: en("ai.speed.title"),
  },
];

async function open(page: Page, value: string, label: string) {
  await fakeVaultWith(page, { start: "unlocked" });
  await fakeAiWith(page, {
    model: {
      state: "installed",
      model: { name: "FAKE test model", sha256: "test-only" },
    },
  });
  await page.goto("/");
  await expect(myRecords(page)).toBeVisible();
  // A narrow window swaps the sidebar's buttons for a Section menu.
  const menu = page.getByRole("combobox", { name: "Section" });
  const button = page
    .getByRole("button", { name: label, exact: true })
    .locator("visible=true")
    .first();
  await expect(menu.or(button).first()).toBeVisible();
  if (await menu.isVisible()) await menu.selectOption(value);
  else await button.click();
}

/** Scrolls everything to its end, then reads the space under the last section (down to the first
 * edge that would clip it) and the space above it. */
function spaces(page: Page) {
  return page
    .locator("main section.setting-row")
    .last()
    .evaluate((section) => {
      const above: Element[] = [];
      for (let up = section.parentElement; up; up = up.parentElement)
        above.push(up);
      for (const box of [...above, document.scrollingElement!])
        box.scrollTop = box.scrollHeight;
      let edge = window.innerHeight;
      for (const box of above) {
        if (box === document.body || box === document.documentElement) continue;
        if (getComputedStyle(box).overflowY !== "visible")
          edge = Math.min(edge, box.getBoundingClientRect().bottom);
      }
      const own = section.getBoundingClientRect();
      return {
        below: edge - own.bottom,
        between:
          own.top -
          section.previousElementSibling!.getBoundingClientRect().bottom,
      };
    });
}

for (const { screen, value, button, last } of SCREENS) {
  for (const large of [false, true]) {
    test(`${screen} has space below its last section at ${large ? "200%" : "the usual"} text size`, async ({
      page,
    }, testInfo) => {
      if (large) await atLargeText(page);
      await open(page, value, button);
      await expect(
        page
          .locator("main section.setting-row")
          .last()
          .getByRole("heading", { name: last, exact: true }),
      ).toBeVisible();
      const found = await spaces(page);
      await testInfo.attach(screen, {
        body: await page.screenshot(),
        contentType: "image/png",
      });
      expect(found.between).toBeGreaterThan(0);
      expect(
        found.below,
        "space under the last section",
      ).toBeGreaterThanOrEqual(Math.max(16, found.between));
      await expectOnlyFakedCommands(page);
    });
  }
}
