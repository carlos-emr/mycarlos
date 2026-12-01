# Android: "a new document is waiting" without Firebase (design, piece 1 of the plan)

Plan: `for-ben/android-periodic-check-plan-20261201.md` (agent 3). Ben's rule for the build: **a system that works even if it is a little slower than
Firebase, and, if that becomes an issue, does not stop a later developer adding Firebase; leave a section so it is easy to add; just comment it.**
Nothing here adds a Firebase dependency, and nothing in the notice logic names one.

## The seam

```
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

## Decisions of Ben (1 Dec 2026, also on #643) that the later pieces follow

* **Lock screen: the text is SHOWN.** The notice uses `VISIBILITY_PRIVATE` with a `publicVersion` that carries the same generic sentence ("A new document is waiting. Unlock myCarlos to see it."), so the phone's own
  "hide sensitive content" and per-app lock-screen settings decide what a locked screen shows. No in-app toggle.
* **Distribution: Google Play AND a direct APK (decided later).** So no Play Services API anywhere in the check: WorkManager, the Android Keystore and `HttpsURLConnection` only. The Play declarations (background work,
  notifications, data safety) are a pre-release checklist item, not part of these pieces.
* **No Gradle-cache CI patch for now** (a Maven Central 429 can still redden the Android push test job; re-run it).

## PUSH PLUGS IN HERE (not built; Ben, 1 Dec 2026: "just comment it")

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

## This piece

`NoticeWrapKey.kt` (the Keystore home), three commands on `PortalTrustPlugin` (`noticeWrapKeyGet|Put|Delete`; native-only: no capability or permission is granted for them, the page cannot call
them), `notice_store_android.rs` (the Rust `WrapKeyStore` over a small `KeystoreBridge`, tested on any computer), `tauri_plugin_android_trust::keystore_call`. `notice_key.rs`'s `os_store()` returns it on Android.
Nothing polls yet: the periodic job, `check_now()` and the setting are the next pieces. Until they exist, nothing on the phone calls these commands.

## Unproven (Android parts are CI-only here)

The Kotlin (`NoticeWrapKey.kt`, the three commands) and the Android half of the Rust bridge have not been compiled or run: there is no Android SDK or Android Rust target in the build environment.
What IS tested on a computer: the Rust store's reading of every answer the plugin can give (`notice_store_android` tests). What a phone must show: a key put is read back after the app is killed;
the file is absent from `adb backup`; a wiped Keystore key reads as damaged and fails closed; reading works with the screen locked and before the vault is unlocked.
