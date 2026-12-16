import { renderHook } from "@testing-library/react";
import type { ReactNode } from "react";
import { describe, expect, it } from "vitest";
import {
  type SystemWindowHold,
  SystemWindowHoldContext,
  useSystemWindowHold,
} from "./systemWindowHold";

// The hold on the vault's automatic lock while a system window is open (#676). Outside the vault
// (a page with no provider, and most tests) nothing is held: the call must pass straight through,
// whatever it answers. Inside VaultApp the provider's own function is the one the page gets.

describe("useSystemWindowHold", () => {
  it("passes the very same promise through when no vault provides a hold", async () => {
    const { result } = renderHook(() => useSystemWindowHold());
    const opened = Promise.resolve("FAKE answer");

    // The same promise object, not a copy that could settle later or differently.
    expect(result.current(opened)).toBe(opened);
    await expect(result.current(opened)).resolves.toBe("FAKE answer");
  });

  it("lets a failed system call fail the same way when nothing is held", async () => {
    const { result } = renderHook(() => useSystemWindowHold());
    const failure = new Error("FAKE picker closed");

    await expect(result.current(Promise.reject(failure))).rejects.toBe(failure);
  });

  it("hands the page the hold the vault provides, and runs the call through it", async () => {
    const seen: Array<Promise<unknown>> = [];
    const track: SystemWindowHold = (opened) => {
      seen.push(opened);
      return opened.then((value) => value);
    };
    const wrapper = ({ children }: { children: ReactNode }) => (
      <SystemWindowHoldContext.Provider value={track}>
        {children}
      </SystemWindowHoldContext.Provider>
    );
    const { result } = renderHook(() => useSystemWindowHold(), { wrapper });
    const opened = Promise.resolve(7);

    await expect(result.current(opened)).resolves.toBe(7);
    expect(result.current).toBe(track);
    expect(seen).toEqual([opened]);
  });

  it("uses the nearest provider when one sits inside another", () => {
    const calls: string[] = [];
    const outer: SystemWindowHold = (opened) => {
      calls.push("outer");
      return opened;
    };
    const inner: SystemWindowHold = (opened) => {
      calls.push("inner");
      return opened;
    };
    const wrapper = ({ children }: { children: ReactNode }) => (
      <SystemWindowHoldContext.Provider value={outer}>
        <SystemWindowHoldContext.Provider value={inner}>
          {children}
        </SystemWindowHoldContext.Provider>
      </SystemWindowHoldContext.Provider>
    );
    const { result } = renderHook(() => useSystemWindowHold(), { wrapper });

    void result.current(Promise.resolve());

    expect(calls).toEqual(["inner"]);
  });
});
