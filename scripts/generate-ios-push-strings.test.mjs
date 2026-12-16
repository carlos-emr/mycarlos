import assert from "node:assert/strict";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { test } from "node:test";
import {
  expectedFiles,
  parseStrings,
  problems,
  readManifest,
  renderFile,
} from "./generate-ios-push-strings.mjs";

const root = path.resolve(import.meta.dirname, "..");
const catalogues = path.join(root, "src/i18n/locales/fluent");
const resources = path.join(root, "src-tauri/ios-push/Resources");
const manifest = readManifest();
const locales = ["en", "es", "fr", "pl", "pt-BR", "zh-CN", "zh-TW"];

/** A scratch folder with a Fluent catalogue for every locale and a strings folder to match. */
function scratch(
  run,
  { message = "m = A new thing", variables = [], generate = true } = {},
) {
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), "FAKE-ios-strings-"));
  try {
    const ftl = path.join(dir, "ftl");
    const out = path.join(dir, "out");
    fs.mkdirSync(ftl);
    for (const locale of locales)
      fs.writeFileSync(path.join(ftl, `${locale}.ftl`), `${message}\n`);
    const scratchManifest = {
      locales: manifest.locales,
      strings: [{ key: "THING", fluent: "m", variables }],
    };
    for (const [relative, text] of generate
      ? expectedFiles(scratchManifest, ftl)
      : []) {
      fs.mkdirSync(path.dirname(path.join(out, relative)), { recursive: true });
      fs.writeFileSync(path.join(out, relative), text);
    }
    run({ ftl, out, scratchManifest });
  } finally {
    fs.rmSync(dir, { recursive: true, force: true });
  }
}

const lproj = (out, locale) =>
  path.join(out, `${manifest.locales[locale]}.lproj`, "Localizable.strings");

test("the checked-in strings are what the catalogue says, in all seven languages", () => {
  assert.deepEqual(problems(manifest, catalogues, resources), []);
  assert.equal(Object.keys(manifest.locales).length, 7);
});

test("the push sentence is the desktop's, with nothing in it but words", () => {
  const files = expectedFiles(manifest, catalogues);
  const english = files.get("en.lproj/Localizable.strings");
  assert.match(
    english,
    /"MYCARLOS_DOCUMENT_WAITING" = "A new document is waiting\. Unlock myCarlos to see it\.";/,
  );
  for (const [name, text] of files) {
    if (!name.endsWith("/Localizable.strings")) continue;
    const pairs = parseStrings(text);
    assert.deepEqual([...pairs.keys()], ["MYCARLOS_DOCUMENT_WAITING"]);
    assert.doesNotMatch([...pairs.values()][0], /%|\{|\}/);
  }
});

test("the camera and microphone prompts' words are in every language's InfoPlist.strings (#422), and are only words", () => {
  const files = expectedFiles(manifest, catalogues);
  const english = files.get("en.lproj/InfoPlist.strings");
  assert.match(
    english,
    /"NSCameraUsageDescription" = "myCarlos uses the camera only when you tap Take photo or Record video/,
  );
  assert.match(
    english,
    /"NSMicrophoneUsageDescription" = "myCarlos uses the microphone only when you tap Record video/,
  );
  let seen = 0;
  for (const [name, text] of files) {
    if (!name.endsWith("/InfoPlist.strings")) continue;
    seen += 1;
    const pairs = parseStrings(text);
    assert.deepEqual(
      [...pairs.keys()],
      ["NSCameraUsageDescription", "NSMicrophoneUsageDescription"],
    );
    for (const value of pairs.values()) {
      assert.ok(value.trim().length > 20, name);
      assert.doesNotMatch(value, /%|\{|\}/);
    }
  }
  assert.equal(seen, Object.keys(manifest.locales).length);
  // The English words are also the Info.plist's own, so a build with no lproj still says them
  // (scripts/check-purpose-strings.mjs checks they are the same words).
  const plist = fs.readFileSync(
    path.join(import.meta.dirname, "../src-tauri/Info.ios.plist"),
    "utf8",
  );
  assert.match(
    plist,
    /<key>NSCameraUsageDescription<\/key>\s*<string>myCarlos uses the camera only when you tap Take photo or Record video/,
  );
  assert.match(
    plist,
    /<key>NSMicrophoneUsageDescription<\/key>\s*<string>myCarlos uses the microphone only when you tap Record video/,
  );
});

test("a missing file, a missing key and an extra key are each reported", () =>
  scratch(({ ftl, out, scratchManifest }) => {
    assert.deepEqual(problems(scratchManifest, ftl, out), []);
    fs.rmSync(lproj(out, "fr"));
    assert.match(
      problems(scratchManifest, ftl, out).join("\n"),
      /fr\.lproj.*is missing/,
    );
    fs.writeFileSync(lproj(out, "fr"), '/* x */\n"OTHER" = "x";\n');
    const found = problems(scratchManifest, ftl, out).join("\n");
    assert.match(
      found,
      /fr\.lproj\/Localizable\.strings: key THING is missing/,
    );
    assert.match(found, /fr\.lproj\/Localizable\.strings: extra key OTHER/);
  }));

test("a stale or edited value is reported with the command that fixes it", () =>
  scratch(({ ftl, out, scratchManifest }) => {
    fs.writeFileSync(lproj(out, "pl"), '"THING" = "An old thing";\n');
    assert.match(
      problems(scratchManifest, ftl, out).join("\n"),
      /pl\.lproj.*is stale; run npm run ios-push:strings/,
    );
  }));

test("a placeholder that the message does not list, or lists and the file lacks, is refused", () => {
  // The message has a variable but the list does not name it: the generator refuses.
  scratch(
    ({ ftl, scratchManifest }) => {
      assert.throws(
        () =>
          expectedFiles(
            {
              ...scratchManifest,
              strings: [{ key: "THING", fluent: "m", variables: [] }],
            },
            ftl,
          ),
        /variables \[name\] do not match strings\.json \[\]/,
      );
    },
    { message: "m = A thing for { $name }", variables: ["name"] },
  );
  // The list names it and the file has a plain %@ or none: the check refuses.
  scratch(
    ({ ftl, out, scratchManifest }) => {
      assert.deepEqual(problems(scratchManifest, ftl, out), []);
      assert.match(
        fs.readFileSync(lproj(out, "es"), "utf8"),
        /A thing for %1\$@/,
      );
      fs.writeFileSync(lproj(out, "es"), '"THING" = "A thing for %@";\n');
      assert.match(
        problems(scratchManifest, ftl, out).join("\n"),
        /es\.lproj.*placeholders/,
      );
      fs.writeFileSync(lproj(out, "es"), '"THING" = "A thing for nobody";\n');
      assert.match(
        problems(scratchManifest, ftl, out).join("\n"),
        /es\.lproj.*placeholders \[\]/,
      );
    },
    { message: "m = A thing for { $name }", variables: ["name"] },
  );
});

test("a push sentence may not use a selector, a function or an attribute", () => {
  for (const message of [
    "m = { $n ->\n    [one] One\n   *[other] Many\n}",
    "m = { NUMBER($n) }",
    "m = Words\n    .attr = Extra",
  ]) {
    scratch(
      ({ ftl, scratchManifest }) => {
        assert.throws(() => expectedFiles(scratchManifest, ftl));
      },
      { message, variables: ["n"], generate: false },
    );
  }
});

test("quotes, backslashes and new lines survive the file and come back", () => {
  const value = 'He said "stop" \\ then\nleft';
  const text = renderFile([{ key: "K", value }]);
  assert.match(text, /"K" = "He said \\"stop\\" \\\\ then\\nleft";/);
  assert.equal(parseStrings(text).get("K"), value);
});

test("a literal percent sign is written as two, so it can never be a live placeholder", () =>
  scratch(
    ({ ftl, out, scratchManifest }) => {
      const written = fs.readFileSync(lproj(out, "en"), "utf8");
      assert.match(written, /"THING" = "100%% done, 5%%@ left";/);
      // Read back, it is the text the Fluent message says.
      assert.equal(parseStrings(written).get("THING"), "100%% done, 5%%@ left");
      // The check treats `%%` as text: a file with it is current, one with a bare % is refused.
      assert.deepEqual(problems(scratchManifest, ftl, out), []);
      fs.writeFileSync(lproj(out, "en"), '"THING" = "100% done, 5%@ left";\n');
      assert.match(
        problems(scratchManifest, ftl, out).join("\n"),
        /en\.lproj.*placeholders/,
      );
    },
    { message: "m = 100% done, 5%@ left" },
  ));

test("a variable used twice is refused when the files are generated", () =>
  scratch(
    ({ ftl, scratchManifest }) => {
      assert.throws(
        () => expectedFiles(scratchManifest, ftl),
        /placeholder \$name is used more than once/,
      );
    },
    {
      message: "m = { $name } and again { $name }",
      variables: ["name"],
      generate: false,
    },
  ));

test("control characters are refused, and the tab and the line break are not", () => {
  for (const bad of [
    "a\u0000b",
    "a b",
    "a b",
    "a\u0085b",
    "a\u007fb",
    "a\u001bb",
  ])
    assert.throws(
      () => renderFile([{ key: "K", value: bad }]),
      /control characters/,
      JSON.stringify(bad),
    );
  assert.match(
    renderFile([{ key: "K", value: "a\tb\nc" }]),
    /"K" = "a\tb\\nc";/,
  );
});

test("the key list itself is checked: no repeats, no lower-case keys", () => {
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), "FAKE-ios-manifest-"));
  try {
    const write = (strings) => {
      const file = path.join(dir, "strings.json");
      fs.writeFileSync(file, JSON.stringify({ locales: {}, strings }));
      return file;
    };
    assert.throws(
      () =>
        readManifest(
          write([
            { key: "A", fluent: "a", variables: [] },
            { key: "A", fluent: "b", variables: [] },
          ]),
        ),
      /repeats a key/,
    );
    assert.throws(
      () => readManifest(write([{ key: "lower", fluent: "a", variables: [] }])),
      /UPPER_SNAKE/,
    );
  } finally {
    fs.rmSync(dir, { recursive: true, force: true });
  }
});
