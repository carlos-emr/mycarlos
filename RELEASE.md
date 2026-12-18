# Releasing myCarlos

- **Covers:** what a store release needs, and which document holds each piece.
- **For:** whoever prepares a release.
- **Source of truth:** the documents it links to; where this page and the source differ, the source wins.
- **Last verified** against `main` at `19e7839c1b`, 15 December 2026: every statement on this page.

No version of myCarlos has been released or approved for patient records. Every build today is an unsigned
**evaluation** build made by CI (see [TESTING.md](TESTING.md#download-a-build) for where to download one). This page
lists what a store release needs and where each piece is documented; the open gates are in
[docs/STATUS.md](docs/STATUS.md#open-work-as-of-8-december-2026) and the decisions still waiting in
[docs/DECISIONS.md](docs/DECISIONS.md#waiting-for-a-decision).

| Piece | Document |
| --- | --- |
| Android: target and minimum versions, 16 KB pages, the release bundle and version code, Google Play and the direct APK | [ANDROID_RELEASE.md](ANDROID_RELEASE.md) |
| iOS: privacy manifest, push entitlement, export compliance, backups, TestFlight | [IOS_RELEASE.md](IOS_RELEASE.md) |
| iPhone notices when the app is closed (Apple push service) | [IOS_PUSH.md](IOS_PUSH.md) |
| Windows: the evaluation download, and what signing will change | [WINDOWS.md](WINDOWS.md) |
| The release safety gate: what a store build must not carry (`npm run check:release-safety`) | [RELEASE_SAFETY.md](RELEASE_SAFETY.md) |
| Every check above in one command (`npm run release:check`) | [The release check](#the-release-check), below |
| Open-source notices shipped in the app (`npm run notices:check`) | [NOTICES.md](NOTICES.md) |
| Licence and app-store terms | [LICENSE_NOTES.md](LICENSE_NOTES.md) |
| Supply chain: SBOMs, audits, pinned and patched dependencies | [SECURITY_OPERATIONS.md](SECURITY_OPERATIONS.md#release-supply-chain), [DEPENDENCY_REVIEW.md](DEPENDENCY_REVIEW.md) |
| Privacy: the impact-assessment pack and the draft privacy notice | [PRIVACY_REVIEW.md](PRIVACY_REVIEW.md), [PRIVACY_NOTICE_DRAFT.md](PRIVACY_NOTICE_DRAFT.md) |
| Security review scope | [THREAT_MODEL.md](THREAT_MODEL.md), [MASVS_MAPPING.md](MASVS_MAPPING.md) |

Workflow files under `.github/` that a release needs (signing, TestFlight) are proposed as patches in the documents
in this table and applied by the repository's owner.

## The release check

(claude assist) `npm run release:check` runs every programmatic pre-release check in one command (#422), and keeps
going after a failure so the summary lists every check with PASS, FAIL or "not run" (with what it needs):

| Given | What it checks |
| --- | --- |
| nothing | the tests of every release checker; the Android SDK settings, the iOS privacy manifest and export key, the release safety gate's source checks, the iPhone's purpose strings, the Android permission list against our manifests, and that the iOS prompt strings are generated |
| `--sboms FRONTEND NATIVE` | also the third-party notices against the CycloneDX inventories ([NOTICES.md](NOTICES.md); needs `cargo metadata`) |
| `--android app.apk` or `app.aab` | also 16 KB pages, and the merged manifest's permissions and features against `src-tauri/android-permissions.json` |
| `--app X.app --build B` (`simulator`, `debug` or `release`) | also the iPhone app: privacy manifest at the bundle root, export key, push environment (not for the unsigned simulator build), the prompts and the notice strings in every language, and `CFBundleVersion` (`--build-number N` to require N) |
| `--release` | a store build: also the release safety gate on every artifact given (and `--ipa`, `--dist`); it fails unless the notices and at least one store artifact were checked |

New checks in #422:

- **Purpose strings** (`npm run check:purpose-strings`): the iPhone's camera and microphone prompts name, in
  every language, exactly the buttons that use them there ([IOS_RELEASE.md](IOS_RELEASE.md#camera-and-microphone-prompts-422)).
- **Store permissions** (`npm run check:store-permissions`): every permission and hardware feature the built app's
  merged manifest declares is on the reviewed list `src-tauri/android-permissions.json`, with what uses it and the
  draft answer for Play's forms, and nothing on the list is missing from the app
  ([ANDROID_RELEASE.md](ANDROID_RELEASE.md#permissions-and-the-store-forms)).
- **iPhone build number** (`npm run ios:build-number`): the rule and its check ([IOS_RELEASE.md](IOS_RELEASE.md#build-number-422)).

**In CI: not yet.** `.github/` is the owner's, so the steps are workflow patches held for the owner, made on
`main` at `19e7839c1b` (15 December 2026) and checked with `git apply --check` in this order (5 is a new file and
applies on its own):

1. `mycarlos-422-1-web-release-check-20261215.patch`: the web job runs `npm run release:check`.
2. `mycarlos-422-2-android-checks-20261215.patch`: an NDK of r28 or newer, the SDK settings of the generated
   project, and `release:check -- --android` on the built APK.
3. `mycarlos-422-3-supply-chain-notices-20261215.patch`: the supply-chain job runs `release:check -- --sboms` on
   the SBOMs it makes.
4. `mycarlos-422-4-ios-checks-20261215.patch`: the iOS job adds the localized strings, the privacy manifest and the
   push entitlements to the generated project, sets `CFBundleVersion`, and runs
   `release:check -- --app ... --build simulator` on the built app.
5. `mycarlos-422-5-ios-release-workflow-20261215.patch`: the TestFlight workflow ([IOS_RELEASE.md](IOS_RELEASE.md#testflight-workflow-draft-for-the-owner-a-patch-not-applied)).
6. `mycarlos-422-6-ios-xcode-26-and-launch-20261215.patch`: the iOS job selects Xcode 26 (Apple requires the
   iOS 26 SDK for uploads since 28 April 2026; the job built with Xcode 16.4) and starts the built app on a
   simulator, checking it is still running 20 seconds later.

They replace the patches of 24 November, which no longer apply to `mycarlos.yml`.

## Evaluation and release builds (#728)

One environment variable, `MYCARLOS_BUILD_TYPE`, says what a build is. Unset or empty, it is an **evaluation** build;
`release` makes a **release** build; any other value stops the build.

- **Evaluation build:** the default, and what CI makes. The unlock, set-up and library screens show the
  "Synthetic-data development build" banner, with "Do not use real patient information" on the unlock and set-up
  screens.
- **Release build:** no synthetic-data title and no "Do not use real patient information". The library keeps
  "Files and record details are encrypted and saved on this device" as a plain line.
- **Both:** the Open-source notices page says which build it is.

Both halves of the app read the variable:
- The web UI reads it in `vite.config.ts`.
- Rust reads it in `src-tauri/build.rs` and reports it in `runtime_info`.
- `npm run tauri build` runs both halves with the same environment. Set the variable for the whole command:
  `MYCARLOS_BUILD_TYPE=release npm run tauri build`.

They cannot come to read the variable differently:
- Both rules are tested against one table, `src-tauri/testdata/build-type-cases.json`.
- If a web build and a binary still disagree, the app shows the evaluation banner as soon as the binary has said which it is. Until then, or if it cannot say, the web build decides.

A release build comes only from an explicit release job, which needs a workflow change by the repository's owner.
