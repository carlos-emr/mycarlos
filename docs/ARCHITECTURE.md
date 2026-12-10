# myCarlos architecture map

- **Covers:** where each part of the app lives, and which document explains it.
- **For:** a new contributor or agent.
- **Source of truth:** `src/`, `src-tauri/src/lib.rs` and the native projects; where this page and the source differ, the source wins.
- **Last verified** against `main` at `929765984d0`, 8 December 2026: every statement on this page.

A map for a new contributor: where each part of the app lives and which document explains it in depth. Paths are
relative to the repository root. Each Rust file starts with a `//!` comment that says what it owns; read that
first.

## The shape of the app

myCarlos is one [Tauri v2](https://v2.tauri.app/) application (the decision: [ARCHITECTURE_DECISION.md](../ARCHITECTURE_DECISION.md)):

- a **React and TypeScript** interface (`src/`), built by Vite, shared by every platform;
- a **Rust** core (`src-tauri/src/`) that owns the vault, cryptography, files, the network and the AI helper;
- small **native projects** for what a webview cannot do on Android and iOS (`src-tauri/android-*`,
  `src-tauri/ios*`).

The interface never sees a file path, file bytes, a key or a network response. It calls typed Tauri commands with
opaque IDs and gets back redacted summaries; see [the native boundary](#the-native-boundary-what-the-interface-may-and-may-not-see).

| Piece | Version, and where it is pinned |
| --- | --- |
| Node | 22.14.0 (`.node-version`; `package.json` `engines` asks for 22.14.0 or newer) |
| Rust | 1.98.0 (`rust-toolchain.toml`) |
| Tauri | 2 (`src-tauri/Cargo.toml`; the CLI and API versions are in `package.json`) |
| React, Vite, TypeScript, Vitest, Playwright | `package.json` |
| App identifier, product name, version | `src-tauri/tauri.conf.json` (`ca.carlos.mycarlos`, "myCarlos Evaluation", 0.1.0) |

## Frontend (`src/`)

| Path | What it is |
| --- | --- |
| `src/main.tsx` | Entry point; mounts `VaultApp`. |
| `src/VaultApp.tsx` | Chooses the runtime (native vault or browser demo) and owns the vault session, locking and refresh. |
| `src/App.tsx` | The non-persistent browser demo (`npm run dev`). |
| `src/vault.ts` | The typed bridge to the Rust commands. Tests swap in a substitute bridge. `src/vaultBridgeContract.test.ts`, `src/vaultBridgeCommands.test.ts` and `src/commandArgumentContract.test.ts` keep it in step with Rust. |
| `src/native/` | Every screen and dialog of the native app (library, security, settings, reader, camera, video, AI helper screens, linking). |
| `src/ai/` | The AI helper's interface logic: model choice, speed estimates, kept answers, quote locating. |
| `src/deidentify/` | Removing names and identifiers from a document's text before it is shown to an AI (#72). |
| `src/i18n/` | Translations: Fluent files under `src/i18n/locales/fluent/`; `npm run i18n:check` verifies them. Reviewed translation tables are kept in `docs/translations/` (for example [the model catalogue's](translations/model-catalog-276a.md)). |
| `src/test/` | Shared test helpers. |

Which component owns what in the library screens is listed in [CONTRIBUTING.md](../CONTRIBUTING.md#frontend-responsibilities).

## Rust core (`src-tauri/src/`)

`lib.rs` declares every module and registers the commands (`tauri::generate_handler!`). The main groups:

| Group | Files | In depth |
| --- | --- | --- |
| The vault | `vault.rs` (the store, its transactions and most commands' work), `vault/`, `history.rs`, `unlock_plan.rs`, `throttle.rs`, `idle.rs`, `data_home.rs` | [VAULT_FORMAT.md](../VAULT_FORMAT.md), [MIGRATIONS.md](../MIGRATIONS.md), [THREAT_MODEL.md](../THREAT_MODEL.md) |
| More than one vault on a device (#357) | `vault_registry.rs`, `vault_source.rs`, `vault_slots.rs` | the `//!` comments of those files |
| Clinic link and documents from a clinic | `portal_client.rs`, `portal_link.rs`, `portal_approval.rs`, `portal_pickup.rs`, `portal_delivery.rs`, `reading_aid.rs`, `clinic_key_proofs.rs`, `signed_pdf.rs` | [PORTAL_LINK.md](PORTAL_LINK.md) |
| "A document is waiting" notices | `document_collection.rs`, `document_collection_pickup.rs`, `waiting_check.rs`, `worker_check.rs`, `tray_poller.rs`, `tray_notices.rs`, `notice_key.rs`, `notice_store_*.rs`, `document_notifications.rs`, `document_notification_*.rs`, `document_push.rs`, `android_notices.rs`, `android_push*.rs`, `ios_push*.rs`, `desktop_background.rs` | [PORTAL_LINK.md](PORTAL_LINK.md#6-notices) |
| Reading and importing files | `pdf_view.rs`, `pdf_unlock.rs`, `signed_pdf_helper.rs`, `page_boxes.rs`, `android_pdf.rs`, `ios_pdf.rs`, `received.rs`, `photo.rs`, `photo_png.rs`, `video_import.rs`, `mp4_stream.rs`, `video_scheme.rs` | [SECURITY_OPERATIONS.md](../SECURITY_OPERATIONS.md#the-pdf-helpers-sandbox) |
| The AI helper (#72) | `local_model.rs`, `local_runner.rs`, `model_helper.rs`, `model_runtime.rs`, `model_download.rs`, `model_limits.rs`, `model_acl.rs`, `speed_check.rs`, `safety.rs`, `summary_contract.rs`, `summary_progress.rs`, `text_recheck.rs`, `quote_locate.rs`, `quote_provenance.rs`, `glossary.rs`, `addressee.rs`, `obligation.rs` | [AI_HELPER_NOTICE.md](../AI_HELPER_NOTICE.md), THREAT_MODEL "AI helper", [scripts/summary-evaluation/](../scripts/summary-evaluation/README.md) |
| Platform glue | `windows_navigation.rs`, `native_confirmation_macos.rs`, `camera_permission.rs`, `audio_output.rs`, `backup_exclusion.rs`, `disk_space.rs`, `process_flags.rs`, `route_picker.rs`, `ui_text.rs` | the `//!` comments |

Two **helper processes** are the same executable started again with a flag: `--mycarlos-pdf-helper` (opening a
password-protected PDF and checking a signed one, in a confined process) and `--mycarlos-model-helper` (the AI
model). The `ai-helper-stub` Cargo feature, for tests only, lets the model helper answer canned FAKE text; CI fails a
build of the app that accepts it. The `android-push` and `cloud-ai` features are described in `src-tauri/Cargo.toml`.

Rust tests live beside the code (`#[cfg(test)]` modules) and in `src-tauri/tests/`. Some read the documents:
`vault_format_numbers.rs` and a test in `vault.rs` check `VAULT_FORMAT.md`'s "Format N" headings and history
examples, so change those only with the code.

## Native projects

| Folder | Platform | What it does |
| --- | --- | --- |
| `src-tauri/android-pdf/` | Android | The PDF reader (#358): the document goes from the vault to a sealed reader. |
| `src-tauri/ios-pdf/` | iOS | The PDF reader (#105): a native WebKit PDF view, at most 10 MiB (`ios_pdf::MAX_BYTES`). |
| `src-tauri/android-scanner/` | Android | Scanning the portal's link QR code. |
| `src-tauri/android-trust/` | Android | The platform certificate check for the portal, and the "a document is waiting" check without Firebase ([NOTICES-DESIGN.md](../src-tauri/android-trust/NOTICES-DESIGN.md)). |
| `src-tauri/android-push/` | Android | Evaluation-only push test app and contract ([CONTRACT.md](../src-tauri/android-push/CONTRACT.md), [OWNER-INTEGRATION.md](../src-tauri/android-push/OWNER-INTEGRATION.md)). |
| `src-tauri/ios-push/` | iOS | The Apple push service plugin ([IOS_PUSH.md](../IOS_PUSH.md)). |
| `src-tauri/ios-audio-route/` | iOS | Choosing where the microphone test plays. |
| `src-tauri/ios/` | iOS | The privacy manifest. |
| `src-tauri/windows/` | Windows | Installer hooks. |

`src-tauri/gen/android` and `src-tauri/gen/apple` are made by `tauri android init` and `tauri ios init`; they are not
committed. `npm run android:secure` applies the checked-in Android settings after `init`.

## Where data lives

The vault is in the machine-local application-data folder that Tauri gives the app (`data_home.rs`), under
`vault-home/`; see [VAULT_FORMAT.md](../VAULT_FORMAT.md) for the files and [VAULT_FORMAT.md](../VAULT_FORMAT.md#settings-kept-outside-the-vault)
for the few settings kept outside it. A debug build can be pointed at an empty test folder with
`MYCARLOS_TEST_DATA_DIR` (the Windows playtests do); a release build ignores it.

## Outside this repository

- **The patient portal** (`carlos-emr/carlos-portal`) runs at the clinic. myCarlos links to it and collects
  documents from it. Its link lifecycle specification is that repository's `docs/architecture/mycarlos-link-lifecycle-v1.md`.
- **CARLOS EMR** (`carlos-emr/carlos`) is where staff send a document to a patient; it reaches myCarlos only
  through the portal. myCarlos never connects to CARLOS itself.

## Tests and CI

See [TESTING-DEV.md](TESTING-DEV.md) for every test layer, its command and the CI job that runs it.


## The native boundary: what the interface may and may not see

The durable UI sends passphrases, opaque record/profile/folder IDs, and sanitized names through
typed commands. Native pickers and Rust-owned file handles keep paths and file contents out of the
renderer. The filesystem plugin is not granted to the main webview; it is used only from Rust.
Errors are converted to fixed patient-safe messages and are not logged to the browser console.
Filesystem destinations are written with an atomic replacement. A content-provider destination
cannot offer that guarantee: if the provider fails after opening/truncating its document, the app
reports that a partial readable copy may remain and tells the patient to delete it before retrying.
