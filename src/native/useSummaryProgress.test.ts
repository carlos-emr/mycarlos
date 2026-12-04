import { act, renderHook } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { PROGRESS_TICK_MS, useSummaryProgress } from "./useSummaryProgress";

// useSummaryProgress (#72): the hook around the pure progress model (tested in
// summaryProgress.test.ts). What is checked here is its wiring: the events go in
// with the clock's time, the clock is looked at only while a summary is being
// made, and reset starts over. Counts only, as the helper sends them.

const START = Date.UTC(2026, 11, 4, 10, 0, 0);

beforeEach(() => {
  vi.useFakeTimers();
  vi.setSystemTime(START);
});

afterEach(() => {
  vi.useRealTimers();
});

const reading = (done: number, total: number, estimateSeconds?: number) => ({
  answerId: "FAKE-answer",
  stage: "reading" as const,
  done,
  total,
  ...(estimateSeconds === undefined ? {} : { estimateSeconds }),
});

describe("useSummaryProgress", () => {
  it("starts before the helper's first word, then follows its events", () => {
    const { result } = renderHook(() => useSummaryProgress(true));
    expect(result.current.view).toEqual({
      stage: "before",
      percent: null,
      minutesLeft: null,
      slower: false,
      statusSaysSlower: false,
    });

    act(() => result.current.onProgress(reading(1, 4, 90)));

    expect(result.current.view).toMatchObject({
      stage: "reading",
      percent: 25,
      minutesLeft: 2,
      slower: false,
    });
  });

  it("says the run is slower once it passes the time shown, from the clock it looks at each second", () => {
    const { result } = renderHook(() => useSummaryProgress(true));
    act(() => result.current.onProgress(reading(1, 4, 90))); // 2 minutes shown

    act(() => vi.advanceTimersByTime(2 * 60_000));
    expect(result.current.view.slower).toBe(false);
    act(() => vi.advanceTimersByTime(PROGRESS_TICK_MS));
    expect(result.current.view).toMatchObject({
      slower: true,
      minutesLeft: null,
      statusSaysSlower: true,
    });
  });

  it("does not look at the clock while no summary is being made", () => {
    const { result, rerender } = renderHook(
      ({ active }) => useSummaryProgress(active),
      { initialProps: { active: false } },
    );
    expect(vi.getTimerCount()).toBe(0);
    act(() => result.current.onProgress(reading(1, 4, 90)));
    act(() => vi.advanceTimersByTime(10 * 60_000));
    expect(result.current.view.slower).toBe(false);

    // Once a summary is being made, the next look says what the time is.
    rerender({ active: true });
    act(() => vi.advanceTimersByTime(PROGRESS_TICK_MS));
    expect(result.current.view.slower).toBe(true);
  });

  it("stops looking at the clock when the summary ends or the panel goes", () => {
    const { result, rerender, unmount } = renderHook(
      ({ active }) => useSummaryProgress(active),
      { initialProps: { active: true } },
    );
    expect(vi.getTimerCount()).toBe(1);
    act(() => result.current.onProgress(reading(1, 4, 90)));

    rerender({ active: false });
    expect(vi.getTimerCount()).toBe(0);
    act(() => vi.advanceTimersByTime(10 * 60_000));
    expect(result.current.view.slower).toBe(false);

    rerender({ active: true });
    expect(vi.getTimerCount()).toBe(1);
    unmount();
    expect(vi.getTimerCount()).toBe(0);
  });

  it("starts over on reset, and keeps the same reset and onProgress between renders", () => {
    const { result, rerender } = renderHook(() => useSummaryProgress(true));
    const { reset, onProgress } = result.current;
    act(() => onProgress(reading(3, 4, 90)));
    act(() => vi.advanceTimersByTime(3 * 60_000));
    expect(result.current.view.slower).toBe(true);

    act(() => reset());

    expect(result.current.view).toEqual({
      stage: "before",
      percent: null,
      minutesLeft: null,
      slower: false,
      statusSaysSlower: false,
    });
    rerender();
    expect(result.current.reset).toBe(reset);
    expect(result.current.onProgress).toBe(onProgress);
  });
});
