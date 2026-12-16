import {
  act,
  cleanup,
  fireEvent,
  render,
  screen,
} from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { setLocaleOverride } from "../i18n";
import type { VaultFolder, VaultRecord } from "../vault";
import { RecordDetails } from "./RecordDetails";

// Where the focus goes after Move, in a document's details (RecordDetails.tsx lines 116-118,
// which its own tests do not reach). Move turns itself off while the move runs and stays off
// after (the document is now where the list says), so the focus would fall out of the dialog: it
// goes back to "Move to" once the move has finished, and only after a Move. FAKE data only.

beforeEach(() => act(() => setLocaleOverride("en")));
afterEach(() => {
  cleanup();
  act(() => setLocaleOverride(null));
});

const FOLDERS: VaultFolder[] = [
  {
    id: "f1",
    profileId: "p1",
    parentId: null,
    name: "FAKE Letters",
    createdAtMs: 1,
  },
  {
    id: "f2",
    profileId: "p1",
    parentId: null,
    name: "FAKE Results",
    createdAtMs: 1,
  },
];

const record = (folderIds: string[]): VaultRecord => ({
  id: "r1",
  profileId: "p1",
  folderIds,
  displayName: "FAKE letter.pdf",
  sourceLabel: "Manual import — unverified",
  mediaType: "application/pdf",
  plaintextSize: 2048,
  importedAtMs: 1_700_000_000_000,
  available: true,
});

function details() {
  const onMove = vi.fn(() => Promise.resolve());
  const view = (busy: boolean, folderIds: string[]) => (
    <RecordDetails
      record={record(folderIds)}
      folders={FOLDERS}
      busy={busy}
      readOnly={false}
      unreadable={false}
      notice=""
      onClose={vi.fn()}
      onRename={vi.fn()}
      onMove={onMove}
      onHide={vi.fn()}
      onExport={vi.fn()}
    />
  );
  const { rerender } = render(view(false, ["f1"]));
  return {
    onMove,
    /** The library's side of a move: busy while it runs, then the document where it went. */
    library: (busy: boolean, folderIds: string[]) =>
      act(() => rerender(view(busy, folderIds))),
    moveTo: () => screen.getByRole("combobox", { name: "Move to" }),
    moveButton: () => screen.getByRole("button", { name: "Move" }),
  };
}

describe("RecordDetails: the focus after Move", () => {
  it("goes back to Move to once the move has finished", () => {
    const { onMove, library, moveTo, moveButton } = details();
    fireEvent.change(moveTo(), { target: { value: "f2" } });
    moveButton().focus();
    fireEvent.click(moveButton());
    expect(onMove).toHaveBeenCalledWith("f2");
    library(true, ["f1"]);
    expect(moveTo()).not.toHaveFocus();
    library(false, ["f2"]);
    expect(moveTo()).toHaveFocus();
    expect(moveTo()).toHaveValue("f2");
  });

  it("is left where it is when the library is busy for something else", () => {
    const { library, moveTo } = details();
    const close = screen.getByRole("button", {
      name: "Close document details",
    });
    close.focus();
    library(true, ["f1"]);
    library(false, ["f1"]);
    expect(moveTo()).not.toHaveFocus();
    expect(close).toHaveFocus();
  });
});
