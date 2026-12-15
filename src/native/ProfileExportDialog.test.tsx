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
import { humanText } from "../test/humanText";
import type {
  PatientProfile,
  ProfileExportPrepared,
  ProfileExportSummary,
  SavedProfileExport,
} from "../vault";
import { ProfileExportDialog } from "./ProfileHandover";

// Handing a person's records over (#360), through the screen: the buttons and words a patient meets,
// one step at a time. The bridge is a fake that records what it was asked; every name, key and
// passphrase here is FAKE.
type Key = Parameters<typeof translate>[1];
type Args = Record<string, string | number>;
const en = (key: Key, args?: Args) => humanText(translate("en", key, args));
const text = (key: Key, args?: Args) => translate("en", key, args);

const AVERY: PatientProfile = {
  id: "p-avery",
  displayName: "FAKE Avery Example",
  createdAtMs: 1,
};
const BLAIR: PatientProfile = {
  id: "p-blair",
  displayName: "FAKE Blair Example",
  createdAtMs: 2,
};
const KEY = "AAAA-BBBB-CCCC-DDDD-EEEE-FFFF-GGGG";
const SUMMARY: ProfileExportSummary = {
  documents: 3,
  hidden: 1,
  folders: 2,
  aiAnswers: 0,
  withClinicEvidence: 1,
  leftOutDamaged: 0,
  evidenceLeftOut: 0,
  historyEntries: 4,
  plaintextBytes: 2048,
};
const generated: ProfileExportPrepared = {
  exportId: "export-1",
  generatedKey: KEY,
  summary: SUMMARY,
};
const typed: ProfileExportPrepared = {
  exportId: "export-2",
  generatedKey: null,
  summary: SUMMARY,
};
const SAVED: SavedProfileExport = {
  name: "FAKE-handover.mcvault",
  bytes: 5000,
  summary: SUMMARY,
};

type Handlers = {
  prepare?: () => Promise<ProfileExportPrepared>;
  pick?: () => Promise<string | null>;
  save?: () => Promise<SavedProfileExport>;
};

function setup(
  handlers: Handlers = {},
  props: {
    people?: PatientProfile[];
    canCopy?: boolean;
    hide?: boolean;
  } = {},
) {
  const prepareProfileExport = vi.fn(
    handlers.prepare ?? (async () => generated),
  );
  const pickProfileExportDestination = vi.fn(
    handlers.pick ?? (async () => "pick-1"),
  );
  const saveProfileExportToPicked = vi.fn(handlers.save ?? (async () => SAVED));
  const onClose = vi.fn();
  const onLocked = vi.fn();
  const onUnfinished = vi.fn();
  const onHidePerson = vi.fn();
  render(
    <ProfileExportDialog
      bridge={{
        prepareProfileExport,
        pickProfileExportDestination,
        saveProfileExportToPicked,
      }}
      people={props.people ?? [AVERY, BLAIR]}
      canCopy={props.canCopy}
      onClose={onClose}
      onLocked={onLocked}
      onUnfinished={onUnfinished}
      onHidePerson={props.hide === false ? undefined : onHidePerson}
    />,
  );
  return {
    prepareProfileExport,
    pickProfileExportDestination,
    saveProfileExportToPicked,
    onClose,
    onLocked,
    onUnfinished,
    onHidePerson,
  };
}

/** A field's label also holds the field's hidden character count, so match its start. */
const labelled = (key: Key) =>
  new RegExp(`^${text(key).replace(/[.*+?^${}()|[\]\\]/g, "\\$&")}`);
const button = (key: Key) => screen.getByRole("button", { name: en(key) });
const heading = (key: Key) => screen.findByRole("heading", { name: en(key) });

async function toKeyStep() {
  fireEvent.click(button("handover.export.continue"));
  await heading("handover.export.keyTitle");
}
async function toSaveStep() {
  await toKeyStep();
  fireEvent.click(
    screen.getByRole("checkbox", { name: en("handover.export.keySaved") }),
  );
  fireEvent.click(button("handover.export.continue"));
  await heading("handover.export.saveTitle");
}

describe("handing a person's records over: choosing", () => {
  afterEach(() => {
    cleanup();
    vi.restoreAllMocks();
  });

  it("opens on the choice, with the first person, the history included and a generated key", () => {
    setup();
    const dialog = screen.getByRole("dialog", {
      name: en("handover.export.title"),
    });
    expect(within(dialog).getByRole("combobox")).toHaveValue(AVERY.id);
    expect(
      within(dialog).getByRole("checkbox", {
        name: en("handover.export.history"),
      }),
    ).toBeChecked();
    expect(
      within(dialog).getByRole("radio", {
        name: en("handover.export.keyKind.generated"),
      }),
    ).toBeChecked();
    // The heading holds the focus, so that a screen reader says where it is.
    expect(document.activeElement).toBe(
      screen.getByRole("heading", { name: en("handover.export.title") }),
    );
  });

  it("closes from Cancel, saying that nothing is left unfinished, and asks the bridge for nothing", () => {
    const h = setup();
    fireEvent.click(button("common.cancel"));
    expect(h.onUnfinished).toHaveBeenCalledWith(false);
    expect(h.onClose).toHaveBeenCalledOnce();
    expect(h.prepareProfileExport).not.toHaveBeenCalled();
  });

  it("closes from Escape while nothing is under way", () => {
    const h = setup();
    fireEvent.keyDown(document, { key: "Escape" });
    expect(h.onClose).toHaveBeenCalledOnce();
  });

  it("will not continue with a passphrase left empty, and asks for the chosen person", async () => {
    const h = setup({ prepare: async () => typed });
    fireEvent.change(screen.getByRole("combobox"), {
      target: { value: BLAIR.id },
    });
    fireEvent.click(
      screen.getByRole("radio", {
        name: en("handover.export.keyKind.passphrase"),
      }),
    );
    expect(button("handover.export.continue")).toBeDisabled();
    fireEvent.change(
      screen.getByLabelText(labelled("handover.export.passphrase")),
      {
        target: { value: "FAKE correct horse battery" },
      },
    );
    fireEvent.click(
      screen.getByRole("checkbox", { name: en("handover.export.history") }),
    );
    expect(button("handover.export.continue")).toBeEnabled();
    fireEvent.click(button("handover.export.continue"));
    await heading("handover.export.saveTitle");
    expect(h.prepareProfileExport).toHaveBeenCalledWith({
      profileId: BLAIR.id,
      includeHistory: false,
      passphrase: "FAKE correct horse battery",
    });
    // A passphrase the patient typed has no key to write down and no unfinished handover.
    expect(h.onUnfinished).not.toHaveBeenCalled();
  });

  it("says that a weak passphrase is weak, and stays on the choice", async () => {
    setup({
      prepare: async () => {
        throw { code: "weak_passphrase" };
      },
    });
    fireEvent.click(
      screen.getByRole("radio", {
        name: en("handover.export.keyKind.passphrase"),
      }),
    );
    fireEvent.change(
      screen.getByLabelText(labelled("handover.export.passphrase")),
      {
        target: { value: "FAKE short" },
      },
    );
    fireEvent.click(button("handover.export.continue"));
    expect(await screen.findByRole("alert")).toHaveHumanTextContent(
      text("handover.export.error.weak"),
    );
    expect(
      screen.getByRole("heading", { name: en("handover.export.title") }),
    ).toBeVisible();
    expect(button("handover.export.continue")).toBeEnabled();
  });

  it("says that a person is too large for one file, with what to do, never as a typing mistake", async () => {
    // #739: before anything is typed, records over the package's limits were said as "Something
    // you typed wasn't accepted" (error 19).
    setup({
      prepare: async () => {
        throw { code: "handover_too_large", messageKey: "native.error.55" };
      },
    });
    fireEvent.click(button("handover.export.continue"));
    const alert = await screen.findByRole("alert");
    expect(alert).toHaveHumanTextContent(text("native.error.55"));
    expect(alert).not.toHaveHumanTextContent(text("native.error.19"));
    expect(
      screen.getByRole("heading", { name: en("handover.export.title") }),
    ).toBeVisible();
    expect(button("handover.export.continue")).toBeEnabled();
  });

  it("tells the vault's lock to the screen, with no message of its own", async () => {
    const h = setup({
      prepare: async () => {
        throw { code: "locked" };
      },
    });
    fireEvent.click(button("handover.export.continue"));
    await waitFor(() => expect(h.onLocked).toHaveBeenCalledOnce());
    expect(screen.queryByRole("alert")).toBeNull();
  });
});

describe("handing a person's records over: the key", () => {
  afterEach(() => {
    cleanup();
    vi.restoreAllMocks();
  });

  it("shows the key in seven groups, marks the handover unfinished and moves focus to the heading", async () => {
    const h = setup();
    await toKeyStep();
    expect(h.prepareProfileExport).toHaveBeenCalledWith({
      profileId: AVERY.id,
      includeHistory: true,
    });
    expect(h.onUnfinished).toHaveBeenCalledWith(true);
    const groups = screen.getByRole("list", {
      name: en("handover.export.keyLabel"),
    });
    expect(within(groups).getAllByRole("listitem")).toHaveLength(7);
    expect(groups).toHaveTextContent("AAAA");
    expect(document.activeElement).toBe(
      screen.getByRole("heading", { name: en("handover.export.keyTitle") }),
    );
    // The key is read out group by group for a screen reader.
    expect(
      screen.getByRole("dialog", { name: en("handover.export.keyTitle") }),
    ).toHaveAccessibleDescription(text("handover.export.keyBody"));
  });

  it("goes on only once the patient says that the key is written down", async () => {
    setup();
    await toKeyStep();
    expect(button("handover.export.continue")).toBeDisabled();
    fireEvent.click(
      screen.getByRole("checkbox", { name: en("handover.export.keySaved") }),
    );
    expect(button("handover.export.continue")).toBeEnabled();
  });

  it("copies the key and says so, and says so when it cannot", async () => {
    setup();
    const write = vi
      .spyOn(navigator.clipboard, "writeText")
      .mockResolvedValueOnce(undefined)
      .mockRejectedValueOnce(new Error("FAKE refused"));
    await toKeyStep();
    fireEvent.click(button("handover.export.copy"));
    expect(await screen.findByText(en("handover.export.copied"))).toBeVisible();
    expect(write).toHaveBeenCalledWith(KEY);
    fireEvent.click(button("handover.export.copy"));
    expect(
      await screen.findByText(en("handover.export.copyFailed")),
    ).toBeVisible();
  });

  it("offers no copy where leaving myCarlos would end the key, and warns instead", async () => {
    setup({}, { canCopy: false });
    await toKeyStep();
    expect(
      screen.queryByRole("button", { name: en("handover.export.copy") }),
    ).toBeNull();
    expect(
      screen.getByText(en("handover.export.leavingWarning")),
    ).toBeVisible();
  });

  it("asks before leaving from Cancel, and again from Escape; staying keeps the key", async () => {
    const h = setup();
    await toKeyStep();
    fireEvent.click(button("common.cancel"));
    const ask = await screen.findByRole("alertdialog");
    expect(ask).toHaveHumanTextContent(text("handover.export.leave.body"));
    fireEvent.click(
      within(ask).getByRole("button", { name: en("common.cancel") }),
    );
    await waitFor(() => expect(screen.queryByRole("alertdialog")).toBeNull());
    expect(h.onClose).not.toHaveBeenCalled();
    expect(
      screen.getByRole("list", { name: en("handover.export.keyLabel") }),
    ).toBeVisible();

    // Escape on the key step does not close it either: it asks.
    fireEvent.keyDown(document, { key: "Escape" });
    expect(await screen.findByRole("alertdialog")).toBeVisible();
    expect(h.onClose).not.toHaveBeenCalled();
  });

  it("leaves, saying the handover is over, only when the patient confirms", async () => {
    const h = setup();
    await toKeyStep();
    h.onUnfinished.mockClear();
    fireEvent.click(button("common.cancel"));
    const ask = await screen.findByRole("alertdialog");
    fireEvent.click(
      within(ask).getByRole("button", {
        name: en("handover.export.leave.confirm"),
      }),
    );
    expect(h.onUnfinished).toHaveBeenCalledWith(false);
    expect(h.onClose).toHaveBeenCalledOnce();
  });

  it("does not close from a click outside while the key is on screen", async () => {
    const h = setup();
    await toKeyStep();
    fireEvent.mouseDown(document.querySelector(".dialog-backdrop")!);
    expect(h.onClose).not.toHaveBeenCalled();
  });
});

describe("handing a person's records over: saving", () => {
  afterEach(() => {
    cleanup();
    vi.restoreAllMocks();
  });

  it("names what the file will hold and closes from Cancel with no question", async () => {
    const h = setup();
    await toSaveStep();
    expect(
      screen.getByText(
        en("handover.export.summary", { name: AVERY.displayName }),
      ),
    ).toBeVisible();
    expect(
      screen.getByText(en("handover.count.documents", { count: 3 })),
    ).toBeVisible();
    expect(
      screen.getByText(en("handover.count.folders", { count: 2 })),
    ).toBeVisible();
    fireEvent.click(button("common.cancel"));
    expect(screen.queryByRole("alertdialog")).toBeNull();
    expect(h.onClose).toHaveBeenCalledOnce();
  });

  it("says that no place was chosen, and stays on the step with the key still good", async () => {
    const h = setup({ pick: async () => null });
    await toSaveStep();
    fireEvent.click(button("handover.export.chooseWhere"));
    expect(await screen.findByRole("status")).toHaveHumanTextContent(
      text("handover.export.noLocation"),
    );
    expect(h.saveProfileExportToPicked).not.toHaveBeenCalled();
    expect(button("handover.export.chooseWhere")).toBeEnabled();
  });

  it("saves to the chosen place and says what was done, with the key gone from the screen", async () => {
    const h = setup();
    await toSaveStep();
    fireEvent.click(button("handover.export.chooseWhere"));
    await heading("handover.export.doneTitle");
    expect(h.pickProfileExportDestination).toHaveBeenCalledWith(
      "export-1",
      expect.stringMatching(/^\d{4}-\d{2}-\d{2}$/),
    );
    expect(h.saveProfileExportToPicked).toHaveBeenCalledWith("pick-1");
    expect(h.onUnfinished).toHaveBeenLastCalledWith(false);
    expect(
      screen.getByText(
        en("handover.export.done", { count: 3, name: AVERY.displayName }),
      ),
    ).toBeVisible();
    expect(screen.queryByText("AAAA")).toBeNull();
  });

  it("goes back to the start, with a fresh key to come, when the place cannot be chosen", async () => {
    const h = setup({
      pick: async () => {
        throw { code: "invalid", message: "FAKE picker failed" };
      },
    });
    await toSaveStep();
    fireEvent.click(button("handover.export.chooseWhere"));
    await heading("handover.export.title");
    // The words are the vault's own: this error has none of its own wording, so its message is shown.
    expect(await screen.findByRole("alert")).toHaveTextContent(
      "FAKE picker failed",
    );
    expect(h.saveProfileExportToPicked).not.toHaveBeenCalled();
    fireEvent.click(button("handover.export.continue"));
    await heading("handover.export.keyTitle");
    expect(h.prepareProfileExport).toHaveBeenCalledTimes(2);
  });

  it("goes back to the start when the file could not be written", async () => {
    setup({
      save: async () => {
        throw { code: "invalid", message: "FAKE write failed" };
      },
    });
    await toSaveStep();
    fireEvent.click(button("handover.export.chooseWhere"));
    await heading("handover.export.title");
    expect(await screen.findByRole("alert")).toHaveTextContent(
      "FAKE write failed",
    );
    // The key is gone with the spent preparation: nothing of it is on the screen.
    expect(
      screen.queryByRole("list", { name: en("handover.export.keyLabel") }),
    ).toBeNull();
  });

  it("tells the lock to the screen when the vault locks while saving", async () => {
    const h = setup({
      save: async () => {
        throw { code: "locked" };
      },
    });
    await toSaveStep();
    fireEvent.click(button("handover.export.chooseWhere"));
    await waitFor(() => expect(h.onLocked).toHaveBeenCalledOnce());
  });
});

describe("handing a person's records over: done", () => {
  afterEach(() => {
    cleanup();
    vi.restoreAllMocks();
  });

  async function toDone(
    summary: Partial<ProfileExportSummary> = {},
    people = [AVERY, BLAIR],
  ) {
    const h = setup(
      { save: async () => ({ ...SAVED, summary: { ...SUMMARY, ...summary } }) },
      { people },
    );
    await toSaveStep();
    fireEvent.click(button("handover.export.chooseWhere"));
    await heading("handover.export.doneTitle");
    return h;
  }

  it("says what was left out when a damaged document or some evidence could not go", async () => {
    await toDone({ leftOutDamaged: 2, evidenceLeftOut: 1 });
    expect(
      screen.getByText(en("handover.export.leftOut", { count: 2 })),
    ).toBeVisible();
    expect(
      screen.getByText(en("handover.export.evidenceLeftOut", { count: 1 })),
    ).toBeVisible();
  });

  it("closes with Close and does not hide the person unless the patient chose it", async () => {
    const h = await toDone();
    const offer = screen.getByRole("checkbox", {
      name: en("handover.export.hideOffer", { name: AVERY.displayName }),
    });
    expect(offer).not.toBeChecked();
    fireEvent.click(button("handover.close"));
    expect(h.onClose).toHaveBeenCalledOnce();
    expect(h.onHidePerson).not.toHaveBeenCalled();
  });

  it("hides the person after the dialog closes when the offer was taken", async () => {
    const h = await toDone();
    fireEvent.click(
      screen.getByRole("checkbox", {
        name: en("handover.export.hideOffer", { name: AVERY.displayName }),
      }),
    );
    fireEvent.click(button("handover.close"));
    expect(h.onHidePerson).toHaveBeenCalledWith(AVERY.id);
  });

  it("says that the only person cannot be hidden, with no checkbox to tick", async () => {
    await toDone({}, [AVERY]);
    expect(screen.getByText(en("hiddenPeople.lastPerson"))).toBeVisible();
    expect(
      screen.queryByRole("checkbox", {
        name: en("handover.export.hideOffer", { name: AVERY.displayName }),
      }),
    ).toBeNull();
  });

  it("offers nothing to hide for a person who is already hidden (no handler given)", async () => {
    setup({}, { hide: false });
    await toSaveStep();
    fireEvent.click(button("handover.export.chooseWhere"));
    await heading("handover.export.doneTitle");
    expect(screen.queryByText(text("hiddenPeople.lastPerson"))).toBeNull();
    expect(screen.queryByRole("checkbox")).toBeNull();
  });
});
