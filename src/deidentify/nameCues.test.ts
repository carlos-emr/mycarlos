import { describe, expect, it } from "vitest";
import { deidentify } from "./deidentify";

// Names after the words that introduce a person in a letter or a note. Synthetic names only.
// A first word that is a known given name is what separates "Patient Dale McKay" from the
// heading "Patient Tolerated Procedure"; the title rule (Mr, Mrs, Ms, Rev, ...) takes any name.
const run = (text: string) => deidentify(text, { knownNames: [] }).toSend;

describe("a name after Dear, Pt, Patient, named or called", () => {
  it.each([
    ["Dear Fiona Fakewell,", "Fakewell"],
    ["Dear Fiona Mae Fakewell,", "Fakewell"],
    ["A 70F named Fiona Fakewell.", "Fakewell"],
    ["The patient is called Dale McKay.", "McKay"],
    ["Pt Fiona Fakewell was seen.", "Fakewell"],
    ["Pt. Dale McKay is stable.", "McKay"],
    ["PT Dale McKay is stable.", "McKay"],
    ["Patient Dale McKay was seen.", "McKay"],
    ["Patient Fiona Mae Fakewell attended.", "Fakewell"],
    ["PATIENT Dale McKay", "McKay"],
    ["PT. Dale McKay is stable.", "McKay"],
    ["Dear Fiona,", "Fiona"],
    ["Dear Rose,", "Rose"],
    ["Dear Will,", "Will"],
    ["He was named Will.", "Will"],
    ["The patient is called Rose today.", "Rose"],
    ["Dear Fiona and Dale,", "Dale"],
    ["Pt Fiona and Dale Fakewell were seen.", "Dale"],
    ["Pt Rose Fakewell was seen.", "Fakewell"],
    ["Pt Will Fakewell was seen.", "Fakewell"],
    ["Pt Fiona was seen.", "Fiona"],
    ["named Fiona de la Fakewell", "Fakewell"],
    ["Patient Fiona van der Berg arrived.", "Berg"],
  ])("%s", (text, secret) => {
    const sent = run(text);
    expect(sent).toMatch(/\[NAME \d+\]/);
    expect(sent).not.toContain(secret);
    // Nor the given name: only the cue and the rest of the sentence are left.
    expect(sent).not.toMatch(/Fiona|Dale|Wm\./);
  });

  it.each([
    "Dear Doctor,",
    "Dear Colleague,",
    "Dear Sir or Madam,",
    "Dear Team,",
    "Dear Parents,",
    "Patient Tolerated Procedure well.",
    "Patient Education given.",
    "Pt Advised to rest.",
    "Patient Consents To Treatment.",
    "Patient Was Seen Today.",
    "Pt Denies Chest Pain.",
    "Patient Information Sheet",
    "Patient Instructions Reviewed",
    "Pt Is Stable.",
    "Patient Reports Pain.",
    "Patient Agrees With Plan.",
    "A patient named Warfarin was started.",
    "named Tylenol Extra",
    "Patient Safety Plan reviewed.",
    "Patient Will Follow Up.",
    "Pt Will return Monday.",
    "Pt Will be seen again.",
    "Pt Rose to 5 cm.",
    "Pt Grace period ended.",
    "Pt Mark Complete.",
    "Pt Will Return Monday.",
    "Pt Hope Complete.",
    "Pt Care Summary attached.",
  ])("leaves %s alone", (text) => {
    expect(run(text)).toBe(text);
  });
});

describe("two people greeted together", () => {
  it("takes the second name only when it is a given name too", () => {
    expect(run("Dear Fiona and Dale,")).toBe("Dear [NAME 1],");
    expect(run("Dear Fiona and Colleagues,")).toBe(
      "Dear [NAME 1] and Colleagues,",
    );
  });
});

describe("a known given name after Pt or Patient that is left in the text is flagged for the preview", () => {
  const flagged = (text: string) =>
    deidentify(text, { knownNames: [] }).onDevice.possibleNames.map(
      (possible) => possible.original,
    );

  it.each([
    ["Patient Fiona was seen.", "Fiona"],
    ["Pt Mark was seen.", "Mark"],
    ["Patient Avery was calm.", "Avery"],
    ["Pt Will return Monday.", "Will"],
  ])("%s", (text, word) => {
    // Left as it is (the patient may send it as it stands), and named for the preview.
    expect(run(text)).toBe(text);
    expect(flagged(text)).toEqual([word]);
  });

  it.each([
    "Patient Tolerated Procedure well.",
    "Pt Advised to rest.",
    "Patient Education given.",
    "Dear Colleague,",
  ])("flags nothing in %s", (text) => {
    expect(flagged(text)).toEqual([]);
  });

  it("flags no name that is removed", () => {
    expect(flagged("Patient Dale McKay was seen.")).toEqual([]);
  });
});

describe("a name after a title", () => {
  it.each([
    ["Mrs. St. Pierre called.", "Pierre"],
    ["Rev. Wm. Fakewell came.", "Fakewell"],
    ["Rev Fiona Fakewell came.", "Fakewell"],
    ["Reverend Dale McKay came.", "McKay"],
    ["Dear Mr. Fakewell,", "Fakewell"],
    ["Dear Ms Fiona Fakewell,", "Fakewell"],
  ])("%s", (text, secret) => {
    const sent = run(text);
    expect(sent).toMatch(/\[NAME \d+\]/);
    expect(sent).not.toContain(secret);
    expect(sent).not.toMatch(/St\.|Wm\./);
  });

  // A clinician after "Dr." is a doctor, as before: this change does not touch it.
  it.each([
    ["Dr. Okafor saw the patient.", /\[DOCTOR \d+\]/],
    ["Dear Dr. Okafor,", /\[DOCTOR \d+\]/],
    ["Referred by Dr. Fiona Fakewell.", /\[DOCTOR \d+\]/],
  ])("%s stays a doctor", (text, doctor) => {
    expect(run(text)).toMatch(doctor);
    expect(run(text)).not.toMatch(/\[NAME \d+\]/);
  });
});
