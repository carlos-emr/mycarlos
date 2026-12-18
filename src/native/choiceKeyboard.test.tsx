import { cleanup, fireEvent, render, screen } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";
import { choiceKeyboard } from "./choiceKeyboard";

// The keys of a radio group drawn as buttons (Appearance, Language), by themselves. The settings'
// own tests press Right, Down and Enter once; these are the rest: wrapping round, Left and Up, a
// choice that is turned off, and the keys and targets it must leave alone.

afterEach(cleanup);

function group({ disabled = "" }: { disabled?: string } = {}) {
  const chosen = vi.fn();
  const typed = vi.fn();
  render(
    <fieldset onKeyDown={choiceKeyboard}>
      <legend>FAKE choice</legend>
      {["Light", "Dark", "System"].map((name) => (
        <label key={name}>
          <input
            type="radio"
            name="fake"
            value={name}
            disabled={name === disabled}
            onChange={() => chosen(name)}
          />
          {name}
        </label>
      ))}
      <input aria-label="FAKE note" onChange={typed} />
    </fieldset>,
  );
  return { chosen, radio: (name: string) => screen.getByLabelText(name) };
}

describe("choiceKeyboard", () => {
  it("moves the focus with every arrow, round from the last to the first and back, without choosing", () => {
    const { chosen, radio } = group();
    radio("Light").focus();
    for (const [key, next] of [
      ["ArrowRight", "Dark"],
      ["ArrowDown", "System"],
      ["ArrowRight", "Light"],
      ["ArrowLeft", "System"],
      ["ArrowUp", "Dark"],
    ] as const) {
      const event = fireEvent.keyDown(document.activeElement!, { key });
      expect(event).toBe(false);
      expect(radio(next)).toHaveFocus();
    }
    expect(chosen).not.toHaveBeenCalled();
    expect(radio("Dark")).not.toBeChecked();
  });

  it("chooses with Enter, and leaves Space to the radio itself", () => {
    const { chosen, radio } = group();
    radio("Dark").focus();
    expect(fireEvent.keyDown(radio("Dark"), { key: "Enter" })).toBe(false);
    expect(chosen).toHaveBeenCalledWith("Dark");
    expect(radio("Dark")).toBeChecked();
    expect(fireEvent.keyDown(radio("Dark"), { key: " " })).toBe(true);
  });

  it("passes over a choice that is turned off", () => {
    const { radio } = group({ disabled: "Dark" });
    radio("Light").focus();
    fireEvent.keyDown(radio("Light"), { key: "ArrowRight" });
    expect(radio("System")).toHaveFocus();
    fireEvent.keyDown(radio("System"), { key: "ArrowLeft" });
    expect(radio("Light")).toHaveFocus();
  });

  it("leaves other keys, and keys typed outside a radio, alone", () => {
    const { chosen, radio } = group();
    radio("Light").focus();
    expect(fireEvent.keyDown(radio("Light"), { key: "Home" })).toBe(true);
    expect(fireEvent.keyDown(radio("Light"), { key: "Tab" })).toBe(true);
    expect(radio("Light")).toHaveFocus();
    const note = screen.getByLabelText("FAKE note");
    note.focus();
    expect(fireEvent.keyDown(note, { key: "ArrowRight" })).toBe(true);
    expect(fireEvent.keyDown(note, { key: "Enter" })).toBe(true);
    expect(note).toHaveFocus();
    expect(chosen).not.toHaveBeenCalled();
  });
});
