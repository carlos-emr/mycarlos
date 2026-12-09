import { describe, expect, it } from "vitest";
import { deidentify } from "./deidentify";

// Synthetic people and numbers only. Identity documents after their label, a version code apart
// from its card, a surname after one or two initials without full stops, and the other half of a
// hyphen-joined surname.
const send = (text: string, knownNames: string[] = []) =>
  deidentify(text, { knownNames }).toSend;

describe("an identity document number after its label", () => {
  it.each([
    ["Visit ID: V-2024-118734", "118734"],
    ["Driver's licence: E1234-56789-01234", "56789"],
    ["Drivers license # Q8812-40917-55302", "40917"],
    ["Passport: GA1234567, expires next year.", "GA1234567"],
    ["Permis de conduire : L1234-567890-12", "567890"],
    ["Pasaporte: XDA123456", "XDA123456"],
  ])("removes the number in %j", (text, number) => {
    expect(send(text)).not.toContain(number);
  });
});

describe("an Ontario version code apart from its card", () => {
  it.each([
    "OHIP 1234 567 890, version code KX",
    "Health card 1234567890 VC KX",
    "Version code: QZ (card renewed).",
  ])("removes the letters in %j", (text) => {
    expect(send(text)).not.toMatch(/\b(?:KX|QZ)\b/);
  });

  it.each([
    "FVC 3.2 L, VC 85% predicted.",
    "Vital capacity (VC) normal.",
    // "VC" after some other number is not a version code.
    "FVC 3.2, VC OK.",
    "Dose 2 VC IV given.",
  ])("keeps %j", (text) => {
    expect(send(text)).toBe(text);
  });
});

describe("a surname after initials with no full stop", () => {
  it.each([
    ["Dictated by M Chen on review.", "Chen"],
    ["Seen by J Quillfeather today.", "Quillfeather"],
    ["Reviewed by J R Okafor.", "Okafor"],
  ])("removes the surname in %j", (text, surname) => {
    expect(send(text)).not.toContain(surname);
  });

  it("keeps a department after by", () => {
    expect(send("Checked by X Ray Department.")).toBe(
      "Checked by X Ray Department.",
    );
  });
});

describe("a known name joined to another surname by a hyphen", () => {
  it.each([
    ["Avery Example-Nordwick attended.", "Nordwick"],
    ["Mrs Nordwick-Example called back.", "Nordwick"],
    ["Seen with EXAMPLE-NORDWICK, Avery.", "NORDWICK"],
  ])("removes both halves in %j", (text, half) => {
    expect(send(text, ["Avery Example"])).not.toContain(half);
  });

  it("keeps a lower-case word joined to the name", () => {
    expect(
      send("Example-like symptoms resolved.", ["Avery Example"]),
    ).toContain("-like symptoms resolved.");
  });

  it("keeps a prefix and a syndrome's other names", () => {
    const anti = send("Anti-Smith antibody negative.", ["Jordan Smith"]);
    expect(anti).toContain("Anti-");
    expect(anti).toContain("antibody negative.");
    expect(
      send("Smith-Lemli-Opitz syndrome was ruled out.", ["Jordan Smith"]),
    ).toContain("Lemli-Opitz");
    expect(
      send("Sospecha de síndrome de Smith-Lemli-Opitz.", ["Jordan Smith"]),
    ).toContain("Lemli-Opitz");
  });

  it.each([
    // Two surnames, or three not called a syndrome, are still one person's name.
    ["Mrs Nordwick-Example called.", "Nordwick"],
    ["Avery Example-Nordwick-Lee attended.", "Nordwick"],
    ["Example-Nordwick syndrome clinic: Avery attended.", "Nordwick"],
  ])("still removes the joined half in %j", (text, half) => {
    expect(send(text, ["Avery Example"])).not.toContain(half);
  });
});
