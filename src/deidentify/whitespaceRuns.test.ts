import { describe, expect, it } from "vitest";
import { deidentify } from "./deidentify";
import { matchingCopy, toSourceRange } from "./textCleaning";

// BLANK_RUN_CAP in textCleaning.ts, written out so this file still loads against older code.
const CAP = 16;

// Synthetic text only. A page read with space padding (a wide table) can hold one very long run of
// spaces or tabs on a line. A rule that looks back over such a run is tried at every position in
// it, which took seconds in an engine with no backtracking fallback (WebKit, Node). Chromium hides
// it, so the copy the rules run on is what these tests pin: it never holds a long run.
const send = (text: string, knownNames: string[] = []) =>
  deidentify(text, { knownNames }).toSend;

describe("the copy the remover's rules run on", () => {
  it.each([
    ["spaces", " "],
    ["tabs", "\t"],
  ])("keeps at most the cap of a long run of %s", (_kind, blank) => {
    const text = `Seen today.${blank.repeat(5000)}Stable.`;
    const { copy } = matchingCopy(text, { capBlankRuns: true });
    expect(copy).toBe(`Seen today.${blank.repeat(CAP)}Stable.`);
  });

  it("maps a range after a long run back to the cleaned text", () => {
    const text = `Name:${" ".repeat(3000)}Avery Example`;
    const matching = matchingCopy(text, { capBlankRuns: true });
    const at = matching.copy.indexOf("Avery");
    expect(toSourceRange(matching, at, at + "Avery Example".length)).toEqual([
      text.indexOf("Avery"),
      text.length,
    ]);
  });

  it("leaves the copy whole without the option", () => {
    const text = `a${" ".repeat(40)}b`;
    expect(matchingCopy(text).copy).toBe(text);
  });
});

describe("a long run of spaces or tabs on one line", () => {
  it.each([
    ["spaces", " "],
    ["tabs", "\t"],
  ])(
    "sends every one of 5000 %s and still removes what follows",
    (_kind, blank) => {
      const run = blank.repeat(5000);
      // Lower case after the gap: the label rule reads a capitalised word there as more of the name.
      const sent = send(`Name:${run}Avery Example${run}stable.`, [
        "Avery Example",
      ]);
      expect(sent).not.toContain("Avery");
      expect(sent).toContain(`${run}stable.`);
      expect(sent.startsWith(`Name:${run}`)).toBe(true);
    },
  );

  it.each([
    ["Sex: female            97", "97"],
    [`Sex: female${" ".repeat(40)}97`, "97"],
    [`Age:${"\t".repeat(30)}ninety-one`, "ninety"],
    ["Female, 92, seen today.", "92"],
    ["She is ninety-two.", "ninety"],
  ])("still removes the age in a padded line: %j", (text, age) => {
    expect(send(text)).not.toContain(age);
  });
});
