import { afterEach, describe, expect, it, vi } from "vitest";
import {
  AUTO_LOCK_MAX,
  AUTO_LOCK_MIN,
  AUTO_LOCK_OPTIONS,
  DEFAULT_AUTO_LOCK_MINUTES,
  normalizeAutoLockMinutes,
  persistAutoLockMinutes,
  readAutoLockMinutes,
} from "./autoLock";

// The automatic lock delay, kept on this device outside the vault. Whatever is read back is checked:
// a value out of range, fractional or not a number is the default, never a delay of zero or a day.
const KEY = "mycarlos.autoLockMinutes.v1";

describe("the automatic lock delay's range", () => {
  it("offers every whole minute from one to fifteen, in order", () => {
    expect(AUTO_LOCK_OPTIONS).toEqual([
      1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15,
    ]);
    expect(AUTO_LOCK_OPTIONS[0]).toBe(AUTO_LOCK_MIN);
    expect(AUTO_LOCK_OPTIONS.at(-1)).toBe(AUTO_LOCK_MAX);
  });
});

describe("normalizing a delay", () => {
  it.each([1, 5, 15, "7", "15"])(
    "keeps %j, which is a whole minute in range",
    (value) => {
      expect(normalizeAutoLockMinutes(value)).toBe(Number(value));
    },
  );

  it.each([
    0,
    16,
    -3,
    2.5,
    "2.5",
    "",
    "abc",
    null,
    undefined,
    NaN,
    Infinity,
    {},
    [],
  ])("falls back to the default for %j", (value) => {
    expect(normalizeAutoLockMinutes(value)).toBe(DEFAULT_AUTO_LOCK_MINUTES);
  });
});

describe("the delay kept on this device", () => {
  afterEach(() => {
    window.localStorage.removeItem(KEY);
    vi.restoreAllMocks();
  });

  it("is the default when nothing was saved", () => {
    window.localStorage.removeItem(KEY);
    expect(readAutoLockMinutes()).toBe(DEFAULT_AUTO_LOCK_MINUTES);
  });

  it("reads back what was saved", () => {
    persistAutoLockMinutes(9);
    expect(window.localStorage.getItem(KEY)).toBe("9");
    expect(readAutoLockMinutes()).toBe(9);
  });

  it("does not trust a saved value that is out of range or not a number", () => {
    for (const saved of ["0", "99", "soon", "3.5"]) {
      window.localStorage.setItem(KEY, saved);
      expect(readAutoLockMinutes()).toBe(DEFAULT_AUTO_LOCK_MINUTES);
    }
  });

  it("falls back to the default when webview storage cannot be read", () => {
    vi.spyOn(Storage.prototype, "getItem").mockImplementation(() => {
      throw new Error("FAKE storage unavailable");
    });
    expect(readAutoLockMinutes()).toBe(DEFAULT_AUTO_LOCK_MINUTES);
  });

  it("does not throw when webview storage cannot be written", () => {
    vi.spyOn(Storage.prototype, "setItem").mockImplementation(() => {
      throw new Error("FAKE storage full");
    });
    expect(() => persistAutoLockMinutes(4)).not.toThrow();
  });
});
