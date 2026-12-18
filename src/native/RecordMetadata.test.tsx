import { render, within } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it } from "vitest";
import { setLocaleOverride, translate } from "../i18n";
import { visibleText } from "../test/humanText";
import type { VaultRecord } from "../vault";
import { MANUAL_IMPORT_LABEL } from "./RecordSource";
import { RecordMetadata } from "./RecordMetadata";

// The Details facts of a document: which rows appear, and when. FAKE data only.
const en = (
  key: Parameters<typeof translate>[1],
  params?: Parameters<typeof translate>[2],
) => visibleText(translate("en", key, params));

const record = (extra: Partial<VaultRecord> = {}): VaultRecord => ({
  id: "record-1",
  profileId: "profile-1",
  folderIds: [],
  displayName: "FAKE letter.pdf",
  sourceLabel: MANUAL_IMPORT_LABEL,
  mediaType: "application/pdf",
  plaintextSize: 2048,
  importedAtMs: Date.UTC(2026, 11, 1, 15),
  available: true,
  ...extra,
});

/** Each row's term and its value, in order, with Fluent's isolation marks taken out. */
function rows(view: ReturnType<typeof render>) {
  const list = view.container.querySelector("dl")!;
  return [...list.children].map((row) => [
    visibleText(within(row as HTMLElement).getByRole("term").textContent!),
    visibleText(
      within(row as HTMLElement).getByRole("definition").textContent!,
    ),
  ]);
}
const terms = (view: ReturnType<typeof render>) =>
  rows(view).map(([term]) => term);

describe("RecordMetadata", () => {
  beforeEach(() => setLocaleOverride("en"));
  afterEach(() => setLocaleOverride(null));

  it("shows kind, source, added and size for a manual import, and nothing it does not have", () => {
    const view = render(<RecordMetadata record={record()} />);
    expect(terms(view)).toEqual([
      en("interface.RecordDetails.kind"),
      en("library.column.source"),
      en("library.column.added"),
      en("interface.RecordDetails.file"),
    ]);
    expect(rows(view)[3][1]).toBe("2 KB");
  });

  it("names the folder only when it is given one", () => {
    const view = render(
      <RecordMetadata record={record()} placeLabel="FAKE Letters / 2026" />,
    );
    expect(rows(view).at(-1)).toEqual([
      en("interface.RecordDetails.folder"),
      "FAKE Letters / 2026",
    ]);
  });

  it("shows the clinic's patient words only where filing asks for them", () => {
    const delivered = record({
      clinicPatient: { name: "FAKE Avery Example", birthDate: "1980-02-03" },
    });
    const plain = render(<RecordMetadata record={delivered} />);
    expect(terms(plain)).not.toContain(en("fileUnder.fromClinic"));
    expect(plain.container.textContent).not.toContain("FAKE Avery Example");
    plain.unmount();

    const filing = render(
      <RecordMetadata record={delivered} showClinicPatient />,
    );
    expect(
      rows(filing).find(([term]) => term === en("fileUnder.fromClinic"))?.[1],
    ).toBe(
      en("fileUnder.words", {
        name: "FAKE Avery Example",
        date: "1980-02-03",
      }),
    );
  });

  it("asks for the clinic's patient words and shows no row when the document has none", () => {
    const view = render(<RecordMetadata record={record()} showClinicPatient />);
    expect(terms(view)).not.toContain(en("fileUnder.fromClinic"));
  });

  it("says a clinic's service date, that it was not recorded, or nothing for a document with none", () => {
    const dated = render(
      <RecordMetadata record={record({ clinicServiceDate: "2026-10-01" })} />,
    );
    expect(
      rows(dated).find(([term]) => term === en("portal.serviceDateLabel")),
    ).toEqual([en("portal.serviceDateLabel"), "2026-10-01"]);
    dated.unmount();

    // A clinic's document that came with no date says so, not a blank.
    const undated = render(
      <RecordMetadata record={record({ clinicServiceDate: "" })} />,
    );
    expect(
      rows(undated).find(([term]) => term === en("portal.serviceDateLabel")),
    ).toEqual([en("portal.serviceDateLabel"), en("portal.dateNotRecorded")]);
    undated.unmount();

    // A document the patient added has no service date row at all.
    const manual = render(<RecordMetadata record={record()} />);
    expect(terms(manual)).not.toContain(en("portal.serviceDateLabel"));
  });

  it("keeps the caller's class beside its own, with no stray space", () => {
    const view = render(<RecordMetadata record={record()} className="FAKE" />);
    expect(view.container.querySelector("dl")!.className).toBe(
      "record-metadata FAKE",
    );
    view.unmount();
    const bare = render(<RecordMetadata record={record()} />);
    expect(bare.container.querySelector("dl")!.className).toBe(
      "record-metadata",
    );
  });
});
