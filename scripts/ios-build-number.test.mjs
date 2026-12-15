import test from "node:test";
import assert from "node:assert/strict";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { execFileSync, spawnSync } from "node:child_process";
import {
  bundleVersion,
  bundleVersionProblems,
  builtBundleVersion,
  configJson,
} from "./ios-build-number.mjs";
import { versionCode } from "./android-version-code.mjs";

const script = path.join(import.meta.dirname, "ios-build-number.mjs");

test("the iPhone build number is the Android versionCode, one whole number", () => {
  assert.equal(bundleVersion("0.1.0"), "100000");
  assert.equal(bundleVersion("0.1.0", 7), "100007");
  assert.equal(
    bundleVersion("1.2.3-alpha.1", 42),
    String(versionCode("1.2.3", 42)),
  );
  assert.deepEqual(JSON.parse(configJson("0.1.0", 2)), {
    bundle: { iOS: { bundleVersion: "100002" } },
  });
  // A new version beats any build of the one before it.
  assert.ok(
    Number(bundleVersion("0.1.1", 0)) > Number(bundleVersion("0.1.0", 999)),
  );
});

test("what `tauri ios build --build-number N` makes (0.1.0.N) is refused (ITMS-90060)", () => {
  assert.match(
    bundleVersionProblems("0.1.0.3").join("\n"),
    /not one to three period-separated/,
  );
  assert.deepEqual(bundleVersionProblems("100003"), []);
  assert.deepEqual(bundleVersionProblems("0.1.0"), []);
  assert.match(
    bundleVersionProblems("0.1.0", 100003).join("\n"),
    /is "0\.1\.0", not 100003/,
  );
  assert.deepEqual(bundleVersionProblems(null), ["CFBundleVersion is missing"]);
});

test("the command prints the number and the --config JSON, and checks a built app", async () => {
  const env = { ...process.env, MYCARLOS_BUILD_NUMBER: "5" };
  const version = JSON.parse(
    fs.readFileSync(
      path.join(import.meta.dirname, "../src-tauri/tauri.conf.json"),
      "utf8",
    ),
  ).version;
  assert.equal(
    execFileSync(process.execPath, [script], { env, encoding: "utf8" }).trim(),
    String(versionCode(version, 5)),
  );
  assert.equal(
    execFileSync(process.execPath, [script, "--config"], {
      env,
      encoding: "utf8",
    }).trim(),
    configJson(version, 5),
  );
  const app = fs.mkdtempSync(path.join(os.tmpdir(), "ios-build-number-"));
  try {
    const plist = (value) =>
      fs.writeFileSync(
        path.join(app, "Info.plist"),
        `<plist><dict><key>CFBundleVersion</key><string>${value}</string></dict></plist>`,
      );
    plist("0.1.0.5");
    assert.equal(await builtBundleVersion(app), "0.1.0.5");
    const refused = spawnSync(process.execPath, [script, "--check", app], {
      encoding: "utf8",
    });
    assert.equal(refused.status, 1);
    assert.match(refused.stderr, /ITMS-90060/);
    plist("100005");
    const passed = spawnSync(
      process.execPath,
      [script, "--check", app, "--expect", "100005"],
      {
        encoding: "utf8",
      },
    );
    assert.equal(passed.status, 0, passed.stderr);
  } finally {
    fs.rmSync(app, { recursive: true, force: true });
  }
});
