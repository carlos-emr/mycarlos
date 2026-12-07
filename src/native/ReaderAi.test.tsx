import {
  AI_LABEL_STORAGE_KEY,
  rememberShortAiLabel,
  showFullAiLabelAgain,
} from "../aiLabelPreference";
import { humanText, visibleText } from "../test/humanText";
import {
  act,
  fireEvent,
  render,
  screen,
  waitFor,
  within,
} from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it, vi } from "vitest";
import { page as browser } from "vitest/browser";
import { StrictMode } from "react";
import { DocumentReader, sentenceAround } from "./DocumentReader";
import { PreferencesSettings } from "./PreferencesSettings";
import { AiSettings } from "./AiSettings";
import type { ReaderAi } from "./ReaderAiPanel";
import type { KeptAnswers } from "../ai/kept";
import type { SourceSpan } from "../documentText";
import { nativeLocalModel, notInstalledModel } from "../ai/localModel";
import { LOCALES, setLocaleOverride, translate } from "../i18n";
import { ModelCancelled, type LocalModel } from "../ai/types";
import {
  FAKE_MODEL,
  fakeDocumentText,
  fakeLocalModel,
  type FakeLocalModel,
} from "../test/fakeLocalModel";
import type { VaultRecord, ViewedPage } from "../vault";

// Explain is switched off in the UI (src/ai/features.ts). These tests keep
// its code covered with the switch on; ReaderExplainOff.test.tsx checks the
// reader as patients see it now.
vi.mock("../ai/features", () => ({ AI_EXPLAIN_ENABLED: true }));

// FAKE documents only. A real 1 x 1 PNG, drawn here, so the picture loads.
const PNG = (() => {
  const canvas = document.createElement("canvas");
  canvas.width = canvas.height = 1;
  return canvas.toDataURL("image/png");
})();
const record: VaultRecord = {
  id: "record-1",
  profileId: "profile-1",
  folderIds: [],
  displayName: "FAKE_Bloodwork.pdf",
  sourceLabel: "Manual import — unverified",
  mediaType: "application/pdf",
  plaintextSize: 2048,
  importedAtMs: 1,
  available: true,
};
const pageTexts = [
  "FAKE text on page 1. Potassium 5.4 mmol/L, a little high.",
  "  FAKE text on page 2. Repeat in 2 weeks.",
];
const page = (index: number): ViewedPage => ({
  pageCount: 2,
  width: 800,
  height: 1035,
  image: PNG,
  text: pageTexts[index],
});

function renderReader(
  model: LocalModel | null,
  options: {
    loadText?: ReaderAi["loadText"];
    strict?: boolean;
    record?: VaultRecord;
    startWithAid?: boolean;
    beforeFirstUse?: ReaderAi["beforeFirstUse"];
    kept?: KeptAnswers;
    pageBoxes?: Parameters<typeof DocumentReader>[0]["pageBoxes"];
  } = {},
) {
  const onOpenPreferences = vi.fn();
  const loadText = vi.fn(
    options.loadText ?? (async () => fakeDocumentText(pageTexts)),
  );
  const cancelText = vi.fn();
  const reader = (
    <DocumentReader
      record={options.record ?? record}
      startWithAid={options.startWithAid}
      viewPage={vi.fn(async (index: number) => page(index))}
      pageBoxes={options.pageBoxes}
      onClose={vi.fn()}
      ai={
        model
          ? {
              model,
              loadText,
              cancelText,
              onOpenPreferences,
              beforeFirstUse: options.beforeFirstUse,
              kept: options.kept,
            }
          : undefined
      }
    />
  );
  const { unmount } = render(
    options.strict ? <StrictMode>{reader}</StrictMode> : reader,
  );
  return { onOpenPreferences, loadText, cancelText, unmount };
}

/** A vault that keeps answers in memory, as the real one does per record. */
type KeptInput = { tool: "summary" | "explain"; lang: string; term?: string };

/** The vault's answers for one document. A save names an answer the model
 * kept natively (`model.kept`) and adds a summary's source places; the
 * stored text is the native side's, faked here as the question it answers. */
function fakeKept(
  saved: { input: KeptInput; content: string }[] = [],
  model?: FakeLocalModel,
) {
  const infoOf = (input: KeptInput, size: number, id: string) => ({
    id,
    tool: input.tool,
    lang: input.lang,
    ...(input.term ? { term: input.term } : {}),
    modelName: "FAKE model",
    modelSha256: "ab".repeat(32),
    createdAtMs: 1,
    size,
  });
  const saves: { keptId: string; sources?: (SourceSpan | null)[] }[] = [];
  const kept: KeptAnswers = {
    recordId: "FAKE-record",
    list: vi.fn(async () =>
      saved.map((entry, index) =>
        infoOf(entry.input, entry.content.length, `k${index}`),
      ),
    ),
    read: vi.fn(async (id: string) => saved[Number(id.slice(1))].content),
    save: vi.fn(async (keptId: string, sources?: (SourceSpan | null)[]) => {
      saves.push({ keptId, ...(sources ? { sources } : {}) });
      const answer = model?.kept.find((entry) => entry.keptId === keptId);
      if (!answer) throw new Error("FAKE: nothing kept under that id");
      const input: KeptInput = {
        tool: answer.tool,
        lang: answer.lang,
        ...(answer.term ? { term: answer.term } : {}),
      };
      const content = JSON.stringify(input);
      saved.push({ input, content });
      return infoOf(input, content.length, `k${saved.length - 1}`);
    }),
  };
  return { kept, saved, saves };
}

const AI_LABEL = "Written by AI and may be wrong. Check with your doctor.";

const firstPage = () =>
  screen.findByRole("img", { name: humanText(/^Page 1 of 2/) });

describe("the reader's AI helper", () => {
  it("offers nothing where the AI helper cannot run", async () => {
    renderReader(null);
    await firstPage();
    expect(screen.queryByRole("button", { name: "Summary" })).toBeNull();
    expect(screen.queryByRole("button", { name: "Explain a term" })).toBeNull();
  });

  it("says the model isn't installed and leads to Preferences, for both actions", async () => {
    const { onOpenPreferences, loadText } = renderReader(notInstalledModel);
    await firstPage();
    const user = userEvent.setup();
    const summary = screen.getByRole("button", { name: "Summary" });
    expect(summary).toHaveAttribute("aria-expanded", "false");
    await user.click(summary);
    expect(summary).toHaveAttribute("aria-expanded", "true");
    const panel = screen.getByRole("region", {
      name: "Summary in plain words",
    });
    expect(
      await within(panel).findByText("The AI helper isn't on this device yet"),
    ).toBeVisible();
    await user.click(
      within(panel).getByRole("button", {
        name: "Open AI helper settings",
      }),
    );
    expect(onOpenPreferences).toHaveBeenCalledTimes(1);
    expect(loadText).not.toHaveBeenCalled();

    await user.click(screen.getByRole("button", { name: "Explain a term" }));
    const explain = screen.getByRole("region", { name: "Explain a term" });
    expect(
      await within(explain).findByText(
        "The AI helper isn't on this device yet",
      ),
    ).toBeVisible();
    expect(within(explain).queryByRole("textbox")).toBeNull();
    await user.click(screen.getByRole("button", { name: "Explain a term" }));
    expect(screen.queryByRole("region", { name: "Explain a term" })).toBeNull();
  });

  it("treats a helper that cannot say what is installed as not installed, asks no model, and leads to Preferences", async () => {
    const model = fakeLocalModel();
    model.status = vi.fn().mockRejectedValue(new Error("FAKE status failure"));
    const { onOpenPreferences, loadText } = renderReader(model);
    await firstPage();
    const user = userEvent.setup();
    await user.click(screen.getByRole("button", { name: "Summary" }));
    const panel = screen.getByRole("region", {
      name: "Summary in plain words",
    });
    expect(
      await within(panel).findByText("The AI helper isn't on this device yet"),
    ).toBeVisible();
    // Nothing of the failure is shown, and nothing was read or asked.
    expect(screen.queryByText(/FAKE status failure/)).toBeNull();
    expect(loadText).not.toHaveBeenCalled();
    expect(model.calls).toHaveLength(0);
    await user.click(
      within(panel).getByRole("button", { name: "Open AI helper settings" }),
    );
    expect(onOpenPreferences).toHaveBeenCalledTimes(1);
  });

  it("labels a summary as AI's, and links only the sentences found in the document", async () => {
    const model = fakeLocalModel({
      sentences: () => [
        {
          text: "FAKE: your potassium is a little high.",
          quote: "Potassium 5.4 mmol/L",
        },
        {
          text: "FAKE: repeat the test in two weeks.",
          quote: "Repeat in 2 weeks",
        },
        {
          text: "FAKE: something the document never says.",
          quote: "No evidence of malignancy",
        },
      ],
    });
    renderReader(model);
    await firstPage();
    await userEvent
      .setup()
      .click(screen.getByRole("button", { name: "Summary" }));
    const panel = screen.getByRole("region", {
      name: "Summary in plain words",
    });
    expect(
      await within(panel).findByText(
        "Written by AI and may be wrong. Check with your doctor.",
      ),
    ).toBeVisible();
    expect(within(panel).getAllByRole("listitem")).toHaveLength(3);
    const links = within(panel).getAllByRole("button", {
      name: "Show me in the document",
    });
    expect(links).toHaveLength(2);
    expect(links[1]).toHaveAccessibleDescription(
      "FAKE: repeat the test in two weeks.",
    );
    // A point with no source is never dropped (it may be a real finding the model misquoted) and
    // never shown as if it had one: it follows the sourced points, under a heading that says it
    // is not tied to one line (#581). Its own words are all there, with no link.
    const group = within(panel).getByRole("group", {
      name: "General points (not tied to one line)",
    });
    expect(group).toBeVisible();
    const unsourced = within(group).getByRole("listitem");
    expect(
      within(unsourced).getByText(/something the document never says/),
    ).toBeVisible();
    expect(within(unsourced).queryByRole("button")).toBeNull();
    expect(within(panel).queryByText("No source found")).toBeNull();
    // The sourced points stay first, in the model's order.
    const items = within(panel).getAllByRole("listitem");
    expect(items[2]).toBe(unsourced);
    expect(
      within(panel).getByText(
        humanText(/^Summary in plain words · FAKE test model · /),
      ),
    ).toBeVisible();
    expect(model.calls).toHaveLength(1);
  });

  it("labels every point as general when none has a source", async () => {
    const model = fakeLocalModel({
      sentences: () => [
        {
          text: "FAKE: the letter is about a recent visit.",
          quote: "No evidence of malignancy",
        },
        {
          text: "FAKE: the doctor was thorough.",
          quote: "Something else the document never says",
        },
      ],
    });
    renderReader(model);
    await firstPage();
    await userEvent
      .setup()
      .click(screen.getByRole("button", { name: "Summary" }));
    const panel = screen.getByRole("region", {
      name: "Summary in plain words",
    });
    const group = await within(panel).findByRole("group", {
      name: "General points (not tied to one line)",
    });
    expect(within(group).getAllByRole("listitem")).toHaveLength(2);
    expect(
      within(group).getByText(/the letter is about a recent visit/),
    ).toBeVisible();
    expect(within(group).getByText(/the doctor was thorough/)).toBeVisible();
    expect(
      within(panel).queryByRole("button", { name: "Show me in the document" }),
    ).toBeNull();
  });

  it("shortens the warning to an AI draft tag after Don't show this again, never removes the tag, and brings the sentence back from the info button", async () => {
    window.localStorage.removeItem(AI_LABEL_STORAGE_KEY);
    try {
      const model = fakeLocalModel({
        sentences: () => [
          {
            text: "FAKE: your potassium is a little high.",
            quote: "Potassium 5.4 mmol/L",
          },
        ],
      });
      renderReader(model);
      await firstPage();
      const user = userEvent.setup();
      await user.click(screen.getByRole("button", { name: "Summary" }));
      const panel = screen.getByRole("region", {
        name: "Summary in plain words",
      });
      const sentence =
        "Written by AI and may be wrong. Check with your doctor.";
      expect(await within(panel).findByText(sentence)).toBeVisible();
      await user.click(
        within(panel).getByRole("button", { name: "Don't show this again" }),
      );
      // The full sentence is hidden; the short tag stays, and says what it means on demand.
      expect(within(panel).getByText("AI draft")).toBeVisible();
      expect(within(panel).getByText(sentence)).not.toBeVisible();
      const info = within(panel).getByRole("button", {
        name: "What “AI draft” means",
      });
      expect(info).toHaveAttribute("aria-expanded", "false");
      await user.click(info);
      expect(info).toHaveAttribute("aria-expanded", "true");
      expect(within(panel).getByText(sentence)).toBeVisible();
      // The focus went to the button that took Hide's place, not to the page.
      expect(info).toHaveFocus();
      // The choice is kept: the same tool and model show the tag again, with no Hide button.
      expect(window.localStorage.getItem(AI_LABEL_STORAGE_KEY)).toContain(
        "summary:",
      );
      expect(
        within(panel).queryByRole("button", { name: "Don't show this again" }),
      ).toBeNull();
    } finally {
      window.localStorage.removeItem(AI_LABEL_STORAGE_KEY);
    }
  });

  it("shows the full sentence again for a model the choice was not made for, and describes Hide by the warning", async () => {
    window.localStorage.removeItem(AI_LABEL_STORAGE_KEY);
    // A choice for some other model.
    rememberShortAiLabel("summary", "f".repeat(64));
    try {
      const model = fakeLocalModel({
        sentences: () => [
          {
            text: "FAKE: your potassium is a little high.",
            quote: "Potassium 5.4 mmol/L",
          },
        ],
      });
      renderReader(model);
      await firstPage();
      const user = userEvent.setup();
      await user.click(screen.getByRole("button", { name: "Summary" }));
      const panel = screen.getByRole("region", {
        name: "Summary in plain words",
      });
      const sentence =
        "Written by AI and may be wrong. Check with your doctor.";
      expect(await within(panel).findByText(sentence)).toBeVisible();
      expect(within(panel).queryByText("AI draft")).toBeNull();
      // Hide is described by the warning it hides.
      const hide = within(panel).getByRole("button", {
        name: "Don't show this again",
      });
      expect(hide).toHaveAccessibleDescription(sentence);
    } finally {
      showFullAiLabelAgain();
      window.localStorage.removeItem(AI_LABEL_STORAGE_KEY);
    }
  });

  it("labels every answer with the words of the AI helper notice, in all seven languages", () => {
    // AI_HELPER_NOTICE.md (#169), `aiHelper-resultLabel`: the same words
    // there, in the notice's `resultsBody`, and on every answer here.
    const notice = {
      en: "Written by AI and may be wrong. Check with your doctor.",
      es: "Escrito por IA; puede contener errores. Consulte con su médico.",
      fr: "Écrit par une IA et peut contenir des erreurs. Vérifiez auprès de votre médecin.",
      pl: "Napisane przez AI, może zawierać błędy. Proszę skonsultować się z lekarzem.",
      "pt-BR": "Escrito por IA e pode estar errado. Confira com seu médico.",
      "zh-CN": "由 AI 撰写，可能有误。请向您的医生核实。",
      "zh-TW": "由 AI 撰寫，可能有誤。請向您的醫師確認。",
    };
    for (const locale of LOCALES) {
      expect(translate(locale, "aiHelper.resultLabel"), locale).toBe(
        notice[locale],
      );
    }
  });

  it("shows a sentence's place: its page, the page text open, the words marked", async () => {
    const model = fakeLocalModel({
      sentences: () => [
        {
          text: "FAKE: repeat the test in two weeks.",
          quote: "Repeat in 2 weeks.",
        },
      ],
    });
    renderReader(model);
    await firstPage();
    const user = userEvent.setup();
    await user.click(screen.getByRole("button", { name: "Summary" }));
    await user.click(
      await screen.findByRole("button", { name: "Show me in the document" }),
    );
    await screen.findByRole("img", { name: humanText(/^Page 2 of 2/) });
    const mark = await waitFor(() => {
      const found = document.querySelector(".native-reader-text mark");
      expect(found).not.toBeNull();
      return found as HTMLElement;
    });
    // The page's text starts with spaces the reader trims; the mark moves with it.
    expect(mark).toHaveTextContent(/^Repeat in 2 weeks$/);
    expect(mark).toBeVisible();
    await waitFor(() => expect(mark).toHaveFocus());
    await user.click(screen.getByRole("button", { name: "Previous page" }));
    await firstPage();
    expect(document.querySelector(".native-reader-text mark")).toBeNull();
  });

  it("closes the page text on a page turn, and opens it on the page a summary sentence points to", async () => {
    const model = fakeLocalModel({
      sentences: () => [
        {
          text: "FAKE: repeat the test in two weeks.",
          quote: "Repeat in 2 weeks.",
        },
      ],
    });
    renderReader(model);
    await firstPage();
    const user = userEvent.setup();
    const pageText = () =>
      document.querySelector(
        "details.native-reader-text",
      ) as HTMLDetailsElement;
    await user.click(screen.getByText(humanText("Text on this page")));
    expect(pageText().open).toBe(true);
    expect(await screen.findByText(pageTexts[0])).toBeVisible();
    // A page turn by hand closes the text, as the reader does without the AI
    // helper; one click on "Text on this page" opens it again on the new page.
    await user.click(screen.getByRole("button", { name: "Next page" }));
    await screen.findByRole("img", { name: humanText(/^Page 2 of 2/) });
    await waitFor(() => expect(pageText().open).toBe(false));
    await user.click(screen.getByText(humanText("Text on this page")));
    expect(pageText().open).toBe(true);
    expect(await screen.findByText(pageTexts[1].trim())).toBeVisible();
    await user.click(screen.getByRole("button", { name: "Previous page" }));
    await firstPage();
    await waitFor(() => expect(pageText().open).toBe(false));
    // "Show me in the document" turns to the sentence's page with the text open.
    await user.click(screen.getByRole("button", { name: "Summary" }));
    await user.click(
      await screen.findByRole("button", { name: "Show me in the document" }),
    );
    await screen.findByRole("img", { name: humanText(/^Page 2 of 2/) });
    await waitFor(() => expect(pageText().open).toBe(true));
    const mark = await waitFor(() => {
      const found = document.querySelector(".native-reader-text mark");
      expect(found).not.toBeNull();
      return found as HTMLElement;
    });
    expect(mark).toBeVisible();
  });

  it("asks the model for a summary once, even where React runs effects twice", async () => {
    const model = fakeLocalModel();
    renderReader(model, { strict: true });
    await firstPage();
    await userEvent
      .setup()
      .click(screen.getByRole("button", { name: "Summary" }));
    await screen.findByText(
      "Written by AI and may be wrong. Check with your doctor.",
    );
    expect(model.calls).toHaveLength(1);
  });

  // English only for now: the checks after the model work in English only, so
  // a summary in another language would reach the patient without them.
  it.each(LOCALES.filter((locale) => locale !== "en"))(
    "asks for an English summary and says so in %s, whatever language the app is in",
    async (locale) => {
      const model = fakeLocalModel();
      renderReader(model);
      await firstPage();
      // The page label is English until the language is chosen.
      act(() => setLocaleOverride(locale));
      await userEvent.setup().click(
        screen.getByRole("button", {
          name: translate(locale, "ai.summary.button"),
        }),
      );
      await waitFor(() => expect(model.calls).toHaveLength(1));
      expect(model.calls[0]).toMatchObject({ tool: "summary", lang: "en" });
      const notice = await screen.findByText(
        translate(locale, "ai.summary.englishOnly"),
      );
      expect(notice).toBeVisible();
      expect(translate(locale, "ai.summary.englishOnly")).not.toBe(
        translate("en", "ai.summary.englishOnly"),
      );
      // The words are marked English for a screen reader.
      await waitFor(() =>
        expect(screen.getAllByRole("list")[0]).toHaveAttribute("lang", "en"),
      );
    },
  );

  it("says nothing about the language when the app is in English, and asks for English", async () => {
    const model = fakeLocalModel();
    renderReader(model);
    await firstPage();
    await userEvent
      .setup()
      .click(screen.getByRole("button", { name: "Summary" }));
    await screen.findByText(AI_LABEL);
    expect(model.calls[0]).toMatchObject({ tool: "summary", lang: "en" });
    expect(
      screen.queryByText(translate("en", "ai.summary.englishOnly")),
    ).toBeNull();
  });

  it("keeps the English summary when the app language changes, and still explains in the app's language", async () => {
    const model = fakeLocalModel();
    renderReader(model);
    await firstPage();
    const user = userEvent.setup();
    await user.click(screen.getByRole("button", { name: "Summary" }));
    await screen.findByText(AI_LABEL);
    act(() => setLocaleOverride("fr"));
    expect(
      await screen.findByText(translate("fr", "ai.summary.englishOnly")),
    ).toBeVisible();
    // No second summary was asked for by the change of language.
    expect(model.calls.filter((call) => call.tool === "summary")).toHaveLength(
      1,
    );
    await user.click(
      screen.getByRole("button", { name: translate("fr", "ai.explain.title") }),
    );
    await user.type(
      screen.getByRole("textbox", { name: translate("fr", "ai.explain.box") }),
      "potassium",
    );
    await user.click(
      screen.getByRole("button", {
        name: translate("fr", "ai.explain.submit"),
      }),
    );
    await waitFor(() =>
      expect(model.calls.filter((call) => call.tool === "explain")).toEqual([
        expect.objectContaining({ tool: "explain", lang: "fr" }),
      ]),
    );
  });

  it("keeps a new summary and a new explanation with the document, by the id the model kept each under", async () => {
    const model = fakeLocalModel();
    const { kept, saved, saves } = fakeKept([], model);
    renderReader(model, { kept });
    await firstPage();
    const user = userEvent.setup();
    await user.click(screen.getByRole("button", { name: "Summary" }));
    await screen.findByText(AI_LABEL);
    await waitFor(() => expect(kept.save).toHaveBeenCalledTimes(1));
    // Asked to keep it for this document; saved by its id, with the
    // sentences' source places and nothing else.
    expect(model.kept[0]).toEqual({
      keptId: "FAKE-kept-1",
      recordId: "FAKE-record",
      tool: "summary",
      lang: "en",
    });
    expect(saves[0].keptId).toBe("FAKE-kept-1");
    expect(saves[0].sources).toHaveLength(
      screen.getAllByRole("listitem").length,
    );
    expect(saved[0].input).toEqual({ tool: "summary", lang: "en" });
    await user.click(screen.getByRole("button", { name: "Explain a term" }));
    await user.type(screen.getByLabelText("Word or phrase"), "potassium");
    await user.click(screen.getByRole("button", { name: "Explain" }));
    await waitFor(() => expect(kept.save).toHaveBeenCalledTimes(2));
    expect(saves[1]).toEqual({ keptId: "FAKE-kept-2" });
    expect(saved[1].input).toMatchObject({
      tool: "explain",
      term: "potassium",
    });
    expect(screen.queryByRole("alert")).toBeNull();
  });

  it("asks the model once and keeps one answer when Summary opens, though React runs its effect twice (StrictMode)", async () => {
    const model = fakeLocalModel();
    const { kept } = fakeKept([], model);
    renderReader(model, { kept, strict: true });
    await firstPage();
    const user = userEvent.setup();
    const asked = () =>
      model.calls.filter((call) => call.tool === "summary").length;
    // One model call and one kept answer for one opening of the panel, though StrictMode runs its
    // effect twice. NOT a pin of the `startedFor` guard on its own: with that check dropped this
    // still passes (the fake model is not asked twice by the second run), and opening the panel
    // again asks again by design when nothing readable was kept. The property pinned is the
    // outcome, not the guard.
    await user.click(screen.getByRole("button", { name: "Summary" }));
    await screen.findByText(AI_LABEL);
    await waitFor(() => expect(kept.save).toHaveBeenCalledTimes(1));
    await new Promise((resolve) => setTimeout(resolve, 400));
    expect(asked()).toBe(1);
    expect(kept.save).toHaveBeenCalledTimes(1);
    // A second press is a toggle (it closes the panel), not a second request.
    await user.click(screen.getByRole("button", { name: "Summary" }));
    expect(asked()).toBe(1);
  });

  it("shows the summary the vault kept, asks no model, and summarizes again on request", async () => {
    const model = fakeLocalModel();
    const { kept } = fakeKept(
      [
        {
          input: { tool: "summary", lang: "en" },
          content: JSON.stringify({
            tool: "summary",
            sentences: [
              {
                text: "FAKE: kept earlier.",
                quote: "FAKE text on page 2",
                source: null,
              },
            ],
            model: { name: "FAKE older model", sha256: "cd".repeat(32) },
            lang: "en",
            createdAt: Date.UTC(2026, 9, 1),
            partial: true,
            lastPage: 4,
            pagesMissing: true,
          }),
        },
      ],
      model,
    );
    renderReader(model, { kept });
    await firstPage();
    const user = userEvent.setup();
    await user.click(screen.getByRole("button", { name: "Summary" }));
    expect(await screen.findByText("FAKE: kept earlier.")).toBeVisible();
    expect(screen.getByText(AI_LABEL)).toBeVisible();
    expect(screen.getByText(humanText(/FAKE older model/))).toBeVisible();
    expect(model.calls).toHaveLength(0);
    // A kept summary keeps its own notices: incomplete coverage stays clear
    // even after the answer is read back from the vault.
    expect(
      screen.getByText("This summary uses only part of the document’s text."),
    ).toBeVisible();
    expect(
      screen.getByText(
        "Some pages could not be read in full, so this summary may leave parts out.",
      ),
    ).toBeVisible();
    await user.click(screen.getByRole("button", { name: "Summarize again" }));
    await screen.findByText(humanText(/FAKE test model/));
    expect(model.calls).toHaveLength(1);
    expect(screen.queryByText("FAKE: kept earlier.")).toBeNull();
    expect(kept.save).toHaveBeenCalledTimes(1);
  });

  it("says when an answer could not be kept, and keeps showing it", async () => {
    const { kept } = fakeKept();
    (kept.save as ReturnType<typeof vi.fn>).mockRejectedValue(
      new Error("FAKE: disk full"),
    );
    renderReader(fakeLocalModel(), { kept });
    await firstPage();
    await userEvent
      .setup()
      .click(screen.getByRole("button", { name: "Summary" }));
    expect(await screen.findByRole("alert")).toHaveTextContent(
      "myCarlos could not keep this answer with the document. It is still shown here.",
    );
    expect(screen.getByText(AI_LABEL)).toBeVisible();
  });

  it("names a defensive summary size refusal without hiding the answer or claiming it saved", async () => {
    const { kept } = fakeKept();
    (kept.save as ReturnType<typeof vi.fn>).mockRejectedValue({
      code: "aiSummaryTooLarge",
    });
    renderReader(fakeLocalModel(), { kept });
    await firstPage();
    await userEvent
      .setup()
      .click(screen.getByRole("button", { name: "Summary" }));
    expect(await screen.findByRole("alert")).toHaveTextContent(
      "The complete summary is too large. No new summary was saved.",
    );
    expect(screen.getByText(AI_LABEL)).toBeVisible();
  });

  it("says when the document already keeps the most answers it can, and keeps showing the new one", async () => {
    const { kept } = fakeKept();
    (kept.save as ReturnType<typeof vi.fn>).mockRejectedValue({
      code: "ai_results_full",
      messageKey: "ai.keepFull",
      message: "the document keeps the most AI answers it can",
    });
    renderReader(fakeLocalModel(), { kept });
    await firstPage();
    await userEvent
      .setup()
      .click(screen.getByRole("button", { name: "Summary" }));
    expect(await screen.findByRole("alert")).toHaveTextContent(
      "This document already keeps the most AI answers it can. New answers are shown but not kept.",
    );
    expect(screen.getByText(AI_LABEL)).toBeVisible();
  });

  it.each([
    ["the panel is closed", "close"],
    ["the panel switches to Explain", "explain"],
    ["the reader closes", "reader"],
  ] as const)(
    "stops the document's text read when %s before it ends, and asks no model",
    async (_case, how) => {
      const model = fakeLocalModel();
      let finish: (text: ReturnType<typeof fakeDocumentText>) => void = () =>
        undefined;
      const { loadText, cancelText, unmount } = renderReader(model, {
        loadText: () =>
          new Promise((resolve) => {
            finish = resolve;
          }),
      });
      await firstPage();
      const user = userEvent.setup();
      await user.click(screen.getByRole("button", { name: "Summary" }));
      await waitFor(() => expect(loadText).toHaveBeenCalledTimes(1));
      expect(cancelText).not.toHaveBeenCalled();
      if (how === "close")
        await user.click(screen.getByRole("button", { name: "Summary" }));
      else if (how === "explain")
        await user.click(
          screen.getByRole("button", { name: "Explain a term" }),
        );
      else unmount();
      expect(cancelText).toHaveBeenCalledTimes(1);
      // A text that still arrives is dropped: no model is asked for it.
      finish(fakeDocumentText(pageTexts));
      await new Promise((resolve) => setTimeout(resolve, 0));
      expect(model.calls).toEqual([]);
      expect(
        screen.queryByText(
          "Written by AI and may be wrong. Check with your doctor.",
        ),
      ).toBeNull();
    },
  );

  it.each([false, true])(
    "stops nothing once the text is read (StrictMode %s)",
    async (strict) => {
      const { cancelText, unmount } = renderReader(fakeLocalModel(), {
        strict,
      });
      await firstPage();
      const user = userEvent.setup();
      await user.click(screen.getByRole("button", { name: "Summary" }));
      await screen.findByText(
        "Written by AI and may be wrong. Check with your doctor.",
      );
      await user.click(screen.getByRole("button", { name: "Summary" }));
      unmount();
      expect(cancelText).not.toHaveBeenCalled();
    },
  );

  it("stops no text read for a model that isn't installed", async () => {
    const { loadText, cancelText, unmount } = renderReader(notInstalledModel);
    await firstPage();
    await userEvent
      .setup()
      .click(screen.getByRole("button", { name: "Summary" }));
    await screen.findByText("The AI helper isn't on this device yet");
    unmount();
    expect(loadText).not.toHaveBeenCalled();
    expect(cancelText).not.toHaveBeenCalled();
  });

  it("stops the model's answer when the panel closes while it writes, and says nothing", async () => {
    const model = fakeLocalModel();
    let asked = false;
    model.summarize = () => {
      asked = true;
      return new Promise(() => undefined);
    };
    const { cancelText } = renderReader(model);
    await firstPage();
    const user = userEvent.setup();
    const summary = screen.getByRole("button", { name: "Summary" });
    await user.click(summary);
    await waitFor(() => expect(asked).toBe(true));
    expect(model.cancels).toBe(0);
    await user.click(summary);
    expect(model.cancels).toBe(1);
    // The text was read by then: only the model is stopped.
    expect(cancelText).not.toHaveBeenCalled();
    expect(screen.queryByRole("alert")).toBeNull();
  });

  it("stops nothing once the answer is written", async () => {
    const model = fakeLocalModel();
    const { unmount } = renderReader(model);
    await firstPage();
    await userEvent
      .setup()
      .click(screen.getByRole("button", { name: "Summary" }));
    await screen.findByText(
      "Written by AI and may be wrong. Check with your doctor.",
    );
    unmount();
    expect(model.cancels).toBe(0);
  });

  it("says nothing when the answer was stopped elsewhere, as by the lock", async () => {
    const model = fakeLocalModel();
    model.summarize = async () => {
      throw new ModelCancelled();
    };
    renderReader(model);
    await firstPage();
    await userEvent
      .setup()
      .click(screen.getByRole("button", { name: "Summary" }));
    const panel = screen.getByRole("region", {
      name: "Summary in plain words",
    });
    await waitFor(() => expect(panel).toHaveAttribute("aria-busy", "false"));
    expect(screen.queryByRole("alert")).toBeNull();
    expect(
      screen.queryByText(
        "Written by AI and may be wrong. Check with your doctor.",
      ),
    ).toBeNull();
  });

  it.each([
    [{ state: "damaged" } as const],
    [{ state: "unsupported", reason: "platform" } as const],
  ])("leads to Preferences when the model is %j", async (status) => {
    const model = fakeLocalModel({ status });
    const { onOpenPreferences, loadText } = renderReader(model);
    await firstPage();
    const user = userEvent.setup();
    await user.click(screen.getByRole("button", { name: "Summary" }));
    const panel = screen.getByRole("region", {
      name: "Summary in plain words",
    });
    expect(
      await within(panel).findByText("The AI helper isn't on this device yet"),
    ).toBeVisible();
    await user.click(
      within(panel).getByRole("button", {
        name: "Open AI helper settings",
      }),
    );
    expect(onOpenPreferences).toHaveBeenCalledTimes(1);
    expect(loadText).not.toHaveBeenCalled();
    expect(model.calls).toEqual([]);
  });

  it("warns when the model could not cover every page", async () => {
    renderReader(fakeLocalModel({ lastPage: () => 0 }));
    await firstPage();
    await userEvent
      .setup()
      .click(screen.getByRole("button", { name: "Summary" }));
    expect(
      await screen.findByText(
        "This summary uses only part of the document’s text.",
      ),
    ).toBeVisible();
  });

  it("takes no longer term than the native side accepts, typed or pasted", async () => {
    renderReader(fakeLocalModel());
    await firstPage();
    const user = userEvent.setup();
    await user.click(screen.getByRole("button", { name: "Explain a term" }));
    const box = screen.getByRole("textbox", { name: "Word or phrase" });
    expect(box).toHaveAttribute("maxLength", "200");
    await user.click(box);
    await user.paste("x".repeat(250));
    expect((box as HTMLInputElement).value).toHaveLength(200);
  });

  it("opens a tool only once the app lets it, and closing never waits", async () => {
    const model = fakeLocalModel();
    const opens: (() => void)[] = [];
    const beforeFirstUse = vi.fn((open: () => void) => {
      opens.push(open);
    });
    const { loadText } = renderReader(model, { beforeFirstUse });
    await firstPage();
    const user = userEvent.setup();
    const summary = screen.getByRole("button", { name: "Summary" });
    await user.click(summary);
    expect(beforeFirstUse).toHaveBeenCalledTimes(1);
    expect(summary).toHaveAttribute("aria-expanded", "false");
    expect(
      screen.queryByRole("region", { name: "Summary in plain words" }),
    ).toBeNull();
    expect(loadText).not.toHaveBeenCalled();
    expect(model.calls).toEqual([]);

    act(() => opens[0]());
    await screen.findByText(
      "Written by AI and may be wrong. Check with your doctor.",
    );
    expect(model.calls).toHaveLength(1);
    // Closing the open tool does not ask.
    await user.click(summary);
    expect(beforeFirstUse).toHaveBeenCalledTimes(1);
    expect(
      screen.queryByRole("region", { name: "Summary in plain words" }),
    ).toBeNull();
  });

  it("says in its status that the summary, and then the explanation, is ready", async () => {
    renderReader(fakeLocalModel());
    await firstPage();
    const user = userEvent.setup();
    await user.click(screen.getByRole("button", { name: "Summary" }));
    const summaryPanel = screen.getByRole("region", {
      name: "Summary in plain words",
    });
    await waitFor(() =>
      expect(within(summaryPanel).getByRole("status")).toHaveTextContent(
        "The summary is ready.",
      ),
    );
    await user.click(screen.getByRole("button", { name: "Explain a term" }));
    const explainPanel = screen.getByRole("region", { name: "Explain a term" });
    expect(within(explainPanel).getByRole("status")).toHaveTextContent("");
    await user.type(
      within(explainPanel).getByRole("textbox", { name: "Word or phrase" }),
      "potassium",
    );
    await user.click(
      within(explainPanel).getByRole("button", { name: "Explain" }),
    );
    await waitFor(() =>
      expect(within(explainPanel).getByRole("status")).toHaveTextContent(
        "The explanation is ready.",
      ),
    );
  });

  /** The minute counter's interval starts in an effect, and the "working…" text can be in the page
   * before that effect has run (it showed on a loaded machine: the clock moved on, the interval was
   * only started afterwards, and the count stayed at 0). Let the effect run and take one tick (15 s)
   * before any minutes are counted, and check that a timer is there. */
  const startCounting = async () => {
    await act(async () => undefined);
    await act(async () => vi.advanceTimersByTime(15_000));
    expect(vi.getTimerCount()).toBeGreaterThan(0);
  };

  it("says a summary can take a few minutes, with a bar that has no number until the helper reports, outside its status", async () => {
    vi.useFakeTimers({ shouldAdvanceTime: true });
    try {
      const model = fakeLocalModel();
      const written = model.summarize.bind(model);
      let release!: () => void;
      model.summarize = async (...args) => {
        await new Promise<void>((resolve) => (release = resolve));
        return written(...args);
      };
      renderReader(model);
      await firstPage();
      const user = userEvent.setup({ advanceTimers: vi.advanceTimersByTime });
      await user.click(screen.getByRole("button", { name: "Summary" }));
      const panel = screen.getByRole("region", {
        name: "Summary in plain words",
      });
      const status = within(panel).getByRole("status");
      await waitFor(() =>
        expect(status).toHaveTextContent("The AI helper is working…"),
      );
      expect(
        within(panel).getByText(
          "This can take a few minutes. You can keep reading the letter.",
        ),
      ).toBeVisible();
      expect(within(panel).getByRole("progressbar")).not.toHaveAttribute(
        "value",
      );
      // No count of minutes for a summary: the helper's own numbers, or
      // nothing (the "Working for" line is Explain's).
      await act(async () => vi.advanceTimersByTime(3 * 60_000));
      expect(within(panel).queryByText(/so far|minutes? left/)).toBeNull();
      // A screen reader is told the work once, not each minute.
      expect(status).toHaveTextContent(/^The AI helper is working…$/);
      // The bar goes once the answer is written.
      await act(async () => release());
      await waitFor(() =>
        expect(status).toHaveTextContent("The summary is ready."),
      );
      expect(within(panel).queryByRole("progressbar")).toBeNull();
      expect(within(panel).queryByText(/few minutes|so far/)).toBeNull();
    } finally {
      vi.useRealTimers();
    }
  });

  it("counts an explanation's minutes too, without the long-document note", async () => {
    vi.useFakeTimers({ shouldAdvanceTime: true });
    try {
      const model = fakeLocalModel();
      model.explain = () => new Promise(() => undefined);
      renderReader(model);
      await firstPage();
      const user = userEvent.setup({ advanceTimers: vi.advanceTimersByTime });
      await user.click(screen.getByRole("button", { name: "Explain a term" }));
      const panel = screen.getByRole("region", { name: "Explain a term" });
      await user.type(
        within(panel).getByRole("textbox", { name: "Word or phrase" }),
        "potassium",
      );
      await user.click(within(panel).getByRole("button", { name: "Explain" }));
      await waitFor(() =>
        expect(within(panel).getByRole("status")).toHaveTextContent(
          "The AI helper is working…",
        ),
      );
      await startCounting();
      await act(async () => vi.advanceTimersByTime(105_000));
      expect(
        within(panel).getByText(humanText("Working for 2 minutes so far.")),
      ).toBeVisible();
      expect(within(panel).queryByText(/several minutes/)).toBeNull();
    } finally {
      vi.useRealTimers();
    }
  });

  it("says an answer is ready once: not for one read back from the vault, nor again on coming back to it", async () => {
    const model = fakeLocalModel();
    // A summary the vault kept earlier, in English.
    const { kept } = fakeKept(
      [
        {
          input: { tool: "summary", lang: "en" },
          content: JSON.stringify({
            tool: "summary",
            sentences: [
              {
                text: "FAKE: kept earlier.",
                quote: "FAKE text on page 2",
                source: null,
              },
            ],
            model: { name: "FAKE older model", sha256: "cd".repeat(32) },
            lang: "en",
            createdAt: Date.UTC(2026, 9, 1),
            partial: false,
            lastPage: 2,
            pagesMissing: false,
          }),
        },
      ],
      model,
    );
    renderReader(model, { kept });
    await firstPage();
    const user = userEvent.setup();
    const summaryTool = screen.getByRole("button", { name: "Summary" });
    const summaryStatus = () =>
      within(
        screen.getByRole("region", { name: "Summary in plain words" }),
      ).getByRole("status");
    await user.click(summaryTool);
    expect(await screen.findByText("FAKE: kept earlier.")).toBeVisible();
    // Read back, not new: nothing is read out.
    expect(summaryStatus()).toBeEmptyDOMElement();
    // To Explain and back: still the kept summary, still nothing new.
    await user.click(screen.getByRole("button", { name: "Explain a term" }));
    await user.click(summaryTool);
    expect(await screen.findByText("FAKE: kept earlier.")).toBeVisible();
    expect(summaryStatus()).toBeEmptyDOMElement();
    expect(model.calls).toHaveLength(0);
    // A new answer is said.
    await user.click(screen.getByRole("button", { name: "Summarize again" }));
    await waitFor(() =>
      expect(summaryStatus()).toHaveTextContent("The summary is ready."),
    );
    expect(model.calls).toHaveLength(1);
  });

  it("does not say an earlier explanation is ready when the next one fails", async () => {
    const model = fakeLocalModel();
    const explained = model.explain;
    let asked = 0;
    model.explain = async (...args) => {
      asked += 1;
      if (asked > 1) throw new Error("FAKE: the model failed");
      return explained(...args);
    };
    renderReader(model);
    await firstPage();
    const user = userEvent.setup();
    await user.click(screen.getByRole("button", { name: "Explain a term" }));
    const explainPanel = screen.getByRole("region", { name: "Explain a term" });
    const box = within(explainPanel).getByRole("textbox", {
      name: "Word or phrase",
    });
    const ask = within(explainPanel).getByRole("button", { name: "Explain" });
    await user.type(box, "potassium");
    await user.click(ask);
    await waitFor(() =>
      expect(within(explainPanel).getByRole("status")).toHaveTextContent(
        "The explanation is ready.",
      ),
    );
    await user.clear(box);
    await user.type(box, "creatinine");
    await user.click(ask);
    await within(explainPanel).findByRole("alert");
    expect(within(explainPanel).getByRole("status")).toHaveTextContent("");
  });

  it("warns that coverage is incomplete when a page failed", async () => {
    // Pages 1, 2 and 4 read, page 3 refused, and the rest left out.
    renderReader(fakeLocalModel(), {
      loadText: async () =>
        fakeDocumentText(
          [...pageTexts, "FAKE page three", "FAKE page four"],
          true,
          {
            failedPages: [2],
          },
        ),
    });
    await firstPage();
    await userEvent
      .setup()
      .click(screen.getByRole("button", { name: "Summary" }));
    expect(
      await screen.findByText(
        "This summary uses only part of the document’s text.",
      ),
    ).toBeVisible();
  });

  it("warns when only part of a long document was summarized", async () => {
    renderReader(fakeLocalModel(), {
      loadText: async () => fakeDocumentText(pageTexts, true),
    });
    await firstPage();
    await userEvent
      .setup()
      .click(screen.getByRole("button", { name: "Summary" }));
    expect(
      await screen.findByText(
        "This summary uses only part of the document’s text.",
      ),
    ).toBeVisible();
  });

  it("keeps the partial notice for a saved summary with sparse head and tail sources", async () => {
    const model = fakeLocalModel();
    const { kept } = fakeKept(
      [
        {
          input: { tool: "summary", lang: "en" },
          content: JSON.stringify({
            tool: "summary",
            sentences: [
              {
                text: "FAKE: head source.",
                quote: "FAKE head text",
                source: { page: 0, start: 0, end: 14 },
              },
              {
                text: "FAKE: tail source.",
                quote: "FAKE tail text",
                source: { page: 17, start: 0, end: 14 },
              },
            ],
            model: { name: "FAKE sparse model", sha256: "cd".repeat(32) },
            lang: "en",
            createdAt: Date.UTC(2026, 9, 1),
            partial: true,
            lastPage: 18,
            pagesMissing: false,
          }),
        },
      ],
      model,
    );
    renderReader(model, { kept });
    await firstPage();
    await userEvent
      .setup()
      .click(screen.getByRole("button", { name: "Summary" }));

    expect(await screen.findByText("FAKE: head source.")).toBeVisible();
    expect(screen.getByText("FAKE: tail source.")).toBeVisible();
    expect(
      screen.getByText("This summary uses only part of the document’s text."),
    ).toBeVisible();
    expect(model.calls).toHaveLength(0);
  });

  it.each([
    ["a page with no text", fakeDocumentText([pageTexts[0], ""])],
    ["a page cut short", fakeDocumentText(pageTexts, false, { cutPages: [1] })],
    [
      "a page not read",
      fakeDocumentText(pageTexts, false, { failedPages: [0] }),
    ],
  ])("says a summary may leave parts out, with %s", async (_case, text) => {
    renderReader(fakeLocalModel(), { loadText: async () => text });
    await firstPage();
    await userEvent
      .setup()
      .click(screen.getByRole("button", { name: "Summary" }));
    expect(
      await screen.findByText(
        "Some pages could not be read in full, so this summary may leave parts out.",
      ),
    ).toBeVisible();
  });

  it("says a document with no text can't be summarized, and asks no model", async () => {
    const model = fakeLocalModel();
    renderReader(model, { loadText: async () => fakeDocumentText(["", " "]) });
    await firstPage();
    await userEvent
      .setup()
      .click(screen.getByRole("button", { name: "Summary" }));
    expect(
      await screen.findByText(
        "myCarlos could not read any text in this document, so it can't summarize it. It may be a scan.",
      ),
    ).toBeVisible();
    expect(model.calls).toEqual([]);
  });

  it("says when the AI helper could not finish", async () => {
    const model = fakeLocalModel();
    model.summarize = async () => {
      throw new Error("FAKE failure");
    };
    renderReader(model);
    await firstPage();
    await userEvent
      .setup()
      .click(screen.getByRole("button", { name: "Summary" }));
    expect(await screen.findByRole("alert")).toHaveTextContent(
      "The AI helper could not finish. Try again.",
    );
  });

  // Refused as the native side refuses (lib.rs ai_error): a code and the key
  // of its words, passed on by the real bridge.
  const refusingModel = (
    code: string,
    messageKey?: string,
    extra: Record<string, unknown> = {},
  ) => {
    const refusal = {
      code,
      message: "FAKE native words",
      ...(messageKey === undefined ? {} : { messageKey }),
      ...extra,
    };
    return nativeLocalModel({
      aiModelStatus: async () => ({ state: "installed", model: FAKE_MODEL }),
      aiSummarize: () => Promise.reject(refusal),
      aiExplain: () => Promise.reject(refusal),
      aiCancel: async () => undefined,
    });
  };
  const OWN_WORDS = [
    [
      "aiStorage",
      "ai.error.storage",
      "The AI helper's model could not be read from this device. Try again. If it keeps happening, remove the model in Settings, under AI helper, and add it again.",
    ],
    [
      "aiMemory",
      "ai.error.memory",
      "There isn't enough free memory for the AI helper right now. Close some other programs, then try again.",
    ],
    [
      "aiBusy",
      "ai.error.busy",
      "The AI helper's model is being added or removed. Try again when that is done.",
    ],
  ] as const;

  it("names a complete-summary size refusal at generation without relying on server prose", async () => {
    renderReader(refusingModel("aiSummaryTooLarge", "ai.failed"));
    await firstPage();
    await userEvent
      .setup()
      .click(screen.getByRole("button", { name: "Summary" }));
    expect((await screen.findByRole("alert")).textContent).toBe(
      "The complete summary is too large. No new summary was saved.",
    );
  });

  it.each(OWN_WORDS)(
    "says what stopped a summary refused with %s, in its own words",
    async (code, messageKey, words) => {
      renderReader(refusingModel(code, messageKey));
      await firstPage();
      await userEvent
        .setup()
        .click(screen.getByRole("button", { name: "Summary" }));
      expect((await screen.findByRole("alert")).textContent).toBe(words);
    },
  );

  it.each(OWN_WORDS)(
    "says what stopped an explanation refused with %s, in its own words",
    async (code, messageKey, words) => {
      renderReader(refusingModel(code, messageKey));
      await firstPage();
      const user = userEvent.setup();
      await user.click(screen.getByRole("button", { name: "Explain a term" }));
      await user.type(
        screen.getByRole("textbox", { name: "Word or phrase" }),
        "eGFR",
      );
      await user.click(screen.getByRole("button", { name: "Explain" }));
      expect((await screen.findByRole("alert")).textContent).toBe(words);
    },
  );

  // The code alone picks the words: not the key a refusal carries, nor its
  // message.
  it.each([
    ["aiStorage", "ai.failed", OWN_WORDS[0][2]],
    ["aiStorage", undefined, OWN_WORDS[0][2]],
    ["aiMemory", "ai.error.storage", OWN_WORDS[1][2]],
  ] as const)(
    "says the words of %s whatever key the refusal carries (%s)",
    async (code, messageKey, words) => {
      renderReader(refusingModel(code, messageKey));
      await firstPage();
      await userEvent
        .setup()
        .click(screen.getByRole("button", { name: "Summary" }));
      const alert = await screen.findByRole("alert");
      expect(alert.textContent).toBe(words);
      expect(alert.textContent).not.toContain("FAKE native words");
    },
  );

  // After the patient has run the speed check (#305), a summary says how long it may take on this
  // computer, when that is long enough to matter; before it, or with numbers that are not rates,
  // it says nothing about time.
  it.each([
    [{ promptMilliTps: 10_000, answerMilliTps: 2_500 }, true],
    [{ promptMilliTps: 5_000_000, answerMilliTps: 5_000_000 }, false],
    [null, false],
    [{ promptMilliTps: "fast", answerMilliTps: 1 }, false],
  ])(
    "says how long a summary may take only when it was measured and is long (%j)",
    async (speed, shown) => {
      renderReader(
        nativeLocalModel({
          aiModelStatus: async () => ({
            state: "installed",
            model: FAKE_MODEL,
            capacity: { contextTokens: 8192, documentTokens: 6510 },
          }),
          aiSummarize: () => new Promise(() => undefined),
          aiExplain: () => new Promise(() => undefined),
          aiCancel: async () => undefined,
          aiModelSpeed: async () => speed,
        }),
      );
      await firstPage();
      await userEvent
        .setup()
        .click(screen.getByRole("button", { name: "Summary" }));
      // Fluent wraps a number in isolation marks (U+2068, U+2069).
      const note =
        /On this computer, this may take up to about \u2068?\d+\u2069? min\./;
      if (shown) expect(await screen.findByText(note)).toBeVisible();
      else {
        await screen.findByRole("progressbar");
        await new Promise((resolve) => setTimeout(resolve, 50));
        expect(screen.queryByText(note)).toBeNull();
      }
    },
  );

  // The speed is asked before the model is: a panel closed meanwhile starts nothing (#305).
  it("starts no summary when the panel is closed while the speed is being asked", async () => {
    let release: (value: unknown) => void = () => {};
    const aiSummarize = vi.fn(() => new Promise<never>(() => undefined));
    const { unmount } = renderReader(
      nativeLocalModel({
        aiModelStatus: async () => ({
          state: "installed",
          model: FAKE_MODEL,
          capacity: { contextTokens: 8192, documentTokens: 6510 },
        }),
        aiSummarize,
        aiExplain: () => new Promise(() => undefined),
        aiCancel: async () => undefined,
        aiModelSpeed: () =>
          new Promise((resolve) => {
            release = resolve;
          }),
      }),
    );
    await firstPage();
    await userEvent
      .setup()
      .click(screen.getByRole("button", { name: "Summary" }));
    await screen.findByRole("progressbar");
    unmount();
    release({ promptMilliTps: 10_000, answerMilliTps: 2_500 });
    await new Promise((resolve) => setTimeout(resolve, 50));
    expect(aiSummarize).not.toHaveBeenCalled();
  });

  it("says a document this long may not finish when the estimate is past the answer limit", async () => {
    renderReader(
      nativeLocalModel({
        aiModelStatus: async () => ({
          state: "installed",
          model: FAKE_MODEL,
          capacity: { contextTokens: 8192, documentTokens: 6510 },
        }),
        aiSummarize: () => new Promise(() => undefined),
        aiExplain: () => new Promise(() => undefined),
        aiCancel: async () => undefined,
        aiModelSpeed: async () => ({
          promptMilliTps: 500,
          answerMilliTps: 200,
        }),
      }),
    );
    await firstPage();
    await userEvent
      .setup()
      .click(screen.getByRole("button", { name: "Summary" }));
    expect(
      await screen.findByText(/a document this long may not finish/),
    ).toBeVisible();
  });

  // The refusal for memory says how much is needed and how much is free (#305): the need rounded
  // up and the free amount rounded down, so it never claims to be closer to enough than it is.
  it("says how much memory is needed and how much is free", async () => {
    renderReader(
      refusingModel("aiMemory", "ai.error.memory", {
        memory: { neededBytes: 3_641_000_000, availableBytes: 1_949_999_999 },
      }),
    );
    await firstPage();
    await userEvent
      .setup()
      .click(screen.getByRole("button", { name: "Summary" }));
    expect(await screen.findByRole("alert")).toHaveHumanTextContent(
      "There isn't enough free memory for the AI helper right now. It needs about 3.7 GB free and 1.9 GB is free. Close some other programs, then try again.",
    );
  });

  it("says so when this computer could not say how much is free", async () => {
    renderReader(
      refusingModel("aiMemory", "ai.error.memory", {
        memory: { neededBytes: 3_600_000_000 },
      }),
    );
    await firstPage();
    await userEvent
      .setup()
      .click(screen.getByRole("button", { name: "Summary" }));
    expect(await screen.findByRole("alert")).toHaveHumanTextContent(
      "There isn't enough free memory for the AI helper right now. It needs about 3.6 GB free, and this computer could not say how much is free. Close some other programs, then try again.",
    );
  });

  it("says the numbers in the language chosen after the refusal", async () => {
    renderReader(
      refusingModel("aiMemory", "ai.error.memory", {
        memory: { neededBytes: 3_600_000_000, availableBytes: 2_000_000_000 },
      }),
    );
    await firstPage();
    await userEvent
      .setup()
      .click(screen.getByRole("button", { name: "Summary" }));
    await screen.findByRole("alert");
    act(() => setLocaleOverride("fr"));
    expect(screen.getByRole("alert")).toHaveHumanTextContent(
      "Il lui faut environ 3,6 Go de mémoire libre; il en reste 2,0 Go.",
    );
  });

  it("keeps another refusal's own words even when it carries a stray memory field", async () => {
    renderReader(
      refusingModel("aiBusy", "ai.error.busy", {
        memory: { neededBytes: 3_600_000_000, availableBytes: 1_000_000_000 },
      }),
    );
    await firstPage();
    await userEvent
      .setup()
      .click(screen.getByRole("button", { name: "Summary" }));
    const alert = await screen.findByRole("alert");
    expect(alert.textContent).toBe(OWN_WORDS[2][2]);
    expect(alert.textContent).not.toContain("GB");
  });

  it("ignores numbers that are not numbers", async () => {
    renderReader(
      refusingModel("aiMemory", "ai.error.memory", {
        memory: { neededBytes: "lots", availableBytes: -1 },
      }),
    );
    await firstPage();
    await userEvent
      .setup()
      .click(screen.getByRole("button", { name: "Summary" }));
    expect((await screen.findByRole("alert")).textContent).toBe(
      OWN_WORDS[1][2],
    );
  });

  it("says a refusal's own words in the language chosen after it", async () => {
    renderReader(refusingModel("aiMemory", "ai.error.memory"));
    await firstPage();
    const user = userEvent.setup();
    await user.click(screen.getByRole("button", { name: "Explain a term" }));
    await user.type(
      screen.getByRole("textbox", { name: "Word or phrase" }),
      "eGFR",
    );
    await user.click(screen.getByRole("button", { name: "Explain" }));
    expect((await screen.findByRole("alert")).textContent).toBe(
      OWN_WORDS[1][2],
    );
    act(() => setLocaleOverride("fr"));
    expect(screen.getByRole("alert")).toHaveHumanTextContent(
      "Il n’y a pas assez de mémoire libre pour l’assistant IA en ce moment. Fermez d’autres programmes, puis réessayez.",
    );
  });

  // Only these codes choose the words: any other refusal, even one naming
  // other words, says the helper could not finish.
  it.each([
    ["aiFailed", "ai.failed"],
    ["invalid", "ai.error.storage"],
  ])(
    "says the helper could not finish when refused with %s",
    async (code, messageKey) => {
      renderReader(refusingModel(code, messageKey));
      await firstPage();
      await userEvent
        .setup()
        .click(screen.getByRole("button", { name: "Summary" }));
      expect((await screen.findByRole("alert")).textContent).toBe(
        "The AI helper could not finish. Try again.",
      );
    },
  );

  it("explains words selected in the page text, with their sentence", async () => {
    const model = fakeLocalModel({ explanation: "FAKE: a salt in the blood." });
    renderReader(model);
    await firstPage();
    const user = userEvent.setup();
    await user.click(screen.getByText(humanText("Text on this page")));
    const text = await screen.findByText(pageTexts[0]);
    const range = document.createRange();
    const at = pageTexts[0].indexOf("Potassium");
    range.setStart(text.firstChild!, at);
    range.setEnd(text.firstChild!, at + "Potassium".length);
    document.getSelection()!.removeAllRanges();
    document.getSelection()!.addRange(range);
    await new Promise((resolve) => setTimeout(resolve, 0));

    await user.click(screen.getByRole("button", { name: "Explain a term" }));
    const box = await screen.findByRole("textbox", { name: "Word or phrase" });
    expect(box).toHaveValue("Potassium");
    expect(box).toHaveAccessibleDescription(
      "Select words under “Text on this page”, or type them here.",
    );
    await user.click(screen.getByRole("button", { name: "Explain" }));
    const panel = screen.getByRole("region", { name: "Explain a term" });
    expect(
      await within(panel).findByText("FAKE: a salt in the blood."),
    ).toBeVisible();
    expect(
      within(panel).getByText(
        "Written by AI and may be wrong. Check with your doctor.",
      ),
    ).toBeVisible();
    expect(model.calls).toEqual([
      {
        tool: "explain",
        lang: "en",
        input: "Potassium\nPotassium 5.4 mmol/L, a little high.",
      },
    ]);
  });

  it("explains a typed term too, and asks for one first", async () => {
    const model = fakeLocalModel();
    renderReader(model);
    await firstPage();
    const user = userEvent.setup();
    await user.click(screen.getByRole("button", { name: "Explain a term" }));
    const explain = screen.getByRole("button", { name: "Explain" });
    expect(explain).toBeDisabled();
    await user.type(
      screen.getByRole("textbox", { name: "Word or phrase" }),
      "eGFR",
    );
    await user.click(explain);
    expect(await screen.findByText("FAKE explanation of eGFR.")).toBeVisible();
    expect(model.calls[0]).toMatchObject({ tool: "explain", input: "eGFR\n" });
  });
});

describe("a document longer than the model reads at a time (#301)", () => {
  // Five FAKE pages of 3,151 bytes: 1,143 tokens each (capacity.ts: " FAKE"
  // in capitals, then plain words, signs and a digit), so two fit a room of
  // 2,287 exactly and none fits 500 whole. At 2,287 the last page (1,144 with
  // its separator) takes more than half the room, so the helper reads pages 1
  // and 2 only (fit_pages); at 2,400 it would read page 1 and the last page.
  const longPages = Array.from(
    { length: 5 },
    (_, index) => "FAKE long page text. ".repeat(150) + index,
  );
  const long = async () => fakeDocumentText(longPages);
  const withRoom = (documentTokens: number) =>
    fakeLocalModel({
      status: {
        state: "installed",
        model: FAKE_MODEL,
        capacity: { contextTokens: 8192, documentTokens },
      },
      // As the helper fits: two whole pages.
      lastPage: () => 1,
    });
  const warning = humanText(
    "This document is probably too long for the AI helper to read at once. It can read about pages 1 to 2 of 5.",
  );

  it("asks before the model starts, with the focus on its first answer, and summarizes the pages it can read on request", async () => {
    const model = withRoom(2287);
    renderReader(model, { loadText: long });
    await firstPage();
    const user = userEvent.setup();
    await user.click(screen.getByRole("button", { name: "Summary" }));
    expect(await screen.findByText(warning)).toBeVisible();
    expect(
      screen.getByText("If it cannot read all of it, the summary will say so."),
    ).toBeVisible();
    expect(model.calls).toHaveLength(0);
    // The first answer takes the focus, and is described by the question, so
    // a screen reader reads both.
    const read = screen.getByRole("button", {
      name: humanText("Summarize pages 1 to 2"),
    });
    await waitFor(() => expect(read).toHaveFocus());
    const description = (read.getAttribute("aria-describedby") ?? "")
      .split(" ")
      .map((id) => document.getElementById(id)?.textContent ?? "")
      .join(" ");
    expect(visibleText(description)).toBe(
      "This document is probably too long for the AI helper to read at once. It can read about pages 1 to 2 of 5. If it cannot read all of it, the summary will say so.",
    );
    // Tab reaches Cancel next, and back.
    await user.tab();
    expect(screen.getByRole("button", { name: "Cancel" })).toHaveFocus();
    await user.tab({ shift: true });
    expect(read).toHaveFocus();
    await user.keyboard("{Enter}");
    // The question goes; the focus goes back to Summary.
    expect(screen.queryByText(warning)).toBeNull();
    expect(screen.getByRole("button", { name: "Summary" })).toHaveFocus();
    expect(model.calls).toHaveLength(1);
    // The whole text goes to the native side, which fits the pages itself;
    // the answer says it read only part (#314's notice, which names no pages).
    expect(model.calls[0].input).toContain(longPages[4]);
    expect(
      await screen.findByText(
        humanText("This summary uses only part of the document’s text."),
      ),
    ).toBeVisible();
  });

  it("names the last page too when the helper will read it after a gap", async () => {
    // 2,400: the last page (1,144) takes at most half the room, so the helper reads page 1 and
    // page 5 (fit_pages' tail page), and the question and its first answer say so.
    const model = withRoom(2400);
    renderReader(model, { loadText: long });
    await firstPage();
    const user = userEvent.setup();
    await user.click(screen.getByRole("button", { name: "Summary" }));
    expect(
      await screen.findByText(
        humanText(
          "This document is probably too long for the AI helper to read at once. It can read about page 1 and the last page, page 5, of 5.",
        ),
      ),
    ).toBeVisible();
    expect(
      screen.getByRole("button", {
        name: humanText("Summarize page 1 and page 5"),
      }),
    ).toBeVisible();
    expect(model.calls).toHaveLength(0);
  });

  it("closes the panel on Cancel, asks no model, and puts the focus back on Summary", async () => {
    const model = withRoom(2287);
    renderReader(model, { loadText: long });
    await firstPage();
    const user = userEvent.setup();
    await user.click(screen.getByRole("button", { name: "Summary" }));
    await screen.findByText(warning);
    await user.click(screen.getByRole("button", { name: "Cancel" }));
    expect(screen.queryByText(warning)).toBeNull();
    expect(
      screen.queryByRole("heading", { name: "Summary in plain words" }),
    ).toBeNull();
    const summary = screen.getByRole("button", { name: "Summary" });
    expect(summary).toHaveFocus();
    expect(summary).toHaveAttribute("aria-expanded", "false");
    expect(model.calls).toHaveLength(0);
  });

  it("says when only the start of the first page fits", async () => {
    const model = withRoom(500);
    renderReader(model, { loadText: long });
    await firstPage();
    const user = userEvent.setup();
    await user.click(screen.getByRole("button", { name: "Summary" }));
    expect(
      await screen.findByText(
        "This document is probably too long for the AI helper to read at once. It can read only about the start of page 1.",
      ),
    ).toBeVisible();
    const read = screen.getByRole("button", {
      name: "Summarize the start of page 1",
    });
    await waitFor(() => expect(read).toHaveFocus());
    await user.click(read);
    expect(model.calls).toHaveLength(1);
  });

  it("asks nothing when the document fits, nor when the room is not known", async () => {
    for (const status of [
      {
        state: "installed" as const,
        model: FAKE_MODEL,
        capacity: { contextTokens: 8192, documentTokens: 6510 },
      },
      { state: "installed" as const, model: FAKE_MODEL, capacity: null },
    ]) {
      const model = fakeLocalModel({ status });
      const { unmount } = renderReader(model, {
        loadText:
          status.capacity === null
            ? long
            : async () => fakeDocumentText(pageTexts),
      });
      await firstPage();
      await userEvent
        .setup()
        .click(screen.getByRole("button", { name: "Summary" }));
      await screen.findByText(AI_LABEL);
      expect(screen.queryByText(/probably too long/)).toBeNull();
      expect(model.calls).toHaveLength(1);
      unmount();
    }
  });

  it("shows a kept summary without asking, and reads no text for it", async () => {
    const model = withRoom(2287);
    const { kept } = fakeKept(
      [
        {
          input: { tool: "summary", lang: "en" },
          content: JSON.stringify({
            tool: "summary",
            sentences: [
              { text: "FAKE: kept earlier.", quote: "FAKE", source: null },
            ],
            model: FAKE_MODEL,
            lang: "en",
            createdAt: Date.UTC(2026, 9, 1),
            partial: true,
            lastPage: 2,
            pagesMissing: false,
          }),
        },
      ],
      model,
    );
    const { loadText } = renderReader(model, { loadText: long, kept });
    await firstPage();
    const user = userEvent.setup();
    await user.click(screen.getByRole("button", { name: "Summary" }));
    expect(await screen.findByText("FAKE: kept earlier.")).toBeVisible();
    expect(screen.queryByText(/probably too long/)).toBeNull();
    expect(loadText).not.toHaveBeenCalled();
    expect(model.calls).toHaveLength(0);
    // Summarizing again is a new run: it asks.
    const again = screen.getByRole("button", { name: "Summarize again" });
    await user.click(again);
    expect(await screen.findByText(warning)).toBeVisible();
    await waitFor(() =>
      expect(
        screen.getByRole("button", {
          name: humanText("Summarize pages 1 to 2"),
        }),
      ).toHaveFocus(),
    );
    expect(model.calls).toHaveLength(0);
    // Cancel now leaves the summary on screen and only the question goes;
    // the focus goes back to Summarize again.
    await user.click(screen.getByRole("button", { name: "Cancel" }));
    expect(screen.queryByText(warning)).toBeNull();
    expect(screen.getByText("FAKE: kept earlier.")).toBeVisible();
    expect(
      screen.getByRole("heading", { name: "Summary in plain words" }),
    ).toBeVisible();
    expect(again).toHaveFocus();
    expect(model.calls).toHaveLength(0);
  });

  it("asks after the notice about the AI helper, the first time", async () => {
    const model = withRoom(2287);
    let release: () => void = () => undefined;
    renderReader(model, {
      loadText: long,
      beforeFirstUse: (open) => {
        release = open;
      },
    });
    await firstPage();
    await userEvent
      .setup()
      .click(screen.getByRole("button", { name: "Summary" }));
    expect(screen.queryByText(warning)).toBeNull();
    act(() => release());
    expect(await screen.findByText(warning)).toBeVisible();
    await waitFor(() =>
      expect(
        screen.getByRole("button", {
          name: humanText("Summarize pages 1 to 2"),
        }),
      ).toHaveFocus(),
    );
    expect(model.calls).toHaveLength(0);
  });

  it("asks in every language the app speaks, one page and several", () => {
    // What each language says for one page, for the start of page 1, and for
    // 1, 2 and 5 pages in the settings line (FAKE numbers; visible text, the
    // bidi isolation marks aside).
    const expected: Record<
      (typeof LOCALES)[number],
      { one: [string, string]; start: [string, string]; reads: string[] }
    > = {
      en: {
        one: ["about page 1 of 5", "Summarize page 1"],
        start: ["the start of page 1", "Summarize the start of page 1"],
        reads: [
          "about 1 page at a time",
          "about 2 pages at a time",
          "about 5 pages at a time",
        ],
      },
      fr: {
        one: ["environ la page 1 sur 5", "Résumer la page 1"],
        start: ["le début de la page 1", "Résumer le début de la page 1"],
        reads: [
          "environ 1 page à la fois",
          "environ 2 pages à la fois",
          "environ 5 pages à la fois",
        ],
      },
      es: {
        one: ["aproximadamente la página 1 de 5", "Resumir la página 1"],
        start: [
          "el comienzo de la página 1",
          "Resumir el comienzo de la página 1",
        ],
        reads: [
          "alrededor de 1 página a la vez",
          "alrededor de 2 páginas a la vez",
          "alrededor de 5 páginas a la vez",
        ],
      },
      pl: {
        one: ["stronę 1 z 5", "Podsumuj stronę 1"],
        start: ["początek strony 1", "Podsumuj początek strony 1"],
        reads: ["około 1 strony", "około 2 stron", "około 5 stron"],
      },
      "pt-BR": {
        one: ["aproximadamente a página 1 de 5", "Resumir a página 1"],
        start: ["o início da página 1", "Resumir o início da página 1"],
        reads: [
          "cerca de 1 página por vez",
          "cerca de 2 páginas por vez",
          "cerca de 5 páginas por vez",
        ],
      },
      "zh-CN": {
        one: ["第 1 页（共 5 页）", "为第 1 页生成摘要"],
        start: ["第 1 页的开头部分", "为第 1 页的开头部分生成摘要"],
        reads: ["约可读 1 页", "约可读 2 页", "约可读 5 页"],
      },
      "zh-TW": {
        one: ["第 1 頁（共 5 頁）", "為第 1 頁產生摘要"],
        start: ["第 1 頁的開頭部分", "為第 1 頁的開頭部分產生摘要"],
        reads: ["約可讀 1 頁", "約可讀 2 頁", "約可讀 5 頁"],
      },
    };
    for (const locale of LOCALES) {
      const say = (key: Parameters<typeof translate>[1], params = {}) =>
        visibleText(translate(locale, key, params));
      const { one, start, reads } = expected[locale];
      expect(
        say("ai.summary.tooLong", { last: 1, total: 5 }),
        locale,
      ).toContain(one[0]);
      expect(say("ai.summary.readPages", { last: 1 }), locale).toBe(one[1]);
      expect(say("ai.summary.tooLong", { last: 2, total: 5 }), locale).toMatch(
        /2[^]*5/,
      );
      expect(say("ai.summary.readPages", { last: 2 }), locale).toMatch(/2/);
      expect(say("ai.summary.tooLongStart"), locale).toContain(start[0]);
      expect(say("ai.summary.readStart"), locale).toBe(start[1]);
      [1, 2, 5].forEach((pages, index) =>
        expect(
          say("ai.model.reads", { pages, characters: 19000 }),
          `${locale} ${pages}`,
        ).toContain(reads[index]),
      );
    }
  });
});

describe("sentenceAround", () => {
  it("cuts the sentence a term is in, case aside", () => {
    const text =
      "Findings: a 6 mm nodule.\nNo new consolidation. Heart size normal.";
    expect(sentenceAround(text, "CONSOLIDATION")).toBe("No new consolidation.");
    expect(sentenceAround(text, "nodule")).toBe("Findings: a 6 mm nodule.");
    expect(sentenceAround(text, "heart")).toBe("Heart size normal.");
    // A capital whose lower case is longer (İ) must not shift the offsets.
    const turkish = "İlk cümle. İkinci cümle burada. Son.";
    expect(sentenceAround(turkish, "burada")).toBe("İkinci cümle burada.");
    expect(sentenceAround(text, "malignancy")).toBe("");
    expect(sentenceAround(text, "")).toBe("");
  });

  it("keeps the term in a long sentence's first 400 characters, or the 400 that end it", () => {
    const early = `Start ${"a".repeat(100)} mass ${"b ".repeat(400)}end.`;
    const near = sentenceAround(early, "mass");
    expect(near.length).toBeLessThanOrEqual(400);
    expect(near.startsWith("Start ")).toBe(true);
    expect(near).toContain("mass");
    // A term past the cut is not lost: the sentence's 400 characters that reach it.
    const late = `${"a ".repeat(300)}mass ${"b ".repeat(300)}end.`;
    const far = sentenceAround(late, "mass");
    expect(far.length).toBeLessThanOrEqual(400);
    expect(far).toContain("mass");
    expect(late).toContain(far);
  });
});

describe("Settings > AI helper", () => {
  it("has its own page with the model's row, and Preferences no longer holds it", () => {
    const { unmount } = render(
      <AiSettings aiStatus={{ state: "notInstalled" }} onAiStatus={vi.fn()} />,
    );
    expect(
      screen.getByRole("heading", { level: 1, name: "AI helper" }),
    ).toBeVisible();
    expect(
      screen.getByText("How the AI helper works on this device"),
    ).toBeVisible();
    const row = screen
      .getByRole("heading", { level: 2, name: /AI helper/ })
      .closest("section")!;
    expect(within(row).getByText("Not installed")).toBeVisible();
    expect(
      within(row).getByText(
        "Explains your documents in plain words with an AI model that runs on this device. Download one of the models below, or add a matching file you already have. Models stay on this device.",
      ),
    ).toBeVisible();
    unmount();
    render(<PreferencesSettings />);
    expect(screen.queryByRole("heading", { name: /AI helper/ })).toBeNull();
  });
});

describe("the AI helper beside a clinic reading aid", () => {
  const withAid: VaultRecord = {
    ...record,
    readingAid: {
      deliveryId: "aid-1",
      language: "en",
      reviewedAtMs: 1_792_450_680_000,
      notice: {
        version: "carlos-5537-en-1",
        heading: "FAKE notice heading",
        body: "FAKE notice body.",
      },
      overview: "FAKE overview.",
      points: [{ text: "FAKE point.", evidence: ["FAKE quote."] }],
    },
  };
  const model = () =>
    fakeLocalModel({
      sentences: () => [
        {
          text: "FAKE: repeat the test in two weeks.",
          quote: "Repeat in 2 weeks.",
        },
      ],
    });

  it("offers Summary and Explain only on the original, never over the clinician's aid", async () => {
    renderReader(model(), { record: withAid, startWithAid: true });
    expect(await screen.findByRole("note")).toBeVisible();
    expect(screen.queryByRole("button", { name: "Summary" })).toBeNull();
    expect(screen.queryByRole("button", { name: "Explain a term" })).toBeNull();
    const user = userEvent.setup();
    await user.click(
      screen.getByRole("button", { name: "Open the original document" }),
    );
    await firstPage();
    expect(screen.getByRole("button", { name: "Summary" })).toBeVisible();
    expect(
      screen.getByRole("button", { name: "Explain a term" }),
    ).toBeVisible();
    // And not the other way: going back to the aid takes the helper away again.
    await user.click(
      screen.getByRole("button", { name: "Read the reading aid" }),
    );
    expect(screen.getByRole("note")).toBeVisible();
    expect(screen.queryByRole("button", { name: "Summary" })).toBeNull();
  });

  it("closes an open AI panel and clears the page text and its marked words when the aid is opened", async () => {
    renderReader(model(), { record: withAid });
    await firstPage();
    const user = userEvent.setup();
    await user.click(screen.getByRole("button", { name: "Summary" }));
    await user.click(
      await screen.findByRole("button", { name: "Show me in the document" }),
    );
    await screen.findByRole("img", { name: humanText(/^Page 2 of 2/) });
    await waitFor(() =>
      expect(document.querySelector(".native-reader-text mark")).not.toBeNull(),
    );
    await user.click(
      screen.getByRole("button", { name: "Read the reading aid" }),
    );
    expect(
      screen.queryByRole("region", { name: "Summary in plain words" }),
    ).toBeNull();
    await user.click(
      screen.getByRole("button", { name: "Open the original document" }),
    );
    // Back on the original: no panel, no marked words, and the page text is closed.
    await screen.findByRole("img", { name: humanText(/^Page \d of 2/) });
    expect(
      screen.queryByRole("region", { name: "Summary in plain words" }),
    ).toBeNull();
    expect(document.querySelector(".native-reader-text mark")).toBeNull();
    expect(
      document.querySelector<HTMLDetailsElement>(".native-reader-text")?.open,
    ).not.toBe(true);
  });

  it.each([false, true])(
    "puts the focus on the aid's heading when the reader opens straight onto it (StrictMode %s)",
    async (strict) => {
      renderReader(model(), { record: withAid, startWithAid: true, strict });
      const heading = await screen.findByRole("heading", {
        name: "Reading aid from your clinic",
      });
      await waitFor(() => expect(heading).toHaveFocus());
    },
  );
});

describe("Show me in the document also marks the page picture (#292)", () => {
  const repeat = () =>
    fakeLocalModel({
      sentences: () => [
        {
          text: "FAKE: repeat the test in two weeks.",
          quote: "Repeat in 2 weeks.",
        },
      ],
    });
  const show = async (pageBoxes: Parameters<typeof renderReader>[1]) => {
    const { unmount } = renderReader(repeat(), pageBoxes);
    await firstPage();
    const user = userEvent.setup();
    await user.click(screen.getByRole("button", { name: "Summary" }));
    await user.click(
      await screen.findByRole("button", { name: "Show me in the document" }),
    );
    await screen.findByRole("img", { name: humanText(/^Page 2 of 2/) });
    return { user, unmount };
  };
  const overlay = () =>
    document.querySelector<HTMLElement>(".native-reader-boxes");
  const status = () =>
    Array.from(
      document.querySelectorAll('[role="status"], [aria-live="polite"]'),
    ).map((node) => visibleText(node.textContent ?? ""));

  it("draws the quote's boxes over the picture, hidden from screen readers, while the marked text keeps the focus", async () => {
    const pageBoxes = vi.fn(async () => ({
      rects: [
        [0.1, 0.2, 0.5, 0.25],
        [0.1, 0.26, 0.3, 0.31],
      ] as [number, number, number, number][],
    }));
    await show({ pageBoxes });
    await waitFor(() => expect(overlay()).not.toBeNull());
    // Asked once, for the words as the page's text holds them there.
    const start = pageTexts[1].indexOf("Repeat in 2 weeks");
    expect(pageBoxes).toHaveBeenCalledTimes(1);
    expect(pageBoxes).toHaveBeenCalledWith(
      1,
      {
        start,
        end: start + "Repeat in 2 weeks".length,
        quoted: "Repeat in 2 weeks",
      },
      undefined,
    );
    const boxes = overlay()!;
    expect(boxes).toHaveAttribute("aria-hidden", "true");
    expect(boxes.children).toHaveLength(2);
    const first = boxes.children[0] as HTMLElement;
    expect(first.style.left).toBe("10%");
    expect(first.style.top).toBe("20%");
    expect(first.style.width).toBe("40%");
    expect(first.style.height).toBe("5%");
    // Outline and fill: not colour alone.
    const look = getComputedStyle(first);
    expect(look.outlineStyle).toBe("solid");
    expect(look.outlineWidth).toBe("3px");
    expect(look.pointerEvents).toBe("none");
    const mark = document.querySelector(".native-reader-text mark");
    await waitFor(() => expect(mark).toHaveFocus());
    // The picture shows the quote, so the text's mark is not drawn a second time (no fill, no
    // outline) but stays in the reading order, focused and not hidden from assistive technology.
    const quiet = getComputedStyle(mark!);
    expect(quiet.backgroundColor).toBe("rgba(0, 0, 0, 0)");
    // Only a keyboard user's focus ring may show (`:focus-visible`), never the highlight outline.
    if (!mark!.matches(":focus-visible"))
      expect(quiet.outlineStyle).toBe("none");
    expect(quiet.visibility).toBe("visible");
    expect(quiet.display).not.toBe("none");
    expect(mark!.closest("[aria-hidden='true'], [hidden], [inert]")).toBeNull();
    expect(document.querySelector(".native-reader-text")).toHaveClass(
      "native-reader-text-mark-quiet",
    );
    await waitFor(() =>
      expect(status()).toContain(
        "Page 2: the quoted words are marked on the page picture and in Text on this page.",
      ),
    );
  });

  it("draws the text's mark again when the page picture fails to load, so the quote is never unmarked", async () => {
    const pageBoxes = vi.fn(async () => ({
      rects: [[0.1, 0.2, 0.5, 0.25]] as [number, number, number, number][],
    }));
    await show({ pageBoxes });
    await waitFor(() => expect(overlay()).not.toBeNull());
    const text = document.querySelector(".native-reader-text")!;
    await waitFor(() =>
      expect(text).toHaveClass("native-reader-text-mark-quiet"),
    );
    // The image breaks (a damaged data URL, or a webview that dropped it).
    fireEvent.error(
      screen.getByRole("img", { name: humanText(/^Page 2 of 2/) }),
    );
    await waitFor(() =>
      expect(text).not.toHaveClass("native-reader-text-mark-quiet"),
    );
    const mark = document.querySelector(".native-reader-text mark")!;
    expect(getComputedStyle(mark).outlineStyle).toBe("solid");
  });

  it("keeps the quiet state while another quote's boxes are on their way, and draws the mark when none can be placed", async () => {
    type Answer = {
      rects: [number, number, number, number][];
      absent?: string;
    };
    let answer: (value: Answer) => void = () => undefined;
    let call = 0;
    const pageBoxes = vi.fn(
      () =>
        new Promise<Answer>((resolve) => {
          call += 1;
          if (call === 1) resolve({ rects: [[0.1, 0.2, 0.5, 0.25]] });
          else answer = resolve;
        }),
    );
    renderReader(
      fakeLocalModel({
        sentences: () => [
          {
            text: "FAKE: repeat the test in two weeks.",
            quote: "Repeat in 2 weeks.",
          },
          { text: "FAKE: this is page two.", quote: "FAKE text on page 2." },
        ],
      }),
      { pageBoxes },
    );
    await firstPage();
    const user = userEvent.setup();
    await user.click(screen.getByRole("button", { name: "Summary" }));
    const shows = await screen.findAllByRole("button", {
      name: "Show me in the document",
    });
    await user.click(shows[0]);
    await screen.findByRole("img", { name: humanText(/^Page 2 of 2/) });
    await waitFor(() => expect(overlay()).not.toBeNull());
    const text = document.querySelector(".native-reader-text")!;
    await waitFor(() =>
      expect(text).toHaveClass("native-reader-text-mark-quiet"),
    );
    // Another quote: its boxes are still on their way, and the text mark does not flash.
    await user.click(
      (
        await screen.findAllByRole("button", {
          name: "Show me in the document",
        })
      )[1],
    );
    await waitFor(() => expect(pageBoxes).toHaveBeenCalledTimes(2));
    expect(text).toHaveClass("native-reader-text-mark-quiet");
    // Nothing could be placed: the text's mark is the highlight again.
    answer({ rects: [], absent: "unaligned" });
    await waitFor(() =>
      expect(text).not.toHaveClass("native-reader-text-mark-quiet"),
    );
  });

  it("keeps the boxes on their words at every zoom, in fractions of the picture", async () => {
    const pageBoxes = vi.fn(async () => ({
      rects: [[0.25, 0.5, 0.75, 0.6]] as [number, number, number, number][],
    }));
    const { user } = await show({ pageBoxes });
    await waitFor(() => expect(overlay()).not.toBeNull());
    const place = () => {
      const picture = screen
        .getByRole("img", { name: humanText(/^Page 2 of 2/) })
        .getBoundingClientRect();
      const box = (
        overlay()!.children[0] as HTMLElement
      ).getBoundingClientRect();
      return [
        (box.left - picture.left) / picture.width,
        (box.top - picture.top) / picture.height,
        box.width / picture.width,
        picture.width,
      ];
    };
    const before = place();
    await user.click(screen.getByRole("button", { name: "Larger" }));
    await waitFor(() => expect(place()[3]).toBeGreaterThan(before[3] * 1.2));
    const after = place();
    for (const index of [0, 1, 2])
      expect(after[index]).toBeCloseTo(before[index], 2);
    expect(before[0]).toBeCloseTo(0.25, 2);
    expect(before[1]).toBeCloseTo(0.5, 2);
    expect(pageBoxes).toHaveBeenCalledTimes(1);
  });

  it("draws nothing on the picture when the helper cannot place every word, and says the words are in the text", async () => {
    const pageBoxes = vi.fn(async () => ({ rects: [], absent: "unaligned" }));
    await show({ pageBoxes });
    await waitFor(() =>
      expect(status()).toContain(
        "Page 2: the quoted words are marked in Text on this page. They could not be marked on the page picture.",
      ),
    );
    expect(overlay()).toBeNull();
    const mark = document.querySelector(".native-reader-text mark");
    expect(mark).toHaveTextContent(/^Repeat in 2 weeks$/);
    await waitFor(() => expect(mark).toHaveFocus());
    // Nothing is drawn on the picture, so the text's mark is the highlight and is drawn.
    const drawn = getComputedStyle(mark!);
    expect(drawn.outlineStyle).toBe("solid");
    expect(drawn.backgroundColor).not.toBe("rgba(0, 0, 0, 0)");
    expect(document.querySelector(".native-reader-text")).not.toHaveClass(
      "native-reader-text-mark-quiet",
    );
  });

  it("draws nothing when an answer is not a box on the picture, or the request fails", async () => {
    for (const answer of [
      async () => ({
        rects: [[0.5, 0.2, 0.4, 0.25]] as [number, number, number, number][],
      }),
      async () => {
        throw { code: "pdfViewFailed" };
      },
    ]) {
      const pageBoxes = vi.fn(answer);
      const { unmount } = await show({ pageBoxes });
      await waitFor(() => expect(pageBoxes).toHaveBeenCalled());
      await waitFor(() =>
        expect(status().join(" ")).toContain(
          "They could not be marked on the page picture.",
        ),
      );
      expect(overlay()).toBeNull();
      expect(screen.queryByRole("alert")).toBeNull();
      unmount();
    }
  });

  it("shows the boxes on the quote's own page only, and asks once however often it is pressed", async () => {
    const pageBoxes = vi.fn(async () => ({
      rects: [[0.1, 0.2, 0.5, 0.25]] as [number, number, number, number][],
    }));
    const { user } = await show({ pageBoxes });
    await waitFor(() => expect(overlay()).not.toBeNull());
    await user.click(
      screen.getByRole("button", { name: "Show me in the document" }),
    );
    await waitFor(() => expect(overlay()).not.toBeNull());
    expect(pageBoxes).toHaveBeenCalledTimes(1);
    await user.click(screen.getByRole("button", { name: "Previous page" }));
    await firstPage();
    expect(overlay()).toBeNull();
  });

  it("gives the picture room while a quote is shown: the page text and the AI panel take less height", async () => {
    const pageBoxes = vi.fn(async () => ({
      rects: [[0.1, 0.2, 0.5, 0.25]] as [number, number, number, number][],
    }));
    const { user } = await show({ pageBoxes });
    await waitFor(() => expect(overlay()).not.toBeNull());
    const reader = document.querySelector(".native-reader")!;
    const text = document.querySelector("details.native-reader-text")!;
    const panel = document.querySelector(".native-reader-ai")!;
    const height = (element: Element) =>
      parseFloat(getComputedStyle(element).maxHeight);
    expect(reader).toHaveClass("native-reader-highlighting");
    // The cap is on the text's own scrolling box: max(5em, 16vh).
    const box = text.querySelector("div")!;
    expect(height(box)).toBeCloseTo(
      Math.max(
        5 * parseFloat(getComputedStyle(box).fontSize),
        window.innerHeight * 0.16,
      ),
      0,
    );
    expect(height(panel)).toBeCloseTo(window.innerHeight * 0.25, 0);
    // A page turn ends the highlight, and the usual heights come back.
    await user.click(screen.getByRole("button", { name: "Previous page" }));
    await firstPage();
    expect(reader).not.toHaveClass("native-reader-highlighting");
    expect(height(panel)).toBeCloseTo(window.innerHeight * 0.4, 0);
  });

  // On a narrow or short window, browser zoom included, the summary folds to
  // one line while a quote is shown, so the picture keeps room (#292).
  const oneBox = () =>
    vi.fn(async () => ({
      rects: [[0.1, 0.2, 0.5, 0.25]] as [number, number, number, number][],
    }));
  const unfoldButton = () =>
    screen.queryByRole("button", { name: "Show the whole summary" });

  it.each([
    [560, 760, "narrow"],
    [1100, 400, "short, as a large screen at 200% zoom"],
  ])(
    "folds the summary to one line on a %i x %i window (%s) while a quote is shown, and unfolds it on request",
    async (width, height) => {
      await browser.viewport(width, height);
      try {
        const { user } = await show({ pageBoxes: oneBox() });
        const unfold = await screen.findByRole("button", {
          name: "Show the whole summary",
        });
        // Its state and why it is folded are said with the button.
        expect(unfold).toHaveAttribute("aria-expanded", "false");
        expect(unfold).toHaveAccessibleDescription(
          "The summary is folded so the page has room.",
        );
        // Still the summary's region, by its name; the sentences are folded
        // away, kept rather than written again.
        expect(
          screen.getByRole("region", { name: "Summary in plain words" }),
        ).toContainElement(unfold);
        expect(
          screen.queryByRole("button", { name: "Show me in the document" }),
        ).toBeNull();
        expect(document.getElementById("reader-ai-whole")).not.toBeVisible();
        // The marked words keep the focus, as on a large window.
        await waitFor(() =>
          expect(
            document.querySelector(".native-reader-text mark"),
          ).toHaveFocus(),
        );
        // Unfolded: the whole summary, with its label, and the focus back on
        // the sentence whose words are shown.
        await user.click(unfold);
        const shown = screen.getByRole("button", {
          name: "Show me in the document",
        });
        await waitFor(() => expect(shown).toHaveFocus());
        expect(unfoldButton()).toBeNull();
        expect(
          screen.getByText(
            "Written by AI and may be wrong. Check with your doctor.",
          ),
        ).toBeVisible();
        // Showing the words again folds it again.
        await user.click(shown);
        expect(
          await screen.findByRole("button", { name: "Show the whole summary" }),
        ).toBeVisible();
        await waitFor(() =>
          expect(
            document.querySelector(".native-reader-text mark"),
          ).toHaveFocus(),
        );
      } finally {
        await browser.viewport(1100, 760);
      }
    },
  );

  it("keeps the whole summary on a large window", async () => {
    await show({ pageBoxes: oneBox() });
    await waitFor(() => expect(overlay()).not.toBeNull());
    expect(unfoldButton()).toBeNull();
    expect(
      screen.getByRole("button", { name: "Show me in the document" }),
    ).toBeVisible();
  });

  it("folds when the window gets smaller while a quote is shown, and keeps the focus in the panel", async () => {
    try {
      await show({ pageBoxes: oneBox() });
      await waitFor(() => expect(overlay()).not.toBeNull());
      const shown = screen.getByRole("button", {
        name: "Show me in the document",
      });
      act(() => shown.focus());
      await browser.viewport(1100, 400);
      const unfold = await screen.findByRole("button", {
        name: "Show the whole summary",
      });
      await waitFor(() => expect(unfold).toHaveFocus());
    } finally {
      await browser.viewport(1100, 760);
    }
  });

  it("does not fold once the quote's page is left", async () => {
    try {
      await browser.viewport(560, 760);
      const { user } = await show({ pageBoxes: oneBox() });
      await screen.findByRole("button", { name: "Show the whole summary" });
      await user.click(screen.getByRole("button", { name: "Previous page" }));
      await firstPage();
      expect(unfoldButton()).toBeNull();
      expect(
        screen.getByRole("button", { name: "Show me in the document" }),
      ).toBeVisible();
    } finally {
      await browser.viewport(1100, 760);
    }
  });

  it("does not fold while Summarize again is working, and forgets the sentence shown once the new summary is in", async () => {
    await browser.viewport(560, 760);
    try {
      // A kept summary whose sentence has a place, then a re-run that waits.
      const start = pageTexts[1].indexOf("Repeat in 2 weeks");
      const model = repeat();
      const answer = model.summarize;
      let release: () => void = () => undefined;
      model.summarize = (...args: Parameters<typeof answer>) =>
        new Promise<Awaited<ReturnType<typeof answer>>>((resolve) => {
          release = () => resolve(answer(...args));
        });
      const { kept } = fakeKept(
        [
          {
            input: { tool: "summary", lang: "en" },
            content: JSON.stringify({
              tool: "summary",
              sentences: [
                {
                  text: "FAKE: kept, repeat the test.",
                  quote: "Repeat in 2 weeks",
                  source: {
                    page: 1,
                    start,
                    end: start + "Repeat in 2 weeks".length,
                  },
                },
              ],
              model: { name: "FAKE older model", sha256: "cd".repeat(32) },
              lang: "en",
              createdAt: Date.UTC(2026, 9, 1),
              partial: false,
              lastPage: 2,
              pagesMissing: false,
            }),
          },
        ],
        model,
      );
      renderReader(model, { kept, pageBoxes: oneBox() });
      await firstPage();
      const user = userEvent.setup();
      await user.click(screen.getByRole("button", { name: "Summary" }));
      await screen.findByText("FAKE: kept, repeat the test.");
      await user.click(screen.getByRole("button", { name: "Summarize again" }));
      // While it works, the old sentence's words can still be shown, but
      // the panel stays whole: the working line and the status stay heard.
      await user.click(
        screen.getByRole("button", { name: "Show me in the document" }),
      );
      await screen.findByRole("img", { name: humanText(/^Page 2 of 2/) });
      expect(unfoldButton()).toBeNull();
      expect(document.getElementById("reader-ai-whole")).toBeVisible();
      act(() => release());
      // The new summary is in and said; no fold with the old sentence's place.
      await screen.findByText("FAKE: repeat the test in two weeks.");
      await waitFor(() => expect(status()).toContain("The summary is ready."));
      expect(unfoldButton()).toBeNull();
      expect(document.activeElement).not.toBe(document.body);
    } finally {
      await browser.viewport(1100, 760);
    }
  });

  it("gives the focus to the sentence shown when the window grows while the fold's button has it", async () => {
    try {
      await browser.viewport(560, 760);
      await show({ pageBoxes: oneBox() });
      const unfold = await screen.findByRole("button", {
        name: "Show the whole summary",
      });
      act(() => unfold.focus());
      await browser.viewport(1100, 760);
      await waitFor(() =>
        expect(
          screen.getByRole("button", { name: "Show me in the document" }),
        ).toHaveFocus(),
      );
    } finally {
      await browser.viewport(1100, 760);
    }
  });

  it("marks the text only where the boxes cannot be asked for", async () => {
    await show({});
    const mark = await waitFor(() => {
      const found = document.querySelector(".native-reader-text mark");
      expect(found).not.toBeNull();
      return found as HTMLElement;
    });
    await waitFor(() => expect(mark).toHaveFocus());
    expect(overlay()).toBeNull();
    expect(status().join(" ")).not.toContain("page picture");
  });
});
