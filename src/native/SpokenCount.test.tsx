import { render, screen } from "@testing-library/react";
import { afterEach, describe, expect, it } from "vitest";
import "../test/humanText";
import "../styles.css";
import { setLocaleOverride } from "../i18n";
import { SpokenCount } from "./SpokenCount";

// SpokenCount: a bare number beside a name for the eye, the number with what it
// counts for a screen reader, so the control's name starts with its visible
// words (WCAG 2.5.3).

afterEach(() => setLocaleOverride("en"));

function entry(count: number) {
  render(
    <button type="button">
      FAKE Folder <SpokenCount count={count} />
    </button>,
  );
  return screen.getByRole("button");
}

describe("SpokenCount", () => {
  it("is heard as the number with what it counts, after the visible name", () => {
    expect(entry(3)).toHaveHumanAccessibleName("FAKE Folder 3 documents");
  });

  it("says one document, not one documents", () => {
    expect(entry(1)).toHaveHumanAccessibleName("FAKE Folder 1 document");
  });

  it("shows only the number, which the screen reader does not hear twice", () => {
    const button = entry(1234);
    const shown = button.querySelector(".nav-count");
    expect(shown).toHaveTextContent(/^1,234$/);
    expect(shown).toHaveAttribute("aria-hidden", "true");
    expect(button.querySelector(".sr-only")).toHaveHumanTextContent(
      "1,234 documents",
    );
  });

  it("writes the number the way the language does", () => {
    setLocaleOverride("fr");
    const shown = entry(1234).querySelector(".nav-count");
    expect(shown?.textContent).toBe(new Intl.NumberFormat("fr").format(1234));
    expect(shown?.textContent).not.toBe("1,234");
  });
});
