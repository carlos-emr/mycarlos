import { act, renderHook } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";
import { SMALL_WINDOW, useMediaMatch } from "./smallWindow";

// useMediaMatch: whether a media query matches the window now, and again each
// time that changes. The webview's matchMedia is replaced by a fake list per
// query, so a test can say when the window changes.

type Listener = () => void;

function fakeList(matches: boolean) {
  const listeners = new Set<Listener>();
  const list = {
    matches,
    addEventListener: vi.fn((type: string, listener: Listener) => {
      if (type === "change") listeners.add(listener);
    }),
    removeEventListener: vi.fn((type: string, listener: Listener) => {
      if (type === "change") listeners.delete(listener);
    }),
    listening: () => listeners.size,
    /** The window changed: the list says so, as a browser does. */
    change(next: boolean) {
      list.matches = next;
      for (const listener of listeners) listener();
    },
  };
  return list;
}

function stubMatchMedia(lists: Record<string, ReturnType<typeof fakeList>>) {
  const matchMedia = vi.fn((query: string) => {
    const list = lists[query];
    if (!list) throw new Error(`no fake list for ${query}`);
    return list;
  });
  vi.stubGlobal("matchMedia", matchMedia);
  return matchMedia;
}

afterEach(() => {
  vi.unstubAllGlobals();
});

describe("useMediaMatch", () => {
  it("says whether the query matches now, asking about that query", () => {
    const small = fakeList(true);
    const matchMedia = stubMatchMedia({ [SMALL_WINDOW]: small });

    const { result } = renderHook(() => useMediaMatch(SMALL_WINDOW));

    expect(result.current).toBe(true);
    expect(matchMedia).toHaveBeenCalledWith(SMALL_WINDOW);
  });

  it("follows the window each time it changes, and stops listening when it goes", () => {
    const small = fakeList(false);
    stubMatchMedia({ [SMALL_WINDOW]: small });
    const { result, unmount } = renderHook(() => useMediaMatch(SMALL_WINDOW));
    expect(result.current).toBe(false);
    expect(small.listening()).toBe(1);

    act(() => small.change(true));
    expect(result.current).toBe(true);
    act(() => small.change(false));
    expect(result.current).toBe(false);

    unmount();
    expect(small.listening()).toBe(0);
  });

  it("answers for a new query at once, and listens only to that one", () => {
    const narrow = fakeList(false);
    const short = fakeList(true);
    stubMatchMedia({
      "(max-width: 10em)": narrow,
      "(max-height: 10em)": short,
    });
    const { result, rerender } = renderHook(
      ({ query }) => useMediaMatch(query),
      { initialProps: { query: "(max-width: 10em)" } },
    );
    expect(result.current).toBe(false);

    rerender({ query: "(max-height: 10em)" });

    expect(result.current).toBe(true);
    expect(narrow.listening()).toBe(0);
    expect(short.listening()).toBe(1);
    // The old query's changes no longer count.
    act(() => narrow.change(true));
    act(() => short.change(false));
    expect(result.current).toBe(false);
  });

  it("is false, and does not fail, in a webview without matchMedia", () => {
    vi.stubGlobal("matchMedia", undefined);
    const { result, unmount } = renderHook(() => useMediaMatch(SMALL_WINDOW));
    expect(result.current).toBe(false);
    unmount();
  });

  it("is written in em, so the browser's zoom counts", () => {
    // 1280 x 800 at 200% zoom is 640 x 400 to the page (43.75em = 700px,
    // 37.5em = 600px at the default text size).
    expect(SMALL_WINDOW).toBe("(max-width: 43.75em), (max-height: 37.5em)");
  });
});
