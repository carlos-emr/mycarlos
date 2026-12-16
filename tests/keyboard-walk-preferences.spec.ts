import { expect, test, type Page } from "@playwright/test";
import {
  expectOnlyFakedCommands,
  screenReaderSmoke,
  walk,
} from "./support/a11y";
import { translate } from "./support/fluent";
import {
  fakeVaultWith,
  myRecords,
  type FakeVaultSetup,
} from "./support/vaultFake";

// Keyboard only (#70), Preferences with the sections keyboard-walk.spec.ts does not see: its walk
// runs where no platform setting is shown. Here each platform's own setting is on the page: the
// background mode on a computer, notices for a closed myCarlos on an Android phone (with a test
// build's Check now) and on an iPhone, and Language folded behind Change on a narrow window. Each
// page is walked as it opens and again once its setting is turned on (or its list opened) with
// the keyboard alone: Tab reaches every control in page order, shows its focus, is not hidden, and
// Tab and Shift+Tab go all the way round (walk() in support/a11y.ts); then the screen-reader smoke
// check. The desktop notification setting is not here: the fake never offers it, as the web view
// in a browser does not. The native side is faked. English only.

const en = (key: Parameters<typeof translate>[1]) => translate("en", key);

test.beforeEach(({}, testInfo) => {
  test.skip(
    testInfo.project.name === "phone",
    "a phone has no keyboard Tab order to walk",
  );
});

async function openPreferences(page: Page, setup: Partial<FakeVaultSetup>) {
  await fakeVaultWith(page, { start: "unlocked", ...setup });
  await page.goto("/");
  await expect(myRecords(page)).toBeVisible();
  // The sidebar's button on a wide window; on a narrow one, wherever the layout puts it.
  await page
    .getByRole("button", { name: en("sidebar.preferences"), exact: true })
    .locator("visible=true")
    .first()
    .focus();
  await page.keyboard.press("Enter");
  await expect(
    page.getByRole("heading", { name: en("sidebar.preferences"), level: 1 }),
  ).toBeVisible();
}

const platforms: {
  name: string;
  setup: Partial<FakeVaultSetup>;
  /** The box this platform's setting turns on, by its words. */
  box: Parameters<typeof translate>[1];
  /** A control the turned-on setting adds or enables, if any. */
  after?: Parameters<typeof translate>[1];
}[] = [
  {
    name: "a computer, with the background mode",
    setup: { background: "available" },
    box: "background.keepRunning",
  },
  {
    name: "an Android phone, a test build",
    setup: { androidNotices: { checkNow: true } },
    box: "androidNotices.allow",
    after: "androidNotices.checkNow",
  },
  {
    name: "an iPhone",
    setup: { iphonePush: {} },
    box: "iphonePush.allow",
  },
];

for (const platform of platforms) {
  // fixme (#763): Space on the setting's box disables it while saving, which drops the focus to
  // the page and nothing gives it back (WCAG 2.4.3), on all three platforms.
  test.fixme(
    `Preferences on ${platform.name} work from the keyboard alone`,
    async ({ page }) => {
      await openPreferences(page, platform.setup);
      const box = page.getByRole("checkbox", {
        name: en(platform.box),
        exact: true,
      });
      await expect(box).not.toBeChecked();
      await walk(page, `Preferences, ${platform.name}`);
      await screenReaderSmoke(page, `Preferences, ${platform.name}`);

      await box.focus();
      await page.keyboard.press("Space");
      await expect(box).toBeChecked();
      await expect(box).toBeFocused();
      if (platform.after)
        await expect(
          page.getByRole("button", { name: en(platform.after), exact: true }),
        ).toBeEnabled();
      await walk(page, `Preferences, ${platform.name}, turned on`);
      await screenReaderSmoke(page, `Preferences, ${platform.name}, turned on`);
      await expectOnlyFakedCommands(page);
    },
  );
}

test("Preferences on a narrow window: Language opens from the keyboard and every control is reached", async ({
  page,
}) => {
  // Under 40em the language list folds behind Change (LanguageSetting, `collapsible`).
  await page.setViewportSize({ width: 600, height: 800 });
  await openPreferences(page, {});
  const change = page.getByRole("button", {
    name: en("language.change"),
    exact: true,
  });
  const english = page.getByRole("radio", { name: "English", exact: true });
  await expect(change).toHaveAttribute("aria-expanded", "false");
  await expect(english).toHaveCount(0);
  await walk(page, "Preferences, narrow, Language folded");

  await change.focus();
  await page.keyboard.press("Enter");
  await expect(english).toBeVisible();
  // The same button, now Done, keeps the focus.
  await expect(
    page.getByRole("button", { name: en("language.changeDone"), exact: true }),
  ).toBeFocused();
  await walk(page, "Preferences, narrow, Language open");
  await screenReaderSmoke(page, "Preferences, narrow, Language open");
  await expectOnlyFakedCommands(page);
});
