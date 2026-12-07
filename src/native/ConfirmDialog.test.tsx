import { cleanup, fireEvent, render, screen } from "@testing-library/react";
import { useState } from "react";
import { userEvent } from "vitest/browser";
import { afterEach, describe, expect, it, vi } from "vitest";
import { translate } from "../i18n";
import { ConfirmDialog } from "./ConfirmDialog";

// The one place destructive and plaintext-exposing actions are confirmed. A wrong answer here
// deletes something or shows it, so the safe choice must be the one that is easy: Cancel first,
// takes the focus, and answers Enter, Escape and a click outside. Wording is FAKE.
const cancelWord = translate("en", "common.cancel");

function open(
  props: Partial<React.ComponentProps<typeof ConfirmDialog>> = {},
  message = "FAKE Remove FAKE letter.pdf for good?",
) {
  const onConfirm = vi.fn();
  const onCancel = vi.fn();
  render(
    <ConfirmDialog
      title="FAKE Remove this document?"
      confirmLabel="FAKE Remove it"
      onConfirm={onConfirm}
      onCancel={onCancel}
      {...props}
    >
      {message}
    </ConfirmDialog>,
  );
  return { onConfirm, onCancel };
}
const cancelButton = () => screen.getByRole("button", { name: cancelWord });
const confirmButton = () =>
  screen.getByRole("button", { name: "FAKE Remove it" });

describe("the confirmation dialog", () => {
  afterEach(cleanup);

  it("is an alert dialog named by its title and described by its message", () => {
    open();
    const dialog = screen.getByRole("alertdialog", {
      name: "FAKE Remove this document?",
    });
    expect(dialog).toHaveAccessibleDescription(
      "FAKE Remove FAKE letter.pdf for good?",
    );
    expect(dialog).toHaveAttribute("aria-modal", "true");
  });

  it("offers Cancel and the confirming button, and nothing else", () => {
    open();
    expect(
      screen.getAllByRole("button").map((button) => button.textContent),
    ).toEqual([cancelWord, "FAKE Remove it"]);
  });

  it("says another word for Cancel when it is given one", () => {
    open({ cancelLabel: "FAKE Keep it" });
    expect(screen.getByRole("button", { name: "FAKE Keep it" })).toBeVisible();
    expect(screen.queryByRole("button", { name: cancelWord })).toBeNull();
  });

  it("puts what it is about above the message, outside the words read when it opens", () => {
    open({
      details: <ul aria-label="FAKE documents">{<li>FAKE a.pdf</li>}</ul>,
    });
    const list = screen.getByRole("list", { name: "FAKE documents" });
    const message = screen.getByText("FAKE Remove FAKE letter.pdf for good?");
    // Before the message in the page, and not part of what describes the dialog.
    expect(
      list.compareDocumentPosition(message) & Node.DOCUMENT_POSITION_FOLLOWING,
    ).toBeTruthy();
    expect(screen.getByRole("alertdialog")).toHaveAccessibleDescription(
      "FAKE Remove FAKE letter.pdf for good?",
    );
  });

  it("takes the first focus on Cancel, so that Enter cannot confirm", async () => {
    const { onConfirm, onCancel } = open();
    expect(cancelButton()).toHaveFocus();
    await userEvent.keyboard("{Enter}");
    expect(onCancel).toHaveBeenCalledOnce();
    expect(onConfirm).not.toHaveBeenCalled();
  });

  it("keeps Cancel first even when something before it could take the focus", () => {
    open({
      details: (
        <div tabIndex={0} aria-label="FAKE long list">
          FAKE many names
        </div>
      ),
    });
    expect(cancelButton()).toHaveFocus();
  });

  it("confirms once, and only when the confirming button is pressed", () => {
    const { onConfirm, onCancel } = open();
    expect(onConfirm).not.toHaveBeenCalled();
    fireEvent.click(confirmButton());
    expect(onConfirm).toHaveBeenCalledOnce();
    expect(onCancel).not.toHaveBeenCalled();
  });

  it("cancels once when Cancel is pressed, and confirms nothing", () => {
    const { onConfirm, onCancel } = open();
    fireEvent.click(cancelButton());
    expect(onCancel).toHaveBeenCalledOnce();
    expect(onConfirm).not.toHaveBeenCalled();
  });

  it("cancels on Escape, and confirms nothing", async () => {
    const { onConfirm, onCancel } = open();
    await userEvent.keyboard("{Escape}");
    expect(onCancel).toHaveBeenCalledOnce();
    expect(onConfirm).not.toHaveBeenCalled();
  });

  it("cancels on a click outside it, but not on one inside it", () => {
    const { onConfirm, onCancel } = open();
    fireEvent.mouseDown(screen.getByRole("alertdialog"));
    fireEvent.mouseDown(screen.getByText("FAKE Remove this document?"));
    expect(onCancel).not.toHaveBeenCalled();
    fireEvent.mouseDown(
      screen.getByRole("alertdialog").parentElement as HTMLElement,
    );
    expect(onCancel).toHaveBeenCalledOnce();
    expect(onConfirm).not.toHaveBeenCalled();
  });

  it("marks the confirming button as a danger only when asked", () => {
    open({ danger: true });
    expect(confirmButton()).toHaveClass("danger");
    expect(confirmButton()).not.toHaveClass("primary");
    cleanup();
    open();
    expect(confirmButton()).toHaveClass("primary");
    expect(confirmButton()).not.toHaveClass("danger");
  });

  it("keeps Tab inside, going round between the two buttons", async () => {
    open();
    expect(cancelButton()).toHaveFocus();
    await userEvent.tab();
    expect(confirmButton()).toHaveFocus();
    await userEvent.tab();
    expect(cancelButton()).toHaveFocus();
    await userEvent.tab({ shift: true });
    expect(confirmButton()).toHaveFocus();
  });

  it("gives the focus back to what opened it once it closes", async () => {
    function Opener() {
      const [asking, setAsking] = useState(false);
      return (
        <>
          <button onClick={() => setAsking(true)}>FAKE Open</button>
          {asking && (
            <ConfirmDialog
              title="FAKE Sure?"
              confirmLabel="FAKE Yes"
              onConfirm={() => setAsking(false)}
              onCancel={() => setAsking(false)}
            >
              FAKE message
            </ConfirmDialog>
          )}
        </>
      );
    }
    render(<Opener />);
    const opener = screen.getByRole("button", { name: "FAKE Open" });
    opener.focus();
    await userEvent.keyboard("{Enter}");
    expect(screen.getByRole("alertdialog")).toBeVisible();
    await userEvent.keyboard("{Escape}");
    expect(screen.queryByRole("alertdialog")).toBeNull();
    expect(opener).toHaveFocus();
  });
});
