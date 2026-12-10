import { describe, expect, it } from "vitest";
import { deidentify } from "./deidentify";

// Synthetic names only. Han text has no spaces between words, so a known doctor or clinic
// stands right against other Han characters and must still be found there.
const send = (
  text: string,
  known: { knownDoctors?: string[]; knownClinics?: string[] },
) => deidentify(text, { knownNames: [], ...known }).toSend;

describe("a known doctor or clinic inside Han text", () => {
  it.each([
    ["请欧阳明澈医生复诊。", { knownDoctors: ["欧阳明澈"] }, "欧阳明澈"],
    ["欧阳明澈医生说病情稳定。", { knownDoctors: ["欧阳明澈"] }, "欧阳明澈"],
    [
      "今天在安和康复诊所复诊。",
      { knownClinics: ["安和康复诊所"] },
      "安和康复诊所",
    ],
    ["请Blake Sample医生复诊。", { knownDoctors: ["Blake Sample"] }, "Sample"],
    [
      "转诊至Quillbay Clinic复查。",
      { knownClinics: ["Quillbay Clinic"] },
      "Quillbay",
    ],
  ])("removes it from %j", (text, known, detail) => {
    expect(send(text, known)).not.toContain(detail);
  });

  it.each([
    ["The bay clinicians met.", { knownClinics: ["Bay Clinic"] }],
    ["Samples were taken.", { knownDoctors: ["Sample"] }],
  ])("still needs a word boundary beside a Latin letter: %j", (text, known) => {
    expect(send(text, known)).toBe(text);
  });
});
