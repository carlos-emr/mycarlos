#!/usr/bin/env node
// Checks that the iPhone's permission prompts say what the app does with the permission there (#422).
//
//   node scripts/check-purpose-strings.mjs              the repository: Info.ios.plist, strings.json,
//                                                       the catalogues and the code's platform lists
//   node scripts/check-purpose-strings.mjs --app X.app  also a built app: its Info.plist and each
//                                                       language's <lang>.lproj/InfoPlist.strings carry
//                                                       the same words (macOS reads binary plists with
//                                                       plutil; elsewhere only text forms can be read)
//
// App Review refuses a purpose string that does not describe the use (guideline 5.1.1). Until #422,
// the iPhone's camera prompt described only Scan the QR code, a button the iPhone does not have,
// and not Take photo, which it does. What the iPhone offers is read from the code:
//   - Take photo and Record video: wherever the camera dialog is offered (CAMERA_PLATFORMS in
//     src/native/photo.ts). Record video also needs a web view that records MP4, which WKWebView
//     does, so the iPhone is taken to offer it.
//   - Scan the QR code: QR_SCAN_PLATFORMS in the same file (Android only today).
// Then:
//   1. each prompt's `uses` in src-tauri/ios-push/strings.json are exactly the uses of that permission
//      the iPhone offers (a new use, or one taken away, fails until the words are rewritten);
//   2. in every language, the prompt names each of its uses by the button's own label in that
//      language's catalogue, and names no button of the same permission that the iPhone lacks;
//   3. src-tauri/Info.ios.plist's English is the English message, word for word;
//   4. a built app carries the same English in its Info.plist and each language's words.
import fs from "node:fs";
import path from "node:path";
import { execFileSync } from "node:child_process";
import { isCliEntryPoint } from "./cli-entry-point.mjs";
import { readCatalogue } from "./generate-fluent-bindings.mjs";
import {
  expectedFiles,
  parseStrings,
  readManifest,
  renderValue,
} from "./generate-ios-push-strings.mjs";

const ROOT = path.join(import.meta.dirname, "..");

/** The uses of the camera and the microphone, the button that starts each, and where it is offered. */
export const USES = {
  photo: {
    permissions: ["NSCameraUsageDescription"],
    label: "interface-AddMenu-takePhoto",
    platforms: "CAMERA_PLATFORMS",
  },
  video: {
    permissions: ["NSCameraUsageDescription", "NSMicrophoneUsageDescription"],
    label: "interface-AddMenu-recordVideo",
    platforms: "CAMERA_PLATFORMS",
  },
  qr: {
    permissions: ["NSCameraUsageDescription"],
    label: "portal-scan",
    platforms: "QR_SCAN_PLATFORMS",
  },
};

/** The members of `export const NAME: ReadonlySet<string> = new Set([...])` in `source`. */
export function platformSet(source, name) {
  const found = new RegExp(
    `export const ${name}: ReadonlySet<string> = new Set\\(\\[([^\\]]*)\\]\\)`,
  ).exec(source);
  if (!found) throw new Error(`src/native/photo.ts: ${name} not found`);
  return new Set([...found[1].matchAll(/"([a-z]+)"/g)].map((m) => m[1]));
}

/** The uses of `permission` that `platform` offers, sorted. */
export function offeredUses(photoSource, permission, platform = "ios") {
  return Object.entries(USES)
    .filter(
      ([, use]) =>
        use.permissions.includes(permission) &&
        platformSet(photoSource, use.platforms).has(platform),
    )
    .map(([name]) => name)
    .sort();
}

/** The plain text of message `id` in a catalogue. */
function text(catalogue, id, where) {
  const message = catalogue.messages.get(id);
  if (!message) throw new Error(`${where}: message ${id} is missing`);
  return renderValue(message.pattern, [], `${where} ${id}`);
}

/** The string value of `<key>name</key><string>...</string>` in an XML plist, or null. */
export function plistString(xml, name) {
  const withoutComments = xml.replace(/<!--[\s\S]*?-->/g, "");
  const found = new RegExp(
    `<key>${name}</key>\\s*<string>([^<]*)</string>`,
  ).exec(withoutComments);
  if (!found) return null;
  return found[1]
    .replaceAll("&lt;", "<")
    .replaceAll("&gt;", ">")
    .replaceAll("&quot;", '"')
    .replaceAll("&apos;", "'")
    .replaceAll("&amp;", "&");
}

/** Problems with the repository's prompts; [] when each says what the iPhone does. */
export function sourceProblems({
  manifest,
  catalogueDirectory,
  photoSource,
  iosPlist,
}) {
  const problems = [];
  const entries = manifest.infoPlist ?? [];
  const byKey = new Map(entries.map((entry) => [entry.key, entry]));
  const permissions = new Set(
    Object.values(USES).flatMap((use) => use.permissions),
  );
  for (const permission of [...permissions].sort()) {
    const offered = offeredUses(photoSource, permission);
    const entry = byKey.get(permission);
    if (!entry) {
      if (offered.length)
        problems.push(
          `${permission}: the iPhone offers ${offered.join(", ")}, but strings.json has no prompt for it`,
        );
      continue;
    }
    const declared = [...(entry.uses ?? [])].sort();
    if (JSON.stringify(declared) !== JSON.stringify(offered)) {
      problems.push(
        `${permission}: strings.json says the prompt describes [${declared.join(", ")}], but the iPhone offers [${offered.join(", ")}]: rewrite the words in every language, then its uses`,
      );
    }
    for (const locale of Object.keys(manifest.locales)) {
      const catalogue = readCatalogue(locale, catalogueDirectory);
      const where = `${locale}.ftl`;
      const words = text(catalogue, entry.fluent, where);
      for (const [name, use] of Object.entries(USES)) {
        if (!use.permissions.includes(permission)) continue;
        const label = text(catalogue, use.label, where);
        const named = words.includes(label);
        if (offered.includes(name) && !named)
          problems.push(
            `${permission} (${locale}): does not name "${label}", which uses it on an iPhone`,
          );
        if (!offered.includes(name) && named)
          problems.push(
            `${permission} (${locale}): names "${label}", which the iPhone does not offer`,
          );
      }
    }
    const english = text(
      readCatalogue("en", catalogueDirectory),
      entry.fluent,
      "en.ftl",
    );
    const inPlist = plistString(iosPlist, permission);
    if (inPlist !== english)
      problems.push(
        `src-tauri/Info.ios.plist: ${permission} is ${inPlist === null ? "missing" : `"${inPlist}"`}, not the English message ${entry.fluent} ("${english}")`,
      );
  }
  return problems;
}

/** A plist or strings file as text: binary ones through macOS plutil, null where it cannot be read. */
function readPropertyText(file, format) {
  const bytes = fs.readFileSync(file);
  if (bytes.subarray(0, 6).toString("latin1") === "bplist") {
    try {
      return execFileSync("plutil", ["-convert", format, "-o", "-", file], {
        stdio: ["ignore", "pipe", "ignore"],
      }).toString("utf8");
    } catch {
      return null;
    }
  }
  if (bytes[0] === 0xff && bytes[1] === 0xfe)
    return bytes.subarray(2).toString("utf16le");
  return bytes.toString("utf8").replace(/^﻿/, "");
}

/** The pairs of a built app's strings file (text form, or binary converted to JSON). */
function builtStrings(file) {
  const bytes = fs.readFileSync(file);
  if (bytes.subarray(0, 6).toString("latin1") === "bplist") {
    const json = readPropertyText(file, "json");
    return json === null ? null : new Map(Object.entries(JSON.parse(json)));
  }
  return parseStrings(readPropertyText(file, "json"));
}

/** Problems with a built app's prompts; [] when it carries the repository's words. */
export function appProblems(app, { manifest, catalogueDirectory }) {
  const problems = [];
  const infoFile = path.join(app, "Info.plist");
  if (!fs.existsSync(infoFile)) return [`${app}: Info.plist not found`];
  const info = readPropertyText(infoFile, "xml1");
  if (info === null)
    return [
      `${app}: Info.plist is binary and cannot be read here (needs macOS plutil)`,
    ];
  const expected = expectedFiles(manifest, catalogueDirectory);
  const english = parseStrings(expected.get("en.lproj/InfoPlist.strings"));
  for (const [key, value] of english) {
    const built = plistString(info, key);
    if (built !== value)
      problems.push(
        `${app}: Info.plist ${key} is ${built === null ? "missing" : `"${built}"`}, not "${value}"`,
      );
  }
  for (const [relative, generated] of expected) {
    if (!relative.endsWith("/InfoPlist.strings")) continue;
    const file = path.join(app, relative);
    if (!fs.existsSync(file)) {
      problems.push(
        `${app}: ${relative} is not in the app (run scripts/wire-ios-push-strings.mjs after tauri ios init)`,
      );
      continue;
    }
    const pairs = builtStrings(file);
    if (pairs === null) {
      problems.push(
        `${app}: ${relative} cannot be read here (needs macOS plutil)`,
      );
      continue;
    }
    for (const [key, value] of parseStrings(generated))
      if (pairs.get(key) !== value)
        problems.push(
          `${app}: ${relative} ${key} is not the catalogue's words`,
        );
  }
  return problems;
}

export function run(argv, root = ROOT) {
  const context = {
    manifest: readManifest(path.join(root, "src-tauri/ios-push/strings.json")),
    catalogueDirectory: path.join(root, "src/i18n/locales/fluent"),
    photoSource: fs.readFileSync(
      path.join(root, "src/native/photo.ts"),
      "utf8",
    ),
    iosPlist: fs.readFileSync(
      path.join(root, "src-tauri/Info.ios.plist"),
      "utf8",
    ),
  };
  const problems = sourceProblems(context);
  const at = argv.indexOf("--app");
  if (at >= 0) {
    const app = argv[at + 1];
    if (!app) problems.push("pass the built .app folder after --app");
    else problems.push(...appProblems(app, context));
  }
  return problems;
}

if (isCliEntryPoint(import.meta.url)) {
  let problems;
  try {
    problems = run(process.argv.slice(2));
  } catch (error) {
    problems = [error.message];
  }
  if (problems.length) {
    for (const problem of problems)
      console.error(`purpose strings: ${problem}`);
    process.exit(1);
  }
  console.log(
    "purpose strings: the iPhone's camera and microphone prompts name exactly what it offers, in every language",
  );
}
