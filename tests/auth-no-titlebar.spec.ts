import { expect, test, type Page } from "@playwright/test";
import { expectNoAxeViolations, fakeVault } from "./support/a11y";
import { translate } from "./support/fluent";

// The unlock screen and the set-up screens have no title bar (#489, Ben): the form starts at the
// top of the window, and on a computer the unlock form keeps its full width (Ben chose it over a
// narrower one). The window's name and state stay for screen readers, as a header only they read.
// The library keeps its title bar, with Lock now.

const en = (key: Parameters<typeof translate>[1]) => translate("en", key);

const SIZES = [
  { width: 1280, height: 800 },
  { width: 390, height: 844 },
];

/** Nothing of a title bar is on screen, and the state is in the screen-reader header. */
async function expectNoTitleBar(page: Page, state: string) {
  await expect(page.locator(".titlebar")).toHaveCount(0);
  const header = page.locator(".native-auth-window > header.sr-only");
  await expect(header).toHaveCount(1);
  await expect(header).toContainText("myCarlos");
  await expect(header).toContainText(state);
  // Read by screen readers, drawn for no one: one pixel, clipped.
  const box = await header.boundingBox();
  expect(box && box.width * box.height).toBeLessThanOrEqual(1);
}

for (const size of SIZES) {
  test(`the set-up screens have no title bar at ${size.width}x${size.height}`, async ({
    page,
  }, info) => {
    test.skip(
      info.project.name === "phone" && size.width > 600,
      "a computer's width is checked on the desktop project",
    );
    await page.setViewportSize(size);
    await fakeVault(page, "absent", { recoveryKey: false });
    await page.goto("/");
    const comfort = page.getByRole("heading", {
      level: 1,
      name: en("comfort.title"),
    });
    await expect(comfort).toBeVisible();
    await expectNoTitleBar(page, en("frame.state.settingUp"));
    await expectNoAxeViolations(page, "comfort step without a title bar");
    await page
      .getByRole("button", { name: en("comfort.continue"), exact: true })
      .click();
    const create = page.getByRole("heading", {
      level: 1,
      name: en("create.title"),
    });
    await expect(create).toBeVisible();
    await expectNoTitleBar(page, en("frame.state.settingUp"));
    await expectNoAxeViolations(page, "set-up form without a title bar");
    await page.screenshot({
      path: info.outputPath(`setup-${size.width}x${size.height}.png`),
    });
  });

  test(`the unlock screen has no title bar, and its form keeps its width, at ${size.width}x${size.height}`, async ({
    page,
  }, info) => {
    test.skip(
      info.project.name === "phone" && size.width > 600,
      "a computer's width is checked on the desktop project",
    );
    await page.setViewportSize(size);
    await fakeVault(page, "locked");
    await page.goto("/");
    const heading = page.getByRole("heading", {
      level: 1,
      name: en("unlock.title"),
    });
    await expect(heading).toBeVisible();
    await expectNoTitleBar(page, en("frame.state.locked"));
    const passphrase = page.getByLabel(en("passphrase.label"), {
      exact: true,
    });
    const field = await page
      .locator(".secret-control")
      .filter({ has: passphrase })
      .boundingBox();
    if (size.width >= 1000) {
      // The full-width form: the card's 470 px less its padding, never the 288 px proposal.
      expect(field?.width).toBeGreaterThanOrEqual(400);
    } else {
      // A phone: the field takes the window's width, less the screen's margins (48 px a side
      // today); losing the title bar must not narrow it.
      expect(field?.width).toBeGreaterThanOrEqual(size.width - 100);
      const brand = await page.locator(".unlock-brand").boundingBox();
      const picker = await page
        .getByRole("button", { name: /^English \(Language\)$/ })
        .boundingBox();
      expect(picker!.x).toBeGreaterThanOrEqual(brand!.x + brand!.width - 1);
      expect(picker!.y).toBeGreaterThanOrEqual(brand!.y);
      expect(picker!.y + picker!.height).toBeLessThanOrEqual(
        brand!.y + brand!.height,
      );
    }
    // Nothing is cut off or scrolls sideways.
    expect(
      await page.evaluate(
        () => document.documentElement.scrollWidth - window.innerWidth,
      ),
    ).toBeLessThanOrEqual(0);
    await expectNoAxeViolations(page, "unlock screen without a title bar");
    await page.screenshot({
      path: info.outputPath(`unlock-${size.width}x${size.height}.png`),
    });
  });
}

for (const size of [
  { width: 1024, height: 540 },
  { width: 320, height: 568 },
]) {
  test(`keyboard unlock controls and recovery scroll at ${size.width}x${size.height}`, async ({
    page,
  }, info) => {
    await page.setViewportSize(size);
    await fakeVault(page, "locked");
    await page.goto("/");
    const input = page.getByLabel(en("passphrase.label"), { exact: true });
    const show = page.getByRole("button", {
      name: en("passphrase.show"),
      exact: true,
    });
    await input.fill("FAKE walkthrough passphrase");
    await input.press("Tab");
    await expect(show).toBeFocused();
    await expect(
      show.getByText(en("secret.show"), { exact: true }),
    ).toBeVisible();
    await show.press("Space");
    const hide = page.getByRole("button", {
      name: en("passphrase.hide"),
      exact: true,
    });
    await expect(
      hide.getByText(en("secret.hide"), { exact: true }),
    ).toBeVisible();
    await expect(input).toHaveAttribute("type", "text");
    await hide.press("Enter");
    await expect(input).toHaveAttribute("type", "password");
    await expect(input).toHaveValue("FAKE walkthrough passphrase");
    const textBox = (await input.boundingBox())!;
    const toggle = (await show.boundingBox())!;
    expect(textBox.width).toBeGreaterThan(100);
    expect(toggle.x).toBeGreaterThanOrEqual(textBox.x + textBox.width - 1);
    expect(toggle.y).toBeCloseTo(textBox.y, 0);
    expect(toggle.width).toBeGreaterThanOrEqual(44);
    const brand = page.locator(".unlock-logo");
    const start = await brand.boundingBox();
    const pane = page.locator(".unlock-pane");
    const desktop = size.width > 900;
    const forgot = page.getByText(en("unlock.forgot.summary"), { exact: true });
    await forgot.press("Enter");
    if (desktop) expect(await brand.boundingBox()).toEqual(start);

    const reset = page.getByRole("button", { name: en("reset.submit") });
    const confirmation = page.getByLabel(
      translate("en", "reset.type", { phrase: en("native.reset.phrase") }),
    );
    for (
      let i = 0;
      i < 12 &&
      !(await confirmation.evaluate((el) => el === document.activeElement));
      i++
    ) {
      await page.keyboard.press("Tab");
    }
    await expect(confirmation).toBeFocused();
    await confirmation.fill(en("native.reset.phrase"));
    await confirmation.press("Tab");
    await expect(reset).toBeFocused();
    await expect(reset).toBeInViewport({ ratio: 1 });
    if (desktop) {
      expect(await pane.evaluate((el) => el.scrollTop)).toBeGreaterThan(0);
      expect(await page.evaluate(() => window.scrollY)).toBe(0);
      expect(await brand.boundingBox()).toEqual(start);
    } else {
      expect(await page.evaluate(() => window.scrollY)).toBeGreaterThan(0);
      expect(await pane.evaluate((el) => el.scrollTop)).toBe(0);
    }
    expect(
      await page.evaluate(() => document.documentElement.scrollWidth),
    ).toBeLessThanOrEqual(size.width);
    await page.screenshot({ path: info.outputPath("recovery-keyboard.png") });
  });
}
