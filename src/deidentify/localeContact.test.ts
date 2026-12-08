import { describe, expect, it } from "vitest";
import { deidentify } from "./deidentify";

// Telephone numbers, addresses and postal codes written the way es, pt, pl, zh-CN and
// zh-TW records write them. Synthetic text only: every number and street here is made up.
// Each line states what must be gone from what is sent; the page remover is the only
// check for these (the native re-check has no phone or address check).
const run = (text: string) => deidentify(text, { knownNames: [] }).toSend;

describe("telephone numbers in the forms of zh-CN, zh-TW, es, pt and pl", () => {
  it.each([
    ["电话：138 0013 8000", "138 0013 8000"],
    ["电话：13800138000", "13800138000"],
    ["手机：138-0013-8000", "138-0013-8000"],
    ["联系电话：010-12345678", "12345678"],
    ["电话：021-6123-4567", "6123-4567"],
    ["手机号码：13912345678。", "13912345678"],
    ["患者手机 138 0013 8000，请联系。", "0013"],
    ["138 0013 8000", "0013"],
    ["138-0013-8000", "0013"],
    ["電話：02-2345-6789", "2345-6789"],
    ["聯絡電話：0912-345678", "345678"],
    ["電話號碼：0912345678", "0912345678"],
    ["傳真：(02) 2345-6789", "2345-6789"],
    ["Telefon komórkowy: 512345678", "512345678"],
    ["Telefone de contato: 11987654321", "87654321"],
    ["Telefon kontaktowy: 22 123 45 67", "123 45 67"],
    ["Nr telefonu: 512345678", "512345678"],
    ["Numer telefonu 512 345 678", "512"],
    ["Tel. kontaktowy: (22) 123-45-67", "123-45-67"],
    ["Teléfono móvil: 612 34 56 78", "34 56 78"],
    ["Teléfono de contacto: 912345678", "912345678"],
    ["Contacto 91 234 56 78", "234 56 78"],
    ["Contacto 612 34 56 78", "34 56 78"],
    ["Fone: 21 2345 6789", "2345 6789"],
    ["WhatsApp: 11 91234 5678", "91234 5678"],
    ["Telefone residencial: 21 2345-6789", "2345-6789"],
    ["Celular: 11912345678", "11912345678"],
  ])("%s", (text, secret) => {
    const sent = run(text);
    expect(sent).not.toBe(text);
    expect(sent).not.toContain(secret);
    // Nine digits in threes are also read as a national number; either way it is gone.
    expect(sent).toMatch(/\[(?:PHONE|SIN) \d+\]/);
    // The whole number is gone, not a part of it.
    expect(sent.replace(/\[[^\]]*\]/g, "")).not.toMatch(/\d{3}/);
  });

  it.each([
    "Dosis 1000-500 mg cada 8 h.",
    "血压 138/80，心率 72。",
    "检查编号 13800138000 号样本",
    "Hemoglobina 13,8 g/dL; leucócitos 8000.",
    "Stężenie 22 123 mg/l.",
    "Lote 12 345 67 89 mg",
    "Zakres 10 200 30 40 jednostek",
  ])("leaves %s alone", (text) => {
    expect(run(text)).toBe(text);
  });
});

describe("addresses and postal codes in the forms of zh-CN, zh-TW, es, pt and pl", () => {
  it.each([
    ["地址：北京市朝阳区测试路12号", "测试路"],
    ["住址：上海市浦东新区测试大道88号3楼302室", "测试大道"],
    ["通讯地址：广东省深圳市南山区测试街5号", "测试街"],
    ["患者住在北京市朝阳区测试路12号，独居。", "测试路"],
    ["地址：台北市中正區測試路12號3樓", "測試路"],
    ["戶籍地址：新北市板橋區測試街一段5巷3弄2號", "測試街"],
    ["居住於高雄市前鎮區測試路二段100號。", "測試路"],
    ["邮政编码：200120", "200120"],
    ["邮编 100020", "100020"],
    ["郵遞區號：10051", "10051"],
    ["郵遞區號 100", "100"],
    ["Morada: Rua de Teste 12, 1000-001 Lisboa", "Rua de Teste"],
    ["Mora na Rua de Teste 12, 1000-001 Lisboa.", "1000-001"],
    ["Residência: Av. de Teste 5, 4000-100 Porto", "4000-100"],
    ["CEP: 01310100", "01310100"],
    ["CEP 01310-100", "01310-100"],
    ["Código postal: 28001", "28001"],
    ["Calle Falsa 12, 28001 Madrid", "28001"],
    ["Hospital Teste\n28001 Madrid\n", "Madrid"],
    ["15001 A Coruña,", "Coruña"],
    ["00-950 WARSZAWA", "WARSZAWA"],
    ["Rua de Teste 12, 4000-100 PORTO", "PORTO"],
    ["地址：北京市朝阳区测试路12号 邮编 100020", "100020"],
    ["地址：北京市朝阳区测试路12号 邮编 100020", "测试路"],
    ["Cód. postal 08001", "08001"],
    ["al. Testowa 7 m. 3, 31-001 Kraków", "31-001"],
    ["ul. Polna 3, 00-950 Warszawa", "00-950"],
    ["Kod pocztowy: 31-001", "31-001"],
    ["Adres zamieszkania: ul. Polna 3, 00-950 Warszawa", "Polna"],
    ["Zamieszkała: Testowo 14, 62-020 Swarzędz", "62-020"],
    // A street and its house number with no postal code or town beside it.
    ["Vive en la Calle Falsa 12.", "Falsa"],
    ["Av. de Teste 5, 3º B", "Teste"],
    ["Paseo del Prado 8", "Prado"],
    ["Mora na rua Teste 7.", "Teste"],
  ])("%s", (text, secret) => {
    const sent = run(text);
    expect(sent).not.toBe(text);
    expect(sent).not.toContain(secret);
    expect(sent).toMatch(/\[(?:ADDRESS|POSTAL CODE)(?: \d+)?\]/);
    // The whole value is gone, not only the part the case names: no digit, and no place word of a
    // Chinese address, is left once the placeholders are taken out.
    // The field label that stays ("郵遞區號" has 區 in it) is not a place word of the address.
    expect(
      sent
        .replace(/\[[^\]]*\]/g, "")
        .replace(
          /邮政编码|邮政编号|邮编|郵遞區號|郵遞區碼|郵政編碼|郵政編號|郵區號碼|郵編/g,
          "",
        ),
    ).not.toMatch(/\d|[区區市路街号號巷弄]/);
  });

  it.each([
    "Dose 1000-500 mg daily.",
    "Dosis 1000-500 Mg cada 8 h.",
    "Rango 10-300 mg/dl.",
    "Zakres 10-300 mg/dl i 20-500 Hz.",
    "该药每日12号线路外用。",
    "患者乘地铁12号线上班。",
    "Código 28001 de la muestra.",
    "10000 Pacientes fueron vistos.",
    "Dosis 1000-500 MCG diaria.",
    "Dosis 1000-500 KGS diaria.",
    "Wartość 10-300 MG.",
    "Kod próbki 31-001 zarejestrowano.",
    "A Rua de Teste fica perto do hospital.",
    "Calle Falsa sin número.",
  ])("leaves %s alone", (text) => {
    expect(run(text)).toBe(text);
  });
});

describe("ages of 90 and over in the forms of pl, zh-CN and zh-TW", () => {
  it.each([
    "104-letnia pacjentka",
    "Pacjent 94-letni z cukrzycą.",
    "Pacjentka 94 letnia.",
    "Pacjenta 97-letniego przyjęto.",
    "患者104岁，女性。",
    "患者94岁女性",
    "病患104歲",
    "年龄：94",
    "年龄：九十四",
    "年齡：一百零四",
    "年齡：101",
    "一百零四岁",
    "患者九十四岁。",
    "九十岁老人",
    "病患一百歲",
    "一百一十岁",
  ])("%s", (text) => {
    const sent = run(text);
    expect(sent).toMatch(/\[AGE \d+/);
    expect(sent).not.toMatch(/104|94|97|101|一百|九十/);
  });

  it.each([
    "患者64岁，女性。",
    "Pacjent 64-letni z cukrzycą.",
    "年龄：64",
    "病患八十九歲",
    "病程九十天",
    "九十分钟",
    "Pacjentka 85 letnia.",
  ])("leaves %s alone", (text) => {
    expect(run(text)).toBe(text);
  });
});

describe("an address field with a telephone number or postal code written inside it", () => {
  it.each([
    [
      "Endereço: Bairro de Teste, Bloco B, CEP 01310100",
      /Bairro|Bloco|01310100/,
    ],
    ["Dirección: Barrio Teste s/n, Código postal: 28001", /Barrio|s\/n|28001/],
    ["Adres: Osiedle Testowe, kod pocztowy 31-001", /Osiedle|Testowe|31-001/],
    ["Endereço: Sítio Teste, Contato: 11 91234 5678", /Sítio|91234|5678/],
    ["地址：北京市朝阳区测试小区，邮编 100020", /北京|测试小区|100020/],
  ])("removes all of %s", (text, secret) => {
    const sent = run(text);
    expect(sent).toMatch(/\[ADDRESS \d+\]/);
    expect(sent).not.toMatch(secret);
  });

  it("keeps the next line of the document", () => {
    const sent = run(
      "Adres: Osiedle Testowe, kod pocztowy 31-001\nRozpoznanie: cukrzyca.",
    );
    expect(sent).toContain("Rozpoznanie: cukrzyca.");
  });

  it.each([
    ["C/ Mayor 5", /Mayor/],
    ["Vive en C/Mayor 5.", /Mayor/],
    ["28001 Madrid.", /28001|Madrid/],
  ])("reads the address in %s", (text, secret) => {
    expect(run(text)).not.toMatch(secret);
  });
});
