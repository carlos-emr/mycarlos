import { afterEach, describe, expect, it, vi } from "vitest";
import {
  AI_LABEL_STORAGE_KEY,
  aiLabelIsShort,
  aiLabelSnapshot,
  anyShortAiLabel,
  rememberShortAiLabel,
  showFullAiLabelAgain,
  subscribeAiLabel,
} from "./aiLabelPreference";

// Synthetic model hashes only.
const MODEL_A = "a".repeat(64);
const MODEL_B = "b".repeat(64);

afterEach(() => {
  vi.restoreAllMocks();
  showFullAiLabelAgain();
  window.localStorage.removeItem(AI_LABEL_STORAGE_KEY);
});

describe("the AI warning's short tag choice (#351)", () => {
  it("is off until chosen, and then on for that tool and model only", () => {
    expect(aiLabelIsShort("summary", MODEL_A)).toBe(false);
    rememberShortAiLabel("summary", MODEL_A);
    expect(aiLabelIsShort("summary", MODEL_A)).toBe(true);
    // Another model, or the other tool, has no choice made: the full sentence returns.
    expect(aiLabelIsShort("summary", MODEL_B)).toBe(false);
    expect(aiLabelIsShort("explain", MODEL_A)).toBe(false);
  });

  it("is cleared for everything by Settings", () => {
    rememberShortAiLabel("summary", MODEL_A);
    rememberShortAiLabel("explain", MODEL_B);
    expect(anyShortAiLabel()).toBe(true);
    showFullAiLabelAgain();
    expect(anyShortAiLabel()).toBe(false);
    expect(aiLabelIsShort("summary", MODEL_A)).toBe(false);
    expect(window.localStorage.getItem(AI_LABEL_STORAGE_KEY)).toBeNull();
  });

  it("names no vault, patient or document in what it stores", () => {
    rememberShortAiLabel("summary", MODEL_A);
    expect(window.localStorage.getItem(AI_LABEL_STORAGE_KEY)).toBe(
      JSON.stringify([`summary:1:${MODEL_A}`]),
    );
  });

  it("tells a listener about each change", () => {
    const listener = vi.fn();
    const stop = subscribeAiLabel(listener);
    rememberShortAiLabel("summary", MODEL_A);
    showFullAiLabelAgain();
    stop();
    rememberShortAiLabel("summary", MODEL_B);
    expect(listener).toHaveBeenCalledTimes(2);
  });

  it("keeps the choice for the session when the storage is blocked, and shows the full sentence when it cannot be read", () => {
    vi.spyOn(Storage.prototype, "setItem").mockImplementation(() => {
      throw new Error("blocked");
    });
    rememberShortAiLabel("summary", MODEL_A);
    // A stored list that is stale (the write that failed is not in it) never wins.
    const stale = vi
      .spyOn(Storage.prototype, "getItem")
      .mockReturnValue(JSON.stringify([]));
    expect(aiLabelIsShort("summary", MODEL_A)).toBe(true);
    stale.mockImplementation(() => {
      throw new Error("blocked");
    });
    expect(aiLabelIsShort("summary", MODEL_A)).toBe(true);
    // A stale stored list never wins over what could not be written.
    // Once the storage works again, a clear clears for real.
    vi.restoreAllMocks();
    showFullAiLabelAgain();
    expect(aiLabelIsShort("summary", MODEL_A)).toBe(false);
  });

  // The label re-renders through useSyncExternalStore(subscribeAiLabel, aiLabelSnapshot): the
  // snapshot must change with every choice, stay equal while nothing changes, and follow a
  // choice kept only in memory, or the tag and the full sentence would not swap.
  it("gives a snapshot that changes with each choice and only then", () => {
    expect(aiLabelSnapshot()).toBe("");
    rememberShortAiLabel("summary", MODEL_A);
    const one = aiLabelSnapshot();
    expect(one).not.toBe("");
    expect(aiLabelSnapshot()).toBe(one);
    rememberShortAiLabel("explain", MODEL_A);
    const two = aiLabelSnapshot();
    expect(two).not.toBe(one);
    showFullAiLabelAgain();
    expect(aiLabelSnapshot()).toBe("");
    rememberShortAiLabel("summary", MODEL_B);
    expect(aiLabelSnapshot()).not.toBe(one);
  });

  it("gives the snapshot of a choice kept only in memory when the storage is blocked", () => {
    vi.spyOn(Storage.prototype, "setItem").mockImplementation(() => {
      throw new Error("blocked");
    });
    rememberShortAiLabel("summary", MODEL_A);
    expect(aiLabelSnapshot()).not.toBe("");
    expect(aiLabelIsShort("summary", MODEL_A)).toBe(true);
  });

  it("ignores a stored value that is not a list of names", () => {
    window.localStorage.setItem(AI_LABEL_STORAGE_KEY, '{"summary":true}');
    expect(aiLabelIsShort("summary", MODEL_A)).toBe(false);
    window.localStorage.setItem(AI_LABEL_STORAGE_KEY, "not json");
    expect(aiLabelIsShort("summary", MODEL_A)).toBe(false);
  });
});
