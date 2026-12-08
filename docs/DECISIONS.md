# myCarlos decisions log

- **Covers:** every dated product, security and release decision, and the decisions still waiting.
- **For:** anyone asking why, or what is still to decide.
- **Source of truth:** the documents each line names; where this page and the source differ, the source wins.
- **Last verified** against `main` at `929765984d0`, 8 December 2026: every statement on this page.

Product, security and release decisions, newest first, one line each, with the document that records the reasoning.
"The owner" is the project's owner, who makes product, release and legal decisions (see
[GLOSSARY.md](GLOSSARY.md)). A design decision that only one piece of code needs is recorded where that code is
documented, not here. Add a line here when a decision changes what the app does or what may ship.

## Decided

| Date | Decision | Recorded in |
| --- | --- | --- |
| 2026-12-01 | Android notices without Firebase: a periodic WorkManager check; the lock screen shows the generic sentence; a marked place where push can be added later | [NOTICES-DESIGN.md](../src-tauri/android-trust/NOTICES-DESIGN.md) |
| 2026-12-01 | QR scanning: the official plugin on iPhone only; on Android a bundled first-party scanner (CameraX and ZXing), so no Play services | [DEPENDENCY_REVIEW.md](../DEPENDENCY_REVIEW.md) |
| 2026-11-30 | AI summary: one exception to "every point needs a source" (an English sentence saying what the document does not say) | [PRIVACY_REVIEW.md](../PRIVACY_REVIEW.md) |
| 2026-11-27 | Every pull request adds playtests for the gaps it touches | [TESTING-DEV.md](TESTING-DEV.md#playtests-every-user-path-gets-a-journey) |
| 2026-11-24 | Android ships on Google Play and as a direct APK, both signed through Play App Signing | [ANDROID_RELEASE.md](../ANDROID_RELEASE.md) |
| 2026-11-24 | The publisher holds the Apple push key for the pilot | [IOS_PUSH.md](../IOS_PUSH.md) |
| 2026-11-24 | Rust coverage floor 80 and 80, not raised unless the owner asks | [COVERAGE-RUST.md](../COVERAGE-RUST.md) |
| 2026-11-20 | Screenshots and the recent-apps picture are allowed everywhere, including the Android reader (the patient's choice) | [THREAT_MODEL.md](../THREAT_MODEL.md) |
| 2026-11-20 | The Argon2id speed test is shown in development builds only | [ARGON2_BENCHMARK.md](../ARGON2_BENCHMARK.md) |
| 2026-11-05 | Notice keys and portal addresses are kept outside the vault, sealed with a key in the OS credential store, so notices work while locked | [PRIVACY_REVIEW.md](../PRIVACY_REVIEW.md), [VAULT_FORMAT.md](../VAULT_FORMAT.md) |
| 2026-11-05 | AI answers are kept in the vault and hidden, never deleted | [VAULT_FORMAT.md](../VAULT_FORMAT.md) |
| 2026-11-04 | The identifier remover is the app's own; Presidio is not shipped to patients | [PRIVACY_REVIEW.md](../PRIVACY_REVIEW.md) |
| 2026-10-29 | AI helper: no cloud provider at first; summary and "explain a term" first | [THREAT_MODEL.md](../THREAT_MODEL.md) (D-10) |
| 2026-10-29 | A refused delivery stays on the device; the portal is not told | [VAULT_FORMAT.md](../VAULT_FORMAT.md) |
| 2026-10-28 | Clinic keys are trusted as the portal gives them at linking (accepted risk), so myCarlos works with other EMRs' portals | [THREAT_MODEL.md](../THREAT_MODEL.md#accepted-residual-risk-clinic-keys-trusted-at-linking-28-october-2026) |
| 2026-10-19 | The history is tamper-evident and stays on the device, with no export | [VAULT_FORMAT.md](../VAULT_FORMAT.md), [PRIVACY_REVIEW.md](../PRIVACY_REVIEW.md) |
| 2026-10-19 | Starting again is offered only on the unlock screen; on phones a set-aside vault goes only with every vault (accepted limit) | [THREAT_MODEL.md](../THREAT_MODEL.md), [VAULT_FORMAT.md](../VAULT_FORMAT.md) |
| 2026-10-16 | Nothing is deleted: documents are hidden and restorable (#71) | [VAULT_FORMAT.md](../VAULT_FORMAT.md), [THREAT_MODEL.md](../THREAT_MODEL.md) |
| 2026-09-10 | Patient-pilot product direction: identity, recovery, backup, deletion, viewing, synchronization, sharing, privacy, updates | [PRODUCT_DECISIONS.md](../PRODUCT_DECISIONS.md) |
| 2026-09-08 | Tauri v2 is the application shell | [ARCHITECTURE_DECISION.md](../ARCHITECTURE_DECISION.md), and [Framework evaluation outcome](#framework-evaluation-outcome-from-the-former-evaluationmd) |

## Waiting for a decision

- **Licence and app-store distribution terms** (#24), with the store review in [LICENSE_NOTES.md](../LICENSE_NOTES.md).
- **iOS release**: what the portal sees beyond the declared data type, export compliance, and the TestFlight
  secrets: [IOS_RELEASE.md](../IOS_RELEASE.md), "Decisions for the owner", with counsel where marked.
- **Android minimum version** (kept at API 24 until the owner raises it): [ANDROID_RELEASE.md](../ANDROID_RELEASE.md).
- **Cloud AI** (`cloud-ai` feature, #72 and #624): off in every release build until the privacy, regulatory and
  clinical-safety review (#25) signs off.
- **Privacy notice**: the bracketed items in [PRIVACY_NOTICE_DRAFT.md](../PRIVACY_NOTICE_DRAFT.md) for the
  publisher and legal review.

## Framework evaluation outcome (from the former EVALUATION.md)

Tauri v2 has been selected as the myCarlos application shell for the next development phase.
See [`ARCHITECTURE_DECISION.md`](../ARCHITECTURE_DECISION.md) for the decision and constraints.
See [`THREAT_MODEL.md`](../THREAT_MODEL.md) for the security boundaries and Secure Vault v0.1 gate.

The initial supported platforms are Windows, macOS, Android, and iOS. Linux is deferred until the
documented `glib` backport and updated dependency graph pass security and device/release review. The
Linux CI job remains only as an unsupported compatibility monitor.

The dedicated-repository import remains a draft synthetic-data evaluation.
[CARLOS PR #3544](https://github.com/carlos-emr/carlos/pull/3544) is retained as historical evidence
and superseded by this repository. The remaining tasks in [STATUS.md](STATUS.md) are promotion and
production-readiness gates, not a reason to maintain a parallel Electron/Capacitor implementation.
