# Instructions for AI agents working on myCarlos

- **Covers:** the repository map, the exact commands, the rules a change must never break, what not to touch, and
  the checks to run before a push.
- **For:** AI coding agents; human contributors may find it a useful summary. [CLAUDE.md](CLAUDE.md) points here.
- **Source of truth:** `package.json`, `.node-version`, `rust-toolchain.toml`, `src-tauri/Cargo.toml`,
  `.github/workflows/mycarlos.yml` and the tests named below; where this page and they differ, they win.
- **Last verified** against `main` at `929765984d0`, 8 December 2026: every path, script, test name and generator
  on this page exists there.

myCarlos is a patient-held health record: a [Tauri v2](https://v2.tauri.app/) app for Windows, macOS, Android and
iOS that keeps a patient's documents in an encrypted vault on the device. It is an evaluation: **use FAKE data
only.** The words used here are defined in [docs/GLOSSARY.md](docs/GLOSSARY.md).

## Repository map

| Path | What it holds |
| --- | --- |
| `src/` | The React and TypeScript interface, shared by every platform. `src/vault.ts` is the typed bridge to Rust. |
| `src-tauri/src/` | The Rust core: vault, cryptography, files, network, AI helper. `lib.rs` registers every command. |
| `src-tauri/android-*`, `src-tauri/ios-*` | Native plugins for what a webview cannot do (PDF readers, QR scanner, certificate check, push). |
| `src-tauri/tests/` | Rust integration tests and their FAKE fixtures. |
| `tests/` | Playwright end-to-end tests of the browser preview; `tests/native-windows/` drives the installed Windows app. |
| `scripts/` | Build, release, checking and generator scripts, each with its own test; evaluation tools under `scripts/*-evaluation/`. |
| `security-tests/glib-variant/` | Regression tests for the patched glib in `src-tauri/vendor/`. |
| `docs/` and the root `*.md` files | The documentation; the reading order is in [README.md](README.md#start-here-reading-order-for-a-new-contributor). |

The full map, module by module: [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md).

## Commands

Use Node **22.14.0** exactly (`.node-version`); check that `node --version` prints `v22.14.0` before `npm ci`. An
older Node 22 can make `npm ci` skip a native package the build tool needs, and the component tests then fail at
start. Rust 1.98.0 is selected by `rust-toolchain.toml`.

```bash
npm ci                     # install (after every branch change or lock-file change)
npm run check              # translations and the type check, tsc -b
npm run format:check       # Prettier; npm run format fixes
npm test                   # component tests (Vitest in headless Chromium; npx playwright install chromium once)
npm run test:e2e           # browser end-to-end tests
npm run build              # the frontend build
npm run tauri dev          # the desktop app
```

```bash
cargo fmt --manifest-path src-tauri/Cargo.toml -- --check
cargo clippy --manifest-path src-tauri/Cargo.toml --all-targets --locked -- -D warnings
cargo clippy --manifest-path src-tauri/Cargo.toml --all-targets --locked --features ai-helper-stub -- -D warnings
cargo test --manifest-path src-tauri/Cargo.toml --locked --features ai-helper-stub -- --test-threads=1
```

Type-check with `npm run check`, never `tsc --noEmit` alone: it misses errors in the project references. Every other
test command, and the CI job that runs it, is in [docs/TESTING-DEV.md](docs/TESTING-DEV.md#test-layers).

## Before you push

1. `npm run format:check` and `npm run check`.
2. For any Rust change: the `cargo fmt` check and both `cargo clippy ... -D warnings` runs, exactly as in "Commands".
   For a change to code behind the `cloud-ai` feature (`#[cfg(feature = "cloud-ai")]`, for example
   `src-tauri/src/vault/cloud_keys.rs`), also what CI's "Cloud AI feature" job runs:
   ```bash
   cargo clippy --manifest-path src-tauri/Cargo.toml --all-targets --locked --features cloud-ai -- -D warnings
   cargo clippy --manifest-path src-tauri/Cargo.toml --all-targets --locked --features ai-helper-stub,cloud-ai -- -D warnings
   cargo test --manifest-path src-tauri/Cargo.toml --lib --locked --features ai-helper-stub,cloud-ai -- --test-threads=1
   ```
3. The tests of what you changed, **and the source-scan tests**. Several library tests read the Rust source itself
   (`include_str!`) and fail when a new command or file breaks a project-wide rule, so a narrow test filter misses
   them. Run the whole library suite, or at least:
   ```bash
   cargo test --manifest-path src-tauri/Cargo.toml --lib --locked --features ai-helper-stub -- --test-threads=1 vault_source every_ no_source_file
   ```
   Examples: `vault_source::tests::every_command_pins_the_store_before_anything_else`,
   `every_state_a_command_asks_for_is_managed_by_the_setup`, `every_file_dialog_is_opened_through_the_owned_helper`,
   `every_command_argument_denies_unknown_keys_and_is_camel_case_on_the_wire`,
   `no_source_file_resizes_moves_or_changes_the_state_of_the_main_window`.
4. For a change a patient would notice: the playtest rules in
   [docs/TESTING-DEV.md](docs/TESTING-DEV.md#playtests-every-user-path-gets-a-journey).
5. For a documentation change: every relative link and `#anchor` resolves, and the page's "Last verified" line names
   the commit you checked it against.

The human version of this list, with the order that fails fastest, is
[CONTRIBUTING.md](CONTRIBUTING.md#before-you-push).

## Rules a change must never break

- **FAKE data only.** No real patient document, name, health number or other identifier, anywhere: code, tests,
  fixtures, logs, screenshots, commit messages. Made-up names, files and records start with `FAKE`.
- **The interface never sees a file path, file bytes, a key or a network response.** It calls typed Tauri commands
  with opaque IDs and gets redacted summaries back. Native path handling and cryptography stay in Rust
  ([docs/ARCHITECTURE.md](docs/ARCHITECTURE.md#the-native-boundary-what-the-interface-may-and-may-not-see)).
- **Nothing in a vault is deleted** (#71). Documents, people, folders and AI answers are hidden and restorable; a
  whole vault is set aside, never erased ([docs/GLOSSARY.md](docs/GLOSSARY.md)).
- **No document content in logs**, on any platform ([TESTING.md](TESTING.md#nothing-about-a-document-in-the-device-log-by-hand-release-build)).
- **The vault format changes only with a new format number**, a migration and its `VAULT_FORMAT.md` section
  ([MIGRATIONS.md](MIGRATIONS.md)). Numbers are taken when a pull request merges; `src-tauri/tests/vault_format_numbers.rs`
  checks the code against the document's "Format N" headings, and a test in `src-tauri/src/vault.rs` checks the
  document's history examples. Do not edit those headings or examples without the code.
- **Release safety.** A store build must not carry `ai-helper-stub`, `cloud-ai`, devtools, development hooks or
  addresses, debug flags or cleartext traffic, and keeps the application id `ca.carlos.mycarlos`.
  The Android release build (`scripts/build-android-release.sh`) enforces this by running
  `scripts/check-release-safety.mjs`; no pull-request job runs it ([RELEASE_SAFETY.md](RELEASE_SAFETY.md)). Do not
  turn a default feature on in `src-tauri/Cargo.toml` to make something work.
- **Cloud AI stays off** in every release build until the privacy, regulatory and clinical-safety review (#25).
- **A new Tauri command** is registered in `tauri::generate_handler!` in `lib.rs`. A command that takes the vault
  store pins it first, and a request struct denies unknown keys and is camel case on the wire; the source-scan tests
  in "Before you push" check both. The page calls it through a method of `src/vault.ts`: `src/commandArgumentContract.test.ts`
  checks every call's command name and keys against the Rust side, and `src/vaultBridgeCommands.test.ts` needs a
  row for every bridge method.
- **Security and privacy text is kept with the code.** A change to what is stored, sent or shown updates
  [THREAT_MODEL.md](THREAT_MODEL.md), [PRIVACY_REVIEW.md](PRIVACY_REVIEW.md) or the format document in the same
  pull request.

## What an agent must not touch

- **`.github/`** belongs to the repository owner. Do not commit to it; describe a workflow change as a patch in the
  pull request description for the owner to apply.
- **Generated files.** Edit the source and run the generator. Only the first two are checked on every pull request
  (`npm run check` runs `npm run i18n:check`, which includes `npm run ios-push:strings:check`); run the others'
  checks yourself:

  | Generated file | Generator | Its check | In CI |
  | --- | --- | --- | --- |
  | `src/i18n/locales/fluent/keys.ts`, `src-tauri/src/ui_text_ids.rs` | `npm run i18n:generate` (from the Fluent files) | `npm run i18n:check` | yes |
  | `src-tauri/ios-push/Resources/*.lproj` | `npm run ios-push:strings` | `npm run ios-push:strings:check` | yes |
  | `src/native/notices/third-party-notices.json` | `npm run notices:generate` | `npm run test:notices`; `npm run notices:check` needs the SBOMs first ([NOTICES.md](NOTICES.md)) | no |
  | `src/deidentify/unicodeCleaningTable.ts`, `src-tauri/src/unicode_cleaning_table.rs` | `python3 scripts/generate-unicode-cleaning.py` | the same with `--check` | no (CI's tests check only that the two tables agree) |
  | `src-tauri/gen/` | the Tauri CLI; not committed | | |

- **Lock files** change only through `npm` or `cargo`, with the dependency recorded in
  [DEPENDENCY_REVIEW.md](DEPENDENCY_REVIEW.md).
- **`src-tauri/vendor/`** changes only as a reviewed patch ([src-tauri/vendor/README.md](src-tauri/vendor/README.md)).
- **No machine details or personal names** in the repository, commit messages or pull requests: no local paths,
  host names, internal folder or branch names, or people's names. Use roles: "the owner", "a reviewer".
- **"(claude assist)" markers** in documents stay where they are.

## Where the documents live

Start at [README.md](README.md), which gives the reading order. The ones an agent needs most:
[docs/ARCHITECTURE.md](docs/ARCHITECTURE.md) (code map), [docs/TESTING-DEV.md](docs/TESTING-DEV.md) (every test
and CI job), [docs/STATUS.md](docs/STATUS.md) (what is built, open work and pull requests),
[docs/DECISIONS.md](docs/DECISIONS.md) (decisions made and waiting), [VAULT_FORMAT.md](VAULT_FORMAT.md),
[docs/PORTAL_LINK.md](docs/PORTAL_LINK.md) and [THREAT_MODEL.md](THREAT_MODEL.md).

## Lists that a test or generator keeps in step

| List | Kept in step by |
| --- | --- |
| The page's command calls and their keys, against the Rust commands | `src/commandArgumentContract.test.ts` |
| Bridge methods in `src/vault.ts`, each with a test row | `src/vaultBridgeCommands.test.ts`, `src/vaultBridgeContract.test.ts` |
| Translation keys, and the iPhone notice strings | `npm run i18n:check` (in CI, through `npm run check`) |
| Third-party notices, against the lock files | `npm run test:notices` (**not in CI**: run it after any lock-file change) |
| Vault format numbers, and the history examples in `VAULT_FORMAT.md` | `src-tauri/tests/vault_format_numbers.rs`, and a test in `src-tauri/src/vault.rs` |
| What a store build may carry | `scripts/check-release-safety.mjs` (`npm run check:release-safety`), run by the Android release build only; not in CI |
| Android permissions and features, against the built app's merged manifest | `src-tauri/android-permissions.json` with `npm run check:store-permissions` |
| The iPhone's camera and microphone prompts, against the buttons that use them | `npm run check:purpose-strings` |
| Every pre-release check in one command | `npm run release:check` ([RELEASE.md](RELEASE.md#the-release-check)); **not in CI** until the owner applies the workflow patches |
| Rust and frontend coverage floors | `scripts/coverage-rust-floor.json` with `python3 scripts/coverage-rust.py`; [COVERAGE.md](COVERAGE.md) |

Lists in the documents that no test checks (the CI job table, the decisions log, the open work) say when they were
last verified; check them against the source before relying on them.
