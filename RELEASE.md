# Releasing myCarlos

- **Covers:** what a store release needs, and which document holds each piece.
- **For:** whoever prepares a release.
- **Source of truth:** the documents it links to; where this page and the source differ, the source wins.
- **Last verified** against `main` at `929765984d0`, 8 December 2026: every statement on this page.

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
| Open-source notices shipped in the app (`npm run notices:check`) | [NOTICES.md](NOTICES.md) |
| Licence and app-store terms | [LICENSE_NOTES.md](LICENSE_NOTES.md) |
| Supply chain: SBOMs, audits, pinned and patched dependencies | [SECURITY_OPERATIONS.md](SECURITY_OPERATIONS.md#release-supply-chain), [DEPENDENCY_REVIEW.md](DEPENDENCY_REVIEW.md) |
| Privacy: the impact-assessment pack and the draft privacy notice | [PRIVACY_REVIEW.md](PRIVACY_REVIEW.md), [PRIVACY_NOTICE_DRAFT.md](PRIVACY_NOTICE_DRAFT.md) |
| Security review scope | [THREAT_MODEL.md](THREAT_MODEL.md), [MASVS_MAPPING.md](MASVS_MAPPING.md) |

Workflow files under `.github/` that a release needs (signing, TestFlight) are proposed as patches in the documents
in this table and applied by the repository's owner.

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
