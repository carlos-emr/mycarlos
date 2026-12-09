import { afterEach, describe, expect, it, vi } from "vitest";
import {
  HOME_KEY_EVENT,
  armHomeKey,
  onHomeKeyNotice,
  takeHomeKey,
} from "./androidHomeKey";

describe("the Home key notice the Android activity pushes to the page", () => {
  it("calls the listener once per pushed press, with nothing from the event, until unsubscribed", () => {
    const listener = vi.fn();
    const stop = onHomeKeyNotice(listener);
    window.dispatchEvent(new Event(HOME_KEY_EVENT));
    window.dispatchEvent(
      new CustomEvent(HOME_KEY_EVENT, { detail: { anything: 1 } }),
    );
    expect(listener).toHaveBeenCalledTimes(2);
    for (const call of listener.mock.calls) expect(call).toEqual([]);
    stop();
    window.dispatchEvent(new Event(HOME_KEY_EVENT));
    expect(listener).toHaveBeenCalledTimes(2);
  });

  it("uses the event name the Android activity dispatches", () => {
    // scripts/configure-android-security.mjs dispatches this name; the two must stay the same.
    expect(HOME_KEY_EVENT).toBe("mycarlos-home-key");
  });
});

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
