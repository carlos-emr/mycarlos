import { describe, expect, it } from "vitest";
import type { Removed } from "../deidentify/deidentify";
import { removalCounts, wordsToCheck } from "./anonymizeReview";

// Synthetic placeholders only.
const part = (kind: Removed["kind"], at: number): Removed => ({
  kind,
  original: "FAKE",
  replacement: "[FAKE]",
  start: at,
  end: at + 1,
  sentStart: at,
  sentEnd: at + 6,
});

describe("removalCounts", () => {
  it("counts each kind, in the order each first appears", () => {
    expect(
      removalCounts([
        part("name", 0),
        part("date", 10),
        part("name", 20),
        part("phone", 30),
        part("name", 40),
        part("date", 50),
      ]),
    ).toEqual([
      { kind: "name", count: 3 },
      { kind: "date", count: 2 },
      { kind: "phone", count: 1 },
    ]);
  });

  it("is empty when nothing was removed", () => {
    expect(removalCounts([])).toEqual([]);
  });
});

describe("wordsToCheck", () => {
  const words = (text: string, removed: Removed[] = []) =>
    wordsToCheck(text, removed).map((found) => found.word);

  it("flags a capitalised word that does not start a sentence", () => {
    expect(words("The patient saw Avery Example at the clinic.")).toEqual([
      "Avery",
      "Example",
    ]);
  });

  it("leaves out the first word of a sentence or a line, and of a list item", () => {
    expect(
      words("Avery came in. Then Blake left.\nCarol stayed.\n- Dana\n2. Erin"),
    ).toEqual(["Blake"]);
  });

  it("still looks at a word after a label or after Dr.", () => {
    expect(words("Referred by: Patel. Seen by Dr. Quinn.")).toEqual([
      "Patel",
      "Quinn",
    ]);
  });

  it("leaves out known medical and eponym words, days and months", () => {
    expect(
      words(
        "She has Parkinson disease, takes Ramipril, and came on Monday in March.",
      ),
    ).toEqual([]);
  });

  // Synthetic names that are also eponym words, months or a drug-free hyphenated mix: the list is
  // the net for names the rules missed, so it must not be blind to exactly these.
  it("flags a surname that is an eponym word when it is not in a clinical phrase", () => {
    expect(words("Seen with her daughter Grace Wilson today.")).toEqual([
      "Grace",
      "Wilson",
    ]);
    expect(
      words("She has Wilson's disease and maladie de Wilson, per the note."),
    ).toEqual([]);
  });

  it("flags a hyphenated name when only one of its parts is a known word", () => {
    expect(words("Her friend Marie-Mai came and Lee-Addison called.")).toEqual([
      "Marie-Mai",
      "Lee-Addison",
    ]);
    expect(words("The trace shows Wolff-Parkinson-White again.")).toEqual([]);
  });

  it("flags a month name used as a first name, not a month beside a date", () => {
    expect(words("Seen with June Smith and her aunt April Jones.")).toEqual([
      "June",
      "Smith",
      "April",
      "Jones",
    ]);
    expect(
      // A year is a number of four digits, which the list flags on its own: none here.
      words("Seen in June, again on 3 May, then May 4, and since April."),
    ).toEqual([]);
  });

  it("flags a month after by, from or of unless a number stands with it", () => {
    expect(
      words("Had a call from May about it, and a referral by April as well."),
    ).toEqual(["May", "April"]);
    expect(
      words("Due by May 4, results from June 3, and a scan of July 2."),
    ).toEqual([]);
  });

  it("leaves out upper-case abbreviations and single capitals", () => {
    expect(words("The ECG and DOB were checked by I and the NP.")).toEqual([]);
  });

  it("flags a number of three or more digits, not a short one", () => {
    expect(words("Dose 5 mg, room 214, chart 8675309, age 42.")).toEqual([
      "214",
      "8675309",
    ]);
  });

  it("leaves out placeholders and marked removals", () => {
    const text = "Seen by [DOCTOR 1] for Avery on [DATE 1].";
    const removed: Removed[] = [
      {
        kind: "doctor",
        original: "FAKE",
        replacement: "[DOCTOR 1]",
        start: 0,
        end: 4,
        sentStart: 8,
        sentEnd: 18,
      },
    ];
    expect(words(text, removed)).toEqual(["Avery"]);
    // The placeholder's own letters, inside a removed span, are never offered.
    expect(
      wordsToCheck(text, removed).every(
        (found) => found.end <= 8 || found.start >= 18,
      ),
    ).toBe(true);
  });

  it("leaves out words already offered as possible names", () => {
    const text = "He lives with Avery.";
    expect(wordsToCheck(text, [], [{ sentStart: 14, sentEnd: 19 }])).toEqual(
      [],
    );
  });

  it("gives the offsets the preview removes by", () => {
    const text = "Saw Avery.";
    const [found] = wordsToCheck(text, []);
    expect(text.slice(found.start, found.end)).toBe("Avery");
  });
});
