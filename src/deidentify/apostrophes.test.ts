import { describe, expect, it } from "vitest";
import { deidentify, restore } from "./deidentify";

// A word processor writes ’ (U+2019) for ', and a vault name may have either. The remover reads
// them as the same letter, and the native re-check does too (text_recheck.rs, the same fold).
// Synthetic names only.
const run = (text: string, names: string[]) =>
  deidentify(text, { knownNames: names }).toSend;

describe("a vault name with an apostrophe is found with any apostrophe in the text", () => {
  it.each([
    ["Jean-Pierre O'Brien", "Seen: Jean-Pierre O’Brien today."],
    ["Jean-Pierre O'Brien", "Seen: Jean-Pierre O‘Brien today."],
    ["Jean-Pierre O'Brien", "Seen: Jean-Pierre OʼBrien today."],
    ["Jean-Pierre O'Brien", "O’Brien, Jean-Pierre was seen."],
    ["Jean-Pierre O’Brien", "Seen: Jean-Pierre O'Brien today."],
    ["Jean-Pierre O’Brien", "O'Brien, Jean-Pierre was seen."],
    ["Jean-Pierre O’Brien", "Seen: O'Brien's wife called."],
    ["Aoife D’Arcy", "Seen: D'Arcy and her son."],
    ["Aoife D'Arcy", "Seen: D’Arcy and her son."],
  ])("%s / %s", (name, text) => {
    const sent = run(text, [name]);
    expect(sent).toMatch(/\[NAME \d+/);
    expect(sent).not.toMatch(/Brien|Arcy|Jean|Pierre|Aoife/);
  });

  it("another surname with the same first letters is left alone", () => {
    const text = "Seen: O’Neil today.";
    expect(run(text, ["Jean-Pierre O'Brien"])).toBe(text);
  });
});

describe("one name written with both apostrophes in one document", () => {
  it("is restored as it was written, each time", () => {
    const source =
      "Seen: Jean O'Brien today, and Jean O’Brien at the first visit.";
    const result = deidentify(source, { knownNames: ["Jean O'Brien"] });
    expect(result.toSend).toMatch(/\[NAME 1\]/);
    expect(result.toSend).toMatch(/\[NAME 1, other form 1\]/);
    expect(result.toSend).not.toMatch(/Brien|Jean/);
    expect(restore(result.toSend, result)).toBe(source);
  });

  it("keeps one placeholder and no note when the apostrophe is the same", () => {
    const source = "Seen: Jean O’Brien and Jean O’Brien again.";
    const result = deidentify(source, { knownNames: ["Jean O'Brien"] });
    expect(result.toSend).toBe("Seen: [NAME 1] and [NAME 1] again.");
    expect(restore(result.toSend, result)).toBe(source);
  });
});
