import { expect, test, type Locator, type Page } from "@playwright/test";
import {
  expectOnlyFakedCommands,
  screenReaderSmoke,
  walk,
} from "./support/a11y";
import { translate } from "./support/fluent";
import { FAKE_PAGE_COUNT, fakeVaultWith, myRecords } from "./support/vaultFake";

// Keyboard only (#70), the document details' actions that open a screen of their own and that
// no keyboard walk reaches yet: Read (the reader), Unlock… (a PDF locked with a password) and
// View photo. keyboard-walk.spec.ts walks the details themselves, Move and Save a copy, and
// keyboard-walk-dialogs.spec.ts walks Rename. Each action is opened with Enter from the details;
// its screen takes the focus, is walked (Tab reaches every control in order, shows its focus, is
// not hidden, and Tab and Shift+Tab go all the way round inside it: walk() in support/a11y.ts)
// and gets the screen-reader smoke check; Escape closes it and the details come back with the
// focus inside them; a second Escape gives the focus back to the document. Not here: Prepare
// text for an AI…, whose preview runs on a fake of its own (anonymize-preview.spec.ts). The
// native side is faked. English only.

const en = (
  key: Parameters<typeof translate>[1],
  params?: Parameters<typeof translate>[2],
) => translate("en", key, params);

const LETTER = "FAKE Letter.pdf";
const LOCKED = "FAKE Locked.pdf";
const PHOTO = "FAKE Rash photo.jpg";

test.beforeEach(({}, testInfo) => {
  test.skip(
    testInfo.project.name === "phone",
    "a phone has no keyboard Tab order to walk",
  );
});

/** The details of `name`, opened from the library with Enter. */
async function detailsByKeyboard(page: Page, name: string) {
  const opener = page.getByRole("button", { name, exact: true });
  await opener.focus();
  await page.keyboard.press("Enter");
  const details = page.getByRole("dialog", { name, exact: true }).filter({
    has: page.getByRole("button", {
      name: en("interface.RecordDetails.closeDocumentDetails"),
      exact: true,
    }),
  });
  await expect(details).toBeVisible();
  return { opener, details };
}

/** Walks one dialog, even with another one on the page: walk() takes a CSS scope. */
async function walkDialog(page: Page, dialog: Locator, where: string) {
  await dialog.evaluate((element) =>
    element.setAttribute("data-walk-here", ""),
  );
  await walk(page, where, "[data-walk-here]");
  await dialog.evaluate((element) => element.removeAttribute("data-walk-here"));
}

/**
 * Presses `action` in the details of `name` with Enter, checks and walks the screen it opens,
 * then Escape back to the details and Escape again back to the document. With `replaces`, the
 * screen takes the place of the details (Read does: the reader is opened in their stead), so
 * one Escape closes it and gives the focus back to the document itself.
 */
async function actionByKeyboard(
  page: Page,
  name: string,
  action: string,
  opened: (page: Page) => Locator,
  where: string,
  replaces = false,
) {
  const { opener, details } = await detailsByKeyboard(page, name);
  await details.getByRole("button", { name: action, exact: true }).focus();
  await page.keyboard.press("Enter");
  const screen = opened(page);
  await expect(screen).toBeVisible();
  await expect
    .poll(
      () =>
        screen.evaluate((element) => element.contains(document.activeElement)),
      { message: `${where}: the focus moves into it` },
    )
    .toBe(true);
  await walkDialog(page, screen, where);
  await screenReaderSmoke(page, where, screen);

  await page.keyboard.press("Escape");
  await expect(screen).toBeHidden();
  if (replaces) {
    await expect(details).toBeHidden();
    await expect(opener).toBeFocused();
    return;
  }
  await expect(details).toBeVisible();
  await expect
    .poll(
      () =>
        details.evaluate((element) => element.contains(document.activeElement)),
      { message: `${where}: the focus is back inside the details` },
    )
    .toBe(true);
  await page.keyboard.press("Escape");
  await expect(details).toBeHidden();
  await expect(opener).toBeFocused();
}

test("Read, from a document's details, works from the keyboard alone", async ({
  page,
}) => {
  await fakeVaultWith(page, { start: "unlocked" });
  await page.goto("/");
  await expect(myRecords(page)).toBeVisible();
  await actionByKeyboard(
    page,
    LETTER,
    en("interface.RecordDetails.read"),
    (page) =>
      page.getByRole("dialog", { name: LETTER, exact: true }).filter({
        has: page.getByRole("img", {
          name: en("interface.reader.where", {
            page: 1,
            total: FAKE_PAGE_COUNT,
          }),
          exact: true,
        }),
      }),
    "the reader",
    true,
  );
  await expectOnlyFakedCommands(page);
});

test("Unlock…, for a PDF locked with a password, works from the keyboard alone", async ({
  page,
}) => {
  await fakeVaultWith(page, { start: "unlocked", lockedPdf: true });
  await page.goto("/");
  await expect(myRecords(page)).toBeVisible();
  await actionByKeyboard(
    page,
    LOCKED,
    en("interface.RecordDetails.unlock"),
    (page) =>
      page.getByRole("dialog", {
        name: `${en("unlock.submit")} ${LOCKED}`,
        exact: true,
      }),
    "unlocking a PDF",
  );
  await expectOnlyFakedCommands(page);
});

test("View photo, from a photo's details, works from the keyboard alone", async ({
  page,
}) => {
  await fakeVaultWith(page, { start: "unlocked", photos: [PHOTO] });
  await page.goto("/");
  await expect(myRecords(page)).toBeVisible();
  await actionByKeyboard(
    page,
    PHOTO,
    en("interface.RecordDetails.viewPhoto"),
    (page) =>
      page.getByRole("dialog", { name: PHOTO, exact: true }).filter({
        has: page.getByRole("img", { name: en("photo.alt", { name: PHOTO }) }),
      }),
    "the photo viewer",
  );
  await expectOnlyFakedCommands(page);
});
