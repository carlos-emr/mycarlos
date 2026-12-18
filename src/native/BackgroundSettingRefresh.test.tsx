import { act, render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { setLocaleOverride } from "../i18n";
import { humanText } from "../test/humanText";
import { BackgroundSetting } from "./BackgroundSetting";

// BackgroundSetting.tsx l.41 and l.49, which its own tests do not reach: the status read again when
// the window comes back into focus. A focus while a choice is being saved reads nothing (the save's
// answer is the status); a read that fails takes the setting away, as the first read does when
// the computer cannot say, rather than showing boxes that may be wrong.

const native = vi.hoisted(() => ({ invoke: vi.fn() }));
vi.mock("@tauri-apps/api/core", () => ({ invoke: native.invoke }));

const off = {
  supported: true,
  keepRunning: false,
  startAtLogin: false,
  trayReady: false,
  pausedWhileLocked: false,
};
beforeEach(() => {
  native.invoke.mockReset();
  vi.stubGlobal("__TAURI_INTERNALS__", {});
  setLocaleOverride("en");
});
afterEach(() => {
  vi.unstubAllGlobals();
  setLocaleOverride(null);
});

const login = () =>
  screen.findByRole("checkbox", {
    name: humanText("Start myCarlos when I sign in to this computer"),
  });
const statusReads = () =>
  native.invoke.mock.calls.filter(
    ([command]) => command === "background_status",
  ).length;

describe("Running in the background, read again on focus", () => {
  it("reads nothing on a focus while a choice is being saved, and reads again on the next", async () => {
    let saved!: (value: typeof off) => void;
    native.invoke.mockImplementation((command: string) =>
      command === "background_set_start_at_login"
        ? new Promise((resolve) => {
            saved = resolve;
          })
        : Promise.resolve({ ...off }),
    );
    render(<BackgroundSetting />);
    const user = userEvent.setup();
    await user.click(await login());
    expect(await login()).toBeDisabled();
    // The press itself can bring the window into focus (a read before the save starts), so the
    // count is taken from here.
    const reads = statusReads();
    act(() => {
      window.dispatchEvent(new Event("focus"));
    });
    expect(statusReads()).toBe(reads);
    await act(async () => saved({ ...off, startAtLogin: true }));
    await waitFor(async () => expect(await login()).toBeEnabled());
    expect(await login()).toBeChecked();
    act(() => {
      window.dispatchEvent(new Event("focus"));
    });
    expect(statusReads()).toBe(reads + 1);
  });

  it("takes the setting away when the status read on focus fails", async () => {
    native.invoke.mockResolvedValueOnce({ ...off });
    render(<BackgroundSetting />);
    expect(await login()).toBeVisible();
    native.invoke.mockRejectedValueOnce(new Error("FAKE status failure"));
    act(() => {
      window.dispatchEvent(new Event("focus"));
    });
    await waitFor(() =>
      expect(
        screen.queryByRole("checkbox", {
          name: humanText("Start myCarlos when I sign in to this computer"),
        }),
      ).toBeNull(),
    );
    expect(statusReads()).toBe(2);
  });
});
