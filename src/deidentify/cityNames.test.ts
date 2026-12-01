import { describe, expect, it } from "vitest";
import { deidentify } from "./deidentify";

// A one-word Canadian city or town (the census list, `municipalities.json`) is removed wherever it
// stands in the text, not only beside a street or a province. Synthetic sentences only.
//
// What happens to a place name inside an institution's name:
// - a name the remover already knows as a clinic or a hospital ("Mississauga Hospital") is
//   replaced whole by one [CLINIC n]; the city is part of that name;
// - an institution it does not recognise ("Hamilton Health Sciences") loses the city and keeps the
//   rest: "[ADDRESS 1] Health Sciences", which still reads.
// A city that is also a given name, a person after a title or in a name, a clinical or everyday
// word, or on the short exceptions list (Banff, Wawa, counties) is left to the other rules.
const run = (text: string) => deidentify(text, { knownNames: [] }).toSend;

describe("a city or town standing alone", () => {
  it.each([
    ["Born in Mississauga.", "Mississauga"],
    ["Referred from Ottawa.", "Ottawa"],
    ["Moved to Edmonton last year.", "Edmonton"],
    ["She moved from Barrie to Timmins.", "Timmins"],
    ["Lives near TORONTO.", "TORONTO"],
    ["Toronto's winters are cold.", "Toronto"],
    ["Seen in Hamilton.", "Hamilton"],
    ["Seen at Mississauga General.", "Mississauga"],
    ["Lives in Scarborough.", "Scarborough"],
    ["Moved from Etobicoke.", "Etobicoke"],
    ["A clinic in Kanata.", "Kanata"],
    ["Raised in Nepean.", "Nepean"],
    ["Born in Orleans.", "Orleans"],
    ["Seen in Dartmouth.", "Dartmouth"],
    ["Lives in Surrey.", "Surrey"],
    ["Referred from Sudbury.", "Sudbury"],
    ["Lives in North York.", "North York"],
    ["A Toronto-based clinic.", "Toronto"],
    ["The Ottawa-area family doctor.", "Ottawa"],
    ["Edmonton-born patient.", "Edmonton"],
  ])("%s", (text, city) => {
    const sent = run(text);
    expect(sent).toMatch(/\[ADDRESS \d+\]/);
    expect(sent).not.toContain(city);
  });

  it("takes the city out of an institution's name the remover does not know, and keeps the rest", () => {
    expect(run("Hamilton Health Sciences")).toBe("[ADDRESS 1] Health Sciences");
    expect(run("Seen at Mississauga General.")).toBe(
      "Seen at [ADDRESS 1] General.",
    );
  });

  it("leaves a known hospital as one clinic, with no city placeholder beside it", () => {
    expect(run("Seen at Mississauga Hospital.")).toBe("Seen at [CLINIC 1].");
    expect(run("Kingston General Hospital")).toBe("[CLINIC 1]");
  });
});

describe("a province's name that is also a city stays, until the text says it is the city", () => {
  // Main went red when #616 (a one-word city is removed) met the Quebec Health test: "Quebec" alone
  // is the province, which identifies nobody.
  it.each([
    "Quebec Health 2020 2021 summary.",
    "She moved to Quebec last year.",
    "Québec is a province.",
    "New Brunswick Health 2020-2021 review.",
    "Brunswick and Nova Scotia plans.",
  ])("leaves %s alone", (text) => {
    expect(run(text)).not.toContain("[ADDRESS");
  });

  it("leaves the exact sentence that failed on main unchanged", () => {
    expect(run("Quebec Health 2020 2021 summary.")).toBe(
      "Quebec Health 2020 2021 summary.",
    );
  });

  it.each([
    ["Born in Quebec City.", "Quebec"],
    ["Born in quebec city.", "quebec"],
    ["Clinique à Ville de Québec.", "Québec"],
    ["Lives in Québec, QC.", "Québec"],
    ["Lives in Quebec QC G1R 5P9.", "Quebec"],
    ["Lives in Quebec, Que. G1R 5P9.", "Quebec"],
  ])("takes the city out of %s", (text, city) => {
    const sent = run(text);
    expect(sent).toMatch(/\[ADDRESS \d+\]/);
    expect(sent).not.toContain(city);
  });
});

describe("words that are also place names stay", () => {
  it.each([
    "Hope and Paradise are towns.",
    "She hopes for paradise.",
    "Banff and Wawa are towns.",
    "A Banff-style jacket.",
    "Victoria and Regina visited.",
    "The Alexander technique helps.",
    "Take Lancaster daily.",
    "York University clinic",
    "Sussex and Kent have counties.",
    "Mission and Orange are words.",
    "Rose and Grace came in.",
    "Dr. Hamilton saw her.",
    "She lives in London.",
    "Back from Paris and Athens.",
    "Montreal Cognitive Assessment 24/30.",
    "Ottawa Ankle Rules negative.",
    "Ottawa Knee Rules and Ottawa Foot Rules applied.",
    "Hamilton Depression Rating Scale 12.",
    "Hamilton Anxiety Rating Scale 9.",
    "Edmonton Symptom Assessment System, pain 3.",
    "Edmonton Frail Scale 4.",
    "Ottawa ankle rules negative.",
    "Montreal cognitive assessment 24/30.",
    "MONTREAL COGNITIVE ASSESSMENT 24/30",
    "Hamilton depression scale 12.",
    "Hamilton Rating Scale for Depression 14.",
    "Hamilton Rating Scale for Anxiety 9.",
    "edmonton symptom assessment system, edmonton frail scale 4.",
    "Ottawa SAH Rule applied.",
    "Ottawa COPD Risk Scale 3 and Ottawa Heart Failure Risk Scale 2.",
    "Visited New Orleans in March.",
    "Studied at Dartmouth College.",
    "The Toronto-Ottawa train.",
  ])("%s", (text) => {
    const sent = run(text);
    expect(sent).not.toMatch(/\[ADDRESS \d+\]/);
  });

  it("a person with a city's name is a person, not an address", () => {
    expect(run("Mr. Armstrong called.")).toBe("Mr. [NAME 1] called.");
    expect(run("Patient: Hamilton Armstrong")).toBe("Patient: [NAME 1]");
    expect(run("Dr. Hamilton saw her.")).toBe("Dr. [DOCTOR 1] saw her.");
  });
});
