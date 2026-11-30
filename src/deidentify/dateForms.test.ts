import { describe, expect, it } from "vitest";
import { deidentify } from "./deidentify";
import fixture from "./fixtures/date-forms.json";

// The native re-check (src-tauri/src/text_recheck.rs, `date_hits`) runs the
// same cases: a date the remover reads is replaced by a placeholder here, and
// refused there if it is still in the text. Synthetic text only.
describe("the date forms the remover and the native re-check agree on", () => {
  it.each(fixture.cases)("$text", ({ text, date }) => {
    const sent = deidentify(text, { knownNames: [] }).toSend;
    if (date) {
      expect(sent).not.toBe(text);
      expect(sent).toMatch(/\[DATE \d+/);
      // The page's own output has no date left for the native check to refuse.
      expect(sent).not.toMatch(/\b(?:19|20)\d{2}\b/);
    } else {
      expect(sent).toBe(text);
    }
  });
});

// A date is read as numbers, not only found: the vault's own birth date is known by its
// reading, whatever the form.
describe("the vault's birth date in the forms of es, pt, pl, zh-CN and zh-TW", () => {
  it.each([
    "Nació el 17-abr-1961.",
    "Nasceu em 17 de set. de 1961.",
    "Urodzony 17.IV.1961 r.",
    "Urodzony 17 IV 1961 r.",
    // The vault's own birth date needs no "r." after a spaced Roman month.
    "Ur. 17 IV 1961, Warszawa.",
    "Nació el abril 17 de 1961.",
    "民國50年4月17日出生。",
    "民國五十年四月十七日出生。",
    "一九六一年四月十七日出生。",
  ])("%s", (text) => {
    // The 17th of April (the Portuguese line names September).
    const sent = deidentify(text, {
      knownNames: [],
      knownBirthDates: [text.includes("set.") ? "1961-09-17" : "1961-04-17"],
    }).toSend;
    expect(sent).toMatch(/\[DATE OF BIRTH 1\]/);
    expect(sent).not.toMatch(/1961|五十|六一/);
  });

  it("a spaced Roman month with no 'r.' is the vault's birth date only when it is that date", () => {
    // Another date, or an intravenous dose: left as it is.
    for (const text of [
      "Give 5 IV 2000 mL.",
      "Stage 3 II 2020.",
      "Ur. 18 IV 1961.",
    ]) {
      const sent = deidentify(text, {
        knownNames: [],
        knownBirthDates: ["1961-04-17"],
      }).toSend;
      expect(sent, text).toBe(text);
    }
    // The same shape that is the vault's own date goes.
    const own = deidentify("Give 5 IV 2000 mL.", {
      knownNames: [],
      knownBirthDates: ["2000-04-05"],
    }).toSend;
    expect(own).toMatch(/\[DATE OF BIRTH 1\]/);
  });
});
