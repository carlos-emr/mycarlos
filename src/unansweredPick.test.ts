import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import {
  UNANSWERED_PICK_WAIT_MS,
  settleUnansweredPick,
  tracePick,
} from "./unansweredPick";

// The page's visibility, as Android sets it when the picker activity comes and goes.
let visibility: DocumentVisibilityState = "visible";
const show = (state: DocumentVisibilityState) => {
  visibility = state;
  document.dispatchEvent(new Event("visibilitychange"));
};
let traced: string[] = [];

beforeEach(() => {
  vi.useFakeTimers();
  visibility = "visible";
  traced = [];
  Object.defineProperty(document, "visibilityState", {
    configurable: true,
    get: () => visibility,
  });
  Object.defineProperty(window, "MyCarlosPicker", {
    configurable: true,
    value: { settled: (word: string) => traced.push(word) },
  });
});

afterEach(() => {
  vi.useRealTimers();
  Reflect.deleteProperty(document, "visibilityState");
  Reflect.deleteProperty(window, "MyCarlosPicker");
});

/** A picker whose answer the test gives, or never gives. */
function picker<T>() {
  let answer!: (value: T) => void;
  let refuse!: (error: unknown) => void;
  const pick = new Promise<T>((resolve, reject) => {
    answer = resolve;
    refuse = reject;
  });
  return { pick, answer, refuse };
}

/** Where a promise stands, without waiting for it. */
async function state<T>(promise: Promise<T>) {
  let seen: { settled: boolean; value?: T } = { settled: false };
  void promise.then((value) => (seen = { settled: true, value }));
  await vi.advanceTimersByTimeAsync(0);
  return seen;
}

describe("an import pick the picker never answers (#706)", () => {
  it("settles as nothing picked once the page has been back in front for the wait, and not before", async () => {
    const { pick } = picker<string | null>();
    const onLate = vi.fn();
    const settled = settleUnansweredPick(pick, null, onLate);
    // The picker is in front: however long the patient chooses, nothing is timed.
    show("hidden");
    await vi.advanceTimersByTimeAsync(10 * 60 * 1000);
    expect((await state(settled)).settled).toBe(false);
    // Back from the picker: the wait starts now.
    show("visible");
    await vi.advanceTimersByTimeAsync(UNANSWERED_PICK_WAIT_MS - 1);
    expect((await state(settled)).settled).toBe(false);
    await vi.advanceTimersByTimeAsync(1);
    expect(await state(settled)).toEqual({ settled: true, value: null });
    expect(traced).toEqual(["unanswered"]);
    expect(onLate).not.toHaveBeenCalled();
  });

  it("is never timed where the picker does not hide the page (a computer's dialog)", async () => {
    const { pick, answer } = picker<string | null>();
    const settled = settleUnansweredPick(pick, null, vi.fn());
    await vi.advanceTimersByTimeAsync(60 * 60 * 1000);
    expect((await state(settled)).settled).toBe(false);
    answer("pick-1");
    expect(await settled).toBe("pick-1");
    expect(traced).toEqual(["picked"]);
  });

  it("starts the whole wait again when the page is hidden once more before it ends", async () => {
    const { pick } = picker<string | null>();
    const settled = settleUnansweredPick(pick, null, vi.fn());
    show("hidden");
    show("visible");
    await vi.advanceTimersByTimeAsync(UNANSWERED_PICK_WAIT_MS - 1_000);
    show("hidden");
    await vi.advanceTimersByTimeAsync(UNANSWERED_PICK_WAIT_MS * 2);
    expect((await state(settled)).settled).toBe(false);
    show("visible");
    await vi.advanceTimersByTimeAsync(UNANSWERED_PICK_WAIT_MS - 1);
    expect((await state(settled)).settled).toBe(false);
    await vi.advanceTimersByTimeAsync(1);
    expect(await state(settled)).toEqual({ settled: true, value: null });
  });

  it("takes an answer that comes within the wait, once, and stops waiting", async () => {
    for (const [answerWith, word] of [
      ["pick-1", "picked"],
      [null, "cancelled"],
    ] as const) {
      traced = [];
      const { pick, answer } = picker<string | null>();
      const onLate = vi.fn();
      const settled = settleUnansweredPick(pick, null, onLate);
      show("hidden");
      show("visible");
      await vi.advanceTimersByTimeAsync(UNANSWERED_PICK_WAIT_MS - 1);
      answer(answerWith);
      expect(await settled).toBe(answerWith);
      // The wait that was running ends with the answer: it settles nothing more.
      await vi.advanceTimersByTimeAsync(UNANSWERED_PICK_WAIT_MS * 2);
      expect(traced).toEqual([word]);
      expect(onLate).not.toHaveBeenCalled();
    }
  });

  it("passes on a refusal that comes within the wait", async () => {
    const { pick, refuse } = picker<string | null>();
    const settled = settleUnansweredPick(pick, null, vi.fn());
    show("hidden");
    refuse(new Error("refused"));
    await expect(settled).rejects.toThrow("refused");
    expect(traced).toEqual([]);
  });

  it("hands files picked after the wait to onLate, once, without settling the pick again", async () => {
    const { pick, answer } = picker<string | null>();
    const onLate = vi.fn();
    const settled = settleUnansweredPick(pick, null, onLate);
    show("hidden");
    show("visible");
    await vi.advanceTimersByTimeAsync(UNANSWERED_PICK_WAIT_MS);
    expect(await settled).toBeNull();
    answer("pick-late");
    await vi.advanceTimersByTimeAsync(0);
    expect(onLate).toHaveBeenCalledTimes(1);
    expect(onLate).toHaveBeenCalledWith("pick-late");
    // The pick itself stays settled as it was.
    expect(await settled).toBeNull();
    expect(traced).toEqual(["unanswered", "late pick"]);
  });

  it("only traces a late cancel or a late refusal: nothing is imported and nothing is thrown", async () => {
    const late = picker<string | null>();
    const onLate = vi.fn();
    const first = settleUnansweredPick(late.pick, null, onLate);
    const refused = picker<string | null>();
    const second = settleUnansweredPick(refused.pick, null, onLate);
    show("hidden");
    show("visible");
    await vi.advanceTimersByTimeAsync(UNANSWERED_PICK_WAIT_MS);
    expect(await first).toBeNull();
    expect(await second).toBeNull();
    late.answer(null);
    refused.refuse(new Error("refused late"));
    await vi.advanceTimersByTimeAsync(0);
    expect(onLate).not.toHaveBeenCalled();
    expect(traced).toEqual([
      "unanswered",
      "unanswered",
      "late cancel",
      "late refusal",
    ]);
  });
});

describe("the picker trace", () => {
  it("does nothing where the Android activity offers no trace, or refuses it", () => {
    Reflect.deleteProperty(window, "MyCarlosPicker");
    expect(() => tracePick("cancelled")).not.toThrow();
    Object.defineProperty(window, "MyCarlosPicker", {
      configurable: true,
      value: {
        settled: () => {
          throw new Error("refused");
        },
      },
    });
    expect(() => tracePick("cancelled")).not.toThrow();
  });
});
