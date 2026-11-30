import { describe, expect, it } from "vitest";
import { deidentify } from "./deidentify";

// Synthetic numbers only. Health-card and record-number labels the English notes of other
// provinces and hospitals use. The native re-check has no health-card or record-number check,
// so the page remover is the only net for these.
const run = (text: string) => deidentify(text, { knownNames: [] }).toSend;

describe("health-card numbers after the labels of other provinces", () => {
  it.each([
    ["ULI 1234-56789", "56789"],
    ["ULI: 1234 56789", "56789"],
    ["AHCIP: 1234-56789", "56789"],
    ["Alberta Health Care 12345-6789", "6789"],
    ["Alberta health care number 123456789", "456789"],
    ["Alberta Health Care Number: 123456789", "456789"],
    ["Medicare number 123456789", "456789"],
    ["Medicare no. 123456789", "456789"],
    ["MCP 1234 567 890", "567 890"],
    ["NL MCP 123456789012", "456789"],
    ["MSI 1234567890", "567890"],
    ["Yukon health 123456789", "456789"],
    ["Nunavut health card 123456789", "456789"],
    ["Manitoba Health 123456789", "456789"],
    ["Nova Scotia health card number: 1234 567 890", "567 890"],
    ["IFH 123456789", "456789"],
    ["UHIP 123456789", "456789"],
    ["PHIN 123456789", "456789"],
    ["BC Services Card 9123456789", "3456789"],
    ["BCSC: 9123 456 789", "456 789"],
    ["BC Care Card 9123456789", "3456789"],
    ["OHIP 1234.567.890", "567.890"],
    ["Health card 1234.567.890", "567.890"],
    ["MEDICARE NUMBER: 123456789", "123456789"],
    ["PRINCE EDWARD ISLAND HEALTH CARD 12345678", "12345678"],
    ["Prince Edward Island Health Card 12345678", "12345678"],
    ["Northwest Territories health number 12345678", "12345678"],
    ["British Columbia Health 9123456789", "9123456789"],
    ["Newfoundland and Labrador Health Card 123456789012", "123456789012"],
    ["NS health card number 1234 567 890", "1234"],
  ])("%s", (text, secret) => {
    const sent = run(text);
    expect(sent).not.toContain(secret);
    expect(sent).toMatch(/\[(?:HEALTH CARD|SIN|PHONE) \d+\]/);
    // The whole number is gone, not its tail: nothing of it is left once the placeholders go.
    expect(sent.replace(/\[[^\]]*\]/g, "")).not.toMatch(/\d/);
  });

  it.each([
    "MSI-H tumour, MCP joints 2 and 3.",
    "MCP 2 and 3 swollen.",
    "Medicare card was lost.",
    "Medicare 2 years ago.",
    "Alberta Health Care 2024 budget.",
    "ULI test negative.",
    "Dose 1234-567 mg daily.",
    "Ontario Health 2023-2024 annual report.",
    "Quebec Health 2020 2021 summary.",
    "Alberta Health 2022 2023 plan.",
    "British Columbia Health 2019-2021 review.",
    "NS Health 2020-2021 budget.",
    "Give 5 IV 2000 mL.",
    "BP 120/80, HR 92.",
  ])("leaves %s alone", (text) => {
    expect(run(text)).toBe(text);
  });
});

describe("record numbers after the labels hospitals use", () => {
  it.each([
    ["MR# 123456", "123456"],
    ["MR no. 123456", "123456"],
    ["MR number: 123456", "123456"],
    ["Med rec # 123456", "123456"],
    ["Medical rec no. 123456", "123456"],
    ["MRN is 1234567", "1234567"],
    ["MRN was 1234567", "1234567"],
    ["PID 123456", "123456"],
    ["UR number 123456", "123456"],
    ["Acct# 123456", "123456"],
    ["Chart# 123456", "123456"],
    ["FIN 1234567", "1234567"],
    ["FIN# 1234567", "1234567"],
    ["Encounter ID: 1234567", "1234567"],
    ["CSN 123456789", "123456789"],
    ["EMPI 123456789", "123456789"],
    ["NHN 123456789", "123456789"],
    ["Hosp # 123456", "123456"],
    ["Hosp. no. 123456", "123456"],
    ["Hospital ID: H123456", "123456"],
    ["Chart nr 123456", "123456"],
    ["Patient identifier 123456", "123456"],
    ["Episode no 12345", "12345"],
    ["Admission no. 12345", "12345"],
    ["Admission # 12345", "12345"],
    ["Registration number 12345", "12345"],
    ["Reg # 12345", "12345"],
    ["Req # 123456", "123456"],
    ["Referral # 123456", "123456"],
    ["Referral ID: R12345", "12345"],
    ["Demographic no. 12345", "12345"],
    ["Demo no 12345", "12345"],
    ["FIN 1234567 moved to the ICU.", "1234567"],
    ["MR# 123456 missing from the chart.", "123456"],
    ["PID 123456 mentioned twice.", "123456"],
    ["Hosp # 123456 listed.", "123456"],
    ["MRN is 123.456.78", "123.456.78"],
    ["Encounter ID: 12/34/5678", "12/34/5678"],
    ["MR# 1234 5678", "5678"],
    // A number that starts like a year, then a group of digits, is a record number.
    ["PID 2019 456789", "456789"],
    ["MR# 2020 2021 123456", "123456"],
    ["PID 2018 2019 2020 123456", "123456"],
    ["PID 2017 2018 2019 2020 123456", "123456"],
    ["PID 2019 123456789", "123456789"],
    ["MR# 2020 2021 1234567890123", "1234567890123"],
    [`PID ${"2015 ".repeat(5)}123456`, "123456"],
    [`MR# ${"2010 ".repeat(8)}9876543`, "9876543"],
    ["MR# 2020 123456", "123456"],
    ["FIN 1999 1234567", "1234567"],
    ["Encounter ID: 2021 0099887", "0099887"],
    ["Admission no. 2018 55661", "55661"],
  ])("%s", (text, secret) => {
    const sent = run(text);
    expect(sent).not.toContain(secret);
    expect(sent).toMatch(/\[(?:RECORD NUMBER|HEALTH CARD|SIN|PHONE) \d+\]/);
    // The whole number is gone, not its tail.
    expect(sent.replace(/\[[^\]]*\]/g, "")).not.toMatch(/\d/);
  });

  // A referral id (or any id this list names) joins back to the patient's record, so it is
  // removed whatever its shape, as an identifier is.
  it.each(["Referral ID 2024-ABC", "Referral # R-2024-0113"])(
    "%s: a referral id is identifying, so it is removed",
    (text) => {
      expect(run(text)).toMatch(/\[RECORD NUMBER \d+\]/);
    },
  );

  it.each([
    "PID 2020 2021 cases.",
    "PID 2020 2021 3 cases.",
    "MR# 2019 2020 2021 12 audits.",
    "Medical rec 2020 2021 review.",
    "MR# 2019 and 2020 audits.",
    "Admission no. 2022 2023 trend.",
    "Referral # 2020 2021 totals.",
    "FIN 1234567 mg",
    "PID 123456 g",
    "Hosp # 123456 mL",
    "UR number 123456 mmol",
    "Req # 123456 %",
    "MR 3+ regurgitation.",
    "MR is mild, AR trivial.",
    "PID in the pelvis.",
    "PID 3 weeks ago.",
    "FIN 3 values.",
    "UR 2 stones.",
    "Episode 3 of 5.",
    "Admission 2 days ago.",
    "Admission no. 2 ward.",
    "Registration 4 weeks.",
    "Req 3 tests.",
    "Reg 5 mg.",
    "Referral 3 times.",
    "Demographic 3 groups.",
    "Hosp 5 days.",
    "Chart review 2024.",
    "Patient identifier checked twice.",
    "Lot 12345 expires 2027.",
    "Dose 10-300 mg, HR 92, BP 120/80.",
    "Weight 12345 g.",
    "Give 5 IV 2000 mL.",
  ])("leaves %s alone", (text) => {
    expect(run(text)).toBe(text);
  });

  // The groups after a label are matched one after another with no cap: a long run of year-like
  // groups must stay fast (it was a worry for an unbounded repeat).
  // Not a wall-clock limit (a slow runner would fail it): four times the groups must take about
  // four times as long (a quadratic match would take sixteen times), by the median of three
  // calls after a warm-up, with a generous hang guard.
  it("stays linear on a long run of year-like groups, and removes the number at its end", () => {
    const years = (count: number) => "2020 ".repeat(count);
    const median = (count: number) => {
      const times: number[] = [];
      for (let call = 0; call < 3; call += 1) {
        const started = performance.now();
        run(`PID ${years(count)}123456`);
        times.push(performance.now() - started);
      }
      return times.sort((left, right) => left - right)[1];
    };
    run(`PID ${years(2000)}123456`); // warm-up
    const small = median(10000);
    const large = median(40000);
    expect(run(`PID ${years(20000)}cases.`)).toBe(`PID ${years(20000)}cases.`);
    expect(run(`PID ${years(20000)}123456`)).toMatch(
      /^PID \[RECORD NUMBER \d+\]$/,
    );
    expect(large).toBeLessThan(small * 8);
    expect(small + large).toBeLessThan(15000);
  }, 60000);
});
