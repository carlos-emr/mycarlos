import {
  act,
  cleanup,
  fireEvent,
  render,
  screen,
  waitFor,
} from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { page as browser } from "vitest/browser";
import { setLocaleOverride } from "../i18n";
import { humanText } from "../test/humanText";
import { fakeDocumentText, fakeLocalModel } from "../test/fakeLocalModel";
import type { VaultRecord, ViewedPage } from "../vault";
import { DocumentReader } from "./DocumentReader";

// The reader's two tabs on a phone, Document and Summary (DocumentReader.tsx l.1463-1468 and
// l.1485-1492, which the reader's own tests do not reach; a journey clicks Summary, nothing
// presses an arrow). As tabs, the arrow keys move between them without choosing one (the choice
// asks the model, so it waits for Enter or a press), and a press on Document goes back to the
// pages from the summary. FAKE documents only.

const PNG = (() => {
  const canvas = document.createElement("canvas");
  canvas.width = canvas.height = 1;
  return canvas.toDataURL("image/png");
})();
const RECORD: VaultRecord = {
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
const TEXTS = ["FAKE text on page 1.", "FAKE text on page 2."];
const page = (index: number): ViewedPage => ({
  pageCount: 2,
  width: 800,
  height: 1035,
  image: PNG,
  text: TEXTS[index],
});

beforeEach(async () => {
  act(() => setLocaleOverride("en"));
  await browser.viewport(390, 844);
});
afterEach(async () => {
  cleanup();
  act(() => setLocaleOverride(null));
  await browser.viewport(1100, 760);
});

async function phoneReader() {
  const model = fakeLocalModel();
  render(
    <DocumentReader
      record={RECORD}
      viewPage={vi.fn(async (index: number) => page(index))}
      onClose={vi.fn()}
      ai={{
        model,
        loadText: vi.fn(async () => fakeDocumentText(TEXTS)),
        cancelText: vi.fn(),
        onOpenPreferences: vi.fn(),
      }}
    />,
  );
  await screen.findByRole("img", { name: humanText(/^Page 1 of 2/) });
  return {
    model,
    documentTab: screen.getByRole("tab", { name: "Document" }),
    summaryTab: screen.getByRole("tab", { name: "Summary" }),
  };
}

describe("DocumentReader on a phone: the Document and Summary tabs", () => {
  it("moves between the tabs with the arrow keys, and chooses neither", async () => {
    const { model, documentTab, summaryTab } = await phoneReader();
    documentTab.focus();
    for (const key of ["ArrowRight", "ArrowLeft"]) {
      expect(fireEvent.keyDown(documentTab, { key }), key).toBe(false);
      expect(summaryTab, key).toHaveFocus();
      expect(fireEvent.keyDown(summaryTab, { key }), key).toBe(false);
      expect(documentTab, key).toHaveFocus();
    }
    expect(documentTab).toHaveAttribute("aria-selected", "true");
    expect(summaryTab).toHaveAttribute("aria-selected", "false");
    expect(model.calls).toHaveLength(0);
    // Other keys are not the tabs' to take.
    expect(fireEvent.keyDown(documentTab, { key: "ArrowDown" })).toBe(true);
    expect(documentTab).toHaveFocus();
  });

  it("goes back to the pages from the summary with a press on Document", async () => {
    const { documentTab, summaryTab } = await phoneReader();
    fireEvent.click(summaryTab);
    await waitFor(() =>
      expect(summaryTab).toHaveAttribute("aria-selected", "true"),
    );
    fireEvent.click(documentTab);
    expect(documentTab).toHaveAttribute("aria-selected", "true");
    expect(summaryTab).toHaveAttribute("aria-selected", "false");
    expect(document.getElementById("reader-pages")).toBeVisible();
  });
});
