# The clinic link, end to end (myCarlos side)

How myCarlos links to a clinic's patient portal, gets its device approved, collects documents and tells the
patient that one is waiting, and how a link is stopped or removed. This page is a map: each step names the
command (registered in `src-tauri/src/lib.rs`), the Rust file that does the work and the document that holds the
detail. The portal's side is specified in the `carlos-emr/carlos-portal` repository
(`docs/architecture/mycarlos-link-lifecycle-v1.md`); CARLOS EMR reaches myCarlos only through the portal.

Every request goes to the HTTPS portal address the patient entered when linking, under its `/api/mycarlos/` path,
through `portal_client.rs`. The interface receives redacted summaries, never keys, packages or receipts. The risks
and the decisions behind them are in [THREAT_MODEL.md](../THREAT_MODEL.md#authenticated-portal-link-implementation-55),
including the accepted risk that clinic keys are trusted at linking.

## 1. Linking

- The patient types, or on Android scans (`vault_scan_link_qr`, `vault_portal_parse_link_qr`, the
  `src-tauri/android-scanner/` plugin), the portal address and the one-use link code the portal shows.
- `vault_portal_link` / `vault_portal_connect` → `portal_link.rs`: fresh per-link keys are made and committed to the
  vault before the code is sent; the link is saved only after the portal's answer is checked. A lost answer leaves an
  incomplete link, reported as such; `vault_portal_remove_incomplete_links` clears those.
- Vault format: link custody is manifest formats 5 to 7 ([VAULT_FORMAT.md](../VAULT_FORMAT.md#manifest-formats-57-portal-link-custody-clinic-delivery-and-approval-55)).

## 2. Device approval

- `vault_request_device_approval`, `vault_refresh_device_approval` (a read-only status check),
  `vault_restart_device_approval`, `vault_submit_approval_code` → `portal_approval.rs`.
- Only a signature from this link's pinned clinic approves the device; what the portal says is advisory. The code a
  clinic emails (clinic code v1, THREAT_MODEL DEL-07) is checked on the device before it is sent.
- Approval contract v2 is format 17 in [VAULT_FORMAT.md](../VAULT_FORMAT.md).

## 3. Collecting documents

- `vault_check_documents` → `portal_pickup.rs`: an explicit check from the open app. `document_collection.rs` and
  `document_collection_pickup.rs` add consented, bounded automatic collection while the vault is unlocked.
- Each package is checked by `portal_delivery.rs` (delivery v1) and, for a PDF CARLOS signed, `signed_pdf.rs` with
  the PDF helper; a clinician-approved reading aid by `reading_aid.rs`. Checking grants nothing: filing the document
  in the vault is a separate commit, and the receipt is sent only after that commit, with retries that survive a
  restart.
- A package that fails its checks is remembered as refused; `vault_forget_refused_deliveries` ("Try again") forgets
  a clinic's refusals so the next check downloads them again.
- `clinic_key_proofs.rs` checks a clinic's key inventory and replacement proofs. It is not used yet: clinic-key
  refresh is open work.

## Notices that a document is waiting

The patient opts in; all notices are off by default and say only that something is waiting.

| Where | How | Files and detail |
| --- | --- | --- |
| Windows (tray, vault locked) | The tray poller asks each linked clinic with a per-link notice key | `tray_poller.rs`, `tray_notices.rs`, `notice_key.rs`, `notice_store_windows.rs`; [SECURITY_OPERATIONS.md](../SECURITY_OPERATIONS.md#tray-notices-230-the-waiting-key), TESTING.md "Notices while locked in the tray" |
| Android (app closed) | A periodic WorkManager check about every hour, no Firebase | `android_notices.rs`, `worker_check.rs`, `waiting_check.rs`, `notice_store_android.rs`; [NOTICES-DESIGN.md](../src-tauri/android-trust/NOTICES-DESIGN.md) |
| iPhone (app closed) | Apple push service | `ios_push*.rs`, `src-tauri/ios-push/`; [IOS_PUSH.md](../IOS_PUSH.md) |
| Android push (evaluation only) | Firebase test transport behind the `android-push` feature | `android_push*.rs`, `src-tauri/android-push/`; [CONTRACT.md](../src-tauri/android-push/CONTRACT.md) |

`document_notifications.rs` holds the patient's consent and the push destinations; `vault_send_test_notice` shows a
fixed test notice.

## 4. Stopping and removing

- `vault_portal_stop_checking_link`: the patient stops checking a clinic; the link, its keys and the custody proof of
  its documents stay (format 20, `stoppedAtMs`).
- When a check gets the portal's `portal_device_removed` refusal, the link is marked "clinic removed" (format 20,
  `clinicRemovedAtMs`) and is never asked again.
- `vault_portal_remove_link`: removes the link, its remembered refusals, its waiting reading aids and its notices in
  one commit (format 16). It is refused while the link has any filed document (custody evidence is never dropped
  silently) or notices still enrolled. Removal is local only: the clinic may still list the device until staff
  remove it there.

## Testing it

A FAKE loopback portal and a test certificate root let you link a real or emulated phone to your own computer: see
[TESTING-DEV.md](TESTING-DEV.md#the-loopback-portal-for-trust-checks-fake-data) and
[test-pki/README.md](../test-pki/README.md).
