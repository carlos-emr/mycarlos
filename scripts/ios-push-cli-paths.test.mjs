import assert from "node:assert/strict";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { spawnSync } from "node:child_process";
import { fileURLToPath, pathToFileURL } from "node:url";
import { test } from "node:test";

const source = path.resolve(import.meta.dirname, "..");
const manifestFile = path.join(source, "src-tauri/ios-push/strings.json");
const manifest = JSON.parse(fs.readFileSync(manifestFile, "utf8"));
const fluentPackage = path.dirname(
  fileURLToPath(import.meta.resolve("@fluent/syntax")),
);

function checkout(run) {
  for (const linked of [false, true]) {
    const scratch = fs.mkdtempSync(
      path.join(os.tmpdir(), "ios notice café paths "),
    );
    try {
      const root = path.join(fs.realpathSync.native(scratch), "checkout");
      fs.mkdirSync(root);
      const temp = linked
        ? path.join(path.dirname(root), "linked checkout")
        : root;
      if (linked) fs.symlinkSync(root, temp, "junction");
      const scripts = path.join(temp, "scripts");
      fs.mkdirSync(scripts);
      fs.copyFileSync(
        path.join(source, "scripts/cli-entry-point.mjs"),
        path.join(scripts, "cli-entry-point.mjs"),
      );
      fs.mkdirSync(path.join(temp, "src-tauri/ios-push"), { recursive: true });
      fs.cpSync(
        manifestFile,
        path.join(temp, "src-tauri/ios-push/strings.json"),
      );
      run({ temp, scripts });
    } finally {
      fs.rmSync(scratch, { recursive: true, force: true });
    }
  }
}

function run(script, ...args) {
  return spawnSync(process.execPath, [script, ...args], {
    encoding: "utf8",
  });
}

function assertImport(script, exportName) {
  const imported = spawnSync(
    process.execPath,
    [
      "--input-type=module",
      "--eval",
      `
      const module = await import(${JSON.stringify(pathToFileURL(script).href)});
      console.log(typeof module[${JSON.stringify(exportName)}]);
    `,
    ],
    { encoding: "utf8" },
  );
  assert.equal(imported.status, 0, imported.stderr);
  assert.equal(imported.stdout.trim(), "function");
}

test("generator imports, runs and rejects stale strings through canonical and linked checkout paths", () =>
  checkout(({ temp, scripts }) => {
    fs.copyFileSync(
      path.join(source, "scripts/generate-ios-push-strings.mjs"),
      path.join(scripts, "generate-ios-push-strings.mjs"),
    );
    fs.copyFileSync(
      path.join(source, "scripts/generate-fluent-bindings.mjs"),
      path.join(scripts, "generate-fluent-bindings.mjs"),
    );
    fs.cpSync(
      path.join(source, "src/i18n/locales/fluent"),
      path.join(temp, "src/i18n/locales/fluent"),
      { recursive: true },
    );
    fs.cpSync(
      path.join(source, "src-tauri/ios-push/Resources"),
      path.join(temp, "src-tauri/ios-push/Resources"),
      { recursive: true },
    );
    const fluent = path.join(temp, "node_modules/@fluent/syntax");
    fs.mkdirSync(path.dirname(fluent), { recursive: true });
    fs.cpSync(fluentPackage, fluent, { recursive: true });

    const script = path.join(scripts, "generate-ios-push-strings.mjs");
    const current = run(script, "--check");
    assert.equal(current.status, 0, current.stderr);
    assert.match(current.stdout, /1 key\(s\) in 7 languages are current/);

    fs.writeFileSync(
      path.join(
        temp,
        "src-tauri/ios-push/Resources/en.lproj/Localizable.strings",
      ),
      '"MYCARLOS_DOCUMENT_WAITING" = "stale";\n',
    );
    assertImport(script, "readManifest");
    const stale = run(script, "--check");
    assert.equal(stale.status, 1, stale.stdout);
    assert.match(stale.stderr, /en\.lproj\/Localizable\.strings is stale/);
  }));

test("wiring imports and checks projects through canonical and linked checkout paths", () =>
  checkout(({ temp, scripts }) => {
    const script = path.join(scripts, "wire-ios-push-strings.mjs");
    fs.copyFileSync(
      path.join(source, "scripts/wire-ios-push-strings.mjs"),
      script,
    );
    assertImport(script, "wire");
    const project = path.join(temp, "project.yml");
    fs.writeFileSync(
      project,
      "targets:\n  myCarlos:\n    sources:\n      - path: App.swift\n",
    );
    const wired = run(script, project);
    assert.equal(wired.status, 0, wired.stderr);
    assert.match(
      wired.stdout,
      /iPhone notice strings wired into the app bundle/,
    );
    const alreadyWired = run(script, project);
    assert.equal(alreadyWired.status, 0, alreadyWired.stderr);
    assert.match(alreadyWired.stdout, /already wired/);

    const invalid = path.join(temp, "invalid-project.yml");
    fs.writeFileSync(invalid, "targets:\n  myCarlos:\n    files: []\n");
    const rejected = run(script, invalid);
    assert.equal(rejected.status, 1, rejected.stdout);
    assert.match(rejected.stderr, /has no `sources:` list/);
  }));

test("bundle checker imports and checks bundles through canonical and linked checkout paths", () =>
  checkout(({ temp, scripts }) => {
    const script = path.join(scripts, "check-ios-push-bundle.mjs");
    fs.copyFileSync(
      path.join(source, "scripts/check-ios-push-bundle.mjs"),
      script,
    );
    assertImport(script, "problems");
    const app = path.join(temp, "Fake.app");
    for (const lproj of new Set(Object.values(manifest.locales))) {
      const directory = path.join(app, `${lproj}.lproj`);
      fs.mkdirSync(directory, { recursive: true });
      fs.writeFileSync(
        path.join(directory, "Localizable.strings"),
        manifest.strings.map(({ key }) => `"${key}" = "notice";`).join("\n"),
      );
    }
    const good = run(script, app);
    assert.equal(good.status, 0, good.stderr);
    assert.match(good.stdout, /present in .* for every language/);

    fs.unlinkSync(path.join(app, "fr.lproj/Localizable.strings"));
    const incomplete = run(script, app);
    assert.equal(incomplete.status, 1, incomplete.stdout);
    assert.match(
      incomplete.stderr,
      /fr\.lproj\/Localizable\.strings is not in the app's root/,
    );
  }));
