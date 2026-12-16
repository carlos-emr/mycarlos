import test from "node:test";
import assert from "node:assert/strict";
import fs from "node:fs";
import path from "node:path";
import { TEST_FILES, parseArgs, plan, run } from "./release-check.mjs";

/** Runs the command with every step answered by `status(command)`; returns the code, lines and commands. */
function dry(argv, status = () => 0) {
  const lines = [];
  const commands = [];
  const code = run(argv, {
    exec: (command) => {
      commands.push(command.slice(1).join(" "));
      return {
        status: status(command.slice(1).join(" ")),
        output: "FAKE step output",
        seconds: 0,
      };
    },
    print: (line) => lines.push(line),
  });
  return { code, text: lines.join("\n"), commands };
}

test("every release checker's test file exists, and each new check is in the list", () => {
  const root = path.join(import.meta.dirname, "..");
  for (const file of TEST_FILES)
    assert.ok(fs.existsSync(path.join(root, file)), file);
  for (const file of [
    "scripts/check-purpose-strings.test.mjs",
    "scripts/check-store-permissions.test.mjs",
    "scripts/ios-build-number.test.mjs",
  ])
    assert.ok(TEST_FILES.includes(file), file);
  assert.ok(
    !TEST_FILES.includes("scripts/release-check.test.mjs"),
    "it would run itself",
  );
});

test("with no arguments it runs the tests and every source check, and says what it did not run", () => {
  const { code, text, commands } = dry([]);
  assert.equal(code, 0);
  assert.equal(commands.length, 7);
  assert.match(commands[0], /^--test /);
  for (const check of [
    "scripts/check-android-release-settings.mjs",
    "scripts/check-ios-privacy.mjs",
    "scripts/check-release-safety.mjs --source",
    "scripts/check-purpose-strings.mjs",
    "scripts/check-store-permissions.mjs --source",
    "scripts/generate-ios-push-strings.mjs --check",
  ])
    assert.ok(commands.includes(check), check);
  assert.match(text, /not run {2}third-party notices/);
  assert.match(text, /not run {2}Android app/);
  assert.match(text, /not run {2}iPhone app/);
  assert.match(text, /all passed$/);
});

test("one failing step fails the whole check, and every other step still runs", () => {
  const { code, text, commands } = dry([], (command) =>
    command.startsWith("scripts/check-purpose-strings.mjs") ? 1 : 0,
  );
  assert.equal(code, 1);
  assert.equal(commands.length, 7);
  assert.match(text, /---- FAIL: purpose strings \(source\)\nFAKE step output/);
  assert.match(text, / {2}FAIL {2}purpose strings \(source\)/);
  assert.match(text, /1 failed$/);
});

test("artifacts add their checks; a store build adds the safety gate", () => {
  const evaluation = dry([
    "--android",
    "app.apk",
    "--app",
    "My.app",
    "--build",
    "simulator",
  ]);
  assert.ok(
    evaluation.commands.includes(
      "scripts/check-android-page-alignment.mjs app.apk",
    ),
  );
  assert.ok(
    evaluation.commands.includes(
      "scripts/check-store-permissions.mjs --android app.apk",
    ),
  );
  assert.ok(
    evaluation.commands.includes(
      "scripts/check-ios-privacy.mjs --app My.app --build simulator",
    ),
  );
  assert.ok(
    evaluation.commands.includes(
      "scripts/check-purpose-strings.mjs --app My.app",
    ),
  );
  assert.ok(
    evaluation.commands.includes("scripts/check-ios-push-bundle.mjs My.app"),
  );
  assert.ok(
    evaluation.commands.includes("scripts/ios-build-number.mjs --check My.app"),
  );
  assert.ok(
    !evaluation.commands.some((c) =>
      /check-release-safety\.mjs --(android|ios)/.test(c),
    ),
  );
  const store = dry([
    "--release",
    "--sboms",
    "front.json",
    "native.json",
    "--android",
    "app.aab",
    "--app",
    "My.app",
    "--build",
    "release",
    "--build-number",
    "100003",
  ]);
  assert.equal(store.code, 0, store.text);
  for (const command of [
    "scripts/check-release-safety.mjs --android app.aab",
    "scripts/check-release-safety.mjs --ios My.app",
    "scripts/ios-build-number.mjs --check My.app --expect 100003",
    "scripts/generate-third-party-notices.mjs --check --frontend front.json --native native.json",
  ])
    assert.ok(store.commands.includes(command), command);
});

test("a store build that skips the notices or every artifact is refused, whatever the steps say", () => {
  const bare = dry(["--release"]);
  assert.equal(bare.code, 1);
  assert.match(
    bare.text,
    /FAIL {2}a store build must check the third-party notices/,
  );
  assert.match(bare.text, /FAIL {2}a store build must check its artifact/);
  assert.equal(
    dry(["--release", "--sboms", "f", "n", "--ipa", "a.ipa"]).code,
    0,
  );
});

test("wrong arguments are refused before anything runs", () => {
  for (const [argv, message] of [
    [["--app", "My.app"], /--app needs --build/],
    [["--build", "debug"], /--build is for --app/],
    [["--app", "My.app", "--build", "nightly"], /--app needs --build/],
    [["--android"], /--android needs a value/],
    [["--sboms", "only-one"], /--sboms needs a value/],
    [["--ipa", "a.ipa"], /pass --release/],
    [
      ["--release", "--app", "My.app", "--build", "debug"],
      /--build must be release/,
    ],
    [
      ["--app", "My.app", "--build", "debug", "--build-number", "0.1.0.3"],
      /whole number/,
    ],
    [["--frobnicate"], /unknown argument --frobnicate/],
  ]) {
    assert.match(parseArgs(argv).error ?? "", message, argv.join(" "));
    const { code, commands } = dry(argv);
    assert.equal(code, 2);
    assert.deepEqual(commands, []);
  }
  assert.equal(plan(parseArgs([])).steps.length, 7);
});
