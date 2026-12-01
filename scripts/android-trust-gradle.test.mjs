import assert from "node:assert/strict";
import { existsSync } from "node:fs";
import { readFile } from "node:fs/promises";
import test from "node:test";
import {
  VERIFIER_COMPONENT,
  verificationMetadata,
} from "./configure-android-security.mjs";

// The Gradle file of the Android trust plugin (src-tauri/android-trust/android) compiles the platform
// verifier's Kotlin half from reviewed source kept in this repository. These tests pin the rules around
// it, because nothing else would notice a loosening.
const gradle = await readFile(
  new URL(
    "../src-tauri/android-trust/android/build.gradle.kts",
    import.meta.url,
  ),
  "utf8",
);
const lock = await readFile(
  new URL("../src-tauri/Cargo.lock", import.meta.url),
  "utf8",
);
const vendor = new URL("../src-tauri/vendor/", import.meta.url);
const manifest = JSON.parse(
  await readFile(new URL("android-kotlin-upstream.json", vendor), "utf8"),
);
const KOTLIN =
  "android/rustls-platform-verifier/src/main/java/org/rustls/platformverifier/CertificateVerifier.kt";
const kotlin = await readFile(
  new URL(`rustls-platform-verifier-android-kotlin/${KOTLIN}`, vendor),
  "utf8",
);

test("the verifier's Kotlin half is compiled from the vendored source and nothing is downloaded for it", () => {
  // The source set points at the reviewed copy, and that copy is there.
  assert.match(
    gradle,
    /java\.srcDir\("\.\.\/\.\.\/vendor\/rustls-platform-verifier-android-kotlin\/android\/rustls-platform-verifier\/src\/main\/java"\)/,
  );
  assert.ok(
    existsSync(
      new URL(`rustls-platform-verifier-android-kotlin/${KOTLIN}`, vendor),
    ),
  );
  // No Maven repository, no exclusive content, and no prebuilt verifier dependency: a prebuilt one
  // would carry the unpatched class a second time.
  assert.doesNotMatch(
    gradle,
    /\bmaven\s*\{|exclusiveContent|includeGroup|rootProject\.allprojects/,
  );
  assert.doesNotMatch(
    gradle,
    /\bmavenCentral\(|\bjcenter\(|\bgoogle\(|allowInsecureProtocol/,
  );
  assert.doesNotMatch(gradle, /org\.rustls:rustls-platform-verifier/);
  assert.match(gradle, /implementation\(project\(":tauri-android"\)\)/);
});

test("the vendored Kotlin is the version the crate lock asks for, taken from a pinned commit", () => {
  const at = lock.indexOf('name = "rustls-platform-verifier-android"');
  assert.ok(at >= 0);
  const version = /version = "([^"]+)"/.exec(lock.slice(at))?.[1];
  assert.equal(manifest.version, version);
  assert.match(manifest.upstreamRevision, /^[0-9a-f]{40}$/);
  assert.equal(
    manifest.baseUrl,
    `https://raw.githubusercontent.com/rustls/rustls-platform-verifier/${manifest.upstreamRevision}/`,
  );
  assert.deepEqual(
    Object.keys(manifest.files).sort(),
    [KOTLIN, "LICENSE-APACHE", "LICENSE-MIT"].sort(),
  );
  for (const sha256 of Object.values(manifest.files)) {
    assert.match(sha256, /^[0-9a-f]{64}$/);
  }
});

test("the one patch makes the system trust manager the platform's default, so the app's network security configuration applies", () => {
  // `null`: the default trust manager (RootTrustManager), which applies the app's configuration.
  assert.match(kotlin, /makeLazyTrustManager\(null\)/);
  // The key store is not handed to the factory for the system trust manager any more: with a key
  // store Android trusts exactly that store and skips the configuration.
  assert.doesNotMatch(kotlin, /makeLazyTrustManager\(systemKeystore\)/);
  // Revocation is checked only for a chain that ends at a system authority; a chain that ends at an
  // authority the configuration added has no revocation information to check.
  assert.match(
    kotlin,
    /validChain\.none \{ keystore\.getCertificateAlias\(it\) != null \}/,
  );
  // No test flag ships: the mock roots and short cuts are dead code.
  assert.match(
    kotlin,
    /private object BuildConfig \{\s*const val TEST = false\s*\}/,
  );
});

test("the system key store the revocation step reads is loaded (an unloaded one threw after the chain was trusted and failed every portal TLS handshake)", () => {
  // `makeLazyTrustManager(null)` no longer loads `systemKeystore`, which upstream did through it, so
  // the property loads it itself. `getCertificateAlias` on an unloaded key store throws
  // "Uninitialized keystore", which is not a CertificateException and left the verifier as a failed
  // native call: rustls sent handshake_failure for it (seen on a real phone, 1 Dec 2026).
  const property =
    /private val systemKeystore: KeyStore\? = try \{([^]*?)\n    \}\n/.exec(
      kotlin,
    );
  assert.ok(property, "systemKeystore is declared as a try expression");
  assert.match(
    property[1],
    /KeyStore\.getInstance\("AndroidCAStore"\)\.also \{ it\.load\(null\) \}/,
  );
  // A key store that cannot be loaded is null, which the check answers as Unavailable (fail closed).
  assert.match(property[1], /catch \(e: Exception\) \{[^}]*\bnull\s*$/);
  assert.match(
    kotlin,
    /if \(keystore == null\) \{\s*return VerificationResult\(StatusCode\.Unavailable\)\s*\}/,
  );
});

test("R8 keeps the plugin entry and the verifier's classes by name", async () => {
  const rules = await readFile(
    new URL(
      "../src-tauri/android-trust/android/consumer-rules.pro",
      import.meta.url,
    ),
    "utf8",
  );
  assert.match(
    rules,
    /-keep class ca\.carlos\.mycarlos\.trust\.PortalTrustPlugin/,
  );
  assert.match(
    rules,
    /-keep, includedescriptorclasses class org\.rustls\.platformverifier\.\*\* \{ \*; \}/,
  );
});

test("the plugin passes the application context, never the activity", async () => {
  const plugin = await readFile(
    new URL(
      "../src-tauri/android-trust/android/src/main/java/ca/carlos/mycarlos/trust/PortalTrustPlugin.kt",
      import.meta.url,
    ),
    "utf8",
  );
  assert.match(plugin, /nativeInit\(activity\.applicationContext\)/);
  assert.doesNotMatch(plugin, /nativeInit\(activity\)/);
  assert.doesNotMatch(plugin, /Log\.|println/);
});

// The Gradle dependency-verification file the patcher still writes for the earlier prebuilt component
// is no longer needed by this build (nothing fetches that component); its test stays so that the
// patcher's output does not change unnoticed until it is removed.
test("the patcher's verification metadata is still self-consistent", () => {
  const at = lock.indexOf('name = "rustls-platform-verifier-android"');
  const version = /version = "([^"]+)"/.exec(lock.slice(at))?.[1];
  assert.equal(VERIFIER_COMPONENT.version, version);
  assert.equal(VERIFIER_COMPONENT.group, "org.rustls");
  const xml = verificationMetadata();
  for (const [file, sha256] of Object.entries(VERIFIER_COMPONENT.files)) {
    assert.match(sha256, /^[0-9a-f]{64}$/);
    assert.ok(xml.includes(`<artifact name="${file}">`), file);
    assert.ok(xml.includes(`<sha256 value="${sha256}"/>`), file);
  }
});
