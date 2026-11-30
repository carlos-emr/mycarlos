import { describe, expect, it } from "vitest";
import { deidentify } from "./deidentify";

// A post office box, and a "Box" that is only a box of something. Synthetic text only.
const run = (text: string) => deidentify(text, { knownNames: [] }).toSend;

describe("a post office box", () => {
  it.each([
    "P.O. Box 123",
    "PO Box 123, Smalltown",
    "p.o. box 45",
    "Box 12, Smalltown",
    "Box 12, Smalltown, ON",
    "Box 12 K1A 0B1",
    "Box 12 K1A0B1",
    "Post Office Box 12",
    "P O Box 12, Smalltown",
    "BOX 12, SMALLTOWN",
    "box 12, Smalltown",
    "Case postale 77",
    "C.P. 77",
  ])("%s", (text) => {
    const sent = run(text);
    expect(sent).toMatch(/\[(?:ADDRESS|POSTAL CODE) \d+\]/);
    expect(sent.replace(/\[[^\]]*\]/g, "")).not.toMatch(/\d/);
  });

  it.each([
    "Box 12 of syringes was used.",
    "Box 3 checked.",
    "Box 12 and box 13 were opened.",
    "Tick Box 4 on the form.",
    "Give from Box 2, then wait.",
    "Took a box 12 times a month.",
  ])("leaves %s alone", (text) => {
    expect(run(text)).toBe(text);
  });
});
