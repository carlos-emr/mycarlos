import { cleanup, render, screen } from "@testing-library/react";
import { afterEach, describe, expect, it } from "vitest";
import "../test/humanText";
import { ChoiceCheck } from "./ChoiceCheck";

// The check mark in a chosen button of a radio group drawn as buttons (Appearance, Language), by
// itself. It is for the eye only: hidden from screen readers, never a Tab stop, and the class the
// CSS shows it by. The choice's name stays the words beside it. FAKE text only.

afterEach(cleanup);

describe("ChoiceCheck", () => {
  it("is hidden from screen readers and is never a Tab stop", () => {
    const { container } = render(<ChoiceCheck />);
    const mark = container.querySelector("svg");
    expect(mark).not.toBeNull();
    expect(mark).toHaveAttribute("aria-hidden", "true");
    expect(mark).toHaveAttribute("focusable", "false");
    expect(mark).toHaveClass("choice-check");
    expect(mark?.querySelector("path")).not.toBeNull();
  });

  it("leaves a choice's name as its own words", () => {
    render(
      <button type="button" role="radio" aria-checked="true">
        FAKE English
        <ChoiceCheck />
      </button>,
    );
    const choice = screen.getByRole("radio", { checked: true });
    expect(choice).toHaveHumanAccessibleName("FAKE English");
    expect(screen.queryByRole("img")).toBeNull();
  });
});
