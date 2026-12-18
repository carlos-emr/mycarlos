import { act, renderHook } from "@testing-library/react";
import type { DragEvent } from "react";
import { describe, expect, it, vi } from "vitest";
import { useVaultDragDrop } from "./useVaultDragDrop";

function dragEvent(payload = ""): DragEvent {
  return {
    preventDefault: vi.fn(),
    stopPropagation: vi.fn(),
    dataTransfer: {
      effectAllowed: "none",
      dropEffect: "none",
      setData: vi.fn(),
      getData: () => payload,
    },
  } as unknown as DragEvent;
}

describe("vault drag and drop guards", () => {
  it("cancels a drag when the vault becomes busy or read-only before drop", () => {
    const onMove = vi.fn();
    const { result, rerender } = renderHook(
      ({ disabled }) => useVaultDragDrop({ disabled, onMove }),
      { initialProps: { disabled: false } },
    );
    act(() =>
      result.current.startDrag(dragEvent(), {
        kind: "records",
        ids: ["record"],
      }),
    );
    rerender({ disabled: true });
    act(() => result.current.dropInto(dragEvent(), "destination"));
    expect(onMove).not.toHaveBeenCalled();
    // A cancelled drag must not reappear when the next operation finishes.
    rerender({ disabled: false });
    act(() => result.current.dropInto(dragEvent(), "destination"));
    expect(onMove).not.toHaveBeenCalled();
  });

  it("moves the item this drag started into the drop target", () => {
    const onMove = vi.fn();
    const { result } = renderHook(() =>
      useVaultDragDrop({ disabled: false, onMove }),
    );
    const started = dragEvent();
    act(() =>
      result.current.startDrag(started, { kind: "records", ids: ["record"] }),
    );
    // The transferred data names nothing another application could reuse.
    expect(started.dataTransfer.setData).toHaveBeenCalledWith(
      "application/x-mycarlos-item",
      "records",
    );
    act(() => result.current.dropInto(dragEvent(), "destination"));
    // No person named: the open person's (only the sidebar's tree names one).
    expect(onMove).toHaveBeenCalledExactlyOnceWith(
      { kind: "records", ids: ["record"] },
      "destination",
      undefined,
    );
    // Dropped on another person's folder in the tree: whose it is goes along.
    act(() =>
      result.current.startDrag(dragEvent(), {
        kind: "records",
        ids: ["record"],
      }),
    );
    act(() =>
      result.current.dropInto(dragEvent(), "their-folder", "profile-2"),
    );
    expect(onMove).toHaveBeenLastCalledWith(
      { kind: "records", ids: ["record"] },
      "their-folder",
      "profile-2",
    );
  });

  it.each([
    '{"kind":"records","ids":["record"]}',
    '{"kind":"folder","id":"folder"}',
    "not JSON",
  ])("ignores a drop this app did not start: %s", (payload) => {
    // Another application can offer the same data type with any IDs in it.
    const onMove = vi.fn();
    const { result } = renderHook(() =>
      useVaultDragDrop({ disabled: false, onMove }),
    );
    const over = dragEvent(payload);
    act(() => result.current.dragOver(over, "destination"));
    expect(over.preventDefault).not.toHaveBeenCalled();
    act(() => result.current.dropInto(dragEvent(payload), "destination"));
    expect(onMove).not.toHaveBeenCalled();
  });

  it("refuses to start a drag while the vault is busy or read-only, and no drop moves anything", () => {
    const onMove = vi.fn();
    const { result, rerender } = renderHook(
      ({ disabled }) => useVaultDragDrop({ disabled, onMove }),
      { initialProps: { disabled: true } },
    );
    const started = dragEvent();
    act(() =>
      result.current.startDrag(started, { kind: "folder", id: "folder" }),
    );
    expect(started.preventDefault).toHaveBeenCalledOnce();
    expect(started.dataTransfer.setData).not.toHaveBeenCalled();
    expect(started.dataTransfer.effectAllowed).toBe("none");
    expect(
      result.current.dragClass("row", { kind: "folder", id: "folder" }),
    ).toBe("row native-draggable");
    // Free again: the refused drag was never kept, so a drop still moves nothing.
    rerender({ disabled: false });
    act(() => result.current.dropInto(dragEvent(), "destination"));
    expect(onMove).not.toHaveBeenCalled();
  });

  it("marks the zone a drag is over as the drop target, and only that zone", () => {
    const { result } = renderHook(() =>
      useVaultDragDrop({ disabled: false, onMove: vi.fn() }),
    );
    act(() =>
      result.current.startDrag(dragEvent(), { kind: "folder", id: "folder" }),
    );
    const over = dragEvent();
    act(() => result.current.dragOver(over, "zone-a"));
    expect(over.preventDefault).toHaveBeenCalledOnce();
    // Only the innermost zone takes it: a folder inside a folder's row.
    expect(over.stopPropagation).toHaveBeenCalledOnce();
    expect(over.dataTransfer.dropEffect).toBe("move");
    expect(result.current.dropClass("zone", "zone-a")).toBe(
      "zone native-drop-target",
    );
    expect(result.current.dropClass("zone", "zone-b")).toBe("zone");
    act(() => result.current.dragOver(dragEvent(), "zone-b"));
    expect(result.current.dropClass("zone", "zone-a")).toBe("zone");
    expect(result.current.dropClass("zone", "zone-b")).toBe(
      "zone native-drop-target",
    );
  });

  it("forgets the drag and its target when the drag ends without a drop", () => {
    const onMove = vi.fn();
    const { result } = renderHook(() =>
      useVaultDragDrop({ disabled: false, onMove }),
    );
    const folder = { kind: "folder", id: "folder" } as const;
    act(() => result.current.startDrag(dragEvent(), folder));
    act(() => result.current.dragOver(dragEvent(), "zone-a"));
    act(() => result.current.dragEnd());
    expect(result.current.dropClass("zone", "zone-a")).toBe("zone");
    expect(result.current.dragClass("row", folder)).toBe(
      "row native-draggable",
    );
    // Escape, then a drop arriving anyway (another application's): nothing moves.
    const over = dragEvent();
    act(() => result.current.dragOver(over, "zone-a"));
    expect(over.preventDefault).not.toHaveBeenCalled();
    act(() => result.current.dropInto(dragEvent(), "zone-a"));
    expect(onMove).not.toHaveBeenCalled();
  });

  it("clears the drop target once dropped", () => {
    const { result } = renderHook(() =>
      useVaultDragDrop({ disabled: false, onMove: vi.fn() }),
    );
    act(() =>
      result.current.startDrag(dragEvent(), { kind: "records", ids: ["a"] }),
    );
    act(() => result.current.dragOver(dragEvent(), "zone-a"));
    act(() => result.current.dropInto(dragEvent(), "zone-a"));
    expect(result.current.dropClass("zone", "zone-a")).toBe("zone");
  });

  it("shows as dragged only what is being dragged: the folder itself, or a row holding a dragged document", () => {
    const { result } = renderHook(() =>
      useVaultDragDrop({ disabled: false, onMove: vi.fn() }),
    );
    act(() =>
      result.current.startDrag(dragEvent(), {
        kind: "records",
        ids: ["a", "b"],
      }),
    );
    const dragged = (item: Parameters<typeof result.current.dragClass>[1]) =>
      result.current.dragClass("row", item).includes("native-dragging");
    expect(dragged({ kind: "records", ids: ["b"] })).toBe(true);
    expect(dragged({ kind: "records", ids: ["c", "a"] })).toBe(true);
    expect(dragged({ kind: "records", ids: ["c"] })).toBe(false);
    expect(dragged({ kind: "records", ids: [] })).toBe(false);
    // A folder whose id is a dragged document's id is still not the drag.
    expect(dragged({ kind: "folder", id: "a" })).toBe(false);

    act(() =>
      result.current.startDrag(dragEvent(), { kind: "folder", id: "f1" }),
    );
    expect(dragged({ kind: "folder", id: "f1" })).toBe(true);
    expect(dragged({ kind: "folder", id: "f2" })).toBe(false);
    expect(dragged({ kind: "records", ids: ["f1"] })).toBe(false);
    expect(result.current.dragClass("row", { kind: "folder", id: "f1" })).toBe(
      "row native-draggable native-dragging",
    );
  });
});
