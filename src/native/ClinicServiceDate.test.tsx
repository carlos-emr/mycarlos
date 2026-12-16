import { act, cleanup, render } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it } from "vitest";
import { setLocaleOverride } from "../i18n";
import "../test/humanText";
import { ClinicServiceDate } from "./ClinicServiceDate";

// The service date line under a clinic's document, by itself. Its rule: no value means the document
// is not a clinic delivery and nothing is shown; an empty value is the clinic saying it has no date,
// shown as "not recorded" rather than left out; otherwise the clinic's own words. FAKE data only.

beforeEach(() => setLocaleOverride("en"));
afterEach(() => {
  cleanup();
  setLocaleOverride("en");
});

describe("ClinicServiceDate", () => {
  it("shows nothing for a document that is not a clinic delivery", () => {
    const { container } = render(<ClinicServiceDate value={undefined} />);
    expect(container).toBeEmptyDOMElement();
  });

  it("says the date was not recorded when the clinic sent none, rather than leaving the line out", () => {
    const { container } = render(<ClinicServiceDate value="" />);
    const line = container.querySelector("small");
    expect(line).not.toBeNull();
    expect(line).toHaveHumanTextContent("Service date: Date not recorded");
  });

  it("shows the clinic's date as the clinic wrote it", () => {
    const { container } = render(<ClinicServiceDate value="2026-10-06" />);
    expect(container.querySelector("small")).toHaveHumanTextContent(
      "Service date: 2026-10-06",
    );
  });

  it("follows the chosen language, the not-recorded words included", () => {
    setLocaleOverride("fr");
    const { container, rerender } = render(
      <ClinicServiceDate value="2026-10-06" />,
    );
    expect(container.querySelector("small")).toHaveHumanTextContent(
      "Date du service : 2026-10-06",
    );
    rerender(<ClinicServiceDate value="" />);
    expect(container.querySelector("small")).toHaveHumanTextContent(
      "Date du service : Date non consignée",
    );
    act(() => setLocaleOverride("en"));
    expect(container.querySelector("small")).toHaveHumanTextContent(
      "Service date: Date not recorded",
    );
  });
});
