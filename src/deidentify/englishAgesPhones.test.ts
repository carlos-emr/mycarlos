import { describe, expect, it } from "vitest";
import { deidentify } from "./deidentify";

// Synthetic text only. Ages of 90 and over and telephone numbers in the ways English clinical
// notes write them; the second block of each describe is ordinary clinical text that must come
// out exactly as it went in. The native re-check has no age or phone check, so the page remover
// is the only net for these.
const run = (text: string) => deidentify(text, { knownNames: [] }).toSend;

describe("ages of 90 and over, written in English without 'old'", () => {
  it.each([
    ["Pt is 92 years, lives alone.", "92"],
    ["She is 91 yrs.", "91"],
    ["Seen at 91yrs for review.", "91"],
    ["Aged 92 yr. with falls.", "92"],
    ["Seen, 91 years of age.", "91"],
    ["91 yrs of age, widowed.", "91"],
    ["At the age of 91 she fell.", "91"],
    ["Turning 91 next month.", "91"],
    ["She turned 93 in May.", "93"],
    ["She is 93.", "93"],
    ["He's 93 and lives alone.", "93"],
    ["Her 91st birthday was last week.", "91"],
    ["She celebrated her 93rd birthday.", "93"],
    ["91F with chest pain.", "91"],
    ["A 91F with CHF.", "91"],
    ["Admitted: 92 M, falls.", "92"],
    ["Pt (93F) admitted.", "93"],
    ["Seen: 92yoF.", "92"],
    ["92-yo with falls.", "92"],
    ["93yr old woman.", "93"],
    ["93 y-o man.", "93"],
    ["93-y-o man.", "93"],
    ["Seen at 91y today.", "91"],
    ["91 y 3 m old.", "91"],
    ["Age/Sex: 91/F", "91"],
    ["91/F, widowed.", "91"],
    ["F/91 with falls.", "91"],
    ["M/92 with falls.", "92"],
    ["92 and female, lives alone.", "92"],
    ["92, female, lives alone.", "92"],
    ["Female, 92, lives alone.", "92"],
    ["91.5 years old.", "91"],
    ["91 years, 3 months.", "91"],
    ["Ninety-one years old.", "inety"],
    ["He is ninety-three.", "inety"],
    ["Ninety three year old woman.", "inety"],
    ["Ninety-Two-year-old man.", "inety"],
    ["Age: ninety-one.", "inety"],
    ["Aged ninety-one with falls.", "inety"],
    ["One hundred and two years old.", "undred"],
  ])("%s", (text, secret) => {
    const sent = run(text);
    expect(sent).toMatch(/\[AGE \d+/);
    expect(sent).not.toContain(secret);
    // The whole age is gone, not a fragment of it: what is left of the sentence holds no number
    // from 90 to 119 and no word of one.
    const rest = sent.replace(/\[[^\]]*\]/g, "");
    expect(rest).not.toMatch(
      /\b(?:9\d|1[01]\d)\b|ninety|hundred|\b(?:one|two|three)\b/i,
    );
  });

  it("two ages that differ by a fraction keep their own placeholder", () => {
    const result = deidentify(
      "Seen at 91 years, and her sister at 91.5 years.",
      {
        knownNames: [],
      },
    );
    expect(result.toSend).toMatch(/\[AGE 1, 90\+\].*\[AGE 2, 90\+\]/);
  });

  it.each([
    ["Patient IS 92 M with falls.", "92"],
    ["Pt WAS 92F.", "92"],
    ["Admitted: 91F.", "91"],
  ])("%s: the cue in capitals", (text, secret) => {
    expect(run(text)).not.toContain(secret);
  });

  it.each([
    "Temperature today is 101F.",
    "Fever overnight and the temp this morning is 101F.",
    "In the past 100 years the clinic grew.",
    "Over the last 95 yrs of records.",
    "She is 93 pounds.",
    "She is 93 days into recovery.",
    "He was 95 minutes late.",
  ])("leaves %s alone", (text) => {
    expect(run(text)).toBe(text);
  });

  // An age over 89 is PHI, so "She was 92 on room air" and "She is 96 and afebrile" are read as
  // ages on purpose, and the number goes with them.
  it.each([
    "She was 92 on room air.",
    "She is 96 and afebrile.",
    "He is 91 with a fever.",
  ])("%s: an age over 89 is PHI, so it is removed", (text) => {
    const sent = run(text);
    expect(sent).toMatch(/\[AGE \d+/);
    expect(sent.replace(/\[[^\]]*\]/g, "")).not.toMatch(/9[0-9]/);
  });

  it.each([
    "Room, 91F.",
    "On the ward, Room, 92M.",
    "Bed, 92M tonight.",
    "Ward, 91F.",
    "She is 93 bpm.",
    "She is 93 mmHg.",
    "She is 93 mg.",
    "She is 93 kg.",
    "She is 93 lbs.",
    "She is 93 cm tall.",
    "She is 93% saturated.",
    "She is 93.5 today.",
    "Female, 92 bpm.",
    "Female, 92 mg.",
    "Male 92 days.",
    "Turning 90 degrees.",
  ])("leaves %s alone", (text) => {
    expect(run(text)).toBe(text);
  });

  it.each([
    "Give 5 IV 2000 mL over 4 hours.",
    "Dose 10-300 mg daily.",
    "BP 120/80, HR 92, RR 18.",
    "HR is 92 and regular.",
    "Pulse is 92.",
    "SpO2 92% on room air.",
    "Room 91F",
    "Bed 92M tonight.",
    "Temp 91F",
    "Temp 101F at night.",
    "Temperature is 101F.",
    "Fever was 101F.",
    "Temp: 101F today.",
    "Weight 92 kg.",
    "She is 92 kg.",
    "Glucose 5.2 and 92 mg/dL.",
    "Stage 3 II 2020.",
    "Seen at 07:40 and 15:12.",
    "Founded 100 years ago.",
    "Done 100 years later.",
    "Over 100 years of history.",
    "Smoked 20 years.",
    "Pack-years 95.",
    "Ninety percent of doses.",
    "Ninety mg given.",
    "Floor 92 M",
    "Lot 91F2",
    "Ward 91",
    "In her 90s, lives alone.",
  ])("leaves %s alone", (text) => {
    expect(run(text)).toBe(text);
  });
});

describe("telephone numbers in the ways English notes write them", () => {
  it.each([
    ["Work: 555-0142", "0142"],
    ["Home 555 0142", "0142"],
    ["(W) 555-0142", "0142"],
    ["(H) 555-0142", "0142"],
    ["Ph: 555-0142", "0142"],
    ["Work: 555-0142 ext. 123", "123"],
    ["Home: 416-555-0142 x45", "x45"],
    ["Ph: 555-0142 ext 7", "ext"],
    ["Ph. 555-0142", "0142"],
    ["Ph # 555-0142", "0142"],
    ["Work: (416) 555-0142", "0142"],
    ["Home: 416-555-0142", "0142"],
    ["phone no. 5550142", "0142"],
    ["Phone number: 555-0142", "0142"],
    ["Tel no. 5550142", "0142"],
    ["Pager: 5550142", "0142"],
    ["Cell: 555-0142", "0142"],
    ["Mobile 555 0142", "0142"],
    ["call 555-0142", "0142"],
    ["Call at 555-0142 after 5.", "0142"],
    ["Reach her at 555-0142 after 5.", "0142"],
    ["Call 416/555-0142 today.", "0142"],
    ["Call +14165550142 today.", "0142"],
    ["Call 416 - 555 - 0142 today.", "0142"],
    ["Call 001 416 555 0142 now.", "0142"],
    ["Call 011 1 416 555 0142 now.", "0142"],
  ])("%s", (text, secret) => {
    const sent = run(text);
    expect(sent).not.toContain(secret);
    expect(sent).toMatch(/\[(?:PHONE|SIN) \d+\]/);
    // The whole number and its extension are gone, not only the last four digits.
    expect(sent.replace(/\[[^\]]*\]/g, "")).not.toMatch(/\d{3}|\bext|\bx\d/i);
  });

  it.each([
    "pH 7.35-7.45, pCO2 40.",
    "Arterial pH 7.40 and PH 7.38.",
    "Ph 555",
    "Work: 2015-2020 as a nurse.",
    "Work: 1500-1800 hrs.",
    "Home 2020-2023.",
    "Mobile 1200-1500 steps a day.",
    "Cell count 1500-1800 per field.",
    "Home BP 120/80 and HR 92.",
    "Work 5 days a week.",
    "Call 911 if worse.",
    "Call 1000 mL back.",
    "Home 5 mg daily.",
    "Temp 36.5 37.2 38.1 today.",
    "Platelets 250-450.",
    "Lab 250 x10^9/L, INR 1.1.",
    "Dose 100/200 2000 mL.",
    "Give 5 IV 2000 mL.",
    "Seen at 07:40, room 412, bed 3.",
  ])("leaves %s alone", (text) => {
    expect(run(text)).toBe(text);
  });
});
