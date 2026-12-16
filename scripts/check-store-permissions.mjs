#!/usr/bin/env node
// Checks the Android app's permissions against what the store forms say (#422).
//
//   node scripts/check-store-permissions.mjs --source            the list and the repository's manifests
//   node scripts/check-store-permissions.mjs --android app.apk   a built APK or AAB (or a merged
//                                                                AndroidManifest.xml): its MERGED manifest
//
// src-tauri/android-permissions.json is the reviewed list: every permission and hardware feature the
// merged manifest may declare, what uses it, and the draft answer for Google Play's forms. A library
// or plugin can add a permission without any line of ours changing (WorkManager brought four, one of
// them FOREGROUND_SERVICE, which Play asks a declaration for), so the built app is what is checked:
//   - a permission or feature it declares that the list lacks fails (declare it, or remove it);
//   - one the list has that it does not declare fails (a stale line in the forms);
//   - a feature it requires that the list does not mark required fails (it hides the app from
//     devices without that hardware);
//   - anything under `removed` that it still declares fails (a manifest merge that no longer removes it).
// In --source mode, every permission our own manifests and configure scripts ask for is on the list,
// and each `removed` item has its `tools:node="remove"` line.
import fs from "node:fs";
import path from "node:path";
import { isCliEntryPoint } from "./cli-entry-point.mjs";
import { readZip } from "./release-safety/zip.mjs";
import {
  androidAttr,
  decodeAnyXml,
  decodePlainXml,
} from "./release-safety/android-xml.mjs";

const ROOT = path.join(import.meta.dirname, "..");
export const LIST = "src-tauri/android-permissions.json";

/** The list, checked for shape: [] problems and the parsed list, or the problems. */
export function readList(text) {
  const problems = [];
  let list;
  try {
    list = JSON.parse(text);
  } catch (error) {
    return { problems: [`${LIST}: not JSON (${error.message})`] };
  }
  const seen = new Set();
  for (const [kind, fields] of [
    ["permissions", ["name", "from", "use", "play"]],
    ["features", ["name", "from"]],
  ]) {
    if (!Array.isArray(list[kind])) {
      problems.push(`${LIST}: "${kind}" must be a list`);
      continue;
    }
    for (const entry of list[kind]) {
      for (const field of fields)
        if (typeof entry[field] !== "string" || !entry[field].trim())
          problems.push(
            `${LIST}: ${kind} ${entry.name ?? "?"} has no "${field}"`,
          );
      if (kind === "features" && typeof entry.required !== "boolean")
        problems.push(
          `${LIST}: feature ${entry.name} must say required true or false`,
        );
      if (seen.has(entry.name))
        problems.push(`${LIST}: ${entry.name} is listed twice`);
      seen.add(entry.name);
    }
  }
  if (!Array.isArray(list.removed))
    problems.push(`${LIST}: "removed" must be a list`);
  for (const entry of list.removed ?? []) {
    if (!entry.permission === !entry.service)
      problems.push(
        `${LIST}: a removed item names one permission or one service`,
      );
    if (typeof entry.why !== "string" || !entry.why.trim())
      problems.push(
        `${LIST}: removed ${entry.permission ?? entry.service} says no "why"`,
      );
    if (entry.permission && seen.has(entry.permission))
      problems.push(`${LIST}: ${entry.permission} is both listed and removed`);
  }
  return { problems, list };
}

/** What a merged manifest declares: permissions, features (name → required) and services. */
export function declared(elements) {
  const permissions = new Set();
  const features = new Map();
  const services = new Set();
  for (const element of elements) {
    const name = androidAttr(element, "name");
    if (!name) continue;
    if (
      element.name === "uses-permission" ||
      element.name === "uses-permission-sdk-23"
    )
      permissions.add(name);
    else if (element.name === "uses-feature")
      features.set(name, androidAttr(element, "required") !== "false");
    else if (element.name === "service") services.add(name);
  }
  return { permissions, features, services };
}

/** Problems with a merged manifest against the list; [] when they agree. */
export function manifestProblems(elements, list, label) {
  const problems = [];
  const found = declared(elements);
  const listed = new Map(list.permissions.map((entry) => [entry.name, entry]));
  for (const permission of [...found.permissions].sort())
    if (!listed.has(permission))
      problems.push(
        `${label}: declares ${permission}, which ${LIST} does not list: say what uses it and what Play is told, or remove it`,
      );
  for (const permission of listed.keys())
    if (!found.permissions.has(permission))
      problems.push(
        `${label}: does not declare ${permission}, which ${LIST} lists (a stale line in the store forms)`,
      );
  const features = new Map(list.features.map((entry) => [entry.name, entry]));
  for (const [feature, required] of [...found.features].sort()) {
    const entry = features.get(feature);
    if (!entry)
      problems.push(
        `${label}: declares the feature ${feature}, which ${LIST} does not list`,
      );
    else if (required && !entry.required)
      problems.push(
        `${label}: requires ${feature}, which hides the app from devices without it (${LIST} says not required)`,
      );
  }
  for (const feature of features.keys())
    if (!found.features.has(feature))
      problems.push(
        `${label}: does not declare the feature ${feature}, which ${LIST} lists`,
      );
  for (const entry of list.removed) {
    if (entry.permission && found.permissions.has(entry.permission))
      problems.push(
        `${label}: still declares ${entry.permission}, which must be removed: ${entry.why}`,
      );
    if (entry.service && found.services.has(entry.service))
      problems.push(
        `${label}: still declares the service ${entry.service}, which must be removed: ${entry.why}`,
      );
  }
  return problems;
}

/** The merged manifest's elements of an APK, an AAB or a manifest file. */
export function manifestOf(bytes, file) {
  if (/\.xml$/i.test(file)) return decodePlainXml(bytes.toString("utf8"));
  const zip = readZip(bytes);
  const name = [
    "AndroidManifest.xml",
    "base/manifest/AndroidManifest.xml",
  ].find((candidate) => zip.has(candidate));
  if (!name) throw new Error("no AndroidManifest.xml (not an APK or AAB?)");
  return decodeAnyXml(zip.read(name));
}

/** The source files whose permissions must be on the list: our manifests and configure scripts. */
function sourceManifests(root) {
  const files = [];
  for (const entry of fs.readdirSync(path.join(root, "src-tauri"))) {
    const file = path.join(
      root,
      "src-tauri",
      entry,
      "android/src/main/AndroidManifest.xml",
    );
    if (entry.startsWith("android-") && fs.existsSync(file)) files.push(file);
  }
  return files;
}

/** Problems with the list against the repository's own manifests; [] when every ask is listed. */
export function sourceProblems(root, list) {
  const problems = [];
  const listed = new Set(list.permissions.map((entry) => entry.name));
  const removals = new Map();
  for (const file of sourceManifests(root)) {
    const relative = path.relative(root, file);
    for (const element of decodePlainXml(fs.readFileSync(file, "utf8"))) {
      const name = androidAttr(element, "name");
      if (element.attrs["tools:node"] === "remove") {
        removals.set(name, relative);
        continue;
      }
      if (element.name === "uses-permission" && !listed.has(name))
        problems.push(
          `${relative}: asks for ${name}, which ${LIST} does not list`,
        );
    }
  }
  const security = fs.readFileSync(
    path.join(root, "scripts/configure-android-security.mjs"),
    "utf8",
  );
  for (const [, name] of security.matchAll(
    /<uses-permission android:name="([^"]+)"/g,
  ))
    if (!listed.has(name))
      problems.push(
        `scripts/configure-android-security.mjs: adds ${name}, which ${LIST} does not list`,
      );
  for (const entry of list.removed) {
    const name = entry.permission ?? entry.service;
    if (!removals.has(name))
      problems.push(
        `${LIST}: ${name} is listed as removed, but no manifest of ours removes it (tools:node="remove")`,
      );
  }
  return problems;
}

export function run(argv, root = ROOT) {
  const { problems, list } = readList(
    fs.readFileSync(path.join(root, LIST), "utf8"),
  );
  if (!list || problems.length) return problems;
  const modes = argv.filter((arg) => arg === "--source" || arg === "--android");
  if (!modes.length)
    return [
      "pass --source, or --android with a built APK, AAB or merged manifest",
    ];
  if (argv.includes("--source")) problems.push(...sourceProblems(root, list));
  for (let i = 0; i < argv.length; i++) {
    if (argv[i] !== "--android") continue;
    const file = argv[++i];
    if (!file) {
      problems.push("pass the APK, AAB or manifest after --android");
      continue;
    }
    let elements;
    try {
      elements = manifestOf(fs.readFileSync(file), file);
    } catch (error) {
      problems.push(`${file}: the manifest cannot be read (${error.message})`);
      continue;
    }
    problems.push(...manifestProblems(elements, list, file));
  }
  return problems;
}

if (isCliEntryPoint(import.meta.url)) {
  const problems = run(process.argv.slice(2));
  if (problems.length) {
    for (const problem of problems)
      console.error(`store permissions: ${problem}`);
    process.exit(1);
  }
  console.log(`store permissions: the manifests agree with ${LIST}`);
}
