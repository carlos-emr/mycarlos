import { afterEach, describe, expect, it } from "vitest";
import { setLocaleOverride, translate } from "../i18n";
import type { PatientProfile } from "../vault";
import { personFolderName, topLevelName } from "./personFolderName";

// #713: one person's top folder says "My records"; with several, each says the person's name.
const person = (id: string, displayName: string): PatientProfile => ({
  id,
  displayName,
  createdAtMs: 1,
});
const AVERY = person("profile-1", "FAKE Avery");
const ROBIN = person("profile-2", "FAKE Robin");

describe("personFolderName", () => {
  afterEach(() => setLocaleOverride(null));

  it("says My records with one person, in the reader's language", () => {
    setLocaleOverride("en");
    expect(personFolderName(AVERY, [AVERY])).toBe("My records");
    setLocaleOverride("fr");
    expect(personFolderName(AVERY, [AVERY])).toBe(
      translate("fr", "sidebar.myRecords"),
    );
  });

  it("says each person's own name with several", () => {
    setLocaleOverride("en");
    expect(personFolderName(AVERY, [AVERY, ROBIN])).toBe("FAKE Avery");
    expect(personFolderName(ROBIN, [AVERY, ROBIN])).toBe("FAKE Robin");
  });
});

describe("topLevelName", () => {
  afterEach(() => setLocaleOverride(null));

  it("names the person with that id as their folder does", () => {
    setLocaleOverride("en");
    expect(topLevelName("profile-2", [AVERY, ROBIN])).toBe("FAKE Robin");
    expect(topLevelName("profile-1", [AVERY])).toBe("My records");
  });

  it("says My records for no id or an id that is no one's, never another person's name", () => {
    setLocaleOverride("en");
    for (const id of [null, undefined, "", "profile-gone"])
      expect(topLevelName(id, [AVERY, ROBIN])).toBe("My records");
    expect(topLevelName("profile-1", [])).toBe("My records");
  });
});
