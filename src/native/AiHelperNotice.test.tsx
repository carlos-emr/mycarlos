import { humanText } from "../test/humanText";
import { render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { describe, expect, it, vi } from "vitest";
import { userEvent as realKeys } from "vitest/browser";
import { AiHelperNotice } from "./AiHelperNotice";

describe("the AI helper notice", () => {
  it("shows the key facts first and opens the full export disclosure from the keyboard", async () => {
    const user = userEvent.setup();
    const onClose = vi.fn();
    render(<AiHelperNotice action="continue" onClose={onClose} />);
    const dialog = screen.getByRole("dialog", {
      name: humanText("About the AI helper"),
    });
    expect(screen.getByText(/synthetic \(made-up\) files only/)).toBeVisible();
    expect(screen.getByText(/The file is unencrypted/)).toBeVisible();
    expect(screen.getByText("AI can be wrong.")).toBeVisible();
    expect(screen.queryByText(/Cloud AI is optional/)).toBeNull();
    const example = screen.getByText(/Appendectomy 2019/);
    expect(example).not.toBeVisible();
    const button = screen.getByRole("button", { name: humanText("Continue") });
    expect(button).toHaveFocus();
    const summary = screen.getByText(
      "Full details on local use and manual export",
    );
    await user.tab({ shift: true });
    expect(summary).toHaveFocus();
    await realKeys.keyboard("{Enter}");
    expect(example).toBeVisible();
    for (const part of [
      "never sends your documents, or anything about you, over the internet",
      "The only thing it fetches is its model file",
      "synthetic (made-up) files only",
      "Saving text for another AI service",
      "The dates it recognizes are not sent",
      "Nothing is saved until you choose to save it",
      "Removing details is never perfect",
      "A year on its own, as in “Appendectomy 2019”, is not removed",
      "It is not encrypted, and myCarlos cannot erase it later",
      "it knows who you are, whatever was removed",
      "Answers written by an AI can be wrong",
    ])
      expect(dialog, part).toHaveTextContent(part);
    await user.click(button);
    expect(onClose).toHaveBeenCalledTimes(1);
  });

  it("shows the local model summary and keeps the full disclosure conditional", async () => {
    const user = userEvent.setup();
    const { unmount } = render(
      <AiHelperNotice action="continue" onThisDevice onClose={vi.fn()} />,
    );
    const dialog = screen.getByRole("dialog", {
      name: humanText("About the AI helper"),
    });
    expect(dialog).toHaveTextContent(
      "The AI helper explains a document in plain words, here on this device",
    );
    expect(
      screen.getByText(/summarizes documents on this device/),
    ).toBeVisible();
    expect(dialog).not.toHaveTextContent(
      "myCarlos can prepare a document's text for an AI service you choose.",
    );
    const heading = screen.getByText("The AI on this device");
    expect(heading).not.toBeVisible();
    await user.click(
      screen.getByText("Full details on local use and manual export"),
    );
    expect(heading).toBeVisible();
    expect(dialog).toHaveTextContent("checks it before every use");
    // Answers are not kept in the vault yet (#212): no promise that they are.
    expect(dialog).not.toHaveTextContent("saved in the vault, encrypted");
    // The rest of the notice is still there.
    expect(dialog).toHaveTextContent("Saving text for another AI service");
    expect(dialog).toHaveTextContent("Answers written by an AI can be wrong");
    unmount();

    render(
      <AiHelperNotice
        action="continue"
        onThisDevice
        answersKept
        onClose={vi.fn()}
      />,
    );
    expect(
      screen.getByRole("dialog", { name: humanText("About the AI helper") }),
    ).toHaveTextContent("saved in the vault, encrypted");
  });

  it("says nothing of an AI on this device where none can run", () => {
    render(<AiHelperNotice action="close" answersKept onClose={vi.fn()} />);
    const dialog = screen.getByRole("dialog", {
      name: humanText("About the AI helper"),
    });
    expect(dialog).toHaveTextContent(
      "myCarlos can prepare a document's text for an AI service you choose.",
    );
    expect(screen.queryByText("The AI on this device")).toBeNull();
    expect(
      screen.queryByText(/summarizes documents on this device/),
    ).toBeNull();
    expect(dialog).not.toHaveTextContent("saved in the vault, encrypted");
  });

  it("keeps manual export separate from optional cloud sending and closes from settings", async () => {
    const user = userEvent.setup();
    const onClose = vi.fn();
    render(
      <AiHelperNotice action="close" cloudSendAvailable onClose={onClose} />,
    );
    expect(screen.getByText(/You choose whether to share it/)).toBeVisible();
    expect(
      screen.getByText(/confirm each send to your AI provider/),
    ).toBeVisible();
    expect(
      screen.queryByRole("button", { name: humanText("Continue") }),
    ).toBeNull();
    await user.click(screen.getByRole("button", { name: humanText("Close") }));
    expect(onClose).toHaveBeenCalledTimes(1);
  });

  // AiHelperNotice.tsx l.64-79, which the cases above do not reach: the device's choice to skip
  // the automatic notice before the AI is used. The box shows the choice as it is and hands each
  // change on; the notice itself stays open, and it is not shown where it was not asked for.
  it("shows the device's choice to skip the automatic notice, and hands on each change", async () => {
    const user = userEvent.setup();
    const onChange = vi.fn();
    const onClose = vi.fn();
    const { rerender } = render(
      <AiHelperNotice
        action="close"
        onThisDevice
        automaticNotice={{ skip: false, onChange }}
        onClose={onClose}
      />,
    );
    const box = screen.getByRole("checkbox", {
      name: humanText("Don't show this again"),
    });
    expect(box).not.toBeChecked();
    expect(box).toHaveAccessibleDescription(
      /Skip automatic notices before using AI on this device/,
    );
    await user.click(box);
    expect(onChange).toHaveBeenLastCalledWith(true);
    // The box shows the choice that is kept, not the press: until the device keeps it, unticked.
    expect(box).not.toBeChecked();
    rerender(
      <AiHelperNotice
        action="close"
        onThisDevice
        automaticNotice={{ skip: true, onChange }}
        onClose={onClose}
      />,
    );
    expect(box).toBeChecked();
    await user.click(box);
    expect(onChange).toHaveBeenLastCalledWith(false);
    expect(onChange).toHaveBeenCalledTimes(2);
    expect(onClose).not.toHaveBeenCalled();
    rerender(<AiHelperNotice action="close" onThisDevice onClose={onClose} />);
    expect(screen.queryByRole("checkbox")).toBeNull();
  });
});
