import { render, renderHook, screen, waitFor } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { setLocaleOverride } from "../i18n";
import { humanText } from "../test/humanText";
import {
  outOfTimeMachine,
  TimeMachineSetting,
  useTimeMachineStatus,
} from "./TimeMachineSetting";

const native = vi.hoisted(() => ({ invoke: vi.fn() }));
vi.mock("@tauri-apps/api/core", () => ({ invoke: native.invoke }));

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
    name: humanText("Include my vault in Time Machine backups"),
  });

describe("The library's question about Time Machine (#696)", () => {
  it("asks nothing while no reminder is due, and asks once one is", async () => {
    native.invoke.mockResolvedValue({ supported: true, included: false });
    const { result, rerender } = renderHook(
      ({ due }) => useTimeMachineStatus(due),
      { initialProps: { due: false } },
    );
    expect(native.invoke).not.toHaveBeenCalled();
    expect(result.current).toBeNull();
    rerender({ due: true });
    await waitFor(() =>
      expect(result.current).toEqual({ supported: true, included: false }),
    );
    expect(native.invoke).toHaveBeenCalledWith("backup_time_machine_status");
    rerender({ due: false });
    expect(result.current).toBeNull();
  });
});

describe("Include in Time Machine (a Mac, #696)", () => {
  it("is not shown off a Mac, or in a browser", async () => {
    native.invoke.mockResolvedValue({ supported: false, included: false });
    render(<TimeMachineSetting />);
    await waitFor(() =>
      expect(native.invoke).toHaveBeenCalledWith("backup_time_machine_status"),
    );
    expect(screen.queryByRole("checkbox")).toBeNull();
    vi.unstubAllGlobals();
    native.invoke.mockClear();
    render(<TimeMachineSetting />);
    expect(native.invoke).not.toHaveBeenCalled();
  });

  it("is off unless turned on, and says the vault is kept out of Time Machine", async () => {
    native.invoke.mockResolvedValue({ supported: true, included: false });
    render(<TimeMachineSetting />);
    expect(await box()).not.toBeChecked();
    expect(
      screen.getByText(
        humanText(/your vault is kept out of this Mac’s Time Machine backups/),
      ),
    ).toBeVisible();
  });

  it("turns on through native and shows what native saved", async () => {
    native.invoke
      .mockResolvedValueOnce({ supported: true, included: false })
      .mockResolvedValueOnce({ supported: true, included: true });
    const user = userEvent.setup();
    render(<TimeMachineSetting />);
    await user.click(await box());
    expect(native.invoke).toHaveBeenLastCalledWith("backup_set_time_machine", {
      enabled: true,
    });
    await waitFor(async () => expect(await box()).toBeChecked());
    expect(screen.queryByRole("alert")).toBeNull();
  });

  it("stays off when native could not turn it on, and says so", async () => {
    native.invoke
      .mockResolvedValueOnce({ supported: true, included: false })
      .mockRejectedValueOnce({ code: "storage" });
    const user = userEvent.setup();
    render(<TimeMachineSetting />);
    await user.click(await box());
    expect(await screen.findByRole("alert")).toHaveHumanTextContent(
      "This setting could not be changed. It stays as it was.",
    );
    expect(await box()).not.toBeChecked();
  });

  it("keeps on, and says the vault is still left out, when native could not include the folder", async () => {
    native.invoke
      .mockResolvedValueOnce({
        supported: true,
        included: false,
        leftOut: false,
      })
      .mockResolvedValueOnce({
        supported: true,
        included: true,
        leftOut: true,
      });
    const user = userEvent.setup();
    render(<TimeMachineSetting />);
    expect(screen.queryByRole("alert")).toBeNull();
    await user.click(await box());
    expect(await screen.findByRole("alert")).toHaveHumanTextContent(
      "so it is still left out of Time Machine backups",
    );
    expect(await box()).toBeChecked();
  });

  it("says so on opening, too, when a start could not include the folder", async () => {
    native.invoke.mockResolvedValueOnce({
      supported: true,
      included: true,
      leftOut: true,
    });
    render(<TimeMachineSetting />);
    expect(await box()).toBeChecked();
    expect(await screen.findByRole("alert")).toHaveHumanTextContent(
      "myCarlos could not include your vault in Time Machine",
    );
  });

  it("says nothing when on and included", async () => {
    // Control for the two above: the warning comes from leftOut, not from being on.
    native.invoke.mockResolvedValueOnce({
      supported: true,
      included: true,
      leftOut: false,
    });
    render(<TimeMachineSetting />);
    expect(await box()).toBeChecked();
    expect(screen.queryByRole("alert")).toBeNull();
  });

  it("counts a Mac as out of Time Machine when off, or on but left out", () => {
    expect(
      outOfTimeMachine({ supported: true, included: false, leftOut: false }),
    ).toBe(true);
    expect(
      outOfTimeMachine({ supported: true, included: true, leftOut: true }),
    ).toBe(true);
    expect(
      outOfTimeMachine({ supported: true, included: true, leftOut: false }),
    ).toBe(false);
    expect(
      outOfTimeMachine({ supported: false, included: false, leftOut: false }),
    ).toBe(false);
    expect(outOfTimeMachine(null)).toBe(false);
  });

  it("shows off, and that the vault stays closed, when the exclusion could not be set", async () => {
    native.invoke
      .mockResolvedValueOnce({ supported: true, included: true })
      .mockRejectedValueOnce({ code: "backup_exclusion_failed" });
    const user = userEvent.setup();
    render(<TimeMachineSetting />);
    const included = await box();
    expect(included).toBeChecked();
    await user.click(included);
    expect(native.invoke).toHaveBeenLastCalledWith("backup_set_time_machine", {
      enabled: false,
    });
    expect(await screen.findByRole("alert")).toHaveHumanTextContent(
      "Until it can, your vault does not open.",
    );
    expect(await box()).not.toBeChecked();
  });
});
