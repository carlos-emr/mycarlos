import test from "node:test";
import assert from "node:assert/strict";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { run } from "./check-purpose-strings.mjs";
import { expectedFiles, readManifest } from "./generate-ios-push-strings.mjs";

const root = path.join(import.meta.dirname, "..");
const FILES = [
  "src/native/photo.ts",
  "src-tauri/Info.ios.plist",
  "src-tauri/ios-push/strings.json",
  "src/i18n/locales/fluent",
];

/** A scratch copy of the files the check reads; `change` edits it before the check runs. */
function scratch(change = () => {}) {
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), "purpose-strings-"));
  try {
    for (const relative of FILES)
      fs.cpSync(path.join(root, relative), path.join(dir, relative), {
        recursive: true,
      });
    const edit = (relative, from, to) => {
      const file = path.join(dir, relative);
      const before = fs.readFileSync(file, "utf8");
      const after = before.replace(from, to);
      assert.notEqual(after, before, `${relative}: ${from} not found`);
      fs.writeFileSync(file, after);
    };
    const app = change(edit, dir);
    return run(app ? ["--app", app] : [], dir).join("\n");
  } finally {
    fs.rmSync(dir, { recursive: true, force: true });
  }
}

/** A built app's folder as Xcode makes it from the repository's words (text strings files). */
function builtApp(dir) {
  const app = path.join(dir, "myCarlos.app");
  const manifest = readManifest(
    path.join(dir, "src-tauri/ios-push/strings.json"),
  );
  const files = expectedFiles(
    manifest,
    path.join(dir, "src/i18n/locales/fluent"),
  );
  let plist = '<?xml version="1.0"?>\n<plist version="1.0"><dict>\n';
  for (const [relative, text] of files) {
    fs.mkdirSync(path.join(app, path.dirname(relative)), { recursive: true });
    fs.writeFileSync(path.join(app, relative), text);
  }
  for (const line of files.get("en.lproj/InfoPlist.strings").split("\n")) {
    const found = /^"([^"]+)" = "(.*)";$/.exec(line);
    if (found)
      plist += `<key>${found[1]}</key><string>${found[2].replaceAll("&", "&amp;")}</string>\n`;
  }
  fs.writeFileSync(path.join(app, "Info.plist"), `${plist}</dict></plist>\n`);
  return app;
}

test("the repository's prompts name exactly what the iPhone offers", () => {
  assert.equal(scratch(), "");
});

test("the camera prompt that described only Scan the QR code is refused (the #422 finding)", () => {
  const found = scratch((edit) => {
    edit(
      "src/i18n/locales/fluent/en.ftl",
      /native-cameraUsage = .*/,
      "native-cameraUsage = myCarlos opens the camera only when you tap Scan the QR code, to read the QR code on your patient portal's Link myCarlos page. Nothing is saved or sent.",
    );
  });
  assert.match(found, /\(en\): does not name "Take photo"/);
  assert.match(
    found,
    /\(en\): names "Scan the QR code", which the iPhone does not offer/,
  );
  assert.match(
    found,
    /Info\.ios\.plist: NSCameraUsageDescription is "myCarlos uses the camera/,
  );
});

test("giving the iPhone the QR scanner fails until the prompt names it", () => {
  const found = scratch((edit) => {
    edit(
      "src/native/photo.ts",
      'QR_SCAN_PLATFORMS: ReadonlySet<string> = new Set(["android"])',
      'QR_SCAN_PLATFORMS: ReadonlySet<string> = new Set(["android", "ios"])',
    );
  });
  assert.match(
    found,
    /describes \[photo, video\], but the iPhone offers \[photo, qr, video\]/,
  );
  for (const locale of ["en", "es", "fr", "pl", "pt-BR", "zh-CN", "zh-TW"])
    assert.match(
      found,
      new RegExp(`NSCameraUsageDescription \\(${locale}\\): does not name`),
    );
});

test("one language that leaves a button out is named", () => {
  const found = scratch((edit) => {
    edit(
      "src/i18n/locales/fluent/pl.ftl",
      /native-microphoneUsage = .*/,
      "native-microphoneUsage = myCarlos używa mikrofonu do nagrywania dźwięku.",
    );
  });
  assert.equal(
    found,
    'NSMicrophoneUsageDescription (pl): does not name "Nagraj film", which uses it on an iPhone',
  );
});

test("a prompt missing from strings.json, or English that differs in the plist, is refused", () => {
  const missing = scratch((edit) => {
    edit(
      "src-tauri/ios-push/strings.json",
      /,\s*\{\s*"key": "NSMicrophoneUsageDescription"[^}]*\}/,
      "",
    );
  });
  assert.match(
    missing,
    /NSMicrophoneUsageDescription: the iPhone offers video, but strings.json has no prompt/,
  );
  const differs = scratch((edit) => {
    edit(
      "src-tauri/Info.ios.plist",
      "to record sound with the video",
      "to record sound",
    );
  });
  assert.match(differs, /Info\.ios\.plist: NSMicrophoneUsageDescription is "/);
});

test("a built app passes with the repository's words and fails without a language or with other words", () => {
  assert.equal(
    scratch((_edit, dir) => builtApp(dir)),
    "",
  );
  const missing = scratch((_edit, dir) => {
    const app = builtApp(dir);
    fs.rmSync(path.join(app, "fr.lproj"), { recursive: true });
    return app;
  });
  assert.match(missing, /fr\.lproj\/InfoPlist\.strings is not in the app/);
  const other = scratch((_edit, dir) => {
    const app = builtApp(dir);
    const plist = path.join(app, "Info.plist");
    fs.writeFileSync(
      plist,
      fs
        .readFileSync(plist, "utf8")
        .replace(
          /(<key>NSCameraUsageDescription<\/key><string>)[^<]*/,
          "$1Scan the QR code.",
        ),
    );
    return app;
  });
  assert.match(
    other,
    /Info\.plist NSCameraUsageDescription is "Scan the QR code\."/,
  );
});
