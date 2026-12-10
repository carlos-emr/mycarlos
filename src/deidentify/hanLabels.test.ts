import { describe, expect, it } from "vitest";
import { deidentify } from "./deidentify";

// Synthetic names and numbers only (the resident ID check characters are computed, the people are
// made up). Chinese field labels and the 18-character resident identity number.
const send = (text: string) => deidentify(text, { knownNames: [] }).toSend;

describe("a Han name after a Chinese field label", () => {
  it.each([
    ["姓名：张伟", "张伟"],
    ["患者姓名: 陈大文，男", "陈大文"],
    ["紧急联系人：李娜（女儿）", "李娜"],
    ["主治医生：王芳\n诊断：高血压", "王芳"],
    ["聯絡人：黃志明。", "黃志明"],
    ["签名：欧阳明澈", "欧阳明澈"],
    // A bare role, when what follows says the words are a person: a sex and an age, a relation
    // in brackets, or nothing more on the line.
    ["患者：陈大文，男，45岁。", "陈大文"],
    ["家属：李娜（女儿）", "李娜"],
    ["医生：王芳", "王芳"],
    ["医生：王芳\n诊断：高血压", "王芳"],
  ])("removes the name in %j", (text, name) => {
    expect(send(text)).not.toContain(name);
  });

  it.each([
    // Not a name: no known surname starts it, or it is a care topic.
    "诊断：高血压",
    "医生：请复诊",
    "患者：无不适",
    // A bare role heads what that person has or said; a word there that starts with a common
    // surname is a symptom, a diagnosis, a herb or a plain word, not a name.
    "患者：高热，咳嗽三天。",
    "患者：白斑，待查。",
    "患者：石淋，疼痛。",
    "病人：黄芪，每日一次。",
    "患者：陈皮，甘草。",
    "患者：何首乌，停用。",
    "患者：程序，已说明。",
    "医生：周一复诊。",
    "医师：方案调整。",
    "家属：同意。",
    "患者：高热（38度），咳嗽。",
    "患者：高热，女性多见。",
    // A one-line answer after a patient's role: a diagnosis or a herb as often as a name.
    "患者：石淋",
    "患者：高热\n咳嗽三天。",
    "患者：黄芪\n",
    "医生：建议复查",
  ])("keeps %j", (text) => {
    expect(send(text)).toBe(text);
  });
});

describe("a Chinese resident identity number", () => {
  it.each([
    ["身份证号：11010519491231002X", "11010519491231002X"],
    ["身份证号11010519491231002x。", "11010519491231002x"],
    ["ID 440306193208151239, seen today.", "440306193208151239"],
    ["证件号码 510107192802290046", "510107192802290046"],
  ])("removes it from %j", (text, number) => {
    expect(send(text)).not.toContain(number);
  });

  it.each([
    // The check character is wrong.
    "身份证号：110105194912310021",
    // Part of a longer run of digits.
    "批号 9440306193208151239",
  ])("keeps a number that is not one: %j", (text) => {
    expect(send(text)).toBe(text);
  });
});
