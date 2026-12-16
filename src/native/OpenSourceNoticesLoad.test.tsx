import { act, cleanup, render, screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { setLocaleOverride } from "../i18n";
import { humanText } from "../test/humanText";
import { OpenSourceNotices, loadNoticesData } from "./OpenSourceNotices";

// Two parts of the open-source notices that their own tests do not reach (OpenSourceNotices.tsx
// l.44-52 and l.217-219). The tests give the page made-up notices; here the app's own loader reads
// what is shipped: the generated third-party notices and myCarlos's own licence, the AGPL, whose
// source offer the page makes. And a web view with no clipboard API is told to copy the address
// by hand, rather than the button doing nothing.

beforeEach(() => act(() => setLocaleOverride("en")));
afterEach(() => {
  cleanup();
  delete (navigator as { clipboard?: unknown }).clipboard;
  act(() => setLocaleOverride(null));
});

describe("OpenSourceNotices: what is shipped", () => {
  it("loads the generated notices, every text a library names, and the AGPL as myCarlos's licence", async () => {
    const { notices, ownLicence } = await loadNoticesData();
    expect(notices.components.length).toBeGreaterThan(0);
    for (const component of notices.components) {
      expect(component.name, "a library with no name").not.toBe("");
      for (const text of component.texts)
        expect(notices.texts[text.id], `${component.name}: ${text.id}`).toEqual(
          expect.any(String),
        );
    }
    expect(ownLicence).toMatch(/GNU AFFERO GENERAL PUBLIC LICENSE\s+Version 3/);
  });

  it("asks for the address to be copied by hand where there is no clipboard", async () => {
    const user = userEvent.setup();
    Object.defineProperty(navigator, "clipboard", {
      value: undefined,
      configurable: true,
    });
    const { notices, ownLicence } = await loadNoticesData();
    render(
      <OpenSourceNotices
        onBack={vi.fn()}
        load={() => Promise.resolve({ notices, ownLicence })}
      />,
    );
    await user.click(
      screen.getByRole("button", { name: humanText("Copy the address") }),
    );
    expect(
      await screen.findByText(
        humanText("Select the whole address and copy it."),
      ),
    ).toBeVisible();
  });
});
