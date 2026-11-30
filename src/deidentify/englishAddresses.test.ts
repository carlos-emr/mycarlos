import { describe, expect, it } from "vitest";
import { deidentify } from "./deidentify";

// Synthetic streets and codes only. Canadian and US addresses in the ways English notes write
// them. The native re-check has no address or postal-code check, so the page remover is the only
// net for these.
const run = (text: string) => deidentify(text, { knownNames: [] }).toSend;

describe("street addresses the street rule did not read", () => {
  it.each([
    ["55 Cedar Grove", "Cedar"],
    ["99 Fable Quay", "Fable"],
    ["Resides at 99 Fable Quay, Unit 12", "Fable"],
    ["12 Pine Heights", "Pine"],
    ["31 Rosewood Gardens", "Rosewood"],
    ["9 Harbour Quay.", "Harbour"],
    ["5 The Esplanade", "Esplanade"],
    ["123-B Main St", "Main"],
    ["1234 5th Avenue", "5th"],
    ["100 2nd Street SW", "2nd"],
    ["45 1st Ave NE, Calgary", "1st"],
    ["220 Maple Street NW", "Maple"],
    ["Moved to 77 Birch Lane last month.", "Birch"],
    ["Lives at 18 Lakeview Trail with her son.", "Lakeview"],
    ["She resides on 5 Willow Row.", "Willow"],
    ["Address 99 Fable Quay", "Fable"],
    ["address 99 Fable Quay", "Fable"],
    ["Current address 40 Fable Quay, Town", "Fable"],
    ["RR 2, Site 4, Box 12", "RR 2"],
    ["Rural Route 3", "Route 3"],
    ["Rural Route 3, Site 4", "Route 3"],
    ["R.R. 2", "R.R. 2"],
    ["RR 2, Smalltown, ON", "RR 2"],
    ["88 Regional Road 15", "Regional Road 15"],
    ["General Delivery, Smalltown", "General Delivery"],
    ["General Delivery, Smalltown", "Smalltown"],
    ["General Delivery, Smalltown, ON", "Smalltown"],
    ["Rural Route 3, Smalltown", "Smalltown"],
    ["RR 2, Box 12", "RR 2"],
    ["RR 2, Box 12", "Box 12"],
    ["R.R. 2, Smalltown, ON", "Smalltown"],
    ["Lot 5 Concession 3", "Concession 3"],
    ["12345 Highway 7", "Highway 7"],
    ["4450 Concession Road 7", "Concession Road 7"],
  ])("%s", (text, secret) => {
    const sent = run(text);
    expect(sent).not.toContain(secret);
    expect(sent).toMatch(/\[(?:ADDRESS|POSTAL CODE) \d+\]/);
  });

  it.each([
    "Moved to 5 North ward.",
    "Lives in 4 West wing.",
    "Address 2 issues at the next visit.",
    "Please address 3 items today.",
    "Address the cough first.",
    "RR 18, HR 92, SpO2 92%.",
    "RR 2 and HR 80.",
    "RR 18",
    "rr 20, HR 80.",
    "RR 16, S1 S2 normal, no murmurs.",
    "RR 16, S1 normal.",
    "RR 16, Stable overnight.",
    "Moved to 5 ICU/3 Medicine.",
    "Address 3 Medications listed above.",
    "Address 2 Problems at the next visit.",
    "12 regional 3 nodes.",
    "General delivery of care was reviewed.",
    "Take 30 Min Walk daily.",
    "Give 5 IV 2000 mL.",
    "Dose 10-300 mg daily.",
    "BP 120/80, HR 92.",
    "Seen at 07:40, room 412, bed 3.",
    "Stage 3 II 2020.",
    "Lab 2 green top tubes.",
    "Highway 7 was closed.",
    "Concession Road 7 is far.",
    "Lot 12345 expires 2027.",
    "Ward 5 North, bed 12.",
    "The rural route was long.",
  ])("leaves %s alone", (text) => {
    expect(run(text)).toBe(text);
  });
});

describe("postal and ZIP codes the code rules did not read", () => {
  it.each([
    ["Toronto ON  M5V  2T6", "2T6"],
    ["Toronto ON M5V   2T6", "2T6"],
    ["ZIP 90210", "90210"],
    ["Zip: 90210", "90210"],
    ["Zip code 02115", "02115"],
    ["ZIP Code: 02115-1234", "02115"],
    ["Postal code: 02115", "02115"],
    ["Postcode 90210", "90210"],
  ])("%s", (text, secret) => {
    const sent = run(text);
    expect(sent).not.toContain(secret);
    expect(sent).toMatch(/\[POSTAL CODE \d+\]/);
  });

  it.each([
    "ZIP codes were reviewed.",
    "Postal code was missing.",
    "Weight 90210 g.",
    "Order 90210 shipped.",
    "Lot 02115 expires 2027.",
    "Give 5 IV 2000 mL.",
    "Platelets 250-450.",
  ])("leaves %s alone", (text) => {
    expect(run(text)).toBe(text);
  });
});
