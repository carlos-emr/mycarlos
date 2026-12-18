import { expect, test, type Locator, type Page } from "@playwright/test";
import {
  expectOnlyFakedCommands,
  recordAnnouncements,
  walk,
} from "./support/a11y";
import {
  AI_COMMANDS,
  FAKE_MODEL,
  fakeAiWith,
  holdAi,
  refuseAi,
  type FakeAiSetup,
} from "./support/aiFake";
import { translate } from "./support/fluent";
import {
  FAKE_PAGE_COUNT,
  fakeVaultWith,
  myRecords,
  openDetails,
} from "./support/vaultFake";

// Keyboard only (#70), the AI helper. ai-helper-accessibility.spec.ts reads each state's names
// and runs axe over it, and walks the reader once it holds a summary; this walks the rest with
// Tab: the AI helper page with no model, while one downloads, with one, and with a damaged one,
// and the question before removing it; and in the reader, the notice before a first run, a run
// that failed, and a reader with no model to use. Each walk: Tab reaches every control in page
// order, shows its focus, is not hidden, and Tab and Shift+Tab go all the way round, inside the
// dialog when one is open (walk() in support/a11y.ts). The native side is faked. English only.

const en = (
  key: Parameters<typeof translate>[1],
  params?: Parameters<typeof translate>[2],
) => translate("en", key, params);

const LETTER = "FAKE Letter.pdf";
const INSTALLED: FakeAiSetup["model"] = {
  state: "installed",
  model: FAKE_MODEL,
};

test.beforeEach(({}, testInfo) => {
  test.skip(
    testInfo.project.name === "phone",
    "the AI helper runs on computers only",
  );
});

async function openLibrary(page: Page, setup: FakeAiSetup = {}) {
  await recordAnnouncements(page);
  await fakeVaultWith(page, { start: "unlocked" });
  await fakeAiWith(page, setup);
  await page.goto("/");
  await expect(myRecords(page)).toBeVisible();
}

/** Presses Enter on a control, as a keyboard user does. */
async function press(control: Locator) {
  await control.focus();
  await expect(control).toBeFocused();
  await control.page().keyboard.press("Enter");
}

async function openAiSettings(page: Page) {
  await press(
    page
      .getByRole("button", { name: en("ai.preferences.title"), exact: true })
      .locator("visible=true")
      .first(),
  );
  await expect(
    page.getByRole("heading", { name: en("ai.preferences.title"), level: 1 }),
  ).toBeVisible();
}

async function openReader(page: Page) {
  const details = await openDetails(page, LETTER);
  await press(
    details.getByRole("button", {
      name: en("interface.RecordDetails.read"),
      exact: true,
    }),
  );
  // The details share the document's name: the reader is the dialog that shows a page.
  const reader = page
    .getByRole("dialog", { name: LETTER, exact: true })
    .filter({
      has: page.getByRole("img", {
        name: en("interface.reader.where", { page: 1, total: FAKE_PAGE_COUNT }),
        exact: true,
      }),
    });
  await expect(reader).toBeVisible();
  return reader;
}

/** Walks one dialog, whichever dialogs are on the page: walk() takes a CSS scope. */
async function walkDialog(page: Page, dialog: Locator, where: string) {
  await dialog.evaluate((element) =>
    element.setAttribute("data-walk-here", ""),
  );
  await walk(page, where, "[data-walk-here]");
  await dialog.evaluate((element) => element.removeAttribute("data-walk-here"));
}

const summary = (reader: Locator) =>
  reader.getByRole("button", { name: en("ai.summary.button"), exact: true });

test("the AI helper page, in each state of its model, works from the keyboard alone", async ({
  page,
}) => {
  test.slow();
  await openLibrary(page);
  await openAiSettings(page);
  const download = page.getByRole("button", {
    name: new RegExp(`^${en("ai.models.download")} `),
  });
  await expect(download.first()).toBeVisible();
  await walk(page, "the AI helper page, no model");

  // While a download runs, its Cancel is a stop too.
  await holdAi(page, AI_COMMANDS.download);
  await press(download.first());
  await expect(
    page.getByRole("button", { name: en("common.cancel"), exact: true }),
  ).toBeVisible();
  await walk(page, "the AI helper page, downloading");
  await expectOnlyFakedCommands(page);
});

test("the AI helper page with a model, and the question before removing it, work from the keyboard alone", async ({
  page,
}) => {
  await openLibrary(page, { model: INSTALLED });
  await openAiSettings(page);
  const remove = page.getByRole("button", {
    name: new RegExp(`^${en("ai.models.remove")} `),
  });
  await expect(remove).toBeVisible();
  await walk(page, "the AI helper page, a model added");

  await press(remove);
  const question = page.getByRole("alertdialog");
  await expect(question).toBeVisible();
  await walk(page, "Remove the model?", "[role=alertdialog]");
  await page.keyboard.press("Escape");
  await expect(question).toBeHidden();
  await expect(remove).toBeFocused();
  await expectOnlyFakedCommands(page);
});

test("the AI helper page with a damaged model works from the keyboard alone", async ({
  page,
}) => {
  await openLibrary(page, { model: { state: "damaged" } });
  await openAiSettings(page);
  await walk(page, "the AI helper page, a damaged model");
  await expectOnlyFakedCommands(page);
});

test("in the reader, the notice, a failed run and no model to use work from the keyboard alone", async ({
  page,
}) => {
  test.slow();
  await openLibrary(page, { model: INSTALLED });
  await refuseAi(page, AI_COMMANDS.summarize, "aiFailed");
  let reader = await openReader(page);
  await press(summary(reader));
  // The notice before a first run sits over the reader: Tab stays inside it.
  const notice = page.getByRole("dialog", {
    name: en("aiHelper.notice.title"),
    exact: true,
  });
  const go = notice.getByRole("button", {
    name: en("interface.AiHelperNotice.continue"),
    exact: true,
  });
  await expect(go).toBeFocused();
  await walk(page, "the notice over the reader", ".native-ai-notice");
  await press(go);
  await expect(notice).toBeHidden();
  await expect(reader.getByRole("alert")).toBeVisible();
  await walkDialog(page, reader, "the reader, the run failed");
  await press(
    reader.getByRole("button", { name: en("reader.close"), exact: true }),
  );
  await expect(reader).toBeHidden();

  // A model file that failed its check reads as none: the panel offers Preferences.
  await refuseAi(page, AI_COMMANDS.summarize, "aiDamaged");
  reader = await openReader(page);
  await press(summary(reader));
  await expect(
    reader.getByRole("button", {
      name: en("ai.notInstalled.openPreferences"),
      exact: true,
    }),
  ).toBeVisible();
  await walkDialog(page, reader, "the reader, no model to use");
  await expectOnlyFakedCommands(page);
});
