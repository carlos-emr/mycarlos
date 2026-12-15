import { expect, test, type Page } from "@playwright/test";
import { expectNoAxeViolations } from "./support/a11y";
import { translate } from "./support/fluent";
import { fakeVaultWith, myRecords } from "./support/vaultFake";

// The build switch (#728), in the built app. An evaluation build (every build unless
// MYCARLOS_BUILD_TYPE says otherwise; the preview on the usual port) shows the synthetic-data
// banner on the set-up, unlock and library screens. A release build (the second preview server in
// playwright.config.ts) shows no synthetic-data title and no "Do not use real patient
// information", and the library keeps where the files are as a plain line. The app's own answer
// (runtime_info) is given as the matching type; one test gives the other, and evaluation wins.
// FAKE data only.

const en = (key: Parameters<typeof translate>[1]) => translate("en", key);
const strip = (text: string) => text.replace(/[⁨⁩]/g, "");
const RELEASE = "http://127.0.0.1:4174/";

const BUILDS = [
  { type: "evaluation", url: "/" },
  { type: "release", url: RELEASE },
] as const;

/**
 * Text as written, without Fluent's isolation marks and with whitespace collapsed. It is the
 * DOM text, not innerText: the banner title is upper-cased by CSS, and for a release build
 * text that is merely hidden must not be there either.
 */
function plain(value: string | null) {
  return strip(value ?? "")
    .replace(/\s+/g, " ")
    .trim();
}

async function shownText(page: Page) {
  return plain(await page.locator("body").textContent());
}

async function expectBuildOnScreen(page: Page, evaluation: boolean) {
  const text = await shownText(page);
  const title = plain(en("frame.banner.title"));
  if (evaluation) {
    await expect(page.locator(".evaluation-banner")).toBeVisible();
    expect(text).toContain(title);
  } else {
    await expect(page.locator(".evaluation-banner")).toHaveCount(0);
    expect(text).not.toContain(title);
    expect(text).not.toContain(plain(en("frame.banner.body")));
  }
}

for (const build of BUILDS) {
  const evaluation = build.type === "evaluation";

  test(`the set-up screens of a ${build.type} build`, async ({
    page,
  }, info) => {
    await fakeVaultWith(page, { start: "absent", buildType: build.type });
    await page.goto(build.url);
    await expect(
      page.getByRole("heading", { level: 1, name: en("comfort.title") }),
    ).toBeVisible();
    await expectBuildOnScreen(page, evaluation);
    await page
      .getByRole("button", { name: en("comfort.continue"), exact: true })
      .click();
    await expect(
      page.getByRole("heading", { level: 1, name: en("create.title") }),
    ).toBeVisible();
    await expectBuildOnScreen(page, evaluation);
    await expectNoAxeViolations(page, `${build.type} build set-up`);
    await page.screenshot({
      path: info.outputPath(`${build.type}-setup.png`),
    });
  });

  test(`the unlock screen of a ${build.type} build`, async ({ page }, info) => {
    await fakeVaultWith(page, { start: "locked", buildType: build.type });
    await page.goto(build.url);
    await expect(
      page.getByRole("heading", { name: en("unlock.title") }),
    ).toBeVisible();
    await expectBuildOnScreen(page, evaluation);
    await expectNoAxeViolations(page, `${build.type} build unlock`);
    await page.screenshot({
      path: info.outputPath(`${build.type}-unlock.png`),
    });
  });

  test(`the library and the notices page of a ${build.type} build`, async ({
    page,
  }, info) => {
    await fakeVaultWith(page, { start: "unlocked", buildType: build.type });
    await page.goto(build.url);
    await expect(myRecords(page)).toBeVisible();
    await expectBuildOnScreen(page, evaluation);
    const deviceLine = plain(
      en("interface.VaultLibrary.filesAndRecordDetailsAreEncryptedAnd"),
    );
    if (evaluation) {
      await expect(page.locator(".library-device-note")).toHaveCount(0);
      expect(
        plain(await page.locator(".evaluation-banner").textContent()),
      ).toContain(deviceLine);
    } else {
      const line = page.locator(".library-device-note");
      await expect(line).toBeVisible();
      expect(plain(await line.textContent())).toBe(deviceLine);
    }
    await expectNoAxeViolations(page, `${build.type} build library`);
    await page.screenshot({
      path: info.outputPath(`${build.type}-library.png`),
    });

    await page
      .getByRole("button", { name: en("sidebar.preferences"), exact: true })
      .first()
      .click();
    await page
      .getByRole("button", { name: en("notices.open"), exact: true })
      .click();
    await expect(
      page.getByRole("heading", { name: en("notices.title"), level: 1 }),
    ).toBeVisible();
    await expect(page.locator(".notice-build-type")).toHaveText(
      strip(
        en(
          evaluation
            ? "interface.SecuritySettings.evaluationBuild"
            : "interface.SecuritySettings.releaseBuild",
        ),
      ),
    );
  });
}

test("a release web build over an app built for evaluation keeps the banner", async ({
  page,
}) => {
  await fakeVaultWith(page, { start: "locked", buildType: "evaluation" });
  await page.goto(RELEASE);
  await expect(
    page.getByRole("heading", { name: en("unlock.title") }),
  ).toBeVisible();
  await expectBuildOnScreen(page, true);
});
