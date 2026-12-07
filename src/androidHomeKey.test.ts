import { afterEach, describe, expect, it, vi } from "vitest";
import { armHomeKey, takeHomeKey } from "./androidHomeKey";

const install = (value: unknown) =>
  Object.defineProperty(window, "MyCarlosHomeKey", {
    configurable: true,
    value,
  });

afterEach(() => {
  Reflect.deleteProperty(window, "MyCarlosHomeKey");
});

describe("the Home key notice the Android activity gives the page", () => {
  it("does nothing, and says nobody pressed Home, where the activity gives none", () => {
    expect(() => armHomeKey()).not.toThrow();
    expect(takeHomeKey()).toBe(false);
  });

  it("asks the activity to listen, and reports what it answers", () => {
    const notice = { arm: vi.fn(), take: vi.fn(() => true) };
    install(notice);
    armHomeKey();
    expect(notice.arm).toHaveBeenCalledOnce();
    expect(takeHomeKey()).toBe(true);
    expect(notice.take).toHaveBeenCalledOnce();
  });

  it("takes only a true as a press", () => {
    for (const answer of [false, undefined, null, 1, "true"]) {
      install({ arm: vi.fn(), take: vi.fn(() => answer) });
      expect(takeHomeKey()).toBe(false);
    }
  });

  it("treats a refused call as no press, never as an error for the page", () => {
    install({
      arm: () => {
        throw new Error("refused");
      },
      take: () => {
        throw new Error("refused");
      },
    });
    expect(() => armHomeKey()).not.toThrow();
    expect(takeHomeKey()).toBe(false);
  });

  it("ignores an object that does not have both calls", () => {
    const arm = vi.fn();
    install({ arm });
    armHomeKey();
    expect(arm).not.toHaveBeenCalled();
    expect(takeHomeKey()).toBe(false);
  });
});
