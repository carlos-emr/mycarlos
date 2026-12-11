import { afterEach, beforeEach, describe, expect, it } from "vitest";
import { UiError, deferredText, setLocaleOverride, t } from "./i18n";
import {
  hasVaultErrorCode,
  isCancelledError,
  isLockedError,
  isMissingVaultError,
  isRecoveryKeyTypo,
  isRecoveryModeError,
  isRestoreUnfinished,
  isWrongPdfPassword,
  vaultErrorMessage,
  vaultErrorNote,
} from "./vault";

// What a failed vault operation says, for the two shapes that were not yet exercised: an error the
// screen made itself (plain or deferred text), and the note a refusal carries. FAKE values only.

beforeEach(() => setLocaleOverride("en"));
afterEach(() => setLocaleOverride(null));

describe("an error the screen made itself", () => {
  it("says its plain text as it is", () => {
    expect(vaultErrorMessage(new UiError("FAKE: plain refusal"))).toBe(
      "FAKE: plain refusal",
    );
  });

  it("renders deferred text when it is asked for, in the language then in use", () => {
    let language = "first";
    const error = new UiError(deferredText(() => `FAKE ${language}`));
    language = "second";
    expect(vaultErrorMessage(error)).toBe("FAKE second");
  });
});

describe("a native refusal with its own wording", () => {
  it("explains a new-marker capacity refusal without promising a retry will clear it", () => {
    expect(vaultErrorMessage({ code: "new_marker_capacity" })).toBe(
      "myCarlos couldn't safely update which clinic documents have been seen. Their New and Cleared status is unchanged.",
    );
  });

  it("explains that importing the handover would lose previous names", () => {
    expect(vaultErrorMessage({ code: "profile_aliases_too_many" })).toBe(
      "This file lists more distinct previous names than this vault can keep. Importing it would lose names.",
    );
  });
});

describe("the note a failure carries", () => {
  it("is none for something that is not an object, or an object without a note", () => {
    expect(vaultErrorNote("a string")).toBeNull();
    expect(vaultErrorNote(null)).toBeNull();
    expect(vaultErrorNote(undefined)).toBeNull();
    expect(vaultErrorNote(42)).toBeNull();
    expect(vaultErrorNote({})).toBeNull();
    expect(vaultErrorNote({ note: 7 })).toBeNull();
  });

  it("is a plain note as it is", () => {
    expect(vaultErrorNote({ note: "FAKE: a plain note" })).toBe(
      "FAKE: a plain note",
    );
  });

  it("is a known note key in the language in use, ahead of a plain note", () => {
    expect(
      vaultErrorNote({ noteKey: "error.fallback", note: "FAKE: ignored" }),
    ).toBe(t("error.fallback"));
  });

  it("ignores a note key the app does not have", () => {
    expect(vaultErrorNote({ noteKey: "no.such.key", note: "FAKE: kept" })).toBe(
      "FAKE: kept",
    );
    expect(vaultErrorNote({ noteKey: "no.such.key" })).toBeNull();
  });
});

describe("the refusal codes the screens act on", () => {
  // Each check answers for its own native code only: a screen that took one refusal for another
  // would, for example, offer "try the password again" for a damaged file.
  const checks: [(error: unknown) => boolean, string][] = [
    [isLockedError, "locked"],
    [isRecoveryModeError, "recovery_mode"],
    [isWrongPdfPassword, "pdf_wrong_password"],
    [isCancelledError, "cancelled"],
    [isRecoveryKeyTypo, "recovery_key_typo"],
    [isRestoreUnfinished, "restore_unfinished"],
    [isMissingVaultError, "missing"],
  ];

  it("is true for its own code and false for every other one", () => {
    for (const [check, own] of checks) {
      for (const [, code] of checks) {
        expect(check({ code, message: "FAKE" }), `${own} vs ${code}`).toBe(
          code === own,
        );
      }
    }
  });

  it("is false for anything that is not an object carrying the code", () => {
    for (const [check, own] of checks) {
      for (const error of [null, undefined, own, 0, {}, { code: null }]) {
        expect(check(error), `${own} vs ${String(error)}`).toBe(false);
      }
      // The code itself must match exactly: no case folding, no prefix.
      expect(check({ code: own.toUpperCase() })).toBe(false);
      expect(check({ code: `${own}_more` })).toBe(false);
    }
  });

  it("answers for any code asked about, through hasVaultErrorCode", () => {
    expect(hasVaultErrorCode({ code: "FAKE_code" }, "FAKE_code")).toBe(true);
    expect(hasVaultErrorCode({ code: "FAKE_code" }, "FAKE_other")).toBe(false);
    expect(hasVaultErrorCode(new Error("FAKE_code"), "FAKE_code")).toBe(false);
  });
});
