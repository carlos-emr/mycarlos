import { cleanup, render, screen, within } from "@testing-library/react";
import { afterEach, describe, expect, it } from "vitest";
import { MoreAbout } from "./MoreAbout";

// A setting's longer explanation, by itself: a native disclosure that starts closed, whose name is
// only its label (so two on one page are told apart, open or closed), with the explanation kept
// out of that name. Opening and closing are the browser's own, so they are not re-tested here.
// FAKE text only.

afterEach(cleanup);

function renderTwo() {
  return render(
    <>
      <MoreAbout label="FAKE more about running in the background">
        <p>FAKE the window can close while myCarlos keeps checking.</p>
      </MoreAbout>
      <MoreAbout label="FAKE more about automatic notices">
        <p>FAKE notices say only that something arrived.</p>
      </MoreAbout>
    </>,
  );
}

describe("MoreAbout", () => {
  it("starts closed, as a native disclosure", () => {
    const { container } = renderTwo();
    const disclosures = container.querySelectorAll("details");
    expect(disclosures).toHaveLength(2);
    for (const disclosure of disclosures) {
      expect(disclosure.open).toBe(false);
      expect(disclosure).toHaveClass("more-about");
      expect(disclosure.firstElementChild?.tagName).toBe("SUMMARY");
    }
  });

  it("names each disclosure by its label alone, so two on a page are told apart", () => {
    const { container } = renderTwo();
    const summaries = [...container.querySelectorAll("summary")];
    expect(summaries.map((summary) => summary.textContent)).toEqual([
      "FAKE more about running in the background",
      "FAKE more about automatic notices",
    ]);
  });

  it("keeps the explanation in its body, not in the summary", () => {
    const { container } = renderTwo();
    const [first] = container.querySelectorAll("details");
    const body = first.querySelector(".more-about-body");
    expect(body).not.toBeNull();
    expect(
      within(body as HTMLElement).getByText(
        "FAKE the window can close while myCarlos keeps checking.",
      ),
    ).toBeInTheDocument();
    expect(first.querySelector("summary")).not.toHaveTextContent(
      "FAKE the window can close",
    );
    // The other disclosure's words are not in this one.
    expect(first).not.toHaveTextContent("FAKE notices say only");
    expect(
      screen.getByText("FAKE notices say only that something arrived."),
    ).toBeInTheDocument();
  });
});
