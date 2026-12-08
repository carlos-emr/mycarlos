# myCarlos Tauri evaluation

> **Synthetic-data development only — do not use real patient files.** The native app now includes
> an encrypted durable-vault vertical slice, but it has not passed the security, privacy, signing,
> physical-device, or release gates required for PHI. It can link to a clinic's patient portal to
> receive documents (test portals only) and never connects to CARLOS EMR itself.

**[Download the Windows evaluation build](https://github.com/carlos-emr/mycarlos/actions/workflows/mycarlos.yml?query=branch%3Amain+event%3Apush)**
— open the newest run with a successful **Windows native build** job and select
**myCarlos-Windows-x64-Evaluation** under Artifacts
(GitHub sign-in required). Extract the ZIP, run `myCarlos-Evaluation-Windows-x64-setup.exe`,
and launch **myCarlos Evaluation** from Start. The download includes sample PDFs.
See [Windows installation and signing](WINDOWS.md) for details.

**[Testing guide](TESTING.md)** — install on macOS, Android, or the iOS Simulator from the same
runs, and what to try on every platform, including Windows.

This application began as the framework-selection proof of concept for the patient-held record proposed in
[`carlos-emr/carlos#3474`](https://github.com/carlos-emr/carlos/issues/3474). It uses one responsive
React/TypeScript web UI with a narrow Rust boundary and Tauri's native document picker. The branch
now also contains a synthetic-data local-vault MVP slice; it remains evaluation code rather than a
patient pilot or production application.

**Tauri v2 is the selected application shell for the next development phase.** This is a framework
decision, not production approval. [`ARCHITECTURE_DECISION.md`](ARCHITECTURE_DECISION.md) records the
decision and its limits. This is the dedicated myCarlos repository;
[docs/STATUS.md](docs/STATUS.md#where-this-repository-came-from-the-former-handoffmd) records the source revision and original review discussion.
The imported application remains a synthetic-data evaluation. myCarlos is free software
under the GNU Affero General Public License, version 3 or (at your option) any later version
(`AGPL-3.0-or-later`); see [LICENSE](LICENSE) and [LICENSE_NOTES.md](LICENSE_NOTES.md).

[`THREAT_MODEL.md`](THREAT_MODEL.md) defines the assets, trust boundaries, credible threats,
required controls, and the Secure Vault v0.1 acceptance gate. [`VAULT_FORMAT.md`](VAULT_FORMAT.md)
records the implemented local format and the decisions and release-gate work that remain.
[`docs/STATUS.md`](docs/STATUS.md) separates the implemented synthetic-data milestone from the open
security, device, integration, and release gates. [`PRODUCT_DECISIONS.md`](PRODUCT_DECISIONS.md)
records the approved patient-pilot behavior; most of that larger scope is not implemented here.
[`MASVS_MAPPING.md`](MASVS_MAPPING.md) provides a non-compliance working map of every MASVS v2.1.0
control, and [`SECURITY_OPERATIONS.md`](SECURITY_OPERATIONS.md) fixes the evaluation's no-egress,
incident, supported-version and future release boundaries. [`PRIVACY_REVIEW.md`](PRIVACY_REVIEW.md)
is a plain-language draft for a privacy officer starting a privacy impact assessment.

Use [the framework evaluation checklist](TESTING.md#the-framework-evaluation-checklist) to reproduce the evaluation evidence and record remaining
platform findings. The UI
follows the filing-cabinet visual direction proposed in
[`carlos-emr/carlos#3479`](https://github.com/carlos-emr/carlos/pull/3479), while retaining an
always-visible evaluation warning so screenshots and test sessions cannot be mistaken for evidence
of production readiness.

## Initial platform scope

The planned initial supported platforms are **Windows, macOS, Android, and iOS**. Today every one
of them is **buildable but unverified**: CI compiles and packages the app for all four, but a
successful build is not evidence that the app works there. Linux is deferred pending review of the
`glib` backport below, device validation, and release approval; its CI job is retained only as a
compatibility monitor, and its debug package is unsupported evaluation evidence that must not be
distributed to patients.

| Platform | Built and packaged in CI | Vault tests run in CI | Run by a person on this revision |
| --- | --- | --- | --- |
| Windows | Yes (installer) | Yes | No |
| macOS | Yes (`.app`) | Yes | No |
| Android | Yes (debug APK) | No | No ([#4](https://github.com/carlos-emr/mycarlos/issues/4)) |
| iOS | Yes (unsigned simulator `.app`) | No | No ([#5](https://github.com/carlos-emr/mycarlos/issues/5)) |
| Linux (unsupported) | Yes (debug `.deb`) | Yes | No |

"Vault tests" are the Rust storage, encryption, and crash-recovery tests; they do not launch the
app's window. The Windows job also installs the package silently and checks that the installed
executable is marked as a GUI program, so no console window will open. It then launches that
installed app and uses Playwright attached to WebView2 to check bundled-page navigation, native
IPC, and refusal of external navigation and popup requests. This is an automated smoke test;
it does not establish device, screen-reader, or full vault-workflow readiness.
Nothing on Android or iOS has been launched: import and export there depend on the
system file pickers, whose behaviour has been reasoned from platform documentation but not
observed. Physical-device, lifecycle, and backup/restore checks are tracked in
[`docs/STATUS.md`](docs/STATUS.md) and issues #4 to #13.

## What it demonstrates

- One responsive, mock-aligned filing-cabinet screen, rendered in a browser and packaged for
  desktop, Android, and iOS webviews (the mobile packages are unverified; see the table above).
- A durable native filing cabinet aligned with the discussion mocks in [CARLOS PR #3479](https://github.com/carlos-emr/carlos/pull/3479): patient-profile
  switching, nested folder navigation, search of a folder and its subfolders, list/grid views,
  sorting, bulk moves, and drag-and-drop document/folder moves, folder and imported-document
  renaming, plus plain-language document details and save-copy actions. Renames update encrypted
  metadata and export suggestions; they preserve document contents and folder locations.
- A browser evaluation demo with record-kind filters, Recent, Starred, Trash, Restore, and
  session-only sample folders. Those concepts remain deliberately separate from durable storage
  until their data model and retention rules are implemented.
- A synthetic document preview and connected Recent → Starred → Trash → Restore workflow. Actions
  update all affected library sections in memory until refresh, close, or reset.
- Browser-only Security & backup and Health data concept screens, alongside a native Security
  screen for the implemented vault lock, passphrase, recovery key, encrypted backup, profile, and
  reset operations.
- Typed vault commands crossing from TypeScript to Rust; the browser preview uses no native picker APIs.
- Native multi-file import and explicit export dialogs owned by Rust; filesystem paths and file
  bytes are never accepted from or returned to React.
- PDF-filtered imports are limited to 100 files per batch to bound simultaneously open handles and
  one transaction's duration. Individual file size is not capped: encryption remains
  constant-memory by streaming 1 MiB chunks, whose plaintext buffers are zeroized on success and
  error paths.
- A passphrase-unlocked, XChaCha20-Poly1305 encrypted local vault (with a patient-held recovery
  key and a portable encrypted backup) with an Argon2id key wrapper,
  encrypted metadata, chunked files, per-object keys, atomic manifest generations, and keyed
  duplicate detection.
- Multiple patient profiles, nested folders, transactional bulk folder assignments, manual/background/
  persisted 1–15-minute inactivity locking with a 5-minute default, immediate background
  concealment, passphrase change (the current passphrase is required; the master key itself is not
  changed), and typed plus trusted-native-confirmation whole-vault
  reset. A manual lock requests cancellation immediately, and streaming operations stop at their
  next I/O boundary before the native key state is cleared. An automatic or background lock during
  an import or export hides content at once and locks when the transfer finishes, however long it
  takes while it makes progress (or while a chosen file is still opening). A native idle deadline also drops the keys shortly after the
  renderer's (the lock delay plus 15 seconds after the last activity it heard of) if the webview
  stops responding.
- Nothing is deleted (#71): a document is hidden, which marks it in both manifest slots and keeps
  its encrypted file and key, and it can be restored from **Hidden**. Direct file removal is
  disallowed crate-wide by clippy; the one removal helper names what it may remove (stages,
  uncommitted ciphertext, export staging, superseded files). Starting again, or restoring a backup
  over a vault, sets the vault aside, whole and encrypted, in a `set-aside` folder beside it; the
  app never deletes one. On Android and iPhone a vault set aside can only be removed by clearing
  the app's data or uninstalling it, which removes every vault (an accepted limit), so starting
  again is offered only on the unlock screen ("Forgot your passphrase?"), not in Security.
- An encrypted history records each unlock, each passphrase change, each profile added, each
  folder made, renamed or moved, each vault set aside, and what happens to each document (added,
  renamed, moved, hidden, restored, saved outside the vault), hash-chained so that a changed or
  missing entry shows. Security shows it read-only; it stays on the device, with no export (#71).
- Abrupt-termination tests exercise recovery after chunk writes, staging, object rename, redundant
  manifest commits, and each hiding boundary. Corruption tests cover bit flips, truncation,
  ciphertext swapping, exact chunk boundaries, structured semantic manifest mutations,
  authenticated-generation recovery selection, a preserved malformed-object corpus, one-slot
  recovery, and two-slot fail-closed behavior.
- A generated 101 MiB input checks bounded 1 MiB read requests without allocating the whole source;
  recursive canary and Unix mode tests inspect application-controlled storage while locked.
- A collapsible evaluation panel and reset control that removes session-only metadata.
- Frontend unit tests, browser viewport tests, automated WCAG 2.0–2.2 A/AA scans (also at 200%
  text size and at the reader's 200% default text, with checks for sideways scrolling and cut-off
  controls, #84), hostile-metadata/network regressions, Rust
  tests, and unsigned debug builds in CI.
- CI generates reproducible CycloneDX inventories for both locked dependency graphs and rejects
  known high/critical production npm findings. These are inventories, not signed release
  provenance.

It deliberately does **not** implement an in-app document viewer, accounts, synchronization,
Android cloud backup, CARLOS integration, verified provenance, HealthKit/Health Connect, release
signing, or app-store packaging. There is no way to delete a document; hidden documents stay in
the vault and its backups. Apple OS backup may carry the encrypted app-data vault, but restore still requires the
patient passphrase or recovery key. A successful build and test run is not evidence that the app is ready to hold
PHI.

## Responsive UI evidence

The Playwright smoke test captures the same route at desktop and Pixel 7 viewports:

| Desktop | Phone |
| --- | --- |
| ![Desktop library screen](screenshots/library-desktop.png) | <img src="screenshots/library-phone.png" alt="Phone library screen" width="280"> |

## Browser and desktop development

Prerequisites follow the [Tauri v2 setup guide](https://v2.tauri.app/start/prerequisites/): Node
22.14 or newer, the pinned Rust 1.98.0 toolchain, and the operating system's Tauri webview/build
packages.

```bash
npm ci
npm run dev             # browser preview
npm run tauri dev       # desktop application
```

The browser preview intentionally remains the non-persistent synthetic demo. Durable-vault screens
and commands are available only inside the native Tauri runtime.

## Fake manual-test data

Generate the deterministic development pack before starting the native app:

```bash
npm run dev:data
npm run tauri dev
```

This creates five valid PDFs, two test-pattern pictures with FAKE GPS and details in their
metadata (`FAKE_Picture_with_location.jpg`, `FAKE_Picture_with_details.png`), a 2 second FAKE clip
(`FAKE_demo_clip.mp4`) and `FAKE_MANIFEST.json` in `dev-data/` (`scripts/fake-media.mjs` writes the
pictures and the clip). Every filename, patient
profile, folder, provider, and document title starts with `FAKE`. Choose a unique throwaway
passphrase when creating the test vault; no credential is stored in the fixtures. The manifest
maps each PDF to a profile and folder. Import
`FAKE_Avery_Patient_Bloodwork.pdf` first, then its `_DUPLICATE` copy into the same profile to verify
duplicate detection. The two files are byte-for-byte identical. The generated files contain no
patient information and must not be edited to include any.

## Android and iOS

Install the platform prerequisites described by Tauri, then initialize and run the generated shell:

```bash
npm run tauri android init
# Required after init; Android builds fail closed if these settings are absent.
npm run android:secure
npm run tauri android dev
# Or create an installed evaluation build:
npm run tauri android build -- --debug --apk --target aarch64 x86_64 --ci

# macOS/Xcode only
npm run tauri ios init
npm run tauri ios dev
# Or create an installed simulator build:
npm run tauri ios build -- --debug --target aarch64-sim --no-sign --ci
```

The generated `src-tauri/gen/android` and `src-tauri/gen/apple` directories are build products of
the pinned Tauri CLI rather than reviewed application source, so CI regenerates them on clean
runners. A checked-in configuration script applies the Android backup policy and `build.rs` enforces
it for every Android compilation. Android debug builds run on Linux; the unsigned iOS simulator
build runs on macOS. The iOS minimum is 14.5 (`bundle.iOS.minimumSystemVersion` in
`tauri.conf.json`): Safari's engine records MP4 video from that version (#359). Use the `dev` commands for live UI updates and automatic Rust
rebuild/relaunch; use `build` for standalone evaluation packages. Picker behaviour is
Android-specific (the system picker hides the page) and cannot be exercised in the browser tests,
so run `npm run tauri android dev` against an Android Studio emulator (Device Manager → create a
device with a Google APIs image, then `emulator -avd <name>`; `adb devices` must list it before
the dev command) and import and export a PDF whenever the picker or locking code changes. For a
physical device,
follow [Tauri's mobile development setup](https://v2.tauri.app/develop/): the device must
reach the development computer, and Vite uses `TAURI_DEV_HOST` selected by the CLI.
Development WebSockets use port 1421; only the development CSP permits those connections.


## Known evaluation findings

- The Linux dependency graph uses a pinned local `glib` 0.18.5 snapshot with the exact two-line
  upstream backport for [RUSTSEC-2024-0429](https://rustsec.org/advisories/RUSTSEC-2024-0429.html).
  CI verifies source provenance and exercises all affected iterator methods under optimization.
  Audit still reports the original upstream warning rather than hiding the package's identity.
  Linux remains an unsupported evaluation pending review and device validation.
- Upstream Tauri's mobile development proxy is restored for live reload, including its
  reqwest/hyper/hyper-util dependencies. Socket's original package warning has not been
  classified as a false positive. The glib backport is the only local dependency patch;
  see [source provenance and retirement criteria](src-tauri/vendor/README.md).
- Hosted CI produced a 48 MB Linux debug `.deb`, a 322 MB Android debug APK (arm64 and x86_64),
  and a 101 MB unsigned iOS simulator `.app`. These unoptimized artifacts show the app can be built
  for each platform; they are not evidence that it runs there, and not release size estimates.

## Checks

See [CONTRIBUTING.md](CONTRIBUTING.md) for component responsibilities and formatting, and
[DEPENDENCY_REVIEW.md](DEPENDENCY_REVIEW.md) for the dependency findings and remediation status.

```bash
npm run format:check
npm run check
npx playwright install chromium
npm test
npm run build
npm run test:e2e

python3 scripts/verify-native-vendor.py
python3 scripts/check-native-dependency-graph.py
python3 scripts/audit-native-dependencies.py  # requires cargo-audit 0.22.2
cargo test --manifest-path security-tests/glib-variant/Cargo.toml --release --locked
cargo fmt --manifest-path src-tauri/Cargo.toml -- --check
CARGO_BUILD_JOBS=1 cargo clippy --manifest-path src-tauri/Cargo.toml --all-targets -- -D warnings
CARGO_BUILD_JOBS=1 cargo test --manifest-path src-tauri/Cargo.toml -- --test-threads=1
```

`npm test` runs the component tests in headless Chromium using the same Playwright installation
as `npm run test:e2e`. On a fresh Linux host, use `npx playwright install --with-deps chromium`
to install browser system libraries as well.

The single Cargo build job and test thread are the low-memory defaults for a shared development
container. They trade speed for predictable memory use and do not affect the produced application.

## Native boundary

The durable UI sends passphrases, opaque record/profile/folder IDs, and sanitized names through
typed commands. Native pickers and Rust-owned file handles keep paths and file contents out of the
renderer. The filesystem plugin is not granted to the main webview; it is used only from Rust.
Errors are converted to fixed patient-safe messages and are not logged to the browser console.
Filesystem destinations are written with an atomic replacement. A content-provider destination
cannot offer that guarantee: if the provider fails after opening/truncating its document, the app
reports that a partial readable copy may remain and tells the patient to delete it before retrying.
