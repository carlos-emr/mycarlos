# The clinic link: myCarlos, the patient portal and CARLOS, end to end

- **Covers:** the clinic link end to end, across myCarlos, the patient portal and CARLOS.
- **For:** developers of any of the three, and reviewers.
- **Source of truth:** the code each step names, in the three repositories; where this page and the source differ, the source wins.
- **Last verified** against `main` at `929765984d0`, 8 December 2026: links, file paths and commands.

This is one account of how a patient's myCarlos is joined to their clinic and what happens over that
join: linking, the clinic's approval of the device, the clinic's keys, sending and picking up
documents, notices, stopping and removal. It says which of the three parts does each step, and
whether that step is **built** (on the main branch of its repository), **in an open pull request**,
or **not built**.

It is a map, not a contract. The contracts are:

- carlos-portal `docs/architecture/mycarlos-delivery.md`: the delivery format, the mailbox, linking,
  device requests, receipts, clinic code v1 and approval contract v2 (the single source for those);
- carlos-portal `docs/architecture/mycarlos-link-lifecycle-v1.md`: clinic key refresh, replacement
  proofs and recovery of a link whose answer was lost;
- carlos-portal pull request #103 (draft): `mycarlos-send/1`, patient to clinic.

The myCarlos side is also described, piece by piece, in [THREAT_MODEL.md](../THREAT_MODEL.md)
("Authenticated portal link implementation"), [VAULT_FORMAT.md](../VAULT_FORMAT.md) (manifest formats
5 to 7, 9, 12, 16, 17 and 20), [SECURITY_OPERATIONS.md](../SECURITY_OPERATIONS.md) ("Portal pickup",
"Tray notices"), [PRODUCT_DECISIONS.md](../PRODUCT_DECISIONS.md) and [IOS_PUSH.md](../IOS_PUSH.md). Where
this page and one of those differ, the code decides; the differences found while writing this page
are listed at the end.

**Checked against:** myCarlos `main` at `929765984d0`, carlos-portal `main` at `062a65d93c3` and CARLOS
`develop` at `f1bf613d0b5`, on 8 December 2026. Line numbers are at those commits.

## The three parts

| Part | What it is | What it holds |
|---|---|---|
| **myCarlos** | The patient's app: an encrypted vault on their own device | Per link: a fresh X25519 and Ed25519 key pair, the clinic's pinned keys, the link's state; all inside the vault. Outside it: one "waiting key" per link, for notices while locked |
| **The patient portal** (carlos-portal) | The clinic's web portal. For myCarlos it is a **mailbox**: it stores sealed copies it cannot open, and passes signed objects between the app and CARLOS | Device rows (public keys only), sealed copies until picked up, receipts until CARLOS collects them, the clinic's public key list |
| **CARLOS** | The clinic's EMR | The clinic signing key (ECDSA P-256), which signs every document sent and every approval of a device |

The portal is trusted to route, not to vouch. It can hold back or delete copies, and it can link a
device to an account, but it cannot read a copy, cannot make CARLOS send to a device CARLOS has not
approved, and cannot get a forged copy filed (the delivery contract's "What the portal can and
can't do").

## Status at a glance

| Step | myCarlos | Portal | CARLOS |
|---|---|---|---|
| 1. Link (code or QR) | Built | Built | — |
| 2. Clinic approval of the device: staff | Built (verifies) | Built | Open PR (#5292) |
| 2. Clinic approval: emailed clinic code | Built (verifies) | Built | Open PR (#5410, on #5292) |
| 2. Approval by an already linked device | Not built (the app accepts only staff and code approvals) | Routes built | Not built |
| 3. Clinic keys: published | — | Built | Built on `develop`, no screen or command (#5292 lists this) |
| 3. Clinic keys: refresh and lost-link recovery | Not built (the app never calls them) | Built | — |
| 4. Send a document (clinic to patient) | — | Built | Open PR (#5292) |
| 4. How long a copy is held (7 days today) | Not built (the app sends no hold) | Up to 90 days in open PRs (#222, #223) | Later stage |
| 5. Pick up, file, receipt | Built | Built | Open PR (#5292) |
| 6. Notices while locked (waiting key) | Built | Built (behind its switch) | — |
| 6. Push notices ("documents ready") | Built for iPhone; Android transport off by default | Built (behind its switches) | — |
| 7. Patient asks the clinic to stop sending | Not built | Not built | Open PR (#6548, on #5292) |
| 7. Patient stops checking a clinic (local) | Built | — | — |
| 8. Remove a device: in the portal | — | Built | Not built (staff removal, #5292 limit 1) |
| 8. Remove a device: from the app (Unlink) | Not built (removal is local only) | Route built | — |
| 9. Send to the clinic (patient to clinic) | Not built | Contract only (#103, draft) | Not built |

The portal and CARLOS parts are **off by default**. In myCarlos, linking is in every build, offered where the native
client can connect: see "Switches" below.

## 1. Linking

1. **The code.** The patient signs in to the portal (with its MFA) and presses "Link myCarlos"
   (`routes/mycarlos_portal.py:182`, `:264`, `:320`). The portal makes a pending link: a public
   `link_id` and a secret `code`, bound to that account and that signed-in session, valid for 10
   minutes (`mycarlos_links.py:67`) and usable once. It shows them as text and as a QR code
   (`mycarlos_qr.py`).
2. **The app reads it.** The patient types the code or scans the QR. The QR's bytes are checked
   strictly on the native side before the page fills two fields (`src-tauri/src/portal_link/qr.rs`;
   command `vault_portal_parse_link_qr`, `src-tauri/src/lib.rs:4385`). A typed code that is not one
   is refused locally, and nothing is sent.
3. **The request.** myCarlos makes a **fresh key pair for this link** and commits it to the vault
   before anything is sent, then posts the code, a device name ("myCarlos on" and the OS family
   only, editable) and the two public keys, signed by the new key (`vault_portal_link`,
   `lib.rs:4391`; portal `POST /api/mycarlos/link`, `routes/mycarlos.py:218`). Linking is offered
   only where the native HTTPS client can be used: everywhere except Android before its platform
   certificate verifier is ready (`src-tauri/src/portal_client.rs:10`).
4. **The answer.** The portal checks the body, the signature, time, request hash and replay, that
   the clinic has at least one active signing key (else `clinic_keys_missing`), and only then the
   code; every code failure is the same `link_code_invalid`. On success it records the device for
   the code's account and returns the account's `recipient_id`, the clinic's id and name, and the
   clinic's key list. myCarlos commits the linked state, with history, only after checking that
   answer.
5. **A lost answer.** If the answer never arrives, the portal has a device the app has not
   completed. The app reports the link as incomplete, never as linked. The portal's recovery route
   (`GET /api/mycarlos/link`, `routes/mycarlos.py:438`) is built; **myCarlos does not call it yet**.
   The patient can clear such attempts with "Remove all incomplete attempts"
   (`vault_portal_remove_incomplete_links`, `lib.rs:4664`).

Keys are per link, so two clinics never see the same device key id, and removing one link touches
no other. The vault history anchor a link sends (`vault_head_link`) is derived per link for the same
reason.

## 2. The clinic approves the device

A linked device is **pending** until the clinic approves it, and CARLOS sends nothing to a pending
device. A takeover of the portal or of a patient's portal account can link a device but cannot make
CARLOS send it anything.

- **The request.** myCarlos signs an approval intent and posts it
  (`POST /api/mycarlos/device-approval-requests`, `routes/mycarlos_approval.py:176`). It signs
  contract v2 (a staff request may wait a day) only when the portal lists v2
  (`GET /api/mycarlos/device-approval-versions`, `:209`); otherwise v1, ten minutes.
- **Staff approval** (`staff_first`). CARLOS reads the requests through the portal's job routes
  (`:405` onward), staff compare the device's key fingerprint and approve, and CARLOS publishes a
  challenge and an acceptance **signed with the clinic key**. **CARLOS half: open PR #5292.**
- **Clinic code** (`code`). CARLOS emails the patient a 9-digit code; the app checks the code's
  last three digits against the clinic key it pinned before sending anything (so a look-alike
  portal's request never gets the real code), then sends the first six
  (`POST /api/mycarlos/device-approvals/{request_id}/code`, `:313`). The portal stores attempts and
  never compares them; CARLOS does. **CARLOS half: open PR #5410, stacked on #5292.** Re-enrolling a
  patient whose only device is gone: open PR #6502.
- **What the app trusts.** Only a challenge and acceptance that verify against this link's pinned
  clinic keys make the device approved; the portal's status alone never does. The app accepts the
  kinds `staff_first` and `code` and nothing else (`src-tauri/src/portal_approval.rs:688`), so
  **approval by an already linked device** (`accepted_device`), for which the portal has routes
  (`:218`, `:259`), is not built in the app.

## 3. The clinic's keys

- **Published by CARLOS.** On `develop`, CARLOS keeps an explicitly provisioned catalogue of the
  clinic's public keys and a separately enabled job publishes it to the portal
  (`integration/patientportal/PortalMyCarlosKeyProvisioningService.java`,
  `PortalMyCarlosKeyPublicationService.java`; portal `PUT /internal/carlos/mycarlos/clinic-keys`,
  `internal_routes.py:2174`). **Provisioning has no screen, route or command yet**: a clinic's key
  can only be written into the database by hand (#5292, "Known limits" 3). Until a key is
  published, linking answers `clinic_keys_missing`.
- **Pinned by the app at linking.** The key list the portal returns at linking is pinned for that
  link, inside the vault. Nothing outside that portal confirms it: a patient who links to a
  look-alike portal trusts that portal's keys. The owner accepted this risk on 28 October 2026
  ([THREAT_MODEL.md](../THREAT_MODEL.md#accepted-residual-risk-clinic-keys-trusted-at-linking-28-october-2026)).
- **Changed later.** The portal's refresh route (`GET /api/mycarlos/clinic-keys`,
  `routes/mycarlos.py:445`) and the signed replacement proofs of the link lifecycle contract are
  built; **myCarlos does not call refresh yet**, so a linked device keeps the keys it linked with and
  does not learn of a later revocation (SECURITY_OPERATIONS.md says the same).

## 4. Sending a document (clinic to patient)

Staff press "Send to myCarlos" in CARLOS. CARLOS signs the PDF and a small manifest with the clinic
key and **seals one copy to each of the patient's approved devices**; the portal stores each sealed
copy (`POST /internal/carlos/patients/{demographic_no}/mycarlos/deliveries`,
`routes/mycarlos_mailbox.py:442`). **The CARLOS sender is open PR #5292** (with the send dialog,
#6127, and reading aids, #5671, stacked on it).

A copy is held at most **7 days** today. Open portal PRs #222 and #223 let the clinic hold a copy up
to 90 days and each device say how long it takes; myCarlos does not send that yet, and CARLOS keeps
sealing 7 days until its own later stage.

## 5. Picking up, filing and the receipt

- **Who asks.** Only a device the clinic approved, or one with an approval request still open, is
  asked about (`worth_asking`, `src-tauri/src/portal_pickup.rs:100`). The patient's "check" asks the
  portal (`GET /api/mycarlos/deliveries`, `routes/mycarlos_mailbox.py:228`) and downloads each copy
  (`:292`).
- **Filing.** myCarlos opens the copy with the link's key, checks the clinic's signatures against the
  pinned keys and the bindings between the copy, the manifest and the PDF, and files it as
  "From <clinic> · Verified" in one custody commit (`src-tauri/src/vault/delivery.rs`). A copy that
  fails its checks is not filed and no receipt is sent; it expires at the portal and CARLOS shows
  "not picked up".
- **The receipt** is signed by the device and sent only after that commit, from the kept record,
  byte for byte on a retry (`POST /api/mycarlos/deliveries/{delivery_id}/receipt`, `:329`). The
  portal then deletes the copy and keeps the receipt for CARLOS's delivery-sync job
  (`/internal/carlos/mycarlos/delivery-events`, `:495`, and its acknowledgement, `:518`). **CARLOS's
  reading of receipts is in #5292.**
- **Automatic collection.** With the patient's consent, myCarlos also checks by itself, within set bounds and only
  while the vault is unlocked (`src-tauri/src/document_collection.rs`, `document_collection_pickup.rs`).

## 6. Notices

There are two kinds, and neither carries a clinic, a document, a name or a count.

- **While the vault is locked: the waiting key.** A locked app cannot sign as the device (its key is
  in the vault). Each link may have a second key, kept outside the vault in the OS credential store
  (`src-tauri/src/notice_key.rs`), which can ask the portal one thing: is anything waiting? The key is
  registered while unlocked, signed by the device key
  (`POST /api/mycarlos/availability/waiting-keys`, portal `routes/mycarlos_availability.py:367`), and asks with
  its own assertion (`POST /api/mycarlos/availability/waiting`, `:433`), at most once every 120 seconds;
  the answer is yes or no, the same size either way. The desktop tray asks on a timer
  (`src-tauri/src/tray_poller.rs`); an Android background run calls the same check
  (`src-tauri/src/waiting_check.rs`). A yes shows one fixed sentence. **Built**, behind the portal's
  availability switch.
- **Push: "documents ready".** The app enrolls a push destination per link
  (`POST /api/mycarlos/availability/subscriptions`, `routes/mycarlos_availability.py:316`) and, on an
  iPhone, binds Apple's device token to it (`.../handles`, `:345`;
  `src-tauri/src/ios_push_handles.rs`). A push only says "check"; the app then checks the portal
  itself (`src-tauri/src/document_push.rs`). The portal side, including Apple push, is built behind
  its switches; the Android (Firebase) transport in `src-tauri/android-push/` is off by default.

## 7. Stopping

- **The patient stops checking a clinic, on this device.** Built
  (`vault_portal_stop_checking_link`, `lib.rs:4649`; manifest format 20): the link, its keys and its
  documents stay, the app stops asking that portal, and its notice key is given up. It is refused
  while a push destination is enrolled. **It tells neither the portal nor CARLOS anything.**
- **The patient asks the clinic to stop sending.** The CARLOS half (read the stop from the delivery
  feed, fence staged copies, refuse new sends, tell staff, audit) is **open PR #6548**, stacked on
  #5292. **The portal half and the app's half are not built**: #6548 describes what the portal
  must add to its feed.

## 8. Removing a device

- **In the portal** (the patient, under their account's linked devices;
  `routes/mycarlos_portal.py:375`). Built. The portal marks the device removed, deletes its waiting
  copies at once, revokes its waiting key and push destinations, and writes an event for CARLOS. From
  then on every request signed by that link's key gets `device_removed`, and a removed link never
  comes back: linking again makes a new link with fresh keys. A myCarlos that sees a real
  `device_removed` marks the link "clinic removed" and stops asking (format 20).
- **By staff, through CARLOS.** The portal's job route exists
  (`internal_routes.py:2253`); **a staff action in CARLOS is not built**. Until it is, a phone the
  patient removed still shows as approved in CARLOS, and a patient who loses their only phone cannot
  be approved again by staff (#5292, "Known limits" 1; re-enrolment is #6502).
- **From the app.** `vault_portal_remove_link` (`lib.rs:4635`; format 16) removes the link from the
  vault only. It is refused while the link has filed documents or a push destination. The portal's
  device self-removal route (`POST /api/mycarlos/device/remove`, `routes/mycarlos.py:515`) is built,
  but **the app does not call it**: the clinic still lists the device until it is removed in the
  portal.

## 9. Sending to the clinic (patient to clinic)

Not built anywhere. The contract, `mycarlos-send/1`, is carlos-portal draft PR #103, waiting for
the owner's review before any code: a patient sends only in answer to an upload request the clinic signed,
or at any time if the clinic turns that on; scanning is required; the message lands in the
requesting provider's inbox or the shared clinic queue.

## Switches

Everything in sections 1 to 9 is off until switched on, in each part:

- **Portal** (`carlos_patient_portal/config.py:373` to `:395`): `PATIENT_PORTAL_MYCARLOS_DELIVERY_ENABLED`
  (without it none of the routes exist), `_MAILBOX_ENABLED`, `_APPROVAL_ENABLED`,
  `_APPROVAL_CONTRACT_V2_ENABLED`, `_AVAILABILITY_ENABLED` and `_APNS_ENABLED`, all `false`.
- **CARLOS:** `patient_portal.mycarlos_delivery.enabled` and the key publication job, off.
- **myCarlos:** linking is in every build; Settings offers it where the native client can connect
  ([1. Linking](#1-linking)).

## Differences found while writing this page

Two statements in this repository that the code no longer matched were corrected together with this
page: [SECURITY_OPERATIONS.md](../SECURITY_OPERATIONS.md), "Portal pickup" (it said pickup was not
built), and [THREAT_MODEL.md](../THREAT_MODEL.md), "Authenticated portal link implementation" (it
said Android linking waits for the platform verifier to be integrated; it waits only until the
verifier is ready, `portal_client.rs:10`).

Two in carlos-portal's `docs/architecture/mycarlos-delivery.md` remain, for that repository:

- the header says "Nothing is built yet", but the mailbox, linking, approval, waiting and
  availability routes are on the portal's main;
- "Removing a device" lists "the patient from the app (Unlink)": the route is built, but the app's
  removal is local only and does not call it.

## Where each step lives in myCarlos, and testing it

| Step | Commands (`src-tauri/src/lib.rs`) | Rust files |
|---|---|---|
| Linking | `vault_portal_parse_link_qr`, `vault_scan_link_qr` (Android), `vault_portal_link`, `vault_portal_connect`, `vault_portal_remove_incomplete_links` | `portal_link.rs`, `portal_link/`, `portal_client.rs`; the QR camera is `src-tauri/android-scanner/` |
| Approval | `vault_request_device_approval`, `vault_refresh_device_approval`, `vault_restart_device_approval`, `vault_submit_approval_code` | `portal_approval.rs` |
| Pickup and filing | `vault_check_documents`, `vault_forget_refused_deliveries` ("Try again") | `portal_pickup.rs`, `portal_delivery.rs`, `signed_pdf.rs`, `reading_aid.rs`, `document_collection.rs`, `document_collection_pickup.rs`, `vault/delivery.rs` |
| Clinic key refresh (not called yet) | | `clinic_key_proofs.rs` |
| Notices: Windows tray | | `tray_poller.rs`, `tray_notices.rs`, `notice_key.rs`, `notice_store_windows.rs`; [SECURITY_OPERATIONS.md](../SECURITY_OPERATIONS.md#tray-notices-230-the-waiting-key) |
| Notices: Android, app closed (no Firebase) | `android_notices_set`, `android_notices_status`, `android_notices_check_now` | `android_notices.rs`, `worker_check.rs`, `waiting_check.rs`, `notice_store_android.rs`; [NOTICES-DESIGN.md](../src-tauri/android-trust/NOTICES-DESIGN.md) |
| Notices: iPhone push | | `ios_push.rs`, `ios_push_handles.rs`, `ios_push_native.rs`, `src-tauri/ios-push/`; [IOS_PUSH.md](../IOS_PUSH.md) |
| Notices: consent, test notice | `vault_send_test_notice` | `document_notifications.rs`, `document_push.rs` |
| Stopping and removing | `vault_portal_stop_checking_link`, `vault_portal_remove_link` | `vault.rs`; formats 16 and 20 in [VAULT_FORMAT.md](../VAULT_FORMAT.md) |

To try it without a real clinic, a FAKE loopback portal and a test certificate root let a computer, an
emulator or a real phone link to your own machine: [TESTING-DEV.md](TESTING-DEV.md#the-loopback-portal-for-trust-checks-fake-data)
and [test-pki/README.md](../test-pki/README.md).
