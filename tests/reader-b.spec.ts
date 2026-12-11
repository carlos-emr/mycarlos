import {
  expect,
  test,
  type Browser,
  type Locator,
  type Page,
  type TestInfo,
} from "@playwright/test";
import { translate } from "./support/fluent";
import { APPEARANCE_STORAGE_KEY } from "../src/appearance";
import type { Locale } from "../src/i18n/types";

// Reader B (#489): a thin dark toolbar (title and source; page box and zoom; Summary, Details,
// Save a copy and Close) over one continuous column of pages with a floating "Page n of N" pill.
// On a phone, Details and Save a copy are in a More menu and the buttons are 44px. This replaces
// D144's page bar at the reader's foot: there is no Previous or Next, the pages scroll.

const LOCALES: Locale[] = ["en", "es", "fr", "pl", "pt-BR", "zh-CN", "zh-TW"];

/** A vault with FAKE documents of five and one page, drawn here as letter-sized pictures. */
async function fakeReaderVault(page: Page, locale: Locale) {
  await page.addInitScript((locale) => {
    Object.defineProperty(navigator, "languages", { get: () => [locale] });
    const record = (id: string, displayName: string) => ({
      id,
      profileId: "p1",
      folderIds: [],
      displayName,
      sourceLabel: "Manual import — unverified",
      mediaType: "application/pdf",
      plaintextSize: 96256,
      importedAtMs: 1760000000000,
      available: true,
    });
    const snapshot = {
      capture: {
        epoch: "00000000-0000-4000-8000-000000000001",
        sequence: 1,
      },
      profiles: [
        { id: "p1", displayName: "FAKE Avery Example", createdAtMs: 1 },
      ],
      folders: [],
      records: [
        record("r5", "FAKE Clinic letter.pdf"),
        record("r1", "FAKE One-page note.pdf"),
      ],
      recovery: null,
      recoveryKeySetAtMs: 1,
    };
    const pageCounts: Record<string, number> = { r5: 5, r1: 1 };
    const draw = (number: number, asked: number) => {
      const width = Math.max(1, Math.min(asked, 1600));
      const canvas = document.createElement("canvas");
      canvas.width = width;
      canvas.height = Math.round((width * 11) / 8.5);
      const pen = canvas.getContext("2d")!;
      pen.fillStyle = "#ffffff";
      pen.fillRect(0, 0, canvas.width, canvas.height);
      pen.fillStyle = "#1f2933";
      pen.font = `700 ${Math.round(width / 18)}px sans-serif`;
      pen.fillText(`FAKE page ${number}`, width * 0.1, width * 0.16);
      pen.fillStyle = "#9aa5b1";
      for (let line = 0; line < 14; line++)
        pen.fillRect(
          width * 0.1,
          width * (0.26 + line * 0.06),
          width * (line % 3 === 2 ? 0.5 : 0.8),
          Math.max(1, width / 120),
        );
      return { image: canvas.toDataURL("image/png"), height: canvas.height };
    };
    // The app subscribes to native events on mount. These browser-only reader tests never emit
    // them, but the Tauri API still needs callback registration and listener cleanup hooks.
    let nextCallback = 1;
    Reflect.set(window, "__TAURI_INTERNALS__", {
      transformCallback: () => nextCallback++,
      invoke: async (command: string, args?: Record<string, unknown>) => {
        if (command === "plugin:event|listen") return 1;
        if (command === "vault_status") return "unlocked";
        if (command === "vault_snapshot") return structuredClone(snapshot);
        if (command === "runtime_info") return { platform: "windows" };
        if (command === "ai_model_status") return { state: "notInstalled" };
        if (command === "vault_view_page") {
          const request = (args?.request ?? {}) as {
            recordId: string;
            page: number;
            width: number;
          };
          const drawn = draw(request.page + 1, request.width);
          return {
            pageCount: pageCounts[request.recordId],
            width: request.width,
            height: drawn.height,
            image: drawn.image,
            text: `FAKE text on page ${request.page + 1}`,
          };
        }
        return undefined;
      },
    });
    Reflect.set(window, "__TAURI_EVENT_PLUGIN_INTERNALS__", {
      unregisterListener: () => undefined,
    });
  }, locale);
}

const FITS = [
  { label: "1280", width: 1280, height: 800, font: 16, narrow: false },
  { label: "1280-text200", width: 1280, height: 800, font: 32, narrow: true },
  { label: "390", width: 390, height: 844, font: 16, narrow: true },
  { label: "360-text200", width: 360, height: 740, font: 32, narrow: true },
  // One pixel past the phone layout (READER_NARROW, 43.75em of 16px): the full bar's least room.
  { label: "701", width: 701, height: 800, font: 16, narrow: false },
] as const;
type Fit = (typeof FITS)[number];

async function readerAt(
  browser: Browser,
  info: TestInfo,
  fit: Fit,
  locale: Locale,
) {
  const phone = fit.width < 600;
  const context = await browser.newContext({
    baseURL: info.project.use.baseURL,
    viewport: { width: fit.width, height: fit.height },
    isMobile: phone,
    hasTouch: phone,
  });
  const page = await context.newPage();
  await fakeReaderVault(page, locale);
  if (fit.font !== 16) {
    const cdp = await context.newCDPSession(page);
    await cdp.send("Page.setFontSizes", { fontSizes: { standard: fit.font } });
  }
  await page.goto("/");
  return { context, page };
}

async function openReader(page: Page, locale: Locale, name: string) {
  await page.getByRole("button", { name, exact: true }).click();
  const read = page.getByRole("dialog", { name }).getByRole("button", {
    name: translate(locale, "interface.RecordDetails.read"),
    exact: true,
  });
  await read.click();
  const reader = page.locator(".native-reader");
  await expect(
    reader.locator(".native-reader-sheet img").first(),
  ).toBeVisible();
  return reader;
}

/** "Page n of N" as the app writes it (with Fluent's direction marks round the numbers). */
const where = (page: number, total: number) =>
  translate("en", "interface.reader.where", { page, total });

const named = (reader: Locator, locale: Locale, key: string) =>
  reader.getByRole("button", {
    name: translate(locale, key as Parameters<typeof translate>[1]),
    exact: true,
  });

for (const [fit, locale] of [
  ...LOCALES.map((locale) => [FITS[0], locale] as const),
  ...LOCALES.map((locale) => [FITS[2], locale] as const),
  ...LOCALES.map((locale) => [FITS[4], locale] as const),
  [FITS[1], "en"] as const,
  [FITS[3], "en"] as const,
  [FITS[3], "pl"] as const,
])
  test(`lays the reader's toolbar out on one bar, nothing cut, at ${fit.label} (${locale})`, async ({
    browser,
  }, testInfo) => {
    test.skip(testInfo.project.name !== "desktop", "sizes are set here");
    const { context, page } = await readerAt(browser, testInfo, fit, locale);
    try {
      const reader = await openReader(page, locale, "FAKE Clinic letter.pdf");
      const close = named(reader, locale, "reader.close");
      await expect(close).toBeFocused();
      // The reader fills the window.
      const whole = (await reader.boundingBox())!;
      expect(whole.width).toBeGreaterThanOrEqual(fit.width - 1);
      // Wide: the page box and the zoom in the middle, Details and Save a copy in the bar.
      // Narrow: those go to More, and the buttons are a finger's size.
      const pageBox = reader.getByRole("textbox", {
        name: translate(locale, "reader.pageBox"),
      });
      if (fit.narrow) {
        await expect(named(reader, locale, "reader.more")).toBeVisible();
        await expect(pageBox).toHaveCount(0);
        await expect(named(reader, locale, "reader.details")).toHaveCount(0);
      } else {
        await expect(pageBox).toHaveValue("1");
        for (const key of [
          "reader.zoomOut",
          "reader.zoomIn",
          "reader.details",
          "reader.saveCopy",
        ])
          await expect(named(reader, locale, key)).toBeVisible();
        await expect(named(reader, locale, "reader.more")).toHaveCount(0);
      }
      const look = await page.evaluate(() => {
        const bar = document.querySelector<HTMLElement>(".native-reader-bar")!;
        const box = (element: Element) => element.getBoundingClientRect();
        const title = box(document.getElementById("reader-title")!);
        const buttons = Array.from(
          bar.querySelectorAll<HTMLElement>("button, input"),
        ).filter((element) => element.offsetParent !== null);
        return {
          overflow: bar.scrollWidth - bar.clientWidth,
          barBottom: box(bar).bottom,
          innerWidth,
          sizes: buttons
            .filter((element) => element.tagName === "BUTTON")
            .map((element) => ({
              name: element.getAttribute("aria-label") ?? element.textContent,
              width: box(element).width,
              height: box(element).height,
            })),
          outside: buttons
            .map(box)
            .filter((rect) => rect.left < -0.5 || rect.right > innerWidth + 0.5)
            .length,
          overTitle: buttons
            .map(box)
            .filter(
              (rect) =>
                rect.left < title.right - 0.5 &&
                rect.right > title.left + 0.5 &&
                rect.top < title.bottom - 0.5 &&
                rect.bottom > title.top + 0.5,
            ).length,
          closeAtEnd:
            box(bar).right -
            box(bar.querySelector(".native-reader-close")!).right,
        };
      });
      expect(
        look.overflow,
        "the bar never scrolls sideways",
      ).toBeLessThanOrEqual(0);
      expect(look.outside, "no control past the window's edge").toBe(0);
      expect(look.overTitle, "no control over the title").toBe(0);
      // Close is the bar's last control, at its end edge (inside the bar's padding).
      expect(look.closeAtEnd).toBeLessThanOrEqual(16);
      const least = fit.narrow ? 44 : 36;
      for (const size of look.sizes) {
        expect(size.height, `${size.name} height`).toBeGreaterThanOrEqual(
          least - 0.5,
        );
        expect(size.width, `${size.name} width`).toBeGreaterThanOrEqual(
          least - 0.5,
        );
      }
      // The pages: one column, with a gap, and the pill saying where.
      const sheets = reader.locator(".native-reader-sheet");
      await expect(sheets).toHaveCount(5);
      const [one, two] = [
        (await sheets.nth(0).boundingBox())!,
        (await sheets.nth(1).boundingBox())!,
      ];
      expect(two.y - (one.y + one.height)).toBeGreaterThanOrEqual(8 - 0.5);
      expect(one.y).toBeGreaterThanOrEqual(look.barBottom - 0.5);
      await expect(reader.locator(".native-reader-pill")).toHaveText(
        translate(locale, "interface.reader.where", { page: 1, total: 5 }),
      );
      await testInfo.attach(`reader-b-${fit.label}-${locale}.png`, {
        body: await page.screenshot(),
        contentType: "image/png",
      });
    } finally {
      await context.close();
    }
  });

test("keeps reader text scalable and the Summary selection legible in each appearance", async ({
  browser,
}, testInfo) => {
  test.skip(testInfo.project.name !== "desktop", "checks the wide toolbar");
  const { context, page } = await readerAt(browser, testInfo, FITS[0], "en");
  try {
    for (const [mode, scheme, theme] of [
      ["light", "dark", "light"],
      ["dark", "light", "dark"],
      ["high-contrast", "light", "high-contrast"],
      ["system", "light", "light"],
      ["system", "dark", "dark"],
    ] as const) {
      await page.emulateMedia({ colorScheme: scheme });
      await page.evaluate(
        ([key, mode]) => localStorage.setItem(key, mode),
        [APPEARANCE_STORAGE_KEY, mode],
      );
      await page.reload();
      await expect(page.locator("html")).toHaveAttribute("data-theme", theme);
      const reader = await openReader(page, "en", "FAKE Clinic letter.pdf");
      const summary = named(reader, "en", "ai.summary.button");
      await expect(summary).toHaveAttribute("aria-expanded", "false");
      await summary.click();
      await expect(summary).toHaveAttribute("aria-expanded", "true");
      await page.mouse.move(0, 0);
      const checks = await reader.evaluate((element) => {
        const style = (selector: string) =>
          getComputedStyle(element.querySelector(selector)!);
        const rgb = (value: string) => value.match(/[\d.]+/g)!.map(Number);
        const over = ([r, g, b, alpha = 1]: number[], below: number[]) =>
          [r, g, b].map(
            (channel, index) => channel * alpha + below[index] * (1 - alpha),
          );
        const luminance = (channels: number[]) =>
          [0.2126, 0.7152, 0.0722].reduce((sum, weight, index) => {
            const channel = channels[index] / 255;
            const linear =
              channel <= 0.04045
                ? channel / 12.92
                : ((channel + 0.055) / 1.055) ** 2.4;
            return sum + weight * linear;
          }, 0);
        const contrast = (first: number[], second: number[]) => {
          const a = luminance(first);
          const b = luminance(second);
          return (Math.max(a, b) + 0.05) / (Math.min(a, b) + 0.05);
        };
        const meta = style(".native-reader-name p");
        const pill = style(".native-reader-pill");
        const paper = rgb(style(".native-reader-sheet").backgroundColor);
        const bar = rgb(style(".native-reader-bar").backgroundColor);
        const field = style(".native-reader-pagebox input");
        const summary = style(".native-reader-summary");
        const accent = rgb(summary.backgroundColor);
        const ring = summary.boxShadow.match(/rgba?\([^)]+\)/)?.[0];
        const size = [parseFloat(meta.fontSize), parseFloat(pill.fontSize)];
        document.documentElement.style.fontSize = "32px";
        const enlarged = [parseFloat(meta.fontSize), parseFloat(pill.fontSize)];
        document.documentElement.style.fontSize = "";
        return {
          size,
          enlarged,
          textContrast: [
            contrast(rgb(meta.color), bar),
            contrast(rgb(pill.color), over(rgb(pill.backgroundColor), paper)),
            contrast(rgb(field.color), over(rgb(field.backgroundColor), bar)),
            contrast(rgb(summary.color), accent),
          ],
          selectionContrast: ring ? contrast(rgb(ring), accent) : 0,
        };
      });
      expect(checks.size, mode).toEqual([14, 14]);
      expect(checks.enlarged, mode).toEqual([28, 28]);
      expect(Math.min(...checks.textContrast), mode).toBeGreaterThanOrEqual(
        4.5,
      );
      expect(checks.selectionContrast, mode).toBeGreaterThanOrEqual(3);
    }
  } finally {
    await context.close();
  }
});

test("walks the reader by keyboard at 1280: the page box, the zoom, the pages, and Escape back to Read", async ({
  browser,
}, testInfo) => {
  test.skip(testInfo.project.name !== "desktop", "sizes are set here");
  const { context, page } = await readerAt(browser, testInfo, FITS[0], "en");
  try {
    const reader = await openReader(page, "en", "FAKE Clinic letter.pdf");
    const close = named(reader, "en", "reader.close");
    await expect(close).toBeFocused();
    // Backwards from Close, the bar's controls in reading order (Summary: this FAKE computer
    // offers the AI helper).
    const order: string[] = [];
    for (let step = 0; step < 7; step++) {
      await page.keyboard.press("Shift+Tab");
      order.push(
        await page.evaluate(
          () =>
            document.activeElement?.getAttribute("aria-label") ??
            document.activeElement?.textContent?.trim() ??
            "",
        ),
      );
    }
    expect(order).toEqual([
      "Save a copy",
      "Details",
      "Summary",
      "Zoom in",
      translate("en", "reader.fit", { percent: 100 }),
      "Zoom out",
      "Page",
    ]);
    // The page box: a number and Enter go to the page, and the pill follows.
    await page.keyboard.type("4");
    await page.keyboard.press("Enter");
    const pill = reader.locator(".native-reader-pill");
    await expect(pill).toHaveText(where(4, 5));
    await expect(reader.locator(".native-reader-sheet").nth(3)).toBeInViewport({
      ratio: 0.5,
    });
    // The pages scroll with the keys once they have the focus.
    const pages = reader.getByRole("region", { name: "Document pages" });
    await pages.focus();
    await page.keyboard.press("Home");
    await expect(pill).toHaveText(where(1, 5));
    await page.keyboard.press("End");
    await expect(pill).toHaveText(where(5, 5));
    // Zoom in keeps the page in view.
    await named(reader, "en", "reader.zoomIn").click();
    await expect(pill).toHaveText(where(5, 5));
    // Escape closes, and the focus goes back to where the reader was opened from.
    await page.keyboard.press("Escape");
    await expect(reader).toBeHidden();
    expect(
      await page.evaluate(() => document.activeElement !== document.body),
    ).toBe(true);
  } finally {
    await context.close();
  }
});

test("on a 390px phone: More holds Details and Save a copy, the details replace the pages, and Close goes back", async ({
  browser,
}, testInfo) => {
  test.skip(testInfo.project.name !== "desktop", "sizes are set here");
  const { context, page } = await readerAt(browser, testInfo, FITS[2], "en");
  try {
    const reader = await openReader(page, "en", "FAKE Clinic letter.pdf");
    const more = named(reader, "en", "reader.more");
    await more.tap();
    const menu = reader.getByRole("menu");
    await expect(menu.getByRole("menuitem")).toHaveText([
      "Details",
      "Save a copy",
      "Zoom in",
      "Zoom out",
      translate("en", "reader.fit", { percent: 100 }),
    ]);
    for (const item of await menu.getByRole("menuitem").all()) {
      const box = (await item.boundingBox())!;
      expect(box.height).toBeGreaterThanOrEqual(44 - 0.5);
    }
    await menu.getByRole("menuitem", { name: "Details" }).tap();
    const details = reader.getByRole("complementary", { name: "Details" });
    await expect(details).toBeVisible();
    await expect(reader.locator(".native-reader-page")).toHaveCount(0);
    await testInfo.attach("reader-b-390-details.png", {
      body: await page.screenshot(),
      contentType: "image/png",
    });
    await details.getByRole("button", { name: "Close the details" }).tap();
    await expect(more).toBeFocused();
    // The pages scroll by touch; the pill follows.
    const pages = reader.getByRole("region", { name: "Document pages" });
    await pages.evaluate((area) => {
      const third = area.querySelectorAll<HTMLElement>(
        ".native-reader-sheet",
      )[2];
      area.scrollTop = third.offsetTop;
    });
    await expect(reader.locator(".native-reader-pill")).toHaveText(where(3, 5));
    await testInfo.attach("reader-b-390-page3.png", {
      body: await page.screenshot(),
      contentType: "image/png",
    });
    await named(reader, "en", "reader.close").tap();
    await expect(reader).toBeHidden();
  } finally {
    await context.close();
  }
});

test("shows a one-page document with neither a pill nor a page box, and says Page 1 of 1", async ({
  browser,
}, testInfo) => {
  test.skip(testInfo.project.name !== "desktop", "sizes are set here");
  const { context, page } = await readerAt(browser, testInfo, FITS[0], "en");
  try {
    const reader = await openReader(page, "en", "FAKE One-page note.pdf");
    await expect(reader.locator(".native-reader-sheet")).toHaveCount(1);
    // Nowhere to go: no pill over the one page and no page box in the bar; the zoom stays.
    await expect(reader.getByRole("status")).toHaveText(where(1, 1));
    await expect(reader.locator(".native-reader-pill")).toHaveCount(0);
    await expect(
      reader.getByRole("textbox", { name: translate("en", "reader.pageBox") }),
    ).toHaveCount(0);
    await expect(named(reader, "en", "reader.zoomIn")).toBeVisible();
  } finally {
    await context.close();
  }
});
