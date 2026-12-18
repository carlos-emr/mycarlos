import { useSyncExternalStore } from "react";
import { act, render, screen } from "@testing-library/react";
import { describe, expect, it, vi } from "vitest";
import type { Appearance, AppearanceState } from "./appearance";
import { AppearanceProvider, useAppearance } from "./AppearanceProvider";
import { startNativeAppearance } from "./native/nativeAppearance";

vi.mock("./native/nativeAppearance", () => ({
  startNativeAppearance: vi.fn(),
}));

/** An appearance whose state the test sets, counting who listens. */
function fakeAppearance() {
  let state: AppearanceState = {
    mode: "system",
    theme: "light",
    storageError: "",
    nativeError: "",
  };
  const listeners = new Set<() => void>();
  const appearance: Appearance = {
    snapshot: () => state,
    subscribe(listener) {
      listeners.add(listener);
      return () => listeners.delete(listener);
    },
    set(mode) {
      state = { ...state, mode, theme: mode === "system" ? "light" : mode };
      listeners.forEach((listener) => listener());
    },
    setNativeError(nativeError) {
      state = { ...state, nativeError };
      listeners.forEach((listener) => listener());
    },
  };
  return { appearance, listeners };
}

const NOT_SUBSCRIBED = () => () => {};
const NO_STATE = () => null;

/** Reads the mode through the context and listens to it itself, as the settings screens do
 * (AppearanceSetting's `useSyncExternalStore`): the provider re-renders on a change, but the
 * element it holds is the same one, so a reader that did not listen would not. */
function Mode() {
  const appearance = useAppearance();
  const state = useSyncExternalStore(
    appearance?.subscribe ?? NOT_SUBSCRIBED,
    appearance?.snapshot ?? NO_STATE,
  );
  return <p>{state?.mode ?? "no appearance"}</p>;
}

describe("AppearanceProvider", () => {
  it("gives no appearance outside the provider", () => {
    render(<Mode />);
    expect(screen.getByText("no appearance")).toBeInTheDocument();
  });

  it("gives its appearance to what it holds, which follows each change", () => {
    const { appearance } = fakeAppearance();
    render(
      <AppearanceProvider appearance={appearance}>
        <Mode />
      </AppearanceProvider>,
    );
    expect(screen.getByText("system")).toBeInTheDocument();
    act(() => appearance.set("dark"));
    expect(screen.getByText("dark")).toBeInTheDocument();
    act(() => appearance.set("high-contrast"));
    expect(screen.getByText("high-contrast")).toBeInTheDocument();
  });

  it("starts the native window's appearance once, stops it when it goes, and stops listening", () => {
    const stop = vi.fn();
    vi.mocked(startNativeAppearance).mockClear().mockReturnValue(stop);
    const { appearance, listeners } = fakeAppearance();
    // What it holds does not listen, so every listener is the provider's own.
    const { rerender, unmount } = render(
      <AppearanceProvider appearance={appearance}>
        <p>FAKE content</p>
      </AppearanceProvider>,
    );
    expect(startNativeAppearance).toHaveBeenCalledTimes(1);
    expect(startNativeAppearance).toHaveBeenCalledWith(appearance);
    expect(listeners.size).toBe(1);

    // A change of state is not a new appearance: the native side is not started again.
    act(() => appearance.set("light"));
    rerender(
      <AppearanceProvider appearance={appearance}>
        <p>FAKE content</p>
      </AppearanceProvider>,
    );
    expect(startNativeAppearance).toHaveBeenCalledTimes(1);
    expect(stop).not.toHaveBeenCalled();

    unmount();
    expect(stop).toHaveBeenCalledTimes(1);
    expect(listeners.size).toBe(0);
  });
});
