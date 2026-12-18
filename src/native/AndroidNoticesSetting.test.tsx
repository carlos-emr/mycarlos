import { act, render, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import axe from "axe-core";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { setLocaleOverride } from "../i18n";
import { humanText } from "../test/humanText";
import {
  AndroidNoticesSetting,
  type AndroidNoticesStatus,
} from "./AndroidNoticesSetting";

const native = vi.hoisted(() => ({ invoke: vi.fn() }));
vi.mock("@tauri-apps/api/core", () => ({ invoke: native.invoke }));

const off: AndroidNoticesStatus = {
  supported: true,
  enabled: false,
  state: "ok",
  checkNow: false,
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

const box = () =>
  screen.findByRole("checkbox", {
    name: humanText("Tell me when a new document is waiting"),
  });

describe("Notices when myCarlos is closed (Android)", () => {
  it("shows nothing where this is not an Android phone with the check connected", async () => {
    native.invoke.mockResolvedValue({ ...off, supported: false });
    const { container } = render(<AndroidNoticesSetting />);
    await waitFor(() =>
      expect(native.invoke).toHaveBeenCalledWith("android_notices_status"),
    );
    expect(container).toBeEmptyDOMElement();
  });

  it("shows nothing where native has no such command", async () => {
    native.invoke.mockRejectedValue(new Error("command not found"));
    const { container } = render(<AndroidNoticesSetting />);
    await waitFor(() => expect(native.invoke).toHaveBeenCalled());
    expect(container).toBeEmptyDOMElement();
  });

  it("is off until turned on, and says the honest timing in view, read with the box", async () => {
    native.invoke.mockResolvedValue(off);
    render(<AndroidNoticesSetting />);
    const checkbox = await box();
    expect(checkbox).not.toBeChecked();
    const timing =
      "Checks about every hour. Your phone may delay it to save battery. It never opens your records.";
    expect(screen.getByText(humanText(timing))).toBeVisible();
    // The box is read with what the setting does (its help) and then the timing.
    expect(checkbox).toHaveHumanAccessibleDescription(
      /^When myCarlos is closed and your vault is locked.* Checks about every hour\. Your phone may delay it to save battery\. It never opens your records\.$/,
    );
    // Reading the status is all that happened: nothing was turned on, so nothing was asked of the phone.
    expect(native.invoke).toHaveBeenCalledTimes(1);
    expect(native.invoke).toHaveBeenCalledWith("android_notices_status");
  });

  it("turns on with one command carrying only the choice, and off the same way", async () => {
    const user = userEvent.setup();
    native.invoke.mockImplementation(async (command: string, args?: object) => {
      if (command === "android_notices_set")
        return { ...off, enabled: (args as { enabled: boolean }).enabled };
      return off;
    });
    render(<AndroidNoticesSetting />);
    const checkbox = await box();
    await user.click(checkbox);
    await waitFor(() => expect(checkbox).toBeChecked());
    expect(native.invoke).toHaveBeenCalledWith("android_notices_set", {
      enabled: true,
    });
    await user.click(checkbox);
    await waitFor(() => expect(checkbox).not.toBeChecked());
    expect(native.invoke).toHaveBeenLastCalledWith("android_notices_set", {
      enabled: false,
    });
  });

  it("turns itself off and says why when the phone's permission is refused", async () => {
    const user = userEvent.setup();
    native.invoke.mockImplementation(async (command: string) =>
      command === "android_notices_set" ? { ...off, state: "refused" } : off,
    );
    render(<AndroidNoticesSetting />);
    const checkbox = await box();
    await user.click(checkbox);
    expect(
      await screen.findByText(
        humanText(/The phone’s permission for notices was not given/),
      ),
    ).toBeVisible();
    expect(checkbox).not.toBeChecked();
    expect(checkbox).toHaveHumanAccessibleDescription(
      /The phone’s permission for notices was not given/,
    );
  });

  it("says when the phone's Settings block notices for a switch that is on", async () => {
    native.invoke.mockResolvedValue({
      ...off,
      enabled: true,
      state: "systemOff",
    });
    render(<AndroidNoticesSetting />);
    const checkbox = await box();
    expect(checkbox).toBeChecked();
    expect(
      screen.getByText(
        humanText(
          /Notices are turned off for myCarlos in your phone’s Settings/,
        ),
      ),
    ).toBeVisible();
  });

  it("says a phone that cannot run the check leaves it off", async () => {
    const user = userEvent.setup();
    native.invoke.mockImplementation(async (command: string) =>
      command === "android_notices_set"
        ? { ...off, state: "unavailable" }
        : off,
    );
    render(<AndroidNoticesSetting />);
    await user.click(await box());
    expect(
      await screen.findByText(
        humanText(/Checking in the background is not available on this phone/),
      ),
    ).toBeVisible();
  });

  it("keeps the switch as it was and says so when native refuses the change", async () => {
    const user = userEvent.setup();
    native.invoke.mockImplementation(async (command: string) => {
      if (command === "android_notices_set") throw new Error("storage");
      return off;
    });
    render(<AndroidNoticesSetting />);
    const checkbox = await box();
    await user.click(checkbox);
    expect(await screen.findByRole("alert")).toHaveHumanTextContent(
      "This setting could not be changed. It stays as it was.",
    );
    expect(checkbox).not.toBeChecked();
  });

  it("waits out a focus that comes while the phone is asked, then reads the status once", async () => {
    // Turning it on asks the phone's permission, which takes the app out of the foreground and back:
    // that `focus` must not read the status under the change's own answer. It is read once after.
    const user = userEvent.setup();
    let answer: (value: AndroidNoticesStatus) => void = () => {};
    const statuses = [off, { ...off, enabled: true, state: "systemOff" }];
    native.invoke.mockImplementation((command: string) => {
      if (command === "android_notices_set")
        return new Promise((resolve) => {
          answer = resolve;
        });
      return Promise.resolve(statuses.shift() ?? off);
    });
    const reads = () =>
      native.invoke.mock.calls.filter(
        ([command]) => command === "android_notices_status",
      ).length;
    render(<AndroidNoticesSetting />);
    const checkbox = await box();
    await user.click(checkbox);
    window.dispatchEvent(new Event("focus"));
    window.dispatchEvent(new Event("focus"));
    expect(reads()).toBe(1);

    answer({ ...off, enabled: true });
    await waitFor(() => expect(reads()).toBe(2));
    expect(
      await screen.findByText(
        humanText(
          /Notices are turned off for myCarlos in your phone’s Settings/,
        ),
      ),
    ).toBeVisible();
    expect(checkbox).toBeChecked();
    // Two focuses while asked owe one read, not two. The owed read is issued as the change settles,
    // with no timer, so any further read would be in once the pending promises are flushed.
    await act(async () => {});
    expect(reads()).toBe(2);
  });

  it("reads the status again when the window comes back into focus", async () => {
    // The patient may have changed the phone's Settings and come back.
    native.invoke
      .mockResolvedValueOnce(off)
      .mockResolvedValueOnce({ ...off, state: "unavailable" });
    render(<AndroidNoticesSetting />);
    await box();
    window.dispatchEvent(new Event("focus"));
    expect(
      await screen.findByText(
        humanText(/Checking in the background is not available on this phone/),
      ),
    ).toBeVisible();
  });

  it("shows Check now only where native says this is a test build", async () => {
    native.invoke.mockResolvedValue(off);
    const { unmount } = render(<AndroidNoticesSetting />);
    await box();
    expect(
      screen.queryByRole("button", { name: /Check now/ }),
    ).not.toBeInTheDocument();
    unmount();
    native.invoke.mockResolvedValue({ ...off, checkNow: true });
    render(<AndroidNoticesSetting />);
    expect(
      await screen.findByRole("button", { name: /Check now/ }),
    ).toBeVisible();
  });

  it("Check now runs the one command and says only that a check was started", async () => {
    const user = userEvent.setup();
    native.invoke.mockImplementation(async (command: string) =>
      command === "android_notices_check_now"
        ? null
        : { ...off, enabled: true, checkNow: true },
    );
    render(<AndroidNoticesSetting />);
    await user.click(await screen.findByRole("button", { name: /Check now/ }));
    expect(
      await screen.findByText(humanText(/A check was started/)),
    ).toBeVisible();
    expect(native.invoke).toHaveBeenCalledWith("android_notices_check_now");
  });

  it("Check now says so when the check could not be started", async () => {
    const user = userEvent.setup();
    native.invoke.mockImplementation(async (command: string) => {
      if (command === "android_notices_check_now") throw new Error("no");
      return { ...off, checkNow: true };
    });
    render(<AndroidNoticesSetting />);
    await user.click(await screen.findByRole("button", { name: /Check now/ }));
    expect(
      await screen.findByText(humanText("The check could not be started.")),
    ).toBeVisible();
  });

  it("has no accessibility violations on, off or refused", async () => {
    for (const status of [
      off,
      { ...off, enabled: true },
      { ...off, state: "refused" as const },
      { ...off, checkNow: true },
    ]) {
      native.invoke.mockReset();
      native.invoke.mockResolvedValue(status);
      const { container, unmount } = render(<AndroidNoticesSetting />);
      await box();
      const result = await axe.run(container);
      expect(result.violations).toEqual([]);
      unmount();
    }
  });
});
