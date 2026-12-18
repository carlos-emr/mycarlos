import type { ComponentProps } from "react";
import {
  act,
  cleanup,
  fireEvent,
  render,
  screen,
} from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { setLocaleOverride } from "../i18n";
import { LibrarySidebar } from "./LibrarySidebar";

// Where a document dragged onto the sidebar goes (LibrarySidebar.tsx l.202-203 and l.266-268,
// which the sidebar's own tests do not reach; the drag logic itself is useVaultDragDrop's, tested
// on its own). A drop on a person is a drop into that person's records, with no folder; a drop
// on a folder is into that folder of the person whose folders are shown. A folder can be picked
// up only in the records section and while nothing else runs. FAKE data only.

beforeEach(() => act(() => setLocaleOverride("en")));
afterEach(() => {
  cleanup();
  act(() => setLocaleOverride(null));
});

function sidebar(extra: Partial<ComponentProps<typeof LibrarySidebar>> = {}) {
  const drag = {
    startDrag: vi.fn(),
    dragOver: vi.fn(),
    dropInto: vi.fn(),
    dragEnd: vi.fn(),
    dragClass: (base: string) => base,
    dropClass: (base: string) => base,
  };
  render(
    <LibrarySidebar
      addActions={null}
      people={[
        { id: "p1", displayName: "FAKE Avery", createdAtMs: 1 },
        { id: "p2", displayName: "FAKE Blake", createdAtMs: 2 },
      ]}
      profileId="p1"
      section="records"
      sharedNew={0}
      onOpenShared={vi.fn()}
      vaultTotals={{ documents: 0, folders: 1 }}
      currentFolderId={null}
      folders={[
        {
          id: "folder-p1",
          profileId: "p1",
          parentId: null,
          name: "FAKE Results",
          createdAtMs: 1,
        },
      ]}
      records={[]}
      disabled={false}
      drag={drag}
      onOpenPerson={vi.fn()}
      onOpenFolder={vi.fn()}
      onOpenSecurity={vi.fn()}
      onOpenPreferences={vi.fn()}
      {...extra}
    />,
  );
  return drag;
}

const personButton = (name: string) =>
  screen.getByText(name, { selector: ".native-nav-name" }).closest("button")!;
const folderButton = () =>
  screen
    .getByText("FAKE Results", { selector: ".native-nav-name" })
    .closest("button")!;

describe("LibrarySidebar: dropping a document", () => {
  it("into a person, with no folder, and marks that person as the place it would go", () => {
    const drag = sidebar();
    const blake = personButton("FAKE Blake");
    fireEvent.dragOver(blake);
    expect(drag.dragOver).toHaveBeenCalledExactlyOnceWith(
      expect.anything(),
      "sidebar:person:p2",
    );
    fireEvent.drop(blake);
    expect(drag.dropInto).toHaveBeenCalledExactlyOnceWith(
      expect.anything(),
      null,
      "p2",
    );
  });

  it("into a folder, of the person whose folders are shown", () => {
    const drag = sidebar();
    const folder = folderButton();
    fireEvent.dragOver(folder);
    expect(drag.dragOver).toHaveBeenCalledExactlyOnceWith(
      expect.anything(),
      "sidebar:folder-p1",
    );
    fireEvent.drop(folder);
    expect(drag.dropInto).toHaveBeenCalledExactlyOnceWith(
      expect.anything(),
      "folder-p1",
      "p1",
    );
  });
});

describe("LibrarySidebar: picking a folder up", () => {
  it("starts a folder drag in the records section", () => {
    const drag = sidebar();
    expect(fireEvent.dragStart(folderButton())).toBe(true);
    expect(drag.startDrag).toHaveBeenCalledExactlyOnceWith(expect.anything(), {
      kind: "folder",
      id: "folder-p1",
    });
  });

  it("refuses the drag while something else runs", () => {
    const drag = sidebar({ disabled: true });
    expect(folderButton()).not.toHaveAttribute("draggable");
    expect(fireEvent.dragStart(folderButton())).toBe(false);
    expect(drag.startDrag).not.toHaveBeenCalled();
  });
});
