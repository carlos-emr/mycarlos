import { describe, expect, it } from "vitest";
import {
  bracketedMunicipalities,
  facilitySpans,
  isSingleWordMunicipality,
  municipalitySpans,
  type Span,
} from "./gazetteer";
import facilities from "./gazetteers/healthcare-facilities.json";
import municipalities from "./gazetteers/municipalities.json";

// The place half of the gazetteer, called directly: which facility and municipality names it
// finds in a text and where. The given-name half is in givenNameGate.test.ts; the anonymizer's
// use of these spans is in cityNames.test.ts and the others. Every name here is a public place
// from the lists; the texts around them are FAKE.

const found = (text: string, spans: (text: string) => Span[]) =>
  spans(text).map((span) => text.slice(span.start, span.end));

describe("the lists these tests rely on", () => {
  it("hold the places used below", () => {
    for (const name of [
      "Mount Sinai Hospital",
      "Algoma Public Health",
      "Algoma Public Health Unit",
      "Aberdeen Health & Community Services",
    ])
      expect(facilities.names).toContain(name);
    for (const name of [
      "Thunder Bay",
      "North Bay",
      "West End",
      "Grand Falls",
      "Grand Falls-Windsor",
      "La Prairie",
      "Lake of the Woods",
      "Rouyn-Noranda",
      "Mississauga",
      "Lévis",
    ])
      expect(municipalities.names).toContain(name);
  });
});

describe("facilitySpans", () => {
  it("finds a facility in any case, and gives where it stands", () => {
    const text = "FAKE note: seen at Mount Sinai Hospital on Monday.";
    expect(facilitySpans(text)).toEqual([{ start: 19, end: 39 }]);
    expect(found("seen at mount sinai hospital", facilitySpans)).toEqual([
      "mount sinai hospital",
    ]);
  });

  it("takes the longest name that stands at a place", () => {
    expect(found("Algoma Public Health Unit called.", facilitySpans)).toEqual([
      "Algoma Public Health Unit",
    ]);
    expect(found("Algoma Public Health called.", facilitySpans)).toEqual([
      "Algoma Public Health",
    ]);
  });

  it("allows a short bit of punctuation between the words, but not a long one or a new line", () => {
    expect(
      found("Aberdeen Health & Community Services wrote.", facilitySpans),
    ).toEqual(["Aberdeen Health & Community Services"]);
    expect(found("Mount Sinai, Hospital", facilitySpans)).toEqual([
      "Mount Sinai, Hospital",
    ]);
    expect(found("Mount Sinai -- Hospital", facilitySpans)).toEqual([]);
    expect(found("Mount Sinai\nHospital", facilitySpans)).toEqual([]);
  });

  it("matches whole words only", () => {
    expect(found("Mount Sinai Hospitals", facilitySpans)).toEqual([]);
    expect(found("XMount Sinai Hospital", facilitySpans)).toEqual([]);
  });

  it("finds each of several names, in order", () => {
    expect(
      found(
        "From Mount Sinai Hospital to Algoma Public Health Unit.",
        facilitySpans,
      ),
    ).toEqual(["Mount Sinai Hospital", "Algoma Public Health Unit"]);
    expect(facilitySpans("")).toEqual([]);
  });

  it("does not find a name again inside the longer one it is part of", () => {
    // "Shepherd Lodge" is a facility of its own, and the last two words of "Good Shepherd Lodge".
    expect(facilities.names).toContain("Shepherd Lodge");
    expect(found("Moved to Good Shepherd Lodge.", facilitySpans)).toEqual([
      "Good Shepherd Lodge",
    ]);
  });
});

describe("municipalitySpans", () => {
  it("finds a town of two or more words in any case when its words are not everyday ones", () => {
    expect(
      found("Moved from Thunder Bay last year.", municipalitySpans),
    ).toEqual(["Thunder Bay"]);
    expect(found("moved to thunder bay", municipalitySpans)).toEqual([
      "thunder bay",
    ]);
  });

  it("does not find a one-word town (the caller's rules read those)", () => {
    expect(found("Lives in Mississauga.", municipalitySpans)).toEqual([]);
  });

  it("finds an everyday-word town only as written or right after a place word", () => {
    expect(found("She lives in North Bay.", municipalitySpans)).toEqual([
      "North Bay",
    ]);
    expect(found("Grew up in north bay.", municipalitySpans)).toEqual([
      "north bay",
    ]);
    expect(found("the north bay of the lake", municipalitySpans)).toEqual([]);
    expect(found("the west end of the ward", municipalitySpans)).toEqual([]);
    expect(found("Grew up in west end.", municipalitySpans)).toEqual([
      "west end",
    ]);
  });

  it("lets the linking words of a written name stay lower case", () => {
    // No place word before it, so every other word must start with a capital.
    expect(found("Lake of the Woods was cold.", municipalitySpans)).toEqual([
      "Lake of the Woods",
    ]);
    expect(found("Lake Of The Woods was cold.", municipalitySpans)).toEqual([
      "Lake Of The Woods",
    ]);
    expect(found("Lake of the woods was cold.", municipalitySpans)).toEqual([]);
    expect(found("A cabin near Lake of the Woods.", municipalitySpans)).toEqual(
      ["Lake of the Woods"],
    );
    expect(found("the lake of the woods behind it", municipalitySpans)).toEqual(
      [],
    );
  });

  it("needs a name that starts with a linking word to be written, even after a place word", () => {
    expect(found("Born in La Prairie.", municipalitySpans)).toEqual([
      "La Prairie",
    ]);
    expect(found("Born in la prairie.", municipalitySpans)).toEqual([]);
  });

  it("takes the longest town at a place", () => {
    expect(found("Moved to Grand Falls-Windsor.", municipalitySpans)).toEqual([
      "Grand Falls-Windsor",
    ]);
    expect(found("Moved to Grand Falls.", municipalitySpans)).toEqual([
      "Grand Falls",
    ]);
  });
});

describe("isSingleWordMunicipality", () => {
  it("is true for a one-word town in any case and with or without its accents", () => {
    for (const word of ["Mississauga", "MISSISSAUGA", "mississauga"])
      expect(isSingleWordMunicipality(word)).toBe(true);
    for (const word of ["Lévis", "Levis", "LÉVIS"])
      expect(isSingleWordMunicipality(word)).toBe(true);
  });

  it("is false for a town of two words, a part of one, and an ordinary word", () => {
    for (const word of ["Thunder Bay", "Thunder", "Mississaug", "hospital", ""])
      expect(isSingleWordMunicipality(word)).toBe(false);
  });
});

describe("bracketedMunicipalities", () => {
  it("gives the town alone between brackets, without the brackets or spaces", () => {
    const text = "Referred by the clinic (Rouyn-Noranda) last week.";
    expect(bracketedMunicipalities(text)).toEqual([{ start: 24, end: 37 }]);
    expect(
      found("Clinic ( Mississauga ) visit", bracketedMunicipalities),
    ).toEqual(["Mississauga"]);
    expect(
      found("Seen (Thunder Bay) and (La Prairie).", bracketedMunicipalities),
    ).toEqual(["Thunder Bay", "La Prairie"]);
  });

  it("finds a one-word town and an everyday-word town, which the other rules leave", () => {
    expect(found("(North Bay)", bracketedMunicipalities)).toEqual([
      "North Bay",
    ]);
    expect(found("(Mississauga)", bracketedMunicipalities)).toEqual([
      "Mississauga",
    ]);
  });

  it("gives nothing for brackets that hold more than a town, or not one", () => {
    for (const text of [
      "(Mississauga, ON)",
      "(not a town)",
      "Mississauga",
      "(Mississauga\n)",
    ])
      expect(bracketedMunicipalities(text)).toEqual([]);
  });

  it("reads at most 40 characters between the brackets, spaces included", () => {
    // "Mississauga" is 11 characters: 29 spaces before it make 40, 30 make 41.
    const at = (pad: number) => `(${" ".repeat(pad)}Mississauga)`;
    expect(found(at(29), bracketedMunicipalities)).toEqual(["Mississauga"]);
    expect(bracketedMunicipalities(at(30))).toEqual([]);
  });
});
