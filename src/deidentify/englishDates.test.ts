import { describe, expect, it } from "vitest";
import { deidentify } from "./deidentify";

// The fixture in fixtures/date-forms.json says whether a text holds a date, for the page and the
// native re-check. These cases say what is left of the sentence: nothing of the date, not a
// two-digit year or a day of a list. Synthetic text only.
const run = (text: string) => deidentify(text, { knownNames: [] }).toSend;

describe("what is left of a date written in the English forms the remover now reads", () => {
  it.each([
    ["Seen Apr 17th '61.", /'61|17/],
    ["Seen Apr 17th ’61.", /’61|17/],
    ["Seen 17 Apr '61.", /'61|17/],
    ["Seen Oct. 8, '26.", /'26|\b8\b/],
    ["Seen 8-Oct-26.", /26|\b8\b/],
    ["Seen 17-Apr-61.", /61|17/],
    ["Born April '61.", /'61|April/],
    ["Seen October eighth, 2026.", /eighth|2026/],
    ["Seen the twenty-first of March, 2026.", /twenty|2026|March/],
    ["Seen Oct 8, 12 and 15, 2026.", /\b12\b|\b15\b|2026/],
    ["Seen Oct 8th, 12th and 15th, 2026.", /12th|15th|2026/],
    ["Seen 08Oct2026.", /Oct|2026/],
    ["Seen 2026Oct08.", /Oct|2026/],
    ["Seen Oct-08-2026.", /Oct|2026/],
    ["Seen 10/2026.", /2026/],
    ["Seen 2026-10.", /2026/],
    ["Seen Oct/2026.", /2026|Oct/],
    ["b. 1961", /1961/],
    ["Yob: 1961", /1961/],
  ])("%s", (text, leftover) => {
    const sent = run(text);
    expect(sent).toMatch(/\[DATE/);
    expect(sent).not.toMatch(leftover);
  });

  it("a known birth date is found in the new forms", () => {
    for (const text of [
      "Born 17-Apr-61.",
      "Born Apr 17th '61.",
      "Born 17Apr1961.",
      "Born 1961Apr17.",
      "Born Apr-17-1961.",
      "Born April seventeenth, 1961.",
      "Born the seventeenth of April 1961.",
    ]) {
      const sent = deidentify(text, {
        knownNames: [],
        knownBirthDates: ["1961-04-17"],
      }).toSend;
      expect(sent, text).toMatch(/\[DATE OF BIRTH 1\]/);
      expect(sent, text).not.toMatch(/1961|'61|17|seventeenth/);
    }
  });
});
