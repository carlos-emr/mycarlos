# Android: "a new document is waiting" without Firebase (design, piece 1 of the plan)

- **Covers:** the design of Android's "a document is waiting" check without Firebase.
- **For:** developers of Android notices.
- **Source of truth:** the Kotlin sources under `android/` in this folder; where this page and the source differ, the source wins.
- **Last verified** against `main` at `929765984d0`, 8 December 2026: links, file paths and commands.

Plan: `android-periodic-check-plan-20261201.md` (held outside the repository). The owner's rule for the build: **a system that works even if it is a little slower than
Firebase, and, if that becomes an issue, does not stop a later developer adding Firebase; leave a section so it is easy to add; just comment it.**
Nothing here adds a Firebase dependency, and nothing in the notice logic names one.

## The seam

```text
   TRIGGERS (anything that decides "now")                 THE ONE ENTRY POINT                      WHAT IT DOES (no trigger knows any of it)
 ┌───────────────────────────────────────────┐        ┌────────────────────────┐        ┌───────────────────────────────────────────────────────┐
 │ WorkManager periodic job (piece 4)        │──┐     │                        │        │ for each linked Portal that has a notice key:          │
 │   every ~15 min at the very fastest, with │  │     │      check_now()       │───────▶│   open the key file with the wrap key (Keystore),      │
 │   the app closed and the vault locked     │  ├────▶│  (Rust, `check_once`   │        │   sign the one small question, ask over HTTPS,         │
 │                                           │  │     │   of piece 1; the JNI  │        │   apply the backoff, wipe a key the Portal says is gone│
 │ debug-only "Check now" button (piece 5)   │──┤     │   entry of piece 2)    │        │ if something is waiting and we have not said so since  │
 │                                           │  │     │                        │        │   the last unlock: show the ONE fixed notice           │
 │ ┌ PUSH, LATER (commented, see below) ───┐ │  │     └────────────────────────┘        └───────────────────────────────────────────────────────┘
 │ │ FCM on Android / APNs on iPhone       │─┼──┘
 │ └───────────────────────────────────────┘ │
 └───────────────────────────────────────────┘
```

* **The notice logic is one function.** `check_now()` asks each linked Portal, applies the backoff and shows the fixed notice. It takes NO argument that says who called it
  and returns nothing a trigger could use to carry data. A trigger only decides *when*.
* **WorkManager polling is one trigger.** It calls `check_now()` and nothing else.
* **Why the key lives where it does (this piece).** The check must run with the vault locked and the app closed. So it uses only the notice keys (one small Ed25519 key per
  Portal, "ask whether anything is waiting, and nothing else"), kept in `notice-keys.v1` outside the vault and sealed with a random 32-byte wrap key. On Android that wrap key
  is kept by `NoticeWrapKey.kt`: a non-exportable AES-256-GCM key in the **Android Keystore** (hardware-backed where the phone has it; no fingerprint, PIN or unlocked screen
  required, on purpose) seals the 32 bytes into a file in the app's no-backup folder. Not in backups, not on a new phone after a restore: a restored phone has neither key nor file and
  fails closed until the notices are turned on again. The vault's passphrase and keys are never involved.

## Decisions of the owner (1 Dec 2026, also on #643) that the later pieces follow

* **Lock screen: the text is SHOWN.** The notice uses `VISIBILITY_PRIVATE` with a `publicVersion` that carries the same generic sentence ("A new document is waiting. Unlock myCarlos to see it."), so the phone's own
  "hide sensitive content" and per-app lock-screen settings decide what a locked screen shows. No in-app toggle.
* **Distribution: Google Play AND a direct APK (decided later).** So no Play Services API anywhere in the check: WorkManager, the Android Keystore and `HttpsURLConnection` only. The Play declarations (background work,
  notifications, data safety) are a pre-release checklist item, not part of these pieces.
* **The same direction applies to the whole regular Android build: no Google Play services** (so, for example, the QR scanner will use CameraX + ZXing, not ML Kit).
* **No Gradle-cache CI patch for now** (a Maven Central 429 can still redden the Android push test job; re-run it).

## PUSH PLUGS IN HERE (not built; the owner, 1 Dec 2026: "just comment it")

Firebase Cloud Messaging on Android (and Apple's push service on iPhone) are a *different trigger for the same entry point*. When it becomes worth adding:

1. **What it would call:** `check_now()`, the same function the periodic job calls. A push handler (`FirebaseMessagingService.onMessageReceived` on Android, the remote-notification hook
   on iPhone) enqueues one immediate `OneTimeWorkRequest` of the same worker, or calls the same JNI entry. It must NOT show a notice itself and must NOT decide anything
   about a document: the notice logic is not duplicated.
2. **What it must never carry:** no document data, no document name or type, no patient name or identifier, no Portal address, no key, no "count". The payload is a content-free
   wake-up ("check now"); the device then asks the Portal itself with its own small key, exactly as the periodic job does. Anything a push provider sees (Google, Apple) must be only
   that *an app got a wake-up, and when*. (`src-tauri/android-push/CONTRACT.md` already states this for the default-off push transport.)
3. **Where the code already is:** the default-off FCM transport from #299 is in `src-tauri/android-push/` (`kotlin/PushPlugin.kt`, `PushState.kt`, `ReadyMessagingService.kt`,
   `ScopedCredentialStore.kt`, `CONTRACT.md`, `OWNER-INTEGRATION.md`). Its notice builder and its per-destination credential store are reusable; its own "show a notice from the message"
   path is the part to REPLACE with "wake `check_now()`", so one place builds the notice.
4. **Opt-in and off by default stay.** A push needs its own consent (Google learns the app got a message and when), recorded apart from the periodic check's.
5. **What must not change when push is added:** the notice sentence, the backoff, the wipe of a key the Portal says is gone, the "already said since the last unlock" bit, and the
   fact that the check works with no Google services at all (push is an addition, never a requirement).

## How the bytes travel (so piece 2 does not assume the wrong path)

* **The app running (this piece):** the Rust store asks the Kotlin plugin through the plugin bridge (`keystore_call`), so the 32 bytes cross as a standard-base64 string in the plugin's JSON, once when
  they are made (`put`) and when the notice keys are opened (`get`). The Kotlin side wipes its byte arrays; Rust wipes its own copies, but the copy inside a JSON value cannot be wiped. A review asked
  whether to avoid a JSON string: the plugin bridge only carries JSON, so this stays for the app-running path (rare: a notice key is made or opened, not polled).
* **The periodic worker (piece 2/4, the app closed, NO Tauri):** the worker does NOT go through the plugin bridge. It calls `NoticeWrapKey.get(context)` directly and hands the raw bytes to Rust through
  the one JNI entry of piece 2 (a `byte[]`, no JSON, no string), and wipes the array afterwards. That entry is where the "check now" logic lives; this piece only provides the Keystore side both paths use.
* **Before the first unlock after a boot** every command answers "unavailable" (`UserManager.isUserUnlocked` is false: the credential-encrypted folder is not readable, so a missing file would mean
  nothing, not "no key"), and a transient `InvalidKeyException` is retried once and then also "unavailable"; only a key the Keystore says is permanently invalid, or a file that fails its tag, is "damaged".

## This piece

`NoticeWrapKey.kt` (the Keystore home), three commands on `PortalTrustPlugin` (`noticeWrapKeyGet|Put|Delete`; native-only: no capability or permission is granted for them, the page cannot call
them), `notice_store_android.rs` (the Rust `WrapKeyStore` over a small `KeystoreBridge`, tested on any computer), `tauri_plugin_android_trust::keystore_call`. `notice_key.rs`'s `os_store()` returns it on Android.
This piece is the Keystore side only. The rest of the feature is in the same PR (#657): `check_now()` (`waiting_check.rs`), the cold-process entry (`worker_check.rs`, `NoticeCheck.kt`), the hourly WorkManager job (`NoticeScheduler.kt`, `NoticeWorker.kt`, `NoticeRun.kt`, `NoticeHttp.kt`, `NoticeNotifier.kt`) and the Preferences setting (`AndroidNoticesSetting.tsx`, `android_notices.rs`). The periodic job is what calls these three commands' Kotlin side (`NoticeWrapKey.get` directly, not through the plugin bridge); it polls once the person turns the setting on, and not before (the setting is off by default). The push seam is still commented only: see `waiting_check.rs`.

## Follow-up for piece 6 (the emulator test)

There is no Kotlin test for `NoticeWrapKey` yet: it needs the Keystore and a `Context`, so it is an **instrumented test** (an emulator), which is what piece 6 (the emulator job) adds: put, get after the
process is killed, a wiped Keystore key reads as "damaged", delete, and the no-backup file is absent from a backup. Until then the Rust reading of every answer is the only automated test (on any computer).

## Unproven (Android parts are CI-only here)

The Kotlin (`NoticeWrapKey.kt`, the three commands) and the Android half of the Rust bridge have not been compiled or run: there is no Android SDK or Android Rust target in the build environment.
What IS tested on a computer: the Rust store's reading of every answer the plugin can give (`notice_store_android` tests). What a phone must show: a key put is read back after the app is killed;
the file is absent from `adb backup`; a wiped Keystore key reads as damaged and fails closed; reading works with the screen locked and before the vault is unlocked.
