import {
  expect,
  test,
  type Browser,
  type Page,
  type TestInfo,
} from "@playwright/test";
import { translate } from "./support/fluent";
import { fakeVaultWith } from "./support/vaultFake";

const en = (
  key: Parameters<typeof translate>[1],
  params?: Parameters<typeof translate>[2],
) => translate("en", key, params);

// Long text in the library (#732, #734), with a large FAKE vault: 400 documents, a person and a
// folder named by one unbroken 60-letter word, others with spaces, and enough folders to fill the
// sidebar. Each check runs at desktop, App zoom 200%, the reader's 200% text, and 390 px with and
// without 200% text. Each screen is photographed before it is checked, so a run on the code before
// the fix shows what was wrong.
//
// - #734: every row of the sidebar keeps its whole name inside it, and no row runs into the next.
// - #732: the search box's hint can be read whole, in a person's records and in Shared with me,
//   and Details' "Move to" shows its whole value.

const UNBROKEN_PERSON = `FAKE${"Unbrokenname".repeat(5)}`;
const SPACED_PERSON =
  "FAKE Maria Josefina de los Santos Villanueva Hernandez Ortega";
const UNBROKEN_FOLDER = `FAKE${"Folderwithoutspaces".repeat(3)}`;
const SPACED_FOLDER =
  "FAKE Results from the hospital laboratory and imaging department";
const SHARED_DOCUMENT = "FAKE Shared letter.pdf";
const SHORT_FOLDERS = Array.from(
  { length: 12 },
  (_, index) => `FAKE Folder ${String(index + 1).padStart(2, "0")}`,
);

interface Mode {
  name: string;
  viewport: { width: number; height: number };
  scale: number;
  mobile: boolean;
  /** The reader's default text at 200% (32px), as a browser or phone setting gives it. */
  readerText200: boolean;
}

// App zoom zooms the whole webview: at 200% the page lays out in half the CSS width, drawn with
// twice the pixels (as large-text-accessibility.spec.ts does it).
const MODES: Mode[] = [
  {
    name: "desktop",
    viewport: { width: 1280, height: 800 },
    scale: 1,
    mobile: false,
    readerText200: false,
  },
  {
    name: "desktop-app-zoom-200",
    viewport: { width: 640, height: 400 },
    scale: 2,
    mobile: false,
    readerText200: false,
  },
  {
    name: "desktop-text-200",
    viewport: { width: 1280, height: 800 },
    scale: 1,
    mobile: false,
    readerText200: true,
  },
  {
    name: "phone-390",
    viewport: { width: 390, height: 844 },
    scale: 3,
    mobile: true,
    readerText200: false,
  },
  {
    name: "phone-390-text-200",
    viewport: { width: 390, height: 844 },
    scale: 3,
    mobile: true,
    readerText200: true,
  },
];

async function openIn(browser: Browser, info: TestInfo, mode: Mode) {
  // Each mode makes its own window, so the desktop project runs them all, once.
  test.skip(
    info.project.name !== "desktop",
    "the modes set their own window sizes",
  );
  const context = await browser.newContext({
    baseURL: info.project.use.baseURL,
    viewport: mode.viewport,
    deviceScaleFactor: mode.scale,
    isMobile: mode.mobile,
    hasTouch: mode.mobile,
  });
  const page = await context.newPage();
  if (mode.readerText200) {
    const cdp = await context.newCDPSession(page);
    await cdp.send("Page.setFontSizes", { fontSizes: { standard: 32 } });
  }
  await fakeVaultWith(page, {
    start: "unlocked",
    manyDocuments: 400,
    received: [SHARED_DOCUMENT],
    people: [{ displayName: UNBROKEN_PERSON }, { displayName: SPACED_PERSON }],
    extraFolders: [UNBROKEN_FOLDER, SPACED_FOLDER, ...SHORT_FOLDERS],
  });
  await page.goto("/");
  await expect(
    page.getByRole("heading", { level: 1, name: "FAKE Patient" }),
  ).toBeVisible();
  return page;
}

/** Rows of the sidebar whose text leaves them, or that run into the row after them. */
function sidebarProblems(page: Page): Promise<string[]> {
  return page.evaluate(() => {
    const found: string[] = [];
    const rows = [
      ...document.querySelectorAll<HTMLElement>(".sidebar .side-nav > *"),
    ].filter((row) => row.getClientRects().length > 0);
    const name = (row: HTMLElement) =>
      (row.textContent ?? "").trim().slice(0, 30);
    rows.forEach((row, index) => {
      const box = row.getBoundingClientRect();
      for (const part of row.querySelectorAll<HTMLElement>("*")) {
        const inner = part.getBoundingClientRect();
        if (inner.width === 0 && inner.height === 0) continue;
        if (inner.bottom > box.bottom + 1 || inner.right > box.right + 1)
          found.push(`"${name(row)}": its text runs out of the row`);
      }
      const next = rows[index + 1];
      if (next && next.getBoundingClientRect().top < box.bottom - 1)
        found.push(`"${name(row)}" runs into "${name(next)}"`);
    });
    return [...new Set(found)];
  });
}

/** The search box's hint: whole as the box's placeholder, or whole as words beside it. */
function searchHintProblems(page: Page): Promise<string[]> {
  return page.evaluate(() => {
    const label = [
      ...document.querySelectorAll<HTMLLabelElement>("label.search"),
    ].find((element) => element.getClientRects().length > 0);
    if (!label) return ["no search box is shown"];
    const input = label.querySelector("input")!;
    const style = getComputedStyle(input);
    if (input.placeholder) {
      const context = document.createElement("canvas").getContext("2d")!;
      context.font = style.font;
      const wanted = context.measureText(input.placeholder).width;
      const room =
        input.clientWidth -
        parseFloat(style.paddingLeft) -
        parseFloat(style.paddingRight);
      return wanted <= room + 1
        ? []
        : [
            `the hint "${input.placeholder}" needs ${Math.ceil(wanted)}px and has ${Math.floor(room)}px`,
          ];
    }
    const words = [...label.querySelectorAll<HTMLElement>("span")].find(
      (span) =>
        span.getClientRects().length > 0 &&
        (span.textContent ?? "").trim() !== "" &&
        getComputedStyle(span).position !== "absolute",
    );
    if (!words) return ["the box has no placeholder and no words beside it"];
    const box = label.getBoundingClientRect();
    const shown = words.getBoundingClientRect();
    return words.scrollWidth > words.clientWidth + 1 ||
      shown.right > box.right + 1 ||
      shown.bottom > box.bottom + 1
      ? [`the words "${words.textContent}" are cut off`]
      : [];
  });
}

/**
 * Details' Move to: whether its select has room for the value it shows. With `orWholeRow`, a
 * value too long for the whole row also passes once the select has the whole row: a select
 * cannot wrap its value, and its list shows each place whole when it is opened.
 */
function moveToProblems(page: Page, orWholeRow = false): Promise<string[]> {
  return page.evaluate((orWholeRow) => {
    const select = document.querySelector<HTMLSelectElement>(
      ".native-dialog-move select",
    );
    if (!select) return ["Details has no Move to"];
    const row = select.closest<HTMLElement>(".native-dialog-move")!;
    const rowStyle = getComputedStyle(row);
    const wholeRow =
      select.getBoundingClientRect().width >=
      row.clientWidth -
        parseFloat(rowStyle.paddingLeft) -
        parseFloat(rowStyle.paddingRight) -
        1;
    const value = select.selectedOptions[0]?.textContent?.trim() ?? "";
    const style = getComputedStyle(select);
    const context = document.createElement("canvas").getContext("2d")!;
    context.font = style.font;
    const wanted = context.measureText(value).width;
    // The drop-down arrow sits inside the box: a font size's width is kept for it.
    const room =
      select.clientWidth -
      parseFloat(style.paddingLeft) -
      parseFloat(style.paddingRight) -
      parseFloat(style.fontSize);
    return wanted <= room || (orWholeRow && wholeRow)
      ? []
      : [
          `Move to shows "${value}" in ${Math.floor(room)}px; it needs ${Math.ceil(wanted)}px` +
            (wholeRow ? "" : ", and the select does not have the whole row"),
        ];
  }, orWholeRow);
}

async function openDetailsOf(page: Page, document: string) {
  const name = page.getByRole("button", { name: document, exact: true });
  await name.scrollIntoViewIfNeeded();
  await name.click();
  const dialog = page.getByRole("dialog", { name: document, exact: true });
  await expect(dialog).toBeVisible();
  return dialog;
}

/** How far the page can be scrolled sideways, in CSS px: 0 when nothing runs off its right edge. */
function sidewaysScroll(page: Page): Promise<number> {
  return page.evaluate(() =>
    Math.max(0, document.documentElement.scrollWidth - window.innerWidth),
  );
}

async function openShared(page: Page) {
  // The sidebar on a desktop, the row of places above the head on a phone.
  await page
    .getByRole("button", {
      name: en("interface.LibrarySidebar.sharedWithMe"),
    })
    .filter({ visible: true })
    .first()
    .click();
  await expect(
    page.getByRole("heading", {
      level: 1,
      name: en("interface.LibrarySidebar.sharedWithMe"),
    }),
  ).toBeVisible();
}

for (const mode of MODES) {
  test.describe(mode.name, () => {
    if (!mode.mobile)
      test(`#734: long names stay inside their sidebar rows (${mode.name})`, async ({
        browser,
      }, info) => {
        const page = await openIn(browser, info, mode);
        try {
          await page.screenshot({
            path: info.outputPath(`${mode.name}-sidebar.png`),
          });
          expect(await sidebarProblems(page)).toEqual([]);
        } finally {
          await page.context().close();
        }
      });

    test(`#732: the search hint can be read whole (${mode.name})`, async ({
      browser,
    }, info) => {
      const page = await openIn(browser, info, mode);
      try {
        const search = page.locator("label.search").filter({ visible: true });
        await search.scrollIntoViewIfNeeded();
        await page.screenshot({
          path: info.outputPath(`${mode.name}-search-person.png`),
        });
        const person = await searchHintProblems(page);
        const personSideways = await sidewaysScroll(page);
        await openShared(page);
        await search.scrollIntoViewIfNeeded();
        await page.screenshot({
          path: info.outputPath(`${mode.name}-search-shared.png`),
        });
        const shared = await searchHintProblems(page);
        expect({
          person,
          shared,
          personSideways,
          sharedSideways: await sidewaysScroll(page),
        }).toEqual({
          person: [],
          shared: [],
          personSideways: 0,
          sharedSideways: 0,
        });
      } finally {
        await page.context().close();
      }
    });

    test(`#732: Details' Move to shows its whole value (${mode.name})`, async ({
      browser,
    }, info) => {
      const page = await openIn(browser, info, mode);
      try {
        // A longer place ("<person>'s records", where the library opens): whole where the row
        // allows, and the whole row where it does not.
        let dialog = await openDetailsOf(page, "FAKE Letter.pdf");
        await dialog.locator(".native-dialog-move").scrollIntoViewIfNeeded();
        await page.screenshot({
          path: info.outputPath(`${mode.name}-details-move.png`),
        });
        const person = await moveToProblems(page, true);
        await page.keyboard.press("Escape");
        await expect(dialog).toBeHidden();
        // The issue's own case: a document in Shared with me shows "Shared with me" whole.
        await openShared(page);
        dialog = await openDetailsOf(page, SHARED_DOCUMENT);
        await dialog.locator(".native-dialog-move").scrollIntoViewIfNeeded();
        await page.screenshot({
          path: info.outputPath(`${mode.name}-details-move-shared.png`),
        });
        const shared = await moveToProblems(page);
        expect({
          person,
          shared,
          sideways: await sidewaysScroll(page),
        }).toEqual({
          person: [],
          shared: [],
          sideways: 0,
        });
      } finally {
        await page.context().close();
      }
    });
  });
}

// The search row is left out while Preferences is open, and comes back as a new box. App zoom is
// changed there: the search box is first drawn at 100%, then App zoom 200% narrows the window to
// 640 CSS px while Preferences is open, and on the way back the new box must be measured, so the
// hint goes above it rather than being cut off.
test("#732: the search hint is measured again after Preferences and back", async ({
  browser,
}, info) => {
  const page = await openIn(browser, info, MODES[0]);
  try {
    const search = page.locator("label.search").filter({ visible: true });
    await expect(search).toHaveCount(1);
    expect(await searchHintProblems(page)).toEqual([]);
    await page
      .getByRole("button", { name: en("sidebar.preferences"), exact: true })
      .click();
    await expect(page.locator("label.search")).toHaveCount(0);
    await page.setViewportSize({ width: 640, height: 400 });
    // At this width the sidebar gives way to the section tabs; Records goes back to the person.
    await page
      .getByRole("navigation", { name: en("interface.VaultLibrary.section") })
      .getByRole("button", { name: /Records/ })
      .click();
    await expect(search).toHaveCount(1);
    await search.scrollIntoViewIfNeeded();
    await page.screenshot({ path: info.outputPath("round-trip-search.png") });
    // The box's size settles over a frame or two; the answer must come without another change.
    await expect.poll(() => searchHintProblems(page)).toEqual([]);
  } finally {
    await page.context().close();
  }
});

// A text-size change while the records are open (the system font scale on Android) can leave the
// search box's size as it was; the hint is measured again all the same.
test("#732: the search hint is measured again when the text size changes", async ({
  browser,
}, info) => {
  const phone = MODES.find((mode) => mode.name === "phone-390");
  if (!phone) throw new Error("no phone-390 mode");
  const page = await openIn(browser, info, phone);
  try {
    const search = page.locator("label.search").filter({ visible: true });
    await search.scrollIntoViewIfNeeded();
    expect(await searchHintProblems(page)).toEqual([]);
    const cdp = await page.context().newCDPSession(page);
    await cdp.send("Page.setFontSizes", { fontSizes: { standard: 32 } });
    await search.scrollIntoViewIfNeeded();
    await page.screenshot({
      path: info.outputPath("text-size-change-search.png"),
    });
    // The box's size settles over a frame or two; the answer must come without another change.
    await expect.poll(() => searchHintProblems(page)).toEqual([]);
  } finally {
    await page.context().close();
  }
});
