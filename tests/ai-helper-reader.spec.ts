import { expect, test, type Locator, type Page } from "@playwright/test";
import AxeBuilder from "@axe-core/playwright";
import { expectOnlyFakedCommands } from "./support/a11y";
import {
  AI_COMMANDS,
  FAKE_MODEL,
  aiCalls,
  aiCancelled,
  aiHeld,
  fakeAiWith,
  holdAi,
  refuseAi,
  type FakeAiSetup,
} from "./support/aiFake";
import { translate } from "./support/fluent";
import { AI_EXPLAIN_ENABLED } from "../src/ai/features";
import {
  FAKE_PAGE_COUNT,
  fakeCalls,
  fakePageText,
  fakeVaultWith,
  myRecords,
  openDetails,
} from "./support/vaultFake";

// The reader's AI helper (#72): Summary and Explain with no model on this
// computer, and with a FAKE one; the text read and the model run stopping
// when the patient leaves the reader or the vault locks. The native side is
// faked (support/vaultFake.ts + support/aiFake.ts): the model's answers come
// from ai_summarize and ai_explain, as root-aa's runtime gives them. With a
// model, the first Summary or Explain of a session comes after the AI
// helper's notice. FAKE data only.
//
// Explain is switched off in the UI (src/ai/features.ts, 11 Nov 2026): with
// the switch off the reader offers Summary only, its Explain steps check that
// no Explain button is there, and the tests that only drive Explain are
// skipped. ReaderAi.test.tsx covers Explain's code with the switch on.

const WCAG = ["wcag2a", "wcag2aa", "wcag21a", "wcag21aa", "wcag22aa"];

const EXPLAIN_OFF =
  "Explain is switched off in the UI (src/ai/features.ts); this test runs again when it is switched on";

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
    "the AI helper runs on computers only (the PDF helper reads the text)",
  );
});

async function openReader(page: Page, setup: FakeAiSetup = {}) {
  await fakeVaultWith(page, { start: "unlocked" });
  await fakeAiWith(page, setup);
  await page.goto("/");
  await expect(myRecords(page)).toBeVisible();
  const details = await openDetails(page, LETTER);
  await details
    .getByRole("button", {
      name: en("interface.RecordDetails.read"),
      exact: true,
    })
    .click();
  const reader = page.getByRole("dialog", { name: LETTER, exact: true });
  await expect(
    reader.getByRole("img", {
      name: en("interface.reader.where", {
        page: 1,
        total: FAKE_PAGE_COUNT,
      }),
      exact: true,
    }),
  ).toBeVisible();
  return reader;
}

const button = (reader: Locator, name: string) =>
  reader.getByRole("button", { name, exact: true });
const panel = (reader: Locator, title: string) =>
  reader.getByRole("region", { name: title, exact: true });

const noticeOf = (page: Page) =>
  page.getByRole("dialog", { name: en("aiHelper.notice.title"), exact: true });

/** Opens a tool the first time in a session with a model: the notice comes
 * first, and Continue opens the tool. */
async function firstUse(page: Page, reader: Locator, tool: string) {
  await button(reader, tool).click();
  const notice = noticeOf(page);
  await expect(notice).toBeVisible();
  await notice
    .getByRole("button", {
      name: en("interface.AiHelperNotice.continue"),
      exact: true,
    })
    .click();
  await expect(notice).toBeHidden();
}

async function lockByMinimizing(page: Page) {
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
  await expect(
    page.getByRole("heading", { name: en("unlock.title"), exact: true }),
  ).toBeVisible();
}

test("with no model, the AI helper says so and leads to Preferences, and nothing is read", async ({
  page,
}) => {
  const reader = await openReader(page);
  const summary = button(reader, en("ai.summary.button"));
  await expect(summary).toHaveAttribute("aria-expanded", "false");
  await summary.click();
  await expect(summary).toHaveAttribute("aria-expanded", "true");
  const summaryPanel = panel(reader, en("ai.summary.title"));
  await expect(summaryPanel).toContainText(en("ai.notInstalled.title"));
  await expect(summaryPanel).toContainText(en("ai.notInstalled.body"));

  // With Explain offered, its panel says the same; with it switched off, no
  // Explain button is there and Summary's panel leads on.
  let leadsOn = summaryPanel;
  if (AI_EXPLAIN_ENABLED) {
    await button(reader, en("ai.explain.title")).click();
    const explainPanel = panel(reader, en("ai.explain.title"));
    await expect(explainPanel).toContainText(en("ai.notInstalled.title"));
    await expect(explainPanel.getByRole("textbox")).toHaveCount(0);
    leadsOn = explainPanel;
  } else {
    await expect(button(reader, en("ai.explain.title"))).toHaveCount(0);
  }

  // Open the AI helper's settings: the reader closes, and the helper's own
  // page says why.
  await leadsOn
    .getByRole("button", {
      name: en("ai.notInstalled.openPreferences"),
      exact: true,
    })
    .click();
  await expect(reader).toBeHidden();
  await expect(
    page.getByRole("heading", { name: en("ai.preferences.title"), level: 1 }),
  ).toBeVisible();
  const row = page.getByRole("heading", {
    name: `${en("ai.preferences.title")} ${en("ai.preferences.notInstalled")}`,
    exact: true,
  });
  await expect(row).toBeVisible();
  await expect(page.getByText(en("ai.preferences.body"))).toBeVisible();

  // Nothing was read for a model that is not there.
  expect(await aiCalls(page, AI_COMMANDS.documentText)).toEqual([]);
  expect(await aiCalls(page, AI_COMMANDS.summarize)).toEqual([]);
  expect(await aiCalls(page, AI_COMMANDS.explain)).toEqual([]);
  await expectOnlyFakedCommands(page);
});

test("leaving the reader while its Summary reads the text stops the read", async ({
  page,
}) => {
  const reader = await openReader(page, { model: INSTALLED });
  await holdAi(page, AI_COMMANDS.documentText);
  await firstUse(page, reader, en("ai.summary.button"));
  await expect(panel(reader, en("ai.summary.title"))).toHaveAttribute(
    "aria-busy",
    "true",
  );
  await expect.poll(() => aiHeld(page)).toEqual([AI_COMMANDS.documentText]);

  await button(reader, en("reader.close")).click();
  await expect(reader).toBeHidden();
  expect(await aiCalls(page, AI_COMMANDS.cancelText)).toHaveLength(1);
  await expect.poll(() => aiHeld(page)).toEqual([]);
  expect(await aiCancelled(page)).toEqual([
    { command: AI_COMMANDS.documentText, by: AI_COMMANDS.cancelText },
  ]);
  // No model was asked for a text that was never read.
  expect(await aiCalls(page, AI_COMMANDS.summarize)).toEqual([]);
  await expect(page.getByRole("alert").filter({ hasText: /\S/ })).toHaveCount(
    0,
  );
  await expectOnlyFakedCommands(page);
});

test("switching from Summary to Explain while the text is read stops the read", async ({
  page,
}) => {
  test.skip(!AI_EXPLAIN_ENABLED, EXPLAIN_OFF);
  const reader = await openReader(page, { model: INSTALLED });
  await holdAi(page, AI_COMMANDS.documentText);
  await firstUse(page, reader, en("ai.summary.button"));
  await expect.poll(() => aiHeld(page)).toEqual([AI_COMMANDS.documentText]);

  await button(reader, en("ai.explain.title")).click();
  await expect(panel(reader, en("ai.explain.title"))).toBeVisible();
  expect(await aiCalls(page, AI_COMMANDS.cancelText)).toHaveLength(1);
  await expect.poll(() => aiHeld(page)).toEqual([]);
  await expect(reader.getByRole("alert")).toHaveCount(0);
  await expectOnlyFakedCommands(page);
});

test("a lock while the Summary reads the text ends the read and the reader", async ({
  page,
}) => {
  const reader = await openReader(page, { model: INSTALLED });
  await holdAi(page, AI_COMMANDS.documentText);
  await firstUse(page, reader, en("ai.summary.button"));
  await expect.poll(() => aiHeld(page)).toEqual([AI_COMMANDS.documentText]);

  await lockByMinimizing(page);
  await expect(page.getByRole("dialog")).toHaveCount(0);
  expect(await fakeCalls(page, "vault_lock")).toHaveLength(1);
  await expect.poll(() => aiHeld(page)).toEqual([]);
  // The lock ends the read natively; the reader's own close may ask too.
  expect((await aiCancelled(page)).map((entry) => entry.command)).toEqual([
    AI_COMMANDS.documentText,
  ]);
  expect(await aiCalls(page, AI_COMMANDS.summarize)).toEqual([]);
  await expectOnlyFakedCommands(page);
});

test.describe("with a model on this device", () => {
  test("a summary is labeled as the AI's, links its sources, and was asked for the document's pages", async ({
    page,
  }) => {
    const reader = await openReader(page, { model: INSTALLED });
    await firstUse(page, reader, en("ai.summary.button"));
    const summaryPanel = panel(reader, en("ai.summary.title"));
    await expect(summaryPanel).toContainText(en("aiHelper.resultLabel"));
    // One FAKE sentence per page, each quoting its page's first line.
    const firstLine = fakePageText(LETTER, 1);
    await expect(summaryPanel).toContainText(
      `FAKE: page 1 begins “${firstLine}”.`,
    );
    await expect(summaryPanel).toContainText(FAKE_MODEL.name);
    const [asked] = await aiCalls(page, AI_COMMANDS.summarize);
    expect(asked.request?.lang).toBe("en");
    expect(asked.request?.pages).toEqual(
      Array.from({ length: FAKE_PAGE_COUNT }, (_, index) => ({
        index,
        text: fakePageText(LETTER, index + 1),
      })),
    );

    // A sentence's source is shown on its page, marked.
    await summaryPanel
      .getByRole("button", { name: en("ai.summary.showInDocument") })
      .nth(1)
      .click();
    await expect(
      reader.getByRole("img", {
        name: en("interface.reader.where", {
          page: 2,
          total: FAKE_PAGE_COUNT,
        }),
        exact: true,
      }),
    ).toBeVisible();
    await expect(reader.locator(".native-reader-text mark")).toHaveText(
      fakePageText(LETTER, 2),
    );
    await expectOnlyFakedCommands(page);
  });

  test("a point with no source is not dropped: it follows the sourced ones under General points, with no link", async ({
    page,
  }) => {
    const general = "FAKE: the letter is about a recent visit to the clinic.";
    const reader = await openReader(page, {
      model: INSTALLED,
      generalPoint: general,
    });
    await firstUse(page, reader, en("ai.summary.button"));
    const summaryPanel = panel(reader, en("ai.summary.title"));
    // The sourced points are there, in order, with their links.
    await expect(summaryPanel).toContainText(
      `FAKE: page 1 begins “${fakePageText(LETTER, 1)}”.`,
    );
    await expect(
      summaryPanel.getByRole("button", {
        name: en("ai.summary.showInDocument"),
      }),
    ).toHaveCount(FAKE_PAGE_COUNT);
    // The point with no source is shown after them, in its own group with its heading, without
    // a link and without "No source found" (the heading says it).
    const group = summaryPanel.getByRole("group", {
      name: en("ai.summary.generalPoints"),
    });
    await expect(group).toBeVisible();
    await expect(group).toContainText(general);
    await expect(group.getByRole("button")).toHaveCount(0);
    await expect(summaryPanel).not.toContainText(en("ai.summary.noSource"));
    // After the sourced list in the page.
    const order = await summaryPanel
      .locator("li")
      .evaluateAll((items) => items.map((item) => item.textContent ?? ""));
    expect(order.at(-1)).toContain(general);
    expect(order.length).toBe(FAKE_PAGE_COUNT + 1);
    expect(
      (await new AxeBuilder({ page }).withTags(WCAG).analyze()).violations,
    ).toEqual([]);
    await expectOnlyFakedCommands(page);
  });

  test("after Show me in the document, Tab goes on from the marked words, not back to Close", async ({
    page,
  }) => {
    const reader = await openReader(page, { model: INSTALLED });
    await reader.locator(".native-reader-text > summary").click();
    await firstUse(page, reader, en("ai.summary.button"));
    const summaryPanel = panel(reader, en("ai.summary.title"));
    const show = summaryPanel.getByRole("button", {
      name: en("ai.summary.showInDocument"),
    });
    await show.nth(1).click();
    const marked = reader.locator(".native-reader-text mark");
    await expect(marked).toHaveText(fakePageText(LETTER, 2));
    await expect(marked).toBeFocused();
    // Tab goes on from the marked words, into the panel beside the page (its facts and actions,
    // then the AI helper's buttons) and on to the Summary's "About the AI helper" button (#355),
    // then the summary's first Show in document.
    const about = summaryPanel.getByRole("button", {
      name: en("aiHelper.notice.title"),
      exact: true,
    });
    for (let presses = 0; presses < 8; presses++) {
      await page.keyboard.press("Tab");
      await expect(
        reader.getByRole("button", { name: en("reader.close"), exact: true }),
      ).not.toBeFocused();
      if (await about.evaluate((node) => node === document.activeElement))
        break;
    }
    await expect(about).toBeFocused();
    await page.keyboard.press("Tab");
    await expect(show.first()).toBeFocused();
    await expect(
      reader.getByRole("button", { name: en("reader.close"), exact: true }),
    ).not.toBeFocused();
    // Shift+Tab from the marked words: back in the page's order. First the
    // page text's own box, which holds them and takes the focus so that the
    // keys scroll it (D144), then the page text's toggle.
    await marked.focus();
    await page.keyboard.press("Shift+Tab");
    await expect(
      reader.getByRole("region", {
        name: en("interface.DocumentReader.textOnThisPage"),
        exact: true,
      }),
    ).toBeFocused();
    await page.keyboard.press("Shift+Tab");
    await expect(
      reader.getByText(en("interface.DocumentReader.textOnThisPage"), {
        exact: true,
      }),
    ).toBeFocused();
    await expectOnlyFakedCommands(page);
  });

  test("a typed term is explained, with the model and the label", async ({
    page,
  }) => {
    test.skip(!AI_EXPLAIN_ENABLED, EXPLAIN_OFF);
    const reader = await openReader(page, {
      model: INSTALLED,
      explanation: "FAKE: a word from the letter, in plain words.",
    });
    await firstUse(page, reader, en("ai.explain.title"));
    const explainPanel = panel(reader, en("ai.explain.title"));
    await explainPanel
      .getByLabel(en("ai.explain.box"), { exact: true })
      .fill("FAKE term");
    await explainPanel
      .getByRole("button", { name: en("ai.explain.submit"), exact: true })
      .click();
    await expect(explainPanel).toContainText(
      "FAKE: a word from the letter, in plain words.",
    );
    await expect(explainPanel).toContainText(en("aiHelper.resultLabel"));
    const [asked] = await aiCalls(page, AI_COMMANDS.explain);
    expect(asked.request).toMatchObject({ term: "FAKE term", lang: "en" });
    await expectOnlyFakedCommands(page);
  });

  test("with Explain switched off, the reader offers Summary only", async ({
    page,
  }) => {
    test.skip(
      AI_EXPLAIN_ENABLED,
      "Explain is offered: the test above drives it",
    );
    const reader = await openReader(page, { model: INSTALLED });
    await expect(button(reader, en("ai.summary.button"))).toBeVisible();
    await expect(button(reader, en("ai.explain.title"))).toHaveCount(0);
    await expect(panel(reader, en("ai.explain.title"))).toHaveCount(0);
    expect(await aiCalls(page, AI_COMMANDS.explain)).toEqual([]);
    await expectOnlyFakedCommands(page);
  });

  test("leaving the reader while the model writes stops the model run", async ({
    page,
  }) => {
    const reader = await openReader(page, { model: INSTALLED });
    await holdAi(page, AI_COMMANDS.summarize);
    await firstUse(page, reader, en("ai.summary.button"));
    await expect.poll(() => aiHeld(page)).toEqual([AI_COMMANDS.summarize]);
    await button(reader, en("reader.close")).click();
    await expect(reader).toBeHidden();
    expect(await aiCalls(page, AI_COMMANDS.cancel)).toHaveLength(1);
    await expect.poll(() => aiHeld(page)).toEqual([]);
    expect(await aiCancelled(page)).toEqual([
      { command: AI_COMMANDS.summarize, by: AI_COMMANDS.cancel },
    ]);
    await expect(page.getByRole("alert").filter({ hasText: /\S/ })).toHaveCount(
      0,
    );
    await expectOnlyFakedCommands(page);
  });

  test("a lock while the model writes ends the run, and no answer is shown", async ({
    page,
  }) => {
    const reader = await openReader(page, { model: INSTALLED });
    await holdAi(page, AI_COMMANDS.summarize);
    await firstUse(page, reader, en("ai.summary.button"));
    await expect.poll(() => aiHeld(page)).toEqual([AI_COMMANDS.summarize]);
    await lockByMinimizing(page);
    await expect.poll(() => aiHeld(page)).toEqual([]);
    expect((await aiCancelled(page)).map((entry) => entry.command)).toEqual([
      AI_COMMANDS.summarize,
    ]);
    await expect(page.getByText(en("aiHelper.resultLabel"))).toHaveCount(0);
    await expectOnlyFakedCommands(page);
  });

  test("the first Summary of an unlocked session shows the notice first, and nothing reaches the model before it closes", async ({
    page,
  }) => {
    const reader = await openReader(page, { model: INSTALLED });
    await button(reader, en("ai.summary.button")).click();
    const notice = page.getByRole("dialog", {
      name: en("aiHelper.notice.title"),
      exact: true,
    });
    await expect(notice).toBeVisible();
    await expect(
      notice.getByText(en("aiHelper.notice.deviceSummary")),
    ).toBeVisible();
    const summary = notice.locator("summary");
    const modelDetails = notice.getByText(en("aiHelper.notice.modelBody"), {
      exact: true,
    });
    await expect(modelDetails).toBeHidden();
    const proceed = button(notice, en("interface.AiHelperNotice.continue"));
    await expect(proceed).toBeFocused();
    await summary.focus();
    await page.keyboard.press("Enter");
    await expect(modelDetails).toBeVisible();
    await expect(notice).toContainText(en("aiHelper.notice.intro"));
    // Answers are kept with the document in the vault (#212), as it says.
    await expect(notice).toContainText(en("aiHelper.notice.resultsBody"));
    const body = notice.getByRole("region", {
      name: en("aiHelper.notice.title"),
    });
    for (const size of [
      { width: 1280, height: 720, text: "" },
      { width: 800, height: 360, text: "200%" },
      { width: 360, height: 640, text: "200%" },
    ]) {
      await page.setViewportSize({ width: size.width, height: size.height });
      await page.evaluate(
        (text) => (document.documentElement.style.fontSize = text),
        size.text,
      );
      await body.evaluate(
        (element) => (element.scrollTop = element.scrollHeight),
      );
      await expect
        .poll(() => body.evaluate((element) => element.scrollTop))
        .toBeGreaterThan(0);
      const popup = await notice.boundingBox();
      const action = await proceed.boundingBox();
      if (!popup || !action)
        throw new Error("The notice and Continue are visible");
      if (size.width === 1280) expect(popup.width).toBeGreaterThan(800);
      expect(popup.x).toBeGreaterThan(0);
      expect(popup.x + popup.width).toBeLessThan(size.width);
      expect(popup.y).toBeGreaterThan(0);
      expect(popup.y + popup.height).toBeLessThan(size.height);
      expect(
        popup.x + popup.width - action.x - action.width,
      ).toBeGreaterThanOrEqual(18);
      expect(
        popup.y + popup.height - action.y - action.height,
      ).toBeGreaterThanOrEqual(16);
      expect(await notice.evaluate((element) => element.scrollTop)).toBe(0);
    }
    await page.setViewportSize({ width: 1280, height: 720 });
    await page.evaluate(() =>
      document.documentElement.style.removeProperty("font-size"),
    );
    expect(await aiCalls(page, AI_COMMANDS.documentText)).toEqual([]);
    expect(await aiCalls(page, AI_COMMANDS.summarize)).toEqual([]);
    await proceed.click();
    await expect(panel(reader, en("ai.summary.title"))).toContainText(
      en("aiHelper.resultLabel"),
    );
    expect(await aiCalls(page, AI_COMMANDS.summarize)).toHaveLength(1);
    await expectOnlyFakedCommands(page);
  });

  test("a model file that fails its check leads to Preferences, not to Try again", async ({
    page,
  }) => {
    const reader = await openReader(page, { model: INSTALLED });
    await refuseAi(page, AI_COMMANDS.summarize, "aiDamaged");
    await firstUse(page, reader, en("ai.summary.button"));
    const summaryPanel = panel(reader, en("ai.summary.title"));
    await expect(summaryPanel).toContainText(en("ai.notInstalled.title"));
    await expect(
      summaryPanel.getByRole("button", {
        name: en("ai.notInstalled.openPreferences"),
        exact: true,
      }),
    ).toBeVisible();
    await expect(summaryPanel.getByRole("alert")).toHaveCount(0);
    await expectOnlyFakedCommands(page);
  });

  // Each refusal with the message key the native side gives it (lib.rs
  // ai_error): storage, memory and busy say their own words (#253); any
  // other failure says the helper could not finish.
  for (const [code, key] of [
    ["aiStorage", "ai.error.storage"],
    ["aiMemory", "ai.error.memory"],
    ["aiBusy", "ai.error.busy"],
    ["aiFailed", "ai.failed"],
  ] as const)
    test(`a run refused with ${code} says ${key}`, async ({ page }) => {
      const reader = await openReader(page, { model: INSTALLED });
      await refuseAi(page, AI_COMMANDS.summarize, code, key);
      await firstUse(page, reader, en("ai.summary.button"));
      await expect(
        panel(reader, en("ai.summary.title")).getByRole("alert"),
      ).toHaveText(en(key));
      await expect(page.getByText(en("aiHelper.resultLabel"))).toHaveCount(0);
      await expectOnlyFakedCommands(page);
    });
});
