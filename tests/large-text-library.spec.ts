import { expect, test, type Page } from "@playwright/test";
import { translate } from "./support/fluent";
import { LOCALES } from "../src/i18n/types";

// #67 and #84: on a phone with large text (the reader's 200% default text,
// 32px), the library keeps every document's name readable and the lock
// button inside the window. Rename and Details go under the name and the
// lock button under the window's title; before, names had a few letters'
// width ("FAK E Lab res ults") or none at 320px, and the lock button ran off
// the window's edge.
/** A vault with two patients, two folders and two documents (FAKE). */
async function fakeVault(page: Page) {
  await page.addInitScript(() => {
    const captureEpoch = crypto.randomUUID();
    let captureSequence = 0;
    const snapshot = {
      profiles: [
        { id: "p1", displayName: "FAKE Avery Example", createdAtMs: 1 },
        { id: "p2", displayName: "FAKE Blake Example", createdAtMs: 2 },
      ],
      folders: [
        {
          id: "f1",
          profileId: "p1",
          parentId: null,
          name: "FAKE Lab results",
          createdAtMs: 1759300000000,
        },
        {
          id: "f2",
          profileId: "p1",
          parentId: null,
          name: "FAKE Letters",
          createdAtMs: 1759400000000,
        },
      ],
      records: [
        {
          id: "r1",
          profileId: "p1",
          folderIds: [],
          displayName: "FAKE Clinic letter.pdf",
          sourceLabel: "Manual import — unverified",
          mediaType: "application/pdf",
          plaintextSize: 96256,
          importedAtMs: 1760000000000,
          available: true,
        },
        {
          id: "r2",
          profileId: "p1",
          folderIds: [],
          displayName: "FAKE Blood test results.pdf",
          sourceLabel: "Manual import — unverified",
          mediaType: "application/pdf",
          plaintextSize: 184320,
          importedAtMs: 1760100000000,
          available: true,
        },
      ],
      recovery: null,
      recoveryKeySetAtMs: 1,
    };
    Reflect.set(window, "__TAURI_INTERNALS__", {
      invoke: async (command: string) => {
        if (command === "vault_status") return "unlocked";
        if (command === "vault_snapshot")
          return {
            ...structuredClone(snapshot),
            capture: { epoch: captureEpoch, sequence: ++captureSequence },
          };
        if (command === "runtime_info") return { platform: "windows" };
        return undefined;
      },
    });
  });
}

for (const width of [390, 320])
  test(`keeps names readable and the lock button in the window at ${width}px with 200% default text`, async ({
    browser,
  }, info) => {
    test.skip(info.project.name !== "desktop", "sets its own phone sizes");
    const context = await browser.newContext({
      baseURL: info.project.use.baseURL,
      viewport: { width, height: 1400 },
      isMobile: true,
      hasTouch: true,
    });
    try {
      const page = await context.newPage();
      await fakeVault(page);
      const cdp = await context.newCDPSession(page);
      await cdp.send("Page.setFontSizes", { fontSizes: { standard: 32 } });
      await page.goto("/");
      await expect(
        page.getByRole("button", {
          name: "FAKE Clinic letter.pdf",
          exact: true,
        }),
      ).toBeVisible();
      const measured = await page.evaluate(() => {
        const window_ = document
          .querySelector(".app-window")!
          .getBoundingClientRect();
        const lock = document
          .querySelector(".native-lock-button")!
          .getBoundingClientRect();
        return {
          narrowNames: Array.from(
            document.querySelectorAll<HTMLElement>(
              ".native-filelist .record-open, .native-filelist .name-copy strong",
            ),
          )
            .filter((name) => name.getBoundingClientRect().width < 120)
            .map((name) => name.textContent),
          lockInside:
            lock.left >= window_.left - 1 && lock.right <= window_.right + 1,
        };
      });
      expect(measured.narrowNames, "names squeezed").toEqual([]);
      expect(measured.lockInside, "lock button inside the window").toBe(true);
    } finally {
      await context.close();
    }
  });

/** Visible controls in the window that run past its edges, spill out of their
 * own box, cut their words short, or are cut off by a box hiding overflow;
 * and the page scrolling sideways. */
function cutOrOutside(page: Page): Promise<string[]> {
  return page.evaluate(() => {
    const found: string[] = [];
    const frame = document
      .querySelector(".app-window")!
      .getBoundingClientRect();
    const left = Math.max(0, frame.left);
    const right = Math.min(window.innerWidth, frame.right);
    if (document.documentElement.scrollWidth > window.innerWidth + 1)
      found.push(
        `the page scrolls sideways (${document.documentElement.scrollWidth}px in ${window.innerWidth}px)`,
      );
    const hidden = (element: Element) => {
      const style = getComputedStyle(element);
      return style.clip !== "auto" || style.clipPath !== "none";
    };
    const hides = (overflow: string) =>
      overflow === "hidden" || overflow === "clip";
    const controls = Array.from(
      document.querySelectorAll<HTMLElement>(
        ".app-window :is(button, a[href], input, select, summary, label)",
      ),
    ).filter((control) => control.checkVisibility() && !hidden(control));
    for (const control of controls) {
      const name = `${control.tagName.toLowerCase()} "${(control.getAttribute("aria-label") ?? control.textContent ?? "").trim().slice(0, 40)}"`;
      const box = control.getBoundingClientRect();
      if (box.left < left - 1 || box.right > right + 1)
        found.push(`${name} runs past the window`);
      if (
        !control.matches("input, select") &&
        (control.scrollWidth > control.clientWidth + 1 ||
          control.scrollHeight > control.clientHeight + 1)
      )
        found.push(`${name} spills out of its own box`);
      const cut = Array.from(control.querySelectorAll<HTMLElement>("*")).find(
        (inner) =>
          inner.checkVisibility() &&
          !hidden(inner) &&
          inner.scrollWidth > inner.clientWidth + 1,
      );
      if (cut) found.push(`${name} cuts "${cut.textContent!.trim()}" short`);
      for (
        let outer = control.parentElement;
        outer && outer !== document.body;
        outer = outer.parentElement
      ) {
        const style = getComputedStyle(outer);
        const edge = outer.getBoundingClientRect();
        if (
          (hides(style.overflowX) &&
            (box.left < edge.left - 1 || box.right > edge.right + 1)) ||
          (hides(style.overflowY) &&
            (box.top < edge.top - 1 || box.bottom > edge.bottom + 1))
        ) {
          found.push(`${name} is cut off by .${outer.classList[0]}`);
          break;
        }
      }
    }
    return found;
  });
}

// #119: longer words in other languages (es "Más recientes primero", pt-BR
// "Compartilhados comigo") wrap onto more lines at 200% text on a phone,
// instead of running past the window or being cut short.
for (const width of [360, 320])
  test(`keeps the library's controls whole and in the window at ${width}px with 200% default text in every language`, async ({
    browser,
  }, info) => {
    test.skip(info.project.name !== "desktop", "sets its own phone sizes");
    const problems: string[] = [];
    for (const locale of LOCALES) {
      const context = await browser.newContext({
        baseURL: info.project.use.baseURL,
        viewport: { width, height: 1400 },
        isMobile: true,
        hasTouch: true,
      });
      try {
        const page = await context.newPage();
        await page.addInitScript((locale) => {
          localStorage.setItem("mycarlos.language.v1", locale);
        }, locale);
        await fakeVault(page);
        const cdp = await context.newCDPSession(page);
        await cdp.send("Page.setFontSizes", { fontSizes: { standard: 32 } });
        await page.goto("/");
        await expect(page.locator("html")).toHaveAttribute("lang", locale);
        await expect(
          page.getByRole("button", {
            name: "FAKE Clinic letter.pdf",
            exact: true,
          }),
        ).toBeVisible();
        for (const problem of await cutOrOutside(page))
          problems.push(`${locale}: ${problem}`);
        // #121: "Sort by" stays in view, in the language in use, and names its choice.
        const label = translate(locale, "interface.VaultLibrary.sortBy");
        const sort = page.getByRole("button", {
          name: new RegExp(`^${label.replace(/[.*+?^${}()|[\]\\]/g, "\\$&")}`),
        });
        await expect(sort).toBeVisible();
        await expect(sort).toHaveAttribute("aria-haspopup", "menu");
      } finally {
        await context.close();
      }
    }
    expect(problems, "controls cut off or outside the window").toEqual([]);
  });

// #489: the list's rows take the narrow layout (status and source under the
// name) when the list itself is too narrow for the five columns, whatever the
// window: the pane beside the sidebar scrolls on its own, so a row wider than
// the list would be cut off at the pane's edge. Real ways to get there on a
// computer: the app's zoom, which zooms the whole webview (a 1600x900 window
// at 175% lays out like 914x514, drawn with 1.75 times the pixels, as
// large-text-dialogs.spec.ts models it), and the browser's default text. At
// 125% zoom a 1280x800 window's list (about 722px) is narrower than a Spanish
// folder row's five columns (762px), so it is narrow too; a 1920x1080 window
// keeps the five columns at 125%. Only the list is checked: the
// windows are real ones, so the rows below their foot are reached by
// scrolling the pane, and the whole screen's controls are the phone journeys'.
const LIST_SIZES = [
  {
    name: "with the app's zoom at 175% on a 1600x900 window",
    viewport: { width: 914, height: 514 },
    scale: 1.75,
    font: 16,
    narrow: true,
  },
  {
    name: "with 150% default text on a 1400x900 window",
    viewport: { width: 1400, height: 900 },
    scale: 1,
    font: 24,
    narrow: true,
  },
  {
    name: "with 200% default text on a 1920x1080 window",
    viewport: { width: 1920, height: 1080 },
    scale: 1,
    font: 32,
    narrow: true,
  },
  {
    name: "with the app's zoom at 125% on a 1280x800 window",
    viewport: { width: 1024, height: 640 },
    scale: 1.25,
    font: 16,
    narrow: true,
  },
  {
    name: "with the app's zoom at 125% on a 1920x1080 window",
    viewport: { width: 1536, height: 864 },
    scale: 1.25,
    font: 16,
    narrow: false,
  },
];

for (const size of LIST_SIZES)
  test(`keeps every document row whole inside the list ${size.name}, in every language`, async ({
    browser,
  }, info) => {
    test.skip(info.project.name !== "desktop", "sets its own sizes");
    const problems: string[] = [];
    for (const locale of LOCALES) {
      const context = await browser.newContext({
        baseURL: info.project.use.baseURL,
        viewport: size.viewport,
        deviceScaleFactor: size.scale,
      });
      try {
        const page = await context.newPage();
        await page.addInitScript((locale) => {
          localStorage.setItem("mycarlos.language.v1", locale);
        }, locale);
        await fakeVault(page);
        if (size.font !== 16) {
          const cdp = await context.newCDPSession(page);
          await cdp.send("Page.setFontSizes", {
            fontSizes: { standard: size.font },
          });
        }
        await page.goto("/");
        await expect(page.locator("html")).toHaveAttribute("lang", locale);
        await expect(
          page.getByRole("button", {
            name: "FAKE Clinic letter.pdf",
            exact: true,
          }),
        ).toBeVisible();
        const rows = await page.evaluate(() => {
          const list = document.querySelector(".native-filelist")!;
          const edges = list.getBoundingClientRect();
          const pane = list.closest(".library-main")!;
          return {
            font: getComputedStyle(document.documentElement).fontSize,
            sidebar: Boolean(
              document.querySelector(".sidebar")?.checkVisibility(),
            ),
            paneScrollsSideways: pane.scrollWidth > pane.clientWidth + 1,
            rows: Array.from(
              list.querySelectorAll<HTMLElement>(".file-row"),
            ).map((row) => {
              const source = row.querySelector<HTMLElement>(".record-source");
              const last = row.lastElementChild!.getBoundingClientRect();
              const box = row.getBoundingClientRect();
              // The least width the row's columns take, said with a failure.
              const width = row.style.width;
              row.style.width = "min-content";
              const least = Math.round(row.getBoundingClientRect().width);
              row.style.width = width;
              return {
                sourceRow: source ? getComputedStyle(source).gridRowStart : "",
                inside:
                  box.left >= edges.left - 1 &&
                  box.right <= edges.right + 1 &&
                  last.right <= edges.right + 1,
                overflows: row.scrollWidth > row.clientWidth + 1,
                least,
              };
            }),
            list: Math.round(edges.width),
          };
        });
        expect(rows.font, "the default text size").toBe(`${size.font}px`);
        // On a computer the sidebar is there, so the list is narrowed by it.
        expect(rows.sidebar, `${locale}: the sidebar is shown`).toBe(true);
        if (rows.paneScrollsSideways)
          problems.push(`${locale}: the pane scrolls sideways`);
        rows.rows.forEach((row, index) => {
          const widths = `(it takes ${row.least}px, the list is ${rows.list}px)`;
          if (!row.inside)
            problems.push(
              `${locale}: row ${index} runs past the list ${widths}`,
            );
          if (row.overflows)
            problems.push(
              `${locale}: row ${index} spills out of itself ${widths}`,
            );
          // A document's status and source: under its name (grid row 2) in the
          // narrow layout, in their own column otherwise. Folders have none.
          if (row.sourceRow && row.sourceRow !== (size.narrow ? "2" : "auto"))
            problems.push(
              `${locale}: row ${index} source in grid row ${row.sourceRow}, not ${size.narrow ? "2 (narrow)" : "auto (five columns)"}`,
            );
        });
      } finally {
        await context.close();
      }
    }
    expect(
      problems,
      "rows cut off, outside the list or in the wrong layout",
    ).toEqual([]);
  });
