import { humanValue } from "../test/humanText";
import { getLocale } from "../i18n";
import { describe, expect, it } from "vitest";
import {
  clinicsOf,
  fileExtension,
  formatBackupSize,
  formatBytes,
  formatFileSize,
  MAX_NAME_CHARS,
  NAME_INPUT_MAX_LENGTH,
  nameIsShared,
  nameTooLong,
  recordKind,
  searchKey,
} from "./recordPresentation";
import vaultRs from "../../src-tauri/src/vault.rs?raw";

describe("recordKind", () => {
  it.each([
    ["FAKE_Avery_Patient_Bloodwork.pdf", "Test result"],
    ["Lab results 2026.pdf", "Test result"],
    ["covid-tests.pdf", "Test result"],
    ["FAKE_Morgan_Patient_Imaging_Report.pdf", "Imaging"],
    ["Chest X-Ray.pdf", "Imaging"],
    ["scanned knee.pdf", "Imaging"],
    ["FAKE_Morgan_Patient_Prescription.pdf", "Prescription"],
    ["Medications list.pdf", "Prescription"],
    // Upper case must lower to the ASCII stems whatever the device locale is.
    ["IMAGING REPORT.PDF", "Imaging"],
    // A photo from the camera, or another JPEG, before any word in its name.
    ["Photo, 17 Oct 2026, 3.05 PM.jpg", "Photo"],
    ["Lab results.JPEG", "Photo"],
    ["scan.jpeg ", "Photo"],
  ])("recognises %s as %s", (name, label) => {
    expect(recordKind(name).label).toBe(label);
  });

  it.each([
    "Latest_Referral_Letter.pdf",
    "Collaboration agreement.pdf",
    "Prescan checklist.pdf",
    "Label instructions.pdf",
  ])("does not read a kind into a fragment of another word in %s", (name) => {
    expect(recordKind(name).label).toBe("Document");
  });
});

describe("formatBytes", () => {
  it("chooses the unit after rounding", () => {
    expect(formatBytes(1023)).toBe(
      `${new Intl.NumberFormat(getLocale()).format(1023)} B`,
    );
    expect(formatBytes(2048)).toBe("2 KB");
    expect(formatBytes(1_048_100)).toBe("1.0 MB");
  });
});

describe("formatBackupSize", () => {
  it("counts in 1000s, as the file app does, from kB to GB", () => {
    expect(formatBackupSize(600_000)).toBe("600 kB");
    expect(formatBackupSize(1_000_000)).toBe("1.0 MB");
    expect(formatBackupSize(2_450_000)).toBe("2.5 MB");
    expect(formatBackupSize(1_000_000_000)).toBe("1.0 GB");
    expect(formatBackupSize(12_340_000_000)).toBe("12.3 GB");
  });

  it("chooses the unit after rounding, on both sides of each boundary", () => {
    // kB to MB: 999.5 kB rounds to 1000 kB, which is 1.0 MB.
    expect(formatBackupSize(999_499)).toBe("999 kB");
    expect(formatBackupSize(999_500)).toBe("1.0 MB");
    expect(formatBackupSize(999_999)).toBe("1.0 MB");
    expect(formatBackupSize(1_000_000)).toBe("1.0 MB");
    expect(formatBackupSize(1_049_999)).toBe("1.0 MB");
    expect(formatBackupSize(1_050_000)).toBe("1.1 MB");
    // MB to GB: 999.95 MB rounds to 1000.0 MB, which is 1.0 GB.
    expect(formatBackupSize(999_949_999)).toBe("999.9 MB");
    expect(formatBackupSize(999_950_000)).toBe("1.0 GB");
    expect(formatBackupSize(999_999_999)).toBe("1.0 GB");
    expect(formatBackupSize(1_000_000_000)).toBe("1.0 GB");
    expect(formatBackupSize(1_049_999_999)).toBe("1.0 GB");
    expect(formatBackupSize(1_050_000_000)).toBe("1.1 GB");
  });

  it("never says a backup with anything in it is 0 kB", () => {
    expect(formatBackupSize(0)).toBe("1 kB");
    expect(formatBackupSize(400)).toBe("1 kB");
    expect(formatBackupSize(1_499)).toBe("1 kB");
    expect(formatBackupSize(1_500)).toBe("2 kB");
  });
});

describe("nameTooLong", () => {
  it("counts characters of the trimmed name, as the vault does", () => {
    expect(nameTooLong("\u{1F4C1}".repeat(120))).toBe(false);
    expect(nameTooLong(`  ${"a".repeat(120)}  `)).toBe(false);
    expect(nameTooLong("a".repeat(121))).toBe(true);
  });

  it("allows the same number of characters as the vault's own check", () => {
    // The limit is written twice, here and in `validate_name`; a change to one must change the
    // other, or the page would offer a name the vault refuses (or refuse one it takes).
    const check =
      /fn validate_name\(name: &str\)[^]*?\.chars\(\)\.count\(\) > (\d+)/.exec(
        vaultRs,
      );
    expect(check, "validate_name's limit in vault.rs").not.toBeNull();
    expect(Number(check![1])).toBe(MAX_NAME_CHARS);
  });

  it("lets a name of the most characters be typed, even of characters that take two units", () => {
    // An input's maxLength counts UTF-16 units: a name of astral characters (emoji, rarer
    // CJK) at the limit must still fit in the box, so the check above, not the box, refuses.
    const longest = "\u{1F4C1}".repeat(MAX_NAME_CHARS);
    expect(longest.length).toBeLessThanOrEqual(NAME_INPUT_MAX_LENGTH);
    expect(nameTooLong(longest)).toBe(false);
  });
});

describe("nameIsShared", () => {
  // The same names the vault refuses (vault.rs,
  // no_person_takes_the_shared_folders_name_in_any_language).
  it("refuses Shared with me as any language shows it (#61)", () => {
    for (const name of [
      " shared WITH me ",
      " PARTAGÉS avec moi ",
      "Partage\u0301s avec moi",
      "compartido CONMIGO",
      "UDOSTĘPNIONE MI",
      "compartilhados comigo",
    ])
      expect(nameIsShared(name), name).toBe(true);
  });
  it("refuses it however its spaces and letters are typed, as the vault does", () => {
    // The same cases as ui_text.rs, so both sides agree.
    for (const name of [
      "Shared  with me",
      "Shared\u00a0with me",
      "Shared\u3000with\u2003me",
      "\ufeffShared with me\u0085",
      "\uff33\uff48\uff41\uff52\uff45\uff44 with me",
      "\t PARTAGÉS\u202favec moi \n",
    ])
      expect(nameIsShared(name), JSON.stringify(name)).toBe(true);
    for (const name of [
      "Sharedwith me",
      "Shared with me 2",
      "Shared \u200bwith me",
    ])
      expect(nameIsShared(name), JSON.stringify(name)).toBe(false);
  });
  it("lets a name that only holds it, or differs by a letter, be a person's", () => {
    for (const name of ["Partagés avec moi 2", "Compartido", "Udostępnione mu"])
      expect(nameIsShared(name), name).toBe(false);
  });
});

describe("searchKey", () => {
  it("does not depend on the device's locale", () => {
    // What a Turkish default locale would make of it.
    expect("Imaging".toLocaleLowerCase("tr")).toBe("ımaging");
    expect(searchKey("Imaging")).toBe(searchKey("imaging"));
  });

  it("matches an accent typed either way", () => {
    expect(searchKey("Café")).toBe(searchKey("Café"));
  });
});

describe("searchKey, for text a keyboard types another way (#763)", () => {
  it("reads full-width letters, digits and spaces as plain ones", () => {
    // As a Chinese or Japanese keyboard in full-width mode types them.
    expect(searchKey("ＦＡＫＥ　Ｄｏｃｕｍｅｎｔ　０４２")).toBe(
      searchKey("FAKE Document 042"),
    );
    expect(searchKey("FAKE Document 042.pdf")).toContain(
      searchKey("ＦＡＫＥ　Ｄｏｃｕｍｅｎｔ　０４２"),
    );
    // Half-width katakana is the same word as full-width.
    expect(searchKey("ｶﾀｶﾅ")).toBe(searchKey("カタカナ"));
  });

  it("counts every run of white space as one space", () => {
    const noBreak = String.fromCharCode(0xa0);
    const ideographic = String.fromCharCode(0x3000);
    expect(searchKey(`FAKE  Lab${noBreak}report`)).toBe(
      searchKey("FAKE Lab report"),
    );
    expect(searchKey("FAKE Lab report")).toContain(
      searchKey(`Lab${ideographic}report`),
    );
  });

  it("finds a name written with a superscript, subscript or ligature by its plain letters", () => {
    expect(searchKey("FAKE H₂O x² ﬁle")).toBe(searchKey("FAKE H2O x2 file"));
  });

  it("keeps letters that are different words apart", () => {
    expect(searchKey("Résumé")).not.toBe(searchKey("Resume"));
    expect(searchKey("字")).not.toBe(searchKey("子"));
  });
});

describe("fileExtension", () => {
  // The same cases as `file_extension_matches_the_rename_dialog` in vault.rs.
  it.each([
    ["Results.pdf", ".pdf"],
    ["Results.PDF", ".PDF"],
    ["Results.Pdf", ".Pdf"],
    ["a.pdf", ".pdf"],
    ["Report.pdf.pdf", ".pdf"],
    ["Report\u2028A.pdf", ".pdf"],
    ["字.pdf", ".pdf"],
    [".pdf", ""],
    ["pdf", ""],
    ["Resultspdf", ""],
    ["Results.pdf~", ""],
    ["Results.pdf\nA", ""],
    ["archive.tar.gz", ""],
    ["notes.c", ""],
    ["Scan 3.5 notes", ""],
    ["Visit 10.30am", ""],
    ["Mr.Jones", ""],
    ["字字", ""],
    ["photo.jpg", ""],
    ["Results.txt", ""],
    [".notes.pdf", ".pdf"],
    ["..pdf", ".pdf"],
    ["Results.pdf ", ""],
    // Nearly ".pdf" is not ".pdf".
    ["Results.pdx", ""],
    ["Results.pd", ""],
    ["Results.pxf", ""],
    ["Results.xdf", ""],
    ["Results.df", ""],
    ["Results.pf", ""],
    ["Results.pdff", ""],
  ])("gives %j the extension %j", (name, extension) => {
    expect(fileExtension(name)).toBe(extension);
  });
});

describe("formatFileSize", () => {
  it("counts as the platform's file app does, with the exact bytes", () => {
    // Android Files, macOS Finder and Linux file managers count in 1000s.
    expect(humanValue(formatFileSize(600_000, false))).toBe(
      humanValue(`600 kB, ${(600000).toLocaleString()} bytes`),
    );
    expect(humanValue(formatFileSize(2_500_000, false))).toBe(
      humanValue(`2.5 MB, ${(2500000).toLocaleString()} bytes`),
    );
    // Windows Explorer counts in 1024s.
    expect(humanValue(formatFileSize(600_000, true))).toBe(
      humanValue(`586 KB, ${(600000).toLocaleString()} bytes`),
    );
    // An empty or tiny file shows only its bytes.
    expect(humanValue(formatFileSize(0, false))).toBe(humanValue("0 bytes"));
    expect(humanValue(formatFileSize(999, true))).toBe(humanValue("999 bytes"));
  });
});

describe("clinicsOf (#88)", () => {
  it("lists each clinic once, by id, with the name of the link that checked its documents", () => {
    expect(
      clinicsOf([
        { clinicId: "b", clinicName: "FAKE Lakeside Clinic" },
        { clinicId: "a", clinicName: "FAKE Riverside Clinic" },
        { clinicId: "b", clinicName: "FAKE Lakeside Clinic" },
        {},
        { clinicId: "c" },
        { clinicName: "FAKE Nameless Id" },
      ]),
    ).toEqual([
      { id: "b", label: "FAKE Lakeside Clinic" },
      { id: "a", label: "FAKE Riverside Clinic" },
    ]);
    expect(clinicsOf([])).toEqual([]);
  });

  it("numbers clinics that share a name, in id order, and keeps the others plain", () => {
    expect(
      clinicsOf([
        { clinicId: "z", clinicName: "FAKE Same" },
        { clinicId: "m", clinicName: "FAKE Same" },
        { clinicId: "k", clinicName: "FAKE Other" },
      ]),
    ).toEqual([
      { id: "k", label: "FAKE Other" },
      { id: "m", label: "FAKE Same (1)" },
      { id: "z", label: "FAKE Same (2)" },
    ]);
  });
});
