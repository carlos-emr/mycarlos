import { describe, expect, it } from "vitest";
import { deidentify } from "./deidentify";
import fixture from "./fixtures/place-forms.json";

// The native re-check (src-tauri/src/text_recheck/places.rs, `place_hits`) runs the same cases: a
// post office box or a city the remover reads is replaced by a placeholder here, and refused there
// if it is still in the text. Synthetic text only.
describe("the places the remover and the native re-check agree on", () => {
  it.each(fixture.cases)("$text", ({ text, place }) => {
    const sent = deidentify(text, { knownNames: [] }).toSend;
    if (place) {
      expect(sent).toMatch(/\[(?:ADDRESS|POSTAL CODE) \d+\]/);
    } else {
      expect(sent).not.toMatch(/\[(?:ADDRESS|POSTAL CODE) \d+\]/);
    }
  });
});
