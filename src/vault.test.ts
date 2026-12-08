import { humanValue } from "./test/humanText";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

const invoke = vi.hoisted(() => vi.fn());
const convertFileSrc = vi.hoisted(() =>
  vi.fn((path: string, scheme: string) => `${scheme}://localhost/${path}`),
);
vi.mock("@tauri-apps/api/core", () => ({
  invoke,
  convertFileSrc,
  Channel: class {
    onmessage: (value: unknown) => void = () => undefined;
  },
}));

import { setLocaleOverride } from "./i18n";
import contractText from "../src-tauri/tests/fixtures/command-args.json?raw";
import {
  problemsInCall,
  shapeOfValue,
  type Contract,
} from "./test/commandContract";
import { setDeviceLocale } from "./test/deviceLocale";
import {
  NATIVE_READER_ACTIVITY_EVENT,
  boxesWithControlCharacters,
  createVaultBridge,
  isCancelledError,
  isLockedError,
  isMissingVaultError,
  isWrongPdfPassword,
  localDateText,
  namedDamage,
  vaultErrorMessage,
  type VaultRecord,
  type ViewedPage,
} from "./vault";

const PDF_PASSWORD = "  FAKE cafe\u0301 password  ";

// Whatever a test here made the bridge send is held to the native side's argument list (the
// Rust guard test writes it): a key with no Rust field would be refused there at run time.
const COMMAND_ARGUMENTS = JSON.parse(contractText) as Contract;
afterEach(() => {
  const problems = (invoke.mock.calls as [string, unknown?][]).flatMap(
    ([command, args]) =>
      problemsInCall(COMMAND_ARGUMENTS, command, shapeOfValue(args)),
  );
  expect(problems).toEqual([]);
});

describe("native idle deadline bridge", () => {
  beforeEach(() => {
    invoke.mockReset();
  });

  it("passes native-reader activity without document bytes and stops forwarding on close", async () => {
    let resolve!: () => void;
    invoke.mockReturnValue(
      new Promise<void>((done) => {
        resolve = done;
      }),
    );
    const listener = vi.fn();
    window.addEventListener(NATIVE_READER_ACTIVITY_EVENT, listener);
    try {
      const opened = createVaultBridge().readNativePdf("FAKE record", "Close");
      const [command, args] = invoke.mock.calls[0];
      expect(command).toBe("vault_read_native_pdf");
      expect(Object.keys(args.request).sort()).toEqual([
        "closeLabel",
        "recordId",
      ]);
      args.activity.onmessage(null);
      expect(listener).toHaveBeenCalledOnce();
      resolve();
      await opened;
      args.activity.onmessage(null);
      expect(listener).toHaveBeenCalledOnce();
    } finally {
      window.removeEventListener(NATIVE_READER_ACTIVITY_EVENT, listener);
    }
  });

  it("waits for an earlier reader cancellation before opening the native PDF", async () => {
    let finish!: () => void;
    invoke.mockImplementation((command) =>
      command === "vault_view_cancel"
        ? new Promise<void>((resolve) => {
            finish = resolve;
          })
        : Promise.resolve(undefined),
    );
    const bridge = createVaultBridge();
    const cancelled = bridge.cancelView();
    const opened = bridge.readNativePdf("FAKE record", "Close");
    expect(invoke).toHaveBeenCalledTimes(1);
    finish();
    await Promise.all([cancelled, opened]);
    expect(invoke).toHaveBeenLastCalledWith(
      "vault_read_native_pdf",
      expect.objectContaining({
        request: { recordId: "FAKE record", closeLabel: "Close" },
      }),
    );
  });

  it.each(["close", "lock"] as const)(
    "discards a queued native open after %s",
    async (reason) => {
      let finish!: () => void;
      invoke.mockImplementation((command) =>
        command === "vault_view_cancel"
          ? new Promise<void>((resolve) => {
              finish = resolve;
            })
          : Promise.resolve(undefined),
      );
      const bridge = createVaultBridge();
      const cancelled = bridge.cancelView();
      const opened = bridge.readNativePdf("FAKE record", "Close");
      const refused = expect(opened).rejects.toMatchObject({
        code: "cancelled",
      });
      const closed = reason === "lock" ? bridge.lock() : bridge.cancelView();
      finish();
      await Promise.all([cancelled, refused, closed]);
      expect(
        invoke.mock.calls.some(
          ([command]) => command === "vault_read_native_pdf",
        ),
      ).toBe(false);
    },
  );

  it("sends the commands and arguments the native side registers", async () => {
    const bridge = createVaultBridge();
    invoke.mockResolvedValue(undefined);
    await bridge.touch();
    await bridge.setAutoLock(3);
    expect(invoke.mock.calls).toEqual([
      ["vault_touch"],
      ["vault_set_auto_lock", { request: { minutes: 3 } }],
    ]);
    invoke.mockResolvedValue({
      longEnough: true,
      notAName: true,
      hardToGuess: true,
    });
    await bridge.passphraseRules("river azimuth cobalt", "Jamie");
    expect(invoke).toHaveBeenLastCalledWith("vault_passphrase_rules", {
      request: {
        passphrase: "river azimuth cobalt",
        initialProfileName: "Jamie",
      },
    });
    invoke.mockResolvedValue({ platform: "ios", architecture: "arm64" });
    await expect(bridge.platform()).resolves.toBe("ios");
    expect(invoke).toHaveBeenLastCalledWith("runtime_info");
  });

  it("sends the patient's own calendar day with a backup and with Not now, never a UTC one", async () => {
    // 8 pm on 4 October in Toronto is already 5 October in UTC.
    vi.useFakeTimers();
    vi.setSystemTime(new Date(2026, 9, 4, 20, 0, 0));
    try {
      const bridge = createVaultBridge();
      invoke.mockResolvedValue(undefined);
      await bridge.saveBackupToPicked("00000000-0000-4000-8000-000000000001");
      await bridge.snoozeBackupReminder?.();
      expect(invoke.mock.calls).toEqual([
        [
          "vault_backup_picked",
          {
            request: {
              pickId: "00000000-0000-4000-8000-000000000001",
              leaveVideosOut: false,
              localDate: "2026-10-04",
            },
          },
        ],
        ["vault_backup_reminder_snooze", { localDate: "2026-10-04" }],
      ]);
    } finally {
      vi.useRealTimers();
    }
  });

  it("asks the native side whether an AI model is installed", async () => {
    const bridge = createVaultBridge();
    invoke.mockResolvedValue({ state: "notInstalled" });
    await expect(bridge.aiModelStatus()).resolves.toEqual({
      state: "notInstalled",
    });
    expect(invoke.mock.calls).toEqual([["ai_model_status"]]);
  });

  it("keeps, lists and reads AI answers through the native vault (#72)", async () => {
    const bridge = createVaultBridge();
    const info = {
      id: "r1",
      tool: "summary",
      lang: "fr",
      modelName: "FAKE model",
      modelSha256: "a".repeat(64),
      createdAtMs: 1,
      size: 2,
    };
    invoke.mockResolvedValueOnce(info);
    await expect(
      bridge.saveAiResult("rec", "kept-1", [
        { page: 0, start: 0, end: 4 },
        null,
      ]),
    ).resolves.toEqual(info);
    invoke.mockResolvedValueOnce([info]);
    await expect(bridge.aiResults("rec")).resolves.toEqual([info]);
    invoke.mockResolvedValueOnce("{}");
    await expect(bridge.readAiResult("rec", "r1")).resolves.toBe("{}");
    expect(invoke.mock.calls).toEqual([
      [
        "vault_ai_result_save",
        {
          request: {
            recordId: "rec",
            keptId: "kept-1",
            sources: [{ page: 0, start: 0, end: 4 }, null],
          },
        },
      ],
      ["vault_ai_results", { request: { recordId: "rec" } }],
      [
        "vault_ai_result_read",
        { request: { recordId: "rec", resultId: "r1" } },
      ],
    ]);
  });

  it("names each text read by the screen that asks, and cancels that read only", async () => {
    const bridge = createVaultBridge();
    invoke.mockResolvedValue(undefined);
    await bridge.documentText("FAKE-record", "FAKE-reader-id");
    await bridge.documentText("FAKE-record", "FAKE-preview-id", "FAKE pass");
    await bridge.cancelDocumentText("FAKE-reader-id");
    expect(invoke.mock.calls).toEqual([
      [
        "vault_document_text",
        {
          request: {
            recordId: "FAKE-record",
            readId: "FAKE-reader-id",
            password: null,
          },
        },
      ],
      [
        "vault_document_text",
        {
          request: {
            recordId: "FAKE-record",
            readId: "FAKE-preview-id",
            password: "FAKE pass",
          },
        },
      ],
      ["vault_document_text_cancel", { request: { readId: "FAKE-reader-id" } }],
    ]);
  });

  it("sends the model's work as the native side registers it: one request each, and a bare cancel", async () => {
    const bridge = createVaultBridge();
    const pages = [
      { index: 0, text: "FAKE page one." },
      { index: 2, text: "FAKE page three." },
    ];
    invoke.mockResolvedValue({
      sentences: [],
      model: { name: "FAKE", sha256: "test-only" },
      lastPage: 2,
      lastPageCut: false,
    });
    await bridge.aiSummarize(pages, "fr", undefined, "summary-id");
    invoke.mockResolvedValue({
      text: "FAKE",
      model: { name: "FAKE", sha256: "test-only" },
    });
    await bridge.aiExplain(
      "potassium",
      "Potassium 5.4.",
      "pl",
      undefined,
      "explain-id",
    );
    invoke.mockResolvedValue(null);
    await bridge.aiCancel();
    expect(invoke.mock.calls).toEqual([
      [
        "ai_summarize",
        { answerId: "summary-id", request: { pages, lang: "fr" } },
      ],
      [
        "ai_explain",
        {
          answerId: "explain-id",
          request: { term: "potassium", context: "Potassium 5.4.", lang: "pl" },
        },
      ],
      ["ai_cancel"],
    ]);
  });

  it("names the document, and a summary's text ticket, when an answer is to be kept (#212)", async () => {
    const bridge = createVaultBridge();
    const pages = [{ index: 0, text: "FAKE page one." }];
    invoke.mockResolvedValueOnce({
      sentences: [],
      model: { name: "FAKE", sha256: "test-only" },
      lastPage: 0,
      lastPageCut: false,
      keptId: "kept-1",
    });
    await expect(
      bridge.aiSummarize(
        pages,
        "fr",
        { recordId: "rec", ticket: "t-1" },
        "summary-id",
      ),
    ).resolves.toMatchObject({ keptId: "kept-1" });
    invoke.mockResolvedValueOnce({
      text: "FAKE",
      model: { name: "FAKE", sha256: "test-only" },
      keptId: "kept-2",
    });
    await expect(
      bridge.aiExplain(
        "potassium",
        "Potassium 5.4.",
        "pl",
        "rec",
        "explain-id",
      ),
    ).resolves.toMatchObject({ keptId: "kept-2" });
    expect(invoke.mock.calls).toEqual([
      [
        "ai_summarize",
        {
          answerId: "summary-id",
          request: { pages, lang: "fr", recordId: "rec", ticket: "t-1" },
        },
      ],
      [
        "ai_explain",
        {
          answerId: "explain-id",
          request: {
            term: "potassium",
            context: "Potassium 5.4.",
            lang: "pl",
            recordId: "rec",
          },
        },
      ],
    ]);
  });

  it("sends the shared-file commands the native side registers", async () => {
    const bridge = createVaultBridge();
    invoke.mockResolvedValue(undefined);
    await bridge.listReceived();
    await bridge.acceptReceived();
    await bridge.moveToPerson(["record-1"], "profile-1", ["folder-1"]);
    await bridge.viewPage("record-1", 0, 800);
    await bridge.viewPage("record-1", 1, 800, PDF_PASSWORD);
    expect(invoke.mock.calls).toEqual([
      ["received_list"],
      ["received_accept"],
      [
        "vault_move_to_person",
        {
          request: {
            recordIds: ["record-1"],
            profileId: "profile-1",
            folderIds: ["folder-1"],
          },
        },
      ],
      [
        "vault_view_page",
        {
          request: {
            recordId: "record-1",
            page: 0,
            width: 800,
            password: null,
          },
        },
      ],
      [
        "vault_view_page",
        {
          request: {
            recordId: "record-1",
            page: 1,
            width: 800,
            password: PDF_PASSWORD,
          },
        },
      ],
    ]);
  });

  it("keeps the link and approval action in one native call and preserves partial state", async () => {
    const bridge = createVaultBridge();
    const request = {
      portalBase: "https://portal.example.test/patient",
      code: "FAKE0001-FAKE7-Q2M4K",
      deviceName: "FAKE receiving device",
      profileId: null,
    };
    const result = {
      link: { id: "FAKE original link", deviceKeyId: "FAKE original key" },
      approvalError: {
        code: "portal_link_incomplete",
        message: "FAKE lost reply",
      },
    };
    invoke.mockResolvedValue(result);
    await expect(bridge.connectPortal!(request)).resolves.toEqual(result);
    expect(invoke.mock.calls).toEqual([["vault_portal_connect", { request }]]);
  });

  it("checks one device's approval in one read-only native call (#131)", async () => {
    const bridge = createVaultBridge();
    const result = {
      capture: { epoch: "FAKE native epoch", sequence: 1 },
      link: { id: "FAKE link", deviceKeyId: "FAKE key" },
      expiresInMs: 120_000,
      issue: null,
    };
    invoke.mockResolvedValue(result);
    await expect(bridge.refreshDeviceApproval!("FAKE link")).resolves.toEqual(
      result,
    );
    expect(invoke.mock.calls).toEqual([
      ["vault_refresh_device_approval", { linkId: "FAKE link" }],
    ]);
  });

  it("waits for cancellation completion before invoking a newer page", async () => {
    let finishCancel!: () => void;
    const rendered = {
      pageCount: 1,
      width: 1600,
      height: 2000,
      image: "FAKE PNG",
      text: "FAKE page",
    } satisfies ViewedPage;
    invoke.mockImplementation((command) =>
      command === "vault_view_cancel"
        ? new Promise<void>((resolve) => {
            finishCancel = resolve;
          })
        : Promise.resolve(rendered),
    );
    const bridge = createVaultBridge();
    const cancellation = bridge.cancelView();
    const newer = bridge.viewPage(
      "record-1",
      0,
      1600,
      "FAKE-document-password",
    );
    expect(invoke.mock.calls).toEqual([["vault_view_cancel"]]);
    finishCancel();
    await cancellation;
    await expect(newer).resolves.toEqual(rendered);
    expect(invoke.mock.calls).toEqual([
      ["vault_view_cancel"],
      [
        "vault_view_page",
        {
          request: {
            recordId: "record-1",
            page: 0,
            width: 1600,
            password: "FAKE-document-password",
          },
        },
      ],
    ]);
  });

  it("coalesces pending cancellations before starting another page", async () => {
    const finishes: Array<() => void> = [];
    invoke.mockImplementation((command) =>
      command === "vault_view_cancel"
        ? new Promise<void>((resolve) => {
            finishes.push(resolve);
          })
        : Promise.resolve(undefined),
    );
    const bridge = createVaultBridge();
    const first = bridge.cancelView();
    const second = bridge.cancelView();
    const page = bridge.viewPage("record-1", 0, 1600);
    expect(invoke.mock.calls).toEqual([["vault_view_cancel"]]);
    expect(second).toBe(first);
    expect(finishes).toHaveLength(1);
    finishes[0]();
    await Promise.all([first, second, page]);
    expect(invoke).toHaveBeenLastCalledWith("vault_view_page", {
      request: { recordId: "record-1", page: 0, width: 1600, password: null },
    });
  });

  it("discards queued page sizes superseded while cancellation is pending", async () => {
    let finishCancel!: () => void;
    invoke.mockImplementation((command) =>
      command === "vault_view_cancel"
        ? new Promise<void>((resolve) => {
            finishCancel = resolve;
          })
        : Promise.resolve(undefined),
    );
    const bridge = createVaultBridge();
    const cancellation = bridge.cancelView();
    const old = bridge.viewPage("record-1", 0, 1000);
    const discarded = expect(old).rejects.toMatchObject({ code: "cancelled" });
    const latest = bridge.viewPage("record-1", 0, 1600);
    finishCancel();
    await Promise.all([cancellation, discarded, latest]);
    expect(invoke.mock.calls).toEqual([
      ["vault_view_cancel"],
      [
        "vault_view_page",
        {
          request: {
            recordId: "record-1",
            page: 0,
            width: 1600,
            password: null,
          },
        },
      ],
    ]);
  });

  it.each(["close", "lock"])(
    "discards a waiting page when the reader must %s",
    async (reason) => {
      let finishCancel!: () => void;
      let cancels = 0;
      invoke.mockImplementation((command) =>
        command === "vault_view_cancel" && cancels++ === 0
          ? new Promise<void>((resolve) => {
              finishCancel = resolve;
            })
          : Promise.resolve(undefined),
      );
      const bridge = createVaultBridge();
      const cancellation = bridge.cancelView();
      const waiting = bridge.viewPage("record-1", 0, 1600);
      const discarded = expect(waiting).rejects.toMatchObject({
        code: "cancelled",
      });
      const closing = reason === "lock" ? bridge.lock() : bridge.cancelView();
      finishCancel();
      await Promise.all([cancellation, closing, discarded]);
      expect(
        invoke.mock.calls.some(([command]) => command === "vault_view_page"),
      ).toBe(false);
      expect(invoke).toHaveBeenLastCalledWith(
        reason === "lock" ? "vault_lock" : "vault_view_cancel",
      );
    },
  );

  it("reports cancellation failure without stranding the next page", async () => {
    let rejectCancel!: (reason: unknown) => void;
    const failure = { code: "FAKE_cancel_failure" };
    invoke.mockImplementation((command) =>
      command === "vault_view_cancel"
        ? new Promise<void>((_resolve, reject) => {
            rejectCancel = reject;
          })
        : Promise.resolve("FAKE rendered page"),
    );
    const bridge = createVaultBridge();
    const cancellation = bridge.cancelView();
    const reported = expect(cancellation).rejects.toBe(failure);
    const waiting = bridge.viewPage("record-1", 0, 1600);
    rejectCancel(failure);
    await reported;
    await expect(waiting).resolves.toBe("FAKE rendered page");
    expect(invoke).toHaveBeenLastCalledWith("vault_view_page", {
      request: { recordId: "record-1", page: 0, width: 1600, password: null },
    });
  });

  it("keeps pending cancellation state on its own bridge instance", async () => {
    let finishCancel!: () => void;
    invoke.mockImplementation((command) =>
      command === "vault_view_cancel"
        ? new Promise<void>((resolve) => {
            finishCancel = resolve;
          })
        : Promise.resolve(undefined),
    );
    const first = createVaultBridge();
    const second = createVaultBridge();
    const cancellation = first.cancelView();
    const waiting = first.viewPage("record-1", 0, 1000);
    await second.viewPage("record-2", 0, 800);
    expect(invoke).toHaveBeenLastCalledWith("vault_view_page", {
      request: { recordId: "record-2", page: 0, width: 800, password: null },
    });
    expect(invoke).toHaveBeenCalledTimes(2);
    finishCancel();
    await Promise.all([cancellation, waiting]);
    expect(invoke).toHaveBeenLastCalledWith("vault_view_page", {
      request: { recordId: "record-1", page: 0, width: 1000, password: null },
    });
  });

  it("sends a photo as one body: its target's length, the target, then the JPEG", async () => {
    const bridge = createVaultBridge();
    const sent: Uint8Array[] = [];
    invoke.mockImplementation(async (_command: string, body: Uint8Array) => {
      sent.push(body.slice());
      return { imported: ["photo-1"], skippedDuplicates: [] };
    });
    const jpeg = new Uint8Array([0xff, 0xd8, 0xff, 0xd9]);
    await bridge.savePhoto(
      "profile-1",
      ["folder-1"],
      "Photo, 17 paź 2026, 3.05 PM.jpg",
      jpeg,
    );
    expect(invoke).toHaveBeenCalledTimes(1);
    // No custom headers: WebView2 does not pass them on.
    expect(invoke.mock.calls[0]).toHaveLength(2);
    expect(invoke.mock.calls[0][0]).toBe("vault_save_photo");
    const [request] = sent;
    const length = new DataView(request.buffer).getUint32(0);
    expect(
      JSON.parse(new TextDecoder().decode(request.slice(4, 4 + length))),
    ).toEqual({
      profileId: "profile-1",
      folderIds: ["folder-1"],
      name: "Photo, 17 paź 2026, 3.05 PM.jpg",
    });
    expect([...request.slice(4 + length)]).toEqual([...jpeg]);
    // Its own copy of the photo is overwritten once the call is over.
    expect([...invoke.mock.calls[0][1]].every((byte) => byte === 0)).toBe(true);
    invoke.mockReset();
    invoke.mockResolvedValue(true);
    await expect(bridge.isPhoto("record-1")).resolves.toBe(true);
    expect(invoke).toHaveBeenLastCalledWith("vault_is_photo", {
      request: { recordId: "record-1" },
    });
    invoke.mockResolvedValue("data:image/jpeg;base64,/9j/");
    await expect(bridge.viewPhoto("record-1")).resolves.toBe(
      "data:image/jpeg;base64,/9j/",
    );
    expect(invoke).toHaveBeenLastCalledWith("vault_view_photo", {
      request: { recordId: "record-1" },
    });
  });

  it("clears its photo IPC copy on refusal while preserving the caller's bytes and original error", async () => {
    let finish!: (result: {
      imported: string[];
      skippedDuplicates: string[];
    }) => void;
    let refuse!: (error: unknown) => void;
    const pending = new Promise<{
      imported: string[];
      skippedDuplicates: string[];
    }>((resolve, reject) => {
      finish = resolve;
      refuse = reject;
    });
    let request!: Uint8Array;
    let dispatched!: Uint8Array;
    invoke.mockImplementation((command: string, body: Uint8Array) => {
      if (command !== "vault_save_photo" || !(body instanceof Uint8Array))
        throw new Error(
          `Unexpected photo IPC fixture call: ${String(command)}`,
        );
      request = body;
      // Observe what IPC receives at dispatch, without requiring the bridge
      // to retain its copy for the whole pending operation.
      dispatched = body.slice();
      return pending;
    });
    const jpeg = new Uint8Array([0xff, 0xd8, 0xff, 0x12, 0x34, 0xff, 0xd9]);
    const original = jpeg.slice();
    const refusal = { code: "storage", message: "FAKE photo save refused." };
    const outcome = createVaultBridge()
      .savePhoto("profile-1", ["folder-1"], "FAKE scan.jpg", jpeg)
      .catch((error: unknown) => error);
    try {
      expect(invoke).toHaveBeenCalledTimes(1);
      expect(invoke.mock.calls[0][0]).toBe("vault_save_photo");
      expect(dispatched.byteLength).toBeGreaterThan(jpeg.byteLength);
      expect(dispatched.slice(-jpeg.byteLength)).toEqual(original);
      refuse(refusal);
      expect(await outcome).toBe(refusal);
      expect(request.byteLength).toBe(dispatched.byteLength);
      expect(request.every((byte) => byte === 0)).toBe(true);
      expect(jpeg).toEqual(original);
      expect(invoke).toHaveBeenCalledTimes(1);
    } finally {
      finish({ imported: [], skippedDuplicates: [] });
      await outcome;
    }
  });

  it("sends the locked-PDF commands the native side registers (#54)", async () => {
    const bridge = createVaultBridge();
    invoke.mockResolvedValue(true);
    await expect(bridge.isLockedPdf("record-1")).resolves.toBe(true);
    expect(invoke).toHaveBeenLastCalledWith("vault_is_locked_pdf", {
      request: { recordId: "record-1" },
    });
    invoke.mockResolvedValue({ recordId: "copy-1", originalName: "FAKE" });
    await bridge.unlockPdf("record-1", PDF_PASSWORD);
    expect(invoke).toHaveBeenLastCalledWith("vault_unlock_pdf", {
      request: { recordId: "record-1", password: PDF_PASSWORD },
    });
    expect(isWrongPdfPassword({ code: "pdf_wrong_password" })).toBe(true);
    expect(isWrongPdfPassword({ code: "pdf_unlock_failed" })).toBe(false);
    expect(isWrongPdfPassword(null)).toBe(false);
  });

  it("reads error codes only from objects that carry them", () => {
    for (const check of [
      isLockedError,
      isCancelledError,
      isMissingVaultError,
    ]) {
      expect(check(null)).toBe(false);
      expect(check(undefined)).toBe(false);
      expect(check("locked")).toBe(false);
    }
    expect(isCancelledError({ code: "cancelled" })).toBe(true);
  });
});

describe("a backup refused over a damaged document", () => {
  const record = (id: string, profileId: string): VaultRecord => ({
    id,
    profileId,
    folderIds: [],
    displayName: "FAKE_Scan.pdf",
    sourceLabel: "Manual import",
    mediaType: "application/pdf",
    plaintextSize: 10,
    importedAtMs: Date.UTC(2026, 0, 15, 12),
    available: true,
  });
  const damaged = {
    code: "damaged_document",
    message: "A document in the vault is damaged.",
    recordId: "record-2",
  };

  it("names the document, and whose it is when there is more than one person", () => {
    const vault = {
      profiles: [
        { id: "p1", displayName: "Jamie", createdAtMs: 1 },
        { id: "p2", displayName: "Avery", createdAtMs: 1 },
      ],
      records: [record("record-1", "p1"), record("record-2", "p2")],
    };
    const named = namedDamage(damaged, vault) as { message: string };
    expect(humanValue(named.message)).toMatch(
      humanValue(
        /^No backup was saved: the document "FAKE_Scan\.pdf" \(added .+, in Avery's records\)/,
      ),
    );
    const alone = namedDamage(damaged, {
      profiles: [vault.profiles[1]],
      records: vault.records,
    }) as { message: string };
    expect(alone.message).not.toContain("records)");
  });

  it("keeps the note about what may be left where it was saved", () => {
    const vault = {
      profiles: [{ id: "p1", displayName: "Jamie", createdAtMs: 1 }],
      records: [record("record-2", "p1")],
    };
    const named = namedDamage(
      { ...damaged, note: "An empty file (0 bytes) may be left." },
      vault,
    );
    expect(humanValue(vaultErrorMessage(named))).toMatch(
      humanValue(
        /^No backup was saved: the document .* An empty file \(0 bytes\) may be left\.$/,
      ),
    );
  });

  it("leaves any other error, or a document it cannot find, as it was", () => {
    const vault = { profiles: [], records: [record("record-1", "p1")] };
    expect(namedDamage(damaged, vault)).toBe(damaged);
    const other = { code: "storage", message: "No." };
    expect(namedDamage(other, vault)).toBe(other);
  });
});

describe("error messages", () => {
  it("adds the note about how a failure came about", () => {
    expect(
      humanValue(
        vaultErrorMessage({
          code: "storage",
          message: "No backup was saved.",
          note: "An empty file (0 bytes) may be left.",
        }),
      ),
    ).toBe(
      humanValue("No backup was saved. An empty file (0 bytes) may be left."),
    );
    expect(
      humanValue(vaultErrorMessage({ code: "storage", message: "No." })),
    ).toBe(humanValue("No."));
  });

  it("names the boxes to check when what was typed is refused (#69)", () => {
    const refused = {
      code: "invalid",
      message: "Something you typed wasn't accepted. Check it and try again.",
    };
    expect(humanValue(vaultErrorMessage(refused, ["box.folderName"]))).toBe(
      humanValue("Check the folder name, then try again."),
    );
    expect(
      humanValue(
        vaultErrorMessage(refused, ["box.recoveryKey", "box.newPassphrase"]),
      ),
    ).toBe(
      humanValue(
        "Check the recovery key and the new passphrase, then try again.",
      ),
    );
    expect(
      humanValue(
        vaultErrorMessage(refused, [
          "box.name",
          "box.passphrase",
          "box.recoveryKey",
        ]),
      ),
    ).toBe(
      humanValue(
        "Check the name, the passphrase and the recovery key, then try again.",
      ),
    );
    // Without boxes, and for any other failure, the message is as it was.
    expect(humanValue(vaultErrorMessage(refused))).toBe(
      humanValue(refused.message),
    );
    expect(humanValue(vaultErrorMessage(refused, []))).toBe(
      humanValue(refused.message),
    );
    expect(
      humanValue(
        vaultErrorMessage({ code: "storage", message: "No." }, ["box.name"]),
      ),
    ).toBe(humanValue("No."));
  });

  it("names at setup only a box whose text the vault refuses (#69)", () => {
    expect(
      boxesWithControlCharacters([
        ["Jamie", "box.name"],
        ["river azimuth cobalt\tsparrow", "box.passphrase"],
      ]),
    ).toEqual(["box.passphrase"]);
    // Nothing typed that the vault refuses: no box takes the blame.
    expect(
      boxesWithControlCharacters([
        ["Jamie", "box.name"],
        ["river azimuth cobalt sparrow", "box.passphrase"],
      ]),
    ).toBeUndefined();
  });

  it("says how long to wait after several wrong tries", () => {
    const waiting = {
      code: "too_many_attempts",
      message:
        "There have been several wrong tries in a row. To slow down anyone guessing, myCarlos waits a little before the next one: what you typed was not checked.",
      retryAfterMs: 4_200,
    };
    expect(humanValue(vaultErrorMessage(waiting))).toBe(
      humanValue(`${waiting.message} Try again in 5 seconds.`),
    );
    expect(
      humanValue(vaultErrorMessage({ ...waiting, retryAfterMs: 900 })),
    ).toMatch(humanValue(/Try again in 1 second\.$/));
  });

  it("gives today on the patient's own calendar", () => {
    expect(localDateText(new Date(2026, 0, 5, 23, 59))).toBe("2026-01-05");
  });
});

describe("errors the app words itself, in the language in use (#46)", () => {
  afterEach(() => setLocaleOverride(null));
  const refused = { code: "invalid", message: "Native text." };

  it("names the boxes to check, joined as the language joins a list", () => {
    setLocaleOverride("fr");
    expect(
      humanValue(
        vaultErrorMessage(refused, ["box.recoveryKey", "box.newPassphrase"]),
      ),
    ).toBe(
      humanValue(
        "Vérifiez la clé de récupération et la nouvelle phrase secrète, puis réessayez.",
      ),
    );
    setLocaleOverride("pl");
    expect(
      humanValue(
        vaultErrorMessage(refused, [
          "box.name",
          "box.passphrase",
          "box.recoveryKey",
        ]),
      ),
    ).toBe(
      humanValue(
        "Proszę sprawdzić nazwę, hasło główne i klucz odzyskiwania, a potem spróbować ponownie.",
      ),
    );
    setLocaleOverride("es");
    expect(humanValue(vaultErrorMessage(refused, ["box.folderName"]))).toBe(
      humanValue("Revise el nombre de la carpeta y vuelva a intentarlo."),
    );
  });

  it("says a clinic portal asked to wait, and for how long if it said (#131)", () => {
    const asked = { code: "portal_rate_limited", message: "Native text." };
    setLocaleOverride("fr");
    expect(vaultErrorMessage(asked)).toBe(
      "Le portail de la clinique a demandé à myCarlos d’attendre avant de réessayer.",
    );
    expect(
      vaultErrorMessage({ code: "approval_reply_invalid", message: "Native." }),
    ).toBe(
      "La réponse du portail de la clinique au sujet de cette demande n’a pas pu être vérifiée. Elle n’a donc pas été utilisée. Communiquez avec votre clinique.",
    );
    expect(
      vaultErrorMessage({ code: "approval_still_open", message: "Native." }),
    ).toBe(
      "Cette demande d’approbation est toujours ouverte sur le portail de la clinique. Attendez qu’elle prenne fin avant d’en créer une nouvelle.",
    );
    setLocaleOverride("en");
    expect(
      humanValue(vaultErrorMessage({ ...asked, retryAfterMs: 30_000 })),
    ).toBe(
      "The clinic portal asked myCarlos to wait before trying again. Try again in 30 seconds.",
    );
  });

  it("says how long to wait with the language's plural forms", () => {
    setLocaleOverride("pl");
    const wait = (ms: number) =>
      vaultErrorMessage({
        code: "too_many_attempts",
        message: "X",
        retryAfterMs: ms,
      });
    expect(humanValue(wait(1000))).toBe(
      humanValue("X Proszę spróbować ponownie za 1 sekundę."),
    );
    expect(humanValue(wait(2000))).toBe(
      humanValue("X Proszę spróbować ponownie za 2 sekundy."),
    );
    expect(humanValue(wait(5000))).toBe(
      humanValue("X Proszę spróbować ponownie za 5 sekund."),
    );
    setLocaleOverride("pt-BR");
    expect(humanValue(wait(1000))).toBe(
      humanValue("X Tente de novo em 1 segundo."),
    );
  });

  it("words its own fallback, and a backup refused over a damaged document", () => {
    setLocaleOverride("es");
    expect(humanValue(vaultErrorMessage(null))).toBe(
      humanValue("No se pudo completar la operación en la bóveda."),
    );
    setLocaleOverride("pt-BR");
    const vault = {
      profiles: [
        { id: "p1", displayName: "Jamie", createdAtMs: 1 },
        { id: "p2", displayName: "Avery", createdAtMs: 1 },
      ],
      records: [
        {
          id: "record-2",
          profileId: "p2",
          folderIds: [],
          displayName: "FAKE_Scan.pdf",
          sourceLabel: "Manual import",
          mediaType: "application/pdf",
          plaintextSize: 10,
          importedAtMs: Date.UTC(2026, 0, 15, 12),
          available: true,
        },
      ],
    };
    const named = namedDamage(
      { code: "damaged_document", message: "Native.", recordId: "record-2" },
      vault,
    ) as { message: string };
    // The date as the computer writes it, in a Portuguese sentence.
    const date = new Date(Date.UTC(2026, 0, 15, 12)).toLocaleDateString();
    expect(humanValue(named.message)).toContain(
      humanValue(
        `Nenhuma cópia de segurança foi salva: o documento “FAKE_Scan.pdf” (adicionado em ${date}, nos documentos de Avery)`,
      ),
    );
    // A Canadian computer writes 2026-01-15 whatever language myCarlos uses
    // (Ben, 21 Oct, kept 28 Oct), and the message is worded when it is read.
    setDeviceLocale("en-CA");
    for (const locale of ["fr", "pt-BR"] as const) {
      setLocaleOverride(locale);
      expect(named.message, locale).toContain("2026-01-15");
    }
  });
});

describe("native snapshot capture metadata", () => {
  it("preserves capture stamps in every snapshot-returning native result", async () => {
    invoke.mockReset();
    const snapshot = {
      capture: {
        epoch: "00000000-0000-4000-8000-000000000185",
        sequence: Number.MAX_SAFE_INTEGER,
      },
      profiles: [],
      folders: [],
      records: [],
      recovery: null,
    };
    const bridge = createVaultBridge();
    for (const read of [
      () => bridge.create("FAKE passphrase", "FAKE Person"),
      () => bridge.unlock("FAKE passphrase"),
      () => bridge.snapshot(),
      () => bridge.confirmRecoveryKey([{ index: 0, value: "FAKE" }]),
    ]) {
      invoke.mockResolvedValueOnce(snapshot);
      expect(await read()).toEqual(snapshot);
    }
    const recovered = { passphraseReplaced: true, snapshot };
    invoke.mockResolvedValueOnce(recovered);
    expect(await bridge.recover("FAKE key", "FAKE replacement")).toEqual(
      recovered,
    );
    expect(invoke.mock.calls.map(([command]) => command)).toEqual([
      "vault_create",
      "vault_unlock",
      "vault_snapshot",
      "vault_recovery_key_confirm",
      "vault_recover",
    ]);
  });
});

describe("localized native presentation contracts", () => {
  it("sends only the selected locale and operation data to native confirmations", async () => {
    invoke.mockReset();
    invoke.mockResolvedValue(null);
    setLocaleOverride("fr");
    const bridge = createVaultBridge();
    await bridge.confirmRecoveryKey([{ index: 0, value: "FAKE" }]);
    await bridge.saveRecoveryKit();
    await bridge.pickRestoreSource();
    await bridge.restore("pick", { passphrase: "FAKE" }, true);
    await bridge.pickImportFiles("person", []);
    await bridge.reset("RESET MYCARLOS VAULT");
    expect(invoke.mock.calls).toEqual([
      [
        "vault_recovery_key_confirm",
        { locale: "fr", request: { groups: [{ index: 0, value: "FAKE" }] } },
      ],
      ["vault_recovery_kit_save", { locale: "fr" }],
      ["vault_restore_pick", { locale: "fr" }],
      [
        "vault_restore",
        {
          locale: "fr",
          request: {
            pickId: "pick",
            passphrase: "FAKE",
            replace: true,
            localDate: expect.stringMatching(/^\d{4}-\d{2}-\d{2}$/),
          },
        },
      ],
      [
        "vault_import_pick",
        { locale: "fr", request: { profileId: "person", folderIds: [] } },
      ],
      [
        "vault_reset",
        { locale: "fr", request: { confirmation: "RESET MYCARLOS VAULT" } },
      ],
    ]);
  });
  it("retains a damaged document identity and resolves its existing message again on language change", () => {
    setLocaleOverride("en");
    const error = namedDamage(
      { code: "damaged_document", recordId: "record", message: "Native" },
      {
        profiles: [
          { id: "person", displayName: "FAKE {where}", createdAtMs: 1 },
        ],
        records: [
          {
            id: "record",
            profileId: "person",
            folderIds: [],
            displayName: "FAKE_{where}.pdf",
            sourceLabel: "Manual import",
            mediaType: "application/pdf",
            plaintextSize: 1,
            importedAtMs: Date.UTC(2026, 0, 15, 12),
            available: false,
          },
        ],
      },
    ) as { message: string };
    expect(humanValue(error.message)).toContain(
      humanValue('No backup was saved: the document "FAKE_{where}.pdf"'),
    );
    setLocaleOverride("pt-BR");
    expect(humanValue(error.message)).toContain(
      humanValue("Nenhuma cópia de segurança foi salva"),
    );
    expect(humanValue(error.message)).toContain(humanValue("FAKE_{where}.pdf"));
    expect(humanValue(vaultErrorMessage(error))).toBe(
      humanValue(error.message),
    );
  });

  it("says a vault or backup a newer myCarlos saved needs an update, not that it is damaged", () => {
    const vault = { code: "vault_newer_format", message: "Native text." };
    const backup = { code: "backup_newer_format", message: "Native text." };
    expect(vaultErrorMessage(vault)).toBe(
      "This vault was saved by a newer version of myCarlos. Update myCarlos to open it. Nothing was changed.",
    );
    expect(vaultErrorMessage(backup)).toBe(
      "This backup was saved by a newer version of myCarlos. Update myCarlos to restore it. Nothing on this device was changed.",
    );
    setLocaleOverride("fr");
    expect(vaultErrorMessage(vault)).toBe(
      "Ce coffre-fort a été enregistré par une version plus récente de myCarlos. Mettez myCarlos à jour pour l’ouvrir. Rien n’a été modifié.",
    );
    setLocaleOverride("es");
    expect(vaultErrorMessage(backup)).toBe(
      "Esta copia de seguridad se guardó con una versión más reciente de myCarlos. Actualice myCarlos para restaurarla. No se cambió nada en este dispositivo.",
    );
    setLocaleOverride("pl");
    expect(vaultErrorMessage(vault)).toBe(
      "Ten sejf został zapisany przez nowszą wersję myCarlos. Proszę zaktualizować myCarlos, aby go otworzyć. Nic nie zostało zmienione.",
    );
    setLocaleOverride("pt-BR");
    expect(vaultErrorMessage(backup)).toBe(
      "Esta cópia de segurança foi salva por uma versão mais recente do myCarlos. Atualize o myCarlos para restaurá-la. Nada foi alterado neste dispositivo.",
    );
    // Any other code keeps the native text, and a code that only looks
    // like an object key is not one.
    expect(vaultErrorMessage({ code: "corrupt", message: "Native." })).toBe(
      "Native.",
    );
    expect(vaultErrorMessage({ code: "toString", message: "Native." })).toBe(
      "Native.",
    );
  });
});

describe("the Android native PDF reader bridge (#358)", () => {
  const labels = {
    close: "Close",
    previous: "Previous page",
    next: "Next page",
    zoomIn: "Zoom in",
    zoomOut: "Zoom out",
    page: "Page {page} of {total}, picture of the letter",
    pageStatus: "Page {page} of {total}",
    pageFailed: "Page {page} of {total} cannot be shown.",
  };

  beforeEach(() => {
    invoke.mockReset();
  });

  it("passes only a record ID and the reader's words, forwards activity and stops on close", async () => {
    let resolve!: () => void;
    invoke.mockReturnValue(
      new Promise<void>((done) => {
        resolve = done;
      }),
    );
    const listener = vi.fn();
    window.addEventListener(NATIVE_READER_ACTIVITY_EVENT, listener);
    try {
      const opened = createVaultBridge().readAndroidPdf!("FAKE record", labels);
      const [command, args] = invoke.mock.calls[0];
      expect(command).toBe("vault_read_android_pdf");
      // No document bytes, path or password: an ID and words.
      expect(Object.keys(args.request).sort()).toEqual(["labels", "recordId"]);
      expect(args.request.labels).toEqual(labels);
      args.activity.onmessage(null);
      expect(listener).toHaveBeenCalledOnce();
      resolve();
      await opened;
      args.activity.onmessage(null);
      expect(listener).toHaveBeenCalledOnce();
    } finally {
      window.removeEventListener(NATIVE_READER_ACTIVITY_EVENT, listener);
    }
  });

  it("waits for an earlier reader cancellation before opening the native PDF", async () => {
    let finish!: () => void;
    invoke.mockImplementation((command) =>
      command === "vault_view_cancel"
        ? new Promise<void>((resolve) => {
            finish = resolve;
          })
        : Promise.resolve(undefined),
    );
    const bridge = createVaultBridge();
    const cancelled = bridge.cancelView();
    const opened = bridge.readAndroidPdf!("FAKE record", labels);
    expect(invoke).toHaveBeenCalledTimes(1);
    finish();
    await Promise.all([cancelled, opened]);
    expect(invoke).toHaveBeenLastCalledWith(
      "vault_read_android_pdf",
      expect.objectContaining({
        request: { recordId: "FAKE record", labels },
      }),
    );
  });

  it.each(["close", "lock"] as const)(
    "discards a queued native open after %s",
    async (reason) => {
      let finish!: () => void;
      invoke.mockImplementation((command) =>
        command === "vault_view_cancel"
          ? new Promise<void>((resolve) => {
              finish = resolve;
            })
          : Promise.resolve(undefined),
      );
      const bridge = createVaultBridge();
      const cancelled = bridge.cancelView();
      const opened = bridge.readAndroidPdf!("FAKE record", labels);
      const refused = expect(opened).rejects.toMatchObject({
        code: "cancelled",
      });
      const closed = reason === "lock" ? bridge.lock() : bridge.cancelView();
      finish();
      await Promise.all([cancelled, refused, closed]);
      expect(
        invoke.mock.calls.some(
          ([command]) => command === "vault_read_android_pdf",
        ),
      ).toBe(false);
    },
  );
});

describe("video through the native vault (#359)", () => {
  beforeEach(() => invoke.mockReset());

  it("sends the commands the native side registers, a piece as base64 with its number", async () => {
    const bridge = createVaultBridge();
    invoke.mockResolvedValue({ recordingId: "recording-1" });
    await bridge.videoStart("profile-1", ["folder-1"], "FAKE clip.mp4");
    invoke.mockResolvedValue({ nextSequence: 4 });
    // 70,000 bytes: more than one slice of the encoder, every byte different.
    const piece = Uint8Array.from({ length: 70_000 }, (_, n) => n % 251);
    await bridge.videoAppend("recording-1", 3, piece);
    invoke.mockResolvedValue({ freeBytes: 1, level: "ok", canRecord: true });
    await bridge.videoSpace();
    invoke.mockResolvedValue(undefined);
    await bridge.videoPause("recording-1");
    await bridge.videoResume("recording-1");
    invoke.mockResolvedValue({ recordId: "video-1" });
    await bridge.videoStop("recording-1");
    await bridge.videoRecover("recording-1", true);
    expect(invoke.mock.calls.map(([name]) => name)).toEqual([
      "vault_video_start",
      "vault_video_append",
      "vault_video_space",
      "vault_video_pause",
      "vault_video_resume",
      "vault_video_stop",
      "vault_video_recover",
    ]);
    expect(invoke.mock.calls[0]![1]).toEqual({
      request: {
        profileId: "profile-1",
        folderIds: ["folder-1"],
        name: "FAKE clip.mp4",
      },
    });
    const append = invoke.mock.calls[1]![1] as {
      request: { recordingId: string; sequence: number; data: string };
    };
    expect(append.request.recordingId).toBe("recording-1");
    expect(append.request.sequence).toBe(3);
    // The text decodes to exactly the bytes sent.
    const decoded = Uint8Array.from(atob(append.request.data), (c) =>
      c.charCodeAt(0),
    );
    expect(decoded).toEqual(piece);
    expect(invoke.mock.calls[6]![1]).toEqual({
      request: { recordingId: "recording-1", keep: true },
    });
  });

  it("opens a video for playback by token and gives the address the platform shows", async () => {
    const bridge = createVaultBridge();
    const token = "a".repeat(64);
    invoke.mockResolvedValue({ token, totalBytes: 123 });
    const opened = await bridge.videoOpen("video-1");
    expect(invoke).toHaveBeenCalledWith("vault_video_open", {
      request: { recordId: "video-1" },
    });
    expect(opened).toEqual({
      token,
      totalBytes: 123,
      url: `mycarlos-video://localhost/${token}`,
    });
    expect(convertFileSrc).toHaveBeenCalledWith(token, "mycarlos-video");
    invoke.mockResolvedValue(undefined);
    await bridge.videoClose(token);
    expect(invoke).toHaveBeenLastCalledWith("vault_video_close", {
      request: { token },
    });
  });

  it("asks whether a document is a video and lists what a lock or a crash left", async () => {
    const bridge = createVaultBridge();
    invoke.mockResolvedValue(true);
    expect(await bridge.isVideo("video-1")).toBe(true);
    expect(invoke).toHaveBeenLastCalledWith("vault_is_video", {
      request: { recordId: "video-1" },
    });
    invoke.mockResolvedValue({ recordings: [], unreadable: 0 });
    await bridge.videoPending();
    expect(invoke).toHaveBeenLastCalledWith("vault_video_pending");
  });
});
