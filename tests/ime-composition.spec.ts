import { expect, test, type CDPSession, type Page } from "@playwright/test";
import { expectOnlyFakedCommands } from "./support/a11y";
import { translate } from "./support/fluent";
import {
  FAKE_PASSPHRASE,
  fakeCalls,
  fakeVaultWith,
  myRecords,
} from "./support/vaultFake";

// Playtest gap (#194, the keyboard on a phone): text typed through an input method (a Japanese or
// Chinese keyboard, or a phone's suggestions) arrives as a composition: unfinished text first,
// then the text the patient chose. The search must end on the chosen text and count once the
// choice is made (full-width letters: a bug, see the test.fixme below); the unlock form must send nothing while
// the vault's name is still being composed, and then the name as chosen. A large FAKE library
// (300 documents) is open.
//
// Chromium's own input-method events (the DevTools protocol's Input.imeSetComposition and
// Input.insertText) stand in for a real keyboard: this shows what the page does with a composition,
// NOT what a particular phone keyboard sends.

const MANY = 300;

const en = (
  key: Parameters<typeof translate>[1],
  params?: Parameters<typeof translate>[2],
) => translate("en", key, params);

/** Starts or changes the unfinished text, as an input method does while the patient types. */
async function composing(cdp: CDPSession, text: string) {
  await cdp.send("Input.imeSetComposition", {
    text,
    selectionStart: text.length,
    selectionEnd: text.length,
  });
}

/** The patient chooses: the unfinished text is replaced by `text`, and the composition ends. */
async function choose(cdp: CDPSession, text: string) {
  await cdp.send("Input.insertText", { text });
}

/** Counts the page's composition events, so the test knows the input method really composed. */
async function countCompositions(page: Page) {
  await page.evaluate(() => {
    const seen = { start: 0, end: 0 };
    Reflect.set(window, "__compositions", seen);
    document.addEventListener("compositionstart", () => seen.start++, true);
    document.addEventListener("compositionend", () => seen.end++, true);
  });
}
const compositions = (page: Page) =>
  page.evaluate(
    () =>
      Reflect.get(window, "__compositions") as { start: number; end: number },
  );

const documentButton = (page: Page, name: string) =>
  page.getByRole("button", {
    name: new RegExp(`^${name.replace(/[.]/g, "\\.")}`),
  });

/** Types `chosen` into the search through an input method (unfinished text first, then the
 * choice), checks it finds FAKE Document 042.pdf alone and says one document, then gives up on a
 * second composition and checks the search is unchanged. */
async function searchThroughComposition(page: Page, chosen: string) {
  await fakeVaultWith(page, { start: "unlocked", manyDocuments: MANY });
  await page.goto("/");
  await expect(myRecords(page)).toBeVisible();
  await expect(documentButton(page, "FAKE Document 300.pdf")).toBeVisible();
  await countCompositions(page);
  const cdp = await page.context().newCDPSession(page);
  const search = page.getByRole("searchbox");
  await search.click();

  await composing(cdp, "ｆ");
  await composing(cdp, "ｆａｋｅ");
  await expect(search).toHaveValue("ｆａｋｅ");
  await choose(cdp, chosen);
  expect(await compositions(page)).toEqual({ start: 1, end: 1 });

  await expect(search).toHaveValue(chosen);
  await expect(documentButton(page, "FAKE Document 042.pdf")).toBeVisible();
  await expect(documentButton(page, "FAKE Document 041.pdf")).toHaveCount(0);
  await expect(documentButton(page, "FAKE Document 300.pdf")).toHaveCount(0);
  // The count is said for the chosen text: one document, not the unfinished text's 300.
  await expect(
    page.getByText(en("library.search.results", { folders: 0, documents: 1 }), {
      exact: true,
    }),
  ).toBeAttached();

  // A second composition the patient gives up on (the unfinished text is taken back): the search
  // is the chosen text again, with its one document.
  await composing(cdp, "ｘｙ");
  await composing(cdp, "");
  await expect(search).toHaveValue(chosen);
  await expect(documentButton(page, "FAKE Document 042.pdf")).toBeVisible();
  await expect(documentButton(page, "FAKE Document 300.pdf")).toHaveCount(0);
  await expectOnlyFakedCommands(page);
}

test("a search typed through an input method ends on the chosen text and counts once", async ({
  page,
}) => {
  // The unfinished text is full-width, as a Japanese keyboard shows it; the patient chooses the
  // plain letters it offers.
  await searchThroughComposition(page, "FAKE Document 042");
});

// A bug, listed in #763: search folds text with NFC only (searchKey in recordPresentation.ts), so
// full-width letters and an ideographic space, as a Chinese or Japanese keyboard types them, find
// nothing ("No matching records"), although the app ships in Simplified and Traditional Chinese.
// The "Shared with me" name check already reads them with NFKC. Unskip when search does too.
test.fixme(
  "a search chosen in full-width letters reads them as plain ones",
  async ({ page }) => {
    await searchThroughComposition(page, "ＦＡＫＥ　Ｄｏｃｕｍｅｎｔ　０４２");
  },
);

test("the unlock form sends nothing while the vault's name is being composed, then the name as chosen", async ({
  page,
}) => {
  await fakeVaultWith(page, { start: "locked", manyDocuments: MANY });
  await page.goto("/");
  await expect(
    page.getByRole("heading", { name: en("unlock.title") }),
  ).toBeVisible();
  await countCompositions(page);
  const cdp = await page.context().newCDPSession(page);
  // The passphrase first, so that a form sent too early would reach the vault, not stop at a
  // missing passphrase.
  await page
    .getByLabel(en("passphrase.label"), { exact: true })
    .fill(FAKE_PASSPHRASE);
  const name = page.getByLabel(en("unlock.vaultName"), { exact: true });
  await name.click();

  await composing(cdp, "ｍ");
  await composing(cdp, "ｍａｉ");
  await expect(name).toHaveValue("ｍａｉ");
  // The Enter that confirms a composition: as WebKit (the Mac's and iPhone's webview) gives it to
  // the page, key "Enter" with key code 229 while composing. It must not send the form.
  await cdp.send("Input.dispatchKeyEvent", {
    type: "rawKeyDown",
    key: "Enter",
    code: "Enter",
    windowsVirtualKeyCode: 229,
    nativeVirtualKeyCode: 229,
  });
  await cdp.send("Input.dispatchKeyEvent", {
    type: "keyUp",
    key: "Enter",
    code: "Enter",
    windowsVirtualKeyCode: 229,
    nativeVirtualKeyCode: 229,
  });
  // Let any submit it set off run before looking.
  await page.evaluate(
    () => new Promise((done) => requestAnimationFrame(() => setTimeout(done))),
  );
  // Nothing has been asked of the vault while the name is unfinished.
  expect(
    (await fakeCalls(page, "vault_unlock")).length +
      (await fakeCalls(page, "vault_unlock_named")).length,
  ).toBe(0);
  await choose(cdp, "Main");
  expect(await compositions(page)).toEqual({ start: 1, end: 1 });
  await expect(name).toHaveValue("Main");

  await page.getByRole("button", { name: en("unlock.submit") }).click();
  await expect(myRecords(page)).toBeVisible();
  await expect(documentButton(page, "FAKE Document 300.pdf")).toBeVisible();
  // One unlock, with the chosen name if the name is sent at all; never the unfinished text.
  const unlocks = [
    ...(await fakeCalls(page, "vault_unlock")),
    ...(await fakeCalls(page, "vault_unlock_named")),
  ];
  expect(unlocks).toHaveLength(1);
  expect(JSON.stringify(unlocks)).not.toContain("ｍａｉ");
  await expectOnlyFakedCommands(page);
});
