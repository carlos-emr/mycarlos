import {
  act,
  cleanup,
  fireEvent,
  render,
  screen,
} from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { setLocaleOverride } from "../i18n";
import { humanText } from "../test/humanText";
import { NotificationSetting } from "./NotificationSetting";

// When the notice setting reads its state again (NotificationSetting.tsx l.59 and l.67, which its
// own tests do not reach). It reads it when the window comes back into focus, but not while a
// change is being saved, whose own answer is the state to show; and a read that fails takes the
// setting away rather than showing a state nobody confirmed. FAKE data only.

const native = vi.hoisted(() => ({ invoke: vi.fn() }));
vi.mock("@tauri-apps/api/core", () => ({ invoke: native.invoke }));

const ON = {
  supported: true,
  available: true,
  enabled: true,
  noticesSupported: true,
  permission: "allowed",
};

beforeEach(() => {
  native.invoke.mockReset();
  vi.stubGlobal("__TAURI_INTERNALS__", {});
  setLocaleOverride("en");
});
afterEach(() => {
  cleanup();
  vi.unstubAllGlobals();
  setLocaleOverride(null);
});

const statusReads = () =>
  native.invoke.mock.calls.filter(
    ([command]) => command === "vault_notification_status",
  ).length;
const checkbox = () =>
  screen.getByRole("checkbox", {
    name: humanText("Show a notice when a document arrives"),
  });
const focusWindow = async () => {
  await act(async () => {
    window.dispatchEvent(new Event("focus"));
  });
};

describe("NotificationSetting: reading its state again", () => {
  it("does not read it on focus while a change is being saved, and does after", async () => {
    let saved!: (status: typeof ON) => void;
    native.invoke.mockImplementation((command: string) =>
      command === "vault_set_notifications"
        ? new Promise((done) => (saved = done))
        : Promise.resolve(ON),
    );
    render(<NotificationSetting />);
    expect(await screen.findByRole("checkbox")).toBeChecked();
    expect(statusReads()).toBe(1);

    fireEvent.click(checkbox());
    expect(native.invoke).toHaveBeenCalledWith("vault_set_notifications", {
      enabled: false,
    });
    await focusWindow();
    expect(statusReads()).toBe(1);

    await act(async () => saved({ ...ON, enabled: false }));
    expect(checkbox()).not.toBeChecked();
    await focusWindow();
    expect(statusReads()).toBe(2);
  });

  it("is taken away when a later read fails", async () => {
    native.invoke.mockResolvedValueOnce(ON);
    render(<NotificationSetting />);
    expect(await screen.findByRole("checkbox")).toBeChecked();
    native.invoke.mockRejectedValueOnce(new Error("FAKE read failed"));
    await focusWindow();
    expect(statusReads()).toBe(2);
    expect(screen.queryByRole("checkbox")).toBeNull();
  });
});
