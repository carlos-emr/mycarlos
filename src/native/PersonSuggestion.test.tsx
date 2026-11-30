import { cleanup, fireEvent, render, screen } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";
import { translate } from "../i18n";
import "../test/humanText"; // registers toHaveHumanTextContent
import { humanText } from "../test/humanText";
import type { PatientProfile } from "../vault";
import type { MatchedBy } from "./personMatch";
import { PersonSuggestion } from "./PersonSuggestion";

// The offer to move a document to the person it looks to be for. A wrong move would put someone's
// document in another person's records, so the offer says why it thinks so, names the document and
// the person on both buttons, and does nothing until the patient presses one. Names are FAKE.
type Key = Parameters<typeof translate>[1];
type Args = Record<string, string | number>;
const text = (key: Key, args?: Args) => translate("en", key, args);
const en = (key: Key, args?: Args) => humanText(text(key, args));

const AVERY: PatientProfile = {
  id: "p-avery",
  displayName: "FAKE Avery Example",
  createdAtMs: 1,
};
const DOCUMENT = "FAKE letter.pdf";

function offer(matchedBy: MatchedBy = "name", busy = false) {
  const onMove = vi.fn();
  const onDismiss = vi.fn();
  render(
    <PersonSuggestion
      person={AVERY}
      matchedBy={matchedBy}
      documentName={DOCUMENT}
      busy={busy}
      onMove={onMove}
      onDismiss={onDismiss}
    />,
  );
  return { onMove, onDismiss };
}
const moveButton = () =>
  screen.getByRole("button", {
    name: en("personSuggestion.moveLabel", {
      document: DOCUMENT,
      name: AVERY.displayName,
    }),
  });
const dismissButton = () =>
  screen.getByRole("button", {
    name: en("personSuggestion.dismissLabel", { document: DOCUMENT }),
  });

describe("the suggestion to move a document to the person it is for", () => {
  afterEach(cleanup);

  it("is a group named for the document, and names the person it suggests", () => {
    offer();
    const group = screen.getByRole("group", {
      name: en("personSuggestion.for", { document: DOCUMENT }),
    });
    expect(group).toHaveHumanTextContent(AVERY.displayName);
  });

  it.each([
    ["name", "personSuggestion.byName"],
    ["birthDate", "personSuggestion.byDate"],
    ["birthDateAndName", "personSuggestion.byBoth"],
  ] as const)("says why it thinks so when %s matches", (matchedBy, reason) => {
    offer(matchedBy);
    expect(screen.getByRole("group")).toHaveHumanTextContent(
      text("personSuggestion.offer", {
        name: AVERY.displayName,
        why: text(reason),
      }),
    );
  });

  it("gives each reason its own words, so that one is never mistaken for another", () => {
    const words = (["name", "birthDate", "birthDateAndName"] as const).map(
      (matchedBy) => {
        const { unmount } = render(
          <PersonSuggestion
            person={AVERY}
            matchedBy={matchedBy}
            documentName={DOCUMENT}
            busy={false}
            onMove={vi.fn()}
            onDismiss={vi.fn()}
          />,
        );
        const said = screen.getByRole("group").textContent;
        unmount();
        return said;
      },
    );
    expect(new Set(words).size).toBe(3);
  });

  it("moves nothing until Move is pressed, and then asks once", () => {
    const { onMove, onDismiss } = offer();
    expect(onMove).not.toHaveBeenCalled();
    fireEvent.click(moveButton());
    expect(onMove).toHaveBeenCalledOnce();
    expect(onDismiss).not.toHaveBeenCalled();
  });

  it("drops the offer without moving when it is dismissed", () => {
    const { onMove, onDismiss } = offer();
    fireEvent.click(dismissButton());
    expect(onDismiss).toHaveBeenCalledOnce();
    expect(onMove).not.toHaveBeenCalled();
  });

  it("turns both buttons off while something else is being done", () => {
    const { onMove, onDismiss } = offer("name", true);
    expect(moveButton()).toBeDisabled();
    expect(dismissButton()).toBeDisabled();
    fireEvent.click(moveButton());
    fireEvent.click(dismissButton());
    expect(onMove).not.toHaveBeenCalled();
    expect(onDismiss).not.toHaveBeenCalled();
  });
});
