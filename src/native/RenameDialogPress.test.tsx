import {
  act,
  cleanup,
  fireEvent,
  render,
  screen,
} from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { setLocaleOverride } from "../i18n";
import { humanText } from "../test/humanText";
import { RenameDialog } from "./RenameDialog";

// A press inside the rename dialog is not a press on its backdrop (RenameDialog.tsx l.187, which
// its own tests do not reach): selecting text in the name field, or pressing on the dialog's
// padding, must not close it and lose what was typed. A press on the backdrop closes it, except
// while the name is being saved. FAKE names only.

beforeEach(() => act(() => setLocaleOverride("en")));
afterEach(() => {
  cleanup();
  act(() => setLocaleOverride(null));
});

function rename() {
  let refuse!: (reason: Error) => void;
  const onSave = vi.fn(
    () => new Promise<void>((_, refused) => (refuse = refused)),
  );
  const onClose = vi.fn();
  render(
    <RenameDialog
      target={{ kind: "folder", id: "folder-1", name: "FAKE Results" }}
      readOnly={false}
      onSave={onSave}
      onClose={onClose}
    />,
  );
  return {
    onSave,
    onClose,
    // A refused save leaves the dialog open (a saved one closes it by itself, which would say
    // nothing about the backdrop).
    refused: () => act(async () => refuse(new Error("FAKE refused"))),
    field: screen.getByLabelText<HTMLInputElement>(humanText("Folder name")),
    backdrop: document.querySelector<HTMLElement>(".dialog-backdrop")!,
  };
}

describe("RenameDialog: a press", () => {
  it("inside the dialog, on the field or its padding, leaves it open with what was typed", () => {
    const { onClose, field } = rename();
    fireEvent.change(field, { target: { value: "FAKE Letters" } });
    fireEvent.mouseDown(field);
    fireEvent.mouseDown(screen.getByRole("dialog"));
    expect(onClose).not.toHaveBeenCalled();
    expect(field).toHaveValue("FAKE Letters");
  });

  it("on the backdrop closes it, but not while the name is being saved", async () => {
    const { onSave, onClose, refused, field, backdrop } = rename();
    fireEvent.change(field, { target: { value: "FAKE Letters" } });
    fireEvent.click(
      screen.getByRole("button", { name: humanText("Save name") }),
    );
    expect(onSave).toHaveBeenCalledWith("FAKE Letters");
    fireEvent.mouseDown(backdrop);
    expect(onClose).not.toHaveBeenCalled();
    await refused();
    expect(screen.getByRole("dialog")).toBeVisible();
    expect(onClose).not.toHaveBeenCalled();
    fireEvent.mouseDown(backdrop);
    expect(onClose).toHaveBeenCalledOnce();
  });
});
