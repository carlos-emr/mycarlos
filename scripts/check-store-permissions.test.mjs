import test from "node:test";
import assert from "node:assert/strict";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { LIST, run } from "./check-store-permissions.mjs";

const root = path.join(import.meta.dirname, "..");
const list = JSON.parse(fs.readFileSync(path.join(root, LIST), "utf8"));

/** A merged manifest (plain XML) declaring exactly the list, changed by `change`. */
function merged(change = (parts) => parts) {
  const parts = {
    permissions: list.permissions.map((entry) => entry.name),
    features: list.features.map((entry) => [entry.name, entry.required]),
    services: ["androidx.work.impl.background.systemjob.SystemJobService"],
  };
  const { permissions, features, services } = change(parts);
  return [
    '<manifest xmlns:android="http://schemas.android.com/apk/res/android" package="ca.carlos.mycarlos">',
    ...permissions.map((name) => `<uses-permission android:name="${name}" />`),
    ...features.map(
      ([name, required]) =>
        `<uses-feature android:name="${name}" android:required="${required}" />`,
    ),
    "<application>",
    ...services.map((name) => `<service android:name="${name}" />`),
    "</application></manifest>",
  ].join("\n");
}

/** Runs the check on a scratch copy of the files it reads; `edit` changes the copy first. */
function check(argsFor, edit = () => {}) {
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), "store-permissions-"));
  try {
    for (const relative of [LIST, "scripts/configure-android-security.mjs"])
      fs.cpSync(path.join(root, relative), path.join(dir, relative), {
        recursive: true,
      });
    for (const entry of fs.readdirSync(path.join(root, "src-tauri")))
      if (entry.startsWith("android-")) {
        const relative = `src-tauri/${entry}/android/src/main/AndroidManifest.xml`;
        if (fs.existsSync(path.join(root, relative)))
          fs.cpSync(path.join(root, relative), path.join(dir, relative));
      }
    edit(dir);
    return run(argsFor(dir), dir).join("\n");
  } finally {
    fs.rmSync(dir, { recursive: true, force: true });
  }
}

function withManifest(text) {
  return (dir) => {
    const file = path.join(dir, "merged-AndroidManifest.xml");
    fs.writeFileSync(file, text);
    return ["--android", file];
  };
}

const replace = (dir, relative, from, to) => {
  const file = path.join(dir, relative);
  const before = fs.readFileSync(file, "utf8");
  const after = before.replace(from, to);
  assert.notEqual(after, before, `${relative}: ${from} not found`);
  fs.writeFileSync(file, after);
};

test("the repository's manifests agree with the list", () => {
  assert.equal(
    check(() => ["--source"]),
    "",
  );
});

test("a merged manifest that declares exactly the list passes", () => {
  assert.equal(check(withManifest(merged())), "");
});

test("WorkManager's foreground service, as main's APK declared it, fails (the #422 finding)", () => {
  const found = check(
    withManifest(
      merged((parts) => ({
        ...parts,
        permissions: [
          ...parts.permissions,
          "android.permission.FOREGROUND_SERVICE",
        ],
        services: [
          ...parts.services,
          "androidx.work.impl.foreground.SystemForegroundService",
        ],
      })),
    ),
  );
  assert.match(
    found,
    /declares android\.permission\.FOREGROUND_SERVICE, which .* does not list/,
  );
  assert.match(
    found,
    /still declares android\.permission\.FOREGROUND_SERVICE, which must be removed/,
  );
  assert.match(
    found,
    /still declares the service androidx\.work\.impl\.foreground\.SystemForegroundService/,
  );
});

test("a permission a new library brings, and one the app no longer declares, each fail", () => {
  const extra = check(
    withManifest(
      merged((parts) => ({
        ...parts,
        permissions: [...parts.permissions, "android.permission.READ_CONTACTS"],
      })),
    ),
  );
  assert.equal(extra.split("\n").length, 1, extra);
  assert.match(
    extra,
    /declares android\.permission\.READ_CONTACTS, which .* does not list/,
  );
  const stale = check(
    withManifest(
      merged((parts) => ({
        ...parts,
        permissions: parts.permissions.filter(
          (name) => name !== "android.permission.RECORD_AUDIO",
        ),
      })),
    ),
  );
  assert.match(
    stale,
    /does not declare android\.permission\.RECORD_AUDIO, which .* lists \(a stale line/,
  );
});

test("a required camera hides the app from devices without one, and fails", () => {
  const found = check(
    withManifest(
      merged((parts) => ({
        ...parts,
        features: parts.features.map(([name, required]) =>
          name === "android.hardware.camera" ? [name, true] : [name, required],
        ),
      })),
    ),
  );
  assert.match(
    found,
    /requires android\.hardware\.camera, which hides the app/,
  );
});

test("source: a plugin that asks for an unlisted permission, or a lost removal line, fails", () => {
  const asks = check(
    () => ["--source"],
    (dir) =>
      replace(
        dir,
        "src-tauri/android-scanner/android/src/main/AndroidManifest.xml",
        '<uses-permission android:name="android.permission.CAMERA" />',
        '<uses-permission android:name="android.permission.CAMERA" />\n    <uses-permission android:name="android.permission.ACCESS_FINE_LOCATION" />',
      ),
  );
  assert.match(
    asks,
    /android-scanner.*asks for android\.permission\.ACCESS_FINE_LOCATION/,
  );
  const lost = check(
    () => ["--source"],
    (dir) =>
      replace(
        dir,
        "src-tauri/android-trust/android/src/main/AndroidManifest.xml",
        /\s*<uses-permission android:name="android\.permission\.FOREGROUND_SERVICE" tools:node="remove" \/>/,
        "",
      ),
  );
  assert.match(
    lost,
    /FOREGROUND_SERVICE is listed as removed, but no manifest of ours removes it/,
  );
});

test("a list entry without the answer for Play, or no mode at all, is refused", () => {
  const found = check(
    () => ["--source"],
    (dir) =>
      replace(
        dir,
        LIST,
        /"play": "Normal permission, granted at install; nothing to declare\."/,
        '"play": ""',
      ),
  );
  assert.match(found, /MODIFY_AUDIO_SETTINGS has no "play"/);
  assert.match(
    check(() => []),
    /pass --source, or --android/,
  );
});
