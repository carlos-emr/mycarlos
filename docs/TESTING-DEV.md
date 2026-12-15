# Testing myCarlos: automated tests and developer set-ups

- **Covers:** every automated test layer and check, its command, and the CI job that runs it; the Windows,
  Android-emulator and loopback-portal set-ups that some of them need; the playtest rules.
- **For:** developers and AI agents. People trying a build by hand read [TESTING.md](../TESTING.md); setting up a
  computer, and the order to run checks in before a push, are in [CONTRIBUTING.md](../CONTRIBUTING.md).
- **Source of truth:** `package.json` (scripts), `.github/workflows/*.yml` and the test files named below; where
  this page and they differ, they win.
- **Last verified** against `main` at `929765984d0`, 8 December 2026: every command, script, path and job name on
  this page exists there.

## Test layers

| Layer | Where | Command | Notes |
| --- | --- | --- | --- |
| Types and translations | `src/`, `src/i18n/locales/` | `npm run check` | `tsc -b` plus the Fluent and iOS push string checks. Use `tsc -b`, not `tsc --noEmit`, which misses project-reference errors. |
| Formatting | `src/`, `tests/`, `scripts/*.mjs` | `npm run format:check` (`npm run format` fixes) | Prettier. Rust: `cargo fmt --manifest-path src-tauri/Cargo.toml -- --check`. |
| Component tests | `src/**/*.test.ts(x)` | `npm test` | Vitest in headless Chromium through Playwright: run `npx playwright install chromium` once. |
| Browser end-to-end | `tests/*.spec.ts` | `npm run test:e2e` | Playwright against the browser preview: viewports, accessibility (axe), hostile file names. |
| WebKit | `tests/video-keys.spec.ts` | `npx playwright test -c playwright.webkit.config.ts tests/video-keys.spec.ts` | Run on macOS in CI. |
| Script tests | `scripts/*.test.mjs`, `scripts/*test*.py` | `npm run test:*` (see `package.json`), `python3 -m unittest …` | Release, Android, iOS, notices and dev-data scripts each have their own. |
| Rust library and integration tests | `src-tauri/src/**` (`#[cfg(test)]`), `src-tauri/tests/` | `cargo test --manifest-path src-tauri/Cargo.toml --locked --features ai-helper-stub -- --test-threads=1` | Linux CI adds `android-push` to the features. The single test thread is CI's choice too. |
| Lints | Rust | `cargo clippy --manifest-path src-tauri/Cargo.toml --all-targets --locked -- -D warnings` | CI runs it with and without `--features ai-helper-stub`. |
| Installed Windows app | `tests/native-windows/` | `npm run test:windows-navigation`, `npm run test:windows-playtests` | Below: "Automated Windows native tests" and "Playtests". |
| Android emulator | `scripts/android-emulator-smoke.sh` | the emulator workflow | Below: "Automated Android emulator smoke test". |
| Frontend build | `src/` | `npm run build` | The translation check, `tsc -b` and the Vite build. |
| Supply chain | `package-lock.json`, `src-tauri/Cargo.lock`, `src-tauri/vendor/` | `python3 scripts/verify-native-vendor.py`, `python3 scripts/check-native-dependency-graph.py`, `python3 scripts/audit-native-dependencies.py` (needs `cargo-audit` 0.22.2) | Run them when a dependency or the vendored glib changes. |
| glib regression | `security-tests/glib-variant/` | `cargo test --manifest-path security-tests/glib-variant/Cargo.toml --release --locked` | The patched glib's own tests ([src-tauri/vendor/README.md](../src-tauri/vendor/README.md)). |
| Coverage | | `npm run test:coverage:frontend`, `python3 scripts/coverage-rust.py` | Opt-in; floors in [COVERAGE.md](../COVERAGE.md) and [COVERAGE-RUST.md](../COVERAGE-RUST.md). |

On a fresh Linux computer, `npx playwright install --with-deps chromium` also installs the browser's system
libraries. On a computer with little memory, `CARGO_BUILD_JOBS=1` before a `cargo` command trades speed for
predictable memory use; it does not change the app that is built.

## Which CI job runs what

All workflows are in `.github/workflows/`.

| Workflow and job | Runs on | What it runs |
| --- | --- | --- |
| `mycarlos.yml` "Locked dependencies and SBOMs" | Ubuntu | `npm audit` (high and critical), CycloneDX inventories, the native vendor and patch checks, `cargo audit` |
| `mycarlos.yml` "Web UI and browser tests" | Ubuntu | format check, `npm run check`, `npm test`, the dev-HMR, dev-data and Android script tests, `npm run test:e2e` |
| `mycarlos.yml` "Linux compatibility monitor (unsupported)" | Ubuntu | `cargo fmt`, both clippy runs, the glib regression tests, the Rust tests, a debug `.deb` |
| `mycarlos.yml` "Cloud AI feature (clippy and library tests)" | Ubuntu | clippy with `cloud-ai` and with `ai-helper-stub,cloud-ai`, and the library tests with `ai-helper-stub,cloud-ai` |
| `mycarlos.yml` "Rust coverage floor" | Ubuntu | `scripts/coverage-rust.py` against `scripts/coverage-rust-floor.json` |
| `mycarlos.yml` "Windows native build" | Windows | Rust tests, the NSIS installer, an installed-app smoke test and the Windows navigation tests; uploads the evaluation download |
| `mycarlos.yml` "macOS native build" | macOS | the WebKit test, Rust tests, a debug `.app` |
| `mycarlos.yml` "Android debug build" | Ubuntu | `tauri android init`, `npm run android:secure`, a debug APK |
| `mycarlos.yml` "iOS simulator debug build" | macOS | `tauri ios init`, an unsigned simulator build |
| `mycarlos-android-emulator.yml` | Ubuntu | the Android emulator smoke test (pull requests and by hand) |
| `android-notification-test.yml` | Ubuntu | the evaluation push test APK |
| `windows-model-identity.yml` | Windows | by hand only: the AI model's identity on two FAKE documents |

`mycarlos.yml` runs on every pull request, on each push to `main` (which keeps the download links fresh), by hand,
and every Monday on a schedule.

## Evaluation harnesses and test data

Developer tools and data that no CI job runs, each with its own guide:

- [The AI summary's offline regression evaluation](../scripts/summary-evaluation/README.md), its
  [real-model harness](../scripts/summary-evaluation/harness/HARNESS.md), and the
  [first real-PDF run's results and steps](../scripts/summary-evaluation/real-pdf/results/README.md).
- [The local vision-model harness](../scripts/image-evaluation/README.md) (#611); it needs `IMAGE_EVAL_ROOT`.
- [The Rust tests' data files](../src-tauri/testdata/README.md), the
  [FAKE password-protected PDFs](../src-tauri/tests/fixtures/locked-pdf/README.md), the
  [manual extraction fixtures](../src-tauri/tests/fixtures/extraction-acceptance/README.md) and the
  [loopback test certificates](../src-tauri/tests/fixtures/portal-test-pki/README.md) (FAKE) used by the
  `portal_client` network tests; the debug builds' test root is [`test-pki/`](../test-pki/README.md).

## Automated Windows native tests

The Windows CI job runs `npm run test:windows-navigation` against the executable installed
from its freshly built NSIS package. It attaches Playwright to the real WebView2 window;
there is no frontend server or mocked native bridge. The test checks startup, real Rust IPC,
bundled-page reload, blocked outside/development-server navigation, and clicked links/popups
(including a popup to a bundled page). A local request detector checks that no canary URL arrives.
A changed document, transient external navigation, or extra webview also fails the test.

The job uploads `mycarlos-windows-navigation-evidence`, with the Playwright report, trace and
window screenshots. Capture starts only after Rust confirms there is no existing vault;
with dialog tests enabled, subsequent capture contains only the synthetic test vault.
The test has no automatic retries and a failed test prevents publishing that run's Windows installer.

The first attached Windows run exposed an outbound-request gap: WebView2 sent the test
server a GET before cancelling navigation. The bundled page stayed intact, but the zero-request
assertion failed. [Microsoft documents this behavior](https://learn.microsoft.com/en-us/microsoft-edge/webview2/reference/win32/icorewebview2navigationstartingeventargs#get_cancel).
Windows now installs a native document-request interceptor before allowing app navigation.
Disallowed document requests receive a local empty 403 response; Tauri IPC remains untouched.
The zero-request assertion is retained to verify this fix on the installed build. If the required
WebView2 request-filter API is unavailable, the app fails startup instead of running unprotected.

For a local run, use a disposable Windows account with no myCarlos vault. Install dependencies
with `npm ci` in a non-elevated shell, set `MYCARLOS_WINDOWS_APP` to the absolute path of the installed executable,
and run `npm run test:windows-navigation`. A fresh temporary WebView profile is used and the
spawned app/process tree is stopped afterward. The profile does not relocate the native vault;
the navigation-only test refuses an existing vault and does not create one. Remote debugging
is enabled only for testing. On the disposable elevated CI runner, the workflow temporarily
sets executable-specific HKLM WebView2 policies for the debugging port and fresh profile,
then removes only the values it added in a `finally` block. It refuses to overwrite existing
values. WebView2 150+ ignores the equivalent environment overrides for elevated processes
([Microsoft explanation](https://github.com/MicrosoftEdge/WebView2Feedback/issues/5645)).
Local runs should use a non-elevated shell and do not modify registry policy.
No Playwright browser download is needed on Windows:
the test uses the installed WebView2 runtime. This suite deliberately fails on other platforms.

CI also sets `MYCARLOS_WINDOWS_DIALOG_TESTS=1` to test the three destructive confirmations.
This opt-in creates a synthetic vault in the disposable account. For each dialog, it sends
Enter and Space without focusing a button first, presses Escape, closes the native window,
and invokes Cancel and Keep. Every cancellation must preserve the encrypted vault files.
It also explicitly activates each destructive button and verifies the resulting vault state.
Restore uses the real Save/Open dialogs and a backup created by the app; a profile added
after the backup proves which contents remain. Successful completion erases the synthetic
vault. On failure, synthetic data may remain in the disposable account for diagnosis.
Use a fresh disposable account for the next local run; the initial vault check refuses
the retained vault.
The app lets one set-aside begin every five minutes, and holds that place for a minute after a
declined one (#722), in memory. So the test runs each set-aside, declined or not, in a fresh
launch of the installed app (stopped, started again, re-attached); the key and restore dialogs
share one launch. `native-dialog-relaunches.json` and the step list time each relaunch.
The evidence artifact includes `native-dialogs-<phase>.json` (one per part, such as
`native-dialogs-decline-0.json` and `native-dialogs-main.json`), with button labels and initial
focus, and a trace for each launch (`trace-launch-<n>.zip`, the last one `trace.zip`).
The native driver checks the app PID, foreground dialog, and native focus before sending
operating-system keystrokes. Explicit Windows button actions use Tab to reach the verified
button and Space to activate it; initial Enter/Space checks leave focus untouched. Playwright invokes real Rust commands but cannot itself press these native buttons.

For a local Windows dialog run, set `$env:MYCARLOS_WINDOWS_DIALOG_TESTS = '1'` before
`npm run test:windows-navigation`. Keep the desktop available to the test and do not use its mouse or keyboard.

Linux can run the same scenarios against an extracted evaluation package with a matching
WebKitWebDriver. Install `python3-gi`, `gir1.2-atspi-2.0`, `at-spi2-core`, `xdotool`, `openbox`,
`xvfb`, and `dbus-x11`. Run in a private virtual display/session, with absolute app/driver
paths and a new evidence directory:

```sh
xvfb-run -a dbus-run-session -- sh -c '
  openbox > /tmp/mycarlos-test-openbox.log 2>&1 &
  exec /usr/bin/python3 scripts/native-dialogs/linux.py "$@"
' sh /path/to/mycarlos-tauri-poc /path/to/WebKitWebDriver /path/to/new-evidence
```

The Linux driver creates isolated XDG directories and records AT-SPI focus/button evidence.
If initial Enter or Space leaves a Linux dialog open, it records that behavior and dismisses
with Escape; no destructive operation may occur. These checks cover the tested Windows
and Linux desktop configurations. macOS/mobile behavior, screen-reader announcements,
and the documented upstream URL-parsing limitations still need their own checks.

The macOS CI job also runs `native_dialog_macos` on the OS main thread, inside
AppKit's actual application run loop. The Cargo-launched harness uses the pinned
objc2 example's unbundled-app activation call; this is not production app policy.
Per-case diagnostics record running/active state, real key-window identity,
parent/sheet key eligibility, first responder and default-button-cell identity.
These observations do not replace any keyboard-property or actual-event gate.
The production sheet observes only its own parent's close notification, ends
only its own attached sheet, and clamps a late response to cancellation once
that parent starts closing; completion is delivered at most once.

The harness presents
an owned test window and the production AppKit sheet in all seven languages, posts
native Return and Escape events, and deliberately activates the second button.
It checks the exact response for each role and also refuses unknown responses,
cancellation and closing the parent. All 24 cases are attempted, including actual
key events after a keyboard-property mismatch; any metadata or behavior failure
still fails the report. Each appearance, key-window, and completion wait has its
own five-second deadline, allowing about fifteen seconds per case or 360 seconds
of waits across 24 cases, plus framework calls and cleanup.

A timeout fails before cleanup; cleanup cannot
satisfy an expected response. The job uploads `test-results/native-dialog-macos.json`,
and a missing report fails the upload step. Linux and Windows print an unsupported
message for this harness and provide no AppKit evidence. These in-process events
supplement physical keyboard, Tauri window integration and mobile device checks;
the report and its CI outcome must be reviewed before claiming platform coverage.

New camera filenames use the computer's date and time formats; their prefix
follows the UI language when they are created. Changing the UI language leaves
those date/time parts unchanged, and never renames existing records. This is an
intentional change from the earlier UI-locale date selection (English used
en-GB). Camera browser checks fix the computer locale (en-US and en-GB), timezone
(UTC), and clock, then compare the complete stored filename exactly. Human
status text uses Fluent isolation; the stored filename contains no formatter
controls.

## Playtests: every user path gets a journey

**The owner's rules (27 Nov), quoted:**

- "Make a PR with playtests for all the gaps and then all future PRs should add playtests to their
  own gaps where useful"
- "If you find things are broken [put] them in the same playtest PR" (a typo in the original, corrected
  in brackets). A playtest that exposes a bug is fixed in that PR, as its own commit next to the test
  that shows it, not in a separate fix PR.

**What that means for a PR:** one that changes something a patient does adds or extends a playtest
journey for that path, where a journey is useful. A journey is either a browser journey
(`tests/*.spec.ts`, the fake vault: fast, runs on every PR) or, for what the fake cannot see (real
files, real Windows dialogs, the real Rust, a real second vault), a native-windows journey
(`tests/native-windows/`). Say in the PR which one you added. **Exceptions**, each with a stated
reason in the PR: a documentation-only change, or a pure refactor with no change a patient can see.

**Reviewers:** ask "where's the playtest?" before any LGTM, and accept the stated exception or ask
for the journey.

**A convention of this repository (not one of the owner's rules):** a journey that cannot run yet, because
the feature it needs is not merged, is written and marked `test.fixme` with the PR it waits for, so
the gap stays visible.

**The native-windows journeys** (`tests/native-windows/playtests.spec.ts`) attach to the INSTALLED
app and use these helpers, in `tests/native-windows/`: `appSession.ts` (`openInstalledApp`: start the
app, attach, `session.call(command, args)`, `session.withDialog(command, args, title, action, value)`
for a command that opens a real Windows dialog), `vault.ts` (`createFakeVault`, `createPerson`,
`importSample`, `relock`, `eraseFakeVault`, `snapshot`), and `safety.ts`.

**Safety (read before you run them):** the app has no data-home override, so these journeys make
and erase a vault in the Windows account's own myCarlos folder. They refuse to start unless the
account is disposable: a GitHub-HOSTED runner (`GITHUB_ACTIONS=true` and
`RUNNER_ENVIRONMENT=github-hosted`; a self-hosted runner is not accepted), or
`MYCARLOS_PLAYTEST_DISPOSABLE_ACCOUNT=1` on a throw-away account that holds no real vault. Never set
that on an account with a real vault. They also refuse an unset or relative `LOCALAPPDATA`, refuse
a relative `MYCARLOS_WINDOWS_WEBVIEW_PROFILE`, and refuse when a vault already exists. At the end
they erase a vault only after proving it is their own (it opens with the FAKE passphrase and holds
the FAKE first person), and only if they created it; cleanup deletes only directories the run made
with `mkdtemp`. `tests/native-windows/safety.spec.ts` tests the guard and the proof and runs anywhere.

**Run them** (Windows, an installed build, an empty disposable account):

```powershell
$env:MYCARLOS_PLAYTEST_DISPOSABLE_ACCOUNT = '1'
$env:MYCARLOS_WINDOWS_PLAYTESTS = '1'
$env:MYCARLOS_WINDOWS_APP = 'C:\path\to\mycarlos-tauri-poc.exe'
npm run test:windows-playtests
```

Add `MYCARLOS_WINDOWS_FAKE_MEDIA=1` for the fake camera and microphone check. The samples are the
FAKE files in `dev-data/` (change with `MYCARLOS_PLAYTEST_SAMPLES`). The CI Windows job runs only the
navigation spec until its workflow line is added (the diff is in the playtests PR).

## Automated Android emulator smoke test

The workflow `mycarlos-android-emulator.yml` builds the Android debug app for an x86_64
emulator, starts an Android 34 emulator on a hosted Linux runner and runs
`scripts/android-emulator-smoke.sh`. It runs by hand (Actions > myCarlos Android emulator smoke
test > Run workflow) and on pull requests that change the workflow, that script or the Android
security script. For changes confined to the picker or preflight JavaScript, run the emulator
workflow manually. Local runs require a disposable account and emulator, explicitly selected
with `MYCARLOS_DISPOSABLE_ANDROID_EMULATOR=1`. The launcher refuses a preinstalled myCarlos
package, including retained package data.

What it checks:

- The built APK is `ca.carlos.mycarlos`, has a launchable activity and names a launcher icon
  (read with `aapt2`) that is really inside the APK.
- The app installs on the emulator, opens, comes to the front and is still running ten seconds
  later, with nothing in the crash log and no fatal exception or "not responding" in the log.
- The picker journey requires a fresh emulator and the installed debug APK. It creates a
  synthetic vault with a one-minute lock, waits 65 seconds in the Android picker, imports a
  FAKE PDF from Downloads, and compares the saved copy's SHA-256 with the fixture. Back from the
  picker, and answering the camera's permission question, must leave the vault open (where the
  emulator asks no such question, the run says so). It then presses Home with the picker open and
  returns through the launcher: the vault must be locked and nothing added. Last, it uses the
  recent-apps key with the picker open and records what that leaves, without asserting it. If the
  launcher restores DocumentsUI, the artifact records the outstanding Home check as pending.
- A screenshot of the first screen, the log and the check output are kept as the
  `myCarlos-Android-Emulator-Smoke` artifact for 14 days.

What it does not check yet:

- The status-bar inset, the keyboard and how the icon looks. The screenshot lets a person look
  at them; nothing asserts them.
- Opening the exported file in a separate Android PDF viewer and using a slow cloud provider
  for a large transfer, including cancellation. These need separate device evidence.
- A phone (arm64). The emulator is x86_64.

A red run is a real failure: nothing is retried. Emulator boot is the likeliest cause of a
false alarm; read the log in the artifact before changing the app.

## The loopback portal for trust checks (FAKE data)

`scripts/android-portal-fixture.py` is a small HTTPS "portal" for checking how the app trusts one,
on a computer or from an Android emulator (`adb reverse`). It answers every POST with a fixed
refusal, never a real portal answer, so a run proves the handshake and the HTTP exchange only:

| Mode | What the app should do |
| --- | --- |
| `trusted` (certificate for `127.0.0.1` and `localhost` under the test root of `src-tauri/tests/fixtures/portal-test-pki`) | A build that trusts the test root (a debug Android build, #478) reads `403 link_code_invalid` as "The portal did not accept that code." A build that does not trust it says "The portal request could not be completed." and the fixture logs no request. |
| `other` (certificate for `other.test` only) | Refused even by a build that trusts the root (wrong name): "could not be completed", no request logged. |
| `redirect` | A `302` is not followed: one request logged, never the target. |
| `--plain-port` | A clear-text listener that only logs a connection: a `http://` address is refused before any connection (the log stays empty). |

The log (`--log`, JSON lines) holds the method, path and body length, never a body or header. Run it
by hand with `python3 scripts/android-portal-fixture.py --mode trusted --port 8443 --log out.jsonl`;
its own tests are `npm run test:android-portal-fixture`. It uses throwaway test keys that are never
added to a trust store. The emulator test that drives the app against it is a proposed workflow
change (not applied; a workflow patch held for the repository owner,
`android-portal-trust-emulator-README-20261126.md`).

## Linking a phone to a test portal on your computer

For developers and testers: link a **real phone** to a **FAKE test portal that runs on your own computer**,
over your home or office network. A **debug** Android build bundles one extra certificate authority, the FAKE test
root, and lists it in its network security configuration under `debug-overrides` (see ["Linking a clinic on
Android"](../TESTING.md#linking-a-clinic-on-android-portal-connection-piece-3) in TESTING.md); the root's key is in [`test-pki/`](../test-pki/README.md), so you can make a certificate for your
computer's address. **FAKE data only:** a release build has no such root, and nothing real may sit behind a
certificate from it.

> The portal connection uses the app's network security configuration (#621, merged 1 December; the platform
> verifier's Android half is built from reviewed source in `src-tauri/vendor/`, and its system trust manager is the
> platform's default one), which is what lets a debug build trust the FAKE root through `debug-overrides` and a release
> build trust the system's authorities only. #640 (merged the same day) made the trust check load the system key store;
> without it the connection failed with a TLS `handshake_failure`. **Use an APK built from `main` after 1 December**
> (the "myCarlos evaluation" run's artifact, or your own build); an older APK does not trust the FAKE root, and step 7
> then ends with "The portal request could not be completed". The emulator check
> (`scripts/android-portal-trust-check.mjs`) is meant to show the trust behaviour on a device but **is not run by any
> workflow yet**, so a phone test of this section is what confirms it end to end.

You need: the phone and the computer on the **same Wi-Fi or LAN** (some routers isolate wireless devices from each
other; guest networks usually do), a debug Android build, and a test portal that serves HTTPS.

1. **Get a debug APK that contains the test root.** Either download it, or build it.
   - *Download.* Run the workflow **myCarlos evaluation** (it runs on every push to `main`; **Actions → myCarlos
     evaluation → a green run → Artifacts**) and take **`myCarlos-Android-Evaluation`** (kept 30 days): inside it
     `myCarlos-Evaluation-Android.apk`, a debug APK for phones (arm64) and emulators (x86_64). The same root is in
     **`myCarlos-Android-Push-Test`** from the workflow **Android notification test** (14 days; a separate test
     package with its own push set-up, not the normal app). On the phone, allow installing from the source you
     used (the browser or the Files app) and open the APK.
   - *Build.* `npm ci`, `npm run tauri android init -- --ci`, `npm run android:secure` (this puts the test root in
     the debug source set), then `npm run tauri android build -- --debug --apk --target aarch64 --ci`.
2. **Find your computer's LAN address** (Windows PowerShell): `Get-NetIPConfiguration | Where-Object IPv4DefaultGateway | ForEach-Object { $_.IPv4Address.IPAddress }`.
   On macOS or Linux, `ipconfig getifaddr en0` or `hostname -I`. Use that address below (`192.168.1.20` is an example).
3. **Make the portal's certificate** from the FAKE root:

   ```bash
   test-pki/issue-portal-test-cert.sh --out ~/portal-test-tls 192.168.1.20
   ```

   It writes `server.key`, `server.pem`, `chain.pem` (what the portal sends) and `ca.pem` (the root). The address
   you type is the one the phone will use, so it goes into the certificate; if it changes (DHCP), issue a new one.
4. **Run a FAKE test portal over HTTPS on the LAN.** Start carlos-portal as in its README ("Five-minute standalone
   demo": development mode, SQLite, FAKE data), and in addition:

   ```bash
   export PATIENT_PORTAL_MYCARLOS_DELIVERY_ENABLED=true
   export PATIENT_PORTAL_MYCARLOS_MAILBOX_ENABLED=true
   export PATIENT_PORTAL_MYCARLOS_APPROVAL_ENABLED=true
   export PATIENT_PORTAL_PUBLIC_BASE_URL=https://192.168.1.20:8493
   python -m uvicorn carlos_patient_portal.main:create_app --factory --host 0.0.0.0 --port 8493 \
     --ssl-keyfile ~/portal-test-tls/server.key --ssl-certfile ~/portal-test-tls/chain.pem
   ```

   **All three `MYCARLOS_*_ENABLED` switches are needed for the intended end of step 7.** They are off by default.
   With only the delivery switch on, **the link itself succeeds** (the portal answers 200) and the app then asks for
   device approval, whose routes **do not exist** on a portal with approval off, so that request answers **404**.
   The portal refuses to start with approval on unless delivery **and** the mailbox are on too ("myCarlos approval
   requires delivery and mailbox to be enabled"), and with approval on it needs a valid `PATIENT_PORTAL_PUBLIC_BASE_URL`
   (the https address above). A switch is read at start-up: restart the portal after changing one.
   `PATIENT_PORTAL_MYCARLOS_APPROVAL_CONTRACT_V2_ENABLED` is **not** needed: turn it on only if the clinic's CARLOS
   uses contract v2 (an app signs v2 when the portal lists it, and an older CARLOS cannot approve a v2 request).

   **With only these switches the approval request is accepted (201) and stays pending: "waiting for clinic
   approval" is the expected end of step 7.** Finishing the approval needs the clinic's CARLOS. For testing without
   one, the portal's internal API has to be set up as well: `PATIENT_PORTAL_INTERNAL_API_TOKEN`,
   `PATIENT_PORTAL_INTERNAL_STAFF_ASSERTION_PUBLIC_KEY` (the staff public key itself) and
   `PATIENT_PORTAL_INTERNAL_JOB_ASSERTION_PUBLIC_KEYRING` (a JSON keyring, `{"<job>":{"<key id>":"<public key>"}}`,
   with a different key id for each job).

   Linking also needs the clinic's signing key to be **published** (otherwise the portal answers `409
   clinic_keys_missing`) and a **link code** (made on the portal's "Link myCarlos" page after signing in, or by a
   helper). A standalone portal has no CARLOS to publish the key; the portal's own tests show the rows
   (`tests/test_mycarlos_link_route.py`: `publish_active_clinic_key`, `new_code`). A code lives **10 minutes** and
   works **once**.
5. **Open the port to the phone.**
   - *Computer running the portal directly (Windows, macOS, Linux):* allow the port in the firewall. Windows, in an
     **administrator** PowerShell, for a **Private** network only:
     `New-NetFirewallRule -DisplayName "myCarlos FAKE test portal 8493" -Direction Inbound -Protocol TCP -LocalPort 8493 -Action Allow -Profile Private`
   - *Portal inside a Dev Container or WSL 2 on Windows:* the phone cannot reach the container's own address. Forward
     the port to Windows and let Windows answer on the LAN: in VS Code, set `"remote.localPortHost": "allInterfaces"`
     and forward port 8493 (**Ports** tab), then add the firewall rule above. Or leave VS Code on its default and use a
     port proxy from a *different* port to the forwarded one (start the portal with `PATIENT_PORTAL_PUBLIC_BASE_URL`
     using the proxy's port, for example 18493):
     `netsh interface portproxy add v4tov4 listenaddress=0.0.0.0 listenport=18493 connectaddress=127.0.0.1 connectport=8493`
     plus a firewall rule for 18493. Take them away afterwards:
     `netsh interface portproxy delete v4tov4 listenaddress=0.0.0.0 listenport=18493` and `Remove-NetFirewallRule -DisplayName "myCarlos FAKE test portal 8493"`.
6. **Check the road before you check the app.** On the computer: `Test-NetConnection 192.168.1.20 -Port 8493`. On the
   phone's browser open `https://192.168.1.20:8493/health`: a certificate warning means the road works (the browser
   does not trust the test root, which is right; do **not** install the root on the phone for this).
7. **Link.** Open the debug app → **Security** → **Connected clinics**, enter `https://192.168.1.20:8493` and the link
   code, choose **Connect and request approval**. Linked, with the approval pending (there is no CARLOS to approve),
   is the intended end. Do not install the root on the phone: a debug build already trusts it.
8. **Scan the QR code instead of typing (#639; a phone or tablet, a build that has the scanner).** The portal's
   **Link myCarlos** page shows a QR code, labelled "Scan in myCarlos", beside the code (it is drawn only when the
   portal knows its public address: `PATIENT_PORTAL_PUBLIC_BASE_URL=https://192.168.1.20:8493`, as in step 4). In the app
   choose **Scan the QR code** (Security → Connected clinics), allow the camera when the phone asks, and point it at
   the QR on the computer's screen. The **address and the link code fill in**; **nothing is sent yet**. Choose a device
   name and **Connect and request approval**, as in step 7. Check each of these:
   - the camera opens only after the tap, never when the page opens;
   - **refuse the camera permission** (or turn it off for the app in the phone's settings): the app says the camera is
     off, and the address and code can still be typed, and Connect works;
   - **scan something that is not the portal's QR** (a web page's QR, a shop's barcode): one plain sentence, "That is
     not a myCarlos link code", and no field changes;
   - the code lives 10 minutes and works once, so a second scan of a used code fills the fields and the portal then
     answers `link_code_invalid`, as when typed.
   There is no scan button on a Windows, macOS or Linux computer: type the address and code there.

If it fails: the sentence **"The portal request could not be completed. Check your connection and device clock, then
try again."** means the phone did not trust the certificate or could not connect. Check, in order: the phone and the
computer share a network; step 6; the address in the certificate equals the address you typed (`openssl x509 -in
~/portal-test-tls/server.pem -noout -ext subjectAltName`); the certificate is not expired (90 days); the phone's date
is right; and the app is a **debug** build with the root (a release build can never link to this portal) made from
a commit that contains #621 (an older APK does not trust the root).
`clinic_keys_missing` or `link_code_invalid` come from the portal itself, so the road and the trust are fine.
**A 404 after the link succeeded** (the portal's log shows the link answered 200, then a request for a device-approval
route answered 404) means the portal runs with `PATIENT_PORTAL_MYCARLOS_APPROVAL_ENABLED` off, its default: set the
three switches in step 4 and restart the portal.

**iPhone or iPad.** There is no debug-only root on iOS. If the iOS build you installed offers **Connected clinics**,
iOS uses its system trust, so the test root has to be installed on that phone and fully trusted: send yourself
`ca.pem` as a file (name it `fake-test-root.crt`), open it, **Settings → General → VPN & Device Management →
Downloaded Profile → Install**, then **Settings → General → About → Certificate Trust Settings** and switch on full
trust for **FAKE myCarlos loopback test root**. Do this **only on a device used for nothing else**, and remove the
profile when you finish. The root's key is public, so anyone can make a certificate under it; the root is limited to
`localhost`, `.local` and `.test` names and to loopback, private (10/8, 172.16/12, 192.168/16) and link-local
addresses, which keeps it from vouching for a public site (a client that enforces name constraints, as iOS does, refuses
anything else), and it expires after 5 years. (Whether the current iOS builds link a portal is not covered by this section.)

**Windows, macOS or Linux app.** The computer builds trust the operating system's certificate store, not the debug
root. Install `ca.pem` **only on a computer or virtual machine used for nothing else** (Windows: `certutil -user -addstore Root ca.pem`; macOS: `security
add-trusted-cert -r trustRoot -k ~/Library/Keychains/login.keychain-db ca.pem`; Linux: your distribution's
`update-ca-certificates` for a system store, or the app's own store) and **remove it afterwards**; a root in the store
makes every build, release included, trust a certificate from this root for the names above. A virtual machine is safer
than your own account.

