# myCarlos synthetic MVP status

- **Covers:** what is built, the open work and pull requests, the platforms, and where the repository came from.
- **For:** everyone.
- **Source of truth:** `main` and the open issues and pull requests; where this page and the source differ, the source wins.
- **Last verified** against `main` at `d55b4777e6a`, 15 December 2026: links, and the OneDrive import item. Before that, at `929765984d0`, 8 December 2026: "Open work" in full (every pull request and issue state); elsewhere, links, file paths and commands.

- **Milestone:** local encrypted filing cabinet using synthetic data
- **Production status:** not approved for PHI, a patient pilot, or distribution
- **Supported evaluation targets:** Windows, macOS, Android, and iOS
- **Deferred target:** Linux

This checklist describes the work on `main`. A checked item means the
behavior is implemented and covered at development depth; it does not replace independent security,
privacy, accessibility, or clinical review.

## Open work (as of 8 December 2026)

Each line links the issue that tracks it; read the issue for its current state. The checklists further down say
what is built.

**In flight: open pull requests** (opened on the date shown; as of 9 December). Merged on 9 December: the follow-ups
to review points on #592, #562 and #481 (#705), locking the vault when Home is pressed with an Android picker open
(#702), and the sealed inbox for files shared while locked (#420). Merged on 8 December: the Android emulator's
Downloads and picker tests (#592), the iPhone PDF reader (#105), anonymizer dates in more languages (#604), and the
`cloud-ai` CI job (#704).

| PR | Opened | State | What |
| --- | --- | --- | --- |
| [#715](https://github.com/carlos-emr/mycarlos/pull/715) | 2026-12-09 | draft, stacked on #502 | A Notifications bell and page for the reminders and new clinic documents |
| [#708](https://github.com/carlos-emr/mycarlos/pull/708) | 2026-12-08 | draft | This documentation pass |
| [#624](https://github.com/carlos-emr/mycarlos/pull/624) | 2026-11-30 | draft | Cloud AI send (#72): send path, consent, screens, providers |
| [#502](https://github.com/carlos-emr/mycarlos/pull/502) | 2026-11-26 | draft, stacked on #489 | "N new from your clinic" marker |
| [#489](https://github.com/carlos-emr/mycarlos/pull/489) | 2026-11-25 | draft | The decluttered interface (#626) |
| [#472](https://github.com/carlos-emr/mycarlos/pull/472) | 2026-11-24 | draft | Wide window: only the list scrolls |

**Release gates** (verification on real devices and independent reviews): #4 (Android import and export), #5
(iOS), #7 (Windows OneDrive files), #9 (security review), #10 (device lifecycle), #11 (power-cut testing), #12
(backup, restore and full disks), #13 (Argon2id on old devices), #24 (licence and store terms), #25 (privacy,
regulatory and clinical-safety review), #70 (accessibility with older patients), #132 (signed Windows installer),
#422 (store readiness).

**Security findings from the December audit**, open: #679 to #683 and #688 to #696.

**Clinic link** ([docs/PORTAL_LINK.md](PORTAL_LINK.md)): #55, #128 to #131, #135, #141, #143, #144, #160, #230,
#231, #282, #340, #580, #639, #643.

**Files shared into the app**: #23, #49 to #53, #56, #88.

**AI helper**: #211 to #214, #216, #276, #288, #292, #294, #301, #305, #344, #353, #444; the skin-photo harness
#611.

**Vault and interface**: #48, #66, #69, #71, #73, #84, #123, #185, #234, #352, #357, #359, #360, #574, #578, #588,
#620, #626, #635; reviews' follow-ups #194, #253; design mocks #18.

## Platforms and what the app does

### Initial platform scope

The planned initial supported platforms are **Windows, macOS, Android, and iOS**. Today every one
of them is **buildable but unverified**: CI compiles and packages the app for all four, but a
successful build is not evidence that the app works there. Linux is deferred pending review of the
`glib` backport ([Known evaluation findings](#known-evaluation-findings)), device validation, and release approval; its CI job is retained only as a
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
On Android, the emulator workflow (`mycarlos-android-emulator.yml`, run on demand and on pull requests that change
it or the scripts it runs) installs the debug APK in a fresh emulator, launches it, checks its first screen and moves
a vault through the system picker. The picker journey checks that Back from the picker leaves the vault open and that
Home with the picker open locks it and adds no record; what the recent-apps key does is recorded, not checked. No person
has run it on a phone, and nothing on iOS has been launched: the iPhone file pickers' behaviour has been reasoned from
platform documentation but not observed. Physical-device, lifecycle, and backup/restore checks are tracked in
[the checklists below](#implemented) and issues #4 to #13.

### What it demonstrates

- One responsive, mock-aligned filing-cabinet screen, rendered in a browser and packaged for
  desktop, Android, and iOS webviews (the mobile packages are unverified; see [Initial platform scope](#initial-platform-scope)).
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

Since this list was written, an in-app document reader (#48), linking to a clinic's portal with Verified
documents (#55, [PORTAL_LINK.md](PORTAL_LINK.md)) and the AI helper (#72) have been built. It does **not**
implement accounts, synchronization, Android cloud backup, a direct CARLOS connection, HealthKit/Health Connect,
release signing, or app-store packaging. There is no way to delete a document; hidden documents stay in
the vault and its backups. On iPhone the vault is kept out of device and iCloud backups
(`src-tauri/src/backup_exclusion.rs`, [IOS_RELEASE.md](../IOS_RELEASE.md)); on macOS it is not yet kept out of
Time Machine (#696). A successful build and test run is not evidence that the app is ready to hold
PHI.

### Responsive UI evidence

The Playwright smoke test captures the same route at desktop and Pixel 7 viewports:

| Desktop | Phone |
| --- | --- |
| ![Desktop library screen](../screenshots/library-desktop.png) | <img src="../screenshots/library-phone.png" alt="Phone library screen" width="280"> |

### Known evaluation findings

- The Linux dependency graph uses a pinned local `glib` 0.18.5 snapshot with the exact two-line
  upstream backport for [RUSTSEC-2024-0429](https://rustsec.org/advisories/RUSTSEC-2024-0429.html).
  CI verifies source provenance and exercises all affected iterator methods under optimization.
  Audit still reports the original upstream warning rather than hiding the package's identity.
  Linux remains an unsupported evaluation pending review and device validation.
- Upstream Tauri's mobile development proxy is restored for live reload, including its
  reqwest/hyper/hyper-util dependencies. Socket's original package warning has not been
  classified as a false positive. The glib backport is the only local dependency patch;
  see [source provenance and retirement criteria](../src-tauri/vendor/README.md).
- Hosted CI produced a 48 MB Linux debug `.deb`, a 322 MB Android debug APK (arm64 and x86_64),
  and a 101 MB unsigned iOS simulator `.app`. These unoptimized artifacts show the app can be built
  for each platform; they are not evidence that it runs there, and not release size estimates.

## Implemented

- [x] Shared responsive React/TypeScript interface in a Tauri v2 shell.
- [x] Native PDF picker with paths and bytes kept out of the React renderer.
- [x] PDF-filtered imports bounded to 100 open files per transaction, with constant-memory chunked
      encryption and no arbitrary per-file size cap.
- [x] XChaCha20-Poly1305 encrypted chunked objects and encrypted metadata manifests.
- [x] Argon2id passphrase wrapper, independent object keys, and keyed duplicate detection.
- [x] Approved 15-character passphrase minimum without arbitrary composition rules, plus local
      common-password/pattern/profile-name screening. A production breach corpus and independent
      threshold review remain patient-pilot gates.
- [x] Atomic import with committed or write-failed-recovery outcomes, redundant header and manifest
      repair, recovery-mode unlock/export, atomic filesystem-path export, restart/unlock, and
      immediate precommit error-path cleanup.
- [x] Multiple patient profiles, nested folders, search, sorting, transactional bulk moves,
      drag-and-drop, keyboard folder movement, and folder/imported-document renaming. Renames
      persist in encrypted metadata without modifying document bytes or folder assignments.
- [x] Manual/background locking, immediate background visual concealment, and persisted
      one-to-fifteen-minute inactivity configuration with the approved five-minute default. A manual
      lock cancels streaming at the next I/O boundary; an automatic or background lock during an
      import or export hides content at once and locks when the transfer finishes.
- [x] Passphrase change (current passphrase required) and typed plus trusted-native-confirmation whole-vault reset.
- [x] Exclusive OS ownership across app instances for unlocked sessions and lifecycle operations;
      subprocess coverage verifies rejection and fresh-state handoff after ownership release.
- [x] Interrupted-reset recovery before startup/access/creation, covering abrupt exit after
      rename/key removal, retryable cleanup failures, and symlink rejection. Reset directories left
      by earlier evaluation builds are not recognized; those builds' data is not carried forward.
- [x] Hiding instead of deletion (#71): both manifest slots mark the document hidden and keep its
      ciphertext and key; Restore clears the mark. Manifest format 2, upgraded from format 1 in a
      commit of its own; orphan objects quarantined, never removed; direct file removal refused by
      clippy outside one named-kind helper; a scripted session checks no object is removed or changed.
- [x] An encrypted history (#71 part B): every event the ticket lists, plus passphrase changes and
      profile and folder changes (the owner, 19 Oct; not lock reasons), hash-chained and pinned by
      the manifest, in uniform segments padded to a power of two; manifest format 3, upgraded from
      formats 1 and 2 in a commit of its own; locks recorded at the next unlock. Not shown in the
      app; the owner chose tamper-evident on the device only (19 Oct); no export. Must not ship before
      part C (set aside).
- [x] Vaults set aside, never erased (#71 part C): starting again and restoring over a vault move
      it, whole and encrypted, into `set-aside/`, recorded in its history when it is open; a
      `reset-pending` folder an older build left is set aside too. No removal kind covers a vault.
      Reopening a vault set aside from the app is a follow-up. Starting again is offered only on
      the unlock screen, not in Security (decided 19 October): on Android and iPhone a vault set
      aside goes only with every vault (clearing the app's data or uninstalling), an accepted limit.
- [x] Abrupt-process-termination recovery matrix after object chunk writes, staging, object rename,
      both manifest commits, each hiding boundary, and each upgrade write.
- [x] Deterministic `NoSpace` failure injection during object writing and before/after durable
      manifest/hiding boundaries, verifying restart never exposes a half-committed record.
- [x] Corrupt/truncated/swapped object tests, corrupt-one-slot recovery, corrupt-both-slots
      fail-closed behavior, and preservation of ciphertext when metadata recovery is impossible.
- [x] A generated 101 MiB input verifies that reader requests stay bounded to one 1 MiB chunk.
- [x] Recursive plaintext-canary inspection and Unix `0700` directory/`0600` file assertions for
      application-controlled vault storage.
- [x] Frontend, Rust, responsive-browser, and cross-platform debug-build CI.
- [x] Native imports reject an oversized selection before opening file handles and reject local
      links/special files; metadata reads are bounded and authenticated manifests are structurally
      validated before their object names drive filesystem operations.
- [x] Production CSP excludes development WebSocket access, freezes the JavaScript prototype, and
      grants the main webview no unused Tauri core command permissions.
- [x] Property-based malformed-input coverage for header, manifest, object, and IPC envelopes;
      unsupported versions, same-generation manifest divergence, and generation overflow fail
      closed. Structured semantic manifest mutations, recovery-candidate selection, exact chunk
      boundaries and a preserved malformed-object regression corpus are also covered, and a future
      migration protocol is recorded.
- [x] Map every OWASP MASVS v2.1.0 control to current evidence and explicit gaps in
      [`MASVS_MAPPING.md`](../MASVS_MAPPING.md). This engineering map is not an independent assessment.
- [x] Generate reproducible CycloneDX npm/Cargo dependency inventories in CI, keep Actions commit
      pinned, require the Cargo lockfile, and run npm plus scheduled Rust vulnerability gates.
- [x] Define content-provider export failure behavior: provider destinations may retain a partial
      readable copy and the returned patient-safe error requires deleting it before retrying.
- [x] Record the evaluation's empty telemetry allow-list, incident handling, supported-version
      boundary, future support-bundle constraints and release-supply-chain gates in
      [`SECURITY_OPERATIONS.md`](../SECURITY_OPERATIONS.md).
- [x] Add WCAG A/AA automation across browser and durable-vault states; implement modal focus
      containment/return and keyboard folder movement; fix detected contrast failures. Add browser
      and durable hostile-filename regressions proving metadata renders as text.
- [x] Wait after repeated wrong secrets (unlock, recovery key, opening a backup): none for five
      wrong tries in a row, then 5 seconds more for each, to a minute, kept beside the vault across
      restarts, with the reason on screen. It slows only guessing through the app on the device,
      not against a copied vault or backup.

## Required before calling the synthetic MVP reviewed

- [x] Replace the stale PR title/body with the implemented scope and current test evidence.
- [ ] Obtain application-owner and independent security review of the vault and threat model.
- [ ] Run the native lifecycle checklist on representative physical target devices.
- [ ] Verify import and export on an Android emulator or device. Android shows the document picker
      as a separate activity, which hides the page, so the app used to lock the vault under its own
      picker and every import and export failed with "locked". Import and export are now split into
      a native pick step, which holds the chosen paths natively, and a run step: the renderer does
      not lock while a picker it opened is in the foreground, treats that time as activity rather
      than inactivity, and locks once the picker closes if the page is still hidden. Backgrounding
      during the transfer itself hides the library at once and locks when the transfer finishes;
      **Lock now and cancel the transfer** cancels it immediately. This is written against Android's
      documented lifecycle and covered by renderer tests, but it has not been run on Android: the
      development container has no Android SDK or emulator. Run `npm run tauri android dev` from a
      machine with Android Studio's emulator (see "Android and iOS" in `CONTRIBUTING.md`), then check
      that choosing PDFs imports them, that Save a copy writes the file, and that pressing Home
      while the picker is open locks the vault when the app returns.
- [ ] Verify the phone camera (D97, #73) on an Android device and a real iPhone, with step 12
      of TESTING.md. It is written against Wry's Android web chrome client and iOS WebKit
      delegate and covered by renderer, script and build checks, but it has not been run on a
      phone. In particular: that Android asks for the camera and the page then gets it; that
      iOS treats the app's `tauri://` page as secure enough for the camera; that the vault does
      not lock under the phone's camera question but does once it closes with the app hidden; and
      that no photo reaches Photos, the Gallery or Files.
- [x] The native session has its own idle deadline, the automatic lock delay plus 15 seconds after
      the last activity it hears of, so the vault's keys are dropped even if the webview crashes or
      hangs, or is suspended while the app keeps running. Commands, user input the renderer
      reports, open pickers, opening what was chosen in them, and a transfer making progress count
      as activity. A picker counts for at most 15 minutes from when it opened. An AI answer being
      written counts until it ends, for at most its own limit (5 to 20 minutes) from when the model
      is asked it, and 20 minutes while the helper starts for it (D19); the renderer's deadline
      waits the same way, and **Lock now** still stops it at once. A transfer counts
      for as long as it makes progress, however slowly, so a large one on a slow computer or
      connection is not cut off; one that stalls locks after the delay. An automatic or background
      lock that falls during a transfer hides the library and waits for the transfer to finish; its
      outcome is shown after the next unlock, not on the unlock screen. Limits: a hung webview
      keeps showing its last screen until it recovers, locking when the app is backgrounded is
      still the renderer's alone, a source or destination that blocks inside a single read or
      write delays every lock until it returns, and a source that keeps trickling data, or a
      file that never finishes opening, holds automatic locks (content hidden) for as long as it
      does; **Lock now** still locks at once while a file is opening.
- [x] A vault with a lost encrypted file can leave recovery mode without a reset: the library
      offers to hide the damaged documents (#71; they were removed before) after a confirmation that
      names the backup-restore alternative, and any file that has come back keeps its document in view.
- [x] Passphrases containing a word of the profile's own name are refused before scoring, since
      zxcvbn matches the name only as a whole and rearranged or joined name words scored as strong.
- [x] Passphrases are normalized to Unicode NFC before key derivation, so the same visible
      passphrase unlocks whichever composition form the keyboard produces.
- [x] The vault lives in machine-local application data (`%LOCALAPPDATA%` on Windows), not the
      roaming profile, which would copy it between machines where each locks its own copy of the
      lock file. The reasoning is in [`VAULT_FORMAT.md`](../VAULT_FORMAT.md). Multi-device access is
      the planned E2EE synchronization, not profile roaming.
- [x] A desktop export that is interrupted no longer leaves a readable copy behind past the next
      start. It stages the copy in a `.mycarlos-export-<uuid>` folder beside the chosen file,
      recorded first in a journal in the private vault home; the export removes both when it ends,
      and the next start, unlock or reset removes whatever a process that died left. Limits: a
      folder whose parent folder is missing, as when its drive is not connected, is kept in the
      journal until it returns (a best guess); checking a folder on an unreachable network drive
      can delay startup; if the journal entry cannot be written for any reason, such as a full
      vault disk, the export runs untracked, as can one whose entry a second instance swept while
      a slow destination stalled it (then a crash is needed to leave the copy); and copies staged
      by earlier builds (`.atomicwrite*` beside an export) are not tracked and are not removed.
- [ ] Confirm on iOS and sandboxed macOS that the save picker's folder allows creating the export
      staging folder at all.
- [ ] Confirm on a Windows computer with OneDrive itself that PDFs in a Files On-Demand folder can
      be imported (TESTING.md, "Importing from OneDrive on Windows"). A picked file with a
      cloud-file reparse tag is now let through and downloaded; links, junctions and every other
      reparse point are still refused. A Windows test imports a real cloud file from a small test
      sync provider, but nobody has tried OneDrive's own.
- [ ] Run true power-cut/filesystem crash testing around the atomic replacement primitive on every
      supported filesystem and physical target; subprocess termination coverage is implemented.
- [ ] Reproduce genuine full-filesystem behavior and test OS backup/restore. Deterministic
      `NoSpace` injection, Unix permission modes, and the local corruption matrix are automated;
      platform filesystem and policy inspection remains. Filesystems that cannot sync a directory
      (some FUSE, network, and removable mounts) are decided unsupported: vault creation probes for
      it and refuses with a clear message, and the earlier tolerance in the import path is gone, so
      a vault later moved to such storage fails its writes rather than mis-reporting them.
- [ ] Benchmark Argon2id on the oldest supported device class. A repeatable release-mode harness,
      an in-app speed test for devices, and the result template are in
      [`ARGON2_BENCHMARK.md`](../ARGON2_BENCHMARK.md); physical results remain.
- [ ] Take the speed test for testers (the `kdf_benchmark` command and its section in Security)
      out of builds released to patients. Its section in Security is now shown in development
      builds only (owner decision, 20 Nov 2026): the Evaluation downloads no longer show it, and
      device benchmarks are collected by developers from `npm run tauri dev` or a build made with
      `VITE_SHOW_SPEED_TEST=1` (see [`ARGON2_BENCHMARK.md`](../ARGON2_BENCHMARK.md)). The
      `kdf_benchmark` command itself is still compiled into every build.
- [ ] Inspect platform logs, crash artifacts, app-switcher snapshots, and backups for plaintext
      canaries. Recursive application-storage canary inspection is automated.
- [x] State the current evaluation's passphrase-only permanent-loss behavior and the limits of
      readable exports/deletion directly in the UI. The recovery key and its kit are implemented (header format 2: set up when a vault is created
      or from Security, with typed-back verification, a saved or printed kit, replacement, and
      recovery with a new passphrase from the unlock screen), and so is the portable encrypted backup
      (save from Security; restore from the create or unlock screen, verified in full before it
      replaces anything).

## Required before a patient pilot

- [x] Decide the patient-pilot product behavior for identity, recovery, backup, deletion, viewing,
      E2EE portal synchronization, sharing, privacy, and updates; see
      [`PRODUCT_DECISIONS.md`](../PRODUCT_DECISIONS.md). Implementation and review remain open.
- [ ] Design and test an isolated hostile-PDF viewer with no vault or network capability.
- [x] Implement the approved portable encrypted backup (one authenticated file of ciphertext;
      restore verifies all of it before replacing anything, and asks for agreement before it
      replaces a vault that is a different one, cannot be read, or differs from the backup).
- [ ] Implement E2EE synchronization, device enrollment, rollback protection, immediate deletion,
      and resurrection-prevention tombstones.
- [ ] Implement signed CARLOS/portal provenance, recipient binding, and explicit encrypted sharing.
      myCarlos implements clinic code v1 (#141; THREAT_MODEL DEL-07): it checks the signed challenge
      and public check digits before submission; only a separately verified signed clinic acceptance
      approves the device. Portal/EMR enforcement and independent email delivery remain separate gates.
- [ ] Complete accessibility, privacy, PHIPA/PIPEDA, and clinical-safety review.
- [ ] Add signing, notarization, app-store packaging, updater security, and release operations,
      with a lawyer's reading of the app-store permission in [`LICENSE_NOTES.md`](../LICENSE_NOTES.md) and the licence
      texts (the app's and its dependencies') shipped with the downloads, which they are not yet.
- [ ] Resolve all high/critical shipped-runtime findings; Linux remains under evaluation pending review of the
      documented `glib` backport and device/release validation.

## Planned after the first release
- [ ] Rotate the vault's master key when the passphrase or recovery key changes, or on request.
      Until then, an old passphrase or recovery key, together with a copy of the vault made while
      it was in use (a device backup, a copied folder, a backup file), keeps opening the vault as it
      is now and as it will be; the only remedy is a new vault. This is an accepted limit for the first release (see
      `THREAT_MODEL.md` KEY-05 and `VAULT_FORMAT.md` "Known limits").

## The framework evaluation (from the former EVALUATION.md)


This build began as a framework evaluation and now includes a synthetic-data local-vault MVP slice.
It is not a pilot, beta, clinical system, or foundation that should be promoted directly to
production.

### Decision questions

Record evidence for these questions rather than treating a successful build as approval:

| Area | Question | Evidence in this build |
| --- | --- | --- |
| Shared UI | Can one responsive React interface serve the target form factors? | Yes, at POC depth |
| Native bridge | Can the UI call a narrow, typed Rust command? | Yes |
| File chooser | Does the platform picker work consistently? | Implemented; real devices still required |
| Accessibility | Is the experience usable with target assistive technology? | Automated WCAG 2.0–2.2 A/AA checks pass across browser and durable-vault states; axe also runs at both kinds of 200% text size (the app's App zoom and the reader's default text), where nothing is cut off (#84), and the setup's Create button stays reachable from 320 to 1100 px wide at the reader's 200% default text; modal focus and keyboard folder movement are implemented; manual testing required |
| Secure vault | Can records be encrypted, recovered, backed up, and deleted safely? | Local encrypted import/export and live-vault deletion implemented; independent review, device restore, and backup tombstones remain |
| Mobile APIs | Do biometrics, notifications, deep links, and background work meet requirements? | Not evaluated |
| Operations | Can the app be signed, observed safely, updated, and supported? | No-egress/incident/support-bundle baseline and dependency SBOM CI recorded; signing, updating, ownership and drills remain |
| Dependency risk | Are all initial-target dependency graphs acceptable? | Linux is deferred; the remaining target graphs still require production review |

### Exit criteria

The framework evaluation supports continuing with Tauri in a dedicated repository. Before a
production decision, the deeper spike must establish that:

- browser, Windows, macOS, Android, and iOS checks pass on representative devices;
- accessibility findings and platform differences are recorded;
- required native capabilities and missing plugins are listed;
- artifact sizes, build times, and developer setup friction are recorded; and
- no release or support surface includes Linux before its backport and release gates are reviewed.

Before adding Linux to the supported platform set, the dependency fix must be reviewed and the
updated package must pass the same security, device, signing, and release-readiness gates.

It cannot support a production decision until a separate security and data-lifecycle spike proves
encrypted local storage, key handling and recovery, authentication, secure deletion, backup/sync,
privacy-safe telemetry, and release signing.

## Where this repository came from (the former HANDOFF.md)


This repository imports the synthetic-data Tauri evaluation from
[carlos-emr/carlos PR #3544](https://github.com/carlos-emr/carlos/pull/3544).
The original discussion, reviews, and commit history remain available there.

- Source repository: https://github.com/carlos-emr/carlos
- Source revision: `5fddcdd6cd624f74221e2d664f9e0634a3942bb2`
- Source application directory: `mycarlos-tauri-poc/`
- Source workflow: `.github/workflows/mycarlos-tauri-poc.yml`
- Product proposal: [CARLOS issue #3474](https://github.com/carlos-emr/carlos/issues/3474)
- Visual direction: [CARLOS PR #3479](https://github.com/carlos-emr/carlos/pull/3479)

The application is now at the repository root, with its evaluation workflow at
`.github/workflows/mycarlos.yml`. Application code, dependencies, vault format, app identifier,
and sample files are unchanged by the move. All previously implemented fixes are included:
vault ownership/reset recovery, Windows installers, internal drag and drop, folder/document
renaming, and Windows GUI startup without an extra terminal.

The import is one DCO-signed snapshot commit on top of this repository's initial commit.
The linked source history preserves original authorship and sign-offs; this does not pretend to
transfer GitHub review comments or original commit IDs into the new PR.

### Changes needed for the standalone repository

- Build, cache, and artifact paths now resolve from the repository root.
- Git attributes preserve LF text and binary PDF/image handling on Windows checkouts.
- Download and developer documentation point to this repository.
- The original draft-only Rust audit exception is removed. A subsequent local backport fixes
  the known `glib` defect; source provenance and optimized tests verify the backport. Upstream
  advisories remain visible through identity-preserving audit; see `src-tauri/vendor/README.md`.
- Security reporting retains the existing private CARLOS intake while dedicated private reporting
  is not enabled here. See [SECURITY.md](../SECURITY.md).
- myCarlos is licensed AGPL-3.0-or-later, whose text this repository's `LICENSE` held from the
  start; see [LICENSE_NOTES.md](../LICENSE_NOTES.md). The application was declared GPL-2.0-or-later
  in CARLOS, and its author relicensed it; the upstream notices are preserved.

This remains an unsigned synthetic-data evaluation. Moving repositories does not approve patient
use, signing, publication of a supported release, or any of the outstanding gates in
[the status list above](#mycarlos-synthetic-mvp-status).
