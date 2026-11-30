import { afterEach, describe, expect, it, vi } from "vitest";
import { createPlatformBridge } from "./platform";

/** The browser preview's platform bridge: what it says about itself and how it asks for a PDF. It
 * exists only for the nonpersistent browser preview; the native app imports through the vault bridge. */
describe("the browser preview's platform bridge", () => {
  afterEach(() => {
    vi.restoreAllMocks();
  });

  /** Captures the input the bridge builds and "clicks", without opening a real file chooser. */
  function captureInput() {
    const captured: { input: HTMLInputElement | null } = { input: null };
    vi.spyOn(HTMLInputElement.prototype, "click").mockImplementation(function (
      this: HTMLInputElement,
    ) {
      captured.input = this;
    });
    return captured;
  }

  /** Gives the captured input the files the patient "chose" (a FileList is not constructible). */
  function chooseFiles(input: HTMLInputElement, files: File[]) {
    Object.defineProperty(input, "files", {
      configurable: true,
      value: {
        item: (index: number) => files[index] ?? null,
        length: files.length,
      },
    });
  }

  it("says it is the browser preview, not the native app", async () => {
    const info = await createPlatformBridge().getRuntimeInfo();
    expect(info).toEqual({
      platform: "Browser preview",
      architecture: "web",
      appVersion: "0.1.0",
      message: "Hello from the shared web UI",
      native: false,
    });
  });

  it("asks for a PDF with a file input that accepts PDFs only", async () => {
    const captured = captureInput();
    const pending = createPlatformBridge().selectPdf();
    expect(captured.input).not.toBeNull();
    expect(captured.input?.type).toBe("file");
    expect(captured.input?.accept).toBe("application/pdf,.pdf");
    // Nothing is chosen yet, so the promise has not settled; end it so the test leaves nothing open.
    captured.input?.dispatchEvent(new Event("cancel"));
    await expect(pending).resolves.toBeNull();
  });

  it("gives back the name and size of the file the patient chose", async () => {
    const captured = captureInput();
    const pending = createPlatformBridge().selectPdf();
    const file = new File([new Uint8Array(3)], "FAKE_Avery_Letter.pdf", {
      type: "application/pdf",
    });
    chooseFiles(captured.input!, [file]);
    captured.input!.dispatchEvent(new Event("change"));
    await expect(pending).resolves.toEqual({
      name: "FAKE_Avery_Letter.pdf",
      sizeBytes: 3,
    });
  });

  it("gives back nothing when the chooser closes with no file", async () => {
    const captured = captureInput();
    const pending = createPlatformBridge().selectPdf();
    chooseFiles(captured.input!, []);
    captured.input!.dispatchEvent(new Event("change"));
    await expect(pending).resolves.toBeNull();
  });

  it("gives back nothing when the patient cancels the chooser", async () => {
    const captured = captureInput();
    const pending = createPlatformBridge().selectPdf();
    captured.input!.dispatchEvent(new Event("cancel"));
    await expect(pending).resolves.toBeNull();
  });

  it("answers only the first event: a later change cannot replace a cancel", async () => {
    const captured = captureInput();
    const pending = createPlatformBridge().selectPdf();
    captured.input!.dispatchEvent(new Event("cancel"));
    chooseFiles(captured.input!, [
      new File([new Uint8Array(1)], "FAKE_late.pdf", {
        type: "application/pdf",
      }),
    ]);
    captured.input!.dispatchEvent(new Event("change"));
    await expect(pending).resolves.toBeNull();
  });
});
