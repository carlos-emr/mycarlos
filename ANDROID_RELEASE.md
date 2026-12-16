# Android release settings (issue #422)

- **Covers:** the settings Google Play checks for a release (SDK levels, 16 KB pages, the bundle and its version code) and the Play and direct-APK route.
- **For:** whoever prepares an Android release.
- **Source of truth:** `src-tauri/tauri.android.conf.json`, `scripts/configure-android-security.mjs`, `scripts/check-android-release-settings.mjs`; where this page and the source differ, the source wins.
- **Last verified** against `main` at `19e7839c1b`, 15 December 2026: links, file paths and commands.

(claude assist) The numbers Google Play checks for a release, and where each is pinned. This file grows
with the release work: page alignment and the signed bundle are added by their own changes.

| Setting      | Value            | Where it is set                                                                                                                              | Checked by                                                                  |
| ------------ | ---------------- | -------------------------------------------------------------------------------------------------------------------------------------------- | --------------------------------------------------------------------------- |
| `targetSdk`  | 36 (Android 16)  | Written by the Tauri CLI into the generated `app/build.gradle.kts`                                                                           | `check-android-release-settings.mjs --generated` after `tauri android init` |
| `compileSdk` | 36               | The same file, and `src-tauri/android-pdf/android/build.gradle.kts`                                                                          | the same script                                                             |
| `minSdk`     | 24 (Android 7.0) | `src-tauri/tauri.conf.json` `bundle.android.minSdkVersion`; the plugin library; the `aarch64-linux-android24` linker in the CI compile check | the same script                                                             |
| NDK          | r28 or newer     | The runner's `$ANDROID_NDK_LATEST_HOME`                                                                                                      | `check-android-release-settings.mjs --ndk "$NDK_HOME"`                      |

Why: new apps and updates must target API 36 from 31 August 2026, and an NDK from r28 aligns native
libraries to 16 KB pages by default (Play refuses updates that do not support 16 KB pages from
1 February 2027). The script exists so that a Tauri upgrade, an edited Gradle file or an older NDK on the
runner fails a pull request instead of an upload.

**minSdk is a product decision, kept at 24 for now.** It is unchanged from what the app already
declared; this change only writes it down in one place that the generated project reads. Raising it
(Android 8.0, API 26, would drop about 1 % of devices and let the app drop its fallbacks) is the owner's call:
change `MIN_SDK` in the script, the three places above and `PRODUCT_DECISIONS.md` together.

Run locally: `npm run check:android-release` (source files) and `npm run test:android-release-settings`.
The CI steps are in the patch `mycarlos-422-2-android-checks-20261215.patch` (a change under
`.github/` is the owner's to apply; the patch series is listed in [RELEASE.md](RELEASE.md#the-release-check)).

## 16 KB memory pages

Google Play refuses updates that do not support 16 KB pages from 1 February 2027 (apps that target
Android 15 or newer, on 64-bit devices). `scripts/check-android-page-alignment.mjs` checks the built
files, not the settings:

```text
npm run check:android-page-alignment -- path/to/app.apk
npm run check:android-page-alignment -- path/to/app.aab
npm run check:android-page-alignment -- src-tauri/gen/android/app/src/main/jniLibs
```

For every 64-bit library (`arm64-v8a`, `x86_64`; the 32-bit ABIs are not subject to the rule) it
checks that:

1. every `PT_LOAD` segment of the ELF file has an alignment of at least 16 KB, which an NDK from r28 gives
   by default (older NDKs, and prebuilt libraries, may not);
2. in an APK, a library stored uncompressed starts at a multiple of 16 KB (`zipalign -P 16`, which the
   Android Gradle plugin does from 8.5.1). A compressed entry has no such rule. An AAB is checked for the
   ELF alignment only, because Play aligns the APKs it builds from it.

It refuses an archive in which it finds no 64-bit library, so a changed folder layout cannot make it pass
by checking nothing. The tests build small ELF files and zips; the script's reading was also compared
with `readelf` on a real library.

CI: the step after `tauri android build` is in the same patch, `mycarlos-422-2-android-checks-20261215.patch`
(`npm run release:check -- --android` on the built APK). The APK CI built from `main` at `19e7839c1b` passes: every
64-bit library has 16 KB `PT_LOAD` alignment and is stored at a 16 KB offset. If a library ever
fails, the fix is the NDK (r28 or newer, pinned above) or, for a prebuilt library, a rebuilt one; a
linker flag (`-Wl,-z,max-page-size=16384`) is the fallback, and is not set today because the pinned NDK
already does it.

## The release bundle (AAB) and its version code

`scripts/build-android-release.sh` builds the signed App Bundle for Google Play. **No key is in the
repository.** The person building supplies the _upload_ key (Play App Signing keeps the real app signing
key) through `MYCARLOS_UPLOAD_KEYSTORE`, `MYCARLOS_UPLOAD_KEYSTORE_PASSWORD`, `MYCARLOS_UPLOAD_KEY_ALIAS`
and `MYCARLOS_UPLOAD_KEY_PASSWORD`; the owner adds them as secrets of a protected GitHub environment when a
workflow builds it. The script stops before any build if one is missing, so a release can never fall back
to the debug key.

What it does, in order: checks the NDK (r28+); `npm ci`; `tauri android init`; checks the generated
project (targetSdk 36); applies the backup and system-bar configuration (`npm run android:secure`);
adds the signing block (`scripts/configure-android-signing.mjs`, which reads the key from the environment
in Gradle and never writes a value into a file); builds the `.aab` for `aarch64` and `x86_64`; checks the
16 KB alignment of the result; and copies it to `release-out/android/myCarlos-<version>-<versionCode>.aab`
(ignored by git).

**versionCode** = `major * 10,000,000 + minor * 100,000 + patch * 1,000 + build`
(`scripts/android-version-code.mjs`; major, minor and patch 0 to 99, build 0 to 999). Play needs each
upload's code to be larger than the last and at most 2,100,000,000; this keeps both, because a new version
always beats any build of an older one. `build` is `MYCARLOS_BUILD_NUMBER` (0 by default): raise it for
a re-upload of the same version. A pre-release suffix of the version is ignored. The code is passed with
`--config` for that build only, so `tauri.conf.json` does not change. Today: version 0.1.0, build 0 gives
`100000`. The Tauri default (`major * 1,000,000 + ...`) has no build part, which is why it is replaced.

**The upload key stays out of the repository**: both the script and `configure-android-signing.mjs` resolve
the keystore path (following links) and refuse one inside the working tree; `.gitignore` also covers `*.jks`,
`*.keystore`, `*.p12`, `*.pfx` and `.env`. The build runs Gradle without a daemon, and stops any daemon on
the way out, so the key variables do not stay in a running process.

**Version scheme (decided): the app's version is SemVer.** `tauri.conf.json` and `package.json` say `0.1.0`,
and Tauri needs a semver string for Android. The version code therefore assumes each part is 0 to 99 and
**throws** on anything else. A calendar version such as `2026.11.0` is refused (major above 99) rather than
wrapped; if myCarlos ever adopts one, change the scheme deliberately here and in
`scripts/android-version-code.mjs` before the first upload, because a version code can never go down.
Symbol and mapping upload (native debug symbols, R8 mapping) is for later: it needs the Play Console app.

## Permissions and the store forms

(claude assist) `src-tauri/android-permissions.json` lists every permission and hardware feature the app's
**merged** manifest may declare: where each comes from, what uses it, and the draft answer for Google Play's
forms (the owner's to confirm). A library can add a permission without any line of ours changing, so
`scripts/check-store-permissions.mjs` checks the built app (`npm run release:check -- --android app.apk`, or
`npm run check:store-permissions -- --android app.aab`): anything declared and not listed, anything listed and not
declared (a stale line in the forms), a required feature the list says is optional, and anything under `removed`
that is still declared, each fail. `--source` checks the list against our own manifests and configure scripts.

The list as of #422: `CAMERA`, `RECORD_AUDIO`, `MODIFY_AUDIO_SETTINGS`, `INTERNET`, `POST_NOTIFICATIONS`, and
WorkManager's `WAKE_LOCK`, `ACCESS_NETWORK_STATE` and `RECEIVE_BOOT_COMPLETED` for the hourly notice check, plus
the app's own signature permission; every hardware feature is optional. **Removed:** WorkManager also declares
`FOREGROUND_SERVICE` and its `SystemForegroundService`, for workers that call `setForeground()` or are expedited.
The notice worker does neither, so `src-tauri/android-trust/android/src/main/AndroidManifest.xml` removes both in
the manifest merge, and Play asks for no foreground-service declaration. The APK CI built from `main` at
`19e7839c1b` still declared them; the check fails on it.

## Google Play and the direct APK download (decided by the owner, 24 Nov 2026)

Android goes to **both** Google Play and a direct APK download, signed so that one can update the other:
**Play App Signing is used, and the direct download is the universal APK that Play Console generates for
each release** (taken from the release's app bundle explorer in Play Console), signed by the same Google-held
app-signing key as the copies Play installs. This script's `.aab` stays signed with the **upload key** only.
What follows from it:

- **Never publish an APK built and signed here as the direct download.** It carries the upload key's
  signature, a different one, so it can neither update a Play install nor be updated by Play; the only way
  across is uninstall and reinstall, which **deletes the vault on that phone** (device backup is off).
- The same `versionCode` (this scheme) is on the Play copy and on the Console's universal APK, so both
  channels rise together; Play needs it to go up on every upload.
- Each release's direct download is a manual step: upload the `.aab`, then download the universal APK from
  Play Console and publish that file (with its checksum) on the download page.
- It needs the Play Console app and Play App Signing enrolment first (still to do, below). The owner chose this
  over giving Play our own app-signing key (which would let CI sign the direct APK itself) and over two
  package ids; if that is ever revisited, the choice of app-signing key is made when the app is created in
  Play Console and cannot be changed afterwards.

**Not done here** (the owner or later): the upload keystore itself, the Play Console app and Play App Signing
enrolment, the product name (the app is still named "myCarlos Evaluation"), and a workflow that runs
this script with the secrets (a `.github` change).

Tests: `npm run test:android-release-scripts`.
