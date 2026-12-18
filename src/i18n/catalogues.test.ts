import { describe, expect, it, onTestFinished } from "vitest";
import formattingErrors from "./locales/fluent/formatting-errors.json" with { type: "json" };
import {
  CATALOGUE_SOURCES,
  fluentBundle,
  formattingFailure,
} from "./catalogues";
import { MESSAGE_KEYS, fluentId } from "./locales/fluent/keys";
import { LOCALES, type Locale } from "./types";

// Fluent's isolation marks around an argument: FIRST STRONG ISOLATE and POP DIRECTIONAL ISOLATE.
const FSI = String.fromCodePoint(0x2068);
const PDI = String.fromCodePoint(0x2069);

/** Swaps one locale's catalogue for this test only. Bundles are cached per locale, so a test that
 * swaps one builds that locale's bundle first, in this file of its own. */
function swapCatalogue(locale: Locale, source: string) {
  const original = CATALOGUE_SOURCES[locale];
  CATALOGUE_SOURCES[locale] = source;
  onTestFinished(() => {
    CATALOGUE_SOURCES[locale] = original;
  });
}

describe("formattingFailure", () => {
  it("is each locale's own sentence", () => {
    for (const locale of LOCALES) {
      expect(formattingFailure(locale)).toBe(formattingErrors[locale]);
    }
    expect(new Set(LOCALES.map(formattingFailure)).size).toBe(LOCALES.length);
  });

  it("falls back to English for a locale it has no sentence for, also a prototype name", () => {
    expect(formattingFailure("xx" as Locale)).toBe(formattingErrors.en);
    expect(formattingFailure("__proto__" as Locale)).toBe(formattingErrors.en);
    expect(formattingFailure("toString" as Locale)).toBe(formattingErrors.en);
  });
});

describe("fluentBundle", () => {
  it("builds each locale's bundle once, separately with and without isolation marks", () => {
    const isolated = fluentBundle("fr");
    expect(fluentBundle("fr")).toBe(isolated);
    expect(fluentBundle("fr", true)).toBe(isolated);
    const plain = fluentBundle("fr", false);
    expect(plain).not.toBe(isolated);
    expect(fluentBundle("fr", false)).toBe(plain);
    expect(fluentBundle("es")).not.toBe(isolated);
    expect(isolated.locales).toEqual(["fr"]);
  });

  it("isolates arguments only when asked to", () => {
    // A message of text and plain arguments only, such as "… {$date} …".
    const variables = (candidate: (typeof MESSAGE_KEYS)[number]) => {
      const pattern = fluentBundle("en").getMessage(fluentId(candidate))?.value;
      if (!Array.isArray(pattern) || pattern.length < 2) return [];
      const names: string[] = [];
      for (const part of pattern) {
        if (typeof part === "string") continue;
        if (part.type !== "var") return [];
        names.push(part.name);
      }
      return names;
    };
    const key = MESSAGE_KEYS.find((candidate) => variables(candidate).length);
    expect(key, "a message with an argument").toBeDefined();
    const args = Object.fromEntries(
      variables(key!).map((name) => [name, "FAKE"]),
    );
    const show = (useIsolating: boolean) => {
      const bundle = fluentBundle("en", useIsolating);
      const errors: Error[] = [];
      const text = bundle.formatPattern(
        bundle.getMessage(fluentId(key!))!.value!,
        args,
        errors,
      );
      expect(errors).toEqual([]);
      return text;
    };
    expect(show(true)).toContain(`${FSI}FAKE${PDI}`);
    expect(show(false)).toContain("FAKE");
    expect(show(false)).not.toContain(FSI);
    expect(show(false)).not.toContain(PDI);
  });

  it("refuses a catalogue that defines a message twice, naming the locale and the message", () => {
    // Fluent skips text it cannot parse without a word; a message defined twice is what it reports.
    const [first] = MESSAGE_KEYS;
    swapCatalogue(
      "pl",
      `${CATALOGUE_SOURCES.pl}\n${fluentId(first)} = FAKE second copy\n`,
    );
    expect(() => fluentBundle("pl")).toThrow(
      `Invalid Fluent resource for pl: Error: Attempt to override an existing message: "${fluentId(first)}"`,
    );
  });

  it("refuses a catalogue that lacks a message, naming the locale and the key", () => {
    const [first] = MESSAGE_KEYS;
    swapCatalogue(
      "zh-TW",
      CATALOGUE_SOURCES["zh-TW"]
        .split("\n")
        .filter((line) => !line.startsWith(`${fluentId(first)} =`))
        .join("\n"),
    );
    expect(() => fluentBundle("zh-TW")).toThrow(
      `Missing bundled message: zh-TW/${first}`,
    );
  });
});
