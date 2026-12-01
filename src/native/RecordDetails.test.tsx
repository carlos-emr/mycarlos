import { act, fireEvent, render, screen, within } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { setLocaleOverride } from "../i18n";
import "../test/humanText"; // registers toHaveHumanTextContent (Fluent adds bidi isolates)
import type { VaultFolder, VaultRecord } from "../vault";
import type { MoveTarget } from "./MoveTargetSelect";
import { RecordDetails } from "./RecordDetails";

// FAKE names, dates and ids only.
beforeEach(() => act(() => setLocaleOverride("en")));
afterEach(() => act(() => setLocaleOverride(null)));

const folder = (id: string, name: string, profileId = "p1"): VaultFolder => ({
  id,
  profileId,
  parentId: null,
  name,
  createdAtMs: 1,
});

const record = (extra: Partial<VaultRecord> = {}): VaultRecord => ({
  id: "r1",
  profileId: "p1",
  folderIds: [],
  displayName: "FAKE letter.pdf",
  sourceLabel: "Manual import — unverified",
  mediaType: "application/pdf",
  plaintextSize: 2048,
  importedAtMs: 1_700_000_000_000,
  available: true,
  ...extra,
});

type Props = Partial<Parameters<typeof RecordDetails>[0]>;

function show(props: Props = {}) {
  const handlers = {
    onClose: vi.fn(),
    onRename: vi.fn(),
    onMove: vi.fn(() => Promise.resolve()),
    onHide: vi.fn(),
    onExport: vi.fn(),
  };
  render(
    <RecordDetails
      record={record()}
      folders={[folder("f1", "FAKE Letters"), folder("f2", "FAKE Results")]}
      busy={false}
      readOnly={false}
      unreadable={false}
      notice=""
      {...handlers}
      {...props}
    />,
  );
  return handlers;
}

const dialog = () => screen.getByRole("dialog");
const button = (name: string) => screen.getByRole("button", { name });
const absent = (name: string) =>
  expect(screen.queryByRole("button", { name })).not.toBeInTheDocument();

describe("the document details dialog", () => {
  it("closes on a press on the backdrop and not on a press inside the dialog", () => {
    const { onClose } = show();
    fireEvent.mouseDown(dialog());
    expect(onClose).not.toHaveBeenCalled();
    fireEvent.mouseDown(dialog().parentElement as HTMLElement);
    expect(onClose).toHaveBeenCalledTimes(1);
  });

  it("names the document and says where it is: a folder, or My records", () => {
    show({ record: record({ folderIds: ["f1", "f2", "gone"] }) });
    expect(
      screen.getByRole("heading", { name: "FAKE letter.pdf" }),
    ).toBeVisible();
    // Folders by name, in the record's order; an id with no folder is left out, not shown raw.
    expect(screen.getByText("FAKE Letters, FAKE Results")).toBeVisible();
  });

  it("says My records for a document in no folder, and Shared with me when it is not any person's", () => {
    const first = render(
      <RecordDetails
        record={record()}
        folders={[]}
        busy={false}
        readOnly={false}
        unreadable={false}
        notice=""
        onClose={vi.fn()}
        onRename={vi.fn()}
        onMove={vi.fn(() => Promise.resolve())}
        onHide={vi.fn()}
        onExport={vi.fn()}
      />,
    );
    const folderRow = () =>
      screen.getByText("Folder", { selector: "dt" }).nextElementSibling;
    expect(folderRow()).toHaveTextContent("My records");
    first.unmount();
    show({
      record: record({ profileId: "nobody" }),
      folders: [],
      moveTargets: [{ profileId: "p1", name: "FAKE Person", folders: [] }],
    });
    expect(folderRow()).toHaveTextContent("Shared with me");
  });

  it("says why a clinic document did not file itself, with the clinic's words", () => {
    show({
      record: record({
        clinicPatient: { name: "FAKE Other Person", birthDate: "1980-05-20" },
      }),
    });
    const row = screen.getByText("From the clinic", { selector: "dt" });
    expect(row.nextElementSibling).toHaveHumanTextContent(
      "FAKE Other Person, born 1980-05-20",
    );
  });

  it("shows no clinic row for an ordinary document", () => {
    show();
    expect(screen.queryByText("From the clinic")).not.toBeInTheDocument();
    expect(screen.queryByText("Service date")).not.toBeInTheDocument();
  });

  it("shows the clinic's service date as written, or says it was not recorded", () => {
    show({ record: record({ clinicServiceDate: "2026-03-04" }) });
    expect(
      screen.getByText("Service date", { selector: "dt" }).nextElementSibling,
    ).toHaveTextContent("2026-03-04");
  });

  it("says a service date was not recorded, rather than guessing one", () => {
    show({ record: record({ clinicServiceDate: "" }) });
    expect(
      screen.getByText("Service date", { selector: "dt" }).nextElementSibling,
    ).toHaveTextContent("Date not recorded");
  });
});

describe("a document whose file is missing", () => {
  it("is damaged when the vault's files were read and this one is missing", () => {
    show({ record: record({ available: false }) });
    expect(screen.getByRole("alert")).toHaveTextContent(
      "This document is damaged.",
    );
  });

  it("is only unavailable when the vault's files could not be read", () => {
    show({ record: record({ available: false }), unreadable: true });
    expect(screen.getByRole("alert")).toHaveTextContent(
      "This document is unavailable.",
    );
  });

  it("cannot be read, prepared for an AI or saved, but can still be renamed, moved and hidden", () => {
    show({
      record: record({ available: false }),
      onRead: vi.fn(),
      onAnonymize: vi.fn(),
    });
    expect(button("Read")).toBeDisabled();
    expect(button("Prepare text for an AI…")).toBeDisabled();
    expect(button("Save a copy to this device")).toBeDisabled();
    expect(button("Rename document")).toBeEnabled();
    expect(button("Hide")).toBeEnabled();
  });
});

describe("the buttons that depend on what this device can do", () => {
  it("offers only the actions it was given a handler for", () => {
    show();
    for (const name of [
      "Read",
      "Unlock…",
      "Play video",
      "View photo",
      "File under…",
      "Read the reading aid",
      "Prepare text for an AI…",
    ])
      absent(name);
    expect(button("Save a copy to this device")).toBeEnabled();
  });

  it("runs each action it offers", async () => {
    const user = userEvent.setup();
    const actions = {
      onRead: vi.fn(),
      onReadAid: vi.fn(),
      onAnonymize: vi.fn(),
      onViewPhoto: vi.fn(),
      onPlayVideo: vi.fn(),
      onUnlock: vi.fn(),
      onFileUnder: vi.fn(),
    };
    const handlers = show({ ...actions, locked: true });
    for (const [name, handler] of [
      ["Read", actions.onRead],
      ["Read the reading aid", actions.onReadAid],
      ["Prepare text for an AI…", actions.onAnonymize],
      ["View photo", actions.onViewPhoto],
      ["Play video", actions.onPlayVideo],
      ["Unlock…", actions.onUnlock],
      ["File under…", actions.onFileUnder],
    ] as const) {
      await user.click(button(name));
      expect(handler, name).toHaveBeenCalledTimes(1);
    }
    await user.click(button("Rename document"));
    await user.click(button("Hide"));
    await user.click(button("Save a copy to this device"));
    expect(handlers.onRename).toHaveBeenCalledTimes(1);
    expect(handlers.onHide).toHaveBeenCalledTimes(1);
    expect(handlers.onExport).toHaveBeenCalledTimes(1);
  });

  it("turns everything that changes the vault off while it is read-only, and keeps reading on", () => {
    show({
      readOnly: true,
      onRead: vi.fn(),
      onUnlock: vi.fn(),
      onFileUnder: vi.fn(),
      onViewPhoto: vi.fn(),
      onPlayVideo: vi.fn(),
      locked: true,
    });
    for (const name of [
      "Unlock…",
      "File under…",
      "Rename document",
      "Hide",
      "Move",
    ])
      expect(button(name), name).toBeDisabled();
    expect(screen.getByRole("combobox", { name: "Move to" })).toBeDisabled();
    for (const name of [
      "Read",
      "View photo",
      "Play video",
      "Save a copy to this device",
    ])
      expect(button(name), name).toBeEnabled();
  });

  it("turns every action off while another one is running", () => {
    show({
      busy: true,
      onRead: vi.fn(),
      onReadAid: vi.fn(),
      onViewPhoto: vi.fn(),
      onPlayVideo: vi.fn(),
      onFileUnder: vi.fn(),
    });
    for (const name of [
      "Read",
      "Read the reading aid",
      "View photo",
      "Play video",
      "File under…",
      "Rename document",
      "Hide",
      "Move",
      "Save a copy to this device",
    ])
      expect(button(name), name).toBeDisabled();
  });

  it("says how a locked document can be opened: by unlocking, or not on this device yet", () => {
    show({ locked: true, onUnlock: vi.fn() });
    expect(
      screen.getByText(/Unlock adds a copy that opens without it/),
    ).toBeVisible();
  });

  it("says a locked document cannot be opened on this device when it cannot be unlocked here", () => {
    show({ locked: true });
    expect(
      screen.getByText(
        "Locked with a password. myCarlos cannot open it on this device yet.",
      ),
    ).toBeVisible();
    absent("Unlock…");
  });

  it("shows the result of the last operation in the dialog", () => {
    show({ notice: "Moved to FAKE Letters." });
    expect(screen.getByRole("status")).toHaveTextContent(
      "Moved to FAKE Letters.",
    );
  });
});

describe("moving a document within one person's folders", () => {
  it("offers Move only once a different place is chosen, and moves to that folder", async () => {
    const user = userEvent.setup();
    const { onMove } = show();
    expect(button("Move")).toBeDisabled();
    await user.selectOptions(
      screen.getByRole("combobox", { name: "Move to" }),
      "f2",
    );
    expect(onMove).not.toHaveBeenCalled();
    await user.click(button("Move"));
    expect(onMove).toHaveBeenCalledWith("f2");
  });

  it("moves a document out of its folder to My records as no folder at all", async () => {
    const user = userEvent.setup();
    const { onMove } = show({ record: record({ folderIds: ["f1"] }) });
    expect(
      screen.getByRole("combobox", { name: "Move to" }),
    ).toHaveDisplayValue("FAKE Letters");
    await user.selectOptions(
      screen.getByRole("combobox", { name: "Move to" }),
      "My records",
    );
    await user.click(button("Move"));
    expect(onMove).toHaveBeenCalledWith(null);
  });

  it("starts the choice again for another document", async () => {
    const user = userEvent.setup();
    const props = {
      folders: [folder("f1", "FAKE Letters"), folder("f2", "FAKE Results")],
      busy: false,
      readOnly: false,
      unreadable: false,
      notice: "",
      onClose: vi.fn(),
      onRename: vi.fn(),
      onMove: vi.fn(() => Promise.resolve()),
      onHide: vi.fn(),
      onExport: vi.fn(),
    };
    const view = render(<RecordDetails record={record()} {...props} />);
    await user.selectOptions(
      screen.getByRole("combobox", { name: "Move to" }),
      "f2",
    );
    expect(button("Move")).toBeEnabled();
    view.rerender(<RecordDetails record={record({ id: "r2" })} {...props} />);
    expect(
      screen.getByRole("combobox", { name: "Move to" }),
    ).toHaveDisplayValue("My records");
    expect(button("Move")).toBeDisabled();
  });
});

describe("moving a document between people", () => {
  const targets: MoveTarget[] = [
    {
      profileId: "p1",
      name: "FAKE Alex",
      folders: [folder("f1", "FAKE Letters", "p1")],
    },
    {
      profileId: "p2",
      name: "FAKE Sam",
      folders: [folder("f9", "FAKE Results", "p2")],
    },
  ];

  it("moves to another person's folder, naming both person and folder", async () => {
    const user = userEvent.setup();
    const onMoveTo = vi.fn();
    const { onMove } = show({ moveTargets: targets, onMoveTo });
    expect(button("Move")).toBeDisabled();
    const select = screen.getByRole("combobox", { name: "Move to" });
    await user.selectOptions(select, within(select).getByText("FAKE Results"));
    await user.click(button("Move"));
    expect(onMoveTo).toHaveBeenCalledWith("p2", "f9");
    expect(onMove).not.toHaveBeenCalled();
  });

  it("moves to another person's own records as no folder", async () => {
    const user = userEvent.setup();
    const onMoveTo = vi.fn();
    show({ moveTargets: targets, onMoveTo });
    const select = screen.getByRole("combobox", { name: "Move to" });
    // The person's own records: the option whose value names them and no folder.
    await user.selectOptions(select, "p2|");
    await user.click(button("Move"));
    expect(onMoveTo).toHaveBeenCalledWith("p2", null);
  });

  it("does nothing when moving is chosen and no handler for it was given", async () => {
    const user = userEvent.setup();
    const { onMove } = show({ moveTargets: targets });
    const select = screen.getByRole("combobox", { name: "Move to" });
    await user.selectOptions(select, within(select).getByText("FAKE Results"));
    await user.click(button("Move"));
    expect(onMove).not.toHaveBeenCalled();
  });

  it("starts a document that is in Shared with me on that choice, with no Move until another is picked", async () => {
    show({
      record: record({ profileId: "nobody" }),
      moveTargets: targets,
      onMoveTo: vi.fn(),
    });
    expect(button("Move")).toBeDisabled();
    expect(
      screen.getByRole("combobox", { name: "Move to" }),
    ).toHaveDisplayValue("Shared with me");
  });
});
