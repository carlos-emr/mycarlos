import { humanText, humanValue } from "../test/humanText";
import {
  cleanup,
  fireEvent,
  render,
  screen,
  within,
} from "@testing-library/react";
import { describe, expect, it, vi } from "vitest";
import type { HiddenFolder, VaultRecord } from "../vault";
import { HiddenDocuments } from "./HiddenDocuments";

const record = (
  id: string,
  hidden: VaultRecord["hidden"],
  extra: Partial<VaultRecord> = {},
): VaultRecord => ({
  id,
  profileId: "p1",
  folderIds: [],
  displayName: `FAKE ${id}.pdf`,
  sourceLabel: "Manual import — unverified",
  mediaType: "application/pdf",
  plaintextSize: 2048,
  importedAtMs: 1,
  available: true,
  hidden,
  ...extra,
});

function show(
  records: VaultRecord[],
  onRestore = vi.fn(),
  leftOutIds?: ReadonlySet<string>,
) {
  render(
    <HiddenDocuments
      leftOutIds={leftOutIds}
      records={records}
      folderNameById={new Map([["f1", "FAKE Letters"]])}
      busy={false}
      readOnly={false}
      notice=""
      onRestore={onRestore}
    />,
  );
  return onRestore;
}

describe("HiddenDocuments (#71)", () => {
  it("lists hidden documents, newest first, with where they were and their total size", () => {
    const onRestore = show([
      record("older", { atMs: Date.UTC(2026, 9, 1, 12), reason: "patient" }),
      record(
        "newer",
        { atMs: Date.UTC(2026, 9, 9, 12), reason: "patient" },
        { folderIds: ["f1"] },
      ),
    ]);
    expect(screen.getByText(humanText("2 documents · 4 KB"))).toBeVisible();
    expect(
      screen.getByText(humanText(/myCarlos never deletes a document/)),
    ).toBeVisible();
    const rows = screen.getAllByRole("article");
    expect(
      humanValue(rows.map((row) => row.getAttribute("aria-label"))),
    ).toEqual(["FAKE newer.pdf, hidden", "FAKE older.pdf, hidden"]);
    expect(within(rows[0]).getByText(humanText("FAKE Letters"))).toBeVisible();
    expect(within(rows[1]).getByText(humanText("My records"))).toBeVisible();
    fireEvent.click(
      screen.getByRole("button", { name: humanText("Restore FAKE older.pdf") }),
    );
    expect(onRestore).toHaveBeenCalledWith(
      expect.objectContaining({ id: "older" }),
    );
  });

  it("offers Restore for a damaged document only once its file is back", () => {
    show([
      record("lost", { atMs: 2, reason: "damaged" }, { available: false }),
      record("back", { atMs: 1, reason: "damaged" }),
    ]);
    const [lost, back] = screen.getAllByRole("article");
    expect(
      within(lost).getByText(humanText(/Damaged: file missing/)),
    ).toBeVisible();
    expect(within(lost).queryByRole("button")).not.toBeInTheDocument();
    expect(within(back).getByText(humanText(/Its file is back/))).toBeVisible();
    expect(
      within(back).getByRole("button", {
        name: humanText("Restore FAKE back.pdf"),
      }),
    ).toBeEnabled();
  });

  it("says a video whose file a backup left out was left out, not that it is damaged or missing", () => {
    show(
      [
        record("clip", { atMs: 2, reason: "damaged" }, { available: false }),
        record("lost", { atMs: 1, reason: "damaged" }, { available: false }),
      ],
      vi.fn(),
      new Set(["clip"]),
    );
    const [clip, lost] = screen.getAllByRole("article");
    expect(
      within(clip).getByText(humanText(/Video left out of the backup/)),
    ).toBeVisible();
    expect(within(clip).queryByText(humanText(/file missing/))).toBeNull();
    // Another document whose file is missing is still said to be.
    expect(
      within(lost).getByText(humanText(/Damaged: file missing/)),
    ).toBeVisible();
  });

  it("says when nothing is hidden", () => {
    show([]);
    expect(screen.getByText(humanText("Nothing is hidden"))).toBeVisible();
    expect(screen.getByText(humanText("0 documents · 0 B"))).toBeVisible();
  });
});

describe("HiddenDocuments with hidden folders (#574)", () => {
  const folder = (
    id: string,
    extra: Partial<HiddenFolder> = {},
  ): HiddenFolder => ({
    id,
    profileId: "p1",
    parentId: null,
    name: `FAKE ${id}`,
    hiddenAtMs: Date.UTC(2026, 9, 5, 12),
    documents: 3,
    subfolders: 0,
    ...extra,
  });
  function showFolders(
    folders: HiddenFolder[],
    records: VaultRecord[] = [],
    onRestoreFolder?: (id: string) => void,
  ) {
    render(
      <HiddenDocuments
        records={records}
        hiddenFolders={folders}
        folderLocation={(hidden) =>
          hidden.parentId === null ? "FAKE Person" : "FAKE Person / FAKE Parent"
        }
        onRestoreFolder={onRestoreFolder}
        folderNameById={new Map()}
        busy={false}
        readOnly={false}
        notice=""
        onRestore={vi.fn()}
      />,
    );
  }

  it("lists a hidden folder before the documents, with what it holds and where it was, and restores it by its own button", () => {
    const onRestoreFolder = vi.fn();
    showFolders(
      [folder("Results", { subfolders: 2 })],
      [record("letter", { atMs: Date.UTC(2026, 9, 9, 12), reason: "patient" })],
      onRestoreFolder,
    );
    const rows = screen.getAllByRole("article");
    expect(
      humanValue(rows.map((row) => row.getAttribute("aria-label"))),
    ).toEqual(["FAKE Results folder", "FAKE letter.pdf, hidden"]);
    expect(
      within(rows[0]).getByText(humanText("3 documents · 2 folders")),
    ).toBeVisible();
    expect(within(rows[0]).getByText(humanText("FAKE Person"))).toBeVisible();
    fireEvent.click(
      screen.getByRole("button", {
        name: humanText("Restore FAKE Results in FAKE Person"),
      }),
    );
    expect(onRestoreFolder).toHaveBeenCalledExactlyOnceWith("Results");
  });

  it("says where a folder inside another folder was, and tells two folders of one name apart by it", () => {
    showFolders(
      [
        folder("Same", { name: "FAKE Same" }),
        folder("Inner", { name: "FAKE Same", parentId: "parent" }),
      ],
      [],
      vi.fn(),
    );
    expect(
      screen.getByRole("button", {
        name: humanText("Restore FAKE Same in FAKE Person"),
      }),
    ).toBeVisible();
    expect(
      screen.getByRole("button", {
        name: humanText("Restore FAKE Same in FAKE Person / FAKE Parent"),
      }),
    ).toBeVisible();
  });

  it("does not say that nothing is hidden while a folder is", () => {
    showFolders([folder("Results")], [], vi.fn());
    expect(screen.queryByText(humanText("Nothing is hidden"))).toBeNull();
  });

  it("offers no Restore where the vault cannot restore a folder, and lists nothing extra for none", () => {
    showFolders([folder("Results")]);
    expect(screen.queryByRole("button", { name: /^Restore/ })).toBeNull();
    cleanup();
    showFolders([]);
    expect(screen.getByText(humanText("Nothing is hidden"))).toBeVisible();
  });
});
