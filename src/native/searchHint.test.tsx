import { act, render, renderHook } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";
import { searchHintIsCut, useSearchHintCut } from "./searchHint";

// #732: the search box's hint moves above the typing line where it would be cut off as a
// placeholder. These run in a real browser, so the box is laid out and the text measured.
const HINT =
  "Search everything in FAKE Alexandra Margaret Featherstonehaugh-Worthington";

function searchBox(width: number, withIcon = true) {
  const view = render(
    <label
      data-testid="box"
      style={{
        display: "flex",
        columnGap: "8px",
        padding: "0 12px",
        width: `${width}px`,
        boxSizing: "border-box",
        font: "16px sans-serif",
      }}
    >
      {withIcon && (
        <svg width="20" height="20" aria-hidden="true">
          <rect width="20" height="20" />
        </svg>
      )}
      <input
        style={{
          flex: "1",
          minWidth: 0,
          padding: "0 6px",
          // As the library's own search field: the box draws the border, the field none.
          border: 0,
          font: "16px sans-serif",
        }}
      />
    </label>,
  );
  return view.container.querySelector("label")!;
}

/** The hidden copies of `hint` the hook puts on the page to see text-size changes. */
const probes = (hint: string) =>
  [...document.body.querySelectorAll('span[aria-hidden="true"]')].filter(
    (span) => span.textContent === hint,
  );

describe("searchHintIsCut", () => {
  it("says a long hint is cut in a narrow box and whole in a wide one", () => {
    expect(searchHintIsCut(searchBox(160), HINT)).toBe(true);
    expect(searchHintIsCut(searchBox(1200), HINT)).toBe(false);
  });

  it("counts the icon, the gap and the paddings as no room for the hint", () => {
    // Find a width where the hint just fits the box's whole inner width, then check that the
    // icon and the gaps beside it are taken away: the same box with its icon cuts the hint.
    const canvas = document.createElement("canvas").getContext("2d")!;
    canvas.font = "16px sans-serif";
    const text = Math.ceil(canvas.measureText(HINT).width);
    // The box's padding (24), the gap (8, taken whether or not an icon is drawn: the library's
    // box always has one) and the input's padding (12): fits without the icon.
    const width = text + 24 + 8 + 12 + 2;
    expect(searchHintIsCut(searchBox(width, false), HINT)).toBe(false);
    // The 20px icon makes it cut.
    expect(searchHintIsCut(searchBox(width, true), HINT)).toBe(true);
  });

  it("says nothing is cut with no hint, or in a box with no typing line", () => {
    expect(searchHintIsCut(searchBox(40), "")).toBe(false);
    const empty = render(<label data-testid="bare">FAKE label</label>);
    expect(searchHintIsCut(empty.getByTestId("bare"), HINT)).toBe(false);
  });
});

describe("useSearchHintCut", () => {
  afterEach(() => vi.restoreAllMocks());

  it("is false with no box yet, and adds nothing to the page", () => {
    const { result } = renderHook(() => useSearchHintCut(null, HINT));
    expect(result.current).toBe(false);
    expect(probes(HINT)).toHaveLength(0);
  });

  it("measures again when the box is narrowed and widened", async () => {
    const box = searchBox(1200);
    const { result } = renderHook(() => useSearchHintCut(box, HINT));
    expect(result.current).toBe(false);
    act(() => {
      box.style.width = "160px";
    });
    await vi.waitFor(() => expect(result.current).toBe(true));
    act(() => {
      box.style.width = "1200px";
    });
    await vi.waitFor(() => expect(result.current).toBe(false));
  });

  it("measures again when the text grows and the box keeps its size", async () => {
    const box = searchBox(700);
    // The library's box has a minimum height that already fits the larger text, so the box
    // itself does not change size at all.
    box.style.height = "80px";
    const { result } = renderHook(() => useSearchHintCut(box, HINT));
    expect(result.current).toBe(false);
    // Let the observers' first reports (one per element, on the next frame) go by, so that only
    // a change of size can measure again.
    for (let frame = 0; frame < 3; frame += 1)
      await new Promise((resolve) => requestAnimationFrame(resolve));
    expect(result.current).toBe(false);
    // The reader's text size: the box's own width is unchanged, only the text grows. The hidden
    // copy of the hint changes size with it, which is what is observed.
    act(() => {
      box.querySelector("input")!.style.font = "40px sans-serif";
      for (const probe of probes(HINT))
        (probe as HTMLElement).style.font = "40px sans-serif";
    });
    await vi.waitFor(() => expect(result.current).toBe(true));
  });

  it("measures a new hint, and keeps one hidden copy of the current hint only", async () => {
    const box = searchBox(400);
    const { result, rerender, unmount } = renderHook(
      ({ hint }) => useSearchHintCut(box, hint),
      { initialProps: { hint: "FAKE short" } },
    );
    expect(result.current).toBe(false);
    expect(probes("FAKE short")).toHaveLength(1);
    rerender({ hint: HINT });
    await vi.waitFor(() => expect(result.current).toBe(true));
    expect(probes("FAKE short")).toHaveLength(0);
    expect(probes(HINT)).toHaveLength(1);
    unmount();
    expect(probes(HINT)).toHaveLength(0);
  });

  it("measures a new box that replaces the old one", async () => {
    const wide = searchBox(1200);
    const { result, rerender } = renderHook(
      ({ box }) => useSearchHintCut(box, HINT),
      { initialProps: { box: wide } },
    );
    expect(result.current).toBe(false);
    rerender({ box: searchBox(160) });
    await vi.waitFor(() => expect(result.current).toBe(true));
  });

  it("stays false where the page cannot be measured", () => {
    vi.stubGlobal("ResizeObserver", undefined);
    try {
      const box = searchBox(160);
      const { result } = renderHook(() => useSearchHintCut(box, HINT));
      expect(result.current).toBe(false);
      expect(probes(HINT)).toHaveLength(0);
    } finally {
      vi.unstubAllGlobals();
    }
  });
});
