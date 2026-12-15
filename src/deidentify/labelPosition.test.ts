import { describe, expect, it } from "vitest";
import { deidentify, restore } from "./deidentify";

// A value that is also the first letters of its own label (#713). The value's place was found by
// searching the matched text, which found the label: "Patient: Pat" came out as
// "[NAME 1]ient: [NAME 1]". Every person and number here is FAKE.
const run = (source: string) =>
  deidentify(source, { knownNames: [], dayFirst: true });

describe("a value that is the first letters of its label", () => {
  it.each([
    ["Patient: Pat", "Patient: [NAME 1]"],
    ["PATIENT: PAT", "PATIENT: [NAME 1]"],
    ["Patient : Pat", "Patient : [NAME 1]"],
    ["Patient:Pat", "Patient:[NAME 1]"],
    ["Patient - Pat", "Patient - [NAME 1]"],
    ["Patient name: Pat", "Patient name: [NAME 1]"],
    ["Name: Na", "Name: [NAME 1]"],
    ["Name: Nam", "Name: [NAME 1]"],
    ["Nurse: Nur", "Nurse: [NAME 1]"],
    ["Client: Cli", "Client: [NAME 1]"],
    ["Contact: Con", "Contact: [NAME 1]"],
    ["Patiente: Pat", "Patiente: [NAME 1]"],
    ["Paciente: Pac", "Paciente: [NAME 1]"],
    ["Pacjent: Pac", "Pacjent: [NAME 1]"],
  ])("%s keeps its label and loses only the name", (source, expected) => {
    const result = run(source);
    expect(result.toSend).toBe(expected);
    expect(result.onDevice.removed.map((part) => part.kind)).toEqual(["name"]);
    expect(restore(result.toSend, result)).toBe(source);
  });

  it.each([
    [
      "Patient: Pat\nSeen today for a cough.",
      "Patient: [NAME 1]\nSeen today for a cough.",
    ],
    [
      "Patient: Pat DOB: 1970-01-02",
      "Patient: [NAME 1] DOB: [DATE OF BIRTH 1]",
    ],
    [
      "Patient name: Pat\nMRN: 4455667\nSeen by Dr Fakewell.",
      "Patient name: [NAME 1]\nMRN: [RECORD NUMBER 1]\nSeen by [DOCTOR 1].",
    ],
  ])("a header line %j keeps its label", (source, expected) => {
    const result = run(source);
    expect(result.toSend).toBe(expected);
    expect(restore(result.toSend, result)).toBe(source);
  });
});

describe("an address value that is the first letters of its label", () => {
  // Here the value itself was left in the text: the address finding sat on the label, and an
  // address has no later step that removes its other copies ("[ADDRESS 1]ress: Add").
  it.each([
    ["Address: Add", "Address: [ADDRESS 1]", "Add"],
    ["Address: Addres", "Address: [ADDRESS 1]", "Addres"],
    ["Home address: Ho", "Home address: [ADDRESS 1]", "Ho"],
    ["Home address : Home", "Home address : [ADDRESS 1]", "Home"],
    ["Mailing address: Mail", "Mailing address: [ADDRESS 1]", "Mail"],
    ["Adresse : Ad", "Adresse : [ADDRESS 1]", "Ad"],
    ["Domicile: Dom", "Domicile: [ADDRESS 1]", "Dom"],
    ["Residencia: Res", "Residencia: [ADDRESS 1]", "Res"],
  ])("%s removes the value and keeps the label", (source, expected, value) => {
    const result = run(source);
    expect(result.toSend).toBe(expected);
    expect(result.toSend.endsWith(value)).toBe(false);
    expect(result.onDevice.removed.map((part) => part.kind)).toEqual([
      "address",
    ]);
    expect(restore(result.toSend, result)).toBe(source);
  });
});

describe('"Nombre" and "Nome", which also mean "number"', () => {
  // One word after these two labels is a count only when the counted thing follows on the line.
  // With nothing after it, it is a name and goes; so does a word that is the label's own first
  // letters, which was removed before this change (by accident: the check that keeps a count read
  // the text before a value placed on the label, and found none).
  it.each([
    ["Nombre: Nom", "Nombre: [NAME 1]"],
    ["Nombre: Zed", "Nombre: [NAME 1]"],
    ["Nome: Nom", "Nome: [NAME 1]"],
    ["Nome: Zed", "Nome: [NAME 1]"],
    ["NOMBRE: BRE", "NOMBRE: [NAME 1]"],
    [
      "Nombre: Zed\nSeen today for a cough.",
      "Nombre: [NAME 1]\nSeen today for a cough.",
    ],
    ["Nombre: Nom comprimés par jour.", "Nombre: [NAME 1] comprimés par jour."],
    ["Nombre: Nom Fakewell", "Nombre: [NAME 1]"],
    ["Nome: Nom Fakewell", "Nome: [NAME 1]"],
  ])("%j loses the name and keeps the label", (source, expected) => {
    const result = run(source);
    expect(result.toSend).toBe(expected);
    expect(result.onDevice.removed.map((part) => part.kind)).toEqual(["name"]);
    expect(restore(result.toSend, result)).toBe(source);
  });

  it.each([
    "Nombre : Deux comprimés par jour.",
    "Nombre: Trois gouttes le soir.",
    "Nombre: 3",
    "Nombre: 3 comprimés",
    "Nome: 12",
  ])("%j is a count, and stays", (source) => {
    expect(run(source).toSend).toBe(source);
  });
});

describe("a value that stands more than once", () => {
  // The label keeps its letters, and no copy of the value is left in the text.
  it.each([
    [
      "Patient: Pat\nPat was seen today.",
      "Patient: [NAME 1]\n[NAME 1] was seen today.",
      /(?<![\p{L}])Pat(?![\p{L}])/u,
    ],
    [
      "Name: Nam\nNam attended with her son.",
      "Name: [NAME 1]\n[NAME 1] attended with her son.",
      /(?<![\p{L}])Nam(?![\p{L}])/u,
    ],
    [
      "Nurse: Nur\nNurse Nur gave the vaccine.",
      "Nurse: [NAME 1]\nNurse [NAME 1] gave the vaccine.",
      /(?<![\p{L}])Nur(?![\p{L}])/u,
    ],
    [
      "Client: Cli\nClient: Cli",
      "Client: [NAME 1]\nClient: [NAME 1]",
      /(?<![\p{L}])Cli(?![\p{L}])/u,
    ],
    [
      "Contact: Con (Con is the daughter)",
      "Contact: [NAME 1] ([NAME 1] is the daughter)",
      /(?<![\p{L}])Con(?![\p{L}])/u,
    ],
    ["Patient: Pat Pat", "Patient: [NAME 1]", /(?<![\p{L}])Pat(?![\p{L}])/u],
    ["Patient: Pat, Pat", "Patient: [NAME 1]", /(?<![\p{L}])Pat(?![\p{L}])/u],
    [
      "MRN: 4455667\nChart: 4455667",
      "MRN: [RECORD NUMBER 1]\nChart: [RECORD NUMBER 1]",
      /4455667/u,
    ],
    [
      "MRN 4455667 / MRN 4455667",
      "MRN [RECORD NUMBER 1] / MRN [RECORD NUMBER 1]",
      /4455667/u,
    ],
  ])("%j leaves no copy of the value", (source, expected, value) => {
    const result = run(source);
    expect(result.toSend).toBe(expected);
    expect(result.toSend).not.toMatch(value);
    expect(restore(result.toSend, result)).toBe(source);
  });
});
