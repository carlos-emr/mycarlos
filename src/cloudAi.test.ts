import { afterEach, describe, expect, it, vi } from "vitest";
import {
  cloudAiBuild,
  cloudErrorCode,
  cloudKeyRefusal,
  cloudTextMayHaveArrived,
  type CloudKeyRefusal,
} from "./cloudAi";

// How the page reads the cloud AI failures the native side sends, and the build flag, by
// themselves. The settings and send-step tests reach them through the screen with well-formed
// failures; these cover the shapes a failure may arrive in. FAKE data only.

afterEach(() => vi.unstubAllEnvs());

const REFUSALS: CloudKeyRefusal[] = [
  "badShape",
  "adminKey",
  "duplicate",
  "tooMany",
  "badLabel",
];

describe("cloudAiBuild", () => {
  it("is on only in a build made with VITE_CLOUD_AI=1, read when asked", () => {
    vi.stubEnv("VITE_CLOUD_AI", "1");
    expect(cloudAiBuild()).toBe(true);
    for (const other of ["0", "true", "", " 1"]) {
      vi.stubEnv("VITE_CLOUD_AI", other);
      expect(cloudAiBuild()).toBe(false);
    }
  });
});

describe("cloudKeyRefusal", () => {
  it("names each refusal the native side can give", () => {
    for (const refusal of REFUSALS)
      expect(cloudKeyRefusal({ code: refusal })).toBe(refusal);
  });

  it("is null for any other failure, whatever shape it has", () => {
    for (const other of [
      { code: "locked" },
      { code: "BADSHAPE" },
      { code: ["badShape"] },
      { message: "badShape" },
      "badShape",
      null,
      undefined,
      42,
    ])
      expect(cloudKeyRefusal(other)).toBeNull();
  });
});

describe("cloudErrorCode", () => {
  it("is the code a failure carries, and null when it carries no text code", () => {
    expect(cloudErrorCode({ code: "recheck", hits: [] })).toBe("recheck");
    expect(cloudErrorCode({ code: "" })).toBe("");
    for (const other of [{ code: 7 }, { code: null }, {}, "recheck", null])
      expect(cloudErrorCode(other)).toBeNull();
  });
});

describe("cloudTextMayHaveArrived", () => {
  it("is true only when the native side says the text may have reached the provider", () => {
    expect(
      cloudTextMayHaveArrived({ messageKey: "cloudAi.sendMayHaveArrived" }),
    ).toBe(true);
    for (const other of [
      { messageKey: "cloudAi.sendFailed" },
      { code: "cloudAi.sendMayHaveArrived" },
      "cloudAi.sendMayHaveArrived",
      null,
      undefined,
    ])
      expect(cloudTextMayHaveArrived(other)).toBe(false);
  });
});
