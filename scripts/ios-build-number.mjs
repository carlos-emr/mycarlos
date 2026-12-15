#!/usr/bin/env node
// The iPhone build number (CFBundleVersion) rule (#422).
//
//   node scripts/ios-build-number.mjs                   prints the build number for this version and
//                                                       MYCARLOS_BUILD_NUMBER (0 when unset)
//   node scripts/ios-build-number.mjs --config          prints the `tauri ios build --config` JSON that sets it
//   node scripts/ios-build-number.mjs --check X.app [--expect N]
//                                                       checks a built app's CFBundleVersion
//
// App Store Connect needs every upload of one version (CFBundleShortVersionString, "0.1.0") to have a
// larger CFBundleVersion than the last, and refuses one of more than three period-separated integers
// (ITMS-90060). The rule: CFBundleVersion is the same whole number as the Android versionCode
// (scripts/android-version-code.mjs: major * 10,000,000 + minor * 100,000 + patch * 1,000 + build), so
// one counter, MYCARLOS_BUILD_NUMBER, numbers both stores' uploads, and a new version always beats any
// build of an older one.
//
// Set it with `--config '{"bundle":{"iOS":{"bundleVersion":"N"}}}'`, NOT with `tauri ios build
// --build-number N`: the Tauri CLI (2.11) APPENDS that number to the version, giving "0.1.0.N", four
// integers, which App Store Connect refuses.
import { readFile } from "node:fs/promises";
import { execFileSync } from "node:child_process";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";
import { buildNumber, versionCode } from "./android-version-code.mjs";
import { isCliEntryPoint } from "./cli-entry-point.mjs";

/** The CFBundleVersion for `version` and `build`: the Android versionCode, as text. */
export function bundleVersion(version, build = 0) {
  return String(versionCode(version, build));
}

/** The `tauri ios build --config` JSON that sets CFBundleVersion. */
export function configJson(version, build = 0) {
  return JSON.stringify({
    bundle: { iOS: { bundleVersion: bundleVersion(version, build) } },
  });
}

/** Problems with a built app's CFBundleVersion (`value`), [] when App Store Connect takes it. */
export function bundleVersionProblems(value, expected) {
  if (value === null || value === undefined)
    return ["CFBundleVersion is missing"];
  const problems = [];
  if (!/^\d+(\.\d+){0,2}$/.test(value))
    problems.push(
      `CFBundleVersion "${value}" is not one to three period-separated whole numbers (App Store Connect refuses it, ITMS-90060)`,
    );
  if (expected !== undefined && value !== String(expected))
    problems.push(
      `CFBundleVersion is "${value}", not ${expected} (scripts/ios-build-number.mjs, the same number as the Android versionCode)`,
    );
  return problems;
}

/** The CFBundleVersion of a built app's Info.plist (macOS plutil reads a binary one). */
export async function builtBundleVersion(app) {
  const file = join(app, "Info.plist");
  let bytes = await readFile(file);
  if (bytes.subarray(0, 6).toString("latin1") === "bplist") {
    try {
      bytes = execFileSync("plutil", ["-convert", "xml1", "-o", "-", file], {
        stdio: ["ignore", "pipe", "ignore"],
      });
    } catch {
      throw new Error(
        `${file} is a binary plist, which only macOS plutil reads here`,
      );
    }
  }
  const found = /<key>CFBundleVersion<\/key>\s*<string>([^<]*)<\/string>/.exec(
    bytes.toString("utf8"),
  );
  return found ? found[1] : null;
}

if (isCliEntryPoint(import.meta.url)) {
  try {
    const argv = process.argv.slice(2);
    const at = argv.indexOf("--check");
    if (at >= 0) {
      const app = argv[at + 1];
      if (!app) throw new Error("pass the built .app folder after --check");
      const expect = argv.indexOf("--expect");
      const problems = bundleVersionProblems(
        await builtBundleVersion(app),
        expect >= 0 ? argv[expect + 1] : undefined,
      );
      if (problems.length) {
        for (const problem of problems)
          console.error(`iOS build number: ${app}: ${problem}`);
        process.exit(1);
      }
      console.log(`iOS build number: ${app}: CFBundleVersion is acceptable`);
    } else {
      const root = join(dirname(fileURLToPath(import.meta.url)), "..");
      const config = JSON.parse(
        await readFile(join(root, "src-tauri/tauri.conf.json"), "utf8"),
      );
      const build = buildNumber(process.env.MYCARLOS_BUILD_NUMBER);
      console.log(
        argv.includes("--config")
          ? configJson(config.version, build)
          : bundleVersion(config.version, build),
      );
    }
  } catch (error) {
    console.error(`iOS build number: ${error.message}`);
    process.exit(1);
  }
}
