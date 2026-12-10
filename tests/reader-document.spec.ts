import { expect, test, type Page } from "@playwright/test";
import { expectOnlyFakedCommands } from "./support/a11y";
import { messagePattern, translate } from "./support/fluent";
import {
  FAKE_IDS,
  FAKE_DOCUMENT_PASSWORD,
  FAKE_PAGE_COUNT,
  fakeCalls,
  fakeCommands,
  fakePageText,
  fakeViewDraws,
  fakeVaultWith,
  lockedOriginalName,
  openDetails,
  scriptFake,
} from "./support/vaultFake";

// Reading a document in myCarlos (#48), what the app is opened for most: Read
// in a document's details, page by page, zoom, the page's text, and Close; a
// document locked with its own password (#54), in the reader and with
// Unlock; and the reader closing when the vault locks. The native side is
// faked (support/vaultFake.ts): Rust tests cover drawing pages in the PDF
// helper, and this covers what the screens ask it for and show. The password
// retry also runs at the phone viewport. It uses the synthetic desktop bridge;
// it does not establish native PDF-helper support on mobile devices.

const en = (
  key: Parameters<typeof translate>[1],
  params?: Parameters<typeof translate>[2],
) => translate("en", key, params);

test.beforeEach(({}, testInfo) => {
  test.skip(
    testInfo.project.name === "phone" &&
      !testInfo.tags.includes("@password-retry"),
    "the other reader flows run on desktop; the password retry also checks the phone viewport",
  );
});

const LETTER = "FAKE Letter.pdf";
const LOCKED = "FAKE Locked.pdf";
const WRONG_PASSWORD = "FAKE wrong document password";

/** The reader's parts, for the document `name`. */
function readerOf(page: Page, name: string) {
  const reader = page.getByRole("dialog", { name, exact: true });
  return {
    reader,
    button: (key: Parameters<typeof translate>[1]) =>
      reader.getByRole("button", { name: en(key), exact: true }),
    picture: (n: number) =>
      reader.getByRole("img", {
        name: en("interface.reader.where", {
          page: n,
          total: FAKE_PAGE_COUNT,
        }),
        exact: true,
      }),
    /** The one column of pages, which scrolls. */
    pages: reader.getByRole("region", {
      name: en("reader.pages"),
      exact: true,
    }),
    pageBox: reader.getByRole("textbox", {
      name: en("reader.pageBox"),
      exact: true,
    }),
    where: (n: number) =>
      en("interface.reader.where", { page: n, total: FAKE_PAGE_COUNT }),
    /** The size as the reader says it ("125%"): its spoken line, there at every width (on a
     * narrow window the zoom buttons are in More). */
    zoom: (percent: number) =>
      reader
        .locator(".native-reader-zoom-said")
        .filter({ hasText: en("interface.reader.zoom", { percent }) }),
    /** The Fit width button on a wide window's bar, named after the size it shows. */
    fitButton: (percent: number) =>
      reader.getByRole("button", {
        name: en("reader.fit", { percent }),
        exact: true,
      }),
  };
}

/** As when the window is minimized: the page is hidden, and myCarlos locks. */
async function minimize(page: Page) {
  await page.evaluate(() => {
    Object.defineProperty(document, "visibilityState", {
      configurable: true,
      get: () => "hidden",
    });
    Object.defineProperty(document, "hidden", {
      configurable: true,
      get: () => true,
    });
    document.dispatchEvent(new Event("visibilitychange"));
  });
}

test("reads a document page by page, with zoom and the page's text, and Close goes back to it", async ({
  page,
}, testInfo) => {
  await fakeVaultWith(page, { start: "unlocked" });
  await page.goto("/");
  const details = await openDetails(page, LETTER);
  await details
    .getByRole("button", {
      name: en("interface.RecordDetails.read"),
      exact: true,
    })
    .click();

  // Page 1, drawn by the native side for the reader's width.
  const { reader, button, picture, pages, pageBox, where, zoom, fitButton } =
    readerOf(page, LETTER);
  await expect(picture(1)).toBeVisible();
  await expect(pages).toBeVisible();
  await expect(reader.getByRole("status")).toHaveText(where(1));
  await expect(pageBox).toHaveValue("1");
  await expect(zoom(100)).toBeVisible();
  const first = (await fakeCalls(page, "vault_view_page"))[0];
  expect(first).toEqual({
    request: {
      recordId: FAKE_IDS.letter,
      page: 0,
      width: expect.any(Number),
      password: null,
    },
  });
  expect(Number(first.request?.width)).toBeGreaterThan(0);

  // Page 2, by its number in the page box: the pages scroll to it, and "Text on this page" is
  // its text.
  await pageBox.fill("2");
  await pageBox.press("Enter");
  await expect(picture(2)).toBeInViewport({ ratio: 0.5 });
  await expect(reader.getByRole("status")).toHaveText(where(2));
  expect(await fakeCalls(page, "vault_view_page")).toContainEqual({
    request: {
      recordId: FAKE_IDS.letter,
      page: 1,
      width: expect.any(Number),
      password: null,
    },
  });
  await reader
    .getByText(en("interface.DocumentReader.textOnThisPage"), { exact: true })
    .click();
  await expect(
    reader.getByText(fakePageText(LETTER, 2), { exact: true }),
  ).toBeVisible();
  await expect(
    reader.getByText(fakePageText(LETTER, 1), { exact: true }),
  ).toHaveCount(0);

  // Zoom in draws the page in view again, wider by the zoom step, in picture pixels
  // (CSS pixels times the screen's pixel ratio); Fit width goes back to the drawn page.
  const ratio = await page.evaluate(() => window.devicePixelRatio);
  const fitted = Number(
    (await fakeCalls(page, "vault_view_page"))
      .filter((call) => call.request?.page === 1)
      .at(-1)?.request?.width,
  );
  await button("reader.zoomIn").click();
  await expect(zoom(125)).toBeVisible();
  await expect
    .poll(async () => await fakeCalls(page, "vault_view_page"))
    .toContainEqual({
      request: {
        recordId: FAKE_IDS.letter,
        page: 1,
        width: Math.round(Math.round((fitted / ratio) * 1.25) * ratio),
        password: null,
      },
    });
  await expect(picture(2)).toBeInViewport();
  await fitButton(125).click();
  await expect(zoom(100)).toBeVisible();
  await expect(fitButton(100)).toBeDisabled();
  // The rendered page, not just the zoom label: the picture fills its sheet, and the
  // pages have no horizontal scrollbar.
  const fills = (image: HTMLElement) => {
    const sheet = image.closest(".native-reader-sheet")!;
    return Math.abs(
      image.getBoundingClientRect().width - sheet.getBoundingClientRect().width,
    );
  };
  await expect
    .poll(async () => picture(2).evaluate(fills))
    .toBeLessThanOrEqual(1);
  expect(await pages.evaluate((area) => area.clientWidth)).toBeGreaterThan(200);
  expect(
    await pages.evaluate((area) => area.scrollWidth <= area.clientWidth),
  ).toBe(true);

  // Resizing the same open page refits it without changing the page or zoom.
  // Returning to its original width reuses the already drawn fitted page.
  const originalViewport = page.viewportSize()!;
  const originalWidth = await picture(2).evaluate(
    (image) => image.getBoundingClientRect().width,
  );
  const drawsBeforeResize = (await fakeCalls(page, "vault_view_page")).length;
  try {
    await page.setViewportSize({ width: 700, height: originalViewport.height });
    await expect
      .poll(async () =>
        picture(2).evaluate((image) => image.getBoundingClientRect().width),
      )
      .toBeLessThan(originalWidth);
    await expect(picture(2)).toBeVisible();
    await expect(reader.getByRole("status")).toHaveText(where(2));
    await expect(zoom(100)).toBeVisible();
    await expect(
      reader.getByText(fakePageText(LETTER, 2), { exact: true }),
    ).toBeVisible();
    await expect
      .poll(async () => picture(2).evaluate(fills))
      .toBeLessThanOrEqual(1);
    expect(
      await pages.evaluate((area) => area.scrollWidth <= area.clientWidth),
    ).toBe(true);
    const narrowWidth = await picture(2).evaluate(
      (image) => image.getBoundingClientRect().width,
    );
    // The page in view is drawn again for the new width (and the pages near it, one at a time).
    // The widths page 2 was asked for, in order: a failure then says which width was drawn again
    // (it was 720, the first width, before the cache kept the page in view's pictures longest).
    const page2Draws = async () =>
      (await fakeCalls(page, "vault_view_page"))
        .filter((call) => call.request?.page === 1)
        .map((call) => call.request?.width);
    await expect
      .poll(async () => (await fakeCalls(page, "vault_view_page")).length)
      .toBeGreaterThan(drawsBeforeResize);
    const drawsAfterResize = (await fakeCalls(page, "vault_view_page")).length;
    const page2DrawsAfterResize = await page2Draws();
    await page.screenshot({
      path: testInfo.outputPath("reader-page2-narrow.png"),
    });

    await page.setViewportSize(originalViewport);
    await expect
      .poll(async () =>
        picture(2).evaluate((image) => image.getBoundingClientRect().width),
      )
      .toBe(originalWidth);
    await expect(picture(2)).toBeVisible();
    await expect(reader.getByRole("status")).toHaveText(where(2));
    await expect(zoom(100)).toBeVisible();
    await expect(
      reader.getByText(fakePageText(LETTER, 2), { exact: true }),
    ).toBeVisible();
    // Page 2 at its first width was kept: it is not drawn again.
    expect(await page2Draws()).toEqual(page2DrawsAfterResize);
    await page.screenshot({
      path: testInfo.outputPath("reader-page2-restored.png"),
    });
    await testInfo.attach("reader-resize-geometry", {
      body: JSON.stringify({
        originalViewport,
        originalWidth,
        narrowWidth,
        drawsBeforeResize,
        drawsAfterResize,
        drawsAfterReturn: (await fakeCalls(page, "vault_view_page")).length,
      }),
      contentType: "application/json",
    });
  } finally {
    await page.setViewportSize(originalViewport);
  }

  await pageBox.fill("1");
  await pageBox.press("Enter");
  await expect(picture(1)).toBeInViewport({ ratio: 0.5 });
  await expect(reader.getByRole("status")).toHaveText(where(1));

  // Close: the reader is gone, a page still being drawn is stopped, and the
  // focus is back on the document it was opened from.
  await button("reader.close").click();
  await expect(reader).toBeHidden();
  await expect(
    page.getByRole("button", { name: LETTER, exact: true }),
  ).toBeFocused();
  expect(await fakeCommands(page)).toContain("vault_view_cancel");
  await expectOnlyFakedCommands(page);
});

test(
  "a document locked with its own password asks for it in the reader, says when it is wrong, and keeps it for the next pages",
  { tag: "@password-retry" },
  async ({ page }, testInfo) => {
    await fakeVaultWith(page, { start: "unlocked", lockedPdf: true });
    await page.goto("/");
    const details = await openDetails(page, LOCKED);
    await expect(
      details.getByText(
        en("interface.RecordDetails.lockedWithAPasswordUnlockAddsA"),
        { exact: true },
      ),
    ).toBeVisible();
    await details
      .getByRole("button", {
        name: en("interface.RecordDetails.read"),
        exact: true,
      })
      .click();

    const { reader, button, picture } = readerOf(page, LOCKED);
    const password = reader.getByLabel(
      en("interface.DocumentReader.documentPassword"),
      { exact: true },
    );
    await expect(
      reader.getByText(
        en("interface.DocumentReader.thisDocumentIsLockedWithItsOwn"),
        { exact: true },
      ),
    ).toBeVisible();
    await expect(password).toBeVisible();
    await expect(password).not.toHaveAttribute("aria-invalid", "true");
    await expect(reader.getByRole("img")).toHaveCount(0);
    const asked = await fakeCalls(page, "vault_view_page");
    expect(asked.length).toBeGreaterThan(0);
    for (const call of asked)
      expect(call).toEqual({
        request: {
          recordId: FAKE_IDS.locked,
          page: 0,
          width: expect.any(Number),
          password: null,
        },
      });

    // A wrong password: said, and the box is emptied for the next try.
    await password.fill(WRONG_PASSWORD);
    await page.keyboard.press("Enter");
    const wrong = en(
      "interface.DocumentReader.thatPasswordDidNotOpenTheDocument",
    );
    await expect(reader.getByRole("alert")).toHaveText(wrong);
    await expect(password).toHaveAttribute("aria-invalid", "true");
    await expect(password).toHaveValue("");
    await testInfo.attach("password-retry-focus", {
      body: JSON.stringify(
        await password.evaluate((field) => ({
          passwordFieldFocused: document.activeElement === field,
          activeTag: document.activeElement?.tagName,
          activeId: document.activeElement?.id,
        })),
      ),
      contentType: "application/json",
    });
    await expect(password).toBeFocused();
    await expect(password).toBeInViewport({ ratio: 1 });
    await expect(button("interface.DocumentReader.open")).toBeInViewport({
      ratio: 1,
    });
    await expect(button("reader.close")).toBeInViewport({ ratio: 1 });
    const retryGeometry = await reader.evaluate((dialog) => ({
      viewportWidth: window.innerWidth,
      pageWidth: document.documentElement.scrollWidth,
      readerWidth: dialog.clientWidth,
      readerScrollWidth: dialog.scrollWidth,
    }));
    expect(retryGeometry.pageWidth).toBeLessThanOrEqual(
      retryGeometry.viewportWidth,
    );
    expect(retryGeometry.readerScrollWidth).toBeLessThanOrEqual(
      retryGeometry.readerWidth,
    );
    await testInfo.attach("password-retry-geometry", {
      body: JSON.stringify(retryGeometry),
      contentType: "application/json",
    });
    await page.screenshot({
      path: testInfo.outputPath("reader-password-keyboard-retry.png"),
    });
    await expect(password).toHaveAccessibleDescription(
      messagePattern(
        "en",
        "interface.DocumentReader.thatPasswordDidNotOpenTheDocument",
      ),
    );
    await expect(reader.getByRole("img")).toHaveCount(0);
    expect(await fakeCalls(page, "vault_view_page")).toContainEqual({
      request: {
        recordId: FAKE_IDS.locked,
        page: 0,
        width: expect.any(Number),
        password: WRONG_PASSWORD,
      },
    });

    // The right one opens it; the next page, drawn as the one near it, is asked for with it too.
    await page.keyboard.insertText(FAKE_DOCUMENT_PASSWORD);
    await page.keyboard.press("Enter");
    await expect(picture(1)).toBeVisible();
    await expect(password).toHaveCount(0);
    await expect(reader.getByRole("alert")).toHaveCount(0);
    await expect(picture(2)).toBeAttached();
    expect(await fakeCalls(page, "vault_view_page")).toContainEqual({
      request: {
        recordId: FAKE_IDS.locked,
        page: 1,
        width: expect.any(Number),
        password: FAKE_DOCUMENT_PASSWORD,
      },
    });
    // No box on the page holds it.
    expect(
      await page
        .locator("input")
        .evaluateAll((inputs) =>
          inputs.map((input) => (input as HTMLInputElement).value),
        ),
    ).not.toContain(FAKE_DOCUMENT_PASSWORD);

    await button("reader.close").click();
    await expect(reader).toBeHidden();
    await expect(
      page.getByRole("button", { name: LOCKED, exact: true }),
    ).toBeFocused();
    expect(await fakeCommands(page)).toContain("vault_view_cancel");
    await expectOnlyFakedCommands(page);
  },
);

test("Unlock in a locked document's details adds a copy that opens without the password, and keeps the original", async ({
  page,
}) => {
  await fakeVaultWith(page, { start: "unlocked", lockedPdf: true });
  await page.goto("/");
  const details = await openDetails(page, LOCKED);
  await details
    .getByRole("button", {
      name: en("interface.RecordDetails.unlock"),
      exact: true,
    })
    .click();

  const dialog = page.getByRole("dialog", {
    name: `${en("unlock.submit")} ${LOCKED}`,
    exact: true,
  });
  const password = dialog.getByLabel(
    en("interface.DocumentReader.documentPassword"),
    { exact: true },
  );
  const unlock = dialog.getByRole("button", {
    name: en("unlock.submit"),
    exact: true,
  });
  await expect(password).toBeFocused();

  await password.fill(WRONG_PASSWORD);
  await unlock.click();
  await expect(dialog.getByRole("alert")).toHaveText(
    en("interface.DocumentReader.thatPasswordDidNotOpenTheDocument"),
  );
  await expect(password).toHaveValue("");
  await expect(password).toHaveAttribute("aria-invalid", "true");

  await password.fill(FAKE_DOCUMENT_PASSWORD);
  await unlock.click();
  await expect(dialog).toBeHidden();
  expect(await fakeCalls(page, "vault_unlock_pdf")).toEqual([
    { request: { recordId: FAKE_IDS.locked, password: WRONG_PASSWORD } },
    {
      request: { recordId: FAKE_IDS.locked, password: FAKE_DOCUMENT_PASSWORD },
    },
  ]);

  // The details now show the copy, which has the name and no lock; they say
  // what the original is called now.
  const original = lockedOriginalName(LOCKED);
  const copy = page.getByRole("dialog", { name: LOCKED, exact: true });
  await expect(copy.getByRole("status")).toHaveText(
    en("interface.notice.pdfUnlocked", { name: original }),
  );
  await expect(
    copy.getByRole("button", {
      name: en("interface.RecordDetails.unlock"),
      exact: true,
    }),
  ).toHaveCount(0);

  // The copy reads without a password.
  await copy
    .getByRole("button", {
      name: en("interface.RecordDetails.read"),
      exact: true,
    })
    .click();
  const { reader, picture } = readerOf(page, LOCKED);
  await expect(picture(1)).toBeVisible();
  // Page 1, and the pages near it after, all without a password.
  const copyCalls = (await fakeCalls(page, "vault_view_page")).filter(
    (call) => call.request?.recordId === FAKE_IDS.unlocked,
  );
  expect(copyCalls[0]).toEqual({
    request: {
      recordId: FAKE_IDS.unlocked,
      page: 0,
      width: expect.any(Number),
      password: null,
    },
  });
  expect(copyCalls.every((call) => call.request?.password === null)).toBe(true);
  await reader
    .getByRole("button", { name: en("reader.close"), exact: true })
    .click();
  await expect(reader).toBeHidden();

  // Both are in My records: the copy, and the original under its new name.
  await expect(
    page.getByRole("button", { name: LOCKED, exact: true }),
  ).toBeVisible();
  await expect(
    page.getByRole("button", { name: original, exact: true }),
  ).toBeVisible();
  await expectOnlyFakedCommands(page);
});

test("the reader closes, and stops the page being drawn, when the vault locks as myCarlos is minimized", async ({
  page,
}) => {
  await fakeVaultWith(page, { start: "unlocked" });
  await page.goto("/");
  const details = await openDetails(page, LETTER);
  // The PDF helper is still drawing page 1 when the lock comes (twice, in
  // case the reader asks again for a width that settled late).
  await scriptFake(page, "vault_view_page", { pending: true });
  await scriptFake(page, "vault_view_page", { pending: true });
  await details
    .getByRole("button", {
      name: en("interface.RecordDetails.read"),
      exact: true,
    })
    .click();
  const { reader } = readerOf(page, LETTER);
  await expect(reader.getByRole("status")).toHaveText(
    en("interface.reader.opening", { page: 1 }),
  );

  // The first page's draw is actually pending, not merely logged as asked for.
  await expect
    .poll(async () => (await fakeViewDraws(page)).pending)
    .toBeGreaterThan(0);
  const pendingBeforeLock = (await fakeViewDraws(page)).pending;

  await minimize(page);
  await expect(
    page.getByRole("heading", { name: en("unlock.title"), exact: true }),
  ).toBeVisible();
  await expect(page.getByRole("dialog")).toHaveCount(0);
  await expect(
    page.getByLabel(en("passphrase.label"), { exact: true }),
  ).toHaveAccessibleDescription(messagePattern("en", "notice.lockedHidden"));
  const commands = await fakeCommands(page);
  expect(commands).toContain("vault_lock");
  expect(commands.lastIndexOf("vault_view_cancel")).toBeGreaterThan(
    commands.indexOf("vault_view_page"),
  );
  // The native cancellation has settled the in-flight draw(s). A cancel
  // command that merely logs a call while leaving the promise pending fails.
  await expect.poll(async () => (await fakeViewDraws(page)).pending).toBe(0);
  expect((await fakeViewDraws(page)).cancelled).toBeGreaterThanOrEqual(
    pendingBeforeLock,
  );
  await expectOnlyFakedCommands(page);
});

test("a clinic reading aid opens under its notice before the original, and the original is always one tap away", async ({
  page,
}) => {
  await fakeVaultWith(page, { start: "unlocked", readingAid: true });
  await page.goto("/");
  const details = await openDetails(page, LETTER);
  // The aid is offered next to Read, and opening it draws nothing of the original.
  await details
    .getByRole("button", { name: en("readingAid.open"), exact: true })
    .click();
  const { reader, button, picture } = readerOf(page, LETTER);
  const notice = reader.getByRole("note");
  await expect(notice).toBeVisible();
  await expect(notice.getByText("FAKE notice heading")).toBeVisible();
  await expect(
    notice.getByText("FAKE second paragraph", { exact: false }),
  ).toBeVisible();
  await expect(reader.getByText("FAKE overview of the letter.")).toBeVisible();
  await expect(
    reader.getByText("FAKE point: a follow-up is planned."),
  ).toBeVisible();
  expect(await fakeCalls(page, "vault_view_page")).toEqual([]);
  // The notice itself carries the way to the original.
  const original = notice.getByRole("button", {
    name: en("readingAid.openOriginal"),
    exact: true,
  });
  await expect(original).toBeVisible();
  await original.click();
  await expect(picture(1)).toBeVisible();
  await expect(reader.getByRole("note")).toHaveCount(0);
  // Back to the aid from the original: the notice comes first again.
  await button("readingAid.open").click();
  await expect(reader.getByRole("note")).toBeVisible();
  await expect(
    reader.getByRole("note").getByText("FAKE notice heading"),
  ).toBeVisible();
  await reader
    .getByRole("button", { name: en("reader.close"), exact: true })
    .click();
  await expect(reader).toHaveCount(0);
});

test("Read still opens the original, with the aid one tap away; a document without an aid offers none", async ({
  page,
}) => {
  await fakeVaultWith(page, { start: "unlocked", readingAid: true });
  await page.goto("/");
  const details = await openDetails(page, LETTER);
  await details
    .getByRole("button", {
      name: en("interface.RecordDetails.read"),
      exact: true,
    })
    .click();
  const { reader, button, picture } = readerOf(page, LETTER);
  await expect(picture(1)).toBeVisible();
  await expect(reader.getByRole("note")).toHaveCount(0);
  await expect(button("readingAid.open")).toBeVisible();
  await reader
    .getByRole("button", { name: en("reader.close"), exact: true })
    .click();
});

test("a document without an aid offers no reading aid in its details", async ({
  page,
}) => {
  await fakeVaultWith(page, {
    start: "unlocked",
    readingAid: true,
    lockedPdf: true,
  });
  await page.goto("/");
  const other = await openDetails(page, LOCKED);
  await expect(
    other.getByRole("button", {
      name: en("interface.RecordDetails.read"),
      exact: true,
    }),
  ).toBeVisible();
  await expect(
    other.getByRole("button", { name: en("readingAid.open"), exact: true }),
  ).toHaveCount(0);
});
