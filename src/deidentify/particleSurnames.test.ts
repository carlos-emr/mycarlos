import { describe, expect, it } from "vitest";
import { deidentify } from "./deidentify";

// Synthetic surnames only. A surname that starts with a lower-case particle ("de", "van der", "da",
// "von") is ordinary in French, Portuguese, Spanish and Dutch, and is written that way right after
// a title or an initial.
const send = (text: string) => deidentify(text, { knownNames: [] }).toSend;

describe("a surname that starts with a lower-case particle", () => {
  it.each([
    ["Dr. van der Ardleigh agreed.", "Ardleigh"],
    ["Seen by Dr. de Quillfeather today.", "Quillfeather"],
    ["Mr. van Nordwick called.", "Nordwick"],
    ["Mme de la Bastarache est venue.", "Bastarache"],
    ["Dre M. de la Bastarache a vu la patiente.", "Bastarache"],
    ["Dr. P. de Quillfeather.", "Quillfeather"],
    ["Dr. J. von Ardleigh.", "Ardleigh"],
    ["Dr. L. da Nordwick.", "Nordwick"],
    ["Mrs. P. de Quillfeather called.", "Quillfeather"],
    ["Signed: P. de Quillfeather, MD", "Quillfeather"],
    ["Dictated by P. de Quillfeather.", "Quillfeather"],
  ])("removes the name in %j", (text, surname) => {
    expect(send(text)).not.toContain(surname);
  });

  it("removes the whole name after a label and a title, not the title alone", () => {
    const out = send("Referring physician: Dr. P. de Quillfeather");
    expect(out).not.toContain("Quillfeather");
    expect(out).not.toContain("P. de");
  });

  it.each([
    "M. le Directeur a signé la lettre.",
    "Le médecin de garde a vu la patiente.",
  ])("leaves a role after an article alone: %j", (text) => {
    expect(send(text)).toBe(text);
  });

  it("keeps the title words of a doctor named after an article", () => {
    const out = send("Vu par le Dr Ardleigh.");
    expect(out).toContain("par le Dr");
    expect(out).not.toContain("Ardleigh");
  });

  it.each([
    "Revisado por el Servicio de Cardiología.",
    "Firmado por el Médico de Guardia.",
  ])("leaves a Spanish article after por alone: %j", (text) => {
    expect(send(text)).toBe(text);
  });

  it("keeps the article before a titled doctor after por", () => {
    const out = send("Revisado por el Dr. Quillfeather Ardleigh.");
    expect(out).toContain("por el Dr.");
    expect(out).not.toContain("Quillfeather");
  });

  it.each([
    ["Seen by Dr. el Quillfeather.", "Quillfeather"],
    ["Sr. del Ardleigh llamó.", "Ardleigh"],
    ["Reviewed by al Nordwick.", "Nordwick"],
  ])("still removes the name after a title or al in %j", (text, surname) => {
    expect(send(text)).not.toContain(surname);
  });
});
