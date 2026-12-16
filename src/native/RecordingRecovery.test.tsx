import { fireEvent, render, screen, waitFor } from "@testing-library/react";
import axe from "axe-core";
import { beforeEach, describe, expect, it, onTestFinished, vi } from "vitest";
import { setLocaleOverride } from "../i18n";
import { humanText } from "../test/humanText";
import type { PendingRecording } from "../vault";
import { RecordingRecovery } from "./RecordingRecovery";

const AXE = {
  runOnly: {
    type: "tag" as const,
    values: ["wcag2a", "wcag2aa", "wcag21a", "wcag21aa", "wcag22aa"],
  },
};
beforeEach(() => setLocaleOverride("en"));

const recording = (
  overrides: Partial<PendingRecording> = {},
): PendingRecording => ({
  id: "recording-1",
  displayName: "FAKE Video, 20 Nov 2026, 3.05 PM.mp4",
  startedAtMs: 1,
  paused: false,
  parked: false,
  stopped: false,
  ...overrides,
});

function open(r: PendingRecording, busy = false) {
  const onAnswer = vi.fn();
  const onLater = vi.fn();
  render(
    <RecordingRecovery
      recording={r}
      busy={busy}
      onAnswer={onAnswer}
      onLater={onLater}
    />,
  );
  return { onAnswer, onLater };
}

describe("RecordingRecovery", () => {
  it("asks whether to keep the video, with Keep as the default", async () => {
    const { onAnswer } = open(recording());
    expect(
      screen.getByRole("alertdialog", {
        name: "myCarlos closed while you were recording. Keep the video that was saved?",
      }),
    ).toBeVisible();
    expect(
      screen.getByRole("button", { name: "Keep the video" }),
    ).toHaveFocus();
    expect(
      screen.getByText(
        humanText("Recording: FAKE Video, 20 Nov 2026, 3.05 PM.mp4"),
      ),
    ).toBeVisible();
    fireEvent.click(screen.getByRole("button", { name: "Keep the video" }));
    expect(onAnswer).toHaveBeenCalledWith(true);
  });

  it("does not delete on one tap: it asks again, says it cannot be undone, and Keep is the default", async () => {
    const { onAnswer } = open(recording());
    fireEvent.click(screen.getByRole("button", { name: "Delete it" }));
    expect(onAnswer).not.toHaveBeenCalled();
    expect(
      screen.getByRole("alertdialog", {
        name: humanText("Delete this recording? It can't be undone."),
      }),
    ).toBeVisible();
    await waitFor(() =>
      expect(
        screen.getByRole("button", { name: "Keep the video" }),
      ).toHaveFocus(),
    );
    fireEvent.click(screen.getByRole("button", { name: "Delete it" }));
    expect(onAnswer).toHaveBeenCalledTimes(1);
    expect(onAnswer).toHaveBeenCalledWith(false);
  });

  it("goes back from the confirmation on Escape, and keeping from it keeps", () => {
    const { onAnswer, onLater } = open(recording());
    fireEvent.click(screen.getByRole("button", { name: "Delete it" }));
    fireEvent.keyDown(document.activeElement ?? document.body, {
      key: "Escape",
    });
    // Back at the question; nothing was deleted and nothing was put off.
    expect(
      screen.getByRole("alertdialog", {
        name: humanText(
          "myCarlos closed while you were recording. Keep the video that was saved?",
        ),
      }),
    ).toBeVisible();
    expect(onAnswer).not.toHaveBeenCalled();
    expect(onLater).not.toHaveBeenCalled();
    fireEvent.click(screen.getByRole("button", { name: "Delete it" }));
    fireEvent.click(screen.getByRole("button", { name: "Keep the video" }));
    expect(onAnswer).toHaveBeenCalledWith(true);
  });

  it("can be left unanswered: Escape or Ask me later, and the question comes back at the next unlock", () => {
    const { onAnswer, onLater } = open(recording());
    fireEvent.keyDown(document.activeElement ?? document.body, {
      key: "Escape",
    });
    expect(onLater).toHaveBeenCalledTimes(1);
    fireEvent.click(screen.getByRole("button", { name: "Ask me later" }));
    expect(onLater).toHaveBeenCalledTimes(2);
    expect(onAnswer).not.toHaveBeenCalled();
  });

  // RecordingRecovery.tsx l.54, which the cases above do not reach: a press inside the question
  // stays with it, and the question is not answered or put off by it; a press on the backdrop
  // still goes on. This is the dialogs' shared guard (their backdrops close on a press, so one
  // inside must not reach them). In the library no press handler in the React tree is behind this
  // question; the document-level one a menu adds while open (MenuButton) is, and the guard keeps a
  // press inside from it too.
  it("keeps a press inside the question from the page behind it", () => {
    const page = vi.fn();
    // A listener on the document, as a menu's "a press outside closes it" is (MenuButton).
    const documentPress = vi.fn();
    document.addEventListener("mousedown", documentPress);
    onTestFinished(() =>
      document.removeEventListener("mousedown", documentPress),
    );
    const onAnswer = vi.fn();
    const onLater = vi.fn();
    render(
      <div onMouseDown={page}>
        <RecordingRecovery
          recording={recording()}
          busy={false}
          onAnswer={onAnswer}
          onLater={onLater}
        />
      </div>,
    );
    const question = screen.getByRole("alertdialog");
    fireEvent.mouseDown(question);
    fireEvent.mouseDown(screen.getByRole("button", { name: "Keep the video" }));
    expect(page).not.toHaveBeenCalled();
    expect(documentPress).not.toHaveBeenCalled();
    expect(onAnswer).not.toHaveBeenCalled();
    expect(onLater).not.toHaveBeenCalled();
    expect(question).toBeVisible();
    fireEvent.mouseDown(question.parentElement!);
    expect(page).toHaveBeenCalledOnce();
    expect(documentPress).toHaveBeenCalledOnce();
  });

  it("says paused when it was paused", () => {
    open(recording({ paused: true }));
    expect(
      screen.getByRole("alertdialog", {
        name: humanText(
          "myCarlos closed while a recording was paused. Keep the video that was saved?",
        ),
      }),
    ).toBeVisible();
  });

  it("does nothing while an answer is being saved", () => {
    const { onAnswer, onLater } = open(recording(), true);
    fireEvent.click(screen.getByRole("button", { name: "Keep the video" }));
    fireEvent.click(screen.getByRole("button", { name: "Delete it" }));
    fireEvent.click(screen.getByRole("button", { name: "Ask me later" }));
    fireEvent.keyDown(document.activeElement ?? document.body, {
      key: "Escape",
    });
    expect(onAnswer).not.toHaveBeenCalled();
    expect(onLater).not.toHaveBeenCalled();
  });

  it("has no accessibility violations and speaks the patient's language", async () => {
    setLocaleOverride("pt-BR");
    open(recording());
    expect(
      screen.getByRole("button", { name: "Manter o vídeo" }),
    ).toBeVisible();
    expect(await axe.run(document.body, AXE)).toHaveProperty("violations", []);
  });
});
