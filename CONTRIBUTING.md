# Working on myCarlos

- **Covers:** setting up a computer, building and running myCarlos on each platform, and what to check before a
  pull request.
- **For:** a new contributor. AI agents start at [AGENTS.md](AGENTS.md), which links back here.
- **Source of truth:** `package.json` (the scripts), `.node-version`, `rust-toolchain.toml`,
  `src-tauri/tauri.conf.json` and `.github/workflows/mycarlos.yml`; where this page and they differ, they win.
- **Last verified** against `main` at `929765984d0`, 8 December 2026: every command in "Your first day" was run
  from a fresh clone (see the step notes).

Every test command and the CI job that runs it are listed once, in
[docs/TESTING-DEV.md](docs/TESTING-DEV.md#test-layers). This page gives the order to run them in.

## Your first day

From a fresh clone to a running desktop app and green fast tests. The commands below were run, in this order, on a
fresh clone of `main` on Linux (8 December 2026), and the times are from that run, on one processor core, except two: `npx playwright
install chromium` (the browser was already installed) and `npm run tauri dev` (no display; the build command under
it was run instead).

1. **Install the tools.**
   - Node **22.14.0** (`.node-version`; `package.json` asks for 22.14.0 or newer). An older Node 22 can make
     `npm ci` skip a native package that the build tool needs.
   - Rust through [rustup](https://rustup.rs/). `rust-toolchain.toml` selects **1.98.0** with `clippy` and
     `rustfmt` when you first run `cargo` in the repository.
   - The operating system's Tauri packages: [Tauri's prerequisites](https://v2.tauri.app/start/prerequisites/).
     On Debian or Ubuntu, CI installs `libwebkit2gtk-4.1-dev libayatana-appindicator3-dev librsvg2-dev patchelf
     libclang-dev` (`.github/workflows/mycarlos.yml`, job `desktop`).
   - A C and C++ compiler and CMake: the AI helper's llama.cpp is compiled from source by the
     `llama-cpp-sys-2` crate.
2. **Clone and install** (about 15 seconds after the clone):
   ```bash
   git clone https://github.com/carlos-emr/mycarlos.git
   cd mycarlos
   npm ci
   ```
3. **Type, translation and format checks** (about 2 minutes):
   ```bash
   npm run check
   npm run format:check
   ```
4. **The frontend build** (about 1 minute): `npm run build`.
5. **The component tests**: `npx playwright install chromium` once (on a fresh Linux computer
   `npx playwright install --with-deps chromium`, which also installs the browser's system libraries), then
   `npm test` (180 test files, about 12 minutes on one worker, `npm test -- --maxWorkers=1`; more workers are faster
   where there is memory).
6. **Sample data and the desktop app**:
   ```bash
   npm run dev:data        # FAKE PDFs, pictures and a clip in dev-data/
   npm run tauri dev       # the desktop app; the first build compiles every crate and llama.cpp
   ```
   Without a display, `npm run tauri build -- --debug --no-bundle` compiles the same app without starting it.
7. **Read** the documents in the order of [README.md](README.md#start-here-reading-order-for-a-new-contributor).

The Rust tests are slower than all of the above; run them before your first push (see "Before you push").

## Before you push

Run what CI will run, in the order that fails fastest. Each command is described in
[docs/TESTING-DEV.md](docs/TESTING-DEV.md#test-layers), and which CI job runs it in
[docs/TESTING-DEV.md](docs/TESTING-DEV.md#which-ci-job-runs-what).

1. The frontend:
   ```bash
   npm run format:check && npm run check && npm test && npm run test:e2e
   ```
2. The Rust core:
   ```bash
   cargo fmt --manifest-path src-tauri/Cargo.toml -- --check
   cargo clippy --manifest-path src-tauri/Cargo.toml --all-targets --locked -- -D warnings
   cargo clippy --manifest-path src-tauri/Cargo.toml --all-targets --locked --features ai-helper-stub -- -D warnings
   cargo test --manifest-path src-tauri/Cargo.toml --locked --features ai-helper-stub -- --test-threads=1
   ```
   A change to code behind the `cloud-ai` feature also needs the "Cloud AI feature" job's three runs, listed in
   [AGENTS.md](AGENTS.md#before-you-push) and [docs/TESTING-DEV.md](docs/TESTING-DEV.md#which-ci-job-runs-what).
3. A change to dependencies or to `src-tauri/vendor/`: the supply-chain checks in
   [docs/TESTING-DEV.md](docs/TESTING-DEV.md#test-layers).

Type-check with `npm run check` (it runs `tsc -b`); `tsc --noEmit` alone misses errors in the project references.
Some Rust tests read documents and source files (for example `VAULT_FORMAT.md`'s "Format N" headings and history
examples, and the source-scan tests in `src-tauri/src/`), so a change to those must go with the code.

## Running the app on each platform

### Browser preview and desktop app

The tools are in "Your first day", step 1.

```bash
npm run dev             # browser preview
npm run tauri dev       # desktop application
```

The browser preview intentionally remains the non-persistent synthetic demo. Durable-vault screens
and commands are available only inside the native Tauri runtime.

### FAKE manual-test data

Generate the deterministic development pack with `npm run dev:data` before starting the native app.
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

### Android and iOS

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

Mobile live reload uses upstream Tauri: run `npm run tauri android dev` after Android
initialization and `npm run android:secure`, or `npm run tauri ios dev` on macOS after
iOS initialization. UI edits hot-update; Rust edits rebuild/relaunch the native app.
The broader WebSocket host allowance is confined to `devCsp`; packaged builds keep the production CSP.
`npm run test:dev-hmr` verifies a real hot update under that development policy using a
non-localhost address. CI also compiles both mobile development paths and builds the
bundled Android/iOS packages.

Installing a CI build on a phone or the iOS Simulator, and building for a real iPhone, are in
[TESTING.md](TESTING.md#install).

## Frontend responsibilities

- `src/VaultApp.tsx` selects the runtime and owns the native vault session,
  background/inactivity locking, operation status, and snapshot refresh.
- `src/native/VaultAuth.tsx` owns setup and unlock forms.
- `src/native/VaultLibrary.tsx` coordinates library navigation and persistence
  actions through the injected `VaultBridge`.
- `src/native/LibrarySidebar.tsx` displays the folder tree;
  `src/native/LibraryItems.tsx` displays list and grid entries. Neither performs
  vault operations.
- `src/native/SecuritySettings.tsx`, `src/native/RecordDetails.tsx`, and
  `src/native/RenameDialog.tsx` own their forms/dialogs and accept only the
  action callbacks they need. Passphrase form state is discarded when leaving
  Security.
- `src/native/useVaultDragDrop.ts` handles browser drag state and validated
  transfer data.
  The library supplies the move operation; Rust still validates folder moves.
- `src/vault.ts` defines the typed native bridge and adapts it to Tauri IPC.
  Tests inject a substitute bridge through `VaultApp`.
- `src/App.tsx` is the nonpersistent browser demonstration. Shared icons live in
  `src/Icon.tsx`, independently of either app's state. Its platform bridge uses browser APIs only;
  the durable app keeps native dialogs and file handles in Rust.

Prefer one responsibility per component, narrow data/action props, and named
handlers for operations with side effects. Keep persistence behind the bridge
and use callbacks for presentation components. These are the useful SOLID
boundaries here; additional class hierarchies or generic service frameworks are
not required. Keep native path handling and cryptography in Rust.

Run `npm run format` to format frontend TypeScript, including tests. CI runs
`npm run format:check` so dense inline code does not accumulate again. Generated
bundles, dependency sources, and lockfiles are not formatting targets.

## Dependency alerts

Read [DEPENDENCY_REVIEW.md](DEPENDENCY_REVIEW.md) for dependency removal decisions
and the remaining Socket finding. Source readability and dependency security need separate review;
reformatting application code does not resolve an alert in an upstream package.

## Native dependency patches

Read [the native patch notes](src-tauri/vendor/README.md) before touching the pinned
glib source. Every difference from its published crate must be recorded
in a reviewed patch and pass the source reconstruction check. Preserve license
notices and original versions. Run the optimized glib regression suite and the
full native tests when changing these patches.

## Licence

Contributions are accepted under the project's licence, `AGPL-3.0-or-later`, together with its
additional permission for app stores ([LICENSE_APP_STORE_PERMISSION.md](LICENSE_APP_STORE_PERMISSION.md)).
By opening a pull request you agree that your contribution may be used and passed on under those same
terms, the permission included, and that you have the right to offer it on them. Do not contribute code
you cannot offer on those terms (code copied from a GPL-only project, for example). See
[LICENSE_NOTES.md](LICENSE_NOTES.md) for why the permission exists and who holds the copyright.
