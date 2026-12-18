import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { cloudErrorCode } from "./cloudAi";
import { cloudAiNativeBridge } from "./cloudAiNative";
import { setLocaleOverride } from "./i18n";

// The page's end of the cloud AI commands, by itself. The argument names are checked against Rust
// by commandArgumentContract.test.ts; these are the bridge's own steps: a prepare the native side
// refused becomes the "recheck" failure the send step reads, and a send carries the language the
// page is in at that moment. FAKE data only.

const native = vi.hoisted(() => ({ invoke: vi.fn() }));
vi.mock("@tauri-apps/api/core", () => ({ invoke: native.invoke }));

const PREPARED = {
  exchangeId: "00000000-0000-4000-8000-000000000001",
  characters: 120,
  estimatedTokens: 30,
  estimatedCostUsd: null,
  modelLabel: "FAKE model",
};
const REQUEST = { text: "FAKE text" } as unknown as Parameters<
  typeof cloudAiNativeBridge.prepare
>[0];

beforeEach(() => native.invoke.mockReset());
afterEach(() => setLocaleOverride(null));

describe("cloudAiNativeBridge", () => {
  it("hands back what the native side prepared", async () => {
    native.invoke.mockResolvedValueOnce({ prepared: PREPARED, hits: [] });
    await expect(cloudAiNativeBridge.prepare(REQUEST)).resolves.toEqual(
      PREPARED,
    );
    expect(native.invoke).toHaveBeenCalledWith("cloud_send_prepare", {
      request: REQUEST,
    });
  });

  it("turns a prepare the native side refused into a recheck, with where it found what it refused", async () => {
    const hits = [
      { start: 4, end: 9 },
      { start: 20, end: 31 },
    ];
    native.invoke.mockResolvedValueOnce({ prepared: null, hits });
    const failure: unknown = await cloudAiNativeBridge.prepare(REQUEST).then(
      () => "prepared",
      (error: unknown) => error,
    );
    expect(cloudErrorCode(failure)).toBe("recheck");
    expect((failure as { hits: unknown }).hits).toEqual(hits);
  });

  it("lets a native failure through as it came", async () => {
    const refusal = { code: "locked" };
    native.invoke.mockRejectedValueOnce(refusal);
    await expect(cloudAiNativeBridge.prepare(REQUEST)).rejects.toBe(refusal);
  });

  it("sends in the language the page is in when it sends, not when it loaded", async () => {
    native.invoke.mockResolvedValue({ kind: "answer" });
    setLocaleOverride("en");
    await cloudAiNativeBridge.send(PREPARED.exchangeId);
    setLocaleOverride("fr");
    await cloudAiNativeBridge.send(PREPARED.exchangeId);
    expect(native.invoke.mock.calls).toEqual([
      ["cloud_send", { exchangeId: PREPARED.exchangeId, locale: "en" }],
      ["cloud_send", { exchangeId: PREPARED.exchangeId, locale: "fr" }],
    ]);
  });
});
