import { describe, expect, it } from "vitest";
import {
  deidentify,
  keepAllAsMedicalTerm,
  keepAsMedicalTerm,
  keptEponymRanges,
  removeMore,
} from "./deidentify";

// Edges of the de-identification API that no other test reached (agent 1, 4 Dec 2026, from a node-mode
// coverage run of the pure modules). FAKE names only.

const TWICE = "Peter Bell: Bell's palsy. Earlier note: Bell's palsy.";
const run = (text: string, names: string[]) =>
  deidentify(text, { knownNames: names });

describe("the kept-term ranges named to the native re-check (#366)", () => {
  it("names only the occurrence kept, when one of two is kept", () => {
    const r = run(TWICE, ["Peter Bell"]);
    const [first] = r.onDevice.removed.filter((p) => p.eponym);
    const kept = keepAsMedicalTerm(r, first.sentStart, first.sentEnd);
    // The other occurrence is still removed, so the re-check may spare only the first.
    expect(kept.toSend).toBe(
      "[NAME 1]: Bell's palsy. Earlier note: [NAME 1, other form 1]'s palsy.",
    );
    const ranges = keptEponymRanges(kept);
    expect(ranges).toHaveLength(1);
    expect(kept.toSend.slice(ranges[0].start, ranges[0].end)).toBe(
      "Bell's palsy",
    );
  });

  it("names every occurrence, in text order, when the phrase is kept everywhere", () => {
    const all = keepAllAsMedicalTerm(
      run(TWICE, ["Peter Bell"]),
      "Bell's palsy",
    );
    expect(all.toSend).toBe(
      "[NAME 1]: Bell's palsy. Earlier note: Bell's palsy.",
    );
    const ranges = keptEponymRanges(all);
    expect(ranges).toHaveLength(2);
    expect(ranges[0].start).toBeLessThan(ranges[1].start);
    for (const range of ranges)
      expect(all.toSend.slice(range.start, range.end)).toBe("Bell's palsy");
  });

  it("names the kept phrases in text order, not in the order they were kept", () => {
    // Agent 2's review of #663: with one phrase, the search alone yields text order. Two phrases
    // kept in the opposite order to the text are what show that the ranges are sorted.
    const both = run(
      "Mary Graves, Peter Bell: Graves' disease. Later: Bell's palsy.",
      ["Mary Graves", "Peter Bell"],
    );
    const kept = keepAllAsMedicalTerm(
      keepAllAsMedicalTerm(both, "Bell's palsy"),
      "Graves' disease",
    );
    const ranges = keptEponymRanges(kept);
    expect(
      ranges.map((range) => kept.toSend.slice(range.start, range.end)),
    ).toEqual(["Graves' disease", "Bell's palsy"]);
  });
});

describe("removing more of the text by hand", () => {
  it("refuses a span outside the text or with nothing in it, and leaves the result usable", () => {
    const plain = run("The scan was reviewed today.", []);
    expect(plain.onDevice.removed).toHaveLength(0);
    for (const [start, end] of [
      [-1, 3],
      [5, plain.toSend.length + 1],
      [5, 5],
      [6, 5],
    ])
      expect(() => removeMore(plain, start, end), `${start}..${end}`).toThrow(
        new RangeError("outside the text"),
      );
    // The refusals left nothing half-done: a valid span on the same result is still removed.
    const scan = removeMore(plain, 4, 8);
    expect(scan.toSend).not.toContain("scan");
    expect(scan.onDevice.removed).toHaveLength(1);
  });
});
