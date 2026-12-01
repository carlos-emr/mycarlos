#!/usr/bin/env node
// Drives the debug app in an Android emulator against the loopback FAKE portal
// (scripts/android-portal-fixture.py) and checks how the app trusts a portal.
//
// It proves WIRING, not portal logic: that the platform verifier is asked, that the debug build
// trusts exactly the FAKE test root (#478) and nothing else, and that clear text and a redirect
// are not followed. Every answer the fixture gives is a fixed refusal, and what the app says about it
// is read from the page.
//
// Needs: an emulator that adb sees, the debug app installed (scripts/android-emulator-smoke.sh
// installs it), `python3`, and a debug build with page inspection enabled (the MainActivity patch of
// scripts/configure-android-security.mjs turns it on only for a debuggable app).
// It also dumps the device log (`adb logcat -d`) at the end and fails if any value the run typed or
// received (the linking code, the vault passphrase, the FAKE patient and device names, the fixture's
// refusal code) appears in it: the app's own plugins log nothing, but Tauri, Wry and the generated
// Activity are not ours, and this catches them in CI. The log is saved beside the other results.
// Usage: node scripts/android-portal-trust-check.mjs <output-dir>
// Exit status: 0 when every case came out as expected, 1 otherwise.
//
// STATUS: never run on an emulator. Its page steps (create the vault, open Security, try an address,
// read the answer) were dry-run on 26 Nov against the browser preview of the same screens with the
// shared fake vault, and four selector/flow problems found and fixed (see the README beside this
// patch). The adb, DevTools, fixture and log parts have still not run anywhere.
import { spawn, execFileSync } from "node:child_process";
import { mkdirSync, readFileSync, writeFileSync, existsSync } from "node:fs";
import { join } from "node:path";
import { setTimeout as sleep } from "node:timers/promises";
import { chromium } from "@playwright/test";

const out = process.argv[2];
if (!out) {
  console.error("usage: android-portal-trust-check.mjs <output-dir>");
  process.exit(2);
}
mkdirSync(out, { recursive: true });

const PACKAGE = "ca.carlos.mycarlos";
const PORTS = { trusted: 8443, other: 8444, redirect: 8445, plain: 8080 };
const DEVTOOLS_PORT = 9222;
const PASSPHRASE = "FAKE correct horse battery staple";
// What the app says (English; the check runs with the emulator's default language).
const SAYS = {
  rejected: "The portal did not accept that code",
  incomplete: "The portal request could not be completed",
  address: "Enter the portal HTTPS address",
};

const adb = (...args) =>
  execFileSync("adb", args, {
    encoding: "utf8",
    stdio: ["ignore", "pipe", "pipe"],
  });

// A linking code the app accepts as well formed (it checks the shape before any request), from the
// shared contract's display examples.
function wellFormedCode() {
  const contract = JSON.parse(
    readFileSync("src-tauri/tests/fixtures/delivery-contract.json", "utf8"),
  );
  const example = contract.portal.link_code_display_examples.find(
    (item) => item.expect === undefined,
  );
  return example.typed;
}

// ---- the device log ----
// Values this run puts into the app or gets back from the fixture. They are FAKE, so printing a
// matching log line is safe; a match means something outside our code wrote them to the log.
function logMarkers(code, recoveryKey) {
  return [
    ["the linking code", code],
    ["the linking code without its dashes", code.replaceAll("-", "")],
    // The recovery key as the dialog showed it (groups with spaces), and as one run of characters.
    ["the recovery key as shown", recoveryKey],
    [
      "the recovery key without spaces or dashes",
      recoveryKey?.replace(/[\s-]/g, ""),
    ],
    ["the vault passphrase", PASSPHRASE],
    ["the FAKE patient name", "FAKE Patient"],
    ["the FAKE device name", "FAKE phone"],
    ["the fixture's refusal code", "link_code_invalid"],
  ].filter(([, value]) => value && value.length >= 6);
}
function dumpDeviceLog(file) {
  const text = adb("logcat", "-d", "-v", "threadtime");
  writeFileSync(file, text);
  return text;
}
function findMarkers(text, markers) {
  const found = [];
  for (const line of text.split("\n")) {
    for (const [what, value] of markers) {
      if (line.includes(value)) found.push({ what, line: line.slice(0, 240) });
    }
  }
  return found;
}

// ---- the fixtures ----
const children = [];
function startFixture(name, mode, port, extra = []) {
  const log = join(out, `fixture-${name}.jsonl`);
  const child = spawn(
    "python3",
    [
      "scripts/android-portal-fixture.py",
      "--mode",
      mode,
      "--port",
      String(port),
      "--log",
      log,
      ...extra,
    ],
    { stdio: ["ignore", "pipe", "inherit"] },
  );
  children.push(child);
  return new Promise((resolve, reject) => {
    child.once("error", reject);
    child.stdout.once("data", () => resolve(log));
  });
}
const requests = (log) =>
  existsSync(log)
    ? readFileSync(log, "utf8")
        .split("\n")
        .filter(Boolean)
        .map((line) => JSON.parse(line))
    : [];

// ---- the app ----
async function devtoolsSocket() {
  for (let i = 0; i < 60; i++) {
    const unix = adb("shell", "cat", "/proc/net/unix");
    const match = unix.match(/@?(webview_devtools_remote_\d+)/);
    if (match) return match[1];
    await sleep(1000);
  }
  throw new Error(
    "the app's page inspection socket never appeared (is this a debug build?)",
  );
}

async function createVault(page) {
  // First run: comfort settings, then the vault form (tests/screen-reader-smoke.spec.ts).
  const next = page.getByRole("button", { name: "Continue" });
  if (await next.isVisible({ timeout: 20_000 }).catch(() => false))
    await next.click();
  await page
    .getByRole("heading", { name: "Set up myCarlos on this device" })
    .waitFor({ timeout: 30_000 });
  await page
    .getByRole("textbox", { name: "Whose records" })
    .fill("FAKE Patient");
  await page
    .getByRole("textbox", { name: "Passphrase", exact: true })
    .fill(PASSPHRASE);
  await page
    .getByRole("textbox", { name: "Confirm passphrase" })
    .fill(PASSPHRASE);
  await page.getByRole("checkbox", { name: "Add them later" }).check();
  await page.getByRole("button", { name: "Create vault" }).click();
  // The recovery key dialog that opens after Create vault. Its only way out that does not make
  // the person type the key back is "Lock vault and finish later", so: press that, inside the
  // dialog (the old /later|skip|not now|close/ selector's first match was the "Not now" of the
  // "No recovery key yet" banner behind the dialog, which cannot be clicked while the dialog is
  // open), then unlock again with the passphrase, as a person would.
  // (Creating a vault derives its key from the passphrase, which is slow on an emulator: allow
  // two minutes here and for the unlock below.)
  await page
    .getByRole("heading", { name: "Your recovery key" })
    .waitFor({ timeout: 120_000 });
  // The key the dialog shows is a secret of this run: read it before the dialog goes, so that the
  // device-log check can look for it too. The dialog's text has each group of four (seven of them)
  // on a line of its own, followed by a spelled-out "Group 1: 9 P E 9" line for screen readers:
  // take the lines that are exactly four letters and digits.
  const dialogText = await page.getByRole("dialog").innerText();
  const groups = dialogText
    .split("\n")
    .map((line) => line.trim())
    .filter((line) => /^[0-9A-Z]{4}$/.test(line));
  if (groups.length < 5)
    throw new Error("the recovery key shown in the dialog could not be read");
  const key = groups.join(" ");
  await page
    .getByRole("dialog")
    .getByRole("button", { name: "Lock vault and finish later" })
    .click();
  // It asks "Discard this recovery key?": the key was never set up, so nothing is lost.
  await page
    .getByRole("alertdialog")
    .getByRole("button", { name: "Discard key and lock" })
    .click();
  return key;
}

// After the lock: the unlock screen, with the passphrase just made.
async function unlockVault(page) {
  // exact: getByLabel("Passphrase") alone also matches the "Show passphrase" button and more.
  await page
    .getByRole("textbox", { name: "Passphrase", exact: true })
    .fill(PASSPHRASE);
  await page.getByRole("button", { name: "Unlock", exact: true }).click();
  await page.getByText("Unlocked").first().waitFor({ timeout: 120_000 });
}

async function openSecurity(page) {
  const picker = page.getByRole("combobox", { name: /section/i });
  const button = page.getByRole("button", { name: /^Security/ });
  if (await picker.isVisible({ timeout: 5_000 }).catch(() => false)) {
    await picker.selectOption({ label: "Security" });
  } else {
    await button.first().click();
  }
}

// Tries one address; returns what the page says afterwards. The app shows a refusal in its status
// line (role="status", polite), not in a role="alert", and the page has several status lines (a
// backup size too): so wait for the status line that holds the words the case expects (`says`).
// A previous attempt's words stay on the page until the next result, so two cases in a row must
// not expect the same words (the cases below are ordered so that they do not).
async function link(page, address, code, says) {
  const form = page.getByLabel("Portal HTTPS address");
  await form.fill(address);
  await page.getByLabel("Linking code").fill(code);
  const device = page.getByLabel("Name for this device");
  if (await device.isVisible().catch(() => false))
    await device.fill("FAKE phone");
  await page
    .getByRole("button", { name: "Connect and request approval" })
    .click();
  const line = page.getByRole("status").filter({ hasText: says }).first();
  try {
    await line.waitFor({ timeout: 45_000 });
    return (await line.innerText()).trim();
  } catch {
    // No such words in 45 s: return what the page did say (every status line), so the case
    // FAILS with the real words and the cases after it and the log check still run.
    const said = await page
      .getByRole("status")
      .allInnerTexts()
      .catch(() => []);
    return `TIMED OUT after 45 s without "${says}"; the page said: ${
      said
        .map((text) => text.trim())
        .filter(Boolean)
        .join(" | ") || "(nothing)"
    }`;
  }
}

// ---- the cases ----
const results = [];
let failed = false;
function expectCase(name, ok, detail) {
  results.push({ name, ok, detail });
  console.log(`${ok ? "PASS" : "FAIL"} ${name}: ${detail}`);
  if (!ok) failed = true;
}

try {
  const logs = {
    trusted: await startFixture("trusted", "trusted", PORTS.trusted, [
      "--plain-port",
      String(PORTS.plain),
    ]),
    other: await startFixture("other", "other", PORTS.other),
    redirect: await startFixture("redirect", "redirect", PORTS.redirect),
  };
  // The plain listener belongs to the first fixture, whose log therefore also gets its
  // "plain_connection" events; the trusted log is read for both purposes.
  for (const port of Object.values(PORTS))
    adb("reverse", `tcp:${port}`, `tcp:${port}`);

  // A log that starts empty and is big enough not to roll over before it is read.
  try {
    adb("logcat", "-G", "16M");
  } catch {
    /* an older adb: the default size */
  }
  adb("logcat", "-c");
  adb("shell", "pm", "clear", PACKAGE);
  adb(
    "shell",
    "monkey",
    "-p",
    PACKAGE,
    "-c",
    "android.intent.category.LAUNCHER",
    "1",
  );
  const socket = await devtoolsSocket();
  adb("forward", `tcp:${DEVTOOLS_PORT}`, `localabstract:${socket}`);
  const browser = await chromium.connectOverCDP(
    `http://127.0.0.1:${DEVTOOLS_PORT}`,
  );
  let page = browser.contexts()[0].pages()[0];
  // The recovery key the app shows is the one new secret the flow puts on screen: it is read in
  // createVault and is one of the markers the device log must not hold.
  const recoveryKey = await createVault(page);
  // Locking may have closed the page the connection held (the WebView can reload): take the
  // browser's current one before the unlock.
  if (page.isClosed()) page = browser.contexts()[0].pages()[0];
  await unlockVault(page);
  await openSecurity(page);
  const code = wellFormedCode();

  // 1. The FAKE root is trusted by a debug build: the handshake works and the refusal is read.
  const trusted = await link(
    page,
    `https://localhost:${PORTS.trusted}`,
    code,
    SAYS.rejected,
  );
  expectCase(
    "the debug build trusts the FAKE test root",
    trusted.includes(SAYS.rejected) &&
      requests(logs.trusted).filter((e) => e.event === "request").length === 1,
    trusted,
  );
  // 2. A certificate for another name is refused though the root is trusted: no request arrives.
  const other = await link(
    page,
    `https://localhost:${PORTS.other}`,
    code,
    SAYS.incomplete,
  );
  expectCase(
    "a certificate for another name is refused",
    other.includes(SAYS.incomplete) && requests(logs.other).length === 0,
    other,
  );
  // 3. Clear text is refused before any connection is made. (Before the redirect case: that one
  // ends with the same words as case 2, and a result is only told from the previous one by its
  // words.)
  const before = requests(logs.trusted).filter(
    (e) => e.event === "plain_connection",
  ).length;
  const clear = await link(
    page,
    `http://localhost:${PORTS.plain}`,
    code,
    SAYS.address,
  );
  // A second after the words appear: "nothing connects" is then real, not "nothing yet".
  await sleep(1000);
  const after = requests(logs.trusted).filter(
    (e) => e.event === "plain_connection",
  ).length;
  expectCase(
    "a clear-text address is refused and nothing connects",
    clear.includes(SAYS.address) && after === before,
    clear,
  );
  // 4. A redirect is not followed: one request, never the target.
  const redirect = await link(
    page,
    `https://localhost:${PORTS.redirect}`,
    code,
    SAYS.incomplete,
  );
  // A second after the words appear, so "one request, no second one to the target" is read when
  // a followed redirect would have arrived, not before.
  await sleep(1000);
  const seen = requests(logs.redirect);
  expectCase(
    "a redirect is not followed",
    redirect.includes(SAYS.incomplete) &&
      seen.length === 1 &&
      seen[0].path !== "/redirected",
    `${redirect} (${seen.length} request)`,
  );
  await page.screenshot({ path: join(out, "after-cases.png") });
  // 5. Nothing the run typed or received was written to the device log by anything.
  const deviceLog = dumpDeviceLog(join(out, "device-log.txt"));
  const leaked = findMarkers(deviceLog, logMarkers(code, recoveryKey));
  expectCase(
    "no value of this run is in the device log",
    deviceLog.length > 0 && leaked.length === 0,
    deviceLog.length === 0
      ? "the device log was empty (the check proves nothing)"
      : leaked.length === 0
        ? `${deviceLog.split("\n").length} lines read`
        : leaked
            .slice(0, 5)
            .map((item) => `${item.what}: ${item.line}`)
            .join(" | "),
  );
  await browser.close();
} catch (error) {
  failed = true;
  results.push({ name: "the run", ok: false, detail: String(error) });
  console.error(`FAIL the run: ${error}`);
} finally {
  for (const child of children) child.kill("SIGTERM");
  for (const port of [DEVTOOLS_PORT]) {
    try {
      adb("forward", "--remove", `tcp:${port}`);
    } catch {
      /* not set */
    }
  }
  for (const port of Object.values(PORTS)) {
    try {
      adb("reverse", "--remove", `tcp:${port}`);
    } catch {
      /* not set */
    }
  }
  writeFileSync(
    join(out, "portal-trust-check.json"),
    JSON.stringify(results, null, 2),
  );
}
process.exit(failed ? 1 : 0);
