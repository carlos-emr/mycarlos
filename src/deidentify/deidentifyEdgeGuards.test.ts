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
});

describe("removing more of the text by hand", () => {
  it("refuses a span outside the text or with nothing in it, and removes nothing", () => {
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
    expect(plain.toSend).toBe("The scan was reviewed today.");
  });
});
