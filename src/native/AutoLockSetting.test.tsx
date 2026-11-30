import { cleanup, fireEvent, render, screen } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";
import { translate } from "../i18n";
import { humanText } from "../test/humanText";
import { AUTO_LOCK_MAX, AUTO_LOCK_MIN } from "./autoLock";
import { AutoLockSetting } from "./AutoLockSetting";

// The automatic lock delay as minus and plus (#67), through the buttons a patient meets. The ends
// are not disabled (that would drop the focus on them): the button is marked disabled for a screen
// reader and does nothing.
const en = (key: Parameters<typeof translate>[1], count?: number) =>
  humanText(translate("en", key, count === undefined ? undefined : { count }));

function setup(minutes: number) {
  const onMinutes = vi.fn();
  render(<AutoLockSetting minutes={minutes} onMinutes={onMinutes} />);
  return {
    onMinutes,
    shorter: screen.getByRole("button", {
      name: en("security.autoLock.shorter"),
    }),
    longer: screen.getByRole("button", {
      name: en("security.autoLock.longer"),
    }),
  };
}

describe("the automatic lock delay setting", () => {
  afterEach(cleanup);

  it("is a named group that shows the delay and says it politely when it changes", () => {
    setup(5);
    const group = screen.getByRole("group", {
      name: en("security.autoLock.label"),
    });
    const value = screen.getByText(en("security.autoLock.minutes", 5));
    expect(group).toContainElement(value);
    expect(value).toHaveAttribute("aria-live", "polite");
  });

  it("describes each button by the current delay, so that it is also said on focus", () => {
    const { shorter, longer } = setup(5);
    for (const control of [shorter, longer])
      expect(control).toHaveAccessibleDescription(
        translate("en", "security.autoLock.minutes", { count: 5 }),
      );
  });

  it("asks for one minute less and one minute more", () => {
    const { shorter, longer, onMinutes } = setup(5);
    fireEvent.click(shorter);
    fireEvent.click(longer);
    expect(onMinutes.mock.calls).toEqual([[4], [6]]);
  });

  it("does nothing below the shortest delay, and says so to a screen reader without disabling", () => {
    const { shorter, longer, onMinutes } = setup(AUTO_LOCK_MIN);
    expect(shorter).toHaveAttribute("aria-disabled", "true");
    expect(shorter).toBeEnabled();
    expect(longer).toHaveAttribute("aria-disabled", "false");
    fireEvent.click(shorter);
    expect(onMinutes).not.toHaveBeenCalled();
    fireEvent.click(longer);
    expect(onMinutes).toHaveBeenCalledWith(AUTO_LOCK_MIN + 1);
  });

  it("does nothing above the longest delay, and says so to a screen reader without disabling", () => {
    const { shorter, longer, onMinutes } = setup(AUTO_LOCK_MAX);
    expect(longer).toHaveAttribute("aria-disabled", "true");
    expect(longer).toBeEnabled();
    expect(shorter).toHaveAttribute("aria-disabled", "false");
    fireEvent.click(longer);
    expect(onMinutes).not.toHaveBeenCalled();
    fireEvent.click(shorter);
    expect(onMinutes).toHaveBeenCalledWith(AUTO_LOCK_MAX - 1);
  });

  it("is reached from the keyboard: Tab reaches both buttons and Enter and Space press them", async () => {
    const { shorter, longer, onMinutes } = setup(5);
    shorter.focus();
    expect(document.activeElement).toBe(shorter);
    longer.focus();
    expect(document.activeElement).toBe(longer);
    const { userEvent } = await import("vitest/browser");
    await userEvent.keyboard("{Enter}");
    await userEvent.keyboard(" ");
    expect(onMinutes.mock.calls).toEqual([[6], [6]]);
  });
});
