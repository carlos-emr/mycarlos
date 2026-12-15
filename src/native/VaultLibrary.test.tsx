import { computeAccessibleName } from "dom-accessibility-api";
import { humanText, humanValue, visibleText } from "../test/humanText";
import {
  addChoiceNow,
  headMenuItemNow,
  queryAddChoice,
  toolbarMenuItemNow,
} from "../test/menus";
import { LOCALES, resolveText, setLocaleOverride, translate } from "../i18n";
import {
  act,
  cleanup,
  fireEvent,
  render,
  screen,
  waitFor,
  within,
} from "@testing-library/react";
import type { ComponentProps } from "react";
import { ANNOUNCE_DELAY_MS } from "./announce";
import type { AddVideoApi } from "./AddVideo";
import { dayOf } from "./backupReminder";
import userEvent from "@testing-library/user-event";
import { page } from "vitest/browser";
import { afterEach, describe, expect, it, vi } from "vitest";
import type {
  PortalLinkSummary,
  VaultBridge,
  VaultRecord,
  VaultSnapshot,
} from "../vault";
import { VaultLibrary } from "./VaultLibrary";
import type { ModelStatus } from "../ai/types";
import { FAKE_MODEL, fakeDocumentText } from "../test/fakeLocalModel";

// Explain is switched off in the UI (src/ai/features.ts). These tests keep
// its code covered with the switch on; ReaderExplainOff.test.tsx checks the
// reader as patients see it now.
vi.mock("../ai/features", () => ({ AI_EXPLAIN_ENABLED: true }));

// One fake native runtime: stamp and clone when data is captured, before delivery.
let snapshotSequence = 1;
function captureSnapshot(snapshot: VaultSnapshot): VaultSnapshot {
  return {
    ...structuredClone(snapshot),
    capture: {
      epoch: "00000000-0000-4000-8000-000000000185",
      sequence: ++snapshotSequence,
    },
  };
}

const snapshot: VaultSnapshot = {
  capture: { epoch: "00000000-0000-4000-8000-000000000185", sequence: 1 },
  profiles: [{ id: "profile-1", displayName: "FAKE Avery", createdAtMs: 1 }],
  folders: [
    {
      id: "letters",
      profileId: "profile-1",
      parentId: null,
      name: "FAKE Letters",
      createdAtMs: Date.UTC(2026, 0, 15, 12),
    },
    {
      id: "letters-2025",
      profileId: "profile-1",
      parentId: "letters",
      name: "FAKE 2025 Letters",
      createdAtMs: Date.UTC(2026, 0, 15, 12),
    },
    {
      id: "letters-2025-june",
      profileId: "profile-1",
      parentId: "letters-2025",
      name: "FAKE June Letters",
      createdAtMs: Date.UTC(2026, 0, 15, 12),
    },
  ],
  records: [],
  recovery: null,
};

/** The Notifications bell: its name is "Notifications" or "Notifications, N waiting". */
const bellButton = (locale: Parameters<typeof translate>[0] = "en") =>
  screen.getByRole("button", {
    name: (name) =>
      visibleText(name).startsWith(
        visibleText(translate(locale, "notificationsPage.bell")),
      ),
  });
/** The bell's name as a reader hears it (Fluent's isolation marks around the number removed). */
const bellName = (locale: Parameters<typeof translate>[0] = "en") =>
  visibleText(computeAccessibleName(bellButton(locale)));
/** Opens the Notifications page, where the reminders and the New strip now live. */
const openNotifications = (locale: Parameters<typeof translate>[0] = "en") =>
  fireEvent.click(bellButton(locale));

function renderLibrary(
  shown: VaultSnapshot = snapshot,
  sharedNew = 0,
  bridgeExtras: Record<string, unknown> = {},
  computer = true,
  activity: { busy?: boolean; portalBusy?: boolean } = {},
  /** Further props of the library (the camera platform, adding a video). */
  extraProps: Partial<ComponentProps<typeof VaultLibrary>> = {},
) {
  const bridge = {
    platform: vi.fn().mockResolvedValue("windows"),
    updateFolder: vi.fn().mockResolvedValue(undefined),
    renameProfile: vi.fn().mockResolvedValue(undefined),
    assignFoldersBatch: vi.fn().mockResolvedValue(undefined),
    snapshot: vi.fn().mockImplementation(async () => captureSnapshot(shown)),
    history: vi.fn().mockResolvedValue({
      entries: [],
      laterEntries: [],
      complete: true,
      checkedUntilMs: null,
      checkedFromMs: null,
    }),
    isLockedPdf: vi.fn().mockResolvedValue(false),
    isPhoto: vi.fn().mockResolvedValue(false),
    aiModelStatus: vi.fn().mockResolvedValue({ state: "notInstalled" }),
    aiSummarize: vi
      .fn()
      .mockRejectedValue(new Error("FAKE: no model in this test")),
    aiExplain: vi
      .fn()
      .mockRejectedValue(new Error("FAKE: no model in this test")),
    aiCancel: vi.fn().mockResolvedValue(undefined),
    // The answers kept with a document (#212): none yet.
    aiResults: vi.fn().mockResolvedValue([]),
    readAiResult: vi
      .fn()
      .mockRejectedValue(new Error("FAKE: no kept answer in this test")),
    // Saved by the id the native side kept the answer under (#212).
    saveAiResult: vi.fn(async () => ({
      id: "FAKE-kept-1",
      tool: "summary",
      lang: "en",
      modelName: "FAKE test model",
      modelSha256: "test-only",
      createdAtMs: 1,
      size: 2,
    })),
    ...bridgeExtras,
  } as unknown as VaultBridge;
  const setNotice = vi.fn();
  const onLock = vi.fn().mockResolvedValue(undefined);
  const onAutoLockMinutes = vi.fn();
  const library = (
    current: VaultSnapshot,
    newInShared = sharedNew,
    currentNotice = "",
  ) => (
    <VaultLibrary
      bridge={bridge}
      snapshot={current}
      busy={activity.busy ?? false}
      portalBusy={activity.portalBusy ?? false}
      notice={currentNotice}
      setNotice={setNotice}
      run={async (operation) => operation()}
      refresh={async () => shown}
      onLock={onLock}
      autoLockMinutes={5}
      onAutoLockMinutes={onAutoLockMinutes}
      sharedNew={newInShared}
      computer={computer}
      {...extraProps}
    />
  );
  const view = render(library(shown));
  return {
    bridge,
    /** Files arrive in Shared with me while the library is open. */
    setSharedNew: (count: number) => view.rerender(library(shown, count)),
    setNotice,
    rerenderSnapshot: (next: VaultSnapshot, notice?: string) =>
      view.rerender(library(next, sharedNew, notice)),
    unmount: view.unmount,
  };
}

function dragFolder(from: Element, to: Element) {
  const dataTransfer = new DataTransfer();
  for (const [type, target] of [
    ["dragstart", from],
    ["dragover", to],
    ["drop", to],
  ] as const)
    fireEvent(
      target,
      new DragEvent(type, { bubbles: true, cancelable: true, dataTransfer }),
    );
}

it("closes the reader copy question if its document disappears from the snapshot", async () => {
  const document: VaultRecord = {
    id: "fake-copy-record",
    profileId: "profile-1",
    folderIds: [],
    displayName: "FAKE Copy.pdf",
    sourceLabel: "Manual import — unverified",
    mediaType: "application/pdf",
    plaintextSize: 1,
    importedAtMs: 1,
    available: true,
  };
  const { bridge, rerenderSnapshot } = renderLibrary(
    { ...snapshot, records: [document] },
    0,
    {
      viewPage: vi.fn().mockResolvedValue({
        pageCount: 1,
        width: 1,
        height: 1,
        image: "data:image/png;base64,AA==",
        text: "FAKE",
      }),
      cancelView: vi.fn().mockResolvedValue(undefined),
      pickExportDestination: vi.fn(),
    },
  );
  fireEvent.click(screen.getByRole("button", { name: "FAKE Copy.pdf" }));
  fireEvent.click(await screen.findByRole("button", { name: "Read" }));
  fireEvent.click(await screen.findByRole("button", { name: "Save a copy" }));
  expect(
    screen.getByRole("alertdialog", { name: "Save a readable copy?" }),
  ).toBeVisible();

  rerenderSnapshot({ ...snapshot, records: [] });

  await waitFor(() => expect(screen.queryByRole("alertdialog")).toBeNull());
  expect(screen.getByRole("heading", { name: "My records" })).toBeVisible();
  expect(bridge.pickExportDestination).not.toHaveBeenCalled();
});

describe("VaultLibrary folders", () => {
  it("sends a person's top-level name correction to that same profile, not the folder mutator", async () => {
    const { bridge } = renderLibrary();
    fireEvent.click(headMenuItemNow("Rename “FAKE Avery”"));
    expect(
      screen.getByRole("dialog", { name: "Rename person's folder" }),
    ).toBeVisible();
    expect(screen.getByLabelText("Folder name")).toHaveValue("FAKE Avery");
    fireEvent.change(screen.getByLabelText("Folder name"), {
      target: { value: "FAKE Corrected" },
    });
    fireEvent.click(screen.getByRole("button", { name: "Save name" }));
    await vi.waitFor(() =>
      expect(bridge.renameProfile).toHaveBeenCalledExactlyOnceWith(
        "profile-1",
        "FAKE Corrected",
      ),
    );
    expect(bridge.updateFolder).not.toHaveBeenCalled();
    await vi.waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
    expect(screen.getByRole("heading", { name: "My records" })).toBeVisible();
  });

  it("cancels a person's name correction without any native mutation", () => {
    const { bridge } = renderLibrary();
    fireEvent.click(headMenuItemNow("Rename “FAKE Avery”"));
    fireEvent.change(screen.getByLabelText("Folder name"), {
      target: { value: "FAKE Corrected" },
    });
    fireEvent.click(screen.getByRole("button", { name: "Cancel" }));
    expect(bridge.renameProfile).not.toHaveBeenCalled();
    expect(bridge.updateFolder).not.toHaveBeenCalled();
  });

  it.each(["FAKE 2025 Letters", "FAKE June Letters"])(
    "does not send a drop of a folder onto its subfolder %s to the vault",
    async (destination) => {
      const { bridge, setNotice } = renderLibrary();
      const sidebar = screen.getByRole("navigation", {
        name: humanText("Record library"),
      });
      dragFolder(
        within(sidebar).getByRole("button", {
          name: humanText(/^FAKE Letters/),
        }),
        within(sidebar).getByRole("button", {
          name: humanText(new RegExp(`^${destination}`)),
        }),
      );
      await vi.waitFor(() =>
        expect(
          humanValue(
            setNotice.mock.calls.map(([notice]) => resolveText(notice)),
          ),
        ).toContain("A folder cannot be moved into itself or its subfolders."),
      );
      expect(bridge.updateFolder).not.toHaveBeenCalled();
    },
  );

  it("still moves a subfolder up to its grandparent", async () => {
    const { bridge } = renderLibrary();
    const sidebar = screen.getByRole("navigation", {
      name: humanText("Record library"),
    });
    dragFolder(
      within(sidebar).getByRole("button", {
        name: humanText(/^FAKE June Letters/),
      }),
      within(sidebar).getByRole("button", { name: humanText(/^FAKE Letters/) }),
    );
    await vi.waitFor(() =>
      expect(bridge.updateFolder).toHaveBeenCalledWith(
        "letters-2025-june",
        "letters",
        "FAKE June Letters",
      ),
    );
  });

  it('moves the open folder by keyboard from its "…" menu: Move folder… opens the Help panel\'s controls with the folder chosen and the focus on the destination', async () => {
    // The keyboard way to move a folder (WCAG 2.5.7's alternative to dragging) used to sit in
    // an always-visible block; it is in the Help panel now, so the folder's own menu leads to it.
    const { bridge } = renderLibrary();
    // A person's own page, and Shared with me, have no folder to move: no item.
    fireEvent.click(
      screen.getByRole("button", { name: humanText(/^More for /) }),
    );
    expect(
      screen.queryByRole("menuitem", { name: humanText("Move folder…") }),
    ).toBeNull();
    fireEvent.keyDown(document.activeElement ?? document.body, {
      key: "Escape",
    });
    openFolder(/^FAKE June Letters/);
    const help = screen.getByRole("button", {
      name: humanText("Help: this screen"),
    });
    expect(help).toHaveAttribute("aria-expanded", "false");
    expect(help).not.toHaveAttribute("aria-controls");
    fireEvent.click(headMenuItemNow("Move folder…"));
    // The panel is open, the help button says so and points at it, the folder is chosen,
    // and the focus is on the next decision.
    expect(help).toHaveAttribute("aria-expanded", "true");
    const panel = screen.getByRole("region", {
      name: humanText("Help with this screen"),
    });
    expect(help.getAttribute("aria-controls")).toBe(panel.id);
    const folderSelect = within(panel).getByLabelText(humanText("Folder"));
    expect(folderSelect).toHaveValue("letters-2025-june");
    const destination = within(panel).getByLabelText(humanText("Destination"));
    await vi.waitFor(() => expect(destination).toHaveFocus());
    fireEvent.change(destination, { target: { value: "letters" } });
    fireEvent.click(within(panel).getByRole("button", { name: "Move folder" }));
    await vi.waitFor(() =>
      expect(bridge.updateFolder).toHaveBeenCalledExactlyOnceWith(
        "letters-2025-june",
        "letters",
        "FAKE June Letters",
      ),
    );
  });

  it("shows when a folder was added in the Date added column", () => {
    renderLibrary();
    const row = screen.getByRole("article", {
      name: humanText("FAKE Letters folder"),
    });
    expect(row).toHaveHumanTextContent(
      new Date(Date.UTC(2026, 0, 15, 12)).toLocaleDateString(),
    );
    expect(row).not.toHaveHumanTextContent(/\bFolder\b/);
  });

  it("omits the picture metadata notice from the library list", () => {
    renderLibrary();
    expect(
      screen.queryByText(
        humanText(/place, time and camera details are removed/i),
      ),
    ).not.toBeInTheDocument();
  });
});

const folder = (id: string, name: string, parentId: string | null) => ({
  id,
  profileId: "profile-1",
  parentId,
  name,
  createdAtMs: 1,
});
const record = (id: string, displayName: string, folderIds: string[]) => ({
  id,
  profileId: "profile-1",
  folderIds,
  displayName,
  sourceLabel: "Manual import — unverified",
  mediaType: "application/pdf",
  plaintextSize: 2048,
  importedAtMs: 1,
  available: true,
});

describe("clinic service dates", () => {
  it.each(["", "2024-02-29"])(
    "keeps service date %s in list, grid and details without using Date added",
    (serviceDate) => {
      const dateAdded = Date.UTC(2023, 10, 29, 14);
      const document = {
        ...record("clinic-record", "FAKE Clinic document.pdf", []),
        importedAtMs: dateAdded,
        verifiedClinicName: "FAKE Clinic",
        clinicServiceDate: serviceDate,
      };
      renderLibrary({ ...snapshot, records: [document] });
      const value = serviceDate === "" ? "Date not recorded" : serviceDate;
      expect(
        screen.getByText(humanText(`Service date: ${value}`)),
      ).toBeVisible();
      fireEvent.click(toolbarMenuItemNow("View", "Grid"));
      expect(
        screen.getByText(humanText(`Service date: ${value}`)),
      ).toBeVisible();
      expect(
        screen.getByText(
          `Date added: ${new Date(dateAdded).toLocaleDateString()}`,
        ),
      ).toBeVisible();
      fireEvent.click(screen.getByText(document.displayName));
      const serviceRow = screen.getByText("Service date", {
        exact: true,
      }).parentElement!;
      expect(
        within(serviceRow).getByText(value, { exact: true }),
      ).toBeVisible();
      expect(serviceRow).not.toHaveTextContent(
        new Date(dateAdded).toLocaleDateString(),
      );
    },
  );
  it("does not invent clinic date metadata for a manual import", () => {
    const document = record("manual-record", "FAKE Manual document.pdf", []);
    renderLibrary({ ...snapshot, records: [document] });
    expect(screen.queryByText(/^Service date:/)).not.toBeInTheDocument();
    fireEvent.click(screen.getByText(document.displayName));
    expect(
      screen.queryByText("Service date", { exact: true }),
    ).not.toBeInTheDocument();
  });
});
const filed: VaultSnapshot = {
  capture: { epoch: "00000000-0000-4000-8000-000000000185", sequence: 1 },
  profiles: snapshot.profiles,
  folders: [
    folder("lab", "FAKE Lab results", null),
    folder("lab-2026", "FAKE 2026", "lab"),
    folder("lab-2026-june", "FAKE June", "lab-2026"),
    folder("letters", "FAKE Letters", null),
    folder("letters-june", "FAKE June", "letters"),
  ],
  records: [
    record("top", "FAKE Blood pressure log.pdf", []),
    record("lab-1", "FAKE Blood test.pdf", ["lab"]),
    record("lab-deep", "FAKE Blood test.pdf", ["lab-2026-june"]),
    record("letters-1", "FAKE Blood test referral.pdf", ["letters"]),
    record("twice", "FAKE Blood count.pdf", ["lab-2026", "letters"]),
  ],
  recovery: null,
};

const search = (label: string, text: string) =>
  fireEvent.change(screen.getByRole("searchbox", { name: humanText(label) }), {
    target: { value: text },
  });
// Each document shown, with the folder path given for it.
const shownDocuments = () =>
  screen
    .queryAllByRole("article", { name: humanText(/ document$/) })
    .map((row) => [
      row.getAttribute("aria-label")?.replace(/ document$/, ""),
      within(row).queryByText(humanText(/^In /))?.textContent
        ? visibleText(
            within(row).getByText(humanText(/^In /)).textContent ?? "",
          )
        : null,
    ]);
const openFolder = (name: RegExp) =>
  fireEvent.click(
    within(
      screen.getByRole("navigation", { name: humanText("Record library") }),
    ).getByRole("button", { name: humanText(name) }),
  );

describe("search and filter by the clinic a document came from (#88)", () => {
  const withClinic = (
    id: string,
    name: string,
    clinicId: string | undefined,
    clinicName: string | undefined,
  ) => ({
    ...record(id, name, []),
    ...(clinicId ? { clinicId, clinicName } : {}),
  });
  const clinics: VaultSnapshot = {
    ...snapshot,
    folders: [],
    records: [
      withClinic(
        "a1",
        "FAKE Blood test.pdf",
        "clinic-a",
        "FAKE Riverside Clinic",
      ),
      withClinic("b1", "FAKE Referral.pdf", "clinic-b", "FAKE Lakeside Clinic"),
      withClinic("n1", "FAKE Scan.pdf", undefined, undefined),
      withClinic("a2", "FAKE Letter.pdf", "clinic-a", "FAKE Riverside Clinic"),
    ],
  };
  const names = () => humanValue(shownDocuments()).map(([name]) => name);
  const clinicSelect = () =>
    screen.getByRole("combobox", { name: humanText("Clinic") });

  it("finds a document by its clinic's name as well as its own name", () => {
    renderLibrary(clinics);
    search("Search everything in My records", "riverside");
    expect(names().sort()).toEqual(["FAKE Blood test.pdf", "FAKE Letter.pdf"]);
    // The document's own name still matches, and a clinic name matches in any case.
    search("Search everything in My records", "SCAN");
    expect(names()).toEqual(["FAKE Scan.pdf"]);
    search("Search everything in My records", "lakeside");
    expect(names()).toEqual(["FAKE Referral.pdf"]);
    search("Search everything in My records", "no such clinic");
    expect(names()).toEqual([]);
  });

  it("narrows the list to one clinic and goes back to all", () => {
    renderLibrary(clinics);
    const select = clinicSelect();
    expect(
      within(select)
        .getAllByRole("option")
        .map((option) => option.textContent),
    ).toEqual(["All clinics", "FAKE Lakeside Clinic", "FAKE Riverside Clinic"]);
    expect(names()).toHaveLength(4);
    fireEvent.change(select, { target: { value: "clinic-a" } });
    expect(names().sort()).toEqual(["FAKE Blood test.pdf", "FAKE Letter.pdf"]);
    // The filter and the search both apply.
    search("Search everything in My records", "blood");
    expect(names()).toEqual(["FAKE Blood test.pdf"]);
    search("Search everything in My records", "");
    fireEvent.change(clinicSelect(), { target: { value: "" } });
    expect(names()).toHaveLength(4);
  });

  it("moves only documents still selected after filtering by clinic (#711)", async () => {
    const { bridge } = renderLibrary({ ...clinics, folders: snapshot.folders });
    for (const name of ["FAKE Blood test.pdf", "FAKE Referral.pdf"]) {
      fireEvent.click(
        screen.getByRole("button", { name: humanText(`Select ${name}`) }),
      );
    }
    fireEvent.change(clinicSelect(), { target: { value: "clinic-a" } });
    expect(names()).not.toContain("FAKE Referral.pdf");
    expect(screen.getByText(humanText("1 selected"))).toBeVisible();

    // Returning to All clinics must not reselect the previously hidden document.
    fireEvent.change(clinicSelect(), { target: { value: "" } });
    fireEvent.change(
      screen.getByRole("combobox", { name: humanText("Move selected to") }),
      {
        target: { value: "letters" },
      },
    );
    fireEvent.click(screen.getByRole("button", { name: humanText("Move") }));
    await waitFor(() =>
      expect(bridge.assignFoldersBatch).toHaveBeenCalledWith(
        ["a1"],
        ["letters"],
      ),
    );
  });

  it("cancels a drag when a refresh hides one of its documents (#711)", () => {
    const shown = { ...clinics, folders: snapshot.folders };
    const { bridge, rerenderSnapshot } = renderLibrary(shown);
    for (const name of ["FAKE Blood test.pdf", "FAKE Referral.pdf"]) {
      fireEvent.click(
        screen.getByRole("button", { name: humanText(`Select ${name}`) }),
      );
    }
    const transfer = new DataTransfer();
    fireEvent.dragStart(
      screen.getByRole("article", {
        name: humanText("FAKE Blood test.pdf document"),
      }),
      { dataTransfer: transfer },
    );
    for (const name of ["FAKE Blood test.pdf", "FAKE Referral.pdf"]) {
      expect(
        screen.getByRole("article", { name: humanText(`${name} document`) }),
      ).toHaveClass("native-dragging");
    }
    rerenderSnapshot({
      ...shown,
      records: shown.records.map((record) =>
        record.id === "b1"
          ? { ...record, folderIds: ["letters-2025"] }
          : record,
      ),
    });
    expect(names()).not.toContain("FAKE Referral.pdf");
    fireEvent.drop(
      screen.getByRole("article", { name: humanText("FAKE Letters folder") }),
      { dataTransfer: transfer },
    );
    expect(bridge.assignFoldersBatch).not.toHaveBeenCalled();
  });

  it("shows every document of the chosen clinic, filed in a folder or not, and no folder rows", () => {
    renderLibrary({
      ...clinics,
      folders: [folder("letters", "FAKE Letters", null)],
      records: [
        ...clinics.records,
        {
          ...withClinic(
            "a3",
            "FAKE Filed letter.pdf",
            "clinic-a",
            "FAKE Riverside Clinic",
          ),
          folderIds: ["letters"],
        },
        {
          ...withClinic(
            "b3",
            "FAKE Other filed letter.pdf",
            "clinic-b",
            "FAKE Lakeside Clinic",
          ),
          folderIds: ["letters"],
        },
      ],
    });
    // Before the choice, the top level shows the unfiled documents and the folder.
    expect(names()).not.toContain("FAKE Filed letter.pdf");
    expect(
      screen.queryAllByRole("article", { name: humanText(/ folder$/) }),
    ).toHaveLength(1);
    fireEvent.change(clinicSelect(), { target: { value: "clinic-a" } });
    expect(names().sort()).toEqual([
      "FAKE Blood test.pdf",
      "FAKE Filed letter.pdf",
      "FAKE Letter.pdf",
    ]);
    expect(
      screen.queryAllByRole("article", { name: humanText(/ folder$/) }),
    ).toHaveLength(0);
    fireEvent.change(clinicSelect(), { target: { value: "" } });
    expect(
      screen.queryAllByRole("article", { name: humanText(/ folder$/) }),
    ).toHaveLength(1);
  });

  it("inside a folder, a chosen clinic shows only that clinic's documents in the folder's subtree", () => {
    renderLibrary({
      ...clinics,
      folders: [
        folder("letters", "FAKE Letters", null),
        folder("letters-2025", "FAKE 2025 Letters", "letters"),
      ],
      records: [
        ...clinics.records,
        {
          ...withClinic(
            "a3",
            "FAKE Filed letter.pdf",
            "clinic-a",
            "FAKE Riverside Clinic",
          ),
          folderIds: ["letters"],
        },
        {
          ...withClinic(
            "a4",
            "FAKE Deep letter.pdf",
            "clinic-a",
            "FAKE Riverside Clinic",
          ),
          folderIds: ["letters-2025"],
        },
        {
          ...withClinic(
            "b3",
            "FAKE Other clinic letter.pdf",
            "clinic-b",
            "FAKE Lakeside Clinic",
          ),
          folderIds: ["letters"],
        },
      ],
    });
    openFolder(/^FAKE Letters/);
    fireEvent.change(clinicSelect(), { target: { value: "clinic-a" } });
    // This clinic's documents in the folder and below it; not the ones at the top level, not
    // another clinic's.
    expect(names().sort()).toEqual([
      "FAKE Deep letter.pdf",
      "FAKE Filed letter.pdf",
    ]);
  });

  it("forgets the chosen clinic when the person changes, and does not bring it back", () => {
    renderLibrary({
      ...clinics,
      profiles: [
        ...clinics.profiles,
        { id: "profile-2", displayName: "FAKE Blake", createdAtMs: 2 },
      ],
      records: [
        ...clinics.records,
        {
          ...withClinic(
            "k1",
            "FAKE Blake letter.pdf",
            "clinic-a",
            "FAKE Riverside Clinic",
          ),
          profileId: "profile-2",
        },
        {
          ...withClinic(
            "k2",
            "FAKE Blake note.pdf",
            "clinic-b",
            "FAKE Lakeside Clinic",
          ),
          profileId: "profile-2",
        },
      ],
    });
    fireEvent.change(clinicSelect(), { target: { value: "clinic-a" } });
    expect(names().sort()).toEqual(["FAKE Blood test.pdf", "FAKE Letter.pdf"]);
    const sidebar = screen.getByRole("navigation", {
      name: humanText("Record library"),
    });
    fireEvent.click(
      within(sidebar).getByRole("button", { name: humanText(/^FAKE Blake/) }),
    );
    // The other person, both clinics have a document there: the choice did not follow.
    expect(clinicSelect()).toHaveValue("");
    expect(names().sort()).toEqual([
      "FAKE Blake letter.pdf",
      "FAKE Blake note.pdf",
    ]);
    fireEvent.click(
      within(sidebar).getByRole("button", { name: humanText(/^FAKE Avery/) }),
    );
    expect(clinicSelect()).toHaveValue("");
    expect(names()).toHaveLength(4);
  });

  it("offers no clinic filter when no document has a clinic", () => {
    renderLibrary({ ...clinics, records: [clinics.records[2]] });
    expect(
      screen.queryByRole("combobox", { name: humanText("Clinic") }),
    ).not.toBeInTheDocument();
  });

  it("tells two clinics with the same name apart, keyed on the id", () => {
    renderLibrary({
      ...clinics,
      records: [
        withClinic("x1", "FAKE One.pdf", "clinic-1", "FAKE Same Name"),
        withClinic("x2", "FAKE Two.pdf", "clinic-2", "FAKE Same Name"),
      ],
    });
    const options = within(clinicSelect()).getAllByRole("option");
    expect(options.map((option) => option.textContent)).toEqual([
      "All clinics",
      "FAKE Same Name (1)",
      "FAKE Same Name (2)",
    ]);
    fireEvent.change(clinicSelect(), { target: { value: "clinic-2" } });
    expect(names()).toEqual(["FAKE Two.pdf"]);
  });
});

describe("VaultLibrary search", () => {
  const separateScopes: VaultSnapshot = {
    ...filed,
    sharedProfileId: "shared",
    profiles: [
      ...filed.profiles,
      { id: "profile-2", displayName: "FAKE Blake", createdAtMs: 2 },
      { id: "shared", displayName: "Shared with me", createdAtMs: 3 },
    ],
    folders: [
      ...filed.folders,
      {
        ...folder("blake-lab", "FAKE Lab results", null),
        profileId: "profile-2",
      },
    ],
    records: [
      ...filed.records,
      {
        ...record("blake-top", "FAKE Blood log.pdf", []),
        profileId: "profile-2",
      },
      {
        ...record("blake-filed", "FAKE Blood test.pdf", ["blake-lab"]),
        profileId: "profile-2",
      },
      {
        ...record("shared-test", "FAKE Blood shared.pdf", []),
        profileId: "shared",
      },
    ],
  };

  it("drops a top-level selection when switching to Shared with me (#711)", () => {
    renderLibrary(separateScopes);
    fireEvent.click(
      screen.getByRole("button", {
        name: humanText("Select FAKE Blood pressure log.pdf"),
      }),
    );
    expect(screen.getByText(humanText("1 selected"))).toBeVisible();

    openFolder(/^Shared with me/);
    expect(screen.getByText(humanText("FAKE Blood shared.pdf"))).toBeVisible();
    expect(
      screen.queryByRole("combobox", { name: humanText("Move selected to") }),
    ).not.toBeInTheDocument();
    openFolder(/^FAKE Avery/);
    expect(
      screen.getByRole("button", {
        name: humanText("Select FAKE Blood pressure log.pdf"),
      }),
    ).toBeVisible();
  });

  it("searches only the current person's root and names that person's paths", () => {
    renderLibrary(separateScopes);
    search("Search everything in FAKE Avery", "blood");
    expect(humanValue(shownDocuments())).toHaveLength(5);
    expect(
      shownDocuments().every(([, path]) => path?.startsWith("In FAKE Avery")),
    ).toBe(true);
    const sidebar = screen.getByRole("navigation", {
      name: humanText("Record library"),
    });
    fireEvent.click(
      within(sidebar).getByRole("button", { name: humanText(/^FAKE Blake/) }),
    );
    search("Search everything in FAKE Blake", "blood");
    expect(humanValue(shownDocuments())).toEqual([
      ["FAKE Blood log.pdf", "In FAKE Blake"],
      ["FAKE Blood test.pdf", "In FAKE Blake / FAKE Lab results"],
    ]);
    search("Search everything in FAKE Blake", "lab");
    const folders = screen.getAllByRole("article", {
      name: humanText(/ folder$/),
    });
    expect(folders).toHaveLength(1);
    expect(
      within(folders[0]).getByText(humanText("In FAKE Blake")),
    ).toBeVisible();
  });

  it("has no Help button or help panel in Shared with me, and has them again in a folder", () => {
    renderLibrary(separateScopes);
    const help = () =>
      screen.queryByRole("button", { name: humanText("Help: this screen") });
    const panel = () =>
      screen.queryByRole("region", {
        name: humanText("Help with this screen"),
      });
    // Opened in a folder, the panel does not follow into Shared with me.
    openFolder(/^FAKE 2026/);
    fireEvent.click(help()!);
    expect(panel()).toBeVisible();
    openFolder(/^Shared with me/);
    expect(help()).toBeNull();
    expect(panel()).toBeNull();
    expect(
      screen.getByPlaceholderText(humanText("Search Shared with me")),
    ).toBeVisible();
    openFolder(/^FAKE 2026/);
    expect(help()).toBeVisible();
  });

  it("puts Shared with me's search words above the box where the text is large for the width", () => {
    vi.stubGlobal("matchMedia", (query: string) => ({
      matches: query === "(max-width: 22em)",
      media: query,
      addEventListener: () => undefined,
      removeEventListener: () => undefined,
    }));
    renderLibrary(separateScopes);
    const box = () => screen.getByRole("searchbox");
    // A folder keeps its hint in the box.
    openFolder(/^FAKE 2026/);
    expect(box()).toHaveAttribute("placeholder");
    openFolder(/^Shared with me/);
    expect(box()).not.toHaveAttribute("placeholder");
    // The box keeps its name.
    expect(
      screen.getByRole("searchbox", {
        name: humanText("Search Shared with me"),
      }),
    ).toBe(box());
    expect(
      screen.getByText(humanText("Search Shared with me"), {
        selector: ".search-words",
      }),
    ).toBeVisible();
    vi.unstubAllGlobals();
  });

  it("searches only Shared with me, without person folders or pane drops", () => {
    const { bridge } = renderLibrary(separateScopes);
    // Enter Shared from a deep folder so no person's subtree can carry over.
    openFolder(/^FAKE 2026/);
    fireEvent.click(
      within(
        screen.getByRole("navigation", { name: humanText("Record library") }),
      ).getByRole("button", { name: humanText(/^Shared with me/) }),
    );
    const sharedRow = () =>
      screen.getByRole("article", {
        name: humanText("FAKE Blood shared.pdf document"),
      });
    dragFolder(sharedRow(), screen.getByRole("main"));
    search("Search Shared with me", "blood");
    expect(humanValue(shownDocuments())).toEqual([
      ["FAKE Blood shared.pdf", "In Shared with me"],
    ]);
    expect(screen.getByText(humanText("1 document found"))).toBeVisible();
    dragFolder(sharedRow(), screen.getByRole("main"));
    search("Search Shared with me", "lab");
    expect(
      screen.queryAllByRole("article", { name: humanText(/ folder$/) }),
    ).toHaveLength(0);
    expect(humanValue(shownDocuments())).toEqual([]);
    search("Search Shared with me", "");
    expect(humanValue(shownDocuments())).toEqual([
      ["FAKE Blood shared.pdf", null],
    ]);
    expect(bridge.updateFolder).not.toHaveBeenCalled();
    expect(bridge.assignFoldersBatch).not.toHaveBeenCalled();
  });

  it("moves a shared document into another person's folder from its details, by keyboard: only the drag shortcut was lost with the sidebar's other-people folders", async () => {
    // The sidebar lists only the open person's folders, so a shared document cannot be dropped
    // on ANOTHER person's folder; the details' "Move to" still offers every person and every
    // folder, as a native select (arrow keys), then the Move button.
    const moveToPerson = vi
      .fn()
      .mockResolvedValue({ moved: ["shared-test"], alreadyThere: [] });
    renderLibrary(separateScopes, 0, { moveToPerson });
    const user = userEvent.setup();
    openFolder(/^Shared with me/);
    await user.click(
      screen.getByRole("button", { name: humanText("FAKE Blood shared.pdf") }),
    );
    const details = await screen.findByRole("dialog", {
      name: humanText("FAKE Blood shared.pdf"),
    });
    const moveTo = within(details).getByRole("combobox", {
      name: humanText("Move to"),
    });
    const options = within(moveTo)
      .getAllByRole("option")
      .map((option) => visibleText(option.textContent ?? ""));
    expect(options.some((label) => label.includes("FAKE Blake"))).toBe(true);
    expect(options.some((label) => label.includes("FAKE Lab results"))).toBe(
      true,
    );
    // FAKE Avery has a "FAKE Lab results" folder too: choose Blake's by its value.
    await user.selectOptions(moveTo, "profile-2|blake-lab");
    await user.click(within(details).getByRole("button", { name: "Move" }));
    await vi.waitFor(() =>
      expect(moveToPerson).toHaveBeenCalledExactlyOnceWith(
        ["shared-test"],
        "profile-2",
        ["blake-lab"],
      ),
    );
  });

  it("keeps hidden documents out of recursive search results and their paths", () => {
    renderLibrary({
      ...filed,
      records: filed.records.map((r) =>
        r.id === "lab-deep"
          ? { ...r, hidden: { atMs: 2, reason: "patient" as const } }
          : r,
      ),
    });
    search("Search everything in My records", "blood");
    expect(humanValue(shownDocuments())).toHaveLength(4);
    expect(
      shownDocuments().some(([, path]) => path?.endsWith("FAKE June")),
    ).toBe(false);
    openFolder(/^FAKE Lab results/);
    search("Search this folder and its subfolders", "blood test");
    expect(humanValue(shownDocuments())).toEqual([
      ["FAKE Blood test.pdf", "In My records / FAKE Lab results"],
    ]);
  });

  it("from the top level covers the current person, and says where each result is", () => {
    renderLibrary(filed);
    search("Search everything in My records", "blood");

    expect(humanValue(shownDocuments())).toEqual([
      ["FAKE Blood pressure log.pdf", "In My records"],
      ["FAKE Blood test.pdf", "In My records / FAKE Lab results"],
      [
        "FAKE Blood test.pdf",
        "In My records / FAKE Lab results / FAKE 2026 / FAKE June",
      ],
      ["FAKE Blood test referral.pdf", "In My records / FAKE Letters"],
      [
        "FAKE Blood count.pdf",
        "In My records / FAKE Lab results / FAKE 2026; My records / FAKE Letters",
      ],
    ]);
    expect(
      screen.getByText(humanText("0 folders · 5 documents found")),
    ).toBeVisible();
  });

  it("from a folder covers it and every folder beneath it, and nothing else", () => {
    renderLibrary(filed);
    openFolder(/^FAKE Lab results/);
    search("Search this folder and its subfolders", "blood test");

    // The referral matches too, but is filed in another branch.
    expect(humanValue(shownDocuments())).toEqual([
      ["FAKE Blood test.pdf", "In My records / FAKE Lab results"],
      [
        "FAKE Blood test.pdf",
        "In My records / FAKE Lab results / FAKE 2026 / FAKE June",
      ],
    ]);
    // The path is read out with the document's buttons too.
    const deep = screen.getAllByRole("article", {
      name: humanText("FAKE Blood test.pdf document"),
    })[1];
    for (const name of ["FAKE Blood test.pdf", "Select FAKE Blood test.pdf"])
      expect(
        within(deep).getByRole("button", { name: humanText(name) }),
      ).toHaveHumanAccessibleDescription(
        "In My records / FAKE Lab results / FAKE 2026 / FAKE June",
      );
  });

  it("finds a document two levels below where the search starts", () => {
    renderLibrary(filed);
    openFolder(/^FAKE Lab results/);
    search("Search this folder and its subfolders", "fake blood test.pdf");

    expect(humanValue(shownDocuments())).toContainEqual([
      "FAKE Blood test.pdf",
      "In My records / FAKE Lab results / FAKE 2026 / FAKE June",
    ]);
  });

  it("shows a document filed in two folders once, with both paths", () => {
    renderLibrary(filed);
    openFolder(/^FAKE Lab results/);
    search("Search this folder and its subfolders", "count");

    expect(humanValue(shownDocuments())).toEqual([
      [
        "FAKE Blood count.pdf",
        "In My records / FAKE Lab results / FAKE 2026; My records / FAKE Letters",
      ],
    ]);
  });

  it("finds folders at any depth, each with where it is", () => {
    renderLibrary(filed);
    search("Search everything in My records", "june");

    const rows = screen.getAllByRole("article", {
      name: humanText("FAKE June folder"),
    });
    expect(
      humanValue(
        rows.map((row) => within(row).getByText(humanText(/^In /)).textContent),
      ),
    ).toEqual([
      "In My records / FAKE Lab results / FAKE 2026",
      "In My records / FAKE Letters",
    ]);
    expect(
      within(rows[0]).getByRole("button", {
        name: humanText("FAKE June, open folder"),
      }),
    ).toHaveHumanAccessibleDescription(
      "1 item In My records / FAKE Lab results / FAKE 2026",
    );

    // From a folder: only the folders beneath it, not the open folder itself.
    openFolder(/^FAKE Letters/);
    search("Search this folder and its subfolders", "fake");
    expect(
      screen
        .getAllByRole("article", { name: humanText(/ folder$/) })
        .map((row) => visibleText(row.getAttribute("aria-label") ?? "")),
    ).toEqual(["FAKE June folder"]);
  });

  it("goes back to the open folder's own items when cleared", () => {
    renderLibrary(filed);
    openFolder(/^FAKE Lab results/);
    search("Search this folder and its subfolders", "blood");
    expect(humanValue(shownDocuments())).toHaveLength(3);

    search("Search this folder and its subfolders", "");
    expect(humanValue(shownDocuments())).toEqual([
      ["FAKE Blood test.pdf", null],
    ]);
    expect(
      screen
        .getAllByRole("article", { name: humanText(/ folder$/) })
        .map((row) => [
          visibleText(row.getAttribute("aria-label") ?? ""),
          within(row).queryByText(humanText(/^In /)),
        ]),
    ).toEqual([["FAKE 2026 folder", null]]);
    expect(
      screen.getByText(humanText("1 folder · 1 document in this location")),
    ).toBeVisible();
  });

  it("moves a result from a subfolder, and starts the selection again when the search changes", async () => {
    const { bridge } = renderLibrary(filed);
    search("Search everything in My records", "blood test.pdf");
    const selectDeep = () =>
      fireEvent.click(
        within(
          screen
            .getAllByRole("article", {
              name: humanText("FAKE Blood test.pdf document"),
            })
            .find((row) => within(row).queryByText(humanText(/FAKE June$/)))!,
        ).getByRole("button", {
          name: humanText("Select FAKE Blood test.pdf"),
        }),
      );
    selectDeep();
    expect(screen.getByText(humanText("1 selected"))).toBeVisible();
    fireEvent.change(screen.getByLabelText(humanText("Move selected to")), {
      target: { value: "letters" },
    });
    fireEvent.click(screen.getByRole("button", { name: humanText("Move") }));
    await vi.waitFor(() =>
      expect(bridge.assignFoldersBatch).toHaveBeenCalledWith(
        ["lab-deep"],
        ["letters"],
      ),
    );

    // Once the search changes, the selection starts again, so a move acts
    // only on documents chosen while in view.
    await vi.waitFor(() =>
      expect(
        screen.queryByText(humanText(/selected$/)),
      ).not.toBeInTheDocument(),
    );
    selectDeep();
    expect(screen.getByText(humanText("1 selected"))).toBeVisible();
    search("Search everything in My records", "");
    expect(screen.queryByText(humanText(/selected$/))).not.toBeInTheDocument();
  });

  it("does not move a result let go of over the results it came from", () => {
    const { bridge } = renderLibrary(filed);
    openFolder(/^FAKE Lab results/);
    search("Search this folder and its subfolders", "june");
    dragFolder(
      screen.getByRole("article", { name: humanText("FAKE June folder") }),
      screen.getByRole("main"),
    );
    search("Search this folder and its subfolders", "blood test");
    dragFolder(
      screen.getAllByRole("article", {
        name: humanText("FAKE Blood test.pdf document"),
      })[1],
      screen.getByRole("main"),
    );
    expect(bridge.updateFolder).not.toHaveBeenCalled();
    expect(bridge.assignFoldersBatch).not.toHaveBeenCalled();
  });
});

describe("VaultLibrary controls for older patients (#67)", () => {
  const withRecord: VaultSnapshot = {
    ...snapshot,
    records: [
      {
        id: "record-1",
        profileId: "profile-1",
        folderIds: [],
        displayName: "FAKE Results.pdf",
        sourceLabel: "Manual import — unverified",
        mediaType: "application/pdf",
        plaintextSize: 2048,
        importedAtMs: Date.UTC(2026, 0, 16, 12),
        available: true,
      },
    ],
  };

  it("puts words on its buttons and sorts the documents with both choices", () => {
    renderLibrary({
      ...withRecord,
      records: [
        withRecord.records[0],
        {
          ...record("blood-pressure", "FAKE Blood pressure log.pdf", []),
          importedAtMs: Date.UTC(2026, 0, 14, 12),
        },
        {
          ...record("manual-document", "FAKE Manual document.pdf", []),
          importedAtMs: Date.UTC(2026, 0, 15, 12),
        },
      ],
    });
    const documentNames = () =>
      humanValue(shownDocuments().map(([name]) => name));
    const details = screen.getByRole("button", {
      name: humanText("Details for FAKE Results.pdf"),
    });
    expect(details).toHaveHumanTextContent(/^Details$/);
    // Sort and View are small menus that say their current choice (#121): the button's name
    // holds the words it shows, and each choice is a radio item of the menu.
    const sortButton = screen.getByRole("button", {
      name: humanText("Sort by: Newest first"),
    });
    expect(sortButton).toHaveHumanTextContent("Newest first");
    const viewButton = screen.getByRole("button", {
      name: humanText("View: List"),
    });
    expect(viewButton).toHaveHumanTextContent("List");
    fireEvent.click(sortButton);
    expect(
      humanValue(
        within(screen.getByRole("menu", { name: humanText("Sort by") }))
          .getAllByRole("menuitemradio")
          .map((choice) => choice.textContent?.replace("✓", "")),
      ),
    ).toEqual(["Newest first", "Name A–Z"]);
    expect(
      screen.getByRole("menuitemradio", { name: humanText("Newest first") }),
    ).toHaveAttribute("aria-checked", "true");
    fireEvent.click(
      screen.getByRole("menuitemradio", { name: humanText("Name A–Z") }),
    );
    expect(
      screen.getByRole("button", { name: humanText("Sort by: Name A–Z") }),
    ).toBeVisible();
    expect(documentNames()).toEqual([
      "FAKE Blood pressure log.pdf",
      "FAKE Manual document.pdf",
      "FAKE Results.pdf",
    ]);
    fireEvent.click(toolbarMenuItemNow("Sort by", "Newest first"));
    expect(documentNames()).toEqual([
      "FAKE Results.pdf",
      "FAKE Manual document.pdf",
      "FAKE Blood pressure log.pdf",
    ]);
    fireEvent.click(toolbarMenuItemNow("View", "Grid"));
    expect(
      screen.getByRole("button", { name: humanText("View: Grid") }),
    ).toHaveHumanTextContent("Grid");
    fireEvent.click(toolbarMenuItemNow("View", "List"));
    fireEvent.click(
      screen.getByRole("button", {
        name: humanText("Details for FAKE Results.pdf"),
      }),
    );
    expect(
      screen.getByRole("button", { name: humanText("Close document details") }),
    ).toHaveHumanTextContent(/^Close$/);
  });
});

describe("VaultLibrary moving and selecting without dragging (#67)", () => {
  const withRecord: VaultSnapshot = {
    ...snapshot,
    records: [
      {
        id: "record-1",
        profileId: "profile-1",
        folderIds: [],
        displayName: "FAKE Results.pdf",
        sourceLabel: "Manual import — unverified",
        mediaType: "application/pdf",
        plaintextSize: 2048,
        importedAtMs: Date.UTC(2026, 0, 16, 12),
        available: true,
      },
    ],
  };

  it("says how to move without dragging, in the help the question mark opens", () => {
    renderLibrary(withRecord);
    fireEvent.click(
      screen.getByRole("button", { name: humanText("Help: this screen") }),
    );
    expect(
      screen.getByText(
        humanText(
          "Hold and drag a document or folder to move it, or open it and choose Move to.",
        ),
      ),
    ).toBeVisible();
  });

  it("selects a document in grid view as in list view, with a 44px target", () => {
    renderLibrary(withRecord);
    const listTick = screen.getByRole("button", {
      name: humanText("Select FAKE Results.pdf"),
    });
    const box = listTick.getBoundingClientRect();
    expect(Math.min(box.width, box.height)).toBeGreaterThanOrEqual(44);
    fireEvent.click(toolbarMenuItemNow("View", "Grid"));
    const gridTick = screen.getByRole("button", {
      name: humanText("Select FAKE Results.pdf"),
    });
    const tile = gridTick.getBoundingClientRect();
    expect(Math.min(tile.width, tile.height)).toBeGreaterThanOrEqual(44);
    fireEvent.click(gridTick);
    expect(gridTick).toHaveAttribute("aria-pressed", "true");
    expect(screen.getByText(humanText("1 selected"))).toBeVisible();
  });
});

describe("VaultLibrary choices without dropdowns (#67)", () => {
  const twoPatients: VaultSnapshot = {
    ...snapshot,
    profiles: [
      { id: "profile-1", displayName: "FAKE Avery", createdAtMs: 1 },
      { id: "profile-2", displayName: "FAKE Blake", createdAtMs: 2 },
    ],
  };

  it("shows each person as a top-level folder over their own folders, with Shared with me beside them (Ben, 21 Oct)", () => {
    renderLibrary(twoPatients);
    expect(
      screen.queryByRole("group", { name: humanText("Patient") }),
    ).toBeNull();
    const library = screen.getByRole("navigation", {
      name: humanText("Record library"),
    });
    const names = () =>
      Array.from(library.querySelectorAll(".native-nav-name")).map(
        (name) => name.textContent,
      );
    // Shared with me, then the people, then the open person's folders only.
    expect(names()).toEqual([
      "Shared with me",
      "FAKE Avery",
      "FAKE Blake",
      "FAKE Letters",
      "FAKE 2025 Letters",
      "FAKE June Letters",
    ]);
    // Shared with me is no one's: at the top level, never indented under a
    // person as their folders are.
    const shared = within(library).getByRole("button", {
      name: humanText(/^Shared with me/),
    });
    const letters = within(library).getByRole("button", {
      name: humanText(/^FAKE Letters/),
    });
    expect(shared.style.paddingLeft).toBe("");
    expect(letters.style.paddingLeft).not.toBe("");
    // Another person's folders are listed when that person is open, not before.
    // Whose folder it is, for a screen reader.
    expect(letters).toHaveHumanAccessibleName(
      "FAKE Letters (FAKE Avery) 0 documents",
    );
    const avery = within(library).getByRole("button", {
      name: humanText(/^FAKE Avery/),
    });
    const blake = within(library).getByRole("button", {
      name: humanText(/^FAKE Blake/),
    });
    expect(avery).toHaveAttribute("aria-current", "page");
    fireEvent.click(blake);
    expect(blake).toHaveAttribute("aria-current", "page");
    expect(screen.getByRole("heading", { level: 1 })).toHaveHumanTextContent(
      "FAKE Blake",
    );
    // Blake's records hold none of Avery's folders.
    expect(
      screen.queryByRole("article", { name: humanText("FAKE Letters folder") }),
    ).toBeNull();
    // Avery's folders are not listed while Blake is open.
    expect(
      within(library).queryByRole("button", {
        name: humanText(/^FAKE 2025 Letters/),
      }),
    ).toBeNull();
    // Back to Avery: a folder of theirs opens, with the person in the path.
    fireEvent.click(
      within(library).getByRole("button", { name: humanText(/^FAKE Avery/) }),
    );
    fireEvent.click(
      within(library).getByRole("button", {
        name: humanText(/^FAKE 2025 Letters/),
      }),
    );
    expect(screen.getByRole("heading", { level: 1 })).toHaveHumanTextContent(
      "FAKE 2025 Letters",
    );
    expect(
      within(
        document.querySelector(".native-profile-row") as HTMLElement,
      ).getByRole("button", { name: humanText("FAKE Avery") }),
    ).toBeVisible();
    expect(
      document.querySelector(".native-profile-row"),
    ).toHaveHumanTextContent("FAKE Avery›FAKE 2025 Letters");
    cleanup();

    // With one person, their folder is "My records".
    renderLibrary(snapshot);
    expect(
      Array.from(
        screen
          .getByRole("navigation", { name: humanText("Record library") })
          .querySelectorAll(".native-nav-name"),
      ).map((name) => name.textContent),
    ).toEqual([
      "Shared with me",
      "My records",
      "FAKE Letters",
      "FAKE 2025 Letters",
      "FAKE June Letters",
    ]);
  });

  it("forgets the previous person's bulk selection and destination before moving another person's document", async () => {
    const shown: VaultSnapshot = {
      ...twoPatients,
      folders: [
        ...twoPatients.folders,
        {
          ...folder("blake-visits", "FAKE Blake visits", null),
          profileId: "profile-2",
        },
      ],
      records: [
        record("avery-document", "FAKE Avery note.pdf", []),
        {
          ...record("blake-document", "FAKE Blake note.pdf", ["blake-visits"]),
          profileId: "profile-2",
        },
      ],
    };
    const { bridge } = renderLibrary(shown);
    fireEvent.click(
      screen.getByRole("button", {
        name: humanText("Select FAKE Avery note.pdf"),
      }),
    );
    const oldDestination = screen.getByLabelText(humanText("Move selected to"));
    fireEvent.change(oldDestination, { target: { value: "letters" } });
    expect(oldDestination).toHaveValue("letters");
    expect(bridge.assignFoldersBatch).not.toHaveBeenCalled();

    // Blake is opened first (their folders are listed then), and a folder of theirs after it.
    fireEvent.click(
      screen.getByRole("button", { name: humanText(/^FAKE Blake( |$)/) }),
    );
    openFolder(/^FAKE Blake visits/);
    expect(
      await screen.findByRole("heading", {
        level: 1,
        name: humanText("FAKE Blake visits"),
      }),
    ).toBeVisible();
    expect(screen.queryByLabelText(humanText("Move selected to"))).toBeNull();
    expect(screen.queryByText(humanText("FAKE Avery note.pdf"))).toBeNull();
    fireEvent.click(
      screen.getByRole("button", {
        name: humanText("Select FAKE Blake note.pdf"),
      }),
    );
    const destination = screen.getByLabelText(humanText("Move selected to"));
    expect(destination).toHaveValue("");
    expect(
      within(destination).queryByRole("option", {
        name: humanText("FAKE Letters"),
      }),
    ).toBeNull();
    // A select can visually fall back to the first option while retaining a
    // stale folder ID in state. Check the actual move, not just its label.
    fireEvent.click(screen.getByRole("button", { name: humanText("Move") }));
    await vi.waitFor(() =>
      expect(bridge.assignFoldersBatch).toHaveBeenCalledExactlyOnceWith(
        ["blake-document"],
        [],
      ),
    );
  });

  it("shows Shared with me's whole name in the sidebar, with its new count on one line (#61)", () => {
    renderLibrary(snapshot, 2);
    const shared = screen.getByRole("button", {
      name: humanText("Shared with me, 2 new"),
    });
    const name = shared.querySelector(".native-nav-name")!;
    expect(name.textContent).toBe("Shared with me");
    expect(name.scrollWidth).toBeLessThanOrEqual(name.clientWidth);
    const text = document.createRange();
    text.selectNodeContents(within(shared).getByText(humanText("2 new")));
    const lines = new Set(
      [...text.getClientRects()].map((box) => Math.round(box.top)),
    );
    expect(lines.size).toBe(1);
  });

  it("moves only the open person's folders by drag, with the right notice (Ben, 21 Oct)", async () => {
    const withBlakeFolder: VaultSnapshot = {
      ...twoPatients,
      folders: [
        ...twoPatients.folders,
        {
          id: "blake-forms",
          profileId: "profile-2",
          parentId: null,
          name: "FAKE School forms",
          createdAtMs: Date.UTC(2026, 0, 15, 12),
        },
      ],
    };
    const { bridge, setNotice } = renderLibrary(withBlakeFolder);
    const library = screen.getByRole("navigation", {
      name: humanText("Record library"),
    });
    // Avery is open: Blake's folder is not listed, so it cannot be moved by drag from here.
    expect(
      within(library).queryByRole("button", {
        name: humanText(/^FAKE School forms/),
      }),
    ).toBeNull();
    expect(
      within(library).getByRole("button", {
        name: humanText(/^FAKE June Letters/),
      }),
    ).toHaveAttribute("draggable", "true");
    // Within Avery's own, a folder still moves.
    dragFolder(
      within(library).getByRole("button", {
        name: humanText(/^FAKE June Letters/),
      }),
      within(library).getByRole("button", { name: humanText(/^FAKE Letters/) }),
    );
    await vi.waitFor(() =>
      expect(bridge.updateFolder).toHaveBeenCalledWith(
        "letters-2025-june",
        "letters",
        "FAKE June Letters",
      ),
    );
    await vi.waitFor(() =>
      expect(
        humanValue(setNotice.mock.calls.map(([notice]) => resolveText(notice))),
      ).toContain("FAKE June Letters moved to FAKE Letters."),
    );
  });

  it("shows the sections as a row of tabs on a narrow window, and the top-level folders under the path", async () => {
    await page.viewport(390, 844);
    try {
      renderLibrary(twoPatients, 2);
      expect(
        screen.queryByRole("combobox", { name: humanText("Section") }),
      ).toBeNull();
      const sections = screen.getByRole("navigation", {
        name: humanText("Section"),
      });
      const tabs = within(sections).getAllByRole("button");
      // Records holds the people and Shared with me (Ben, 21 Oct); it says
      // how many shared files are new (#61).
      // On a computer the AI helper's settings are a tab too (#72).
      expect(humanValue(tabs.map((tab) => tab.textContent))).toEqual([
        "Records (2 new)",
        "Security",
        "Preferences",
        "AI helper",
      ]);
      expect(tabs[0]).toHaveAttribute("aria-current", "page");
      // The sidebar is hidden here; the same top-level folders sit under
      // the path, and exactly one list of them is in reach.
      const library = screen.getByRole("navigation", {
        name: humanText("Record library"),
      });
      expect(
        within(library)
          .getAllByRole("button")
          .map((button) => visibleText(button.textContent?.trim() ?? "")),
      ).toEqual(["FAKE Avery", "FAKE Blake", "Shared with me (2 new)"]);
      fireEvent.click(
        within(library).getByRole("button", {
          name: humanText(/^Shared with me/),
        }),
      );
      expect(tabs[0]).toHaveAttribute("aria-current", "page");
      expect(
        within(library).getByRole("button", {
          name: humanText(/^Shared with me/),
        }),
      ).toHaveAttribute("aria-current", "page");
      fireEvent.click(tabs[2]);
      expect(tabs[2]).toHaveAttribute("aria-current", "page");
      expect(tabs[0]).not.toHaveAttribute("aria-current");
      cleanup();

      // With one person: My records and Shared with me.
      renderLibrary(snapshot, 2);
      expect(
        within(
          screen.getByRole("navigation", { name: humanText("Record library") }),
        )
          .getAllByRole("button")
          .map((button) => visibleText(button.textContent?.trim() ?? "")),
      ).toEqual(["My records", "Shared with me (2 new)"]);
    } finally {
      await page.viewport(1100, 760);
    }
  });
});

describe("the reminder to add a person's details (#234)", () => {
  const people: VaultSnapshot = {
    ...snapshot,
    profiles: [
      ...snapshot.profiles,
      { id: "profile-2", displayName: "FAKE Child", createdAtMs: 2 },
    ],
  };
  // The reminder lives on the Notifications page now, so each case opens it.
  const withDetails = (shown: VaultSnapshot = people) => {
    const view = renderLibrary(shown, 0, {
      updateProfileDetails: vi.fn().mockResolvedValue(undefined),
    });
    openNotifications();
    return view;
  };
  const note = () =>
    screen.queryByRole("note", {
      name: humanText("Full name and date of birth"),
    });

  it("names the open person first, and Not now waits until the vault opens again", () => {
    withDetails();
    expect(note()).toHaveHumanTextContent(
      "Add FAKE Avery's full name and date of birth.",
    );
    fireEvent.click(
      within(note()!).getByRole("button", { name: humanText("Not now") }),
    );
    // The next person without details, then none.
    expect(note()).toHaveHumanTextContent(
      "Add FAKE Child's full name and date of birth.",
    );
    fireEvent.click(
      within(note()!).getByRole("button", { name: humanText("Not now") }),
    );
    expect(note()).toBeNull();
  });

  it("leads to Edit details with that person's form open", async () => {
    withDetails();
    fireEvent.click(
      within(note()!).getByRole("button", { name: humanText("Edit details") }),
    );
    const form = await screen.findByRole("form", {
      name: humanText("Details for FAKE Avery"),
    });
    await vi.waitFor(() =>
      expect(
        within(form).getByLabelText(
          humanText("Full name, as on clinic documents"),
        ),
      ).toHaveFocus(),
    );
  });

  it("opens Edit details once: a later visit to Security does not open it again", async () => {
    withDetails();
    fireEvent.click(
      within(note()!).getByRole("button", { name: humanText("Edit details") }),
    );
    const details = () =>
      screen.queryByRole("form", { name: humanText("Details for FAKE Avery") });
    await vi.waitFor(() => expect(details()).not.toBeNull());
    fireEvent.click(
      within(details()!).getByRole("button", { name: humanText("Cancel") }),
    );
    await vi.waitFor(() => expect(details()).toBeNull());
    // Away to Audit history, and back to Security.
    fireEvent.click(screen.getByRole("button", { name: "Audit history" }));
    await screen.findByText("There are no history events.");
    fireEvent.click(screen.getByRole("button", { name: /Back to Security/i }));
    expect(screen.getByRole("button", { name: "Audit history" })).toBeVisible();
    expect(details()).toBeNull();
    expect(screen.queryByRole("dialog")).toBeNull();
  });

  it("is not shown once each person has a full name", () => {
    withDetails({
      ...people,
      profiles: people.profiles.map((person) => ({
        ...person,
        fullName: `${person.displayName} Example`,
      })),
    });
    expect(note()).toBeNull();
  });

  it("is not shown where details cannot be edited: recovery mode", () => {
    withDetails({ ...people, recovery: "lostObjects" });
    expect(note()).toBeNull();
  });
});

describe("Settings > AI helper (#72)", () => {
  it("is its own page on a computer, beside Security and Preferences, and Preferences no longer holds it", async () => {
    renderLibrary();
    const sidebar = screen.getByRole("navigation", {
      name: humanText("Record library"),
    });
    fireEvent.click(
      within(sidebar).getByRole("button", { name: humanText("AI helper") }),
    );
    expect(
      await screen.findByRole("heading", {
        level: 1,
        name: humanText("AI helper"),
      }),
    ).toBeVisible();
    expect(
      screen.getByText(humanText("How the AI helper works on this device")),
    ).toBeVisible();
    // The model's row, as Preferences had it: not installed here.
    expect(await screen.findByText(humanText("Not installed"))).toBeVisible();
    fireEvent.click(
      within(sidebar).getByRole("button", { name: humanText("Preferences") }),
    );
    expect(
      await screen.findByRole("heading", {
        level: 1,
        name: humanText("Preferences"),
      }),
    ).toBeVisible();
    expect(
      screen.queryByRole("heading", { name: humanText(/AI helper/) }),
    ).toBeNull();
  });

  it("is not offered on a phone, where the helper cannot run", () => {
    renderLibrary(snapshot, 0, {}, false);
    expect(
      screen.queryByRole("button", { name: humanText("AI helper") }),
    ).toBeNull();
  });
});

describe("VaultLibrary Check for new documents (Ben, 29 Oct)", () => {
  // A clinic this vault is linked to (FAKE), so the library shows its
  // compact Check for new documents.
  const link: PortalLinkSummary = {
    id: "fake-link",
    portalBase: "https://portal.example.test/patient",
    deviceName: "myCarlos on Windows",
    profileId: null,
    clinicName: "FAKE Clinic",
    fingerprints: [],
    incomplete: false,
    deviceKeyId: "fake-device",
    deviceFingerprint: "11".repeat(32),
    approvalRequested: true,
    clinicApproved: true,
  };
  // The clinic-approval chain (#136 → #142) links with connectPortal; the
  // panel, and its compact Check, are offered only with it.
  const portal = {
    connectPortal: vi.fn(),
    checkDocuments: vi
      .fn()
      .mockResolvedValue({ added: 0, refused: 0, receiptsPending: 0 }),
  };
  const linked: VaultSnapshot = {
    ...snapshot,
    portalLinkingEnabled: true,
    portalLinks: [link],
    sharedProfileId: "shared",
    profiles: [
      ...snapshot.profiles,
      { id: "profile-2", displayName: "FAKE Blake", createdAtMs: 2 },
      { id: "shared", displayName: "Shared with me", createdAtMs: 3 },
    ],
  };
  const box = (element: Element) => element.getBoundingClientRect();

  it("sits to the right of the search box, and under it on a narrow window", async () => {
    renderLibrary(linked, 0, portal);
    openFolder(/^Shared with me/);
    const search = screen.getByRole("searchbox").closest("label")!;
    const check = screen.getByRole("button", {
      name: humanText("Check for new documents"),
    });
    // After the search box in reading and Tab order, in the same row.
    expect(
      search.compareDocumentPosition(check) & Node.DOCUMENT_POSITION_FOLLOWING,
    ).toBeTruthy();
    expect(check.parentElement).toBe(search.parentElement);
    try {
      // Beside the search box where the row has room for all five: the search box at its least
      // (about 204px) + Sort 180 + View 108 + Help 59 + Check 215 + four 8px gaps = 798px of
      // column. The sidebar takes about 205px, so a 1280px window gives about 980px.
      await page.viewport(1280, 800);
      expect(box(check).left).toBeGreaterThanOrEqual(box(search).right);
      expect(box(check).top).toBeLessThan(box(search).bottom);
      // At 1100px the column is right at that need (measured 798px here, about 756px in CI's
      // browser, where a classic scrollbar and the frame take more): the button may sit beside
      // the box or drop under it, and either way stays inside the row. Longer labels (French,
      // Polish) and larger text wrap sooner. Whether to let the box shrink further is Ben's call.
      await page.viewport(1100, 760);
      const row = box(search.parentElement!);
      const wrapped = box(check).top >= box(search).bottom;
      expect(
        wrapped || box(check).left >= box(search).right,
        "beside the box, or under it",
      ).toBe(true);
      expect(box(check).left).toBeGreaterThanOrEqual(row.left - 0.5);
      expect(box(check).right).toBeLessThanOrEqual(row.right + 0.5);
      // Narrow (a phone, or large text): the box keeps its width and the
      // button goes under it.
      await page.viewport(360, 800);
      expect(box(check).top).toBeGreaterThanOrEqual(box(search).bottom);
    } finally {
      await page.viewport(1100, 760);
    }
  });

  it("leaves the search box the room that is left in the row when there is no clinic link", () => {
    renderLibrary({ ...snapshot, portalLinkingEnabled: true }, 0, portal);
    const search = screen.getByRole("searchbox").closest("label")!;
    expect(
      screen.queryByRole("button", {
        name: humanText("Check for new documents"),
      }),
    ).toBeNull();
    // The row is shared with the Sort and View menus and the help button, but the box keeps
    // the room that is left: more than any of them.
    expect(box(search).width).toBeGreaterThan(
      box(search.parentElement!).width / 3,
    );
  });
  it("only offers Check in actual Shared with me through folder and settings transitions", () => {
    renderLibrary(linked, 0, portal);
    const absent = () =>
      expect(
        screen.queryByRole("button", {
          name: humanText("Check for new documents"),
        }),
      ).toBeNull();
    absent();
    openFolder(/^FAKE Letters/);
    absent();
    openFolder(/^Shared with me/);
    expect(
      screen.getByRole("button", {
        name: humanText("Check for new documents"),
      }),
    ).toBeEnabled();
    search("Search Shared with me", "FAKE");
    expect(
      screen.getByRole("button", {
        name: humanText("Check for new documents"),
      }),
    ).toBeVisible();
    openFolder(/^FAKE Blake/);
    absent();
    openFolder(/^Shared with me/);
    fireEvent.click(screen.getByRole("button", { name: "Security" }));
    absent();
    expect(
      screen.getByRole("heading", { name: "Connected clinics" }),
    ).toBeVisible();
    fireEvent.click(screen.getByRole("button", { name: "Preferences" }));
    absent();
    openFolder(/^Shared with me/);
    expect(
      screen.getByRole("button", {
        name: humanText("Check for new documents"),
      }),
    ).toBeEnabled();
    expect(portal.checkDocuments).not.toHaveBeenCalled();
  });

  it("does not treat an ordinary folder named Shared with me as the reserved view", () => {
    renderLibrary(
      {
        ...linked,
        folders: [
          ...linked.folders,
          {
            id: "decoy",
            profileId: "profile-1",
            parentId: null,
            name: "Shared with me",
            createdAtMs: 4,
          },
        ],
      },
      0,
      portal,
    );
    openFolder(/^Shared with me \(FAKE Avery\)/);
    expect(
      screen.queryByRole("button", {
        name: humanText("Check for new documents"),
      }),
    ).toBeNull();
  });

  it.each(["busy", "portalBusy"] as const)(
    "retains the %s check disable contract inside Shared with me",
    (key) => {
      renderLibrary(linked, 0, portal, true, { [key]: true });
      openFolder(/^Shared with me/);
      const name =
        key === "portalBusy"
          ? "Clinic operation in progress…"
          : "Check for new documents";
      expect(
        screen.getByRole("button", { name: humanText(name) }),
      ).toBeDisabled();
    },
  );

  it("keeps a started check's result announcement after leaving Shared with me", async () => {
    let finish: (value: {
      added: number;
      refused: number;
      receiptsPending: number;
    }) => void = () => undefined;
    const checkDocuments = vi.fn(
      () =>
        new Promise((resolve) => {
          finish = resolve;
        }),
    );
    const { setNotice } = renderLibrary(linked, 0, {
      ...portal,
      checkDocuments,
    });
    openFolder(/^Shared with me/);
    fireEvent.click(
      screen.getByRole("button", {
        name: humanText("Check for new documents"),
      }),
    );
    expect(checkDocuments).toHaveBeenCalledExactlyOnceWith();
    openFolder(/^FAKE Letters/);
    finish({ added: 2, refused: 0, receiptsPending: 0 });
    await waitFor(() => expect(setNotice).toHaveBeenCalled());
    expect(visibleText(resolveText(setNotice.mock.calls.at(-1)![0]))).toContain(
      "New documents saved: 2.",
    );
    expect(
      screen.queryByRole("button", {
        name: humanText("Check for new documents"),
      }),
    ).toBeNull();
  });
});

describe("Audit history keeps Security's Hidden location", () => {
  it.each(["back", "persistent navigation"])(
    "keeps Shared with me after returning by %s",
    async (route) => {
      const shared: VaultSnapshot = {
        ...snapshot,
        sharedProfileId: "shared",
        profiles: [
          ...snapshot.profiles,
          { id: "shared", displayName: "Shared with me", createdAtMs: 2 },
        ],
        records: [
          {
            ...record("person-hidden", "FAKE person secret.pdf", []),
            hidden: { atMs: 2, reason: "patient" },
          },
          {
            ...record("shared-hidden", "FAKE shared secret.pdf", []),
            profileId: "shared",
            hidden: { atMs: 2, reason: "patient" },
          },
        ],
      };
      renderLibrary(shared);
      openFolder(/^Shared with me/);
      fireEvent.click(screen.getByRole("button", { name: "Security" }));
      expect(
        screen.getByRole("button", {
          name: humanText(/^Hidden 1 document Shared with me/),
        }),
      ).toBeVisible();
      fireEvent.click(screen.getByRole("button", { name: "Audit history" }));
      await screen.findByText("There are no history events.");
      fireEvent.click(
        screen.getByRole("button", {
          name: route === "back" ? /Back to Security/i : "Security",
        }),
      );
      const hidden = screen.getByRole("button", {
        name: humanText(/^Hidden 1 document Shared with me/),
      });
      if (route === "back")
        expect(
          screen.getByRole("button", { name: "Audit history" }),
        ).toHaveFocus();
      fireEvent.click(hidden);
      expect(
        screen.getByRole("article", {
          name: humanText("FAKE shared secret.pdf, hidden"),
        }),
      ).toBeVisible();
      expect(
        screen.queryByText("FAKE person secret.pdf"),
      ).not.toBeInTheDocument();
    },
  );
});

describe("VaultLibrary person dialogs (Ben, 29 Oct)", () => {
  // A status line reads out only text that changes while it is on the page,
  // and a dialog makes the page behind it inert: each result is given once
  // the dialog has closed.
  function watchNotices(setNotice: ReturnType<typeof vi.fn>) {
    const said: { text: string; dialogOpen: boolean }[] = [];
    setNotice.mockImplementation((notice) => {
      const text = humanValue(resolveText(notice));
      if (text)
        said.push({ text, dialogOpen: screen.queryByRole("dialog") !== null });
    });
    return said;
  }

  for (const dismissal of ["Cancel", "Escape"] as const) {
    it(`dismisses Edit details after a read-only recovery transition by ${dismissal}`, async () => {
      const shown: VaultSnapshot = {
        ...snapshot,
        profiles: [
          {
            ...snapshot.profiles[0],
            fullName: "FAKE Avery Example",
            birthDate: "1980-01-02",
          },
        ],
      };
      const updateProfileDetails = vi.fn().mockResolvedValue(undefined);
      const { rerenderSnapshot } = renderLibrary(shown, 0, {
        updateProfileDetails,
      });
      fireEvent.click(screen.getByRole("button", { name: "Security" }));
      const opener = screen.getByRole("button", {
        name: humanText("Edit details for FAKE Avery"),
      });
      opener.focus();
      fireEvent.click(opener);
      const dialog = screen.getByRole("dialog", {
        name: humanText("Edit details"),
      });
      expect(opener.closest("[inert]")).not.toBeNull();
      const line = opener.parentElement!.querySelector("span")!;
      const name = within(dialog).getByLabelText(
        humanText("Full name, as on clinic documents"),
      );
      fireEvent.change(name, { target: { value: "FAKE retained draft" } });
      rerenderSnapshot({ ...shown, recovery: "writeFailed" });
      expect(name).toHaveValue("FAKE retained draft");
      expect(name).toBeDisabled();
      expect(
        within(dialog).getByRole("button", { name: humanText("Save details") }),
      ).toBeDisabled();
      fireEvent.submit(dialog.querySelector("form")!);
      expect(updateProfileDetails).not.toHaveBeenCalled();
      const cancel = within(dialog).getByRole("button", {
        name: humanText("Cancel"),
      });
      expect(cancel).toBeEnabled();
      if (dismissal === "Cancel") fireEvent.click(cancel);
      else fireEvent.keyDown(document.body, { key: "Escape" });
      await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
      expect(opener.closest("[inert]")).toBeNull();
      expect(opener).toBeDisabled();
      expect(line).toHaveFocus();
      expect(updateProfileDetails).not.toHaveBeenCalled();
    });
  }

  it("says a person's details were saved once the Edit details dialog has closed", async () => {
    const updateProfileDetails = vi.fn().mockResolvedValue(undefined);
    const { setNotice } = renderLibrary(
      {
        ...snapshot,
        profiles: [
          {
            id: "profile-1",
            displayName: "FAKE Avery",
            createdAtMs: 1,
            fullName: "FAKE-EXAMPLE, Avery",
            birthDate: "1980-01-02",
          },
        ],
      },
      0,
      { updateProfileDetails },
    );
    const said = watchNotices(setNotice as ReturnType<typeof vi.fn>);
    fireEvent.click(screen.getByRole("button", { name: "Security" }));
    fireEvent.click(
      screen.getByRole("button", {
        name: humanText("Edit details for FAKE Avery"),
      }),
    );
    const dialog = screen.getByRole("dialog", {
      name: humanText("Edit details"),
    });
    fireEvent.click(
      within(dialog).getByRole("button", { name: humanText("Save details") }),
    );
    await vi.waitFor(() => expect(updateProfileDetails).toHaveBeenCalledOnce());
    await vi.waitFor(() =>
      expect(said).toEqual([
        { text: "Details for FAKE Avery saved.", dialogOpen: false },
      ]),
    );
  });

  it("says a profile was added once the Add profile dialog has closed", async () => {
    const createProfile = vi.fn().mockResolvedValue("profile-2");
    const { setNotice } = renderLibrary(snapshot, 0, { createProfile });
    const said = watchNotices(setNotice as ReturnType<typeof vi.fn>);
    fireEvent.click(screen.getByRole("button", { name: "Security" }));
    fireEvent.click(
      screen.getByRole("button", { name: humanText("Add profile") }),
    );
    const dialog = screen.getByRole("dialog", {
      name: humanText("Add profile"),
    });
    fireEvent.change(
      within(dialog).getByLabelText(humanText("New profile name")),
      { target: { value: "FAKE Riley" } },
    );
    fireEvent.click(
      within(dialog).getByRole("button", { name: humanText("Add profile") }),
    );
    await vi.waitFor(() => expect(createProfile).toHaveBeenCalledOnce());
    await vi.waitFor(() =>
      expect(said).toEqual([
        { text: "FAKE Riley was added.", dialogOpen: false },
      ]),
    );
  });

  it("holds a profile's result while Link another clinic, opened at once, is on screen (#145)", async () => {
    // A linked clinic (FAKE), so Security's clinic panel offers Link another
    // clinic.
    const linked: VaultSnapshot = {
      ...snapshot,
      portalLinkingEnabled: true,
      portalLinks: [
        {
          id: "fake-link",
          portalBase: "https://portal.example.test/patient",
          deviceName: "myCarlos on Windows",
          profileId: null,
          clinicName: "FAKE Clinic",
          fingerprints: [],
          incomplete: false,
          deviceKeyId: "fake-device",
          deviceFingerprint: "11".repeat(32),
          approvalRequested: true,
          clinicApproved: true,
        },
      ],
    };
    let added: (id: string) => void = () => {};
    const createProfile = vi.fn(
      () =>
        new Promise<string>((resolve) => {
          added = resolve;
        }),
    );
    const { setNotice } = renderLibrary(linked, 0, {
      createProfile,
      connectPortal: vi.fn(),
      checkDocuments: vi
        .fn()
        .mockResolvedValue({ added: 0, refused: 0, receiptsPending: 0 }),
    });
    const said = watchNotices(setNotice as ReturnType<typeof vi.fn>);
    fireEvent.click(screen.getByRole("button", { name: "Security" }));
    fireEvent.click(
      screen.getByRole("button", { name: humanText("Add profile") }),
    );
    const dialog = screen.getByRole("dialog", {
      name: humanText("Add profile"),
    });
    fireEvent.change(
      within(dialog).getByLabelText(humanText("New profile name")),
      { target: { value: "FAKE Riley" } },
    );
    fireEvent.click(
      within(dialog).getByRole("button", { name: humanText("Add profile") }),
    );
    await vi.waitFor(() => expect(createProfile).toHaveBeenCalledOnce());
    vi.useFakeTimers();
    try {
      await act(async () => added("profile-2"));
      expect(screen.queryByRole("dialog")).toBeNull();
      // Link another clinic opens before the result is due.
      await act(async () => {
        fireEvent.click(
          screen.getByRole("button", {
            name: humanText("Link another clinic"),
          }),
        );
      });
      const clinic = screen.getByRole("dialog", {
        name: humanText("Link another clinic"),
      });
      await act(async () => vi.advanceTimersByTime(ANNOUNCE_DELAY_MS * 2));
      // Not said while it is open: the page behind it, with the status
      // line, is inert.
      expect(said).toEqual([]);
      await act(async () => {
        fireEvent.click(
          within(clinic).getByRole("button", { name: humanText("Cancel") }),
        );
      });
      expect(screen.queryByRole("dialog")).toBeNull();
      await act(async () => vi.advanceTimersByTime(ANNOUNCE_DELAY_MS));
      expect(said).toEqual([
        { text: "FAKE Riley was added.", dialogOpen: false },
      ]);
    } finally {
      vi.useRealTimers();
    }
  });
});

describe("VaultLibrary for a screen reader (#121)", () => {
  afterEach(() => setLocaleOverride(null));

  /** Lets the page's next animation frames run: the heading takes the focus
   * in one. */
  const nextFrames = () =>
    new Promise<void>((resolve) =>
      requestAnimationFrame(() => requestAnimationFrame(() => resolve())),
    );
  const heading = () => screen.getByRole("heading", { level: 1 });

  it("takes the focus to the new place's heading when the reader opens one, by key or by pointer", async () => {
    const user = userEvent.setup();
    // The library opens after a pointer press, so #111's recovery on entry
    // (keyboard users only) leaves the focus alone.
    document.body.dispatchEvent(
      new PointerEvent("pointerdown", { bubbles: true }),
    );
    renderLibrary();
    const sidebar = screen.getByRole("navigation", {
      name: humanText("Record library"),
    });
    await nextFrames();
    // Not when the library first shows.
    expect(heading()).not.toHaveFocus();
    // From the sidebar, by key: the heading then says where the reader is.
    within(sidebar)
      .getByRole("button", { name: humanText(/^FAKE Letters/) })
      .focus();
    await user.keyboard("{Enter}");
    expect(heading()).toHaveHumanTextContent("FAKE Letters");
    await vi.waitFor(() => expect(heading()).toHaveFocus());
    // From a folder in the page, by pointer: the same (Ben's D128).
    await user.click(
      screen.getByRole("button", {
        name: humanText(
          translate("en", "library.folder.open", { name: "FAKE 2025 Letters" }),
        ),
      }),
    );
    expect(heading()).toHaveHumanTextContent("FAKE 2025 Letters");
    await vi.waitFor(() => expect(heading()).toHaveFocus());
    // From the path, back to the top level.
    within(document.querySelector(".native-profile-row") as HTMLElement)
      .getByRole("button", { name: humanText("My records") })
      .focus();
    await user.keyboard("{Enter}");
    expect(heading()).toHaveHumanTextContent("My records");
    await vi.waitFor(() => expect(heading()).toHaveFocus());
    // Choosing the place already open leaves the focus where it is.
    const myRecords = within(sidebar).getByRole("button", {
      name: humanText(/^My records/),
    });
    myRecords.focus();
    await user.keyboard("{Enter}");
    await nextFrames();
    expect(myRecords).toHaveFocus();
    // Shared with me is a place too.
    await user.click(
      within(sidebar).getByRole("button", {
        name: humanText(/^Shared with me/),
      }),
    );
    expect(heading()).toHaveHumanTextContent("Shared with me");
    await vi.waitFor(() => expect(heading()).toHaveFocus());
  });

  it("describes the heading with the place and what it holds", () => {
    renderLibrary();
    expect(heading()).toHaveHumanAccessibleDescription(
      "In My records: 1 folder, 0 documents.",
    );
    fireEvent.click(
      screen.getByRole("button", {
        name: humanText(
          translate("en", "library.folder.open", { name: "FAKE Letters" }),
        ),
      }),
    );
    expect(heading()).toHaveHumanAccessibleDescription(
      "In My records / FAKE Letters: 1 folder, 0 documents.",
    );
    fireEvent.click(
      screen.getByRole("button", {
        name: humanText(
          translate("en", "library.folder.open", { name: "FAKE 2025 Letters" }),
        ),
      }),
    );
    expect(heading()).toHaveHumanAccessibleDescription(
      "In My records / FAKE Letters / FAKE 2025 Letters: 1 folder, 0 documents.",
    );
    // While a search is on, the line that counts what was found.
    fireEvent.change(screen.getByRole("searchbox"), {
      target: { value: "FAKE June" },
    });
    expect(heading()).toHaveHumanAccessibleDescription(/found$/);
    fireEvent.change(screen.getByRole("searchbox"), { target: { value: "" } });
    fireEvent.click(
      within(
        screen.getByRole("navigation", { name: humanText("Record library") }),
      ).getByRole("button", { name: humanText(/^Shared with me/) }),
    );
    expect(heading()).toHaveHumanAccessibleDescription(
      "In Shared with me: 0 documents.",
    );
  });

  it("takes the focus to the heading of another person's folder opened from the sidebar, by key or by pointer", async () => {
    const user = userEvent.setup();
    const twoPeople: VaultSnapshot = {
      ...snapshot,
      profiles: [
        { id: "profile-1", displayName: "FAKE Avery", createdAtMs: 1 },
        { id: "profile-2", displayName: "FAKE Blake", createdAtMs: 2 },
      ],
    };
    renderLibrary(twoPeople);
    const sidebar = screen.getByRole("navigation", {
      name: humanText("Record library"),
    });
    const person = (name: string) =>
      within(sidebar).getByRole("button", {
        name: humanText(new RegExp(`^${name}`)),
      });
    // Blake's records first; then one of Avery's folders: the person changes,
    // then the folder opens, and only then does the heading take focus.
    await user.click(person("FAKE Blake"));
    await vi.waitFor(() => expect(heading()).toHaveFocus());
    await user.click(person("FAKE Avery"));
    await vi.waitFor(() => expect(heading()).toHaveFocus());
    person("FAKE 2025 Letters").focus();
    await user.keyboard("{Enter}");
    expect(heading()).toHaveHumanTextContent("FAKE 2025 Letters");
    await vi.waitFor(() => expect(heading()).toHaveFocus());
    await user.click(person("FAKE Blake"));
    await vi.waitFor(() =>
      expect(heading()).toHaveHumanTextContent("FAKE Blake"),
    );
    await user.click(person("FAKE Avery"));
    await vi.waitFor(() => expect(heading()).toHaveFocus());
    await user.click(person("FAKE June Letters"));
    expect(heading()).toHaveHumanTextContent("FAKE June Letters");
    await vi.waitFor(() => expect(heading()).toHaveFocus());
  });

  it("keeps the page behind Rename from a screen reader until Rename closes", async () => {
    renderLibrary();
    fireEvent.click(
      screen.getByRole("button", {
        name: humanText("Rename folder FAKE Letters"),
      }),
    );
    const dialog = await screen.findByRole("dialog", {
      name: humanText("Rename folder"),
    });
    // All a screen reader can reach is in the dialog (or holds it, as the
    // window does).
    for (const role of [
      "banner",
      "button",
      "group",
      "heading",
      "main",
      "navigation",
      "note",
      "region",
      "textbox",
    ] as const)
      for (const element of screen.queryAllByRole(role))
        if (!element.contains(dialog))
          expect(dialog, `${role}: ${element.textContent}`).toContainElement(
            element,
          );
    expect(screen.queryByRole("main")).toBeNull();
    expect(
      screen.queryByRole("button", { name: humanText("Lock now") }),
    ).toBeNull();
    fireEvent.click(
      within(dialog).getByRole("button", { name: humanText("Cancel") }),
    );
    await vi.waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
    expect(screen.getByRole("main")).toBeVisible();
    expect(
      screen.getByRole("button", { name: humanText("Lock now") }),
    ).toBeVisible();
    expect(
      screen.getByRole("navigation", { name: humanText("Record library") }),
    ).toBeVisible();
    expect(screen.getByRole("note")).toBeVisible();
  });

  it("holds news for the polite line while Rename is open, and reads it out once Rename closes", async () => {
    const { setSharedNew } = renderLibrary();
    const polite = () =>
      document.querySelector('.native-vault-page > [aria-live="polite"]')!;
    const added = translate("en", "interface.notice.sharedAdded", {
      count: 2,
    });
    fireEvent.click(
      screen.getByRole("button", {
        name: humanText("Rename folder FAKE Letters"),
      }),
    );
    const dialog = await screen.findByRole("dialog", {
      name: humanText("Rename folder"),
    });
    setSharedNew(2);
    await nextFrames();
    // Not hidden, which would lose it, and unchanged while the dialog is open.
    expect(polite()).not.toHaveAttribute("aria-hidden");
    expect(polite()).toHaveTextContent("");
    fireEvent.click(
      within(dialog).getByRole("button", { name: humanText("Cancel") }),
    );
    // Not as Rename closes, while focus returning is read out, but a moment
    // after.
    expect(screen.queryByRole("dialog")).toBeNull();
    expect(polite()).toHaveTextContent("");
    await vi.waitFor(() => expect(polite()).toHaveHumanTextContent(added));
  });

  it.each(LOCALES)(
    "names the window's lock button by the words it shows, and shows the sort label, in %s",
    (locale) => {
      setLocaleOverride(locale);
      renderLibrary();
      const lockNow = translate(locale, "security.lockNow");
      const titlebar = within(
        document.querySelector(".titlebar") as HTMLElement,
      );
      const lock = titlebar.getByRole("button", {
        name: (name) => visibleText(name) === visibleText(lockNow),
      });
      // The Notifications bell is beside it, named in the same language.
      expect(
        titlebar.getByRole("button", {
          name: (name) =>
            visibleText(name).startsWith(
              visibleText(translate(locale, "notificationsPage.bell")),
            ),
        }),
      ).toBeVisible();
      // WCAG 2.5.3: the button shows exactly the words it is named by, so
      // saying "click" and what it shows works by voice. The vault's state is
      // shown beside it in the pill, as text, not as part of the button (#149).
      expect(lock).toHaveHumanAccessibleName(lockNow);
      expect(lock).toHaveHumanTextContent(lockNow);
      const pill = document.querySelector(
        ".titlebar .native-lock-pill",
      ) as HTMLElement;
      expect(pill).toHaveHumanTextContent(
        `${translate(locale, "library.lock.unlocked")} · ${lockNow}`,
      );
      // Sort is a menu button that names its choice: "Sort by: Newest first" in this language.
      const label = translate(locale, "interface.VaultLibrary.sortBy");
      const sortButton = screen.getByRole("button", {
        name: new RegExp(`^${label.replace(/[.*+?^${}()|[\]\\]/g, "\\$&")}`),
      });
      expect(sortButton).toBeVisible();
      expect(sortButton).toHaveAttribute("aria-haspopup", "menu");
    },
  );
});

describe("reading aid button in document details", () => {
  const readingAid = {
    deliveryId: "aid-1",
    language: "en",
    reviewedAtMs: 1_792_450_680_000,
    notice: { version: "carlos-5537-en-1", heading: "FAKE", body: "FAKE" },
    overview: "FAKE overview.",
    points: [],
  };
  const openDetails = (name: string) => {
    fireEvent.click(
      screen.getByRole("button", { name: humanText(`Details for ${name}`) }),
    );
    return screen.getByRole("dialog", { name: humanText(name) });
  };

  it("appears beside Read for a PDF delivery that has an aid", () => {
    renderLibrary({
      ...snapshot,
      records: [{ ...record("with-aid", "FAKE Result.pdf", []), readingAid }],
    });
    const details = openDetails("FAKE Result.pdf");
    expect(
      within(details).getByRole("button", { name: humanText("Read") }),
    ).toBeVisible();
    expect(
      within(details).getByRole("button", {
        name: humanText("Read the reading aid"),
      }),
    ).toBeVisible();
  });

  it("is absent for a PDF without an aid", () => {
    renderLibrary({
      ...snapshot,
      records: [record("no-aid", "FAKE Plain.pdf", [])],
    });
    const details = openDetails("FAKE Plain.pdf");
    expect(
      within(details).getByRole("button", { name: humanText("Read") }),
    ).toBeVisible();
    expect(
      within(details).queryByRole("button", {
        name: humanText("Read the reading aid"),
      }),
    ).toBeNull();
  });

  it("is absent wherever Read is absent, even when an aid is filed", () => {
    renderLibrary({
      ...snapshot,
      records: [
        {
          ...record("not-pdf", "FAKE Notes.txt", []),
          mediaType: "text/plain",
          readingAid,
        },
      ],
    });
    const details = openDetails("FAKE Notes.txt");
    expect(
      within(details).queryByRole("button", { name: humanText("Read") }),
    ).toBeNull();
    expect(
      within(details).queryByRole("button", {
        name: humanText("Read the reading aid"),
      }),
    ).toBeNull();
  });
});

describe("the AI helper's notice before the reader's first Summary", () => {
  // A real 1 x 1 PNG, drawn here, so the reader's page loads. FAKE text.
  const png = () => {
    const canvas = document.createElement("canvas");
    canvas.width = canvas.height = 1;
    return canvas.toDataURL("image/png");
  };
  const pageText = "FAKE letter. Potassium 5.4 mmol/L, a little high.";

  async function openReader(status: ModelStatus) {
    const { bridge } = renderLibrary({
      ...snapshot,
      records: [record("letter", "FAKE Letter.pdf", [])],
    });
    const native = bridge as unknown as Record<
      string,
      ReturnType<typeof vi.fn>
    >;
    native.aiModelStatus.mockResolvedValue(status);
    Object.assign(native, {
      viewPage: vi.fn(async () => ({
        pageCount: 1,
        width: 800,
        height: 1035,
        image: png(),
        text: pageText,
      })),
      cancelView: vi.fn().mockResolvedValue(undefined),
      documentText: vi.fn(async () => fakeDocumentText([pageText])),
      cancelDocumentText: vi.fn().mockResolvedValue(undefined),
      aiSummarize: vi.fn(async () => ({
        sentences: [
          {
            text: "FAKE: the potassium is a little high.",
            quote: "Potassium 5.4 mmol/L",
          },
        ],
        model: FAKE_MODEL,
        lastPage: 0,
        lastPageCut: false,
        keptId: "FAKE-kept-1",
      })),
      aiExplain: vi.fn(async () => ({
        text: "FAKE explanation.",
        model: FAKE_MODEL,
        keptId: "FAKE-kept-2",
      })),
    });
    fireEvent.click(
      screen.getByRole("button", {
        name: humanText("Details for FAKE Letter.pdf"),
      }),
    );
    fireEvent.click(
      within(
        screen.getByRole("dialog", { name: humanText("FAKE Letter.pdf") }),
      ).getByRole("button", { name: humanText("Read") }),
    );
    const picture = await screen.findByRole("img", {
      name: humanText(/Page 1 of 1/),
    });
    const reader = picture.closest<HTMLElement>('[role="dialog"]');
    if (!reader) throw new Error("the reader is a dialog");
    return { native, reader };
  }
  const notice = () =>
    screen.queryByRole("dialog", { name: humanText("About the AI helper") });

  it("is offered in the reader's Summary before any summary exists, opens by keyboard and gives the focus back (#355)", async () => {
    const { reader } = await openReader({
      state: "installed",
      model: FAKE_MODEL,
    });
    fireEvent.click(
      within(reader).getByRole("button", { name: humanText("Summary") }),
    );
    // The first time in a session the notice comes before the panel: continue past it.
    const first = await screen.findByRole("dialog", {
      name: humanText("About the AI helper"),
    });
    await waitFor(() =>
      expect(
        within(first).getByRole("button", { name: humanText("Continue") }),
      ).toHaveFocus(),
    );
    fireEvent.click(
      within(first).getByRole("button", { name: humanText("Continue") }),
    );
    // In the Summary section: its heading, the privacy paragraph and the button, with no
    // summary shown yet.
    const panel = await screen.findByRole("region", {
      name: humanText("Summary in plain words"),
    });
    expect(
      within(panel).getByRole("heading", {
        name: humanText("About the AI helper"),
      }),
    ).toBeInTheDocument();
    expect(panel).toHaveTextContent("never sends your documents");
    const about = within(panel).getByRole("button", {
      name: humanText("About the AI helper"),
    });
    about.focus();
    const user = userEvent.setup();
    await user.keyboard("{Enter}");
    const shown = await screen.findByRole("dialog", {
      name: humanText("About the AI helper"),
    });
    await user.keyboard("{Escape}");
    await waitFor(() => expect(notice()).toBeNull());
    await waitFor(() => expect(about).toHaveFocus());
    expect(shown).not.toBeInTheDocument();
  });

  it("comes first when a model is there, and nothing reaches the model before it closes", async () => {
    const { native, reader } = await openReader({
      state: "installed",
      model: FAKE_MODEL,
    });
    fireEvent.click(
      within(reader).getByRole("button", { name: humanText("Summary") }),
    );
    const shown = await screen.findByRole("dialog", {
      name: humanText("About the AI helper"),
    });
    // The model runs on this computer: the notice says what it does here,
    // and that its answers are kept in the vault (#212).
    expect(shown).toHaveTextContent("here on this device");
    expect(shown).toHaveTextContent("The AI on this device");
    expect(shown).toHaveTextContent("saved in the vault, encrypted");
    // Its effects run after the status answer: wait for the focus to move.
    await waitFor(() =>
      expect(
        within(shown).getByRole("button", { name: humanText("Continue") }),
      ).toHaveFocus(),
    );
    // Nothing is read, and nothing reaches the model, while it is open.
    expect(native.documentText).not.toHaveBeenCalled();
    expect(native.aiSummarize).not.toHaveBeenCalled();
    expect(
      screen.queryByRole("region", {
        name: humanText("Summary in plain words"),
      }),
    ).toBeNull();

    fireEvent.click(
      within(shown).getByRole("button", { name: humanText("Continue") }),
    );
    expect(notice()).toBeNull();
    expect(
      await screen.findByText(
        humanText("FAKE: the potassium is a little high."),
      ),
    ).toBeVisible();
    expect(native.aiSummarize).toHaveBeenCalledTimes(1);
    // Asked to keep it for this document, with its text read's ticket.
    expect(native.aiSummarize).toHaveBeenCalledWith(
      [{ index: 0, text: pageText }],
      "en",
      { recordId: expect.any(String), ticket: expect.any(String) },
      undefined,
      // The reader's progress listener, for the progress bar.
      expect.any(Function),
    );
    await waitFor(() =>
      expect(native.saveAiResult).toHaveBeenCalledWith(
        expect.any(String),
        "FAKE-kept-1",
        expect.any(Array),
      ),
    );

    // Once a session: Explain opens at once.
    fireEvent.click(
      within(reader).getByRole("button", { name: humanText("Explain a term") }),
    );
    expect(
      await screen.findByRole("region", { name: humanText("Explain a term") }),
    ).toBeVisible();
    expect(notice()).toBeNull();
  });

  it("comes first for Explain too, before any term is sent", async () => {
    const { native, reader } = await openReader({
      state: "installed",
      model: FAKE_MODEL,
    });
    fireEvent.click(
      within(reader).getByRole("button", { name: humanText("Explain a term") }),
    );
    const shown = await screen.findByRole("dialog", {
      name: humanText("About the AI helper"),
    });
    expect(
      screen.queryByRole("region", { name: humanText("Explain a term") }),
    ).toBeNull();
    fireEvent.click(
      within(shown).getByRole("button", { name: humanText("Continue") }),
    );
    const panel = await screen.findByRole("region", {
      name: humanText("Explain a term"),
    });
    fireEvent.change(within(panel).getByRole("textbox"), {
      target: { value: "potassium" },
    });
    fireEvent.click(
      within(panel).getByRole("button", { name: humanText("Explain") }),
    );
    expect(
      await within(panel).findByText(humanText("FAKE explanation.")),
    ).toBeVisible();
    expect(native.aiExplain).toHaveBeenCalledTimes(1);
  });

  it("still gives the device's text before the first Summary when only the export's was seen", async () => {
    const { native, reader } = await openReader({
      state: "installed",
      model: FAKE_MODEL,
    });
    // Seen from the AI helper section (#355) while the model's status could
    // not be read: the export's text only.
    fireEvent.click(
      within(reader).getByRole("button", { name: humanText("Close") }),
    );
    fireEvent.click(
      screen.getByRole("button", { name: humanText("AI helper") }),
    );
    const aboutAi = await screen.findByRole("button", {
      name: humanText("About the AI helper"),
    });
    // The AI helper section has read the status by now: the next read fails.
    await waitFor(() => expect(native.aiModelStatus).toHaveBeenCalled());
    native.aiModelStatus.mockRejectedValueOnce(new Error("FAKE: no status"));
    fireEvent.click(aboutAi);
    const shareOnly = await screen.findByRole("dialog", {
      name: humanText("About the AI helper"),
    });
    expect(shareOnly).not.toHaveTextContent("The AI on this device");
    fireEvent.click(
      within(shareOnly).getByRole("button", { name: humanText("Close") }),
    );
    expect(notice()).toBeNull();

    // The first Summary still waits for the device's text.
    fireEvent.click(
      // The sidebar's entry carries the count of documents in it.
      screen.getByRole("button", { name: humanText(/^My records/) }),
    );
    fireEvent.click(
      await screen.findByRole("button", {
        name: humanText("Details for FAKE Letter.pdf"),
      }),
    );
    fireEvent.click(
      within(
        screen.getByRole("dialog", { name: humanText("FAKE Letter.pdf") }),
      ).getByRole("button", { name: humanText("Read") }),
    );
    const picture = await screen.findByRole("img", {
      name: humanText(/Page 1 of 1/),
    });
    const again = picture.closest<HTMLElement>('[role="dialog"]');
    if (!again) throw new Error("the reader is a dialog");
    fireEvent.click(
      within(again).getByRole("button", { name: humanText("Summary") }),
    );
    const device = await screen.findByRole("dialog", {
      name: humanText("About the AI helper"),
    });
    expect(device).toHaveTextContent("The AI on this device");
    expect(native.aiSummarize).not.toHaveBeenCalled();
  });

  it("reads the reader's text and the preview's under ids of their own, and each closing cancels only its own", async () => {
    const { native, reader } = await openReader({
      state: "installed",
      model: FAKE_MODEL,
    });
    const reading = () => new Promise<never>(() => undefined);
    native.documentText.mockImplementation(reading);
    Object.assign(native, {
      recordKnownDetails: vi.fn().mockResolvedValue({
        names: [],
        birthDates: [],
        doctorNames: [],
        clinicNames: [],
      }),
    });
    fireEvent.click(
      within(reader).getByRole("button", { name: humanText("Summary") }),
    );
    const shown = await screen.findByRole("dialog", {
      name: humanText("About the AI helper"),
    });
    fireEvent.click(
      within(shown).getByRole("button", { name: humanText("Continue") }),
    );
    await waitFor(() => expect(native.documentText).toHaveBeenCalledTimes(1));
    const readerRead = native.documentText.mock.calls[0][1] as string;
    fireEvent.click(
      within(reader).getByRole("button", { name: humanText("Close") }),
    );
    expect(native.cancelDocumentText).toHaveBeenCalledTimes(1);
    expect(native.cancelDocumentText).toHaveBeenLastCalledWith(readerRead);

    // The preview: a read of its own, and its own cancel.
    fireEvent.click(
      screen.getByRole("button", {
        name: humanText("Details for FAKE Letter.pdf"),
      }),
    );
    fireEvent.click(
      within(
        screen.getByRole("dialog", { name: humanText("FAKE Letter.pdf") }),
      ).getByRole("button", { name: humanText("Prepare text for an AI…") }),
    );
    const preview = await screen.findByRole("dialog", {
      name: humanText("Text with identifying details removed"),
    });
    await waitFor(() => expect(native.documentText).toHaveBeenCalledTimes(2));
    const previewRead = native.documentText.mock.calls[1][1] as string;
    expect(previewRead).toMatch(/^[0-9a-f-]{36}$/);
    expect(previewRead).not.toBe(readerRead);
    fireEvent.click(
      within(preview).getByRole("button", { name: humanText("Close") }),
    );
    expect(native.cancelDocumentText).toHaveBeenCalledTimes(2);
    expect(native.cancelDocumentText).toHaveBeenLastCalledWith(previewRead);
  });

  it("is not shown with no model: the panel says so, and nothing is read", async () => {
    const { native, reader } = await openReader({ state: "notInstalled" });
    fireEvent.click(
      within(reader).getByRole("button", { name: humanText("Summary") }),
    );
    const panel = await screen.findByRole("region", {
      name: humanText("Summary in plain words"),
    });
    expect(
      await within(panel).findByText(
        humanText("The AI helper isn't on this device yet"),
      ),
    ).toBeVisible();
    expect(notice()).toBeNull();
    expect(native.documentText).not.toHaveBeenCalled();
    expect(native.aiSummarize).not.toHaveBeenCalled();
  });
});

describe("the New marker", () => {
  const clinicRecord = (
    id: string,
    name: string,
    extra: Partial<VaultRecord> = {},
  ): VaultRecord => ({
    ...record(id, name, []),
    clinicId: "clinic-one",
    clinicName: "FAKE Clinic One",
    verifiedClinicName: "FAKE Clinic One",
    newMarkerEligible: true,
    ...extra,
  });
  const withRecords = (records: VaultRecord[]): VaultSnapshot => ({
    ...snapshot,
    records,
  });
  // The names of the document buttons in the list, as a reader hears them.
  const listedNames = () =>
    [...document.querySelectorAll(".record-open")].map((button) =>
      visibleText(computeAccessibleName(button)).replace(/ ,/g, ","),
    );
  const stripHeading = () =>
    screen.queryByRole("heading", {
      level: 2,
      name: humanText(/ new from your /),
    });
  const politeLine = () =>
    document.querySelector<HTMLElement>('p.sr-only[aria-live="polite"]')!;

  afterEach(() => {
    setLocaleOverride(null);
  });

  it("does not present uncertain documents as New or Cleared and can retry marker verification", async () => {
    const user = userEvent.setup();
    const unavailable = {
      ...withRecords([
        clinicRecord("new", "FAKE New.pdf", { isNew: true }),
        clinicRecord("seen", "FAKE Seen.pdf"),
      ]),
      newMarkerAvailable: false,
      recoveryKeySetAtMs: 1,
      backupReminder: { savedDay: dayOf(Date.now()) },
    };
    const available = { ...unavailable, newMarkerAvailable: true };
    const refresh = vi.fn().mockResolvedValue(available);
    const { rerenderSnapshot } = renderLibrary(
      unavailable,
      0,
      {},
      true,
      {},
      { refresh },
    );

    expect(document.querySelectorAll(".new-tag")).toHaveLength(0);
    expect(listedNames()).toEqual(["FAKE New.pdf", "FAKE Seen.pdf"]);
    openNotifications();
    expect(screen.getByRole("alert")).toHaveHumanTextContent(
      "myCarlos couldn't verify which clinic documents are new. Try again to check.",
    );
    expect(
      screen.queryByRole("region", { name: humanText("New from your clinic") }),
    ).toBeNull();
    expect(screen.queryByText("Nothing is waiting.")).toBeNull();
    const retry = screen.getByRole("button", { name: "Try again" });
    expect(retry).toBeEnabled();

    await user.click(retry);
    await waitFor(() => expect(refresh).toHaveBeenCalledTimes(1));
    rerenderSnapshot(available);
    await waitFor(() => expect(screen.queryByRole("alert")).toBeNull());
    expect(
      screen.getByRole("region", { name: humanText("New from your clinic") }),
    ).toBeVisible();
    await waitFor(() =>
      expect(screen.getByRole("heading", { level: 1 })).toHaveFocus(),
    );
  });

  it("keeps the warning when a retry returns a stale available snapshot", async () => {
    const user = userEvent.setup();
    let finishRefresh: (value: VaultSnapshot) => void = () => undefined;
    const unavailable = {
      ...withRecords([clinicRecord("new", "FAKE New.pdf", { isNew: true })]),
      newMarkerAvailable: false,
      recoveryKeySetAtMs: 1,
      backupReminder: { savedDay: dayOf(Date.now()) },
    };
    const refresh = vi.fn(
      () =>
        new Promise<VaultSnapshot>((resolve) => {
          finishRefresh = resolve;
        }),
    );
    const { rerenderSnapshot } = renderLibrary(
      unavailable,
      0,
      {},
      true,
      {},
      { refresh },
    );
    openNotifications();
    const heading = screen.getByRole("heading", {
      level: 1,
      name: humanText("Notifications"),
    });
    const focus = vi.spyOn(heading, "focus");
    await user.click(screen.getByRole("button", { name: "Try again" }));
    await waitFor(() => expect(refresh).toHaveBeenCalledTimes(1));

    const newerUnavailable = {
      ...unavailable,
      capture: {
        ...unavailable.capture,
        sequence: unavailable.capture.sequence + 2,
      },
    };
    const staleAvailable = {
      ...unavailable,
      newMarkerAvailable: true,
      capture: {
        ...unavailable.capture,
        sequence: unavailable.capture.sequence + 1,
      },
    };
    rerenderSnapshot(newerUnavailable);
    focus.mockClear();
    await act(async () => {
      finishRefresh(staleAvailable);
      await Promise.resolve();
    });
    await act(
      () =>
        new Promise<void>((resolve) =>
          window.requestAnimationFrame(() => resolve()),
        ),
    );

    expect(screen.getByRole("alert")).toBeVisible();
    expect(screen.getByRole("button", { name: "Try again" })).toBeEnabled();
    expect(focus).not.toHaveBeenCalled();
    focus.mockRestore();
  });

  it("keeps a failed retry visible and available to try again", async () => {
    const user = userEvent.setup();
    const unavailable = {
      ...withRecords([clinicRecord("new", "FAKE New.pdf", { isNew: true })]),
      newMarkerAvailable: false,
      recoveryKeySetAtMs: 1,
      backupReminder: { savedDay: dayOf(Date.now()) },
    };
    const refresh = vi
      .fn()
      .mockRejectedValue(new Error("FAKE: history could not be checked"));
    const { setNotice } = renderLibrary(
      unavailable,
      0,
      {},
      true,
      {},
      { refresh },
    );
    openNotifications();
    await user.click(screen.getByRole("button", { name: "Try again" }));

    await waitFor(() => expect(setNotice).toHaveBeenCalled());
    expect(screen.getByRole("alert")).toBeVisible();
    expect(screen.getByRole("button", { name: "Try again" })).toBeEnabled();
  });

  it("does not move focus back to Notifications when a retry finishes after leaving it", async () => {
    const user = userEvent.setup();
    let finishRefresh: (value: VaultSnapshot) => void = () => undefined;
    const unavailable = {
      ...withRecords([clinicRecord("new", "FAKE New.pdf", { isNew: true })]),
      newMarkerAvailable: false,
      recoveryKeySetAtMs: 1,
      backupReminder: { savedDay: dayOf(Date.now()) },
    };
    const available = { ...unavailable, newMarkerAvailable: true };
    const refresh = vi.fn(
      () =>
        new Promise<VaultSnapshot>((resolve) => {
          finishRefresh = resolve;
        }),
    );
    const { rerenderSnapshot } = renderLibrary(
      unavailable,
      0,
      {},
      true,
      {},
      { refresh },
    );
    openNotifications();
    await user.click(screen.getByRole("button", { name: "Try again" }));
    await user.click(
      screen.getByRole("button", { name: humanText("Back to your documents") }),
    );
    const recordsHeading = screen.getByRole("heading", { level: 1 });
    const focus = vi.spyOn(recordsHeading, "focus");
    // Leave focus somewhere that remains on the page so the normal page focus fallback cannot
    // account for a heading focus after the async retry completes.
    bellButton().focus();
    focus.mockClear();

    await act(async () => {
      finishRefresh(available);
      await Promise.resolve();
    });
    rerenderSnapshot(available);
    await act(
      () =>
        new Promise<void>((resolve) =>
          window.requestAnimationFrame(() => resolve()),
        ),
    );

    expect(focus).not.toHaveBeenCalled();
    expect(screen.queryByRole("heading", { name: "Notifications" })).toBeNull();
    focus.mockRestore();
  });

  it("does not focus the Records heading if navigation happens before the retry focus frame", async () => {
    const user = userEvent.setup();
    let finishRefresh: (value: VaultSnapshot) => void = () => undefined;
    const focusFrames: FrameRequestCallback[] = [];
    const unavailable = {
      ...withRecords([clinicRecord("new", "FAKE New.pdf", { isNew: true })]),
      newMarkerAvailable: false,
      recoveryKeySetAtMs: 1,
      backupReminder: { savedDay: dayOf(Date.now()) },
    };
    const available = { ...unavailable, newMarkerAvailable: true };
    const refresh = vi.fn(
      () =>
        new Promise<VaultSnapshot>((resolve) => {
          finishRefresh = resolve;
        }),
    );
    const { rerenderSnapshot } = renderLibrary(
      unavailable,
      0,
      {},
      true,
      {},
      { refresh },
    );
    openNotifications();
    await user.click(screen.getByRole("button", { name: "Try again" }));
    await waitFor(() => expect(refresh).toHaveBeenCalledTimes(1));
    const requestFrame = vi
      .spyOn(window, "requestAnimationFrame")
      .mockImplementation((callback) => {
        focusFrames.push(callback);
        return 1;
      });

    await act(async () => {
      finishRefresh(available);
      await Promise.resolve();
    });
    const previousFrames = focusFrames.length;
    rerenderSnapshot(available);
    await waitFor(() =>
      expect(focusFrames.length).toBeGreaterThan(previousFrames),
    );
    const retryFocusFrame = focusFrames.at(-1)!;
    await user.click(
      screen.getByRole("button", { name: humanText("Back to your documents") }),
    );
    const recordsHeading = screen.getByRole("heading", { level: 1 });
    const focus = vi.spyOn(recordsHeading, "focus");

    await act(() => retryFocusFrame(0));

    const recordsHeadingFocusCount = focus.mock.calls.length;
    focus.mockRestore();
    requestFrame.mockRestore();
    expect(recordsHeadingFocusCount).toBe(0);
  });

  it("does not update focus after the library unmounts during a retry", async () => {
    const user = userEvent.setup();
    let finishRefresh: (value: VaultSnapshot) => void = () => undefined;
    const unavailable = {
      ...withRecords([clinicRecord("new", "FAKE New.pdf", { isNew: true })]),
      newMarkerAvailable: false,
      recoveryKeySetAtMs: 1,
      backupReminder: { savedDay: dayOf(Date.now()) },
    };
    const refresh = vi.fn(
      () =>
        new Promise<VaultSnapshot>((resolve) => {
          finishRefresh = resolve;
        }),
    );
    const { unmount } = renderLibrary(
      unavailable,
      0,
      {},
      true,
      {},
      { refresh },
    );
    openNotifications();
    const heading = screen.getByRole("heading", {
      level: 1,
      name: humanText("Notifications"),
    });
    const focus = vi.spyOn(heading, "focus");
    await user.click(screen.getByRole("button", { name: "Try again" }));
    unmount();

    await act(async () => {
      finishRefresh({ ...unavailable, newMarkerAvailable: true });
      await Promise.resolve();
    });
    await act(
      () =>
        new Promise<void>((resolve) =>
          window.requestAnimationFrame(() => resolve()),
        ),
    );

    expect(focus).not.toHaveBeenCalled();
    focus.mockRestore();
  });

  it("counts the new clinic documents, tags only those rows, and ends their names with New", () => {
    renderLibrary(
      withRecords([
        clinicRecord("a", "FAKE Blood test.pdf", { isNew: true }),
        clinicRecord("b", "FAKE X-ray.pdf", { isNew: true }),
        clinicRecord("c", "FAKE Old letter.pdf"),
        // Hidden documents are never new, whatever they say.
        clinicRecord("d", "FAKE Hidden.pdf", {
          isNew: true,
          hidden: { atMs: 1, reason: "patient" },
        }),
      ]),
    );
    expect(
      screen.getByRole("button", { name: /^FAKE Blood test\.pdf ?, New$/ }),
    ).toBeVisible();
    expect(
      screen.getByRole("button", { name: /^FAKE X-ray\.pdf ?, New$/ }),
    ).toBeVisible();
    // The old one is not tagged, and its name is just its own.
    expect(
      screen.getByRole("button", { name: humanText("FAKE Old letter.pdf") }),
    ).toBeVisible();
    expect(document.querySelectorAll(".new-tag")).toHaveLength(2);
    // The count is not above the list any more: it is on the Notifications page.
    expect(stripHeading()).toBeNull();
    openNotifications();
    // On the page: one row per new document; the hidden one and the old one are not there.
    const region = screen.getByRole("region", {
      name: humanText("New from your clinic"),
    });
    expect(
      [...region.querySelectorAll("li strong")].map((name) => name.textContent),
    ).toEqual(["FAKE Blood test.pdf", "FAKE X-ray.pdf"]);
    // The bell carries a number only: no clinic's name, no document's name.
    expect(bellButton().textContent).not.toMatch(/FAKE/);
  });

  it("says clinics when the new documents come from more than one", () => {
    renderLibrary(
      withRecords([
        clinicRecord("a", "FAKE A.pdf", { isNew: true }),
        clinicRecord("b", "FAKE B.pdf", {
          isNew: true,
          clinicId: "clinic-two",
          clinicName: "FAKE Clinic One",
        }),
      ]),
    );
    // The strip comes back above the list while it shows only the new documents.
    openNotifications();
    fireEvent.click(
      screen.getByRole("button", { name: humanText(/^Show them/) }),
    );
    expect(stripHeading()).toHaveHumanTextContent("2 new from your clinics");
  });

  it("shows no strip and no tag when nothing is new, and the page says nothing is waiting", () => {
    // The recovery key is set and a recent backup exists, so no reminder waits either.
    renderLibrary({
      ...withRecords([clinicRecord("c", "FAKE Old letter.pdf")]),
      recoveryKeySetAtMs: 1,
      backupReminder: { savedDay: dayOf(Date.now()) },
    });
    expect(stripHeading()).toBeNull();
    expect(document.querySelector(".new-tag")).toBeNull();
    expect(bellName()).toBe("Notifications");
    openNotifications();
    expect(stripHeading()).toBeNull();
    expect(screen.getByText("Nothing is waiting.")).toBeVisible();
  });

  it("Show them lists only the new documents, wherever they are filed, and Show all documents comes back", async () => {
    const user = userEvent.setup();
    renderLibrary({
      ...snapshot,
      records: [
        clinicRecord("a", "FAKE New in a folder.pdf", {
          isNew: true,
          folderIds: ["letters"],
          importedAtMs: 1,
        }),
        clinicRecord("b", "FAKE New at the top.pdf", {
          isNew: true,
          clinicId: "clinic-two",
          clinicName: "FAKE Clinic Two",
          importedAtMs: 2,
        }),
        clinicRecord("c", "FAKE Old at the top.pdf"),
      ],
    });
    expect(listedNames()).toEqual([
      "FAKE New at the top.pdf, New",
      "FAKE Old at the top.pdf",
    ]);
    search("Search everything in My records", "no matching document");
    await user.selectOptions(
      screen.getByRole("combobox", { name: humanText("Clinic") }),
      "clinic-one",
    );
    expect(listedNames()).toEqual([]);
    // "Show them" is on the Notifications page; it leaves for the list with the filter on.
    openNotifications();
    await user.click(
      screen.getByRole("button", { name: humanText(/^Show them/) }),
    );
    expect(
      screen.getByRole("searchbox", {
        name: humanText("Search everything in My records"),
      }),
    ).toHaveValue("");
    expect(
      screen.getByRole("combobox", { name: humanText("Clinic") }),
    ).toHaveValue("");
    expect(screen.getByText("Showing only the new documents.")).toBeVisible();
    expect(listedNames()).toEqual([
      "FAKE New at the top.pdf, New",
      "FAKE New in a folder.pdf, New",
    ]);
    await user.click(
      screen.getByRole("button", { name: humanText("Show all documents") }),
    );
    await waitFor(() =>
      expect(screen.getByRole("heading", { level: 1 })).toHaveFocus(),
    );
    expect(listedNames()).toEqual([
      "FAKE New at the top.pdf, New",
      "FAKE Old at the top.pdf",
    ]);
  });

  it("opening a new document marks that one seen; looking at the list or opening an old one marks nothing", async () => {
    const user = userEvent.setup();
    const markSeen = vi.fn().mockResolvedValue(undefined);
    const canvas = document.createElement("canvas");
    canvas.width = canvas.height = 1;
    renderLibrary(
      withRecords([
        clinicRecord("a", "FAKE New.pdf", { isNew: true }),
        clinicRecord("b", "FAKE Old.pdf"),
        clinicRecord("c", "FAKE Newer.pdf", { isNew: true }),
      ]),
      0,
      {
        markSeen,
        viewPage: vi.fn().mockResolvedValue({
          pageCount: 1,
          width: 1,
          height: 1,
          image: canvas.toDataURL("image/png"),
          text: "FAKE",
        }),
        cancelView: vi.fn().mockResolvedValue(undefined),
      },
    );
    // Looking at the list clears nothing.
    expect(listedNames()).toHaveLength(3);
    expect(markSeen).not.toHaveBeenCalled();
    await user.click(
      screen.getByRole("button", { name: humanText("FAKE Old.pdf") }),
    );
    expect(markSeen).not.toHaveBeenCalled();
    await user.click(
      within(screen.getByRole("dialog")).getByRole("button", {
        name: humanText("Close document details"),
      }),
    );
    await user.click(
      screen.getByRole("button", { name: /^FAKE New\.pdf ?, New$/ }),
    );
    await waitFor(() => expect(markSeen).toHaveBeenCalledOnce());
    expect(markSeen).toHaveBeenCalledWith(["a"]);
    await user.click(
      within(screen.getByRole("dialog")).getByRole("button", {
        name: humanText("Read"),
      }),
    );
    expect(markSeen).toHaveBeenCalledOnce();
    await user.click(
      within(screen.getByRole("dialog")).getByRole("button", {
        name: humanText("Close"),
      }),
    );
    await user.click(
      screen.getByRole("button", { name: /^FAKE New\.pdf ?, New$/ }),
    );
    expect(markSeen).toHaveBeenCalledOnce();
    await user.click(
      within(screen.getByRole("dialog")).getByRole("button", {
        name: humanText("Close document details"),
      }),
    );
    await user.click(
      screen.getByRole("button", { name: /^FAKE Newer\.pdf ?, New$/ }),
    );
    await waitFor(() => expect(markSeen).toHaveBeenCalledTimes(2));
    expect(markSeen).toHaveBeenLastCalledWith(["c"]);
  });

  it("can retry marking a document seen after the first request fails", async () => {
    const user = userEvent.setup();
    const markSeen = vi
      .fn()
      .mockRejectedValueOnce({ message: "FAKE mark-seen failure" })
      .mockResolvedValue(undefined);
    const { setNotice } = renderLibrary(
      withRecords([clinicRecord("retry", "FAKE Retry.pdf", { isNew: true })]),
      0,
      { markSeen },
    );
    const documentButton = screen.getByRole("button", {
      name: /^FAKE Retry\.pdf ?, New$/,
    });
    await user.click(documentButton);
    await waitFor(() => expect(markSeen).toHaveBeenCalledOnce());
    await waitFor(() =>
      expect(
        setNotice.mock.calls.map(([notice]) => resolveText(notice)),
      ).toContain("FAKE mark-seen failure"),
    );
    await user.click(
      within(screen.getByRole("dialog")).getByRole("button", {
        name: humanText("Close document details"),
      }),
    );
    await user.click(documentButton);
    await waitFor(() => expect(markSeen).toHaveBeenCalledTimes(2));
    expect(markSeen).toHaveBeenLastCalledWith(["retry"]);
  });

  it("reports a failed refresh after marking a document seen and retries on reopening", async () => {
    const user = userEvent.setup();
    const markSeen = vi.fn().mockResolvedValue(undefined);
    const seen = withRecords([clinicRecord("retry-refresh", "FAKE Retry.pdf")]);
    const refreshFailure =
      "myCarlos marked this document as seen, but couldn't refresh the list. Its New label may remain; open it again to refresh.";
    const refresh = vi
      .fn()
      .mockRejectedValueOnce(new Error("FAKE snapshot refresh failure"))
      .mockResolvedValue(seen);
    const { setNotice, rerenderSnapshot } = renderLibrary(
      withRecords([
        clinicRecord("retry-refresh", "FAKE Retry.pdf", { isNew: true }),
      ]),
      0,
      { markSeen },
      true,
      {},
      { refresh },
    );
    const documentButton = screen.getByRole("button", {
      name: /^FAKE Retry\.pdf ?, New$/,
    });

    await user.click(documentButton);
    await waitFor(() => expect(markSeen).toHaveBeenCalledOnce());
    await waitFor(() =>
      expect(
        setNotice.mock.calls.map(([notice]) => resolveText(notice)),
      ).toContain(refreshFailure),
    );
    expect(listedNames()).toEqual(["FAKE Retry.pdf, New"]);
    await user.click(
      within(screen.getByRole("dialog")).getByRole("button", {
        name: humanText("Close document details"),
      }),
    );
    await user.click(documentButton);

    await waitFor(() => expect(refresh).toHaveBeenCalledTimes(2));
    expect(markSeen).toHaveBeenCalledOnce();
    rerenderSnapshot(seen, refreshFailure);
    await waitFor(() => expect(listedNames()).toEqual(["FAKE Retry.pdf"]));
    await waitFor(() => expect(setNotice).toHaveBeenLastCalledWith(""));
  });

  it("reports the stale New label when a successful refresh is discarded or leaves it unchanged", async () => {
    const user = userEvent.setup();
    const markSeen = vi.fn().mockResolvedValue(undefined);
    const current = withRecords([
      clinicRecord("stale-refresh", "FAKE Stale.pdf", { isNew: true }),
    ]);
    const refresh = vi.fn().mockResolvedValue(current);
    const { setNotice } = renderLibrary(
      current,
      0,
      { markSeen },
      true,
      {},
      { refresh },
    );

    await user.click(
      screen.getByRole("button", { name: /^FAKE Stale\.pdf ?, New$/ }),
    );
    await waitFor(() => expect(markSeen).toHaveBeenCalledOnce());
    await waitFor(() => expect(refresh).toHaveBeenCalledOnce());
    await waitFor(() =>
      expect(
        setNotice.mock.calls.map(([notice]) => resolveText(notice)),
      ).toContain(
        "myCarlos marked this document as seen, but couldn't refresh the list. Its New label may remain; open it again to refresh.",
      ),
    );
    expect(listedNames()).toEqual(["FAKE Stale.pdf, New"]);
  });

  it("does not refresh after the library unmounts while mark-seen is pending", async () => {
    const user = userEvent.setup();
    let finishMarkSeen: (() => void) | undefined;
    const markSeen = vi.fn(
      () =>
        new Promise<void>((resolve) => {
          finishMarkSeen = resolve;
        }),
    );
    const refresh = vi.fn().mockResolvedValue(snapshot);
    const { unmount } = renderLibrary(
      withRecords([
        clinicRecord("unmounted-mark", "FAKE Unmounted.pdf", { isNew: true }),
      ]),
      0,
      { markSeen },
      true,
      {},
      { refresh },
    );

    await user.click(
      screen.getByRole("button", {
        name: /^FAKE Unmounted\.pdf ?, New$/,
      }),
    );
    await waitFor(() => expect(markSeen).toHaveBeenCalledOnce());
    unmount();
    await act(async () => {
      finishMarkSeen?.();
      await Promise.resolve();
    });

    expect(refresh).not.toHaveBeenCalled();
  });

  it("Clear all asks the vault to mark every one seen, and the page's heading takes the focus", async () => {
    const user = userEvent.setup();
    const markAllSeen = vi.fn().mockResolvedValue(undefined);
    const view = renderLibrary(
      withRecords([
        clinicRecord("a", "FAKE New.pdf", { isNew: true }),
        clinicRecord("b", "FAKE Newer.pdf", { isNew: true }),
      ]),
      0,
      { markAllSeen },
    );
    openNotifications();
    await user.click(
      screen.getByRole("button", { name: humanText("Clear all") }),
    );
    expect(markAllSeen).toHaveBeenCalledOnce();
    // The vault's answer: nothing is new any more, and the group leaves the page.
    view.rerenderSnapshot(
      withRecords([
        clinicRecord("a", "FAKE New.pdf"),
        clinicRecord("b", "FAKE Newer.pdf"),
      ]),
    );
    expect(
      screen.queryByRole("region", { name: humanText("New from your clinic") }),
    ).toBeNull();
    await waitFor(() =>
      expect(screen.getByRole("heading", { level: 1 })).toHaveFocus(),
    );
  });

  it("Mark all as seen on the strip above the filtered list still asks the vault", async () => {
    const user = userEvent.setup();
    const markAllSeen = vi.fn().mockResolvedValue(undefined);
    renderLibrary(
      withRecords([clinicRecord("a", "FAKE New.pdf", { isNew: true })]),
      0,
      { markAllSeen },
    );
    openNotifications();
    await user.click(
      screen.getByRole("button", { name: humanText(/^Show them/) }),
    );
    await user.click(
      screen.getByRole("button", { name: humanText(/^Mark all as seen/) }),
    );
    expect(markAllSeen).toHaveBeenCalledOnce();
  });

  it("says a rise in the count politely and once, and says nothing at unlock or on a fall", () => {
    const one = clinicRecord("a", "FAKE One.pdf", { isNew: true });
    const two = clinicRecord("b", "FAKE Two.pdf", { isNew: true });
    const view = renderLibrary(withRecords([one]));
    // The count the vault opened with is not announced.
    expect(politeLine()).toHaveTextContent("");
    view.rerenderSnapshot(withRecords([one, two]));
    return waitFor(() =>
      expect(politeLine()).toHaveHumanTextContent("2 new from your clinic"),
    ).then(() => {
      // A fall (a document opened) does not say anything new.
      view.rerenderSnapshot(withRecords([{ ...one, isNew: false }, two]));
      expect(politeLine()).toHaveHumanTextContent("2 new from your clinic");
    });
  });

  it.each(LOCALES)(
    "uses %s for the strip, the tag and the buttons",
    (locale) => {
      setLocaleOverride(locale);
      renderLibrary(
        withRecords([clinicRecord("a", "FAKE New.pdf", { isNew: true })]),
      );
      // The tag is on the list; the strip is on the Notifications page.
      expect(
        screen.getByText(
          humanText(translate(locale, "interface.VaultLibrary.newTag")),
        ),
      ).toBeVisible();
      // The bell's name is in the language too, and carries the number its badge shows.
      const badge = bellButton(locale).querySelector(".native-bell-count");
      expect(bellName(locale)).toBe(
        visibleText(
          translate(locale, "notificationsPage.bellWaiting", {
            count: Number(badge?.textContent),
          }),
        ),
      );
      openNotifications(locale);
      expect(
        screen.getByRole("heading", {
          level: 1,
          name: humanText(translate(locale, "notificationsPage.title")),
        }),
      ).toBeVisible();
      expect(
        screen.getByRole("heading", {
          level: 2,
          name: humanText(translate(locale, "notificationsPage.newFromClinic")),
        }),
      ).toBeVisible();
      for (const key of [
        "notificationsPage.open",
        "notificationsPage.clear",
        "interface.clinicNew.showThem",
      ] as const)
        expect(
          screen.getByRole("button", {
            name: (name) =>
              visibleText(name).startsWith(visibleText(translate(locale, key))),
          }),
        ).toBeVisible();
    },
  );
});

// The backup reminder lives on the Notifications page: every case below opens it after rendering,
// so "the note is not there" is checked on the page where it would be, not on the list.
const renderLibraryList = renderLibrary;
describe("backup reminder", () => {
  const renderLibrary = (...args: Parameters<typeof renderLibraryList>) => {
    const view = renderLibraryList(...args);
    openNotifications();
    return view;
  };
  const DAY = 24 * 60 * 60 * 1000;
  const withDocuments = (
    count = 1,
    backupReminder?: VaultSnapshot["backupReminder"],
    importedAtMs = 1,
  ): VaultSnapshot => ({
    ...snapshot,
    sharedProfileId: "FAKE-shared-for-backup-reminder",
    ...(backupReminder ? { backupReminder } : {}),
    records: Array.from({ length: count }, (_, index) => ({
      ...record(`FAKE-doc-${index}`, `FAKE Letter ${index}`, []),
      importedAtMs,
    })),
  });
  const note = () =>
    screen.queryByRole("note", { name: humanText("Backup reminder") });
  // The patient's own calendar day, as the native side keeps the backup and snooze days.
  const today = dayOf(Date.now());
  // Noon of a local day, in the device's own zone.
  const noonOf = (day: number) =>
    day * DAY + new Date(day * DAY).getTimezoneOffset() * 60_000 + DAY / 2;

  it("does not greet the first import with the warning: one new document shows nothing, a week later or three documents show it", () => {
    renderLibrary(withDocuments(1, undefined, Date.now()));
    expect(note()).toBeNull();
    cleanup();
    renderLibrary(withDocuments(3, undefined, Date.now()));
    expect(note()).not.toBeNull();
    cleanup();
    renderLibrary(withDocuments(1, undefined, noonOf(today - 8)));
    expect(note()).not.toBeNull();
  });

  it("shows for a vault with documents and no backup, says plainly what a lost computer means, and offers the backup", () => {
    renderLibrary(withDocuments());
    expect(note()).toHaveHumanTextContent(
      "You have not made a myCarlos backup of this vault yet.",
    );
    expect(note()).toHaveHumanTextContent("you lose your vault");
    expect(
      within(note()!).getByRole("button", {
        name: humanText("Make an encrypted backup"),
      }),
    ).toBeVisible();
  });

  it("is not shown for an empty vault, or a recent whole backup", () => {
    renderLibrary(snapshot);
    expect(note()).toBeNull();
    cleanup();
    renderLibrary(withDocuments(1, { savedDay: today - 1 }));
    expect(note()).toBeNull();
  });

  it("Not now asks the native side to snooze it, refreshes, and keeps focus on the page heading", async () => {
    const snooze = vi.fn().mockResolvedValue(undefined);
    const { setNotice } = renderLibrary(withDocuments(), 0, {
      snoozeBackupReminder: snooze,
    });
    fireEvent.click(
      within(note()!).getByRole("button", { name: humanText("Not now") }),
    );
    await waitFor(() => expect(snooze).toHaveBeenCalledTimes(1));
    await waitFor(() => expect(setNotice).toHaveBeenCalled());
    expect(document.activeElement?.tagName).toBe("H1");
  });

  it("follows what the snapshot says: a snooze, an old backup, another vault or slot", () => {
    const view = renderLibrary(
      withDocuments(1, { snoozedUntilDay: today + 5 }),
    );
    expect(note()).toBeNull();
    // Another vault (or slot) has no backup: the note is back with no page reload.
    view.rerenderSnapshot(withDocuments(1, { savedDay: today - 40 }));
    expect(note()).toHaveHumanTextContent("Your last myCarlos backup was on");
    view.rerenderSnapshot(withDocuments(1, { savedDay: today - 1 }));
    expect(note()).toBeNull();
  });

  it("counts documents added after the backup's day, from their own dates", () => {
    renderLibrary(
      withDocuments(20, { savedDay: today - 2 }, noonOf(today - 1)),
    );
    expect(note()).toHaveHumanTextContent("20 documents have been added");
  });

  it("a backup that left the videos out does not satisfy it", () => {
    renderLibrary(withDocuments(1, { partialDay: today }));
    expect(note()).toHaveHumanTextContent("left your videos out");
  });

  it("Make an encrypted backup opens Security with the Save backup button focused", async () => {
    renderLibrary(withDocuments(), 0, {
      backupSize: vi.fn().mockResolvedValue({
        totalBytes: 10,
        withoutVideosBytes: 10,
        videoBytes: 0,
        videoCount: 0,
      }),
    });
    fireEvent.click(
      within(note()!).getByRole("button", {
        name: humanText("Make an encrypted backup"),
      }),
    );
    const save = await screen.findByRole("button", {
      name: humanText("Save encrypted backup…"),
    });
    await waitFor(() => expect(save).toHaveFocus());
  });
});

describe("VaultLibrary folder tools that are not a drag", () => {
  const keyboardMove = () => {
    // In the overhaul the keyboard move sits in the panel the "?" button opens under the search
    // (main's version of this test opened a closed disclosure): opened, as the patient would.
    fireEvent.click(
      screen.getByRole("button", { name: humanText("Help: this screen") }),
    );
    const panel = screen
      .getByRole("heading", {
        name: humanText("Move a folder with the keyboard"),
      })
      .closest("section") as HTMLElement;
    return {
      folder: within(panel).getByLabelText("Folder") as HTMLSelectElement,
      destination: within(panel).getByLabelText(
        "Destination",
      ) as HTMLSelectElement,
      move: within(panel).getByRole("button", { name: "Move folder" }),
    };
  };
  const optionNames = (select: HTMLSelectElement) =>
    [...select.options].map((option) => option.textContent);

  it("moves a folder to the destination chosen in the lists, and says so", async () => {
    const { bridge, setNotice } = renderLibrary();
    const { folder, destination, move } = keyboardMove();
    expect(move).toBeDisabled();
    fireEvent.change(folder, { target: { value: "letters-2025-june" } });
    fireEvent.change(destination, { target: { value: "letters" } });
    expect(move).toBeEnabled();
    fireEvent.click(move);
    await vi.waitFor(() =>
      expect(bridge.updateFolder).toHaveBeenCalledWith(
        "letters-2025-june",
        "letters",
        "FAKE June Letters",
      ),
    );
    await vi.waitFor(() =>
      expect(
        humanValue(setNotice.mock.calls.map(([notice]) => resolveText(notice))),
      ).toContain("FAKE June Letters moved."),
    );
  });

  it("moves a folder to the top of the person's records when no destination is chosen", async () => {
    const { bridge, setNotice } = renderLibrary();
    const { folder, move } = keyboardMove();
    fireEvent.change(folder, { target: { value: "letters-2025" } });
    fireEvent.click(move);
    await vi.waitFor(() =>
      expect(bridge.updateFolder).toHaveBeenCalledWith(
        "letters-2025",
        null,
        "FAKE 2025 Letters",
      ),
    );
    await vi.waitFor(() =>
      expect(
        humanValue(setNotice.mock.calls.map(([notice]) => resolveText(notice))),
      ).toContain("FAKE 2025 Letters moved."),
    );
  });

  it("offers no destination inside the chosen folder, and forgets a destination when the folder changes", () => {
    renderLibrary();
    const { folder, destination } = keyboardMove();
    fireEvent.change(folder, { target: { value: "letters" } });
    // Not itself, and not anything beneath it: only the top of the records is left.
    expect(optionNames(destination)).toEqual(["My records"]);
    fireEvent.change(folder, { target: { value: "letters-2025-june" } });
    expect(optionNames(destination)).toContain("FAKE Letters");
    expect(optionNames(destination)).not.toContain("FAKE June Letters");
    fireEvent.change(destination, { target: { value: "letters" } });
    expect(destination.value).toBe("letters");
    fireEvent.change(folder, { target: { value: "letters-2025" } });
    expect(destination.value).toBe("");
  });

  it("moves a folder to the top of the records by dropping it on the top of the records above the list", async () => {
    const { bridge, setNotice } = renderLibrary();
    const sidebar = screen.getByRole("navigation", {
      name: humanText("Record library"),
    });
    // The top of the records above the list (the person's own name when there is more than one
    // person), found as the patient finds it: a button by its name, outside the sidebar.
    const root = screen
      .getAllByRole("button", { name: "My records" })
      .find((button) => !sidebar.contains(button)) as HTMLElement;
    expect(root).toBeDefined();
    dragFolder(
      within(sidebar).getByRole("button", {
        name: humanText(/^FAKE June Letters/),
      }),
      root,
    );
    await vi.waitFor(() =>
      expect(bridge.updateFolder).toHaveBeenCalledWith(
        "letters-2025-june",
        null,
        "FAKE June Letters",
      ),
    );
    await vi.waitFor(() =>
      expect(
        humanValue(setNotice.mock.calls.map(([notice]) => resolveText(notice))),
      ).toContainEqual(
        expect.stringMatching(/^FAKE June Letters moved( to .+)?\.$/),
      ),
    );
  });

  it("renames the open folder from its heading", () => {
    renderLibrary();
    openFolder(/^FAKE Letters/);
    // In the overhaul Rename is an item of the open folder's "…" menu beside its heading, not a
    // button of its own.
    fireEvent.click(headMenuItemNow("Rename folder"));
    expect(
      screen.getByRole("dialog", { name: humanText(/Rename/) }),
    ).toBeVisible();
    expect(screen.getByLabelText("Folder name")).toHaveValue("FAKE Letters");
  });
});

describe("VaultLibrary Add a video, in the Add file dialog (#490)", () => {
  const addApi = (over: Partial<AddVideoApi> = {}): AddVideoApi => ({
    canAdd: true,
    start: vi.fn().mockResolvedValue(undefined),
    // Main's one picker hands a picked video over here.
    addPicked: vi.fn().mockResolvedValue(undefined),
    cancel: vi.fn(),
    reset: vi.fn(),
    working: false,
    cancelling: false,
    progress: null,
    outcome: null,
    ...over,
  });
  const library = (extra: Partial<ComponentProps<typeof VaultLibrary>>) =>
    renderLibrary(snapshot, 0, {}, true, {}, extra);

  // A video can use the same Import file action on platforms with the combined picker.
  const withPickers = (
    extra: Partial<ComponentProps<typeof VaultLibrary>>,
    pickers: Record<string, unknown> = {},
  ) =>
    renderLibrary(
      snapshot,
      0,
      {
        pickImportAny: vi.fn().mockResolvedValue(null),
        pickImportFiles: vi.fn().mockResolvedValue(null),
        ...pickers,
      },
      true,
      {},
      extra,
    );

  it("uses Import file for both pickers without a separate Add a video action", () => {
    for (const [extra, pickers] of [
      [{ addVideo: addApi(), cameraPlatform: "windows" }, {}],
      [{ addVideo: addApi(), cameraPlatform: null }, {}],
      [{ addVideo: addApi(), cameraPlatform: "ios" }, {}],
      [{ addVideo: addApi({ canAdd: false }), cameraPlatform: "windows" }, {}],
      [
        { addVideo: addApi(), cameraPlatform: "windows" },
        { pickImportAny: undefined },
      ],
    ] as const) {
      withPickers(extra, pickers);
      expect(queryAddChoice("Add a video")).toBeNull();
      expect(queryAddChoice("Import file")).not.toBeNull();
      cleanup();
    }
  });

  it("hands a picked video to the video import, in the person's top level or the open folder", async () => {
    const addVideo = addApi();
    const pickImportAny = vi
      .fn()
      .mockResolvedValue({ kind: "video", pickId: "pick-video" });
    withPickers({ addVideo, cameraPlatform: "windows" }, { pickImportAny });
    fireEvent.click(addChoiceNow("Import file"));
    await vi.waitFor(() =>
      expect(addVideo.addPicked).toHaveBeenLastCalledWith(
        "pick-video",
        "profile-1",
        [],
      ),
    );
    openFolder(/^FAKE Letters/);
    fireEvent.click(addChoiceNow("Import file"));
    await vi.waitFor(() =>
      expect(addVideo.addPicked).toHaveBeenLastCalledWith(
        "pick-video",
        "profile-1",
        ["letters"],
      ),
    );
    expect(addVideo.start).not.toHaveBeenCalled();
  });

  it("while a video is being added, keeps its label and opens the documents and pictures picker", async () => {
    const pickImportAny = vi.fn().mockResolvedValue(null);
    const pickImportFiles = vi.fn().mockResolvedValue(null);
    withPickers(
      { addVideo: addApi({ working: true }), cameraPlatform: "windows" },
      { pickImportAny, pickImportFiles },
    );
    const item = addChoiceNow("Import file");
    expect(item).toBeEnabled();
    fireEvent.click(item);
    await vi.waitFor(() => expect(pickImportFiles).toHaveBeenCalledOnce());
    expect(pickImportAny).not.toHaveBeenCalled();
  });

  it("gives the focus to the Add file button when the import ends, and takes none from a person who moved on", () => {
    const extra: Partial<ComponentProps<typeof VaultLibrary>> = {
      addVideo: addApi({ working: true }),
      cameraPlatform: "windows",
    };
    const { rerenderSnapshot } = library(extra);
    const cancel = document.querySelector<HTMLButtonElement>(
      ".add-video-status button",
    );
    expect(cancel).not.toBeNull();
    cancel!.focus();
    extra.addVideo = addApi({ working: false });
    rerenderSnapshot(snapshot);
    // Cancel left the page with the import: the focus did not drop to the page.
    const adds = screen.getAllByRole("button", {
      name: humanText("Add file"),
    });
    expect(adds).toContain(document.activeElement);

    // The same end, with the person already in the search box: it keeps the focus.
    extra.addVideo = addApi({ working: true });
    rerenderSnapshot(snapshot);
    const search = screen.getByRole("searchbox");
    search.focus();
    extra.addVideo = addApi({ working: false });
    rerenderSnapshot(snapshot);
    expect(search).toHaveFocus();
  });
});

// #579: the passphrase speed test is in development and evaluation builds only; the app says whether
// its build has it (runtime_info.speedTest), and Security shows the row only when it does. A browser
// run (no app to ask) goes by the build flags: DEV is on in these tests.
describe("VaultLibrary passphrase speed test row", () => {
  const speedButton = () =>
    screen.queryByRole("button", { name: humanText("Run speed test") });
  const openSecurity = () =>
    fireEvent.click(screen.getByRole("button", { name: "Security" }));

  it("hides the row in a release build, which says it has no speed test, even where the build flags would show it", async () => {
    const { bridge } = renderLibrary(snapshot, 0, {
      speedTestInBuild: vi.fn().mockResolvedValue(false),
    });
    openSecurity();
    await vi.waitFor(() => expect(bridge.speedTestInBuild).toHaveBeenCalled());
    expect(speedButton()).toBeNull();
  });

  it("shows the row once a development or evaluation build says it has the speed test", async () => {
    renderLibrary(snapshot, 0, {
      speedTestInBuild: vi.fn().mockResolvedValue(true),
    });
    openSecurity();
    await vi.waitFor(() => expect(speedButton()).not.toBeNull());
  });

  it("keeps the row hidden until the app has answered, and when it cannot be asked", async () => {
    let answer!: (value: boolean) => void;
    renderLibrary(snapshot, 0, {
      speedTestInBuild: vi.fn(
        () => new Promise<boolean>((resolve) => (answer = resolve)),
      ),
    });
    openSecurity();
    expect(speedButton()).toBeNull();
    answer(true);
    await vi.waitFor(() => expect(speedButton()).not.toBeNull());
    cleanup();
    let refuse!: (error: Error) => void;
    const speedTestInBuild = vi.fn(
      () => new Promise<boolean>((_, reject) => (refuse = reject)),
    );
    renderLibrary(snapshot, 0, { speedTestInBuild });
    openSecurity();
    expect(speedTestInBuild).toHaveBeenCalled();
    await act(async () => refuse(new Error("no app")));
    expect(speedButton()).toBeNull();
  });

  it("goes by the build flags when there is no app to ask (a browser run)", () => {
    renderLibrary();
    openSecurity();
    expect(speedButton()).not.toBeNull();
  });

  it("treats an app that does not say as the build flags do", async () => {
    renderLibrary(snapshot, 0, {
      speedTestInBuild: vi.fn().mockResolvedValue(null),
    });
    openSecurity();
    await vi.waitFor(() => expect(speedButton()).not.toBeNull());
  });
});

describe("the Notifications bell and page", () => {
  // Three documents (so the backup reminder is due), two of them new from a clinic, a person with no
  // full name yet (so the details reminder shows) and no recovery key: five things wait.
  const waiting = (): VaultSnapshot => ({
    ...snapshot,
    sharedProfileId: "FAKE-shared-for-bell",
    records: Array.from({ length: 3 }, (_, index) => ({
      ...record(`FAKE-bell-${index}`, `FAKE Letter ${index}.pdf`, []),
      importedAtMs: Date.now(),
      verifiedClinicName: "FAKE Clinic One",
      isNew: index < 2,
    })),
  });
  const extras = { updateProfileDetails: vi.fn().mockResolvedValue(undefined) };
  // The three reminders that used to sit above the list.
  const notes = () =>
    [
      screen.queryByRole("note", {
        name: humanText("Full name and date of birth"),
      }),
      screen.queryByRole("note", { name: humanText("Backup reminder") }),
    ].filter(Boolean);
  const stripRegion = () =>
    screen.queryByRole("region", { name: humanText(/ new from your clinic/) });

  afterEach(() => {
    setLocaleOverride(null);
  });

  it("keeps the head of the list short: no reminder, no warning and no strip above the documents", () => {
    renderLibrary(waiting(), 0, extras);
    expect(notes()).toHaveLength(0);
    expect(stripRegion()).toBeNull();
    expect(screen.queryByText(/No recovery key yet/)).toBeNull();
    // The documents themselves are right there, with their New tags.
    expect(document.querySelectorAll(".new-tag")).toHaveLength(2);
  });

  it("names the bell with the number of things waiting, and shows the same number as a badge", () => {
    renderLibrary(waiting(), 0, extras);
    // details reminder 1 + backup 1 + recovery key 1 + 2 new documents = 5
    expect(bellName()).toBe("Notifications, 5 waiting");
    expect(bellButton().querySelector(".native-bell-count")).toHaveTextContent(
      "5",
    );
  });

  it("is named just Notifications, with no badge, when nothing waits", () => {
    renderLibrary(
      {
        ...snapshot,
        recoveryKeySetAtMs: 1,
        backupReminder: { savedDay: dayOf(Date.now()) },
      },
      0,
      { updateProfileDetails: undefined },
    );
    expect(bellName()).toBe("Notifications");
    expect(bellButton().querySelector(".native-bell-count")).toBeNull();
  });

  it("opens a page with the heading in focus, every reminder under Needs you and each new document under New from your clinic", async () => {
    renderLibrary(waiting(), 0, extras);
    openNotifications();
    const heading = screen.getByRole("heading", {
      level: 1,
      name: humanText("Notifications"),
    });
    await waitFor(() => expect(heading).toHaveFocus());
    const group = screen.getByRole("region", { name: humanText("Needs you") });
    expect(
      within(group).getByRole("note", {
        name: humanText("Full name and date of birth"),
      }),
    ).toBeVisible();
    expect(
      within(group).getByRole("note", { name: humanText("Backup reminder") }),
    ).toBeVisible();
    expect(within(group).getByText(/No recovery key yet/)).toBeVisible();
    const fresh = screen.getByRole("region", {
      name: humanText("New from your clinic"),
    });
    // One row per new document, by name, with the day it was filed; the old one is not there.
    expect(
      [...fresh.querySelectorAll("li strong")].map((name) => name.textContent),
    ).toEqual(["FAKE Letter 0.pdf", "FAKE Letter 1.pdf"]);
    expect(within(fresh).getAllByText(/^Filed /)).toHaveLength(2);
    // The strip is not drawn on the page: its rows replace it.
    expect(stripRegion()).toBeNull();
    expect(bellButton()).toHaveAttribute("aria-current", "page");
  });

  it("returns focus to Notifications when recovery setup removes its reminder", async () => {
    const user = userEvent.setup();
    const key = "ABCD-EFGH-JKMN-PQRS-TVWX-YZ01-2345";
    const current = waiting();
    const saved = { ...current, recoveryKeySetAtMs: 1 };
    let applyRefresh: (next: VaultSnapshot) => void = () => {};
    const { rerenderSnapshot } = renderLibrary(
      current,
      0,
      {
        ...extras,
        beginRecoveryKey: vi.fn().mockResolvedValue(key),
        confirmRecoveryKey: vi.fn().mockResolvedValue(saved),
        recoveryKeyLabel: vi.fn().mockResolvedValue("7F3A"),
      },
      true,
      {},
      {
        refresh: async (known) => {
          if (known) applyRefresh(known);
          return known ?? current;
        },
      },
    );
    applyRefresh = rerenderSnapshot;
    openNotifications();
    const notifications = screen.getByRole("heading", {
      level: 1,
      name: humanText("Notifications"),
    });
    const needsYou = screen.getByRole("region", {
      name: humanText("Needs you"),
    });
    await user.click(
      within(needsYou).getByRole("button", {
        name: humanText("Set up recovery key"),
      }),
    );
    await user.type(
      screen.getByLabelText("Passphrase"),
      "river-azimuth-cobalt-sparrow-934",
    );
    await user.click(screen.getByRole("button", { name: "Continue" }));
    await user.click(
      screen.getByRole("button", { name: "Next: check your recovery key" }),
    );
    await user.type(screen.getByLabelText("Your recovery key"), key);
    await user.click(screen.getByRole("button", { name: "Check and save" }));
    await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
    await waitFor(() =>
      expect(screen.queryByText(/No recovery key yet/)).toBeNull(),
    );
    await waitFor(() => expect(notifications).toHaveFocus());
  });

  it("returns to the still-present setup button when recovery setup is canceled", async () => {
    const user = userEvent.setup();
    renderLibrary(waiting(), 0, {
      ...extras,
      cancelRecoveryKey: vi.fn().mockResolvedValue(undefined),
    });
    openNotifications();
    const setup = screen.getByRole("button", {
      name: humanText("Set up recovery key"),
    });
    await user.click(setup);
    await user.click(screen.getByRole("button", { name: "Cancel" }));
    await waitFor(() => expect(setup).toHaveFocus());
  });

  it("lowers the number when a reminder is put off, and the page says nothing waits once all are dealt with", async () => {
    const user = userEvent.setup();
    const view = renderLibrary(
      { ...waiting(), recoveryKeySetAtMs: 1 },
      0,
      extras,
    );
    expect(bellName()).toBe("Notifications, 4 waiting");
    openNotifications();
    // The details reminder's Not now: it leaves the page and the bell counts one fewer.
    await user.click(
      within(
        screen.getByRole("note", {
          name: humanText("Full name and date of birth"),
        }),
      ).getByRole("button", { name: humanText("Not now") }),
    );
    expect(bellName()).toBe("Notifications, 3 waiting");
    // The vault's answer once the documents are seen and a recent backup exists.
    view.rerenderSnapshot({
      ...snapshot,
      recoveryKeySetAtMs: 1,
      backupReminder: { savedDay: dayOf(Date.now()) },
    });
    expect(screen.getByText("Nothing is waiting.")).toBeVisible();
    expect(bellName()).toBe("Notifications");
  });

  it("goes back to the documents, and the bell goes back to not being the current page", async () => {
    const user = userEvent.setup();
    renderLibrary(waiting(), 0, extras);
    openNotifications();
    await user.click(
      screen.getByRole("button", { name: humanText(/Back to your documents/) }),
    );
    expect(bellButton()).not.toHaveAttribute("aria-current");
    expect(listedNamesOf()).toHaveLength(3);
  });

  it("Clear on a row marks that one document seen, and Clear all marks every one", async () => {
    const user = userEvent.setup();
    const markSeen = vi.fn().mockResolvedValue(undefined);
    const markAllSeen = vi.fn().mockResolvedValue(undefined);
    renderLibrary(waiting(), 0, { ...extras, markSeen, markAllSeen });
    openNotifications();
    await user.click(
      screen.getByRole("button", {
        name: humanText(/^Clear, FAKE Letter 1\.pdf/),
      }),
    );
    await waitFor(() => expect(markSeen).toHaveBeenCalledOnce());
    expect(markSeen).toHaveBeenCalledWith(["FAKE-bell-1"]);
    await user.click(
      screen.getByRole("button", { name: humanText("Clear all") }),
    );
    await waitFor(() => expect(markAllSeen).toHaveBeenCalledOnce());
  });

  it("offers Clear all only when more than one document is new", () => {
    renderLibrary(
      {
        ...waiting(),
        records: waiting().records.map((entry, index) => ({
          ...entry,
          isNew: index === 0,
        })),
      },
      0,
      extras,
    );
    openNotifications();
    expect(
      screen.queryByRole("button", { name: humanText("Clear all") }),
    ).toBeNull();
    expect(
      screen.getByRole("button", { name: humanText(/^Clear, FAKE Letter 0/) }),
    ).toBeVisible();
  });

  it("keeps the documents already seen in a closed Cleared list, newest first, each still openable", async () => {
    const user = userEvent.setup();
    const seen = (id: string, name: string, importedAtMs: number) => ({
      ...record(id, name, []),
      importedAtMs,
      verifiedClinicName: "FAKE Clinic One",
      newMarkerEligible: true,
    });
    renderLibrary(
      {
        ...snapshot,
        recoveryKeySetAtMs: 1,
        records: [
          seen("FAKE-old", "FAKE Older.pdf", Date.UTC(2026, 0, 2)),
          seen("FAKE-new", "FAKE Newer.pdf", Date.UTC(2026, 5, 2)),
          {
            ...record("FAKE-carried", "FAKE Carried.pdf", []),
            importedAtMs: Date.UTC(2026, 11, 2),
            verifiedClinicName: "FAKE Clinic One",
            newMarkerEligible: false,
          },
          {
            ...record("FAKE-unclassified", "FAKE Unclassified.pdf", []),
            importedAtMs: Date.UTC(2026, 11, 1),
            verifiedClinicName: "FAKE Clinic One",
          },
          // Not from a clinic: never a notification.
          { ...record("FAKE-own", "FAKE Own scan.pdf", []), importedAtMs: 9 },
        ],
      },
      0,
      { updateProfileDetails: undefined },
    );
    openNotifications();
    const cleared = document.querySelector<HTMLDetailsElement>(
      ".native-notifications-cleared",
    )!;
    expect(cleared.open).toBe(false);
    expect(
      [...cleared.querySelectorAll("li strong")].map(
        (name) => name.textContent,
      ),
    ).toEqual(["FAKE Newer.pdf", "FAKE Older.pdf"]);
    expect(cleared.textContent).not.toContain("FAKE Carried.pdf");
    expect(cleared.textContent).not.toContain("FAKE Unclassified.pdf");
    await user.click(within(cleared).getByText("Cleared"));
    await user.click(
      within(cleared).getByRole("button", {
        name: humanText(/^Open, FAKE Older\.pdf/),
      }),
    );
    expect(
      await screen.findByRole("dialog", { name: humanText(/FAKE Older\.pdf/) }),
    ).toBeVisible();
  });

  it("opens a new document filed under another person in that person's place", async () => {
    const user = userEvent.setup();
    renderLibrary(
      {
        ...snapshot,
        recoveryKeySetAtMs: 1,
        profiles: [
          ...snapshot.profiles,
          { id: "profile-2", displayName: "FAKE Blake", createdAtMs: 2 },
        ],
        records: [
          {
            ...record("FAKE-blake-1", "FAKE Blake's letter.pdf", []),
            profileId: "profile-2",
            importedAtMs: Date.now(),
            verifiedClinicName: "FAKE Clinic One",
            newMarkerEligible: true,
            isNew: true,
          },
        ],
      },
      0,
      { updateProfileDetails: undefined },
    );
    openNotifications();
    await user.click(
      screen.getByRole("button", {
        name: humanText(/^Open, FAKE Blake's letter\.pdf/),
      }),
    );
    expect(
      await screen.findByRole("dialog", {
        name: humanText(/FAKE Blake's letter\.pdf/),
      }),
    ).toBeVisible();
  });

  it("lists a put-off backup reminder under Cleared with the day it comes back", () => {
    const today = dayOf(Date.now());
    renderLibrary(
      {
        ...waiting(),
        recoveryKeySetAtMs: 1,
        backupReminder: { snoozedUntilDay: today + 3 },
      },
      0,
      { updateProfileDetails: undefined },
    );
    openNotifications();
    expect(
      screen.queryByRole("note", { name: humanText("Backup reminder") }),
    ).toBeNull();
    expect(
      document.querySelector(".native-notifications-cleared")!.textContent,
    ).toMatch(/Backup reminder: back on /);
  });
});

// The names of the document buttons in the list.
const listedNamesOf = () => [...document.querySelectorAll(".record-open")];

describe("a family member's top level is named as the sidebar names it (#713)", () => {
  const twoPeople: VaultSnapshot = {
    ...snapshot,
    profiles: [
      { id: "profile-1", displayName: "FAKE Avery", createdAtMs: 1 },
      { id: "profile-2", displayName: "FAKE Blake", createdAtMs: 2 },
    ],
    folders: [
      ...snapshot.folders,
      {
        id: "blake-letters",
        profileId: "profile-2",
        parentId: null,
        name: "FAKE School",
        createdAtMs: 1,
      },
      {
        id: "blake-report-cards",
        profileId: "profile-2",
        parentId: "blake-letters",
        name: "FAKE Report cards",
        createdAtMs: 1,
      },
    ],
    records: [
      {
        ...record("blake-1", "FAKE Blake note.pdf", []),
        profileId: "profile-2",
      },
    ],
  };
  const optionsOf = (select: HTMLElement) =>
    within(select)
      .getAllByRole("option")
      .map((option) => visibleText(option.textContent ?? ""));
  const sidebar = () =>
    screen.getByRole("navigation", { name: humanText("Record library") });
  const blakeRow = () =>
    within(sidebar()).getByRole("button", { name: humanText(/^FAKE Blake/) });
  const openBlake = () => fireEvent.click(blakeRow());

  it("in the notice when one of the person's folders moves to their top level", async () => {
    const { bridge, setNotice } = renderLibrary(twoPeople);
    openBlake();
    dragFolder(
      await within(sidebar()).findByRole("button", {
        name: humanText(/^FAKE Report cards/),
      }),
      blakeRow(),
    );
    await vi.waitFor(() =>
      expect(bridge.updateFolder).toHaveBeenCalledWith(
        "blake-report-cards",
        null,
        "FAKE Report cards",
      ),
    );
    await vi.waitFor(() =>
      expect(
        humanValue(setNotice.mock.calls.map(([notice]) => resolveText(notice))),
      ).toContain("FAKE Report cards moved to FAKE Blake."),
    );
  });

  it("in Move selected to, a folder's Destination and a document's details", async () => {
    renderLibrary(twoPeople);
    openBlake();
    fireEvent.click(
      await screen.findByRole("button", {
        name: humanText("Select FAKE Blake note.pdf"),
      }),
    );
    const moveSelected = screen.getByRole("combobox", {
      name: humanText("Move selected to"),
    });
    expect(optionsOf(moveSelected)[0]).toBe("FAKE Blake");
    expect(optionsOf(moveSelected)).not.toContain("My records");

    const details = (() => {
      fireEvent.click(
        screen.getByRole("button", {
          name: humanText("Details for FAKE Blake note.pdf"),
        }),
      );
      return screen.getByRole("dialog", {
        name: humanText("FAKE Blake note.pdf"),
      });
    })();
    // Where the document is: Blake's top level, by Blake's name; and so in Move to.
    const place = within(details).getByText(humanText("Folder"), {
      selector: "dt",
    }).parentElement!;
    expect(within(place).getByRole("definition")).toHaveHumanTextContent(
      "FAKE Blake",
    );
    expect(within(details).queryByText(humanText("My records"))).toBeNull();
    expect(
      within(details).getByRole("option", { name: humanText("FAKE Blake") }),
    ).toBeInTheDocument();
    fireEvent.click(
      within(details).getByRole("button", {
        name: humanText("Close document details"),
      }),
    );

    openFolder(/^FAKE School/);
    fireEvent.click(headMenuItemNow("Move folder…"));
    const panel = screen.getByRole("region", {
      name: humanText("Help with this screen"),
    });
    const destination = within(panel).getByLabelText(humanText("Destination"));
    expect(optionsOf(destination)[0]).toBe("FAKE Blake");
    expect(optionsOf(destination)).not.toContain("My records");
  });

  it("stays My records with one person", () => {
    renderLibrary({
      ...snapshot,
      records: [record("avery-1", "FAKE Avery note.pdf", [])],
    });
    fireEvent.click(
      screen.getByRole("button", {
        name: humanText("Select FAKE Avery note.pdf"),
      }),
    );
    expect(
      optionsOf(
        screen.getByRole("combobox", { name: humanText("Move selected to") }),
      )[0],
    ).toBe("My records");
  });
});
