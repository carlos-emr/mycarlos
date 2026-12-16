#!/usr/bin/env node
// Every programmatic pre-release check, in one command (#422).
//
//   npm run release:check                                  the repository: each checker's tests, and the
//                                                          source checks (build settings, privacy manifest,
//                                                          export key, release safety, purpose strings,
//                                                          store permissions, generated prompt strings)
//   npm run release:check -- --sboms FRONTEND NATIVE       also the third-party notices against the CycloneDX
//                                                          inventories (needs `cargo metadata`: CI's
//                                                          supply-chain job)
//   npm run release:check -- --android app.apk|app.aab     also a built Android app: 16 KB pages and the
//                                                          merged manifest's permissions
//   npm run release:check -- --app X.app --build B         also a built iPhone app (B: simulator, debug or
//                                                          release): privacy manifest, export key, purpose
//                                                          strings and notice strings in every language,
//                                                          build number
//     [--build-number N]                                   ... and CFBundleVersion is N
//   npm run release:check -- --release ...                 a STORE build: also the release safety gate on
//                                                          every artifact given (--android, --app, --ipa,
//                                                          --dist), and refuses to pass unless the notices
//                                                          and at least one store artifact were checked
//
// Every step runs, even after one fails, and the summary lists each with PASS or FAIL; the exit code is
// 1 if any failed. What a step needs that was not given is listed as "not run", so a summary never
// passes for a check it did not make. Which steps CI runs where: RELEASE.md, "The release check".
import { spawnSync } from "node:child_process";
import path from "node:path";
import { isCliEntryPoint } from "./cli-entry-point.mjs";

const ROOT = path.join(import.meta.dirname, "..");

/** The test files of the checkers this command runs (not this command's own test). */
export const TEST_FILES = [
  "scripts/check-release-safety.test.mjs",
  "scripts/check-ios-privacy.test.mjs",
  "scripts/check-android-release-settings.test.mjs",
  "scripts/check-android-page-alignment.test.mjs",
  "scripts/android-release-scripts.test.mjs",
  "scripts/check-purpose-strings.test.mjs",
  "scripts/check-store-permissions.test.mjs",
  "scripts/ios-build-number.test.mjs",
  "scripts/generate-ios-push-strings.test.mjs",
  "scripts/third-party-notices.test.mjs",
  "scripts/third-party-notices-current.test.mjs",
];

const BUILDS = ["simulator", "debug", "release"];

/** The parsed arguments, or { error }. */
export function parseArgs(argv) {
  const options = { android: [], apps: [], ipa: [], dist: [], release: false };
  const value = (i, flag) => {
    const next = argv[i + 1];
    if (next === undefined || next.startsWith("--"))
      throw new Error(`${flag} needs a value`);
    return next;
  };
  try {
    for (let i = 0; i < argv.length; i++) {
      const flag = argv[i];
      if (flag === "--release") options.release = true;
      else if (flag === "--android") options.android.push(value(i++, flag));
      else if (flag === "--ipa") options.ipa.push(value(i++, flag));
      else if (flag === "--dist") options.dist.push(value(i++, flag));
      else if (flag === "--app") options.apps.push(value(i++, flag));
      else if (flag === "--build") options.build = value(i++, flag);
      else if (flag === "--build-number")
        options.buildNumber = value(i++, flag);
      else if (flag === "--sboms") {
        options.sboms = [value(i, flag), value(i + 1, flag)];
        i += 2;
      } else throw new Error(`unknown argument ${flag}`);
    }
    if (options.apps.length && !BUILDS.includes(options.build))
      throw new Error(`--app needs --build ${BUILDS.join(", ")}`);
    if (!options.apps.length && options.build !== undefined)
      throw new Error("--build is for --app");
    if (options.buildNumber !== undefined && !/^\d+$/.test(options.buildNumber))
      throw new Error("--build-number must be a whole number");
    if (options.release && options.build && options.build !== "release")
      throw new Error("--release checks store builds: --build must be release");
    if (!options.release && (options.ipa.length || options.dist.length))
      throw new Error(
        "--ipa and --dist are checked by the release safety gate: pass --release",
      );
  } catch (error) {
    return { error: error.message };
  }
  return options;
}

const node = (...args) => [process.execPath, ...args];

/** The steps to run, and those that will not run and why. */
export function plan(options) {
  const steps = [
    {
      name: "tests of every release checker",
      command: node("--test", ...TEST_FILES),
    },
    {
      name: "Android SDK settings (source)",
      command: node("scripts/check-android-release-settings.mjs"),
    },
    {
      name: "iOS privacy manifest and export key (source)",
      command: node("scripts/check-ios-privacy.mjs"),
    },
    {
      name: "release safety (source)",
      command: node("scripts/check-release-safety.mjs", "--source"),
    },
    {
      name: "purpose strings (source)",
      command: node("scripts/check-purpose-strings.mjs"),
    },
    {
      name: "store permissions (source)",
      command: node("scripts/check-store-permissions.mjs", "--source"),
    },
    {
      name: "iOS prompt strings are generated",
      command: node("scripts/generate-ios-push-strings.mjs", "--check"),
    },
  ];
  const skipped = [];
  if (options.sboms) {
    steps.push({
      name: "third-party notices",
      command: node(
        "scripts/generate-third-party-notices.mjs",
        "--check",
        "--frontend",
        options.sboms[0],
        "--native",
        options.sboms[1],
      ),
    });
  } else {
    skipped.push("third-party notices (needs --sboms FRONTEND NATIVE)");
  }
  for (const file of options.android) {
    steps.push(
      {
        name: `16 KB pages: ${file}`,
        command: node("scripts/check-android-page-alignment.mjs", file),
      },
      {
        name: `store permissions: ${file}`,
        command: node("scripts/check-store-permissions.mjs", "--android", file),
      },
    );
    if (options.release)
      steps.push({
        name: `release safety: ${file}`,
        command: node("scripts/check-release-safety.mjs", "--android", file),
      });
  }
  if (!options.android.length)
    skipped.push("Android app (needs --android APK or AAB)");
  for (const app of options.apps) {
    steps.push(
      {
        name: `iOS privacy manifest and export key: ${app}`,
        command: node(
          "scripts/check-ios-privacy.mjs",
          "--app",
          app,
          "--build",
          options.build,
        ),
      },
      {
        name: `purpose strings: ${app}`,
        command: node("scripts/check-purpose-strings.mjs", "--app", app),
      },
      {
        name: `iPhone notice strings: ${app}`,
        command: node("scripts/check-ios-push-bundle.mjs", app),
      },
      {
        name: `iOS build number: ${app}`,
        command: node(
          "scripts/ios-build-number.mjs",
          "--check",
          app,
          ...(options.buildNumber !== undefined
            ? ["--expect", options.buildNumber]
            : []),
        ),
      },
    );
    if (options.release)
      steps.push({
        name: `release safety: ${app}`,
        command: node("scripts/check-release-safety.mjs", "--ios", app),
      });
  }
  if (!options.apps.length)
    skipped.push("iPhone app (needs --app X.app --build B)");
  for (const file of options.ipa)
    steps.push({
      name: `release safety: ${file}`,
      command: node("scripts/check-release-safety.mjs", "--ios", file),
    });
  for (const dir of options.dist)
    steps.push({
      name: `release safety: ${dir}`,
      command: node("scripts/check-release-safety.mjs", "--dist", dir),
    });
  const refusals = [];
  if (options.release) {
    if (!options.sboms)
      refusals.push(
        "a store build must check the third-party notices: pass --sboms",
      );
    if (!options.android.length && !options.apps.length && !options.ipa.length)
      refusals.push(
        "a store build must check its artifact: pass --android, --app or --ipa",
      );
  }
  return { steps, skipped, refusals };
}

function spawn(command, cwd) {
  const started = Date.now();
  const result = spawnSync(command[0], command.slice(1), {
    cwd,
    encoding: "utf8",
    maxBuffer: 64 * 1024 * 1024,
  });
  return {
    status: result.status ?? 1,
    output: `${result.stdout ?? ""}${result.stderr ?? ""}${result.error ? String(result.error) : ""}`,
    seconds: (Date.now() - started) / 1000,
  };
}

/** Runs the plan; returns the exit code. `exec` and `print` are replaceable for the tests. */
export function run(
  argv,
  { root = ROOT, exec = spawn, print = console.log } = {},
) {
  const options = parseArgs(argv);
  if (options.error) {
    print(`release check: ${options.error}`);
    return 2;
  }
  const { steps, skipped, refusals } = plan(options);
  const results = steps.map((step) => ({ step, ...exec(step.command, root) }));
  for (const { step, status, output } of results)
    if (status !== 0) print(`\n---- FAIL: ${step.name}\n${output.trimEnd()}`);
  print(`\nrelease check${options.release ? " (store build)" : ""}:`);
  for (const { step, status, seconds } of results)
    print(
      `  ${status === 0 ? "PASS" : "FAIL"}  ${step.name} (${seconds.toFixed(1)} s)`,
    );
  for (const what of skipped) print(`  not run  ${what}`);
  for (const refusal of refusals) print(`  FAIL  ${refusal}`);
  const failed =
    results.filter((result) => result.status !== 0).length + refusals.length;
  print(failed ? `${failed} failed` : "all passed");
  return failed ? 1 : 0;
}

if (isCliEntryPoint(import.meta.url)) process.exit(run(process.argv.slice(2)));
