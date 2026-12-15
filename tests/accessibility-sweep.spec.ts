import { mkdirSync, writeFileSync } from "node:fs";
import AxeBuilder from "@axe-core/playwright";
import {
  expect,
  test,
  type Browser,
  type Locator,
  type Page,
  type TestInfo,
} from "@playwright/test";
import { WCAG_TAGS, tabRound } from "./support/a11y";
import { translate } from "./support/fluent";
import {
  FAKE_PASSPHRASE,
  FAKE_VAULT_USERNAME,
  fakeVaultWith,
  sidebar,
  type FakeVaultSetup,
} from "./support/vaultFake";

// The accessibility sweep (#70): every main screen of the app, on the fake vault with a large FAKE
// seed (three people, folders, 120 documents, files shared in, a linked clinic), checked three ways.
//
// 1. Keyboard (at 100%): Tab and Shift+Tab go all the way round the screen, or round the open
//    dialog and nowhere else; every control a mouse could use is a stop; every stop is on screen and
//    shows that it has focus; a dialog opened from the keyboard takes focus, and Escape gives it
//    back to what opened it (support/a11y.ts tabRound).
// 2. What a screen reader is given (at 100%): Chromium's accessibility tree, as Playwright's ARIA
//    snapshot, is saved with the test's output (<screen>.aria.yml). Every control in it has a name;
//    no element is made focusable without a role; a dialog is modal and named; a message that
//    appears is in a status, alert or log region.
// 3. axe, WCAG 2.0, 2.1 and 2.2 A and AA (target size included): at 100%, at the app's zoom of 200%
//    and in dark mode.
//
// A screen reader itself (NVDA, VoiceOver, TalkBack) is not run here: that is the hands-on review.
// What is known and not yet fixed is listed in KNOWN, by screen, with its issue; anything else fails.

const en = (
  key: Parameters<typeof translate>[1],
  params?: Parameters<typeof translate>[2],
) => translate("en", key, params);

const LETTER = "FAKE Letter.pdf";
const PEOPLE = [
  { displayName: "FAKE Blake Example", fullName: "FAKE Blake Example" },
  {
    displayName: "FAKE Grandmother Wilhelmina Example-Longname",
    fullName: "FAKE Wilhelmina Example-Longname",
    birthDate: "1941-02-03",
  },
];
/** The large seed every unlocked screen opens on. */
const LARGE: FakeVaultSetup = {
  start: "unlocked",
  people: PEOPLE,
  manyDocuments: 120,
  received: ["FAKE Shared letter.pdf", "FAKE Shared results.pdf"],
  portal: "linked",
};

interface Opened {
  /** The CSS selector of the open dialog the checks are about, when the screen is one. */
  dialog?: string;
  /** What opened it: Escape must give focus back to this. */
  opener?: Locator;
  /** Escape does not simply close it (it asks first, or it is not a dialog). */
  noEscape?: boolean;
}

interface Screen {
  name: string;
  setup: FakeVaultSetup;
  open: (page: Page) => Promise<Opened | void>;
  /** Tab presses allowed before the walk gives up (a long list has many stops). */
  tabLimit?: number;
  /** A smaller seed for the keyboard walk only, where every row is a Tab stop. */
  keyboardSetup?: FakeVaultSetup;
}

/** A section's button: in the sidebar, or in the row along the top that a narrow window (the app
 * at 200%) has in its place. */
const section = (page: Page, name: string | RegExp) =>
  page.getByRole("button", { name, exact: typeof name === "string" }).first();

async function openByKeyboard(page: Page, opener: Locator, dialog: string) {
  await opener.focus();
  await page.keyboard.press("Enter");
  await expect(page.locator(dialog).first()).toBeVisible();
}

const SCREENS: Screen[] = [
  {
    name: "first-run setup",
    setup: { start: "absent" },
    open: async (page) => {
      await expect(page.getByRole("heading", { level: 1 })).toBeVisible();
    },
  },
  {
    name: "unlock",
    setup: { ...LARGE, start: "locked" },
    open: async (page) => {
      await expect(
        page.locator('input[type="password"]').first(),
      ).toBeVisible();
    },
  },
  {
    name: "library",
    setup: LARGE,
    // Every row of the list is two or three stops: the walk uses a list that fits its limit.
    keyboardSetup: { ...LARGE, manyDocuments: 12 },
    tabLimit: 400,
    open: async (page) => {
      await expect(
        page.getByRole("heading", { name: "FAKE Patient", level: 1 }),
      ).toBeVisible();
    },
  },
  {
    name: "Details dialog",
    setup: { ...LARGE, manyDocuments: 0 },
    open: async (page) => {
      const opener = page.getByRole("button", { name: LETTER, exact: true });
      await openByKeyboard(page, opener, '[role="dialog"]');
      return { dialog: '[role="dialog"]', opener };
    },
  },
  {
    name: "reader",
    setup: { ...LARGE, manyDocuments: 0 },
    open: async (page) => {
      await page.getByRole("button", { name: LETTER, exact: true }).click();
      await page
        .getByRole("dialog", { name: LETTER, exact: true })
        .getByRole("button", {
          name: en("interface.RecordDetails.read"),
          exact: true,
        })
        .click();
      await expect(
        page.locator(".native-reader-sheet img").first(),
      ).toBeVisible();
      // The reader is a dialog over the whole window, and the library under it is inert.
      return { dialog: ".native-reader" };
    },
  },
  {
    name: "Shared with me",
    setup: LARGE,
    open: async (page) => {
      // Its name goes on to say how many are new, and starts with a mark that cannot be seen.
      await section(
        page,
        new RegExp(en("interface.LibrarySidebar.sharedWithMe")),
      ).click();
      await expect(
        page.getByRole("heading", {
          name: en("interface.LibrarySidebar.sharedWithMe"),
          level: 1,
        }),
      ).toBeVisible();
    },
  },
  {
    name: "Security and Connected clinics",
    setup: LARGE,
    open: async (page) => {
      await section(page, en("security.title")).click();
      await expect(
        page.getByRole("heading", { name: en("security.title"), level: 1 }),
      ).toBeVisible();
      await expect(
        page.getByRole("heading", { name: en("portal.title"), exact: true }),
      ).toBeVisible();
    },
  },
  {
    name: "Preferences",
    setup: LARGE,
    open: async (page) => {
      await section(page, en("sidebar.preferences")).click();
      await expect(
        page.getByRole("heading", {
          name: en("sidebar.preferences"),
          level: 1,
        }),
      ).toBeVisible();
    },
  },
  {
    name: "AI helper settings",
    setup: LARGE,
    open: async (page) => {
      await section(page, /^AI helper/).click();
      await expect(
        page.getByRole("heading", { name: "AI helper", level: 1 }),
      ).toBeVisible();
    },
  },
  {
    name: "handover dialog",
    setup: LARGE,
    open: async (page) => {
      await section(page, en("security.title")).click();
      const opener = page.getByRole("button", {
        name: en("handover.export.button"),
        exact: true,
      });
      await openByKeyboard(page, opener, '[role="dialog"]');
      return { dialog: '[role="dialog"]', opener };
    },
  },
];

interface Mode {
  name: "100%" | "zoom 200%" | "dark";
  zoom: 1 | 2;
  dark: boolean;
}
const MODES: Mode[] = [
  { name: "100%", zoom: 1, dark: false },
  { name: "zoom 200%", zoom: 2, dark: false },
  { name: "dark", zoom: 1, dark: true },
];

/**
 * What the sweep finds today and is not yet fixed, by screen then by mode ("keyboard", "screen
 * reader", or an axe mode's name). Each entry is a finding's text as the sweep words it; anything
 * else the sweep finds fails. An entry may stop happening without failing (its fix lands on its
 * own): each test's findings file lists what was found beside what is known, so a stale entry shows.
 */
const SIDEBAR_NAME_OVERLAP =
  // A person's name of four lines runs over the row below it in the sidebar, so the centre of the
  // next person's button is covered (2.4.11). Fixed by the long-names change for #61.
  'button "FAKE Blake Example0⁨0⁩ documents" is hidden behind span.native-nav-name';
const KNOWN: Record<string, Record<string, string[]>> = {
  library: { keyboard: [SIDEBAR_NAME_OVERLAP] },
  "Shared with me": { keyboard: [SIDEBAR_NAME_OVERLAP] },
  "Security and Connected clinics": { keyboard: [SIDEBAR_NAME_OVERLAP] },
  Preferences: { keyboard: [SIDEBAR_NAME_OVERLAP] },
  "AI helper settings": { keyboard: [SIDEBAR_NAME_OVERLAP] },
};

/** A page in this mode. App zoom zooms the whole webview: half the CSS size, drawn at twice the
 * scale, which is what the app's zoom of 200% lays out (large-text-accessibility.spec.ts). */
async function pageIn(browser: Browser, info: TestInfo, mode: Mode) {
  const use = info.project.use;
  const viewport = use.viewport ?? { width: 1280, height: 720 };
  const scale = use.deviceScaleFactor ?? 1;
  const context = await browser.newContext({
    baseURL: use.baseURL,
    userAgent: use.userAgent,
    colorScheme: mode.dark ? "dark" : "light",
    viewport: {
      width: Math.round(viewport.width / mode.zoom),
      height: Math.round(viewport.height / mode.zoom),
    },
    deviceScaleFactor: scale * mode.zoom,
  });
  const page = await context.newPage();
  page.setDefaultTimeout(15_000);
  return page;
}

async function axeFindings(page: Page) {
  const results = await new AxeBuilder({ page }).withTags(WCAG_TAGS).analyze();
  return results.violations.flatMap((violation) =>
    violation.nodes.map(
      (node) => `axe ${violation.id}: ${node.target.join(" ")}`,
    ),
  );
}

/** Roles a screen reader announces as something to press, type in or pick. */
const CONTROL_ROLES = [
  "button",
  "link",
  "textbox",
  "searchbox",
  "checkbox",
  "radio",
  "combobox",
  "listbox",
  "switch",
  "slider",
  "spinbutton",
  "tab",
  "menuitem",
  "option",
];

function unnamedControls(tree: string) {
  return tree
    .split("\n")
    .map((line) => line.trim())
    .filter((line) => {
      const match = /^- (\w+)(.*)$/.exec(line);
      if (!match || !CONTROL_ROLES.includes(match[1])) return false;
      return !/^ "[^"]*\S[^"]*"/.test(match[2]);
    })
    .map((line) => `a control has no name: ${line}`);
}

/** Roles, dialogs and message regions, read from the page as it stands. */
function structureFindings(page: Page, scope: string) {
  return page.evaluate((scope) => {
    const root = document.querySelector(scope) ?? document.body;
    const say = (element: Element) =>
      `${element.tagName.toLowerCase()}${element.id ? "#" + element.id : ""}${
        element.classList.length ? "." + [...element.classList].join(".") : ""
      } "${(element.getAttribute("aria-label") ?? element.textContent ?? "")
        .trim()
        .replace(/\s+/g, " ")
        .slice(0, 50)}"`;
    const shown = (element: Element) =>
      (element as HTMLElement).checkVisibility({ visibilityProperty: true }) &&
      !element.closest('[inert], [aria-hidden="true"], [hidden]');
    const findings: string[] = [];
    // Made focusable, but nothing says what it is.
    const native =
      "button, a[href], input, select, textarea, summary, details, audio, video, iframe, [contenteditable]";
    for (const element of root.querySelectorAll('[tabindex="0"]'))
      if (
        shown(element) &&
        !element.matches(native) &&
        !element.getAttribute("role")
      )
        findings.push(`focusable without a role: ${say(element)}`);
    // A dialog is modal and has a name.
    for (const dialog of document.querySelectorAll(
      '[role="dialog"], [role="alertdialog"], dialog[open]',
    )) {
      if (!shown(dialog)) continue;
      const modal =
        dialog.getAttribute("aria-modal") === "true" ||
        (dialog instanceof HTMLDialogElement && dialog.matches(":modal"));
      if (!modal) findings.push(`dialog is not modal: ${say(dialog)}`);
      const labelled = (dialog.getAttribute("aria-labelledby") ?? "")
        .split(/\s+/)
        .filter(Boolean)
        .map((id) => document.getElementById(id)?.textContent?.trim() ?? "")
        .join(" ");
      if (!(dialog.getAttribute("aria-label") ?? "").trim() && !labelled)
        findings.push(`dialog has no name: ${say(dialog)}`);
    }
    // A message is inside a live region: role status, alert or log, or aria-live on its own. The
    // app keeps one role="status" line to a screen or dialog and gives its other announcements
    // aria-live="polite" alone, which a screen reader reads out the same way.
    const live =
      '[role="status"], [role="alert"], [role="log"], [aria-live]:not([aria-live="off"]), output';
    for (const message of root.querySelectorAll(
      '[class*="status-line"], [class*="dialog-status"], [class*="form-error"], [class*="notice-text"], [class~="error"], [class~="notice"]',
    ))
      if (
        shown(message) &&
        (message.textContent ?? "").trim() &&
        !message.closest(live) &&
        !message.querySelector(live)
      )
        findings.push(
          `message outside a status or alert region: ${say(message)}`,
        );
    return findings;
  }, scope);
}

function report(info: TestInfo, screen: string, mode: string, found: string[]) {
  const known = KNOWN[screen]?.[mode] ?? [];
  const lines = [...new Set(found)].sort();
  writeFileSync(
    info.outputPath(`findings-${mode.replace(/\W+/g, "-")}.json`),
    `${JSON.stringify({ screen, mode, findings: lines, known }, null, 2)}\n`,
  );
  if (process.env.A11Y_SWEEP_COLLECT) {
    // A local survey run: write every finding down and go on.
    mkdirSync(process.env.A11Y_SWEEP_COLLECT, { recursive: true });
    writeFileSync(
      `${process.env.A11Y_SWEEP_COLLECT}/${`${screen} ${mode}`.replace(/\W+/g, "-")}.json`,
      `${JSON.stringify({ screen, mode, findings: lines }, null, 2)}\n`,
    );
    return;
  }
  expect(
    lines.filter((line) => !known.includes(line)),
    `${screen}, ${mode}`,
  ).toEqual([]);
}

test.beforeEach(({}, info) => {
  test.skip(
    info.project.name === "phone",
    "the sweep is the desktop project's: a phone has no Tab key and scales text by its own settings; its layout is covered by large-text-accessibility.spec.ts",
  );
});

for (const screen of SCREENS) {
  test.describe(screen.name, () => {
    for (const mode of MODES)
      test(`axe, WCAG 2.2 A and AA, ${mode.name}`, async ({
        browser,
      }, info) => {
        const page = await pageIn(browser, info, mode);
        try {
          await fakeVaultWith(page, screen.setup);
          await page.goto("/");
          await screen.open(page);
          expect(
            await page.evaluate(() => window.devicePixelRatio),
            "the zoom this mode names",
          ).toBe((info.project.use.deviceScaleFactor ?? 1) * mode.zoom);
          report(info, screen.name, mode.name, await axeFindings(page));
        } finally {
          await page.context().close();
        }
      });

    test("what a screen reader is given: names, roles, dialogs, messages", async ({
      browser,
    }, info) => {
      const page = await pageIn(browser, info, MODES[0]);
      try {
        await fakeVaultWith(page, screen.setup);
        await page.goto("/");
        const opened = (await screen.open(page)) ?? {};
        const scope = opened.dialog ?? "body";
        const tree = await page.locator(scope).first().ariaSnapshot();
        const file = info.outputPath(
          `${screen.name.replace(/\W+/g, "-")}.aria.yml`,
        );
        writeFileSync(file, `${tree}\n`);
        await info.attach(`${screen.name}: ARIA snapshot`, { path: file });
        report(info, screen.name, "screen reader", [
          ...unnamedControls(tree),
          ...(await structureFindings(page, scope)),
        ]);
      } finally {
        await page.context().close();
      }
    });

    test("keyboard: Tab and Shift+Tab reach every control, focus shows, a dialog keeps and returns focus", async ({
      browser,
    }, info) => {
      test.setTimeout(300_000);
      const page = await pageIn(browser, info, MODES[0]);
      try {
        await fakeVaultWith(page, screen.keyboardSetup ?? screen.setup);
        await page.goto("/");
        const opened = (await screen.open(page)) ?? {};
        const found: string[] = [];
        if (opened.dialog) {
          const inside = await page
            .locator(opened.dialog)
            .first()
            .evaluate((dialog) => dialog.contains(document.activeElement));
          if (!inside)
            found.push("focus does not move into the dialog when it opens");
        }
        const { problems } = await tabRound(
          page,
          opened.dialog ?? "body",
          screen.tabLimit ?? 150,
        );
        found.push(...problems);
        if (opened.dialog && opened.opener && !opened.noEscape) {
          await page.keyboard.press("Escape");
          if (await page.locator(opened.dialog).first().isVisible())
            found.push("Escape does not close the dialog");
          else if (
            !(await opened.opener.evaluate(
              (element) => element === document.activeElement,
            ))
          )
            found.push(
              `closing the dialog leaves focus on ${await page.evaluate(() => {
                const element = document.activeElement;
                return element
                  ? `${element.tagName.toLowerCase()} "${(element.textContent ?? "").trim().slice(0, 40)}"`
                  : "nothing";
              })}, not on what opened it`,
            );
        }
        report(info, screen.name, "keyboard", found);
      } finally {
        await page.context().close();
      }
    });
  });
}

// The unlock screen leads to the library: the passphrase is typed and Enter pressed, no mouse.
test("unlocking from the keyboard lands in the library with focus on something", async ({
  page,
}, info) => {
  await fakeVaultWith(page, { ...LARGE, start: "locked" });
  await page.goto("/");
  await page.getByLabel(en("unlock.vaultName"), { exact: true }).focus();
  await page.keyboard.type(FAKE_VAULT_USERNAME);
  await page.keyboard.press("Tab");
  await page.keyboard.type(FAKE_PASSPHRASE);
  await page.keyboard.press("Enter");
  await expect(sidebar(page)).toBeVisible();
  expect(
    await page.evaluate(() => document.activeElement !== document.body),
    `${info.title}: focus is left on the page itself`,
  ).toBe(true);
});
