import { afterEach, beforeEach, describe, expect, it } from "vitest";
import { setLocaleOverride, t } from "./core";
import { UiError, deferredText, joinText, message, resolveText } from "./text";

// Deferred app copy: text kept as a description and rendered when it is shown, so a refusal or a
// result already on screen follows a change of language. FAKE values only.

beforeEach(() => setLocaleOverride("en"));
afterEach(() => setLocaleOverride(null));

describe("resolveText", () => {
  it("gives plain text as it is and renders a description each time it is asked", () => {
    expect(resolveText("FAKE plain")).toBe("FAKE plain");
    let renders = 0;
    const described = { render: () => `FAKE render ${++renders}` };
    expect(resolveText(described)).toBe("FAKE render 1");
    expect(resolveText(described)).toBe("FAKE render 2");
  });
});

describe("message", () => {
  it("renders in the language in use when shown, not when it was made", () => {
    const notSaved = message("personDetails.notSaved");
    const english = resolveText(notSaved);
    expect(english).toBe(t("personDetails.notSaved"));
    setLocaleOverride("fr");
    expect(resolveText(notSaved)).toBe(t("personDetails.notSaved"));
    expect(resolveText(notSaved)).not.toBe(english);
  });

  it("reads parameters given as a function again at every render", () => {
    let min = 8;
    const length = message("checklist.length", () => ({ min }));
    expect(resolveText(length)).toBe(t("checklist.length", { min: 8 }));
    min = 12;
    expect(resolveText(length)).toBe(t("checklist.length", { min: 12 }));
    // Plain parameters are read from the object given, at every render.
    const fixed = message("checklist.length", { min: 8 });
    expect(resolveText(fixed)).toBe(t("checklist.length", { min: 8 }));
  });

  it("keeps a nested description deferred (deferredText of a description)", () => {
    let word = "first";
    const outer = deferredText(() => deferredText(() => `FAKE ${word}`));
    word = "second";
    expect(resolveText(outer)).toBe("FAKE second");
  });
});

describe("joinText", () => {
  it("joins the parts with one space and leaves out missing or empty ones", () => {
    expect(
      resolveText(
        joinText(
          "FAKE one",
          null,
          "",
          undefined,
          deferredText(() => ""),
        ),
      ),
    ).toBe("FAKE one");
    expect(resolveText(joinText("FAKE one", null, "FAKE two"))).toBe(
      "FAKE one FAKE two",
    );
    expect(resolveText(joinText())).toBe("");
    expect(resolveText(joinText(null, undefined))).toBe("");
  });

  it("renders every part again when shown, so a joined result follows the language", () => {
    const joined = joinText("FAKE saved.", message("personDetails.notSaved"));
    expect(resolveText(joined)).toBe(
      `FAKE saved. ${t("personDetails.notSaved")}`,
    );
    setLocaleOverride("fr");
    expect(resolveText(joined)).toBe(
      `FAKE saved. ${t("personDetails.notSaved")}`,
    );
  });
});

describe("UiError", () => {
  it("carries its text for later renders and its first rendering as the message", () => {
    const error = new UiError(message("personDetails.notSaved"));
    expect(error).toBeInstanceOf(Error);
    expect(error.message).toBe(t("personDetails.notSaved"));
    setLocaleOverride("fr");
    // The message was fixed when the error was made; the text it keeps is rendered afresh.
    expect(error.message).not.toBe(t("personDetails.notSaved"));
    expect(resolveText(error.uiText)).toBe(t("personDetails.notSaved"));
    expect(new UiError("FAKE plain").message).toBe("FAKE plain");
  });
});
