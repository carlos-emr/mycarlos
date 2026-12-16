import assert from "node:assert/strict";
import { createHash, randomUUID } from "node:crypto";
import { readFile } from "node:fs/promises";
import { setTimeout as delay } from "node:timers/promises";
import {
  appPackage as app,
  emulatorSerial,
} from "./android-emulator-preflight.mjs";
import {
  foregroundActivity,
  launchFromHome,
  tapDownloadsRoot,
} from "./android-picker-interaction.mjs";

const documentsUi = /.*\.documentsui/;
const serial = emulatorSerial();
const { _android: android, expect } = await import("@playwright/test");
const devices = await android.devices({ host: "127.0.0.1", port: 5037 });
try {
  assert.equal(devices.length, 1, "Use a single fresh Android emulator");
  const [device] = devices;
  assert.equal(device.serial(), serial);
  device.setDefaultTimeout(30_000);
  const page = await (await device.webView({ pkg: app })).page();
  page.setDefaultTimeout(30_000);
  const button = (name) => page.getByRole("button", { name, exact: true });
  // The system picker and the camera open from the Add file chooser (#489
  // replaced the toolbar's New and Take a photo buttons with it): the visible
  // Add file button, then the choice in its dialog, as chooseAdd in
  // tests/support/menus.ts does in the browser specs.
  const chooseAdd = async (choice) => {
    await button("Add file").locator("visible=true").first().click();
    await page
      .getByRole("dialog", { name: "Add file", exact: true })
      .getByRole("button", { name: choice, exact: true })
      .click();
  };
  const openPicker = () => chooseAdd("Import file");
  const vaultStatus = () =>
    page.evaluate(() => window.__TAURI_INTERNALS__.invoke("vault_status"));
  const native = (selector) => ({ pkg: documentsUi, ...selector });
  const downloads = async () => {
    await device.tap(native({ desc: "Show roots" }));
    await tapDownloadsRoot(device, native({ text: "Downloads" }));
  };

  // Only a first-run app is eligible. Do not unlock or clear an existing vault.
  assert.equal(await vaultStatus(), "absent");
  await expect(
    page.getByRole("heading", { name: "Make myCarlos comfortable for you" }),
  ).toBeVisible();
  const shorter = button("Shorter delay");
  for (let i = 0; i < 15 && (await shorter.isEnabled()); i++)
    await shorter.click();
  await expect(shorter).toBeDisabled();
  await expect(page.locator(".auto-lock-value")).toHaveText(/1\u2069? minute$/);
  await button("Continue").click();
  const passphrase = randomUUID();
  // The device opens vaults by username and passphrase (#716): the first vault
  // is given one here, and the unlock screen asks for it again.
  const vaultName = `FAKE-picker-vault-${randomUUID().slice(0, 8)}`;
  await page.getByLabel("Vault username", { exact: true }).fill(vaultName);
  await page
    .getByLabel("Whose records will you keep here?")
    .fill("FAKE Android");
  await page.getByRole("checkbox", { name: "Add them later" }).check();
  await page.getByLabel("Passphrase", { exact: true }).fill(passphrase);
  await page.getByLabel("Confirm passphrase", { exact: true }).fill(passphrase);
  await button("Create vault").click();
  await button("Lock vault and finish later").click();
  await button("Discard key and lock").click();
  const lockHeading = page.getByRole("heading", { name: "Unlock your vault" });
  await expect(lockHeading).toBeVisible({ timeout: 30_000 });
  assert.equal(await vaultStatus(), "locked");
  await page.getByLabel("Vault username", { exact: true }).fill(vaultName);
  await page.getByLabel("Passphrase", { exact: true }).fill(passphrase);
  await button("Unlock").click();
  // Unlock reports how the interrupted setup ended before offering another key.
  await expect(
    page.getByText(
      /Recovery key setup ended .*that key does not open the vault/,
    ),
  ).toBeVisible({ timeout: 30_000 });
  assert.equal(await vaultStatus(), "unlocked");
  console.log(
    "PASS Fresh vault locked after recovery setup and unlocked again",
  );

  // Use names unique to this run. DocumentsUI supplies the Downloads document URI.
  const run = randomUUID().slice(0, 8);
  const source = `FAKE-picker-${run}.pdf`;
  const copy = `FAKE-copy-${run}.pdf`;
  const fixture = await readFile(
    new URL("../dev-data/FAKE_Avery_Patient_Bloodwork.pdf", import.meta.url),
  );
  const directory = "/sdcard/Download";
  await device.push(fixture, `${directory}/${source}`);
  try {
    await device.shell(
      `am broadcast -a android.intent.action.MEDIA_SCANNER_SCAN_FILE -d file://${directory}/${source}`,
    );
    await openPicker();
    await downloads();
    const document = native({ text: source });
    await device.wait(document);
    // Real elapsed time in the system activity, with the WebView hidden and the
    // vault's native and renderer idle clocks both running.
    await delay(65_000);
    await device.tap(document);
    const row = button(source);
    await expect(row).toBeVisible({ timeout: 30_000 });
    assert.equal(await vaultStatus(), "unlocked");
    console.log(
      "PASS Downloads PDF imported under its filename after 65 seconds in the picker",
    );

    await row.click();
    await button("Save a copy to this device").click();
    await button("Save a copy").click();
    await downloads();
    await device.fill(native({ clazz: "android.widget.EditText" }), copy);
    await device.tap(native({ text: /^(Save|SAVE)$/ }));
    // A committed export must match every byte. The input and output are distinct.
    const digest = createHash("sha256").update(fixture).digest("hex");
    await expect
      .poll(
        async () =>
          (await device.shell(`sha256sum ${directory}/${copy}`))
            .toString()
            .split(/\s+/)[0],
        { timeout: 30_000 },
      )
      .toBe(digest);
    console.log(
      "PASS Save a copy wrote the original PDF bytes to the chosen Downloads file",
    );

    const details = page.getByRole("dialog", { name: source, exact: true });
    if (await details.isVisible())
      await details
        .getByRole("button", { name: "Close document details", exact: true })
        .click();
    const foreground = async () =>
      foregroundActivity(await device.shell("dumpsys activity activities"));
    let original;
    await expect
      .poll(async () => (original = await foreground())?.packageName)
      .toBe(app);
    // Every record the vault holds, from the native side, not only the row of the document imported
    // above: a record a cancelled pick added under another name must not pass, and a locked
    // vault's hidden library shows no rows at all.
    const recordCount = () =>
      page.evaluate(
        async () =>
          (await window.__TAURI_INTERNALS__.invoke("vault_snapshot")).records
            .length,
      );
    const recordsBefore = await recordCount();
    // Back from the picker is not leaving the app: the pick is cancelled and the vault stays open.
    const nothingChosen = page.getByText(
      "No files selected. Nothing changed.",
      {
        exact: true,
      },
    );
    await openPicker();
    await device.wait(native({ desc: "Show roots" }));
    await expect
      .poll(
        async () => {
          const now = (await foreground())?.packageName;
          // Only while the system picker is in front: a Back during a transition would go to the app.
          if (now?.endsWith(".documentsui")) await device.input.press("Back");
          return now;
        },
        { timeout: 20_000, intervals: [1_000] },
      )
      .toBe(app);
    try {
      await expect(nothingChosen).toBeVisible({ timeout: 30_000 });
    } catch (error) {
      // Known product issue mycarlos#706: now and then the cancelled pick never settles, so the
      // library stays on "Working…" with the vault open. Only that exact picture is named here, so a
      // red marked with it can be told apart (and rerun); any other failure of this step is thrown as
      // it came.
      const stuck = await button("Working…")
        .isVisible()
        .catch(() => false);
      const open = (await vaultStatus().catch(() => null)) === "unlocked";
      if (!stuck || !open) throw error;
      console.log(
        "KNOWN ISSUE mycarlos#706: the cancelled pick never settled; the library is still Working… with the vault open",
      );
      throw new Error(
        "KNOWN ISSUE mycarlos#706: Back from the picker left the import on Working…",
        { cause: error },
      );
    }
    assert.equal(await vaultStatus(), "unlocked");
    await expect(lockHeading).toHaveCount(0);
    await expect(row).toHaveCount(1);
    console.log("PASS Back from the picker left the vault open");

    // The camera's permission question is Android's own window over the app, held like a picker:
    // answering it is not leaving either. Where the emulator shows no question, that is said and
    // the rest of the journey runs.
    await chooseAdd("Take photo");
    await page
      .getByRole("dialog", { name: "Take a photo", exact: true })
      .getByRole("button", { name: "Use the camera", exact: true })
      .click();
    const allow = {
      pkg: "com.android.permissioncontroller",
      res: "com.android.permissioncontroller:id/permission_allow_foreground_only_button",
    };
    // Only a wait that timed out means no question; any other failure is the journey's own.
    // A timeout arrives in one of two shapes: Playwright's own TimeoutError, or, when the
    // on-device driver gives up first, a plain Error carrying the driver's text (Playwright's
    // Android transport rejects with `new Error(<driver error>)`, so its name is "Error"). The
    // client then prefixes every API error's message with the API name ("androidDevice.wait: ").
    const timedOut = (error) =>
      error?.name === "TimeoutError" ||
      /^(?:androidDevice\.wait: )?java\.lang\.RuntimeException: Timed out waiting for selector\b/.test(
        error?.message ?? "",
      );
    const asked = await device.wait(allow, { timeout: 20_000 }).then(
      () => true,
      (error) => {
        if (timedOut(error)) return false;
        throw error;
      },
    );
    // A question this journey does not recognise must not pass as no question at all.
    if (!asked) {
      assert.notEqual(
        (await foreground())?.packageName,
        allow.pkg,
        "a permission question is showing that the journey did not recognise",
      );
    }
    if (asked) {
      await device.tap(allow);
      await expect
        .poll(async () => (await foreground())?.packageName, {
          timeout: 20_000,
        })
        .toBe(app);
      await delay(3_000);
      assert.equal(await vaultStatus(), "unlocked");
      await expect(lockHeading).toHaveCount(0);
      console.log("PASS The camera permission question left the vault open");
    } else {
      console.log("PENDING No camera permission question on this emulator");
    }
    await page.keyboard.press("Escape");
    await expect(page.getByRole("dialog")).toHaveCount(0);

    await openPicker();
    await device.wait(native({ desc: "Show roots" }));
    await device.input.press("Home");
    await expect
      .poll(async () => (await foreground())?.packageName ?? "", {
        timeout: 20_000,
      })
      .toMatch(/launcher/i);
    console.log(await launchFromHome(device, original.component));
    let resumed;
    await expect
      .poll(async () => (resumed = await foreground())?.packageName ?? "", {
        timeout: 20_000,
      })
      .toMatch(/^(?:ca\.carlos\.mycarlos|[\w.]+\.documentsui)$/);
    // Returning to DocumentsUI is still a pending pick. Back from there would
    // exercise foreground cancellation, a different lifecycle from returning
    // to the app after Home. Record the observed branch in the artifact.
    if (resumed.packageName !== app) {
      console.log(
        "PENDING Home restored the system picker; return to the app after background settlement still needs device evidence",
      );
      // The app is behind the picker, but its page may still answer. When it does, the cancelled
      // pick must have added no record; when it does not, that is said, not passed over.
      const behind = await recordCount().then(
        (count) => count,
        () => undefined,
      );
      if (behind === undefined)
        console.log(
          "PENDING the vault's records could not be read behind the picker (locked, or the page did not answer)",
        );
      else
        assert.equal(
          behind,
          recordsBefore,
          "The cancelled pick must add no record",
        );
    } else {
      assert.deepEqual(
        resumed,
        original,
        "Home must return to the existing app activity and task",
      );
      // The picker is finished by the launcher after the page is visible again, so the page alone
      // cannot tell this from Back. Android says Home was pressed (the app's Home-key notice), and
      // the vault must be locked, with nothing imported.
      try {
        await expect(lockHeading).toBeVisible({ timeout: 30_000 });
        assert.equal(await vaultStatus(), "locked");
        await expect(row).toHaveCount(0);
        // The lock must come from the Home press, not from the older hidden-page rule. Android may
        // deliver the press before the picker settles (picker open=true: the poll at settlement saw
        // it) or after (picker open=false: the pushed notice locked). Either must lock; which one
        // happened is printed for the artifact.
        const homeLog = (
          await device.shell("logcat -d -s MyCarlosHomeKey")
        ).toString();
        const order = /Home pressed, picker open=(true|false)/.exec(homeLog);
        assert.ok(order, "the app must have been told Home was pressed");
        console.log(
          order[1] === "true"
            ? "HOME notice arrived while the picker was open"
            : "HOME notice arrived after the picker settled",
        );
      } finally {
        // This vault and the record are synthetic. Record states, not file names.
        const observe = (result) => result.catch(() => "unavailable");
        const [vault, visibility, lock, recordVisible] = await Promise.all([
          observe(vaultStatus()),
          observe(page.evaluate(() => document.visibilityState)),
          observe(lockHeading.isVisible()),
          observe(row.isVisible()),
        ]);
        console.log(
          "HOME observation:",
          JSON.stringify({ vault, visibility, lock, recordVisible }),
        );
      }
      console.log("PASS Home with the picker open returned to a locked vault");
      // A locked vault lists nothing, so it is opened again with this run's synthetic passphrase
      // and what it holds is counted: the cancelled pick must have added no record.
      await page.getByLabel("Vault username", { exact: true }).fill(vaultName);
      await page.getByLabel("Passphrase", { exact: true }).fill(passphrase);
      await button("Unlock").click();
      await expect(row).toBeVisible({ timeout: 30_000 });
      assert.equal(
        await recordCount(),
        recordsBefore,
        "The cancelled pick must add no record",
      );
      console.log("PASS unlocked again, the vault holds no new record");

      // The same Home press with the picker's answer held back from the page (#706). The app's
      // native side can hold an answer until the page's next call to it; when that happened here,
      // Home left the vault open for 30 seconds. It happens only now and then, so this step makes
      // it happen: every native answer is kept from the page until the page starts a call while it
      // handles the activity's "a result came back" event, and only once an answer is in fact held.
      // Nothing else lets the answers through, so the lock below can only come by that event. The hold is this journey's, put in through
      // the debugger: the app has no such switch. It stands at the page's edge, not inside the
      // native event loop.
      await button("Set up later")
        .click({ timeout: 15_000 })
        .catch(() => {});
      await openPicker();
      await device.wait(native({ desc: "Show roots" }));
      await page.evaluate(() => {
        const table = window.__TAURI_INTERNALS__?.callbacks;
        if (!(table instanceof Map))
          throw new Error("the page's table of native answers is not there");
        const state = {
          armedAt: Date.now(),
          held: [],
          heldCount: 0,
          nudges: 0,
          emptyNudgeCalls: 0,
          otherCalls: 0,
          inNudge: false,
          releasedBy: null,
          releasedAt: null,
          shownAt: null,
        };
        // When the page is in front again: the page's own fallback for a pick that never answers
        // counts from here, so the lock below is timed from here too.
        document.addEventListener("visibilitychange", () => {
          if (document.visibilityState === "visible" && state.shownAt === null)
            state.shownAt = Date.now();
        });
        const dispatch = window.dispatchEvent;
        state.release = (by) => {
          if (state.releasedBy) return;
          state.releasedBy = by;
          state.releasedAt = Date.now();
          delete table.get;
          delete table.set;
          delete window.dispatchEvent;
          for (const deliver of state.held.splice(0)) deliver();
        };
        // An answer on its way to the page is kept instead.
        table.get = function (id) {
          const real = Map.prototype.get.call(this, id);
          if (!real) return real;
          return (data) => {
            state.heldCount += 1;
            state.held.push(() => real(data));
          };
        };
        // A call the page starts registers where its answer goes: seen here, with whether the
        // page is handling the activity's event.
        table.set = function (id, callback) {
          if (!state.inNudge) state.otherCalls += 1;
          // The activity's event lets the answers through only once one is held. When the native
          // side is itself still keeping the picker's answer (the fault, happening by itself), the
          // first such call finds nothing held: the hold then stays, takes that call's own answer
          // and the picker's answer it brings with it, and the activity's next event lets them go.
          else if (state.heldCount > 0)
            void Promise.resolve().then(() => state.release("nudge"));
          else state.emptyNudgeCalls += 1;
          return Map.prototype.set.call(this, id, callback);
        };
        window.dispatchEvent = function (event) {
          const nudge = event?.type === "mycarlos-activity-result";
          if (nudge) {
            state.nudges += 1;
            state.inNudge = true;
          }
          try {
            return dispatch.call(this, event);
          } finally {
            if (nudge) state.inNudge = false;
          }
        };
        window.__journeyHeldAnswers = state;
      });
      // While the hold stands this journey asks the native side nothing: its own answer would be held.
      const heldAnswers = () =>
        page.evaluate(() => {
          const state = window.__journeyHeldAnswers;
          return {
            held: state.heldCount,
            nudges: state.nudges,
            // Calls the page made for the activity's event while nothing was held yet: above zero
            // means the native side was keeping the picker's answer back by itself in this run.
            emptyNudgeCalls: state.emptyNudgeCalls,
            otherCalls: state.otherCalls,
            releasedBy: state.releasedBy,
            heldForMs: state.releasedAt && state.releasedAt - state.armedAt,
            // Read once the lock screen shows, so this is no less than the time the lock took
            // after the page came back in front. Null when the page saw no return to the front.
            sinceShownMs: state.shownAt && Date.now() - state.shownAt,
          };
        });
      const endHold = () =>
        page.evaluate(() => window.__journeyHeldAnswers.release("journey"));
      // How each pick ended, in the app's own fixed words on the device's log (they do not pass
      // through the held answers): "cancelled" is the picker's answer reaching the page,
      // "unanswered" is the page giving up on its own after 5 seconds in front.
      const pickEndings = async () =>
        (await device.shell("logcat -d -s MyCarlosPicker"))
          .toString()
          .split("\n")
          .map((line) => /page settled the pick: (.+?)\s*$/.exec(line)?.[1])
          .filter(Boolean);
      const endingsBefore = (await pickEndings()).length;
      await device.input.press("Home");
      await expect
        .poll(async () => (await foreground())?.packageName ?? "", {
          timeout: 20_000,
        })
        .toMatch(/launcher/i);
      console.log(await launchFromHome(device, original.component));
      let back;
      await expect
        .poll(async () => (back = await foreground())?.packageName ?? "", {
          timeout: 20_000,
        })
        .toMatch(/^(?:ca\.carlos\.mycarlos|[\w.]+\.documentsui)$/);
      if (back.packageName !== app) {
        await endHold();
        // Unlike the step above, this one is evidence only when it ran: a run that could not try
        // it must not read as a pass.
        assert.fail(
          "Home restored the system picker; the held answer could not be tried",
        );
      } else {
        let seen;
        try {
          await expect(lockHeading).toBeVisible({ timeout: 30_000 });
        } finally {
          seen = await heldAnswers().catch(() => undefined);
          console.log("HELD observation:", JSON.stringify(seen ?? null));
          // Whatever happened, the steps after this one get their answers again.
          await endHold().catch(() => {});
        }
        assert.ok(seen, "the hold must still be readable");
        assert.ok(seen.held >= 1, "an answer must have been held back");
        assert.equal(
          seen.releasedBy,
          "nudge",
          "only the activity's event may have let the answers through",
        );
        assert.equal(await vaultStatus(), "locked");
        // The lock must have come from the picker's answer arriving, not from the page giving up
        // on the pick by itself (which also locks, 5 seconds after the page is back in front).
        const endings = (await pickEndings()).slice(endingsBefore);
        console.log("HELD pick ended as:", JSON.stringify(endings));
        assert.deepEqual(
          endings,
          ["cancelled"],
          "the held pick must end once, by its answer arriving, not by the page giving up",
        );
        if (seen.sinceShownMs !== null)
          assert.ok(
            seen.sinceShownMs < 5_000,
            `the lock must come before the page would give up on the pick by itself (${seen.sinceShownMs} ms after the page came back)`,
          );
        console.log(
          `PASS Home with the picker's answer held back locked the vault once the activity's event let it through (${seen.heldForMs} ms after the hold began; the pick ended as "cancelled"; lock seen ${seen.sinceShownMs ?? "an unmeasured time"} ms after the page came back)`,
        );
        await page
          .getByLabel("Vault username", { exact: true })
          .fill(vaultName);
        await page.getByLabel("Passphrase", { exact: true }).fill(passphrase);
        await button("Unlock").click();
        await expect(row).toBeVisible({ timeout: 30_000 });
        assert.equal(
          await recordCount(),
          recordsBefore,
          "The cancelled pick must add no record",
        );
      }

      // The recent-apps key with the picker open: recorded, not asserted. The notice keeps only the
      // Home button's reason, and what this key leaves is not yet known.
      // Being a record only, a step that cannot be driven is reported and does not fail the run.
      try {
        // The unlock above offers the recovery key that first setup left out, over the whole page.
        await button("Set up later")
          .click({ timeout: 15_000 })
          .catch(() => {});
        await openPicker();
        await device.wait(native({ desc: "Show roots" }));
        await device.input.press("AppSwitch");
        await delay(3_000);
        console.log(await launchFromHome(device, original.component));
        await delay(10_000);
        console.log(
          "RECENTS observation:",
          JSON.stringify({
            foreground: (await foreground())?.packageName ?? null,
            vault: await vaultStatus().catch(() => "unavailable"),
          }),
        );
      } catch (error) {
        console.log(
          "RECENTS observation unavailable:",
          String(error?.message ?? error).split("\n")[0],
        );
      }
    }
  } finally {
    await device.shell(`rm -f ${directory}/${source} ${directory}/${copy}`);
  }
} finally {
  // Bounded: a close that never settles must not hold the job.
  await Promise.race([
    Promise.all(devices.map((device) => device.close())),
    delay(20_000),
  ]);
}
// Something in the Android connection can keep Node alive after every step has passed, which held
// the job until its time limit. A failed step has already ended the process with its own status.
console.log("DONE The picker journey ran to its end");
process.exit(0);
