import {
  cleanup,
  fireEvent,
  render,
  screen,
  waitFor,
  within,
} from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";
import { translate } from "../i18n";
import { humanText, visibleText } from "../test/humanText";
import type { ProfileImportOutcome, ProfileImportPreview } from "../vault";
import { ProfileImportDialog } from "./ProfileHandover";

// Adding a person from a handover file (#360), through the screen: the buttons and words a patient
// meets, one step at a time. The bridge is a fake that records what it was asked; every name, key,
// passphrase and receipt code here is FAKE.
type Key = Parameters<typeof translate>[1];
type Args = Record<string, string | number>;
const en = (key: Key, args?: Args) => humanText(translate("en", key, args));
const text = (key: Key, args?: Args) => translate("en", key, args);
/** A field's label can also hold the field's hidden character count, so match its start. */
const labelled = (key: Key) =>
  new RegExp(`^${text(key).replace(/[.*+?^${}()|[\]\\]/g, "\\$&")}`);

const EXPORTED_AT = Date.UTC(2026, 2, 10, 12);
const exportedOn = new Date(EXPORTED_AT).toLocaleDateString("en", {
  year: "numeric",
  month: "long",
  day: "numeric",
});
const PREVIEW: ProfileImportPreview = {
  exportedAtMs: EXPORTED_AT,
  displayName: "FAKE Avery Example",
  fullName: "FAKE Avery Q. Example",
  birthDate: "2001-02-03",
  documents: 3,
  hidden: 1,
  folders: 2,
  aiAnswers: 0,
  withClinicEvidence: 0,
  historyEntries: 4,
  plaintextBytes: 2048,
  alreadyHere: null,
  previousNamesTooMany: false,
};
const IMPORTED: ProfileImportOutcome = {
  status: "imported",
  profileId: "p-new",
  documents: 3,
  folders: 2,
  hidden: 1,
  aiAnswers: 0,
  aiAnswersDropped: 0,
  evidenceKept: 0,
  evidenceDropped: 0,
  historyEntries: 4,
  receiptCode: null,
  alreadyHere: null,
};

type Handlers = {
  pick?: () => Promise<string | null>;
  keyKind?: () => Promise<"key" | "passphrase">;
  inspect?: () => Promise<ProfileImportPreview>;
  add?: () => Promise<ProfileImportOutcome>;
};

function setup(handlers: Handlers = {}) {
  const pickProfileImportSource = vi.fn(
    handlers.pick ?? (async () => "pick-1"),
  );
  const profileImportKeyKind = vi.fn(
    handlers.keyKind ?? (async () => "key" as const),
  );
  const inspectProfileImport = vi.fn(handlers.inspect ?? (async () => PREVIEW));
  const importProfile = vi.fn(handlers.add ?? (async () => IMPORTED));
  const onClose = vi.fn();
  const onLocked = vi.fn();
  const onImported = vi.fn();
  render(
    <ProfileImportDialog
      bridge={{
        pickProfileImportSource,
        profileImportKeyKind,
        inspectProfileImport,
        importProfile,
      }}
      onClose={onClose}
      onLocked={onLocked}
      onImported={onImported}
    />,
  );
  return {
    pickProfileImportSource,
    profileImportKeyKind,
    inspectProfileImport,
    importProfile,
    onClose,
    onLocked,
    onImported,
  };
}

const button = (key: Key) => screen.getByRole("button", { name: en(key) });
const heading = (key: Key) => screen.findByRole("heading", { name: en(key) });

async function toKeyStep() {
  fireEvent.click(button("handover.import.choose"));
  await heading("handover.import.keyTitle");
}
/** The key field: a shown text box for a key, a protected one for a passphrase. */
const secretField = (kind: "key" | "passphrase") =>
  screen.getByLabelText(labelled(`handover.import.${kind}`));
async function toPreviewStep(secret = "FAKE-KEY-AAAA") {
  await toKeyStep();
  fireEvent.change(secretField("key"), { target: { value: secret } });
  fireEvent.click(button("handover.import.open"));
  await heading("handover.import.previewTitle");
}

describe("adding a person from a file: choosing the file", () => {
  afterEach(() => {
    cleanup();
    vi.restoreAllMocks();
  });

  it("opens on the explanation, with the heading holding focus", () => {
    setup();
    expect(
      screen.getByRole("dialog", { name: en("handover.import.title") }),
    ).toBeVisible();
    expect(screen.getByText(en("handover.import.about"))).toBeVisible();
    expect(document.activeElement).toBe(
      screen.getByRole("heading", { name: en("handover.import.title") }),
    );
  });

  // Each way out is tried alone, in its own render, so that one that fires twice cannot hide another
  // that never fires.
  it.each([
    ["Cancel", () => fireEvent.click(button("common.cancel"))],
    ["Escape", () => fireEvent.keyDown(document, { key: "Escape" })],
    [
      "a click outside",
      () => fireEvent.mouseDown(document.querySelector(".dialog-backdrop")!),
    ],
  ])("closes once from %s and asks the bridge for nothing", (_way, close) => {
    const h = setup();
    close();
    expect(h.onClose).toHaveBeenCalledOnce();
    expect(h.pickProfileImportSource).not.toHaveBeenCalled();
  });

  it("says that no file was chosen and stays on the step, ready to choose again", async () => {
    const h = setup({ pick: async () => null });
    fireEvent.click(button("handover.import.choose"));
    expect(await screen.findByRole("status")).toHaveHumanTextContent(
      text("handover.import.noFile"),
    );
    expect(h.profileImportKeyKind).not.toHaveBeenCalled();
    expect(button("handover.import.choose")).toBeEnabled();
  });

  it("shows the vault's own words when the file cannot be looked at", async () => {
    setup({
      keyKind: async () => {
        throw { code: "invalid" };
      },
    });
    fireEvent.click(button("handover.import.choose"));
    expect(await screen.findByRole("alert")).toHaveHumanTextContent(
      text("handover.import.error.damaged"),
    );
    expect(
      screen.getByRole("heading", { name: en("handover.import.title") }),
    ).toBeVisible();
  });

  it("hands a locked vault to the screen with no message of its own", async () => {
    const h = setup({
      pick: async () => {
        throw { code: "locked" };
      },
    });
    fireEvent.click(button("handover.import.choose"));
    await waitFor(() => expect(h.onLocked).toHaveBeenCalledOnce());
    expect(screen.queryByRole("alert")).toBeNull();
  });
});

describe("adding a person from a file: the key", () => {
  afterEach(() => {
    cleanup();
    vi.restoreAllMocks();
  });

  it("asks for a key, shown as plain text with its hint, and moves focus to the heading", async () => {
    setup();
    await toKeyStep();
    expect(secretField("key")).toHaveAttribute("type", "text");
    expect(screen.getByText(en("handover.import.keyHint"))).toBeVisible();
    expect(document.activeElement).toBe(
      screen.getByRole("heading", { name: en("handover.import.keyTitle") }),
    );
    expect(button("handover.import.open")).toBeDisabled();
  });

  it("asks for a passphrase, hidden, when the file was locked with one, and sends it as one", async () => {
    const h = setup({ keyKind: async () => "passphrase" });
    await toKeyStep();
    expect(secretField("passphrase")).toHaveAttribute("type", "password");
    expect(
      screen.getByText(en("handover.import.passphraseHint")),
    ).toBeVisible();
    fireEvent.change(secretField("passphrase"), {
      target: { value: "FAKE correct horse" },
    });
    fireEvent.click(button("handover.import.open"));
    await heading("handover.import.previewTitle");
    expect(h.inspectProfileImport).toHaveBeenCalledWith({
      pickId: "pick-1",
      passphrase: "FAKE correct horse",
    });
  });

  it("sends a typed key as a key and opens only when something is typed", async () => {
    const h = setup();
    await toKeyStep();
    fireEvent.change(secretField("key"), { target: { value: "   " } });
    expect(button("handover.import.open")).toBeDisabled();
    fireEvent.change(secretField("key"), {
      target: { value: "FAKE-KEY-AAAA" },
    });
    expect(button("handover.import.open")).toBeEnabled();
    fireEvent.click(button("handover.import.open"));
    await heading("handover.import.previewTitle");
    expect(h.inspectProfileImport).toHaveBeenCalledWith({
      pickId: "pick-1",
      key: "FAKE-KEY-AAAA",
    });
  });

  it.each([
    ["package_key_typo", "handover.import.error.typo"],
    ["package_key_is_recovery_key", "handover.import.error.recovery"],
    ["wrong_passphrase", "handover.import.error.wrong"],
    ["vault_newer_format", "handover.import.error.newer"],
    ["invalid", "handover.import.error.damaged"],
  ] as const)(
    "says what %s means and keeps the step so that the key can be fixed",
    async (code, message) => {
      setup({
        inspect: async () => {
          throw { code };
        },
      });
      await toKeyStep();
      fireEvent.change(secretField("key"), {
        target: { value: "FAKE-KEY-AAAA" },
      });
      fireEvent.click(button("handover.import.open"));
      expect(await screen.findByRole("alert")).toHaveHumanTextContent(
        text(message),
      );
      expect(
        screen.getByRole("heading", { name: en("handover.import.keyTitle") }),
      ).toBeVisible();
      expect(secretField("key")).toHaveValue("FAKE-KEY-AAAA");
      expect(button("handover.import.open")).toBeEnabled();
    },
  );

  it("hands a lock to the screen, and closes from Cancel", async () => {
    const h = setup({
      inspect: async () => {
        throw { code: "locked" };
      },
    });
    await toKeyStep();
    fireEvent.change(secretField("key"), {
      target: { value: "FAKE-KEY-AAAA" },
    });
    fireEvent.click(button("handover.import.open"));
    await waitFor(() => expect(h.onLocked).toHaveBeenCalledOnce());
    fireEvent.click(button("common.cancel"));
    expect(h.onClose).toHaveBeenCalledOnce();
  });
});

describe("adding a person from a file: what the file says", () => {
  afterEach(() => {
    cleanup();
    vi.restoreAllMocks();
  });

  it("names the person, the birth date and the day it was made, and what it holds", async () => {
    setup();
    await toPreviewStep();
    // One paragraph holds three sentences, so match the one that starts it by what it contains.
    const opening = visibleText(
      text("handover.import.says", { name: PREVIEW.displayName }),
    );
    const says = screen.getByText((content) =>
      visibleText(content).includes(opening),
    );
    expect(says).toHaveHumanTextContent(
      text("handover.import.birth", { date: PREVIEW.birthDate! }),
    );
    expect(says).toHaveHumanTextContent(
      text("handover.import.madeOn", { date: exportedOn }),
    );
    expect(
      screen.getByText(en("handover.count.documents", { count: 3 })),
    ).toBeVisible();
    expect(
      screen.getByText(en("handover.count.folders", { count: 2 })),
    ).toBeVisible();
    expect(screen.getByLabelText(en("handover.import.nameLabel"))).toHaveValue(
      PREVIEW.displayName,
    );
    expect(screen.queryByText(en("handover.import.evidenceNote"))).toBeNull();
    expect(document.activeElement).toBe(
      screen.getByRole("heading", { name: en("handover.import.previewTitle") }),
    );
  });

  it("explains clinic evidence and the previous names when the file has them", async () => {
    setup({
      inspect: async () => ({
        ...PREVIEW,
        withClinicEvidence: 2,
        previousFullNames: ["FAKE Avery Old", "FAKE Avery Older"],
      }),
    });
    await toPreviewStep();
    expect(screen.getByText(en("handover.import.evidenceNote"))).toBeVisible();
    expect(
      screen.getByText(
        en("handover.import.previousNames", {
          names: "FAKE Avery Old, FAKE Avery Older",
        }),
      ),
    ).toBeVisible();
  });

  it("refuses a package whose distinct previous names would be lost", async () => {
    const h = setup({
      inspect: async () => ({
        ...PREVIEW,
        previousNamesTooMany: true,
        previousFullNames: Array.from(
          { length: 16 },
          (_, index) => `FAKE Prior ${index + 1}`,
        ),
      }),
    });
    await toPreviewStep();
    expect(
      screen.getByRole("alert", {
        name: en("handover.import.error.previousNamesTooMany"),
      }),
    ).toBeVisible();
    expect(button("handover.import.add")).toBeDisabled();
    fireEvent.click(button("handover.import.add"));
    expect(h.importProfile).not.toHaveBeenCalled();
  });

  it("keeps the duplicate-copy option disabled when it would lose previous names", async () => {
    setup({
      inspect: async () => ({
        ...PREVIEW,
        previousNamesTooMany: true,
        alreadyHere: {
          profileId: "p-old",
          by: "content",
          matchingDocuments: 2,
        },
      }),
    });
    await toPreviewStep();
    const group = screen.getByRole("group", {
      name: en("handover.import.duplicate.legend"),
    });
    fireEvent.click(
      within(group).getByRole("checkbox", {
        name: en("handover.import.duplicate.anyway"),
      }),
    );
    expect(button("handover.import.add")).toBeDisabled();
    expect(
      screen.getByRole("alert", {
        name: en("handover.import.error.previousNamesTooMany"),
      }),
    ).toBeVisible();
  });

  it("adds under the file's own name, sending no name when it was not changed", async () => {
    const h = setup();
    await toPreviewStep();
    fireEvent.click(button("handover.import.add"));
    await heading("handover.import.doneTitle");
    expect(h.importProfile).toHaveBeenCalledWith({
      pickId: "pick-1",
      key: "FAKE-KEY-AAAA",
      displayName: undefined,
      allowDuplicate: false,
    });
  });

  it("adds under another name when the patient types one", async () => {
    const h = setup();
    await toPreviewStep();
    fireEvent.change(screen.getByLabelText(en("handover.import.nameLabel")), {
      target: { value: "FAKE Avery at home" },
    });
    fireEvent.click(button("handover.import.add"));
    await heading("handover.import.doneTitle");
    expect(h.importProfile).toHaveBeenCalledWith(
      expect.objectContaining({ displayName: "FAKE Avery at home" }),
    );
    expect(
      screen.getByText(
        en("handover.import.done", { count: 3, name: "FAKE Avery at home" }),
      ),
    ).toBeVisible();
  });

  it("will not add with an empty name or one over the limit", async () => {
    setup();
    await toPreviewStep();
    const name = screen.getByLabelText(en("handover.import.nameLabel"));
    fireEvent.change(name, { target: { value: "   " } });
    expect(button("handover.import.add")).toBeDisabled();
    expect(name).toHaveAttribute("maxlength", "120");
    // A paste that got past the field's own limit is still refused, by the count of characters.
    fireEvent.change(name, { target: { value: "B".repeat(121) } });
    expect(button("handover.import.add")).toBeDisabled();
    fireEvent.change(name, { target: { value: "B".repeat(120) } });
    expect(button("handover.import.add")).toBeEnabled();
    // Characters are counted as people see them, not as UTF-16 units: 120 of these are 240 units.
    fireEvent.change(name, { target: { value: "\u{1F600}".repeat(120) } });
    expect(button("handover.import.add")).toBeEnabled();
    fireEvent.change(name, { target: { value: "\u{1F600}".repeat(121) } });
    expect(button("handover.import.add")).toBeDisabled();
    fireEvent.change(name, { target: { value: "FAKE B" } });
    expect(button("handover.import.add")).toBeEnabled();
  });

  it("closes from Cancel here without adding anything", async () => {
    const h = setup();
    await toPreviewStep();
    fireEvent.click(button("common.cancel"));
    expect(h.onClose).toHaveBeenCalledOnce();
    expect(h.importProfile).not.toHaveBeenCalled();
  });

  it("holds a person already here until the patient says to add them anyway (the same file)", async () => {
    const h = setup({
      inspect: async () => ({
        ...PREVIEW,
        alreadyHere: {
          profileId: "p-old",
          by: "package",
          matchingDocuments: 3,
        },
      }),
    });
    await toPreviewStep();
    const group = screen.getByRole("group", {
      name: en("handover.import.duplicate.legend"),
    });
    expect(within(group).getByRole("status")).toHaveHumanTextContent(
      text("handover.import.duplicate.package"),
    );
    expect(button("handover.import.add")).toBeDisabled();
    fireEvent.click(
      within(group).getByRole("checkbox", {
        name: en("handover.import.duplicate.anyway"),
      }),
    );
    expect(button("handover.import.add")).toBeEnabled();
    fireEvent.click(button("handover.import.add"));
    await heading("handover.import.doneTitle");
    expect(h.importProfile).toHaveBeenCalledWith(
      expect.objectContaining({ allowDuplicate: true }),
    );
  });

  it("says how many documents match when the same documents are already here", async () => {
    setup({
      inspect: async () => ({
        ...PREVIEW,
        alreadyHere: {
          profileId: "p-old",
          by: "content",
          matchingDocuments: 2,
        },
      }),
    });
    await toPreviewStep();
    const group = screen.getByRole("group", {
      name: en("handover.import.duplicate.legend"),
    });
    expect(within(group).getByRole("status")).toHaveHumanTextContent(
      text("handover.import.duplicate.content", { count: 2 }),
    );
  });

  it("goes back to choosing a file, with the words, when the add fails (the pick is spent)", async () => {
    const h = setup({
      add: async () => {
        throw { code: "invalid" };
      },
    });
    await toPreviewStep();
    fireEvent.click(button("handover.import.add"));
    await heading("handover.import.title");
    expect(await screen.findByRole("alert")).toHaveHumanTextContent(
      text("handover.import.error.damaged"),
    );
    expect(h.onImported).not.toHaveBeenCalled();
    // A new try starts from choosing the file: the old pick is not offered again.
    fireEvent.click(button("handover.import.choose"));
    await heading("handover.import.keyTitle");
    expect(h.pickProfileImportSource).toHaveBeenCalledTimes(2);
    expect(secretField("key")).toHaveValue("");
  });
});

describe("adding a person from a file: done", () => {
  afterEach(() => {
    cleanup();
    vi.restoreAllMocks();
  });

  it("says what was added, tells the library, and closes with Close", async () => {
    const h = setup();
    await toPreviewStep();
    fireEvent.click(button("handover.import.add"));
    await heading("handover.import.doneTitle");
    expect(
      screen.getByText(
        en("handover.import.done", { count: 3, name: PREVIEW.displayName }),
      ),
    ).toBeVisible();
    expect(h.onImported).toHaveBeenCalledWith("p-new");
    expect(document.activeElement).toBe(
      screen.getByRole("heading", { name: en("handover.import.doneTitle") }),
    );
    fireEvent.click(button("handover.close"));
    expect(h.onClose).toHaveBeenCalledOnce();
  });

  it("reports the answers kept, the evidence kept, what was dropped and the receipt code", async () => {
    setup({
      add: async () => ({
        ...IMPORTED,
        aiAnswers: 2,
        aiAnswersDropped: 1,
        evidenceKept: 1,
        evidenceDropped: 2,
        receiptCode: "FAKE-1234",
      }),
    });
    await toPreviewStep();
    fireEvent.click(button("handover.import.add"));
    await heading("handover.import.doneTitle");
    expect(
      screen.getByText(en("handover.import.doneAnswers", { count: 2 })),
    ).toBeVisible();
    expect(screen.getByText(en("handover.import.doneEvidence"))).toBeVisible();
    expect(
      screen.getByText(en("handover.import.doneDropped", { count: 3 })),
    ).toBeVisible();
    expect(screen.getByText("FAKE-1234")).toBeInTheDocument();
    expect(screen.getByText(en("handover.import.receiptNote"))).toBeVisible();
  });

  it("says that nothing was added, and does not tell the library, when the person was already here", async () => {
    const h = setup({
      add: async () => ({
        ...IMPORTED,
        status: "alreadyHere",
        profileId: null,
        documents: 0,
      }),
    });
    await toPreviewStep();
    fireEvent.click(button("handover.import.add"));
    await heading("handover.import.doneTitle");
    expect(screen.getByText(en("handover.import.nothingNew"))).toBeVisible();
    expect(h.onImported).not.toHaveBeenCalled();
  });
});
