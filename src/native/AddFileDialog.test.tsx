import { cleanup, fireEvent, render, screen } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { setLocaleOverride } from "../i18n";
import {
  AddFileDialog,
  LibraryAddActions,
  type AddFileChoice,
} from "./AddFileDialog";

// The library's Add file dialog and its two buttons, by themselves. The library's own tests open
// it on the way to an import; these are its rules: what closes it and what does not, that a
// choice closes it before it starts, and that the buttons are off while the library is busy.
// FAKE data only.

beforeEach(() => setLocaleOverride("en"));
afterEach(cleanup);

function choices(onChoose = vi.fn()): {
  list: AddFileChoice[];
  order: string[];
} {
  const order: string[] = [];
  const list: AddFileChoice[] = [
    {
      id: "document",
      label: "FAKE Document",
      icon: "plus",
      disabled: false,
      onChoose: () => {
        order.push("chose document");
        onChoose("document");
      },
    },
    {
      id: "video",
      label: "FAKE Video",
      icon: "plus",
      disabled: true,
      onChoose: () => onChoose("video"),
    },
  ];
  return { list, order };
}

describe("AddFileDialog", () => {
  it("closes before the choice starts, so the choice's own picker is not under the dialog", () => {
    const { list, order } = choices();
    const onClose = vi.fn(() => order.push("closed"));
    render(<AddFileDialog choices={list} onClose={onClose} />);
    expect(screen.getByRole("dialog", { name: "Add file" })).toHaveAttribute(
      "aria-modal",
      "true",
    );
    fireEvent.click(screen.getByRole("button", { name: "FAKE Document" }));
    expect(order).toEqual(["closed", "chose document"]);
  });

  it("offers a choice that is turned off, but it does nothing", () => {
    const onChoose = vi.fn();
    const onClose = vi.fn();
    render(
      <AddFileDialog choices={choices(onChoose).list} onClose={onClose} />,
    );
    const video = screen.getByRole("button", { name: "FAKE Video" });
    expect(video).toBeDisabled();
    fireEvent.click(video);
    expect(onChoose).not.toHaveBeenCalled();
    expect(onClose).not.toHaveBeenCalled();
  });

  it("closes on Cancel, on Escape and on a press outside it, but not on a press inside it", () => {
    const onChoose = vi.fn();
    const onClose = vi.fn();
    render(
      <AddFileDialog choices={choices(onChoose).list} onClose={onClose} />,
    );
    const dialog = screen.getByRole("dialog", { name: "Add file" });
    fireEvent.mouseDown(dialog);
    fireEvent.mouseDown(screen.getByRole("heading", { name: "Add file" }));
    expect(onClose).not.toHaveBeenCalled();
    fireEvent.mouseDown(dialog.parentElement!);
    expect(onClose).toHaveBeenCalledTimes(1);
    fireEvent.keyDown(document.activeElement ?? dialog, { key: "Escape" });
    expect(onClose).toHaveBeenCalledTimes(2);
    fireEvent.click(screen.getByRole("button", { name: "Cancel" }));
    expect(onClose).toHaveBeenCalledTimes(3);
    expect(onChoose).not.toHaveBeenCalled();
  });
});

describe("LibraryAddActions", () => {
  it("opens the dialog from Add file and makes a folder from New folder", () => {
    const onOpen = vi.fn();
    const onNewFolder = vi.fn();
    render(
      <LibraryAddActions
        disabled={false}
        working={false}
        onOpen={onOpen}
        onNewFolder={onNewFolder}
      />,
    );
    const add = screen.getByRole("button", { name: "Add file" });
    expect(add).toHaveAttribute("aria-haspopup", "dialog");
    fireEvent.click(add);
    expect(onOpen).toHaveBeenCalledTimes(1);
    expect(add).toHaveFocus();
    fireEvent.click(screen.getByRole("button", { name: "New folder" }));
    expect(onNewFolder).toHaveBeenCalledTimes(1);
  });

  it("says it is working and turns both off while the library is busy, and both off when it cannot add", () => {
    const { rerender } = render(
      <LibraryAddActions
        disabled={false}
        working
        onOpen={vi.fn()}
        onNewFolder={vi.fn()}
      />,
    );
    expect(screen.getByRole("button", { name: "Working…" })).toBeDisabled();
    expect(screen.getByRole("button", { name: "New folder" })).toBeDisabled();
    rerender(
      <LibraryAddActions
        disabled
        working={false}
        onOpen={vi.fn()}
        onNewFolder={vi.fn()}
      />,
    );
    expect(screen.getByRole("button", { name: "Add file" })).toBeDisabled();
    expect(screen.getByRole("button", { name: "New folder" })).toBeDisabled();
  });
});
