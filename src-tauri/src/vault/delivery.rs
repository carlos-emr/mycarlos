//! Native custody transaction. No network call is permitted while a vault lock is held.
use super::*;
use crate::portal_delivery::{self as wire, Receipt};
use crate::portal_delivery::{Custody, ReceiptOutcome};
use crate::portal_link::KeyStatus;

/// The marker file of a delivery whose signed-PDF check is under way (#655). It is named from a hash
/// of the delivery id (an id from the wire is never part of a file name) and holds no content of the
/// delivery.
#[cfg(any(not(desktop), test))]
pub(super) fn delivery_check_marker(root: &Path, delivery_id: &str) -> PathBuf {
    let digest = wire::sha256(delivery_id.as_bytes());
    root.join(format!("checking-delivery-{}", &digest[..32]))
}

/// A random token for this run of the app. With the process id it tells this process's own marker from one that a
/// dead process left, even when the system gave a new process the same id.
#[cfg(not(desktop))]
fn process_token() -> &'static str {
    static TOKEN: std::sync::OnceLock<String> = std::sync::OnceLock::new();
    TOKEN.get_or_init(|| Uuid::new_v4().to_string())
}

/// How many dead checks of one delivery are tolerated before it is refused for good. The first may only be the
/// system ending the app (memory pressure) while the check ran, so that delivery is checked once more; two in a
/// row are taken for a file that aborts the PDF reader.
#[cfg(any(not(desktop), test))]
const DEAD_CHECKS_BEFORE_REFUSAL: u32 = 2;

/// What the marker says about starting a check of one delivery.
#[cfg(any(not(desktop), test))]
#[derive(Debug, PartialEq, Eq)]
pub(super) enum DeliveryCheckStart {
    /// Go ahead: the marker is written; remove it when the check is over.
    Go(PathBuf),
    /// Two checks of this delivery died: refuse it for good (the marker is removed).
    GiveUp,
    /// A check of this delivery is still running in this process: decide nothing.
    HereNow,
    /// The marker could not be written: decide nothing, try later.
    CannotMark,
}

/// Looks at the marker of a delivery, and writes one for the check about to start (only on a phone, where the
/// PDF reader runs in the app's own process and a panic in a release build ends the app; a computer's check runs
/// in a confined child that cannot). The portal keeps its copy until our receipt, so without this a file that
/// aborts the reader would end the app again at every unlock until the delivery expires.
#[cfg(not(desktop))]
pub(super) fn begin_delivery_check(root: &Path, delivery_id: &str) -> DeliveryCheckStart {
    let me = format!("process={}:{}", std::process::id(), process_token());
    begin_delivery_check_as(root, delivery_id, &me)
}

/// `begin_delivery_check` for a named process, so the tests can act as two.
#[cfg(any(not(desktop), test))]
fn begin_delivery_check_as(root: &Path, delivery_id: &str, me: &str) -> DeliveryCheckStart {
    let marker = delivery_check_marker(root, delivery_id);
    let mut attempts = 1;
    if fs::symlink_metadata(&marker).is_ok() {
        let text = fs::read_to_string(&marker).unwrap_or_default();
        if text.lines().any(|line| line == me) {
            return DeliveryCheckStart::HereNow;
        }
        // Left by a process that died inside the check. A marker that cannot be read counts as one dead check.
        let dead = text
            .lines()
            .find_map(|line| line.strip_prefix("attempts="))
            .and_then(|n| n.parse::<u32>().ok())
            .unwrap_or(1);
        if dead >= DEAD_CHECKS_BEFORE_REFUSAL {
            let _ = remove_owned_file(&marker, Removable::DeliveryCheckMarker);
            return DeliveryCheckStart::GiveUp;
        }
        attempts = dead + 1;
    }
    let content = format!("checking delivery\n{me}\nattempts={attempts}\n");
    match atomic_bytes(&marker, content.as_bytes()) {
        Ok(()) => DeliveryCheckStart::Go(marker),
        Err(_) => DeliveryCheckStart::CannotMark,
    }
}

#[cfg(desktop)]
impl VaultStore {
    /// Only a freshly committed local custody record, never a renderer count or remote hint.
    pub(crate) fn notify_local_arrival(&self, record_id: Uuid, link: &StoredLink, session: u64) {
        self.notify_local_arrival_controlled(record_id, link, session, &|| false)
    }

    pub(crate) fn notify_local_arrival_controlled(
        &self,
        record_id: Uuid,
        link: &StoredLink,
        session: u64,
        stop: &dyn Fn() -> bool,
    ) {
        let Some(runtime) = self.notifications.get() else {
            return;
        };
        let current = || {
            if stop() {
                return None;
            }
            let guard = self.session();
            let open = guard.as_ref()?;
            if self.portal_link_ticket() != session
                || open.recovery.is_some()
                || !link.is_held_in(&open.manifest.portal_links)
            {
                return None;
            }
            let record = open.manifest.readable_record(record_id)?;
            if record.delivery.as_ref()?.link_id != link.id
                || !valid_custody(record, &open.manifest.portal_links)
            {
                return None;
            }
            let custody = record.delivery.as_ref()?;
            Some((
                open.manifest.vault_id,
                custody.outer.delivery_id.clone(),
                link.keys.device_key_id(),
            ))
        };
        let Some((vault, delivery, device)) = current() else {
            return;
        };
        // Do not hold the vault lock across filesystem or OS API calls. A later unlink/lock can
        // still race OS acceptance; this generic notice is not instantly recallable or a grant.
        runtime.arrived(vault, link.id, &device, &delivery, record_id, || {
            current().is_some_and(|now| now == (vault, delivery.clone(), device.clone()))
        });
    }
}

/// Whether a delivery's patient is this person, by the one rule filing uses (#340): the
/// clinic's birth date equals theirs, and the clinic's name equals their full name **or one of
/// their previous full names** (#297: a changed name). Exact string equality on both, never
/// fuzzy: a document is filed under a person only when this holds for exactly one person, or
/// the patient chooses.
pub(super) fn matches_patient(profile: &PatientProfile, name: &str, birth_date: &str) -> bool {
    profile.birth_date.as_deref() == Some(birth_date)
        && (profile
            .full_name
            .as_deref()
            .is_some_and(|full| same_name(full, name))
            || profile
                .previous_full_names
                .as_ref()
                .is_some_and(|names| names.iter().any(|previous| same_name(previous, name))))
}

/// Two names are the same when their trimmed Unicode NFC forms are equal (an accent typed as one
/// character or as two is one name), so that look-alike duplicates are two matches, which
/// leave the document in Shared with me, never a silent pick between them. Case and spelling are
/// never folded.
fn same_name(a: &str, b: &str) -> bool {
    a.trim().nfc().eq(b.trim().nfc())
}

pub(super) fn valid_custody(record: &StoredRecord, links: &[StoredLink]) -> bool {
    let Some(c) = &record.delivery else {
        return true;
    };
    let Some(link) = links.iter().find(|l| l.id == c.link_id) else {
        return false;
    };
    let Some(clinic) = &link.clinic else {
        return false;
    };
    let Some(original) = &record.original_pdf else {
        return false;
    };
    if c.outer.validate().is_err()
        || c.outer.recipient_id != clinic.recipient_id
        || c.outer.device_key_id != link.keys.device_key_id()
        || c.manifest.clinic_id != clinic.clinic_id
        || c.manifest.delivery_id != c.outer.delivery_id
        || c.manifest.recipient_id != c.outer.recipient_id
        || c.manifest.device_key_id != c.outer.device_key_id
        || c.manifest.document.sha256 != original.sha256
        || c.manifest.document.size != original.plaintext_size
        || !wire::service_date(&c.manifest.document.service_date)
        || c.pdf_document_id.is_empty()
        || c.pdf_document_id.len() > 128
        || c.pdf_version == 0
    {
        return false;
    }
    let Ok((payload, _)) = wire::split_compact(&c.manifest_compact, 16 * 1024) else {
        return false;
    };
    if serde_json::from_slice::<wire::Manifest>(&payload)
        .ok()
        .as_ref()
        != Some(&c.manifest)
    {
        return false;
    }
    let Some(head) = wire::head_bytes(&c.anchor_head) else {
        return false;
    };
    let Ok(anchor) = link.keys.anchor(&head) else {
        return false;
    };
    let Ok((payload, signature)) = wire::split_compact(&c.receipt, 4096) else {
        return false;
    };
    let Ok(receipt) = serde_json::from_slice::<Receipt>(&payload) else {
        return false;
    };
    use ed25519_dalek::{Signature, Verifier, VerifyingKey};
    let (_, public) = link.keys.public();
    let Ok(key) = VerifyingKey::from_bytes(&public) else {
        return false;
    };
    let Ok(signature) = Signature::from_slice(&signature) else {
        return false;
    };
    key.verify(&payload, &signature).is_ok()
        && receipt.aud == "carlos-delivery-receipt"
        && receipt.typ == "mycarlos-delivery-receipt"
        && receipt.delivery_id == c.outer.delivery_id
        && receipt.device_key_id == c.outer.device_key_id
        && receipt.recipient_id == c.outer.recipient_id
        && receipt.ciphertext_sha256 == c.outer.ciphertext_sha256
        && receipt.document_sha256 == original.sha256
        && receipt.vault_head_link == anchor
        && receipt.jti.get_version_num() == 4
        && receipt.picked_up_at == c.checked_at_ms / 1000
}

/// A kept reading aid is checked again every time the manifest is read: it belongs to a
/// delivered original of the same clinic link, names that original and its PDF hash, and its
/// signed manifest, JSON hash and kept receipt all agree.
pub(super) fn valid_aid_custody(record: &StoredRecord, links: &[StoredLink]) -> bool {
    use serde_json::Value;
    let Some(a) = &record.reading_aid else {
        return true;
    };
    let (Some(c), Some(original)) = (&record.delivery, &record.original_pdf) else {
        return false;
    };
    let Some(link) = links.iter().find(|l| l.id == a.link_id) else {
        return false;
    };
    let Some(clinic) = &link.clinic else {
        return false;
    };
    if a.link_id != c.link_id
        || a.outer.validate().is_err()
        || a.outer.kind.as_deref() != Some("reading-aid/1")
        || a.outer.delivery_id == c.outer.delivery_id
        || a.outer.recipient_id != clinic.recipient_id
        || a.outer.device_key_id != link.keys.device_key_id()
        || a.json.is_empty()
        || a.json.len() > 64 * 1024
    {
        return false;
    }
    let Ok((payload, _)) = wire::split_compact(&a.manifest_compact, 16 * 1024) else {
        return false;
    };
    let Ok(m) = serde_json::from_slice::<Value>(&payload) else {
        return false;
    };
    let text = |path: &str| m.pointer(path).and_then(Value::as_str);
    if text("/delivery_id") != Some(a.outer.delivery_id.as_str())
        || text("/clinic_id") != Some(clinic.clinic_id.as_str())
        || text("/recipient_id") != Some(a.outer.recipient_id.as_str())
        || text("/device_key_id") != Some(a.outer.device_key_id.as_str())
        || text("/pair/original_delivery_id") != Some(c.outer.delivery_id.as_str())
        || text("/pair/original_document_sha256") != Some(original.sha256.as_str())
        || text("/reading_aid/sha256") != Some(wire::sha256(a.json.as_bytes()).as_str())
        || m.pointer("/reading_aid/size").and_then(Value::as_u64) != Some(a.json.len() as u64)
        || m.pointer("/created_at").and_then(Value::as_u64) != Some(c.manifest.created_at)
        || m.pointer("/expires_at").and_then(Value::as_u64) != Some(c.manifest.expires_at)
    {
        return false;
    }
    let Some(head) = wire::head_bytes(&a.anchor_head) else {
        return false;
    };
    let Ok(anchor) = link.keys.anchor(&head) else {
        return false;
    };
    let Ok((payload, signature)) = wire::split_compact(&a.receipt, 4096) else {
        return false;
    };
    let Ok(receipt) = serde_json::from_slice::<Receipt>(&payload) else {
        return false;
    };
    use ed25519_dalek::{Signature, Verifier, VerifyingKey};
    let (_, public) = link.keys.public();
    let Ok(key) = VerifyingKey::from_bytes(&public) else {
        return false;
    };
    let Ok(signature) = Signature::from_slice(&signature) else {
        return false;
    };
    key.verify(&payload, &signature).is_ok()
        && receipt.aud == "carlos-delivery-receipt"
        && receipt.typ == "mycarlos-delivery-receipt"
        && receipt.delivery_id == a.outer.delivery_id
        && receipt.device_key_id == a.outer.device_key_id
        && receipt.recipient_id == a.outer.recipient_id
        && receipt.ciphertext_sha256 == a.outer.ciphertext_sha256
        && receipt.document_sha256 == wire::sha256(a.json.as_bytes())
        && receipt.vault_head_link == anchor
        && receipt.jti.get_version_num() == 4
        && receipt.picked_up_at == a.checked_at_ms / 1000
}

/// Kept waiting aids are checked again on every manifest read: a known clinic link, a reading-aid
/// outer record, the contract's size limits, a manifest whose claims name this delivery and the
/// JSON's hash, and an ID that no filed delivery or other kept aid uses.
pub(super) fn valid_waiting_aids<'a>(
    waiting: &'a [crate::portal_delivery::WaitingAid],
    links: &[StoredLink],
    ids: &mut HashSet<(Uuid, &'a str)>,
) -> bool {
    use serde_json::Value;
    if waiting.len() > crate::portal_delivery::MAX_WAITING_AIDS {
        return false;
    }
    for w in waiting {
        let Some(link) = links.iter().find(|l| l.id == w.link_id) else {
            return false;
        };
        let Some(clinic) = &link.clinic else {
            return false;
        };
        if !ids.insert((w.link_id, w.outer.delivery_id.as_str()))
            || w.outer.validate().is_err()
            || w.outer.kind.as_deref() != Some("reading-aid/1")
            || w.outer.size > 1024 * 1024
            || w.outer.recipient_id != clinic.recipient_id
            || w.outer.device_key_id != link.keys.device_key_id()
            || w.json.is_empty()
            || w.json.len() > 64 * 1024
        {
            return false;
        }
        let Ok((payload, _)) = wire::split_compact(&w.manifest_compact, 16 * 1024) else {
            return false;
        };
        let Ok(m) = serde_json::from_slice::<Value>(&payload) else {
            return false;
        };
        let text = |path: &str| m.pointer(path).and_then(Value::as_str);
        if text("/delivery_id") != Some(w.outer.delivery_id.as_str())
            || text("/clinic_id") != Some(clinic.clinic_id.as_str())
            || text("/recipient_id") != Some(w.outer.recipient_id.as_str())
            || text("/device_key_id") != Some(w.outer.device_key_id.as_str())
            || text("/reading_aid/sha256") != Some(wire::sha256(w.json.as_bytes()).as_str())
            || m.pointer("/reading_aid/size").and_then(Value::as_u64) != Some(w.json.len() as u64)
        {
            return false;
        }
    }
    true
}

/// What offering a downloaded aid copy to the vault did.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum AidFiling {
    /// Filed on its original, with a receipt waiting to be sent.
    Filed,
    /// Filed in place of an earlier-reviewed aid for the same original.
    Replaced,
    /// The same copy was filed before; its kept receipt is sent from the vault.
    AlreadyFiled,
    /// Verified and kept, with no receipt, until its original is filed.
    Waiting,
    /// Not filed: an earlier or equal review than the held aid. The signed receipt tells the
    /// portal to stop offering it; it is sent once and not kept.
    NotFiled(String),
}

/// The outcome of looking again at the aids kept waiting for one link.
#[derive(Default)]
pub(crate) struct WaitingRecheck {
    pub filed: usize,
    pub refused: usize,
    /// (delivery ID, signed receipt) of aids not filed because the held aid is newer.
    pub not_filed: Vec<(String, String)>,
}

/// One link's unsettled receipts: the ones whose documents still read back,
/// and how many were skipped because a document the vault still shows is
/// damaged.
#[derive(Default)]
pub(crate) struct PendingReceipts {
    pub ready: Vec<Custody>,
    /// Receipts of filed reading aids; they wait on the same readable original.
    pub ready_aids: Vec<crate::portal_delivery::AidCustody>,
    pub damaged: usize,
    pub budget_deferred: bool,
    pub manual_required: bool,
}

pub(super) fn verified_clinic(record: &StoredRecord, links: &[StoredLink]) -> Option<String> {
    // A record that arrived in a profile handover has no link of its own to read.
    let Some(c) = record.delivery.as_ref() else {
        return super::carried::verified_clinic(record, links);
    };
    let link = links.iter().find(|l| l.id == c.link_id)?;
    let clinic = link.clinic.as_ref()?;
    clinic
        .clinic_keys
        .iter()
        .any(|k| k.kid == c.manifest.kid && k.status == KeyStatus::Active)
        .then(|| clinic.clinic_name.clone())
}

/// The clinic a document came from, for the library's search, filter and status line.
pub(super) struct ClinicView {
    /// The clinic's id and name as the LINK of this vault that checked the document has them.
    pub id: String,
    pub name: String,
    /// The key that signed the document is marked Revoked in that link's key list. Nothing in the
    /// app sets a key Revoked yet (the key refresh is not built); the stored status is read as it is.
    pub key_revoked: bool,
}

/// The status the link's own key list gives the key with this id, `None` when the list does not
/// hold it. Only the signing key's own entry counts: a replacement edge (key refresh, not built
/// yet) never deactivates a predecessor or a successor, and each key is revoked on its own.
pub(super) fn key_status(
    clinic: &crate::portal_link::LinkedClinic,
    kid: &str,
) -> Option<KeyStatus> {
    clinic
        .clinic_keys
        .iter()
        .find(|k| k.kid == kid)
        .map(|k| k.status)
}

/// The address of the portal a document came through (#707), from the link of this vault that
/// checked it: a link with documents in its custody is never removed, and a stopped link keeps its
/// address. `None` for a manual import and for a handover's record, whose link is not in this
/// vault: another link's address would be a claim this vault cannot back.
pub(super) fn portal_host(record: &StoredRecord, links: &[StoredLink]) -> Option<String> {
    let c = record.delivery.as_ref()?;
    let link = links.iter().find(|l| l.id == c.link_id)?;
    crate::portal_link::display_host(&link.portal_base)
}

/// What the library says of a document's clinic, whether or not it is Verified now. `None` when
/// no link of this vault backs it (so a handover file's own claim is never a clinic here).
pub(super) fn clinic_view(record: &StoredRecord, links: &[StoredLink]) -> Option<ClinicView> {
    let Some(c) = record.delivery.as_ref() else {
        return super::carried::clinic_view(record, links);
    };
    let clinic = links.iter().find(|l| l.id == c.link_id)?.clinic.as_ref()?;
    Some(ClinicView {
        id: clinic.clinic_id.clone(),
        name: clinic.clinic_name.clone(),
        key_revoked: key_status(clinic, &c.manifest.kid) == Some(KeyStatus::Revoked),
    })
}

/// How far one clinic code request has got in this run of the app (clinic
/// code v1). Never the code itself.
#[derive(Clone, Copy, Default)]
pub(super) struct CodeProgress {
    /// Codes typed that did not match this clinic. None of them was sent.
    mismatches: u8,
    /// The portal took a code; the clinic has yet to answer.
    pub(super) submitted: bool,
    /// No more codes are taken for this request.
    pub(super) locked: bool,
}

/// After this many codes that do not match the clinic, a request takes no
/// more (clinic code v1).
const MAX_CODE_MISMATCHES: u8 = 5;

/// The longest a refusal is remembered: a delivery's 7 days and the day's
/// grace after its expiry (#143).
const MAX_REFUSAL_SECONDS: u64 = 8 * 86_400;

/// How checking a downloaded delivery ended, when it was not filed.
enum Received {
    /// The delivery was refused. `definite` when it failed its checks; not
    /// when they could not be made (#143).
    Refused { definite: bool },
    /// Anything else, as before.
    Failed(VaultError),
}

/// A refusal from filing (a saved delivery with another hash, an original
/// PDF that does not match its manifest) is the document's own.
impl From<VaultError> for Received {
    fn from(error: VaultError) -> Self {
        match error {
            VaultError::PickupRefused => Received::Refused { definite: true },
            error => Received::Failed(error),
        }
    }
}

impl VaultStore {
    /// Reserve portal work without queuing it behind another session's HTTP.
    /// Linking and approval requests take the same guard as document checks
    /// (`CheckLease`); local reads and the short vault commits remain
    /// independent of it.
    pub(super) fn start_portal_work(
        &self,
    ) -> Result<crate::document_collection::CheckLease<'_>, VaultError> {
        crate::document_collection::CheckLease::try_acquire(&self.portal_check_running)
            .ok_or(VaultError::Portal(portal_link::LinkError::Busy))
    }

    pub(crate) fn check_documents(
        &self,
        session: u64,
    ) -> Result<crate::portal_pickup::CheckResult, VaultError> {
        self.check_documents_using(session, Instant::now, || {
            std::thread::sleep(Duration::from_millis(20))
        })
    }

    /// `check_documents` with its clock and its wait between tries given, so a test can drive the
    /// shared-admission wait (up to 10 s, then `DocumentCheckBusy`) without sleeping.
    pub(super) fn check_documents_using(
        &self,
        session: u64,
        now: impl Fn() -> Instant,
        pause: impl FnMut(),
    ) -> Result<crate::portal_pickup::CheckResult, VaultError> {
        let _running = self
            .collection
            .manual_acquire(&self.portal_check_running, now, pause)
            .ok_or(VaultError::DocumentCheckBusy)?;
        let result = crate::portal_pickup::check(self, session);
        if result.as_ref().is_ok_and(|r| r.issues.is_empty()) {
            if let Ok(mut cache) = self.collection_resume.lock() {
                *cache = None;
                self.collection.set_paused(false);
            }
        }
        result
    }

    /// A snapshot is cloned under the lock, used for HTTP/parsing outside it,
    /// then compared again under the commit lock. Locking cancels old tickets.
    pub(crate) fn delivery_links(&self, session: u64) -> Result<Vec<StoredLink>, VaultError> {
        if !crate::portal_client::available() {
            return Err(VaultError::Portal(portal_link::LinkError::Unavailable));
        }
        if self.portal_link_ticket() != session {
            return Err(VaultError::Cancelled);
        }
        let guard = self.session();
        let open = guard.as_ref().ok_or(VaultError::Locked)?;
        if open.recovery.is_some() {
            return Err(VaultError::RecoveryMode);
        }
        Ok(open
            .manifest
            .portal_links
            .iter()
            .filter(|l| l.clinic.is_some())
            .cloned()
            .collect())
    }
    pub(crate) fn delivery_anchor(
        &self,
        link: &StoredLink,
        session: u64,
    ) -> Result<String, VaultError> {
        let guard = self.session();
        let open = guard.as_ref().ok_or(VaultError::Locked)?;
        if open.recovery.is_some() {
            return Err(VaultError::RecoveryMode);
        }
        if self.portal_link_ticket() != session {
            return Err(VaultError::Cancelled);
        }
        if !link.is_held_in(&open.manifest.portal_links) {
            return Err(VaultError::Invalid);
        }
        let head = wire::head_bytes(&open.manifest.history.head).ok_or(VaultError::Corrupt)?;
        link.keys.anchor(&head).map_err(VaultError::Portal)
    }
    #[cfg(test)]
    pub(crate) fn pending_receipts(
        &self,
        link: &StoredLink,
        session: u64,
    ) -> Result<Vec<Custody>, VaultError> {
        Ok(self.pending_receipts_checked(link, session)?.ready)
    }
    /// Unsettled receipts for one link. A record whose saved objects no longer
    /// read back (damaged or missing) is not returned: it is never
    /// acknowledged, and it does not stop the other records or clinics from
    /// being checked. It is counted in `damaged` while the vault still shows
    /// it; once the patient has removed it as damaged it is held without
    /// being counted, and if its file comes back intact its receipt is ready
    /// again.
    pub(crate) fn pending_receipts_checked(
        &self,
        link: &StoredLink,
        session: u64,
    ) -> Result<PendingReceipts, VaultError> {
        let guard = self.session();
        let open = guard.as_ref().ok_or(VaultError::Locked)?;
        if self.portal_link_ticket() != session {
            return Err(VaultError::Cancelled);
        }
        if open.recovery.is_some() {
            return Err(VaultError::RecoveryMode);
        }
        if !link.is_held_in(&open.manifest.portal_links) {
            return Err(VaultError::Invalid);
        }
        let keys = derive_keys(open.manifest.vault_id, &open.master_key)?;
        let mut pending = PendingReceipts::default();
        for record in &open.manifest.records {
            let owes_receipt = record
                .delivery
                .as_ref()
                .is_some_and(|c| c.link_id == link.id && c.receipt_outcome.is_none());
            let aid_owes_receipt = record
                .reading_aid
                .as_ref()
                .is_some_and(|a| a.link_id == link.id && a.receipt_outcome.is_none());
            if !owes_receipt && !aid_owes_receipt {
                continue;
            }
            // A restored/damaged object must never be acknowledged merely
            // because its metadata and old receipt are still readable. An aid is
            // acknowledged only while its original reads back too.
            let readable = record.objects().try_for_each(|object| {
                read_object_ref(
                    &self.root.join("objects").join(object.object_name),
                    open.manifest.vault_id,
                    &keys,
                    object,
                    io::sink(),
                )
            });
            match readable {
                Ok(()) => {
                    if let Some(c) = record.delivery.as_ref().filter(|_| owes_receipt) {
                        pending.ready.push(c.clone());
                    }
                    if let Some(a) = record.reading_aid.as_ref().filter(|_| aid_owes_receipt) {
                        pending.ready_aids.push(a.clone());
                    }
                }
                // Damage stays until the patient restores a good copy;
                // a failed read that a retry can get past still stops.
                Err(VaultError::Corrupt) => {
                    if object_required(record) {
                        pending.damaged += usize::from(owes_receipt || aid_owes_receipt);
                    }
                }
                Err(error) => return Err(error),
            }
        }
        Ok(pending)
    }
    /// Automatic path: every raw metadata entry is charged before inspection.
    /// Direct Vec indexing is bounded even with a long nonpending prefix.
    pub(crate) fn pending_receipts_controlled(
        &self,
        link: &StoredLink,
        session: u64,
        control: &crate::document_collection::CycleControl,
        cursor: &mut crate::document_collection::ScanCursor,
    ) -> Result<PendingReceipts, VaultError> {
        if control.stopped() || self.portal_link_ticket() != session {
            return Err(VaultError::Cancelled);
        }
        let guard = self.session();
        let open = guard.as_ref().ok_or(VaultError::Locked)?;
        if open.recovery.is_some() {
            return Err(VaultError::RecoveryMode);
        }
        if !link.is_held_in(&open.manifest.portal_links) {
            return Err(VaultError::Invalid);
        }
        let keys = derive_keys(open.manifest.vault_id, &open.master_key)?;
        let mut pending = PendingReceipts::default();
        let mut window = cursor.window(open.manifest.records.len());
        while let Some(index) = window.next(control) {
            if self.portal_link_ticket() != session {
                control.session_changed();
                return Err(VaultError::Cancelled);
            }
            let record = &open.manifest.records[index];
            let Some(c) = &record.delivery else {
                continue;
            };
            if c.link_id != link.id || c.receipt_outcome.is_some() {
                continue;
            }
            if !control.candidate() {
                window.defer(index);
                break;
            }
            let physical_before = control.physical_read_bytes();
            let readable = record.objects().try_for_each(|object| {
                read_object_ref_controlled(
                    &self.root.join("objects").join(object.object_name),
                    open.manifest.vault_id,
                    &keys,
                    object,
                    io::sink(),
                    Some(control),
                )
            });
            // Preserve interruption before the damage classifier. A record that
            // merely lacks residual budget must lead the next fresh cycle.
            if self.portal_link_ticket() != session {
                return Err(VaultError::Cancelled);
            }
            if control.reason() == Some(crate::document_collection::StopReason::Budget) {
                if physical_before == 0 {
                    // This item exhausted a FRESH40MiB allowance. Pause only its
                    // link for explicit manual review rather than pinning all
                    // later records/clinics behind an impossible automatic read.
                    pending.manual_required = true;
                } else {
                    window.defer(index);
                    pending.budget_deferred = true;
                }
                return Ok(pending);
            }
            if control.stopped() {
                return Err(VaultError::Cancelled);
            }
            match readable {
                Ok(()) => {
                    pending.ready.push(c.clone());
                    break;
                }
                Err(VaultError::Corrupt) => {
                    if object_required(record) {
                        pending.damaged += 1;
                    }
                }
                Err(error) => return Err(error),
            }
        }
        Ok(pending)
    }

    pub(crate) fn settle_receipt(
        &self,
        link: &StoredLink,
        c: &Custody,
        outcome: ReceiptOutcome,
        session: u64,
    ) -> Result<(), VaultError> {
        self.settle_receipt_controlled(link, c, outcome, session, &|| false)
    }

    pub(crate) fn settle_receipt_controlled(
        &self,
        link: &StoredLink,
        c: &Custody,
        outcome: ReceiptOutcome,
        session: u64,
        stop: &dyn Fn() -> bool,
    ) -> Result<(), VaultError> {
        self.mutate_recorded(|manifest, entries| {
            if stop() || self.portal_link_ticket() != session {
                return Err(VaultError::Cancelled);
            }
            if !link.is_held_in(&manifest.portal_links) {
                return Err(VaultError::Invalid);
            }
            let record = manifest
                .records
                .iter_mut()
                .find(|r| {
                    r.delivery.as_ref().is_some_and(|d| {
                        d.link_id == link.id && d.outer.delivery_id == c.outer.delivery_id
                    })
                })
                .ok_or(VaultError::NotFound)?;
            let saved = record.delivery.as_mut().ok_or(VaultError::Corrupt)?;
            if saved.receipt != c.receipt {
                return Err(VaultError::Corrupt);
            }
            if saved.receipt_outcome.is_none() {
                saved.receipt_outcome = Some(outcome);
                let mut entry =
                    HistoryEntry::new(HistoryEvent::DeliveryReceiptSettled, crate::now_ms());
                entry.record_id = Some(record.id);
                entry.portal_link_id = Some(link.id);
                entry.delivery_id = Some(c.outer.delivery_id.clone());
                entry.ciphertext_sha256 = Some(c.outer.ciphertext_sha256.clone());
                entry.how = Some(
                    match outcome {
                        ReceiptOutcome::PickedUp => "picked_up",
                        ReceiptOutcome::Gone => "delivery_not_found",
                    }
                    .into(),
                );
                entries.push(entry);
            }
            if stop() {
                return Err(VaultError::Cancelled);
            }
            Ok(())
        })
    }
    /// What the device holds for this link, by delivery ID, for the reading-aid checks.
    fn aid_pair_state(manifest: &Manifest, link: &StoredLink) -> crate::reading_aid::PairState {
        let mut state = crate::reading_aid::PairState::default();
        for record in &manifest.records {
            if let Some(c) = record.delivery.as_ref().filter(|c| c.link_id == link.id) {
                state.filed_originals.insert(
                    c.outer.delivery_id.clone(),
                    crate::reading_aid::FiledOriginal {
                        ciphertext_sha256: c.outer.ciphertext_sha256.clone(),
                        document_sha256: c.manifest.document.sha256.clone(),
                        created_at: c.manifest.created_at,
                        expires_at: c.manifest.expires_at,
                    },
                );
            }
            if let Some(a) = record.reading_aid.as_ref().filter(|a| a.link_id == link.id) {
                state.filed_aids.insert(
                    a.outer.delivery_id.clone(),
                    a.outer.ciphertext_sha256.clone(),
                );
            }
        }
        for w in manifest
            .waiting_aids
            .iter()
            .filter(|w| w.link_id == link.id)
        {
            state.waiting_aids.insert(
                w.outer.delivery_id.clone(),
                w.outer.ciphertext_sha256.clone(),
            );
        }
        state
    }

    /// What the listing alone says about an aid (contract, step 12): a copy already kept or filed
    /// under its ID and hash is not downloaded again; a different hash under a known ID is replayed.
    pub(crate) fn aid_listed(
        &self,
        outer: &wire::Outer,
        link: &StoredLink,
        session: u64,
    ) -> Result<crate::reading_aid::Listed, VaultError> {
        let guard = self.session();
        let unlocked = guard.as_ref().ok_or(VaultError::Locked)?;
        if self.portal_link_ticket() != session {
            return Err(VaultError::Cancelled);
        }
        if !link.is_held_in(&unlocked.manifest.portal_links) {
            return Err(VaultError::Invalid);
        }
        Ok(crate::reading_aid::listed(
            outer,
            &Self::aid_pair_state(&unlocked.manifest, link),
        ))
    }

    /// Check a downloaded reading-aid copy. When its original is filed with the same PDF and
    /// lifetime it is kept on that record with a signed receipt; when the original is not filed
    /// yet it is kept waiting by its ID and hash, with no receipt, and checked again after each
    /// original is filed. A second aid for an original that already holds one is judged by its
    /// signed review time (see `file_or_refuse`).
    pub(crate) fn receive_aid(
        &self,
        outer: &wire::Outer,
        sealed: &[u8],
        link: &StoredLink,
        session: u64,
    ) -> Result<AidFiling, VaultError> {
        self.receive_aid_at(outer, sealed, link, session, crate::now_ms())
    }

    fn receive_aid_at(
        &self,
        outer: &wire::Outer,
        sealed: &[u8],
        link: &StoredLink,
        session: u64,
        now: u64,
    ) -> Result<AidFiling, VaultError> {
        use crate::reading_aid::{self as aid, Outcome};
        let mut guard = self.session();
        let unlocked = guard.as_mut().ok_or(VaultError::Locked)?;
        if self.portal_link_ticket() != session {
            return Err(VaultError::Cancelled);
        }
        if unlocked.recovery.is_some() {
            return Err(VaultError::RecoveryMode);
        }
        if !link.is_held_in(&unlocked.manifest.portal_links) {
            return Err(VaultError::Invalid);
        }
        let others = unlocked
            .manifest
            .portal_links
            .iter()
            .filter(|l| l.id != link.id)
            .filter_map(|l| l.clinic.as_ref())
            .flat_map(|c| c.clinic_keys.iter().map(|k| k.kid.clone()))
            .collect::<Vec<_>>();
        let state = Self::aid_pair_state(&unlocked.manifest, link);
        let opened = aid::open(outer, sealed, link, &others, &state, now / 1000)
            .map_err(|_| VaultError::PickupRefused)?;
        let json =
            String::from_utf8(opened.json.to_vec()).map_err(|_| VaultError::PickupRefused)?;
        match opened.outcome {
            Outcome::AlreadyFiled => Ok(AidFiling::AlreadyFiled),
            Outcome::WaitingForOriginal => {
                self.keep_waiting(
                    unlocked,
                    link,
                    outer,
                    opened.manifest_compact,
                    json,
                    now,
                    session,
                )?;
                Ok(AidFiling::Waiting)
            }
            Outcome::File => self.file_or_refuse(
                unlocked,
                link,
                outer,
                opened.manifest,
                opened.manifest_compact,
                json,
                now,
                session,
            ),
        }
    }

    /// Commits a manifest that changes no history (a kept waiting aid, or one forgotten).
    fn commit_plain(
        &self,
        unlocked: &mut UnlockedVault,
        next: Manifest,
        session: u64,
    ) -> Result<(), VaultError> {
        if self.portal_link_ticket() != session {
            return Err(VaultError::Cancelled);
        }
        let redundant = commit_manifest_redundant(
            &self.root,
            &unlocked.master_key,
            &mut unlocked.manifest,
            next,
            || Ok(()),
        )?;
        unlocked.recovery = (!redundant).then_some(RecoveryReason::WriteFailed);
        if redundant {
            Ok(())
        } else {
            Err(VaultError::RecoveryMode)
        }
    }

    /// Keeps a verified aid whose original is not filed (contract, step 12). A vault already
    /// holding `MAX_WAITING_AIDS` keeps no more: the extra aid is simply downloaded again.
    #[allow(clippy::too_many_arguments)]
    fn keep_waiting(
        &self,
        unlocked: &mut UnlockedVault,
        link: &StoredLink,
        outer: &wire::Outer,
        manifest_compact: String,
        json: String,
        now: u64,
        session: u64,
    ) -> Result<(), VaultError> {
        let kept = &unlocked.manifest.waiting_aids;
        if kept.len() >= wire::MAX_WAITING_AIDS
            || kept
                .iter()
                .any(|w| w.link_id == link.id && w.outer.delivery_id == outer.delivery_id)
        {
            return Ok(());
        }
        let mut next = unlocked.manifest.clone();
        next.waiting_aids.push(wire::WaitingAid {
            link_id: link.id,
            outer: outer.clone(),
            manifest_compact,
            json,
            kept_at_ms: now,
        });
        self.commit_plain(unlocked, next, session)
    }

    fn forget_waiting(
        &self,
        unlocked: &mut UnlockedVault,
        link: &StoredLink,
        delivery_id: &str,
        session: u64,
    ) -> Result<(), VaultError> {
        let mut next = unlocked.manifest.clone();
        next.waiting_aids
            .retain(|w| !(w.link_id == link.id && w.outer.delivery_id == delivery_id));
        if next.waiting_aids.len() == unlocked.manifest.waiting_aids.len() {
            return Ok(());
        }
        self.commit_plain(unlocked, next, session)
    }

    /// After the originals of a check are filed: look again at the aids kept waiting for this
    /// link. One whose original is now filed is filed; one past its expiry (and the device's 24 h
    /// skew) is deleted silently; one that no longer fits its original, or was replayed, is
    /// dropped and counted as refused.
    pub(crate) fn recheck_waiting_aids(
        &self,
        link: &StoredLink,
        session: u64,
    ) -> Result<WaitingRecheck, VaultError> {
        self.recheck_waiting_aids_at(link, session, crate::now_ms())
    }

    fn recheck_waiting_aids_at(
        &self,
        link: &StoredLink,
        session: u64,
        now: u64,
    ) -> Result<WaitingRecheck, VaultError> {
        use crate::reading_aid::{self as aid, Outcome};
        let mut guard = self.session();
        let unlocked = guard.as_mut().ok_or(VaultError::Locked)?;
        if self.portal_link_ticket() != session {
            return Err(VaultError::Cancelled);
        }
        if unlocked.recovery.is_some() {
            return Err(VaultError::RecoveryMode);
        }
        if !link.is_held_in(&unlocked.manifest.portal_links) {
            return Err(VaultError::Invalid);
        }
        let mut out = WaitingRecheck::default();
        let kept = unlocked
            .manifest
            .waiting_aids
            .iter()
            .filter(|w| w.link_id == link.id)
            .cloned()
            .collect::<Vec<_>>();
        for w in kept {
            let id = w.outer.delivery_id.clone();
            let Ok(manifest) = aid::kept_manifest(&w.manifest_compact) else {
                self.forget_waiting(unlocked, link, &id, session)?;
                continue;
            };
            if now / 1000 > manifest.expires_at.saturating_add(aid::SKEW_SECONDS) {
                self.forget_waiting(unlocked, link, &id, session)?;
                continue;
            }
            let state = Self::aid_pair_state(&unlocked.manifest, link);
            match aid::decide(&w.outer, &manifest, &state) {
                Ok(Outcome::WaitingForOriginal) => {}
                Ok(Outcome::File) => {
                    match self.file_or_refuse(
                        unlocked,
                        link,
                        &w.outer,
                        manifest,
                        w.manifest_compact.clone(),
                        w.json.clone(),
                        now,
                        session,
                    )? {
                        AidFiling::NotFiled(receipt) => {
                            out.not_filed.push((id.clone(), receipt));
                            self.forget_waiting(unlocked, link, &id, session)?;
                        }
                        _ => out.filed += 1,
                    }
                }
                Ok(Outcome::AlreadyFiled) => self.forget_waiting(unlocked, link, &id, session)?,
                Err(_) => {
                    out.refused += 1;
                    self.forget_waiting(unlocked, link, &id, session)?;
                }
            }
        }
        Ok(out)
    }

    /// Files a verified aid whose original is filed, or refuses it. A record holds one aid. A
    /// second aid for the same original (a new review) replaces the held one only when it is
    /// greater by (`approval.reviewed_at`, `approval.id`): the later review, and within the same
    /// second the larger approval ID. The summary version is an opaque hash and cannot be
    /// ordered. A lesser or equal one is not filed and is answered with its own signed receipt,
    /// so the portal stops offering it.
    #[allow(clippy::too_many_arguments)]
    fn file_or_refuse(
        &self,
        unlocked: &mut UnlockedVault,
        link: &StoredLink,
        outer: &wire::Outer,
        manifest: crate::reading_aid::AidManifest,
        manifest_compact: String,
        json: String,
        now: u64,
        session: u64,
    ) -> Result<AidFiling, VaultError> {
        use crate::reading_aid as aid;
        let index = unlocked
            .manifest
            .records
            .iter()
            .position(|r| {
                r.delivery.as_ref().is_some_and(|c| {
                    c.link_id == link.id
                        && c.outer.delivery_id == manifest.pair.original_delivery_id
                })
            })
            .ok_or(VaultError::Corrupt)?;
        let replace = match &unlocked.manifest.records[index].reading_aid {
            None => false,
            Some(held) => {
                let held_approval = aid::kept_manifest(&held.manifest_compact)
                    .map_err(|_| VaultError::Corrupt)?
                    .approval;
                // Review time first; within the same second the larger approval ID, byte by byte,
                // so that two devices always keep the same aid. The same approval under another
                // delivery ID is not greater and is not filed.
                if (
                    manifest.approval.reviewed_at,
                    manifest.approval.id.as_bytes(),
                ) <= (held_approval.reviewed_at, held_approval.id.as_bytes())
                {
                    let head = wire::head_bytes(&unlocked.manifest.history.head)
                        .ok_or(VaultError::Corrupt)?;
                    let anchor = link.keys.anchor(&head).map_err(VaultError::Portal)?;
                    let claims = aid::receipt(outer, &manifest, anchor, now / 1000);
                    let receipt = link
                        .keys
                        .sign(&serde_json::to_vec(&claims).map_err(|_| VaultError::Storage)?);
                    return Ok(AidFiling::NotFiled(receipt));
                }
                true
            }
        };
        self.file_aid(
            unlocked,
            link,
            outer,
            &manifest,
            manifest_compact,
            json,
            index,
            replace,
            now,
            session,
        )?;
        Ok(if replace {
            AidFiling::Replaced
        } else {
            AidFiling::Filed
        })
    }

    /// One commit: the history entry, the aid on its record (replacing a held one), the aid no
    /// longer waiting, and the signed receipt over the new head's anchor.
    #[allow(clippy::too_many_arguments)]
    fn file_aid(
        &self,
        unlocked: &mut UnlockedVault,
        link: &StoredLink,
        outer: &wire::Outer,
        manifest: &crate::reading_aid::AidManifest,
        manifest_compact: String,
        json: String,
        index: usize,
        replace: bool,
        now: u64,
        session: u64,
    ) -> Result<(), VaultError> {
        use crate::reading_aid as aid;
        let mut entry = HistoryEntry::new(HistoryEvent::ReadingAidFiled, now);
        entry.record_id = Some(unlocked.manifest.records[index].id);
        entry.portal_link_id = Some(link.id);
        entry.delivery_id = Some(outer.delivery_id.clone());
        entry.ciphertext_sha256 = Some(outer.ciphertext_sha256.clone());
        entry.profile_id = Some(unlocked.manifest.records[index].profile_id);
        if replace {
            entry.how = Some("replaced".into());
        }
        let prepared = prepare_history(
            &self.root,
            &unlocked.master_key,
            &unlocked.manifest,
            vec![entry],
        )?;
        let mut history_written = prepared.written;
        let mut commit_attempted = false;
        let result = (|| {
            let head = wire::head_bytes(&prepared.state.head).ok_or(VaultError::Corrupt)?;
            let anchor = link.keys.anchor(&head).map_err(VaultError::Portal)?;
            let claims = aid::receipt(outer, manifest, anchor, now / 1000);
            let receipt = link
                .keys
                .sign(&serde_json::to_vec(&claims).map_err(|_| VaultError::Storage)?);
            let mut next = unlocked.manifest.clone();
            next.history = prepared.state;
            next.waiting_aids
                .retain(|w| !(w.link_id == link.id && w.outer.delivery_id == outer.delivery_id));
            next.records[index].reading_aid = Some(crate::portal_delivery::AidCustody {
                link_id: link.id,
                outer: outer.clone(),
                manifest_compact,
                json,
                checked_at_ms: now,
                anchor_head: next.history.head.clone(),
                receipt,
                receipt_outcome: None,
            });
            if self.portal_link_ticket() != session {
                return Err(VaultError::Cancelled);
            }
            terminate_at_test_boundary("delivery.before-aid-commit");
            fail_at_test_boundary("delivery.before-aid-commit")?;
            commit_attempted = true;
            let redundant = commit_manifest_redundant(
                &self.root,
                &unlocked.master_key,
                &mut unlocked.manifest,
                next,
                || {
                    remove_objects(
                        &self.root,
                        &prepared.superseded,
                        Removable::SupersededSegment,
                    );
                    Ok(())
                },
            )?;
            history_written.clear();
            unlocked.recovery = (!redundant).then_some(RecoveryReason::WriteFailed);
            if !redundant {
                return Err(VaultError::RecoveryMode);
            }
            Ok(())
        })();
        if result.is_err() && commit_attempted {
            unlocked.recovery = Some(RecoveryReason::WriteFailed);
        } else {
            remove_objects(&self.root, &history_written, Removable::UncommittedObject);
        }
        result
    }

    pub(crate) fn settle_aid_receipt(
        &self,
        link: &StoredLink,
        a: &crate::portal_delivery::AidCustody,
        outcome: ReceiptOutcome,
        session: u64,
    ) -> Result<(), VaultError> {
        self.mutate_recorded(|manifest, entries| {
            if self.portal_link_ticket() != session {
                return Err(VaultError::Cancelled);
            }
            if !link.is_held_in(&manifest.portal_links) {
                return Err(VaultError::Invalid);
            }
            let record = manifest
                .records
                .iter_mut()
                .find(|r| {
                    r.reading_aid.as_ref().is_some_and(|d| {
                        d.link_id == link.id && d.outer.delivery_id == a.outer.delivery_id
                    })
                })
                .ok_or(VaultError::NotFound)?;
            let saved = record.reading_aid.as_mut().ok_or(VaultError::Corrupt)?;
            if saved.receipt != a.receipt {
                return Err(VaultError::Corrupt);
            }
            if saved.receipt_outcome.is_none() {
                saved.receipt_outcome = Some(outcome);
                let mut entry =
                    HistoryEntry::new(HistoryEvent::DeliveryReceiptSettled, crate::now_ms());
                entry.record_id = Some(record.id);
                entry.portal_link_id = Some(link.id);
                entry.delivery_id = Some(a.outer.delivery_id.clone());
                entry.ciphertext_sha256 = Some(a.outer.ciphertext_sha256.clone());
                entry.how = Some(
                    match outcome {
                        ReceiptOutcome::PickedUp => "picked_up",
                        ReceiptOutcome::Gone => "delivery_not_found",
                    }
                    .into(),
                );
                entries.push(entry);
            }
            Ok(())
        })
    }
    /// Checks a downloaded delivery and files it. A delivery that fails its
    /// checks is refused, and remembered, so that the next check does not
    /// download and refuse it again (#143). A check that could not be made
    /// (the PDF helper, a damaged download) or was cancelled is not
    /// remembered: the delivery is tried again next time.
    pub(crate) fn receive_delivery(
        &self,
        outer: &wire::Outer,
        sealed: &[u8],
        link: &StoredLink,
        session: u64,
    ) -> Result<(Uuid, bool), VaultError> {
        self.receive_delivery_controlled(outer, sealed, link, session, &|| false)
    }

    pub(crate) fn receive_delivery_controlled(
        &self,
        outer: &wire::Outer,
        sealed: &[u8],
        link: &StoredLink,
        session: u64,
        stop: &dyn Fn() -> bool,
    ) -> Result<(Uuid, bool), VaultError> {
        match self.check_and_file_delivery(outer, sealed, link, session, stop) {
            Ok(filed) => Ok(filed),
            Err(Received::Refused { definite }) => {
                if definite && self.portal_link_ticket() == session {
                    // If it cannot be saved, the next check downloads the
                    // delivery and refuses it again, as before #143.
                    let _ = self.remember_refusal(outer, link, session);
                }
                Err(VaultError::PickupRefused)
            }
            Err(Received::Failed(error)) => Err(error),
        }
    }

    /// Whether this listed delivery failed its checks before, unchanged, and
    /// has not expired: if so it is not downloaded again (#143).
    pub(crate) fn refusal_remembered(
        &self,
        link: &StoredLink,
        outer: &wire::Outer,
        session: u64,
    ) -> Result<bool, VaultError> {
        let guard = self.session();
        let open = guard.as_ref().ok_or(VaultError::Locked)?;
        if self.portal_link_ticket() != session {
            return Err(VaultError::Cancelled);
        }
        let remembered = refused_for(&open.manifest, link.id, crate::now_ms()).any(|r| {
            r.delivery_id == outer.delivery_id && r.ciphertext_sha256 == outer.ciphertext_sha256
        });
        Ok(remembered)
    }

    fn remember_refusal(
        &self,
        outer: &wire::Outer,
        link: &StoredLink,
        session: u64,
    ) -> Result<(), VaultError> {
        if self.refusal_remembered(link, outer, session)? {
            return Ok(());
        }
        let now = crate::now_ms();
        // A delivery past its expiry is no longer offered: nothing to skip.
        if outer.expires_at.saturating_mul(1000) <= now {
            return Ok(());
        }
        // At the limit for this clinic nothing is written at all (#143).
        {
            let guard = self.session();
            let open = guard.as_ref().ok_or(VaultError::Locked)?;
            if refused_for(&open.manifest, link.id, now)
                .filter(|r| r.delivery_id != outer.delivery_id)
                .count()
                >= MAX_REFUSED_PER_LINK
            {
                return Ok(());
            }
        }
        self.mutate_recorded(|manifest, entries| {
            if self.portal_link_ticket() != session {
                return Err(VaultError::Cancelled);
            }
            // Written only once the vault holds format 12 (the upgrade at a
            // writable unlock), and only for a link it still holds.
            if manifest.format_version < MANIFEST_FORMAT_REFUSED
                || !manifest.portal_links.iter().any(|l| l.id == link.id)
            {
                return Err(VaultError::Invalid);
            }
            manifest.refused_deliveries.retain(|r| {
                !r.expired(now) && !(r.link_id == link.id && r.delivery_id == outer.delivery_id)
            });
            // At most MAX_REFUSED_PER_LINK for a clinic. Those already kept
            // stay (dropping one would only have it downloaded and refused
            // again); a further one is refused at each check until older
            // ones expire. Checked above; an error here, which the caller
            // ignores, keeps a race from committing a change that is none.
            if manifest
                .refused_deliveries
                .iter()
                .filter(|r| r.link_id == link.id)
                .count()
                >= MAX_REFUSED_PER_LINK
            {
                return Err(VaultError::Invalid);
            }
            manifest.refused_deliveries.push(RefusedDelivery {
                link_id: link.id,
                delivery_id: outer.delivery_id.clone(),
                ciphertext_sha256: outer.ciphertext_sha256.clone(),
                refused_at_ms: now,
                // The portal sets the expiry; however far off it says, the
                // refusal lasts no longer than a delivery can (7 days, and
                // the day's grace after it).
                expires_at: outer.expires_at.min(now / 1000 + MAX_REFUSAL_SECONDS),
            });
            let mut entry = HistoryEntry::new(HistoryEvent::DeliveryRefused, now);
            entry.portal_link_id = Some(link.id);
            entry.delivery_id = Some(outer.delivery_id.clone());
            entry.ciphertext_sha256 = Some(outer.ciphertext_sha256.clone());
            entries.push(entry);
            Ok(())
        })
    }

    /// Drops remembered refusals whose deliveries have expired: the portal
    /// no longer offers them (#143). Nothing is written when none has.
    pub(crate) fn forget_expired_refusals(&self, session: u64) -> Result<(), VaultError> {
        let now = crate::now_ms();
        {
            let guard = self.session();
            let open = guard.as_ref().ok_or(VaultError::Locked)?;
            if !open
                .manifest
                .refused_deliveries
                .iter()
                .any(|r| r.expired(now))
            {
                return Ok(());
            }
        }
        self.mutate_recorded(|manifest, _| {
            if self.portal_link_ticket() != session {
                return Err(VaultError::Cancelled);
            }
            manifest.refused_deliveries.retain(|r| !r.expired(now));
            Ok(())
        })
    }

    /// Try again (#143): forgets a clinic's remembered refusals, so that the
    /// next check downloads and checks its documents again.
    pub(crate) fn forget_refusals(&self, link_id: Uuid) -> Result<(), VaultError> {
        {
            let guard = self.session();
            let open = guard.as_ref().ok_or(VaultError::Locked)?;
            if !open.manifest.portal_links.iter().any(|l| l.id == link_id) {
                return Err(VaultError::NotFound);
            }
            if !open
                .manifest
                .refused_deliveries
                .iter()
                .any(|r| r.link_id == link_id)
            {
                return Ok(());
            }
        }
        self.mutate_recorded(|manifest, entries| {
            manifest.refused_deliveries.retain(|r| r.link_id != link_id);
            let mut entry =
                HistoryEntry::new(HistoryEvent::DeliveryRefusalsCleared, crate::now_ms());
            entry.portal_link_id = Some(link_id);
            entries.push(entry);
            Ok(())
        })
    }

    fn check_and_file_delivery(
        &self,
        outer: &wire::Outer,
        sealed: &[u8],
        link: &StoredLink,
        session: u64,
        stop: &dyn Fn() -> bool,
    ) -> Result<(Uuid, bool), Received> {
        let cancelled = || stop() || self.portal_link_ticket() != session;
        if cancelled() {
            return Err(Received::Failed(VaultError::Cancelled));
        }
        let others = self
            .delivery_links(session)?
            .iter()
            .filter(|l| l.id != link.id)
            .filter_map(|l| l.clinic.as_ref())
            .flat_map(|c| c.clinic_keys.iter().map(|k| k.kid.clone()))
            .collect::<Vec<_>>();
        if cancelled() {
            return Err(Received::Failed(VaultError::Cancelled));
        }
        // Bytes that do not match the listing may be a damaged download, and
        // a newer package version may open after an update: neither is the
        // clinic's document failing its checks, so neither is remembered.
        let opened = wire::open(outer, sealed, link, &others, crate::now_ms() / 1000);
        run_at_test_boundary("notifications.after-delivery-open");
        let opened = opened.map_err(|refusal| {
            if cancelled() {
                Received::Failed(VaultError::Cancelled)
            } else {
                Received::Refused {
                    definite: !matches!(
                        refusal,
                        wire::Refusal::HashMismatch | wire::Refusal::UnsupportedVersion
                    ),
                }
            }
        })?;
        if cancelled() {
            return Err(Received::Failed(VaultError::Cancelled));
        }
        let clinic = link.clinic.as_ref().ok_or(VaultError::Invalid)?;
        let pins = crate::signed_pdf::PinnedLink {
            clinic_id: clinic.clinic_id.clone(),
            recipient_id: clinic.recipient_id.clone(),
            signer_kids: clinic
                .clinic_keys
                .iter()
                .filter(|k| k.status == KeyStatus::Active)
                .map(|k| k.kid.clone())
                .collect(),
        };
        // Only the helper's own verdict on the PDF is definite; a helper that
        // is missing, failed or was stopped decides nothing.
        //
        // On a phone the reader runs in this process, and a release build aborts the app when it
        // panics: a marker, written before the check and removed when the check's thread ends,
        // lets a later pickup refuse for good a delivery whose checks keep killing the app (#655).
        // A computer's check runs in a confined child process and needs none.
        #[cfg(not(desktop))]
        let verdict = match begin_delivery_check(&self.root, &outer.delivery_id) {
            DeliveryCheckStart::Go(marker) => crate::signed_pdf_helper::verify_then(
                &opened.pdf,
                "",
                &[pins],
                &cancelled,
                move || {
                    let _ = remove_owned_file(&marker, Removable::DeliveryCheckMarker);
                },
            ),
            DeliveryCheckStart::GiveUp => return Err(Received::Refused { definite: true }),
            DeliveryCheckStart::HereNow | DeliveryCheckStart::CannotMark => {
                return Err(Received::Refused { definite: false })
            }
        };
        #[cfg(desktop)]
        let verdict = crate::signed_pdf_helper::verify(&opened.pdf, "", &[pins], &cancelled);
        let checked = verdict.map_err(|failure| {
            if cancelled() {
                Received::Failed(VaultError::Cancelled)
            } else {
                Received::Refused {
                    definite: matches!(
                        failure,
                        crate::signed_pdf_helper::Failure::Refused(_)
                            | crate::signed_pdf_helper::Failure::TooLarge
                    ),
                }
            }
        })?;
        if cancelled() {
            return Err(Received::Failed(VaultError::Cancelled));
        }
        let crate::signed_pdf::Verdict::Verified { kid, manifest: pdf } = checked else {
            return Err(Received::Refused { definite: true });
        };
        if kid != opened.manifest.kid
            || pdf.patient.name.as_deref() != Some(&opened.manifest.patient.name)
            || pdf.patient.birth_date.as_deref() != Some(&opened.manifest.patient.birth_date)
            || pdf.clinic_id.as_deref() != Some(&clinic.clinic_id)
            || pdf.recipient_id.as_deref() != Some(&clinic.recipient_id)
            || pdf
                .document
                .title
                .as_ref()
                .is_some_and(|v| v != &opened.manifest.document.title)
            || pdf
                .document
                .kind
                .as_ref()
                .is_some_and(|v| v != &opened.manifest.document.kind)
            || !wire::service_dates_match(
                pdf.document.service_date.as_deref(),
                &opened.manifest.document.service_date,
            )
            || pdf.document.media_type != opened.manifest.document.media_type
            || pdf
                .clinic_name
                .as_ref()
                .is_some_and(|v| v != &opened.manifest.clinic_name)
            || pdf
                .provider_name
                .as_ref()
                .is_some_and(|v| v != &opened.manifest.provider_name)
        {
            return Err(Received::Refused { definite: true });
        }
        if cancelled() {
            return Err(Received::Failed(VaultError::Cancelled));
        }
        // Its refusals (a saved delivery with another hash, an original PDF
        // that does not match its manifest) are the document's own.
        self.commit_delivery_controlled(
            outer,
            opened,
            link,
            &pdf,
            crate::now_ms(),
            session,
            &cancelled,
        )
        .map_err(Received::from)
    }

    #[cfg(test)]
    fn commit_delivery(
        &self,
        outer: &wire::Outer,
        opened: wire::Opened,
        link: &StoredLink,
        pdf: &crate::signed_pdf::Manifest,
        now: u64,
        session: u64,
    ) -> Result<(Uuid, bool), VaultError> {
        self.commit_delivery_controlled(outer, opened, link, pdf, now, session, &|| false)
    }

    #[allow(clippy::too_many_arguments)] // Existing custody inputs plus the same stop predicate.
    fn commit_delivery_controlled(
        &self,
        outer: &wire::Outer,
        opened: wire::Opened,
        link: &StoredLink,
        pdf: &crate::signed_pdf::Manifest,
        now: u64,
        session: u64,
        stop: &dyn Fn() -> bool,
    ) -> Result<(Uuid, bool), VaultError> {
        if stop() {
            return Err(VaultError::Cancelled);
        }
        let mut guard = self.session();
        let unlocked = guard.as_mut().ok_or(VaultError::Locked)?;
        if stop() || self.portal_link_ticket() != session {
            return Err(VaultError::Cancelled);
        }
        if unlocked.recovery.is_some() {
            return Err(VaultError::RecoveryMode);
        }
        if !link.is_held_in(&unlocked.manifest.portal_links) {
            return Err(VaultError::Invalid);
        }
        if let Some(record) = unlocked.manifest.records.iter().find(|r| {
            r.delivery
                .as_ref()
                .is_some_and(|c| c.link_id == link.id && c.outer.delivery_id == outer.delivery_id)
        }) {
            let saved = record.delivery.as_ref().ok_or(VaultError::Corrupt)?;
            if saved.outer.ciphertext_sha256 != outer.ciphertext_sha256 {
                return Err(VaultError::PickupRefused);
            }
            return Ok((record.id, false));
        }
        // The marker must not hold up delivery. If a previous snapshot could not save the
        // initial local fence, retry it before changing the authenticated history.
        unlocked
            .new_marker
            .retry_pending_save(&self.new_marker_context(unlocked));
        let shared = shared_profile_id(unlocked.manifest.vault_id);
        let person = &opened.manifest.patient;
        let matches = unlocked
            .manifest
            .profiles
            .iter()
            .filter(|p| p.id != shared && matches_patient(p, &person.name, &person.birth_date))
            .filter(|p| link.profile_id.is_none_or(|id| p.id == id))
            .map(|p| p.id)
            .collect::<Vec<_>>();
        let matched = if matches.len() == 1 {
            Some(matches[0])
        } else {
            None
        };
        // A person who is hidden is not filed into: the document waits in Shared with me, in
        // plain view, with the person it was for on its history entry (#360, section 8.6).
        let person_hidden = matched.is_some_and(|id| !unlocked.manifest.person_in_reach(id));
        let profile_id = match matched {
            Some(id) if !person_hidden => id,
            _ => shared,
        };
        let stage = self.root.join("staging").join(Uuid::new_v4().to_string());
        create_private_dir_all(&stage)?;
        let keys = derive_keys(unlocked.manifest.vault_id, &unlocked.master_key)?;
        let id = Uuid::new_v4();
        let object_name = format!("{}.mcobj", Uuid::new_v4());
        let mut key = Zeroizing::new([0; 32]);
        OsRng.fill_bytes(key.as_mut());
        let mut published = Vec::new();
        let mut history_written = Vec::new();
        let mut commit_attempted = false;
        let result = (|| {
            if stop() {
                return Err(VaultError::Cancelled);
            }
            let encrypted = encrypt_object(
                Box::new(io::Cursor::new(opened.pdf)),
                &stage.join(&object_name),
                ObjectContext {
                    vault_id: unlocked.manifest.vault_id,
                    record_id: id,
                    profile_id,
                },
                &key,
                &keys.fingerprint,
            )?;
            if stop() {
                return Err(VaultError::Cancelled);
            }
            let mut record = StoredRecord {
                id,
                profile_id,
                folder_ids: Vec::new(),
                display_name: sanitize_basename(&format!("{}.pdf", opened.manifest.document.title)),
                source_label: MANUAL_IMPORT_LABEL.into(),
                media_type: "application/octet-stream".into(),
                plaintext_size: encrypted.plaintext_size,
                imported_at_ms: now,
                object_name,
                fingerprint: BASE64.encode(encrypted.fingerprint),
                wrapped_object_key: wrap_secret(&keys.object_wrap, &key, id.as_bytes())?,
                hidden: None,
                original_pdf: None,
                delivery: None,
                reading_aid: None,
                ai_results: Vec::new(),
                carried: None,
            };
            record.original_pdf = Some(self.stage_original_pdf(
                unlocked.manifest.vault_id,
                &keys,
                &record,
                &stage.join(&record.object_name),
                &stage,
            )?);
            if stop() {
                return Err(VaultError::Cancelled);
            }
            let original = record.original_pdf.as_ref().ok_or(VaultError::Corrupt)?;
            if original.sha256 != opened.manifest.document.sha256
                || original.plaintext_size != opened.manifest.document.size
            {
                return Err(VaultError::PickupRefused);
            }
            for object in record.objects() {
                publish_object(
                    &stage.join(object.object_name),
                    &self.root.join("objects").join(object.object_name),
                )?;
                published.push(object.object_name.to_owned());
                terminate_at_test_boundary("delivery.after-object-publication");
                fail_at_test_boundary("delivery.after-object-publication")?;
            }
            let mut entry = record_entry(HistoryEvent::DeliveryFiled, now, &record);
            entry.portal_link_id = Some(link.id);
            entry.delivery_id = Some(outer.delivery_id.clone());
            entry.ciphertext_sha256 = Some(outer.ciphertext_sha256.clone());
            entry.profile_id = Some(profile_id);
            if let (true, Some(intended)) = (person_hidden, matched) {
                entry.profile_id = Some(intended);
                entry.how = Some(HOW_PERSON_HIDDEN.to_owned());
            }
            let prepared = prepare_history(
                &self.root,
                &unlocked.master_key,
                &unlocked.manifest,
                vec![entry],
            )?;
            history_written = prepared.written;
            let head = wire::head_bytes(&prepared.state.head).ok_or(VaultError::Corrupt)?;
            let anchor = link.keys.anchor(&head).map_err(VaultError::Portal)?;
            let claims = Receipt::new(outer, &opened.manifest, anchor, now / 1000);
            let receipt = link
                .keys
                .sign(&serde_json::to_vec(&claims).map_err(|_| VaultError::Storage)?);
            record.delivery = Some(Custody {
                link_id: link.id,
                outer: outer.clone(),
                manifest: opened.manifest,
                manifest_compact: opened.manifest_compact,
                pdf_document_id: pdf.document_id.clone(),
                pdf_version: pdf.version,
                checked_at_ms: now,
                anchor_head: prepared.state.head.clone(),
                receipt,
                receipt_outcome: None,
            });
            let mut next = unlocked.manifest.clone();
            if profile_id == shared && !next.profiles.iter().any(|p| p.id == shared) {
                next.profiles.push(PatientProfile {
                    id: shared,
                    display_name: SHARED_PROFILE_NAME.into(),
                    created_at_ms: now,
                    full_name: None,
                    birth_date: None,
                    previous_full_names: None,
                    hidden: None,
                    imported_from: None,
                    imported_history: None,
                });
            }
            next.history = prepared.state;
            next.records.push(record);
            if stop() || self.portal_link_ticket() != session {
                return Err(VaultError::Cancelled);
            }
            terminate_at_test_boundary("delivery.before-custody-commit");
            fail_at_test_boundary("delivery.before-custody-commit")?;
            commit_attempted = true;
            let redundant = commit_manifest_redundant(
                &self.root,
                &unlocked.master_key,
                &mut unlocked.manifest,
                next,
                || {
                    remove_objects(
                        &self.root,
                        &prepared.superseded,
                        Removable::SupersededSegment,
                    );
                    Ok(())
                },
            )?;
            // Ownership has transferred to the committed manifest, including a
            // degraded second-slot write. Never remove those objects on error.
            published.clear();
            history_written.clear();
            unlocked.recovery = (!redundant).then_some(RecoveryReason::WriteFailed);
            terminate_at_test_boundary("delivery.after-custody-commit");
            if !redundant {
                return Err(VaultError::RecoveryMode);
            }
            Ok((id, true))
        })();
        if result.is_err() && commit_attempted {
            // Atomic publication can report a later sync failure after the
            // new slot became visible. Preserve all references until restart
            // selects the authentic state; never delete possibly owned data.
            unlocked.recovery = Some(RecoveryReason::WriteFailed);
        } else {
            remove_objects(&self.root, &published, Removable::UncommittedObject);
            remove_objects(&self.root, &history_written, Removable::UncommittedObject);
        }
        let _ = remove_owned_dir_all(&stage, Removable::ImportStaging);
        if result.is_ok() && person_hidden {
            // Said by the check that filed it, once: the document is in Shared with me.
            self.arrived_for_hidden
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner())
                .insert(id);
        }
        result
    }

    /// Forgets what earlier commits noted for the check to say (`take_arrived_for_hidden`).
    pub(crate) fn clear_arrived_for_hidden(&self) {
        self.arrived_for_hidden
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .clear();
    }

    /// Whether the document just filed as `record_id` was for a person who is hidden, and so
    /// waits in Shared with me (#360, section 8.6). Said once: the flag is taken.
    pub(crate) fn take_arrived_for_hidden(&self, record_id: Uuid) -> bool {
        self.arrived_for_hidden
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .remove(&record_id)
    }
}

#[cfg(test)]
mod unknown_service_date_tests {
    use super::*;
    use serde_json::{json, Value};
    const PASSWORD: &str = "meadow-planet-copper-window-743";

    fn packet(canonical: bool) -> Value {
        serde_json::from_str(if canonical {
            include_str!("../../tests/fixtures/java-unknown-date-canonical-v1.json")
        } else {
            include_str!("../../tests/fixtures/java-unknown-date-legacy-v1.json")
        })
        .unwrap()
    }
    fn link(packet: &Value) -> StoredLink {
        let mut shared: Value =
            serde_json::from_str(include_str!("../../tests/fixtures/delivery-contract.json"))
                .unwrap();
        shared["receiver"] = packet["receiver"].clone();
        wire::tests::fixture_link(&shared)
    }
    fn store(root: PathBuf, link: &StoredLink) -> VaultStore {
        let store = VaultStore::new(root);
        store
            .create(PASSWORD, "FAKE Unknown Date Patient", 1)
            .unwrap();
        store
            .mutate_recorded(|m, _| {
                m.portal_links.push(link.clone());
                Ok(())
            })
            .unwrap();
        store
    }

    #[test]
    fn unknown_service_date_survives_real_signed_custody_and_reopen_without_date_inference() {
        for canonical in [true, false] {
            let packet = packet(canonical);
            let link = link(&packet);
            let outer: wire::Outer = serde_json::from_value(packet["outer"].clone()).unwrap();
            let sealed = wire::decode(packet["blob"].as_str().unwrap()).unwrap();
            let opened =
                wire::open(&outer, &sealed, &link, &[], packet["now"].as_u64().unwrap()).unwrap();
            assert!(opened.manifest.document.service_date.is_empty());
            let original = BASE64
                .decode(packet["pdf_base64"].as_str().unwrap())
                .unwrap();
            assert_eq!(original.as_slice(), opened.pdf.as_slice());
            let manifest = BASE64
                .decode(packet["embedded_manifest_base64"].as_str().unwrap())
                .unwrap();
            let layout = crate::signed_pdf::SignatureLayout {
                byte_ranges: vec![serde_json::from_value(packet["byte_ranges"].clone()).unwrap()],
                update_after_signature: false,
                encrypted: false,
            };
            let clinic = link.clinic.as_ref().unwrap();
            let pins = crate::signed_pdf::PinnedLink {
                clinic_id: clinic.clinic_id.clone(),
                recipient_id: clinic.recipient_id.clone(),
                signer_kids: clinic
                    .clinic_keys
                    .iter()
                    .filter(|k| k.status == KeyStatus::Active)
                    .map(|k| k.kid.clone())
                    .collect(),
            };
            let crate::signed_pdf::Verdict::Verified {
                manifest: checked, ..
            } = crate::signed_pdf::check(&original, &layout, Some(&manifest), &[pins]).unwrap()
            else {
                panic!("actual Java CMS and embedded manifest must verify");
            };
            assert_eq!(
                checked.document.service_date.as_deref(),
                if canonical { None } else { Some("") }
            );
            assert!(wire::service_dates_match(
                checked.document.service_date.as_deref(),
                &opened.manifest.document.service_date
            ));
            let temp = tempfile::tempdir().unwrap();
            let root = temp.path().join("vault");
            let store = store(root.clone(), &link);
            // Date added is deliberately different from the fixture's dates.
            let added_at = 1_701_234_567_890;
            let (id, added) = store
                .commit_delivery(
                    &outer,
                    opened,
                    &link,
                    &checked,
                    added_at,
                    store.portal_link_ticket(),
                )
                .unwrap();
            assert!(added);
            let receipt = store
                .pending_receipts(&link, store.portal_link_ticket())
                .unwrap()[0]
                .receipt
                .clone();
            store.lock();
            drop(store);
            let reopened = VaultStore::new(root);
            reopened.unlock(PASSWORD).unwrap();
            let snapshot = reopened.snapshot().unwrap();
            assert_eq!(snapshot.records[0].clinic_service_date.as_deref(), Some(""));
            assert_eq!(snapshot.records[0].imported_at_ms, added_at);
            let mut saved = Vec::new();
            reopened.export(id, &mut saved).unwrap();
            assert_eq!(saved, original);
            assert_eq!(
                reopened
                    .pending_receipts(&link, reopened.portal_link_ticket())
                    .unwrap()[0]
                    .receipt,
                receipt
            );
            let guard = reopened.session();
            let open = guard.as_ref().unwrap();
            assert!(open.manifest.records[0]
                .delivery
                .as_ref()
                .unwrap()
                .manifest
                .document
                .service_date
                .is_empty());
            assert!(valid_custody(
                &open.manifest.records[0],
                &open.manifest.portal_links
            ));
            drop(guard);
            assert_eq!(
                crate::vault::history_events_for_test(&reopened)
                    .iter()
                    .filter(|e| e.event == HistoryEvent::DeliveryFiled)
                    .count(),
                1
            );
        }
    }

    #[test]
    #[ignore = "requires the actual confined helper; explicit synthetic date binding evidence"]
    fn signed_pdf_unknown_and_known_date_conflicts_refuse_before_custody() {
        assert!(std::env::var_os("MYCARLOS_TEST_SIGNED_HELPER_EXE").is_some());
        let known: Value = serde_json::from_str(include_str!(
            "../../tests/fixtures/java-delivery-interop-v1.json"
        ))
        .unwrap();
        for (packet, date) in [
            (packet(true), "2024-02-29"),
            (packet(false), "2024-02-29"),
            (known.clone(), ""),
            (known, "2000-02-29"),
        ] {
            let now = crate::now_ms() / 1000;
            let (mut outer, sealed, link, _) = wire::tests::mutated_packet(&packet, |m| {
                m["document"]["service_date"] = json!(date);
                m["created_at"] = json!(now);
                m["expires_at"] = json!(now + 3600);
            });
            outer.created_at = now;
            outer.expires_at = now + 3600;
            let opened = wire::open(&outer, &sealed, &link, &[], now).unwrap();
            let clinic = link.clinic.as_ref().unwrap();
            let pins = crate::signed_pdf::PinnedLink {
                clinic_id: clinic.clinic_id.clone(),
                recipient_id: clinic.recipient_id.clone(),
                signer_kids: clinic
                    .clinic_keys
                    .iter()
                    .filter(|k| k.status == KeyStatus::Active)
                    .map(|k| k.kid.clone())
                    .collect(),
            };
            assert!(matches!(
                crate::signed_pdf_helper::verify(&opened.pdf, "", &[pins], &|| false),
                Ok(crate::signed_pdf::Verdict::Verified { .. })
            ));
            let temp = tempfile::tempdir().unwrap();
            let store = store(temp.path().join("vault"), &link);
            let history_before = crate::vault::history_events_for_test(&store);
            assert!(matches!(
                store.receive_delivery(&outer, &sealed, &link, store.portal_link_ticket()),
                Err(VaultError::PickupRefused)
            ));
            assert!(store.snapshot().unwrap().records.is_empty());
            assert!(store
                .pending_receipts(&link, store.portal_link_ticket())
                .unwrap()
                .is_empty());
            // The helper's verdict is definite: the refusal is remembered,
            // with its one history entry, and nothing else is written (#143).
            let history = crate::vault::history_events_for_test(&store);
            assert_eq!(history.len(), history_before.len() + 1);
            assert_eq!(history.last().unwrap().event, HistoryEvent::DeliveryRefused);
            let guard = store.session();
            let saved = &guard.as_ref().unwrap().manifest.refused_deliveries;
            assert_eq!(saved.len(), 1);
            assert_eq!(
                (
                    saved[0].link_id,
                    &saved[0].delivery_id,
                    &saved[0].ciphertext_sha256
                ),
                (link.id, &outer.delivery_id, &outer.ciphertext_sha256)
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::Value;
    const PASSWORD: &str = "meadow-planet-copper-window-743";
    fn inputs() -> (Value, wire::Outer, Vec<u8>, StoredLink) {
        let file = std::env::var("MYCARLOS_TEST_DELIVERY_PACKAGE")
            .expect("explicit FAKE producer package required");
        let packet: Value = serde_json::from_slice(&fs::read(file).unwrap()).unwrap();
        let mut shared: Value =
            serde_json::from_str(include_str!("../../tests/fixtures/delivery-contract.json"))
                .unwrap();
        shared["receiver"] = packet["receiver"].clone();
        let link = wire::tests::fixture_link(&shared);
        let outer = serde_json::from_value(packet["outer"].clone()).unwrap();
        let sealed = wire::decode(packet["blob"].as_str().unwrap()).unwrap();
        (packet, outer, sealed, link)
    }
    fn template(path: &Path, link: &StoredLink) -> VaultStore {
        let store = VaultStore::new(path.to_path_buf());
        store.create(PASSWORD, "FAKE Interop Patient", 1).unwrap();
        // Explicit test trust only, never a production linking/approval API.
        store
            .mutate_recorded(|m, _| {
                m.portal_links.push(link.clone());
                Ok(())
            })
            .unwrap();
        store
    }
    #[test]
    #[ignore = "requires real helper and explicit synthetic Java package; not native Windows end-to-end"]
    fn should_keep_exact_java_signed_original_history_and_receipt_across_restart() {
        assert!(std::env::var_os("MYCARLOS_TEST_SIGNED_HELPER_EXE").is_some());
        let (packet, outer, sealed, link) = inputs();
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path().join("vault");
        let store = template(&root, &link);
        let session = store.portal_link_ticket();
        let (id, added) = store
            .receive_delivery(&outer, &sealed, &link, session)
            .unwrap();
        assert!(added);
        let mut original = Vec::new();
        store.export(id, &mut original).unwrap();
        assert_eq!(wire::sha256(&original), packet["expected_document_sha256"]);
        let pending = store.pending_receipts(&link, session).unwrap();
        assert_eq!(pending.len(), 1);
        let receipt = pending[0].receipt.clone();
        let events = crate::vault::history_events_for_test(&store);
        let filed = events
            .iter()
            .filter(|e| e.event == HistoryEvent::DeliveryFiled)
            .collect::<Vec<_>>();
        assert_eq!(filed.len(), 1);
        assert_eq!(filed[0].record_id, Some(id));
        assert_eq!(
            filed[0].delivery_id.as_deref(),
            Some(outer.delivery_id.as_str())
        );
        assert_eq!(
            filed[0].ciphertext_sha256.as_deref(),
            Some(outer.ciphertext_sha256.as_str())
        );
        store.lock();
        drop(store);
        let store = VaultStore::new(root);
        store.unlock(PASSWORD).unwrap();
        let session = store.portal_link_ticket();
        assert_eq!(
            store.pending_receipts(&link, session).unwrap()[0].receipt,
            receipt
        );
        assert_eq!(
            store
                .receive_delivery(&outer, &sealed, &link, session)
                .unwrap(),
            (id, false)
        );
        assert_eq!(store.snapshot().unwrap().records.len(), 1);
        let mut restarted_original = Vec::new();
        store.export(id, &mut restarted_original).unwrap();
        assert_eq!(restarted_original, original);
        let mut altered = sealed.clone();
        *altered.last_mut().unwrap() ^= 1;
        assert!(matches!(
            store.receive_delivery(&outer, &altered, &link, session),
            Err(VaultError::PickupRefused)
        ));
        assert_eq!(
            store.pending_receipts(&link, session).unwrap()[0].receipt,
            receipt
        );
        let mut backup = Vec::new();
        store.backup(&mut backup, crate::now_ms()).unwrap();
        let restored = VaultStore::new(temp.path().join("restored"));
        restored
            .restore(
                io::Cursor::new(backup),
                RestoreCredential::Passphrase(PASSWORD),
                false,
            )
            .unwrap();
        restored.unlock(PASSWORD).unwrap();
        let restored_session = restored.portal_link_ticket();
        assert_eq!(
            restored.pending_receipts(&link, restored_session).unwrap()[0].receipt,
            receipt
        );
        if let Some(path) = std::env::var_os("MYCARLOS_TEST_RECEIPT_OUTPUT") {
            fs::write(path, receipt.as_bytes()).unwrap();
        }
    }
    #[test]
    #[ignore = "requires real helper and explicit synthetic Java package; subprocess crash evidence"]
    fn should_send_no_receipt_before_custody_and_keep_identical_receipt_after_crash() {
        let (_packet, outer, _sealed, link) = inputs();
        let temp = tempfile::tempdir().unwrap();
        let base = temp.path().join("template");
        let store = template(&base, &link);
        store.lock();
        drop(store);
        for (boundary, committed) in [
            ("delivery.after-object-publication", false),
            ("history.after-segment-write", false),
            ("delivery.before-custody-commit", false),
            ("manifest.after-first-write", true),
            ("manifest.after-second-write", true),
            ("delivery.after-custody-commit", true),
        ] {
            let root = temp.path().join(boundary);
            copy(&base, &root);
            let status = std::process::Command::new(std::env::current_exe().unwrap())
                .args([
                    "--ignored",
                    "--exact",
                    "vault::delivery::tests::interop_termination_child",
                ])
                .env("MYCARLOS_TEST_ROOT", &root)
                .env("MYCARLOS_TEST_TERMINATE_AT", boundary)
                .stdout(std::process::Stdio::null())
                .stderr(std::process::Stdio::null())
                .status()
                .unwrap();
            assert_eq!(
                status.code(),
                Some(TEST_TERMINATION_EXIT_CODE),
                "{boundary}"
            );
            let store = VaultStore::new(root.clone());
            store.unlock(PASSWORD).unwrap();
            let session = store.portal_link_ticket();
            assert_eq!(
                store.snapshot().unwrap().records.len(),
                usize::from(committed),
                "{boundary}"
            );
            let pending = store.pending_receipts(&link, session).unwrap();
            assert_eq!(pending.len(), usize::from(committed), "{boundary}");
            let events = crate::vault::history_events_for_test(&store);
            assert_eq!(
                events
                    .iter()
                    .filter(|e| e.event == HistoryEvent::DeliveryFiled)
                    .count(),
                usize::from(committed),
                "{boundary}"
            );
            if committed {
                assert_eq!(pending[0].outer.delivery_id, outer.delivery_id);
                let receipt = pending[0].receipt.clone();
                store.lock();
                drop(store);
                let again = VaultStore::new(root);
                again.unlock(PASSWORD).unwrap();
                assert_eq!(
                    again
                        .pending_receipts(&link, again.portal_link_ticket())
                        .unwrap()[0]
                        .receipt,
                    receipt,
                    "{boundary}"
                );
            }
        }
    }
    fn copy(from: &Path, to: &Path) {
        fs::create_dir_all(to).unwrap();
        for entry in fs::read_dir(from).unwrap() {
            let entry = entry.unwrap();
            let target = to.join(entry.file_name());
            if entry.file_type().unwrap().is_dir() {
                copy(&entry.path(), &target);
            } else {
                fs::copy(entry.path(), target).unwrap();
            }
        }
    }
    #[test]
    #[ignore = "only called by process-crash parent"]
    fn interop_termination_child() {
        let root = std::env::var_os("MYCARLOS_TEST_ROOT").unwrap();
        let (_packet, outer, sealed, _) = inputs();
        let store = VaultStore::new(root.into());
        ENV_BOUNDARIES_HELD.store(true, Ordering::Release);
        store.unlock(PASSWORD).unwrap();
        ENV_BOUNDARIES_HELD.store(false, Ordering::Release);
        let link = store
            .delivery_links(store.portal_link_ticket())
            .unwrap()
            .remove(0);
        store
            .receive_delivery(&outer, &sealed, &link, store.portal_link_ticket())
            .unwrap();
        panic!("crash boundary not reached");
    }
}

use crate::portal_approval::{ApprovalExchange, ApprovalHttp};

/// What a read-only status check of a linked device's approval found (#131).
pub(crate) struct ApprovalCheck {
    pub capture: SnapshotCapture,
    /// The device's saved state after the check, in the same session.
    pub link: portal_link::LinkSummary,
    /// For a request still open: the time the portal leaves it. Its end
    /// (`expires_at`) was set from this device's clock when the request was
    /// made, but the portal enforces that same number with its own clock, so
    /// what is left is counted from the portal's clock when it replied (its
    /// `Date` header), not from this device's. Display only: it never
    /// decides a state, and `None` when the portal gave no time.
    pub expires_in_ms: Option<u64>,
    /// Why the check could not finish (no connection, a refusal, a portal
    /// asking to wait, a reply that did not verify, a request it does not
    /// have). What the check could read before it is still saved; the
    /// failure itself saves nothing.
    pub issue: Option<VaultError>,
    /// The vault went into read-only recovery during the check (a save that
    /// reached only one copy): the renderer must read the vault again.
    pub recovery: bool,
}

#[derive(Clone)]
pub(super) struct ApprovalPollProgress {
    session: u64,
    current: Option<Uuid>,
    history: Vec<Uuid>,
    next: usize,
    history_first: bool,
}
impl ApprovalPollProgress {
    fn matches(&self, session: u64, link: &StoredLink) -> bool {
        self.session == session
            && self.current == link.approval.as_ref().map(|a| a.request_id)
            && self.history
                == link
                    .approval_history
                    .iter()
                    .map(|a| a.request_id)
                    .collect::<Vec<_>>()
    }
}
#[derive(Clone, Copy)]
enum ApprovalRead {
    Current,
    History(usize),
}
struct ApprovalReadOrder<'a> {
    next: usize,
    history_first: bool,
    budgeted: bool,
    completed_history: &'a mut dyn FnMut(usize) -> Result<(), VaultError>,
}

struct ApprovalReconciliation {
    saved: StoredLink,
    missing: bool,
    deferred: Option<VaultError>,
}
impl VaultStore {
    pub(super) fn connect_portal_using(
        &self,
        session: u64,
        link: impl FnOnce() -> Result<portal_link::LinkSummary, VaultError>,
        http: &impl ApprovalExchange,
    ) -> Result<(portal_link::LinkSummary, Option<VaultError>), VaultError> {
        let _running = self.start_portal_work()?;
        let linked = link()?;
        run_at_test_boundary("portal.connected-before-approval");
        // Both operations use the ticket captured before IPC was queued. A
        // lock/reopen between them must not authorize work in the new session.
        let approval_error = self
            .request_staff_approval_using(linked.id, session, false, http)
            .err();
        // Publish only current persisted state in that same writable session.
        // A failed second step never starts a replacement link or request.
        let current = self
            .delivery_links(session)?
            .into_iter()
            .find(|saved| saved.id == linked.id)
            .ok_or(VaultError::NotFound)?;
        Ok((self.link_summary(&current), approval_error))
    }

    pub(crate) fn request_staff_approval(
        &self,
        link_id: Uuid,
        session: u64,
    ) -> Result<(), VaultError> {
        let _running = self.start_portal_work()?;
        self.request_staff_approval_using(link_id, session, false, &ApprovalHttp::default())
    }
    pub(crate) fn restart_staff_approval(
        &self,
        link_id: Uuid,
        session: u64,
    ) -> Result<(), VaultError> {
        let _running = self.start_portal_work()?;
        self.request_staff_approval_using(link_id, session, true, &ApprovalHttp::default())
    }
    pub(super) fn code_progress(&self, request_id: Uuid) -> CodeProgress {
        self.approval_codes
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .get(&request_id)
            .copied()
            .unwrap_or_default()
    }
    fn update_code_progress(&self, request_id: Uuid, change: impl FnOnce(&mut CodeProgress)) {
        change(
            self.approval_codes
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner())
                .entry(request_id)
                .or_default(),
        );
    }
    /// Takes the code the patient typed for this link's open code request
    /// (clinic code v1). It is checked here first, against the clinic key that
    /// signed the request's verified challenge, this device and this request:
    /// a code that does not match is never sent, and after five of those the
    /// request takes no more. A code that matches is sent to the portal in a
    /// signed device request; the clinic's answer comes through the usual
    /// status checks. The code is never saved or logged.
    pub(crate) fn submit_approval_code(
        &self,
        link_id: Uuid,
        typed: &str,
        session: u64,
    ) -> Result<(), VaultError> {
        self.submit_approval_code_using(link_id, typed, session, &ApprovalHttp::default())
    }
    fn submit_approval_code_using(
        &self,
        link_id: Uuid,
        typed: &str,
        session: u64,
        http: &impl ApprovalExchange,
    ) -> Result<(), VaultError> {
        let _running = self.start_portal_work()?;
        // Refuses a locked vault, another session's ticket and recovery mode.
        let link = self
            .delivery_links(session)?
            .into_iter()
            .find(|l| l.id == link_id)
            .ok_or(VaultError::NotFound)?;
        let attempt = link
            .approval
            .as_ref()
            .filter(|attempt| {
                !crate::portal_approval::currently_approved(&link)
                    && attempt.acceptance.is_none()
                    && attempt.state() == crate::portal_approval::ApprovalState::ChallengeReady
            })
            .ok_or(VaultError::ApprovalCodeNotOpen)?;
        let kid = crate::portal_approval::code_challenge_kid(&link, attempt)?;
        if self.code_progress(attempt.request_id).locked {
            return Err(VaultError::ApprovalCodeLocked);
        }
        let digits = crate::portal_approval::code_digits(typed)?;
        let (code_r, check) = digits.split_at(6);
        let expected = crate::portal_approval::code_check(
            &kid,
            &link.keys.device_key_id(),
            &attempt.request_id.to_string(),
            code_r,
        );
        if expected.as_str() != check {
            let mut locked = false;
            self.update_code_progress(attempt.request_id, |progress| {
                progress.mismatches = progress.mismatches.saturating_add(1);
                progress.locked |= progress.mismatches >= MAX_CODE_MISMATCHES;
                locked = progress.locked;
            });
            return Err(if locked {
                VaultError::ApprovalCodeLocked
            } else {
                VaultError::ApprovalCodeMismatch
            });
        }
        let anchor = self.delivery_anchor(&link, session)?;
        let cancelled = || self.portal_link_ticket() != session;
        let sent = http.submit_code(&link, attempt, code_r, &anchor, &cancelled);
        // Kept even if the vault locked meanwhile: the portal has the code.
        match &sent {
            Ok(()) => {
                self.update_code_progress(attempt.request_id, |progress| progress.submitted = true)
            }
            Err(VaultError::ApprovalCodeLocked) => {
                self.update_code_progress(attempt.request_id, |progress| progress.locked = true)
            }
            Err(_) => {}
        }
        if cancelled() {
            return Err(VaultError::Cancelled);
        }
        sent
    }
    /// Reads one linked device's approval status for the clinic view's
    /// automatic refresh (#131). It only reads the portal (GET) and saves what
    /// the clinic answered, through the same strict parsing and acceptance
    /// verification as every other read: it never sends, re-sends or starts a
    /// request, so a poll cannot mint requests or wear down the request limit.
    /// Same admission guard, session ticket and recovery-mode refusal as all
    /// other clinic work.
    pub(crate) fn poll_staff_approval(
        &self,
        link_id: Uuid,
        session: u64,
    ) -> Result<ApprovalCheck, VaultError> {
        self.poll_staff_approval_using(link_id, session, &ApprovalHttp::default())
    }
    fn poll_staff_approval_using(
        &self,
        link_id: Uuid,
        session: u64,
        http: &impl ApprovalExchange,
    ) -> Result<ApprovalCheck, VaultError> {
        self.poll_staff_approval_using_boundary(link_id, session, http, || {})
    }
    fn poll_staff_approval_using_boundary(
        &self,
        link_id: Uuid,
        session: u64,
        http: &impl ApprovalExchange,
        before_summary: impl FnOnce(),
    ) -> Result<ApprovalCheck, VaultError> {
        self.poll_staff_approval_using_controls(
            link_id,
            session,
            http,
            &Instant::now,
            before_summary,
        )
    }
    fn poll_staff_approval_using_controls(
        &self,
        link_id: Uuid,
        session: u64,
        http: &impl ApprovalExchange,
        now: &dyn Fn() -> Instant,
        before_summary: impl FnOnce(),
    ) -> Result<ApprovalCheck, VaultError> {
        let _running = self.start_portal_work()?;
        let links = self.delivery_links(session)?;
        let initial = links
            .iter()
            .find(|link| link.id == link_id)
            .cloned()
            .ok_or(VaultError::NotFound)?;
        let plan = {
            let mut progress = self.approval_poll_progress();
            if self.portal_link_ticket() != session {
                return Err(VaultError::Cancelled);
            }
            // Runtime only, bounded by the current linked devices. A changed
            // session or exact request inventory never inherits a cursor.
            progress.retain(|id, entry| {
                entry.session == session && links.iter().any(|link| link.id == *id)
            });
            let fresh = || ApprovalPollProgress {
                session,
                current: initial.approval.as_ref().map(|a| a.request_id),
                history: initial
                    .approval_history
                    .iter()
                    .map(|a| a.request_id)
                    .collect(),
                next: 0,
                history_first: false,
            };
            let entry = progress.entry(link_id).or_insert_with(fresh);
            if !entry.matches(session, &initial) {
                *entry = fresh();
            }
            let plan = entry.clone();
            // Advance priority even on ordinary budget exhaustion: history
            // gets a full first slot, current gets one at least every2 turns.
            entry.history_first = !entry.history_first;
            plan
        };
        // One monotonic network budget for the entire automatic check, not
        // a fresh HTTP timeout for every retained request. Verification and
        // durable-summary cleanup still follow their normal bounded paths.
        let deadline = now() + Duration::from_secs(30);
        let stop = || now() >= deadline;
        let mut completed = |index| {
            let mut progress = self.approval_poll_progress();
            if self.portal_link_ticket() != session {
                return Err(VaultError::Cancelled);
            }
            if let Some(entry) = progress.get_mut(&link_id) {
                if entry.matches(session, &initial) {
                    entry.next = (index + 1) % entry.history.len();
                }
            }
            Ok(())
        };
        let recovery = self.reconcile_approvals_ordered(
            &initial,
            session,
            http,
            &stop,
            true,
            ApprovalReadOrder {
                next: plan.next,
                history_first: plan.history_first,
                budgeted: true,
                completed_history: &mut completed,
            },
        )?;
        if !stop() {
            // A fast completed scan already considered history; an ordinary
            // first-failure result keeps the existing current-first retry
            // rule. Only budget exhaustion owes history its full next turn.
            let mut progress = self.approval_poll_progress();
            if self.portal_link_ticket() != session {
                return Err(VaultError::Cancelled);
            }
            if let Some(entry) = progress.get_mut(&link_id) {
                if entry.matches(session, &initial) {
                    entry.history_first = false;
                }
            }
        }
        // Publish only the persisted state, read again in the same session.
        // Read directly: a save during this check that reached only one copy
        // has just put the vault into read-only recovery, which the caller
        // must be told, with the state that was saved.
        if self.portal_link_ticket() != session {
            return Err(VaultError::Cancelled);
        }
        before_summary();
        let (current, in_recovery, capture) = {
            let guard = self.session();
            // session() may itself invalidate a poisoned session. Check the
            // original owner under this guard before cloning or capturing.
            if self.portal_link_ticket() != session {
                return Err(VaultError::Cancelled);
            }
            let open = guard.as_ref().ok_or(VaultError::Locked)?;
            let current = open
                .manifest
                .portal_links
                .iter()
                .find(|l| l.id == link_id && l.clinic.is_some())
                .cloned()
                .ok_or(VaultError::NotFound)?;
            (
                current,
                open.recovery.is_some(),
                self.reserve_snapshot_capture()?,
            )
        };
        let mut link = self.link_summary(&current);
        let open = !link.clinic_approved
            && matches!(
                link.approval_status,
                Some(
                    crate::portal_approval::ApprovalState::Pending
                        | crate::portal_approval::ApprovalState::ChallengeReady
                )
            );
        // The portal's clock when it can stand for it, else this device's:
        // the same choice the restart makes.
        let local_now = crate::now_ms() / 1000;
        let portal_now = current.approval.as_ref().and_then(|attempt| {
            crate::portal_approval::deciding_portal_time(
                http.portal_time(),
                &current,
                attempt,
                !recovery.missing,
                local_now,
            )
        });
        link.approval_can_restart =
            crate::portal_approval::can_restart(&current, portal_now.unwrap_or(local_now));
        let mut expires_in_ms = None;
        if let (Some(attempt), Some(portal_now)) = (&current.approval, portal_now) {
            if open && !recovery.missing && recovery.deferred.is_none() {
                let end = crate::portal_approval::request_expires_at(&current, attempt);
                expires_in_ms = Some(end.saturating_sub(portal_now) * 1000);
            }
        }
        Ok(ApprovalCheck {
            capture,
            link,
            expires_in_ms,
            issue: if recovery.missing {
                Some(VaultError::ApprovalRequestMissing)
            } else {
                recovery.deferred
            },
            recovery: in_recovery,
        })
    }
    fn approval_error(link: &StoredLink, missing: bool) -> Result<(), VaultError> {
        if crate::portal_approval::currently_approved(link) {
            return Ok(());
        }
        if link
            .approval
            .iter()
            .chain(link.approval_history.iter())
            .any(|a| a.acceptance.is_some())
        {
            return Err(VaultError::ApprovalNeedsClinic);
        }
        if let Some(attempt) = &link.approval {
            if attempt.state().terminal_failure() {
                return Err(VaultError::ApprovalTerminal(
                    attempt.state(),
                    attempt.reason,
                ));
            }
            if missing {
                return Err(VaultError::ApprovalRequestMissing);
            }
        }
        Ok(())
    }
    fn save_approval_state(
        &self,
        old: &StoredLink,
        next: StoredLink,
        session: u64,
        restarted: bool,
    ) -> Result<StoredLink, VaultError> {
        if &next == old {
            return Ok(next);
        }
        self.mutate_recorded(|m, entries| {
            if self.portal_link_ticket() != session {
                return Err(VaultError::Cancelled);
            }
            let current = m
                .portal_links
                .iter_mut()
                .find(|l| l.id == old.id)
                .ok_or(VaultError::NotFound)?;
            if current != old {
                return Err(VaultError::Invalid);
            }
            let newly_accepted =
                next.approval
                    .iter()
                    .chain(next.approval_history.iter())
                    .any(|a| {
                        a.acceptance.is_some()
                            && !old.approval.iter().chain(old.approval_history.iter()).any(
                                |before| {
                                    before.request_id == a.request_id
                                        && before.acceptance == a.acceptance
                                },
                            )
                    });
            let event = if restarted {
                HistoryEvent::DeviceApprovalRequestRestarted
            } else if old.approval.is_none() {
                HistoryEvent::DeviceApprovalRequested
            } else if newly_accepted {
                HistoryEvent::DeviceApprovalVerified
            } else {
                HistoryEvent::DeviceApprovalStatusChanged
            };
            let mut entry = HistoryEntry::new(event, crate::now_ms());
            entry.portal_link_id = Some(old.id);
            entry.how = Some(
                next.approval
                    .as_ref()
                    .map(|a| a.state().code())
                    .unwrap_or("pending")
                    .into(),
            );
            entries.push(entry);
            *current = next.clone();
            Ok(next)
        })
    }
    /// Reads the portal's status of each request of `link` not yet accepted
    /// (the current one, then kept older ones) and saves what changed. A
    /// portal asking to wait ends it at once; with `stop_early`, so does any
    /// other failure (the status check); otherwise the first is kept and the
    /// rest are still read.
    fn reconcile_approvals(
        &self,
        link: &StoredLink,
        session: u64,
        http: &impl ApprovalExchange,
        stop_early: bool,
    ) -> Result<ApprovalReconciliation, VaultError> {
        self.reconcile_approvals_controlled(link, session, http, &|| false, stop_early)
    }

    fn reconcile_approvals_controlled(
        &self,
        link: &StoredLink,
        session: u64,
        http: &impl ApprovalExchange,
        stop: &dyn Fn() -> bool,
        stop_early: bool,
    ) -> Result<ApprovalReconciliation, VaultError> {
        let mut completed = |_| Ok(());
        self.reconcile_approvals_ordered(
            link,
            session,
            http,
            stop,
            stop_early,
            ApprovalReadOrder {
                next: 0,
                history_first: false,
                budgeted: false,
                completed_history: &mut completed,
            },
        )
    }

    fn reconcile_approvals_ordered(
        &self,
        link: &StoredLink,
        session: u64,
        http: &impl ApprovalExchange,
        stop: &dyn Fn() -> bool,
        stop_early: bool,
        order: ApprovalReadOrder<'_>,
    ) -> Result<ApprovalReconciliation, VaultError> {
        if self.portal_link_ticket() != session || (stop() && !order.budgeted) {
            return Err(VaultError::Cancelled);
        }
        if crate::portal_approval::currently_approved(link) {
            return Ok(ApprovalReconciliation {
                saved: link.clone(),
                missing: false,
                deferred: None,
            });
        }
        let cancelled = || stop() || self.portal_link_ticket() != session;
        let mut saved = link.clone();
        let mut missing = false;
        let mut deferred = None;
        let current = link
            .approval
            .as_ref()
            .filter(|a| a.acceptance.is_none())
            .map(|_| ApprovalRead::Current);
        let len = link.approval_history.len();
        let history = (0..len)
            .map(|offset| (order.next + offset) % len)
            .filter(|&i| link.approval_history[i].acceptance.is_none())
            .map(ApprovalRead::History);
        let mut reads = Vec::with_capacity(len + 1);
        if !order.history_first {
            reads.extend(current);
        }
        reads.extend(history);
        if order.history_first {
            reads.extend(current);
        }
        for read in reads {
            // Only a poll's own network budget may yield partial progress.
            // An actual ended session always refuses, even at the deadline.
            if cancelled() {
                if self.portal_link_ticket() != session || !order.budgeted {
                    return Err(VaultError::Cancelled);
                }
                return Ok(ApprovalReconciliation {
                    saved,
                    missing,
                    deferred: Some(VaultError::Portal(portal_link::LinkError::Network)),
                });
            }
            let attempt = match read {
                ApprovalRead::Current => link.approval.as_ref().unwrap(),
                ApprovalRead::History(i) => &link.approval_history[i],
            };
            let reply = http.get(&saved, attempt, &cancelled);
            if cancelled() {
                if self.portal_link_ticket() != session || !order.budgeted {
                    return Err(VaultError::Cancelled);
                }
                return Ok(ApprovalReconciliation {
                    saved,
                    missing,
                    deferred: Some(VaultError::Portal(portal_link::LinkError::Network)),
                });
            }
            match reply {
                Ok(reply) => {
                    if let Some(reply) = reply {
                        let mut next = saved.clone();
                        match read {
                            ApprovalRead::Current => next.approval = Some(reply),
                            ApprovalRead::History(i) => next.approval_history[i] = reply,
                        }
                        saved = self.save_approval_state(&saved, next, session, false)?;
                    } else if matches!(read, ApprovalRead::Current) {
                        missing = true;
                    }
                    if let ApprovalRead::History(i) = read {
                        (order.completed_history)(i)?;
                    }
                }
                Err(error @ VaultError::Portal(portal_link::LinkError::RateLimited(_))) => {
                    return Ok(ApprovalReconciliation {
                        saved,
                        missing,
                        deferred: Some(error),
                    });
                }
                Err(error) if crate::portal_pickup::is_per_link_failure(&error) => {
                    if stop_early {
                        return Ok(ApprovalReconciliation {
                            saved,
                            missing,
                            deferred: Some(error),
                        });
                    }
                    if deferred.is_none() {
                        deferred = Some(error);
                    }
                }
                Err(error) => return Err(error),
            }
            if crate::portal_approval::currently_approved(&saved) {
                return Ok(ApprovalReconciliation {
                    saved,
                    missing: false,
                    deferred: None,
                });
            }
        }
        Ok(ApprovalReconciliation {
            saved,
            missing,
            deferred,
        })
    }
    fn request_staff_approval_using(
        &self,
        link_id: Uuid,
        session: u64,
        restart: bool,
        http: &impl ApprovalExchange,
    ) -> Result<(), VaultError> {
        let initial = self
            .delivery_links(session)?
            .into_iter()
            .find(|l| l.id == link_id)
            .ok_or(VaultError::NotFound)?;
        let recovery = self.reconcile_approvals(&initial, session, http, false)?;
        let mut link = recovery.saved;
        if crate::portal_approval::currently_approved(&link) {
            return Ok(());
        }
        if link
            .approval
            .iter()
            .chain(link.approval_history.iter())
            .any(|a| a.acceptance.is_some())
        {
            return Err(VaultError::ApprovalNeedsClinic);
        }
        if let Some(error) = recovery.deferred {
            return Err(error);
        }
        let now = crate::now_ms() / 1000;
        if restart {
            let prior = link.approval.as_ref().ok_or(VaultError::Invalid)?;
            if prior.state() == crate::portal_approval::ApprovalState::Refused {
                return Err(VaultError::ApprovalTerminal(prior.state(), prior.reason));
            }
            // The portal's word, and its clock, decide whether the request
            // is still open (#131). It would accept a second open request
            // for this device, so none is started while the one it has can
            // still be approved. Its clock is used only when it can stand
            // for it (`portal_clock`); otherwise, or when it does not have
            // the request, this device's clock decides, so a stuck or far-off
            // date can never hold a new request back for good.
            let clock = crate::portal_approval::deciding_portal_time(
                http.portal_time(),
                &link,
                prior,
                !recovery.missing,
                now,
            );
            if !crate::portal_approval::request_ended(&link, prior, clock.unwrap_or(now)) {
                // "Still open on the portal" only when the portal has it.
                return Err(if recovery.missing {
                    VaultError::ApprovalRequestMissing
                } else {
                    VaultError::ApprovalStillOpen
                });
            }
            if link.approval_history.len() + 1 >= crate::portal_approval::MAX_APPROVAL_REQUESTS {
                return Err(VaultError::ApprovalNeedsClinic);
            }
            let mut next = link.clone();
            next.approval_history.push(prior.clone());
            let version = http.contract_version(&link, &|| self.portal_link_ticket() != session);
            // A v2 request no challenge ever answered (the clinic's CARLOS may not take v2 yet)
            // is not repeated: the next one goes back to v1, which every clinic takes.
            let version = if crate::portal_approval::stay_on_v1(&link) {
                crate::portal_approval::CONTRACT_V1
            } else {
                version
            };
            next.approval = Some(crate::portal_approval::create(&link, now, version)?);
            link = self.save_approval_state(&link, next, session, true)?;
        } else if link.approval.is_none() {
            let mut next = link.clone();
            let version = http.contract_version(&link, &|| self.portal_link_ticket() != session);
            // The same rule as a restart (nothing earlier here, so v2 when the portal lists it).
            let version = if crate::portal_approval::stay_on_v1(&link) {
                crate::portal_approval::CONTRACT_V1
            } else {
                version
            };
            next.approval = Some(crate::portal_approval::create(&link, now, version)?);
            link = self.save_approval_state(&link, next, session, false)?;
        } else {
            Self::approval_error(&link, false)?;
        }
        // A saved request is always retried byte-for-byte, including after its
        // local clock expiry. Only explicit restart creates another ID.
        self.delivery_links(session)?;
        let attempt = link.approval.as_ref().ok_or(VaultError::Invalid)?;
        let anchor = self.delivery_anchor(&link, session)?;
        let reply = http.post(&link, attempt, &anchor, &|| {
            self.portal_link_ticket() != session
        })?;
        let mut next = link.clone();
        next.approval = Some(reply);
        let saved = self.save_approval_state(&link, next, session, false)?;
        Self::approval_error(&saved, false)
    }
    pub(crate) fn refresh_staff_approval_for_check(
        &self,
        link: &StoredLink,
        session: u64,
        http: &impl ApprovalExchange,
    ) -> Result<(StoredLink, Option<VaultError>), VaultError> {
        self.refresh_staff_approval_controlled(link, session, http, &|| false)
    }

    pub(crate) fn refresh_staff_approval_controlled(
        &self,
        link: &StoredLink,
        session: u64,
        http: &impl ApprovalExchange,
        stop: &dyn Fn() -> bool,
    ) -> Result<(StoredLink, Option<VaultError>), VaultError> {
        let recovery = self.reconcile_approvals_controlled(link, session, http, stop, false)?;
        // The portal asked to wait: this link's document check stops here
        // too, rather than asking it again at once.
        if let Some(error @ VaultError::Portal(portal_link::LinkError::RateLimited(_))) =
            recovery.deferred
        {
            return Err(error);
        }
        Self::approval_error(&recovery.saved, recovery.missing)?;
        Ok((recovery.saved, recovery.deferred))
    }
    #[cfg(test)]
    fn refresh_staff_approval_using(
        &self,
        link: &StoredLink,
        session: u64,
        http: &impl ApprovalExchange,
    ) -> Result<StoredLink, VaultError> {
        let (saved, warning) = self.refresh_staff_approval_for_check(link, session, http)?;
        if let Some(error) = warning {
            return Err(error);
        }
        Ok(saved)
    }
}

#[cfg(test)]
mod approval_recovery_tests {
    use super::*;
    use crate::portal_approval::{self, ApprovalReason as Reason, ApprovalState as State, Attempt};
    use std::collections::VecDeque;
    const PASSWORD: &str = "meadow-planet-copper-window-743";
    /// The desktop notice for a newly filed delivery; uses the helpers below.
    #[cfg(desktop)]
    mod arrival_notice_tests;
    /// The manual check against a list of deliveries it cannot trust; uses the helpers below.
    mod pickup_listing_tests;
    enum Reply {
        Accepted,
        /// Says "accepted" with a proof that is not this request's signed
        /// acceptance (#131): it must never count as approval.
        UnverifiedAccepted,
        Pending,
        /// "Challenge ready" with this clinic-signed challenge.
        ChallengeReady(String),
        Terminal(State, Reason),
        Missing,
        Network,
        RateLimited(Option<u64>),
        /// The portal answered with another status (maintenance, a refused
        /// device assertion…).
        Refused(u16),
        /// The portal says this device was removed from the account.
        DeviceRemoved,
        /// "Accepted" with this signed challenge and acceptance.
        AcceptedWith(String, String),
    }
    struct Script<'a> {
        gets: Mutex<VecDeque<Reply>>,
        posts: Mutex<VecDeque<Reply>>,
        calls: Mutex<Vec<(&'static str, Uuid, String)>>,
        lock_on_get: Option<&'a VaultStore>,
        check_saved_on_post: Option<&'a VaultStore>,
        /// The portal's clock its replies give (Unix seconds).
        portal_time: Option<u64>,
        /// Other clinic work tried while a status read is under way.
        busy_on_get: Option<(&'a VaultStore, Uuid)>,
        /// Replies to sent codes, in order; a code sent with none left fails
        /// the test.
        code_replies: Mutex<VecDeque<Result<(), VaultError>>>,
        /// Each code sent: request id, the 6 digits, and the vault anchor.
        sent_codes: Mutex<Vec<(Uuid, String, String)>>,
    }
    impl<'a> Script<'a> {
        fn new(gets: Vec<Reply>, posts: Vec<Reply>) -> Self {
            Self {
                gets: Mutex::new(gets.into()),
                posts: Mutex::new(posts.into()),
                calls: Mutex::new(Vec::new()),
                lock_on_get: None,
                check_saved_on_post: None,
                portal_time: None,
                busy_on_get: None,
                code_replies: Mutex::new(VecDeque::new()),
                sent_codes: Mutex::new(Vec::new()),
            }
        }
        fn response(
            reply: Reply,
            link: &StoredLink,
            attempt: &Attempt,
        ) -> Result<Option<Attempt>, VaultError> {
            let fixture: serde_json::Value = serde_json::from_str(include_str!(
                "../../tests/fixtures/device-approval-contract-v1.json"
            ))
            .unwrap();
            let body = match reply {
                Reply::Missing => return Ok(None),
                Reply::Network => return Err(VaultError::Portal(portal_link::LinkError::Network)),
                Reply::Refused(status) => {
                    return Err(VaultError::Portal(portal_link::LinkError::HttpRefused(
                        status, None,
                    )))
                }
                Reply::DeviceRemoved => {
                    return Err(VaultError::Portal(portal_link::LinkError::DeviceRemoved))
                }
                Reply::RateLimited(wait) => {
                    return Err(VaultError::Portal(portal_link::LinkError::RateLimited(
                        wait,
                    )))
                }
                Reply::Accepted => {
                    serde_json::json!({"request_id":attempt.request_id,"status":"accepted","challenge":fixture["flows"]["first"]["challenge"]["compact"],"acceptance":fixture["flows"]["first"]["acceptance"]["compact"],"reason":null})
                }
                Reply::UnverifiedAccepted => {
                    // The clinic-signed challenge offered as the acceptance.
                    let challenge = &fixture["flows"]["first"]["challenge"]["compact"];
                    serde_json::json!({"request_id":attempt.request_id,"status":"accepted","challenge":challenge,"acceptance":challenge,"reason":null})
                }
                Reply::Pending => {
                    serde_json::json!({"request_id":attempt.request_id,"status":"pending","challenge":null,"acceptance":null,"reason":null})
                }
                Reply::AcceptedWith(challenge, acceptance) => {
                    serde_json::json!({"request_id":attempt.request_id,"status":"accepted","challenge":challenge,"acceptance":acceptance,"reason":null})
                }
                Reply::ChallengeReady(challenge) => {
                    serde_json::json!({"request_id":attempt.request_id,"status":"challenge_ready","challenge":challenge,"acceptance":null,"reason":null})
                }
                Reply::Terminal(state, reason) => {
                    serde_json::json!({"request_id":attempt.request_id,"status":state,"challenge":null,"acceptance":null,"reason":reason})
                }
            };
            // Exercise the real strict HTTP response/proof parser. The script
            // supplies only synthetic wire replies, never a trusted boolean.
            decode(link, attempt, &serde_json::to_vec(&body).unwrap()).map(Some)
        }
    }
    fn decode(link: &StoredLink, attempt: &Attempt, bytes: &[u8]) -> Result<Attempt, VaultError> {
        portal_approval::parse_status(link, attempt, bytes)
    }
    impl ApprovalExchange for Script<'_> {
        fn get(
            &self,
            link: &StoredLink,
            attempt: &Attempt,
            _: &dyn Fn() -> bool,
        ) -> Result<Option<Attempt>, VaultError> {
            self.calls
                .lock()
                .unwrap()
                .push(("GET", attempt.request_id, attempt.intent.clone()));
            if let Some(store) = self.lock_on_get {
                store.lock();
            }
            if let Some((store, link_id)) = self.busy_on_get {
                let session = store.portal_link_ticket();
                let busy =
                    |error| matches!(error, VaultError::Portal(portal_link::LinkError::Busy));
                assert!(busy(
                    store
                        .request_staff_approval(link_id, session)
                        .err()
                        .unwrap()
                ));
                assert!(busy(
                    store
                        .restart_staff_approval(link_id, session)
                        .err()
                        .unwrap()
                ));
                // A manual document check shares the guard. Main's rule waits
                // for it (up to 10 s) and then refuses; a clock that jumps past
                // the wait shows the refusal without sleeping.
                let clock = std::cell::Cell::new(std::time::Instant::now());
                let jump = || {
                    let at = clock.get();
                    clock.set(at + std::time::Duration::from_secs(11));
                    at
                };
                assert!(store
                    .collection
                    .manual_acquire(&store.portal_check_running, jump, || {})
                    .is_none());
                assert!(busy(
                    store.poll_staff_approval(link_id, session).err().unwrap()
                ));
                assert!(busy(
                    store
                        .submit_approval_code(link_id, "000000000", session)
                        .err()
                        .unwrap()
                ));
            }
            Self::response(
                self.gets
                    .lock()
                    .unwrap()
                    .pop_front()
                    .expect("unexpected GET"),
                link,
                attempt,
            )
        }
        fn post(
            &self,
            link: &StoredLink,
            attempt: &Attempt,
            _: &str,
            _: &dyn Fn() -> bool,
        ) -> Result<Attempt, VaultError> {
            if let Some(store) = self.check_saved_on_post {
                let saved = store.delivery_links(store.portal_link_ticket()).unwrap();
                assert_eq!(
                    saved[0].approval.as_ref().unwrap().intent,
                    attempt.intent,
                    "intent must be durable before HTTP"
                );
                assert!(crate::vault::history_events_for_test(store)
                    .iter()
                    .any(|e| e.event == HistoryEvent::DeviceApprovalRequested));
            }
            self.calls
                .lock()
                .unwrap()
                .push(("POST", attempt.request_id, attempt.intent.clone()));
            Self::response(
                self.posts
                    .lock()
                    .unwrap()
                    .pop_front()
                    .expect("unexpected POST"),
                link,
                attempt,
            )?
            .ok_or(VaultError::Invalid)
        }
        fn portal_time(&self) -> Option<u64> {
            self.portal_time
        }
        fn submit_code(
            &self,
            _: &StoredLink,
            attempt: &Attempt,
            code_r: &str,
            anchor: &str,
            _: &dyn Fn() -> bool,
        ) -> Result<(), VaultError> {
            self.sent_codes.lock().unwrap().push((
                attempt.request_id,
                code_r.to_owned(),
                anchor.to_owned(),
            ));
            self.code_replies
                .lock()
                .unwrap()
                .pop_front()
                .expect("unexpected code sent")
        }
    }
    /// A vault whose one link has an open request that the clinic answered
    /// with a code challenge (clinic code v1), and the code that matches it.
    fn code_setup() -> (tempfile::TempDir, VaultStore, StoredLink, String) {
        let (_, mut link, mut attempt) = portal_approval::first_fixture();
        attempt.challenge = Some(portal_approval::fixture_challenge_with(|c| {
            c["approval_kind"] = "code".into()
        }));
        attempt.status = Some(State::ChallengeReady);
        link.approval = Some(attempt.clone());
        let temp = tempfile::tempdir().unwrap();
        let store = VaultStore::new(temp.path().join("vault"));
        store.create(PASSWORD, "FAKE Code Patient", 1).unwrap();
        store
            .mutate_recorded(|m, _| {
                m.portal_links.push(link.clone());
                Ok(())
            })
            .unwrap();
        let code = code_for(&link, &link.clinic.as_ref().unwrap().clinic_keys[0].kid);
        (temp, store, link, code)
    }
    /// The 9-digit code `482193` + check digits made with `kid` for this
    /// link's device and current request.
    fn code_for(link: &StoredLink, kid: &str) -> String {
        let attempt = link.approval.as_ref().unwrap();
        format!(
            "482193{}",
            portal_approval::code_check(
                kid,
                &link.keys.device_key_id(),
                &attempt.request_id.to_string(),
                "482193"
            )
            .as_str()
        )
    }
    fn shown(store: &VaultStore) -> portal_link::LinkSummary {
        store.snapshot().unwrap().portal_links.remove(0)
    }
    #[test]
    fn should_check_a_code_natively_and_never_send_one_that_does_not_match_this_clinic() {
        let (_temp, store, link, code) = code_setup();
        let attempt = link.approval.as_ref().unwrap();
        let session = store.portal_link_ticket();
        let script = Script::new(vec![], vec![]);
        let submit =
            |typed: &str| store.submit_approval_code_using(link.id, typed, session, &script);
        // Not 9 digits: refused before any check, and not counted.
        for typed in ["48219364", "482 193 64x", ""] {
            assert!(matches!(submit(typed), Err(VaultError::Invalid)));
        }
        // A code made for another clinic key (a look-alike portal's), another
        // device, another request, or with a digit wrong.
        let other_device = portal_approval::code_check(
            &link.clinic.as_ref().unwrap().clinic_keys[0].kid,
            "FAKE-device-key-0002",
            &attempt.request_id.to_string(),
            "482193",
        );
        let other_request = portal_approval::code_check(
            &link.clinic.as_ref().unwrap().clinic_keys[0].kid,
            &link.keys.device_key_id(),
            &Uuid::new_v4().to_string(),
            "482193",
        );
        let mut typo = code.clone().into_bytes();
        typo[0] = if typo[0] == b'9' { b'0' } else { typo[0] + 1 };
        let wrong = [
            code_for(&link, "FAKE-kid-clinic-B-0001"),
            format!("482193{}", other_device.as_str()),
            format!("482193{}", other_request.as_str()),
            String::from_utf8(typo).unwrap(),
        ]
        .into_iter()
        .filter(|candidate| candidate != &code)
        .collect::<Vec<_>>();
        assert!(wrong.len() >= 3, "the check digits tell these apart");
        let mut tries = 0;
        for candidate in wrong.iter().cycle() {
            tries += 1;
            let result = submit(candidate);
            if tries < 5 {
                assert!(
                    matches!(result, Err(VaultError::ApprovalCodeMismatch)),
                    "{tries}"
                );
                assert!(!shown(&store).approval_code_locked);
            } else {
                // The fifth says that no more are taken.
                assert!(matches!(result, Err(VaultError::ApprovalCodeLocked)));
                break;
            }
        }
        assert!(shown(&store).approval_code_locked);
        // Now even the right code is refused, and still nothing was sent.
        assert!(matches!(submit(&code), Err(VaultError::ApprovalCodeLocked)));
        assert!(script.sent_codes.lock().unwrap().is_empty());
        let summary = shown(&store);
        assert!(summary.approval_by_code && !summary.approval_code_submitted);
    }
    #[test]
    fn should_send_a_matching_code_with_the_vault_anchor_and_show_it_submitted_until_accepted() {
        let (_temp, store, link, code) = code_setup();
        let attempt = link.approval.clone().unwrap();
        let session = store.portal_link_ticket();
        let script = Script::new(vec![], vec![]);
        script.code_replies.lock().unwrap().push_back(Ok(()));
        let summary = shown(&store);
        assert!(summary.approval_by_code);
        assert!(!summary.approval_code_submitted && !summary.approval_code_locked);
        // Typed as the email shows it.
        let typed = format!("{} {}-{}", &code[..3], &code[3..6], &code[6..]);
        store
            .submit_approval_code_using(link.id, &typed, session, &script)
            .unwrap();
        assert_eq!(
            *script.sent_codes.lock().unwrap(),
            vec![(
                attempt.request_id,
                "482193".to_owned(),
                store.delivery_anchor(&link, session).unwrap()
            )]
        );
        let summary = shown(&store);
        assert!(summary.approval_code_submitted && !summary.clinic_approved);
        // The usual status check then finds the clinic's code acceptance.
        let challenge = attempt.challenge.clone().unwrap();
        let acceptance = portal_approval::fixture_acceptance_with(&challenge, |a| {
            a["approval_kind"] = "code".into()
        });
        let check = Script::new(vec![Reply::AcceptedWith(challenge, acceptance)], vec![]);
        let found = store
            .poll_staff_approval_using(link.id, session, &check)
            .unwrap();
        assert!(found.link.clinic_approved && found.link.approval_by_code);
        assert!(saved(&store).summary().clinic_approved);
        // Approved: no code is taken any more, and none is sent.
        assert!(matches!(
            store.submit_approval_code_using(link.id, &code, session, &script),
            Err(VaultError::ApprovalCodeNotOpen)
        ));
        assert_eq!(script.sent_codes.lock().unwrap().len(), 1);
    }
    #[test]
    fn should_take_no_more_codes_once_the_portal_has_had_five() {
        let (_temp, store, link, code) = code_setup();
        let session = store.portal_link_ticket();
        let script = Script::new(vec![], vec![]);
        script
            .code_replies
            .lock()
            .unwrap()
            .push_back(Err(VaultError::ApprovalCodeLocked));
        assert!(matches!(
            store.submit_approval_code_using(link.id, &code, session, &script),
            Err(VaultError::ApprovalCodeLocked)
        ));
        assert!(shown(&store).approval_code_locked);
        assert!(matches!(
            store.submit_approval_code_using(link.id, &code, session, &script),
            Err(VaultError::ApprovalCodeLocked)
        ));
        assert_eq!(script.sent_codes.lock().unwrap().len(), 1);
        // The clinic's final refusal is kept with its reason.
        let check = Script::new(
            vec![Reply::Terminal(State::Refused, Reason::CodeAttempts)],
            vec![],
        );
        let found = store
            .poll_staff_approval_using(link.id, session, &check)
            .unwrap();
        assert_eq!(found.link.approval_status, Some(State::Refused));
        assert_eq!(found.link.approval_reason, Some(Reason::CodeAttempts));
    }
    #[test]
    fn should_send_no_code_for_a_request_that_is_not_waiting_for_one() {
        // Staff approval, and a request with no challenge yet.
        let (_temp, store, link, _) = setup(true);
        let session = store.portal_link_ticket();
        let script = Script::new(vec![], vec![]);
        let code = code_for(&link, &link.clinic.as_ref().unwrap().clinic_keys[0].kid);
        assert!(matches!(
            store.submit_approval_code_using(link.id, &code, session, &script),
            Err(VaultError::ApprovalCodeNotOpen)
        ));
        let mut staff = link.clone();
        let attempt = staff.approval.as_mut().unwrap();
        attempt.challenge = Some(portal_approval::fixture_challenge_with(|_| {}));
        attempt.status = Some(State::ChallengeReady);
        store
            .mutate_recorded(|m, _| {
                m.portal_links[0] = staff.clone();
                Ok(())
            })
            .unwrap();
        assert!(!shown(&store).approval_by_code);
        assert!(matches!(
            store.submit_approval_code_using(link.id, &code, session, &script),
            Err(VaultError::ApprovalCodeNotOpen)
        ));
        // A locked vault takes none either.
        let (_temp, store, link, code) = code_setup();
        let session = store.portal_link_ticket();
        store.lock();
        assert!(store
            .submit_approval_code_using(link.id, &code, session, &script)
            .is_err());
        assert!(script.sent_codes.lock().unwrap().is_empty());
    }
    fn new_connect_store() -> (tempfile::TempDir, VaultStore) {
        let temp = tempfile::tempdir().unwrap();
        let store = VaultStore::new(temp.path().join("vault"));
        store.create(PASSWORD, "FAKE Connect Patient", 1).unwrap();
        (temp, store)
    }

    fn finish_connect_link(
        store: &VaultStore,
        session: u64,
    ) -> Result<portal_link::LinkSummary, VaultError> {
        store.link_portal_using(
            "https://fake.example",
            "FAKE0001-FAKE7-Q2M4K",
            "myCarlos FAKE device",
            None,
            (crate::now_ms(), session),
            |_, device_id, _| {
                let (_, fixture, _) = portal_approval::first_fixture();
                let mut clinic = fixture.clinic.unwrap();
                clinic.device_key_id = device_id.to_owned();
                Ok(clinic)
            },
        )
    }

    #[test]
    fn connect_submits_only_for_the_exact_durably_linked_device_without_granting_approval() {
        let (_temp, store) = new_connect_store();
        let session = store.portal_link_ticket();
        let mut http = Script::new(vec![], vec![Reply::Pending]);
        http.check_saved_on_post = Some(&store);
        let (result, error) = store
            .connect_portal_using(session, || finish_connect_link(&store, session), &http)
            .unwrap();
        assert!(error.is_none());
        assert!(!result.incomplete && result.approval_requested && !result.clinic_approved);
        let current = saved(&store);
        assert_eq!(current.id, result.id);
        assert_eq!(current.keys.device_key_id(), result.device_key_id);
        assert_eq!(
            store
                .session()
                .as_ref()
                .unwrap()
                .manifest
                .portal_links
                .len(),
            1
        );
        assert!(current.approval_history.is_empty());
        let calls = http.calls.lock().unwrap();
        assert_eq!(calls.len(), 1);
        assert_eq!(
            calls[0],
            (
                "POST",
                current.approval.as_ref().unwrap().request_id,
                current.approval.as_ref().unwrap().intent.clone()
            )
        );
    }

    #[test]
    fn connect_lost_approval_reply_keeps_the_original_link_keys_and_request_for_retry_after_reopen()
    {
        let (_temp, store) = new_connect_store();
        let session = store.portal_link_ticket();
        let http = Script::new(vec![], vec![Reply::Network]);
        let (result, error) = store
            .connect_portal_using(session, || finish_connect_link(&store, session), &http)
            .unwrap();
        assert!(matches!(
            error,
            Some(VaultError::Portal(portal_link::LinkError::Network))
        ));
        let original = saved(&store);
        assert_eq!(original.id, result.id);
        assert!(!result.incomplete && result.approval_requested && !result.clinic_approved);
        let store = restart(store);
        let http = Script::new(vec![Reply::Missing], vec![Reply::Pending]);
        store
            .request_staff_approval_using(result.id, store.portal_link_ticket(), false, &http)
            .unwrap();
        let retried = saved(&store);
        assert_eq!(original.id, retried.id);
        assert_eq!(original.keys.device_key_id(), retried.keys.device_key_id());
        assert_eq!(
            original.approval.as_ref().unwrap().request_id,
            retried.approval.as_ref().unwrap().request_id
        );
        assert_eq!(
            original.approval.as_ref().unwrap().intent,
            retried.approval.as_ref().unwrap().intent
        );
        assert!(retried.approval_history.is_empty());
        assert_eq!(
            store
                .session()
                .as_ref()
                .unwrap()
                .manifest
                .portal_links
                .len(),
            1
        );
    }

    #[test]
    fn connect_lock_and_reopen_between_link_and_request_never_posts_in_the_new_session() {
        let (_temp, store) = new_connect_store();
        let store = Arc::new(store);
        let session = store.portal_link_ticket();
        let locker = Arc::clone(&store);
        AT_TEST_BOUNDARY.with(|slot| {
            *slot.borrow_mut() = Some((
                "portal.connected-before-approval",
                Box::new(move || {
                    locker.lock();
                    locker.unlock(PASSWORD).unwrap();
                }),
            ));
        });
        let http = Script::new(vec![], vec![]);
        let result =
            store.connect_portal_using(session, || finish_connect_link(&store, session), &http);
        assert!(matches!(result, Err(VaultError::Cancelled)));
        assert!(http.calls.lock().unwrap().is_empty());
        let current = saved(&store);
        assert!(!current.summary().incomplete);
        assert!(current.approval.is_none());
        assert_eq!(
            store
                .session()
                .as_ref()
                .unwrap()
                .manifest
                .portal_links
                .len(),
            1
        );
    }

    #[test]
    fn connect_lost_link_reply_keeps_incomplete_attempt_without_requesting_approval() {
        let (_temp, store) = new_connect_store();
        let session = store.portal_link_ticket();
        let http = Script::new(vec![], vec![]);
        let result = store.connect_portal_using(
            session,
            || {
                store.link_portal_using(
                    "https://fake.example",
                    "FAKE0001-FAKE7-Q2M4K",
                    "myCarlos",
                    None,
                    (crate::now_ms(), session),
                    |_, _, _| Err(portal_link::LinkError::Network),
                )
            },
            &http,
        );
        assert!(matches!(
            result,
            Err(VaultError::Portal(portal_link::LinkError::Network))
        ));
        assert!(http.calls.lock().unwrap().is_empty());
        let guard = store.session();
        let links = &guard.as_ref().unwrap().manifest.portal_links;
        assert_eq!(links.len(), 1);
        assert!(links[0].summary().incomplete && links[0].approval.is_none());
        drop(guard);
        assert!(
            store.start_portal_work().is_ok(),
            "failed work releases admission"
        );
    }

    #[test]
    fn connect_shared_admission_rejects_repeated_callbacks_and_other_portal_work_without_queuing() {
        let (_temp, store) = new_connect_store();
        let session = store.portal_link_ticket();
        let running = store.start_portal_work().unwrap();
        let stale = session.wrapping_add(1);
        let busy = |error| matches!(error, VaultError::Portal(portal_link::LinkError::Busy));
        assert!(busy(
            store
                .connect_portal_using(
                    stale,
                    || panic!("duplicate link must not generate keys"),
                    &Script::new(vec![], vec![])
                )
                .err()
                .unwrap()
        ));
        assert!(busy(
            store
                .link_portal(
                    "https://fake.example",
                    "FAKE0001-FAKE7-Q2M4K",
                    "myCarlos",
                    None,
                    1,
                    stale
                )
                .err()
                .unwrap()
        ));
        assert!(busy(
            store
                .request_staff_approval(Uuid::nil(), stale)
                .err()
                .unwrap()
        ));
        assert!(busy(
            store
                .restart_staff_approval(Uuid::nil(), stale)
                .err()
                .unwrap()
        ));
        // A manual document check shares the guard. It waits for it (main's
        // manual rule, up to 10 s) and then refuses; a clock that jumps past
        // the wait shows the refusal without sleeping.
        let clock = std::cell::Cell::new(Instant::now());
        let jump = || {
            let at = clock.get();
            clock.set(at + Duration::from_secs(11));
            at
        };
        assert!(store
            .collection
            .manual_acquire(&store.portal_check_running, jump, || {})
            .is_none());
        assert!(
            store.snapshot().unwrap().portal_links.is_empty(),
            "local records remain readable"
        );
        drop(running);
        let http = Script::new(vec![], vec![Reply::Pending]);
        assert!(store
            .connect_portal_using(session, || finish_connect_link(&store, session), &http)
            .is_ok());
    }

    #[test]
    fn a_document_check_waits_for_other_portal_work_then_refuses_and_leaves_it_running() {
        let (_temp, store) = new_connect_store();
        let session = store.portal_link_ticket();
        let running = store.start_portal_work().unwrap();
        // The wait is the shared guard's: ten tries a second apart, then busy. The clock moves
        // only when the check pauses, so no real time passes.
        let clock = std::cell::Cell::new(Instant::now());
        let pauses = std::cell::Cell::new(0u32);
        let error = store
            .check_documents_using(
                session,
                || clock.get(),
                || {
                    pauses.set(pauses.get() + 1);
                    clock.set(clock.get() + Duration::from_secs(1));
                },
            )
            .err()
            .unwrap();
        assert!(matches!(error, VaultError::DocumentCheckBusy));
        assert_eq!(pauses.get(), 10);
        // The refusal took nothing from the work that was running, and local records still read.
        assert!(
            store.start_portal_work().is_err(),
            "the other work still holds the guard"
        );
        assert!(store.snapshot().unwrap().portal_links.is_empty());
        drop(running);
        assert!(
            store.start_portal_work().is_ok(),
            "the guard is free once that work ends"
        );
    }

    #[test]
    fn connect_recovery_mode_and_stale_tickets_never_link_or_request_approval() {
        for recovery in [false, true] {
            let (_temp, store) = new_connect_store();
            let session = store.portal_link_ticket();
            if recovery {
                store.session().as_mut().unwrap().recovery = Some(RecoveryReason::WriteFailed);
            } else {
                store.lock();
                store.unlock(PASSWORD).unwrap();
            }
            let before = store.session().as_ref().unwrap().manifest.clone();
            let http = Script::new(vec![], vec![]);
            let result = store.connect_portal_using(
                session,
                || {
                    store.link_portal_using(
                        "https://fake.example",
                        "FAKE0001-FAKE7-Q2M4K",
                        "myCarlos",
                        None,
                        (crate::now_ms(), session),
                        |_, _, _| panic!("ineligible session must not send HTTP"),
                    )
                },
                &http,
            );
            if recovery {
                assert!(matches!(result, Err(VaultError::RecoveryMode)));
            } else {
                assert!(matches!(
                    result,
                    Err(VaultError::Portal(portal_link::LinkError::Cancelled))
                ));
            }
            assert!(http.calls.lock().unwrap().is_empty());
            assert!(before == store.session().as_ref().unwrap().manifest);
        }
    }

    fn setup(saved: bool) -> (tempfile::TempDir, VaultStore, StoredLink, Attempt) {
        let (_, mut link, attempt) = portal_approval::first_fixture();
        if saved {
            link.approval = Some(attempt.clone());
        }
        let temp = tempfile::tempdir().unwrap();
        let store = VaultStore::new(temp.path().join("vault"));
        store.create(PASSWORD, "FAKE Approval Patient", 1).unwrap();
        store
            .mutate_recorded(|m, _| {
                m.portal_links.push(link.clone());
                Ok(())
            })
            .unwrap();
        (temp, store, link, attempt)
    }
    fn restart(store: VaultStore) -> VaultStore {
        let root = store.root.clone();
        store.lock();
        drop(store);
        let store = VaultStore::new(root);
        store.unlock(PASSWORD).unwrap();
        store
    }
    fn saved(store: &VaultStore) -> StoredLink {
        store
            .delivery_links(store.portal_link_ticket())
            .unwrap()
            .remove(0)
    }
    /// The contract's reference clock for the aid vectors.
    const NOW_MS: u64 = 1_792_454_400_000;
    fn pair_fixture() -> serde_json::Value {
        serde_json::from_str(include_str!(
            "../../tests/fixtures/reading-aid-pair-contract.json"
        ))
        .unwrap()
    }
    /// A vault holding the contract's original (delivery 6f1c2a7e): a real committed record
    /// (unit tests have no PDF helper for the contract's own document) whose custody is
    /// rewritten to the contract's original, with its receipt signed again.
    pub(super) fn vault_with_pair_original() -> (tempfile::TempDir, VaultStore, StoredLink, Uuid) {
        let pair = pair_fixture();
        let pair_link = wire::tests::fixture_link(&pair);
        let temp = tempfile::tempdir().unwrap();
        let store = VaultStore::new(temp.path().join("vault"));
        store.create(PASSWORD, "FAKE Aid Patient", 1).unwrap();
        let (other, record_id, _) = add_signed_pending_delivery(&store);
        let outer: wire::Outer =
            serde_json::from_value(pair["original_package"]["outer"].clone()).unwrap();
        let compact = pair["sender"]["original_manifest"]
            .as_str()
            .unwrap()
            .to_owned();
        let (payload, _) = wire::split_compact(&compact, 16 * 1024).unwrap();
        let manifest: wire::Manifest = serde_json::from_slice(&payload).unwrap();
        store
            .mutate_recorded(|m, _| {
                m.portal_links.retain(|l| l.id != other.id);
                m.portal_links.push(pair_link.clone());
                let head = m.history.head.clone();
                let record = m.records.iter_mut().find(|r| r.id == record_id).unwrap();
                let original = record.original_pdf.as_mut().unwrap();
                original.sha256 = manifest.document.sha256.clone();
                original.plaintext_size = manifest.document.size;
                let c = record.delivery.as_mut().unwrap();
                let anchor = pair_link
                    .keys
                    .anchor(&wire::head_bytes(&head).unwrap())
                    .unwrap();
                let claims = Receipt::new(&outer, &manifest, anchor, c.checked_at_ms / 1000);
                c.receipt = pair_link.keys.sign(&serde_json::to_vec(&claims).unwrap());
                c.link_id = pair_link.id;
                c.outer = outer.clone();
                c.manifest = manifest.clone();
                c.manifest_compact = compact.clone();
                c.anchor_head = head;
                Ok(())
            })
            .unwrap();
        (temp, store, pair_link, record_id)
    }
    /// A custody-only fixture with the contract's actual original bytes in
    /// normal encrypted objects. The older pair helper rewrites metadata only;
    /// receipt readback tests must keep bytes, digests and lengths coherent.
    /// This verifies the package envelope at its reference clock, not a new
    /// confined PDF-helper or installed-app delivery proof.
    pub(super) fn vault_with_readable_pair_original(
    ) -> (tempfile::TempDir, VaultStore, StoredLink, Uuid) {
        let (temp, store, link, record_id) = vault_with_pair_original();
        let pair = pair_fixture();
        let outer: wire::Outer =
            serde_json::from_value(pair["original_package"]["outer"].clone()).unwrap();
        let sealed = wire::decode(pair["original_package"]["blob"].as_str().unwrap()).unwrap();
        let opened = wire::open(&outer, &sealed, &link, &[], NOW_MS / 1000).unwrap();
        let (mut record, vault_id, keys) = {
            let guard = store.session();
            let open = guard.as_ref().unwrap();
            let record = open
                .manifest
                .records
                .iter()
                .find(|r| r.id == record_id)
                .unwrap()
                .clone();
            (
                record,
                open.manifest.vault_id,
                derive_keys(open.manifest.vault_id, &open.master_key).unwrap(),
            )
        };
        assert_eq!(
            record.delivery.as_ref().unwrap().manifest_compact,
            opened.manifest_compact
        );
        let objects = store.root.join("objects");
        record.object_name = format!("{}.mcobj", Uuid::new_v4());
        let mut key = Zeroizing::new([0; 32]);
        OsRng.fill_bytes(key.as_mut());
        let encrypted = encrypt_object(
            Box::new(io::Cursor::new(opened.pdf)),
            &objects.join(&record.object_name),
            ObjectContext {
                vault_id,
                record_id,
                profile_id: record.profile_id,
            },
            &key,
            &keys.fingerprint,
        )
        .unwrap();
        record.plaintext_size = encrypted.plaintext_size;
        record.fingerprint = BASE64.encode(encrypted.fingerprint);
        record.wrapped_object_key =
            wrap_secret(&keys.object_wrap, &key, record_id.as_bytes()).unwrap();
        record.original_pdf = Some(
            store
                .stage_original_pdf(
                    vault_id,
                    &keys,
                    &record,
                    &objects.join(&record.object_name),
                    &objects,
                )
                .unwrap(),
        );
        let original = record.original_pdf.as_ref().unwrap();
        assert_eq!(original.sha256, opened.manifest.document.sha256);
        assert_eq!(original.plaintext_size, opened.manifest.document.size);
        store
            .mutate_recorded(|m, _| {
                *m.records.iter_mut().find(|r| r.id == record_id).unwrap() = record;
                Ok(())
            })
            .unwrap();
        let pending = store
            .pending_receipts_checked(&link, store.portal_link_ticket())
            .unwrap();
        assert_eq!(
            (
                pending.ready.len(),
                pending.ready_aids.len(),
                pending.damaged
            ),
            (1, 0, 0)
        );
        (temp, store, link, record_id)
    }

    fn aid_vector(name: &str) -> (wire::Outer, Vec<u8>) {
        let pair = pair_fixture();
        let v = pair["packages"]["accept"]
            .as_array()
            .unwrap()
            .iter()
            .find(|v| v["name"] == name)
            .unwrap()
            .clone();
        (
            serde_json::from_value(v["outer"].clone()).unwrap(),
            wire::decode(v["blob"].as_str().unwrap()).unwrap(),
        )
    }
    fn stored_aid(store: &VaultStore, record_id: Uuid) -> Option<wire::AidCustody> {
        store
            .session()
            .as_ref()
            .unwrap()
            .manifest
            .records
            .iter()
            .find(|r| r.id == record_id)
            .unwrap()
            .reading_aid
            .clone()
    }
    #[test]
    fn a_reading_aid_is_filed_on_its_original_once_with_a_receipt_that_settles() {
        let (_temp, store, link, record_id) = vault_with_pair_original();
        let (outer, sealed) = aid_vector("a reading aid for a filed original");
        let session = store.portal_link_ticket();
        // The vector's clock is the contract's reference time; the receiver checks "now".
        let filed = store.receive_aid_at(&outer, &sealed, &link, session, NOW_MS);
        let filed = filed.unwrap_or_else(|e| panic!("{e:?}"));
        assert_eq!(filed, AidFiling::Filed);
        let kept = stored_aid(&store, record_id).unwrap();
        assert_eq!(kept.outer.delivery_id, outer.delivery_id);
        assert!(kept.receipt_outcome.is_none());
        let again = store
            .receive_aid_at(&outer, &sealed, &link, session, NOW_MS)
            .unwrap();
        assert_eq!(again, AidFiling::AlreadyFiled);
        assert_eq!(stored_aid(&store, record_id).unwrap().receipt, kept.receipt);
        let events = crate::vault::history_events_for_test(&store);
        assert_eq!(
            events
                .iter()
                .filter(|e| e.event == HistoryEvent::ReadingAidFiled)
                .count(),
            1
        );
        store
            .settle_aid_receipt(&link, &kept, wire::ReceiptOutcome::PickedUp, session)
            .unwrap();
        assert!(stored_aid(&store, record_id)
            .unwrap()
            .receipt_outcome
            .is_some());
        // It survives a restart: the validation of format 12 accepts what was written.
        let store = restart(store);
        let kept = stored_aid(&store, record_id).unwrap();
        assert_eq!(kept.outer.delivery_id, outer.delivery_id);
    }
    #[test]
    fn should_refuse_a_kept_reading_aid_that_no_longer_agrees_with_its_original_or_its_link() {
        // Checked on every read of the manifest: a vault edited on disk cannot keep an aid that
        // is not the one the clinic signed for this original, through this link.
        let (_temp, store, link, record_id) = vault_with_pair_original();
        let (outer, sealed) = aid_vector("a reading aid for a filed original");
        store
            .receive_aid_at(&outer, &sealed, &link, store.portal_link_ticket(), NOW_MS)
            .unwrap();
        let (record, links) = {
            let guard = store.session();
            let manifest = &guard.as_ref().unwrap().manifest;
            let record = manifest
                .records
                .iter()
                .find(|r| r.id == record_id)
                .unwrap()
                .clone();
            (record, manifest.portal_links.clone())
        };
        assert!(valid_aid_custody(&record, &links));
        let refused = |change: &dyn Fn(&mut StoredRecord, &mut Vec<StoredLink>)| {
            let (mut record, mut links) = (record.clone(), links.clone());
            change(&mut record, &mut links);
            !valid_aid_custody(&record, &links)
        };
        // No delivered original, no link for it, or a link with no clinic.
        assert!(refused(&|r, _| r.delivery = None));
        assert!(refused(&|r, _| r.original_pdf = None));
        assert!(refused(&|_, l| l.clear()));
        assert!(refused(&|_, l| l.iter_mut().for_each(|l| l.clinic = None)));
        // The aid itself: its own delivery id, its JSON, its anchor or its receipt changed.
        assert!(refused(&|r, _| {
            let original = r.delivery.as_ref().unwrap().outer.delivery_id.clone();
            r.reading_aid.as_mut().unwrap().outer.delivery_id = original;
        }));
        assert!(refused(&|r, _| r
            .reading_aid
            .as_mut()
            .unwrap()
            .json
            .push(' ')));
        assert!(refused(&|r, _| {
            r.reading_aid.as_mut().unwrap().anchor_head = "not a head".into()
        }));
        assert!(refused(&|r, _| {
            r.reading_aid.as_mut().unwrap().receipt = "a.b".into()
        }));
        // The original's signed times, which the aid's manifest repeats.
        assert!(refused(&|r, _| r
            .delivery
            .as_mut()
            .unwrap()
            .manifest
            .created_at += 1));
        assert!(refused(&|r, _| r
            .delivery
            .as_mut()
            .unwrap()
            .manifest
            .expires_at += 1));
        // A plain record with no aid is not this check's business.
        assert!(!refused(&|r, _| r.reading_aid = None));
    }
    #[test]
    fn a_filed_aid_reaches_the_snapshot_with_its_notice_and_review_time_and_a_plain_record_does_not(
    ) {
        let (_temp, store, link, record_id) = vault_with_pair_original();
        let before = store.snapshot().unwrap();
        assert!(before.records.iter().all(|r| r.reading_aid.is_none()));
        let json = serde_json::to_value(&before.records[0]).unwrap();
        assert!(json.get("readingAid").is_none());
        let (outer, sealed) = aid_vector("a reading aid for a filed original");
        store
            .receive_aid_at(&outer, &sealed, &link, store.portal_link_ticket(), NOW_MS)
            .unwrap();
        let held = stored_aid(&store, record_id).unwrap();
        let reviewed = crate::reading_aid::kept_manifest(&held.manifest_compact)
            .unwrap()
            .approval
            .reviewed_at;
        let snapshot = store.snapshot().unwrap();
        let record = snapshot.records.iter().find(|r| r.id == record_id).unwrap();
        let aid = record
            .reading_aid
            .as_ref()
            .expect("the filed aid is on its record");
        assert_eq!(aid.delivery_id, outer.delivery_id);
        assert_eq!(aid.reviewed_at_ms, reviewed * 1000);
        assert_eq!(aid.language, "en");
        assert!(aid.notice.heading.starts_with("AI-generated reading aid"));
        assert!(aid.notice.body.starts_with("FAKE notice body"));
        assert_eq!(aid.points.len(), 2);
        assert_eq!(aid.points[0].evidence.len(), 1);
        // The reader receives it under camelCase names, and it is not a document of its own.
        let json = serde_json::to_value(record).unwrap();
        assert_eq!(json["readingAid"]["reviewedAtMs"], reviewed * 1000);
        assert_eq!(json["readingAid"]["notice"]["heading"], aid.notice.heading);
        assert_eq!(snapshot.records.len(), before.records.len());
    }
    fn waiting_aids(store: &VaultStore) -> Vec<wire::WaitingAid> {
        store
            .session()
            .as_ref()
            .unwrap()
            .manifest
            .waiting_aids
            .clone()
    }
    /// A vault with the pair link and no original, holding the contract's aid as a waiting aid.
    fn vault_with_waiting_aid() -> (
        tempfile::TempDir,
        VaultStore,
        StoredLink,
        wire::Outer,
        Vec<u8>,
    ) {
        let pair = pair_fixture();
        let link = wire::tests::fixture_link(&pair);
        let temp = tempfile::tempdir().unwrap();
        let store = VaultStore::new(temp.path().join("vault"));
        store.create(PASSWORD, "FAKE Aid Patient", 1).unwrap();
        add_link(&store, &link);
        let (outer, sealed) = aid_vector("a reading aid for a filed original");
        let kept = store
            .receive_aid_at(&outer, &sealed, &link, store.portal_link_ticket(), NOW_MS)
            .unwrap();
        assert_eq!(kept, AidFiling::Waiting);
        (temp, store, link, outer, sealed)
    }
    #[test]
    fn a_reading_aid_without_its_original_is_kept_waiting_by_id_and_hash_with_no_receipt() {
        use crate::reading_aid::Listed;
        let (_temp, store, link, outer, sealed) = vault_with_waiting_aid();
        let session = store.portal_link_ticket();
        let kept = waiting_aids(&store);
        assert_eq!(kept.len(), 1);
        assert_eq!(kept[0].outer.delivery_id, outer.delivery_id);
        assert_eq!(kept[0].outer.ciphertext_sha256, outer.ciphertext_sha256);
        assert!(crate::vault::history_events_for_test(&store)
            .iter()
            .all(|e| e.event != HistoryEvent::ReadingAidFiled));
        // The same copy is never downloaded again; a different hash under that ID is replayed.
        assert_eq!(
            store.aid_listed(&outer, &link, session).unwrap(),
            Listed::Kept
        );
        let mut other = outer.clone();
        other.ciphertext_sha256 = wire::sha256(b"another copy");
        assert_eq!(
            store.aid_listed(&other, &link, session).unwrap(),
            Listed::Replayed
        );
        // Seeing it again keeps one copy, and it survives a restart.
        let again = store
            .receive_aid_at(&outer, &sealed, &link, session, NOW_MS)
            .unwrap();
        assert_eq!(again, AidFiling::Waiting);
        assert_eq!(waiting_aids(&restart(store)).len(), 1);
    }
    #[test]
    fn a_waiting_aid_is_filed_once_its_original_is_filed_and_is_not_kept_after() {
        let (_temp, kept_store, _link, _outer, _sealed) = vault_with_waiting_aid();
        let waiting = waiting_aids(&kept_store).remove(0);
        let (_temp2, store, link, record_id) = vault_with_pair_original();
        let session = store.portal_link_ticket();
        let mut moved = waiting.clone();
        moved.link_id = link.id;
        store
            .mutate_recorded(|m, _| {
                m.waiting_aids.push(moved.clone());
                Ok(())
            })
            .unwrap();
        let done = store
            .recheck_waiting_aids_at(&link, session, NOW_MS)
            .unwrap();
        assert_eq!((done.filed, done.refused, done.not_filed.len()), (1, 0, 0));
        assert!(waiting_aids(&store).is_empty());
        let filed = stored_aid(&store, record_id).unwrap();
        assert_eq!(filed.outer.delivery_id, waiting.outer.delivery_id);
        assert!(filed.receipt_outcome.is_none());
        assert_eq!(
            crate::vault::history_events_for_test(&store)
                .iter()
                .filter(|e| e.event == HistoryEvent::ReadingAidFiled)
                .count(),
            1
        );
    }
    #[test]
    fn a_waiting_aid_past_its_expiry_and_skew_is_deleted_silently() {
        let (_temp, store, link, _outer, _sealed) = vault_with_waiting_aid();
        let session = store.portal_link_ticket();
        // The aid expires at 1793055600; the device allows 24 hours more.
        let inside = (1_793_055_600 + 86_400) * 1000;
        let kept = store
            .recheck_waiting_aids_at(&link, session, inside)
            .unwrap();
        assert_eq!((kept.filed, kept.refused), (0, 0));
        assert_eq!(waiting_aids(&store).len(), 1);
        let gone = store
            .recheck_waiting_aids_at(&link, session, inside + 1000)
            .unwrap();
        assert_eq!((gone.filed, gone.refused, gone.not_filed.len()), (0, 0, 0));
        assert!(waiting_aids(&store).is_empty());
        assert!(crate::vault::history_events_for_test(&store)
            .iter()
            .all(|e| e.event != HistoryEvent::ReadingAidFiled));
    }
    #[test]
    fn a_waiting_aid_whose_original_was_replaced_is_dropped_as_refused() {
        let (_temp, kept_store, _link, _outer, _sealed) = vault_with_waiting_aid();
        let waiting = waiting_aids(&kept_store).remove(0);
        let (_temp2, store, link, record_id) = vault_with_pair_original();
        let session = store.portal_link_ticket();
        let mut moved = waiting;
        moved.link_id = link.id;
        // The aid was approved for another PDF than the one now filed: its pair claim names a
        // different document hash.
        {
            use base64::Engine;
            let (payload, signature) =
                wire::split_compact(&moved.manifest_compact, 16 * 1024).unwrap();
            let mut claims: serde_json::Value = serde_json::from_slice(&payload).unwrap();
            claims["pair"]["original_document_sha256"] = wire::sha256(b"another pdf").into();
            moved.manifest_compact = format!(
                "{}.{}",
                base64::engine::general_purpose::URL_SAFE_NO_PAD
                    .encode(serde_json::to_vec(&claims).unwrap()),
                base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(signature)
            );
        }
        store
            .mutate_recorded(|m, _| {
                m.waiting_aids.push(moved.clone());
                Ok(())
            })
            .unwrap_or_else(|e| panic!("{e:?}"));
        let done = store
            .recheck_waiting_aids_at(&link, session, NOW_MS)
            .unwrap();
        assert_eq!((done.filed, done.refused), (0, 1));
        assert!(waiting_aids(&store).is_empty());
        assert!(stored_aid(&store, record_id).is_none());
    }
    fn aid_approval_id(custody: &wire::AidCustody) -> String {
        crate::reading_aid::kept_manifest(&custody.manifest_compact)
            .unwrap()
            .approval
            .id
    }
    /// A second aid for the filed original: the contract's aid with another delivery ID and review
    /// time, its signed manifest re-encoded (the vault checks signatures on arrival, not here).
    fn second_aid(
        first: &wire::AidCustody,
        id: &str,
        reviewed_at: u64,
        approval_id: Option<String>,
    ) -> (wire::Outer, crate::reading_aid::AidManifest, String) {
        use base64::Engine;
        let (payload, signature) = wire::split_compact(&first.manifest_compact, 16 * 1024).unwrap();
        let mut claims: serde_json::Value = serde_json::from_slice(&payload).unwrap();
        claims["delivery_id"] = id.into();
        claims["approval"]["reviewed_at"] = reviewed_at.into();
        if let Some(approval_id) = approval_id {
            claims["approval"]["id"] = approval_id.into();
        }
        let compact = format!(
            "{}.{}",
            base64::engine::general_purpose::URL_SAFE_NO_PAD
                .encode(serde_json::to_vec(&claims).unwrap()),
            base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(signature)
        );
        let mut outer = first.outer.clone();
        outer.delivery_id = id.into();
        outer.ciphertext_sha256 = wire::sha256(id.as_bytes());
        (
            outer,
            crate::reading_aid::kept_manifest(&compact).unwrap(),
            compact,
        )
    }
    #[test]
    fn a_later_reviewed_aid_replaces_the_held_one_and_an_earlier_or_equal_one_gets_only_a_receipt()
    {
        let (_temp, store, link, record_id) = vault_with_pair_original();
        let session = store.portal_link_ticket();
        let (outer, sealed) = aid_vector("a reading aid for a filed original");
        store
            .receive_aid_at(&outer, &sealed, &link, session, NOW_MS)
            .unwrap();
        let held = stored_aid(&store, record_id).unwrap();
        let held_at = crate::reading_aid::kept_manifest(&held.manifest_compact)
            .unwrap()
            .approval
            .reviewed_at;
        let session_of = |s: &VaultStore| s.portal_link_ticket();
        let attempt = |id: &str, at: u64, approval: Option<String>| {
            let (o, m, c) = second_aid(&held, id, at, approval);
            let mut guard = store.session();
            let unlocked = guard.as_mut().unwrap();
            store.file_or_refuse(
                unlocked,
                &link,
                &o,
                m,
                c,
                held.json.clone(),
                NOW_MS,
                session_of(&store),
            )
        };
        // Equal and earlier reviews: not filed, a signed receipt for the new aid only.
        for at in [held_at, held_at - 10] {
            let id = "11111111-1111-4111-8111-111111111111";
            let AidFiling::NotFiled(receipt) = attempt(id, at, None).unwrap() else {
                panic!("an equal or earlier review must not replace the held aid");
            };
            let (payload, _) = wire::split_compact(&receipt, 4096).unwrap();
            let claims: wire::Receipt = serde_json::from_slice(&payload).unwrap();
            assert_eq!(claims.delivery_id, id);
            assert_eq!(
                stored_aid(&store, record_id).unwrap().outer.delivery_id,
                held.outer.delivery_id
            );
        }
        // Within the same second the larger approval ID wins, byte by byte: a smaller one is not
        // filed and a larger one replaces the held aid, so devices cannot disagree.
        let held_id = aid_approval_id(&held);
        let mut smaller = held_id.clone();
        smaller.pop();
        assert!(matches!(
            attempt(
                "44444444-4444-4444-8444-444444444444",
                held_at,
                Some(smaller)
            )
            .unwrap(),
            AidFiling::NotFiled(_)
        ));
        let larger = format!("{held_id}z");
        assert_eq!(
            attempt(
                "33333333-3333-4333-8333-333333333333",
                held_at,
                Some(larger)
            )
            .unwrap(),
            AidFiling::Replaced
        );
        // A strictly later review replaces it, in a commit that says so, and keeps the validation happy.
        let id = "22222222-2222-4222-8222-222222222222";
        assert_eq!(
            attempt(id, held_at + 10, None).unwrap(),
            AidFiling::Replaced
        );
        let now_held = stored_aid(&store, record_id).unwrap();
        assert_eq!(now_held.outer.delivery_id, id);
        assert!(now_held.receipt_outcome.is_none());
        assert!(crate::vault::history_events_for_test(&store)
            .iter()
            .any(|e| e.event == HistoryEvent::ReadingAidFiled
                && e.how.as_deref() == Some("replaced")));
        assert_eq!(
            stored_aid(&restart(store), record_id)
                .unwrap()
                .outer
                .delivery_id,
            id
        );
    }
    #[test]
    fn should_recover_original_acceptance_after_expiry_and_restart_before_request_or_explicit_restart(
    ) {
        for explicit_restart in [false, true] {
            let (_temp, store, link, attempt) = setup(true);
            let store = restart(store);
            assert!(attempt.expires_at < crate::now_ms() / 1000);
            let http = Script::new(vec![Reply::Accepted], vec![]);
            store
                .request_staff_approval_using(
                    link.id,
                    store.portal_link_ticket(),
                    explicit_restart,
                    &http,
                )
                .unwrap();
            let current = saved(&store);
            assert_eq!(
                current.approval.as_ref().unwrap().request_id,
                attempt.request_id
            );
            assert!(current.approval_history.is_empty());
            assert!(current.summary().clinic_approved);
            let calls = http.calls.lock().unwrap();
            assert_eq!(calls.len(), 1);
            assert_eq!(calls[0].0, "GET");
            assert_eq!(calls[0].1, attempt.request_id);
            let store = restart(store);
            assert!(saved(&store).summary().clinic_approved);
        }
    }
    #[test]
    fn should_retry_identical_expired_intent_after_lost_reply_without_minting_another_request() {
        let (_temp, store, link, attempt) = setup(true);
        let http = Script::new(vec![Reply::Missing], vec![Reply::Network]);
        assert!(store
            .request_staff_approval_using(link.id, store.portal_link_ticket(), false, &http)
            .is_err());
        let store = restart(store);
        let http = Script::new(vec![Reply::Missing], vec![Reply::Pending]);
        store
            .request_staff_approval_using(link.id, store.portal_link_ticket(), false, &http)
            .unwrap();
        let current = saved(&store);
        assert_eq!(
            current.approval.as_ref().unwrap().request_id,
            attempt.request_id
        );
        assert_eq!(current.approval.as_ref().unwrap().intent, attempt.intent);
        assert!(current.approval_history.is_empty());
        let calls = http.calls.lock().unwrap();
        assert_eq!(calls[1], ("POST", attempt.request_id, attempt.intent));
    }
    #[test]
    fn should_persist_terminal_get_status_and_reason_and_report_a_controlled_error() {
        for (state, reason) in [
            (State::Refused, Reason::StaffRequired),
            (State::Expired, Reason::ChallengeExpired),
            (State::Cancelled, Reason::ChallengeCancelled),
        ] {
            let (_temp, store, link, _) = setup(true);
            let http = Script::new(vec![Reply::Terminal(state, reason)], vec![]);
            assert!(
                matches!(store.refresh_staff_approval_using(&link,store.portal_link_ticket(),&http),Err(VaultError::ApprovalTerminal(s,Some(r))) if s==state && r==reason)
            );
            let store = restart(store);
            let current = saved(&store);
            assert_eq!(current.summary().approval_status, Some(state));
            assert_eq!(current.summary().approval_reason, Some(reason));
            assert!(!current.summary().clinic_approved);
            assert!(crate::vault::history_events_for_test(&store)
                .iter()
                .any(|e| e.event == HistoryEvent::DeviceApprovalStatusChanged));
        }
    }
    #[test]
    fn should_persist_terminal_post_response_after_durable_intent_and_return_an_error() {
        for (state, reason) in [
            (State::Refused, Reason::NoAcceptedApprover),
            (State::Expired, Reason::ChallengeExpired),
            (State::Cancelled, Reason::ChallengeCancelled),
        ] {
            let (_temp, store, link, _) = setup(false);
            let mut http = Script::new(vec![], vec![Reply::Terminal(state, reason)]);
            http.check_saved_on_post = Some(&store);
            assert!(
                matches!(store.request_staff_approval_using(link.id,store.portal_link_ticket(),false,&http),Err(VaultError::ApprovalTerminal(s,Some(r))) if s==state && r==reason)
            );
            drop(http);
            let store = restart(store);
            let current = saved(&store);
            assert_eq!(current.approval.as_ref().unwrap().state(), state);
            assert_eq!(current.approval.as_ref().unwrap().reason, Some(reason));
            assert!(!current.summary().clinic_approved);
        }
    }
    #[test]
    fn should_retain_prior_id_on_explicit_restart_and_recover_its_later_signed_acceptance() {
        let (_temp, store, link, attempt) = setup(true);
        let http = Script::new(
            vec![Reply::Terminal(State::Expired, Reason::ChallengeExpired)],
            vec![Reply::Pending],
        );
        store
            .request_staff_approval_using(link.id, store.portal_link_ticket(), true, &http)
            .unwrap();
        let current = saved(&store);
        assert_ne!(
            current.approval.as_ref().unwrap().request_id,
            attempt.request_id
        );
        assert_eq!(current.approval_history.len(), 1);
        assert_eq!(current.approval_history[0].intent, attempt.intent);
        let store = restart(store);
        let current = saved(&store);
        let http = Script::new(vec![Reply::Pending, Reply::Accepted], vec![]);
        let current = store
            .refresh_staff_approval_using(&current, store.portal_link_ticket(), &http)
            .unwrap();
        assert!(current.summary().clinic_approved);
        assert_eq!(current.approval_history[0].request_id, attempt.request_id);
        let store = restart(store);
        assert!(saved(&store).summary().clinic_approved);
    }
    #[test]
    fn should_preserve_original_request_when_status_reconciliation_fails() {
        let (_temp, store, link, attempt) = setup(true);
        let http = Script::new(vec![Reply::Network], vec![]);
        assert!(store
            .request_staff_approval_using(link.id, store.portal_link_ticket(), true, &http)
            .is_err());
        let current = saved(&store);
        assert_eq!(current.approval.as_ref().unwrap().intent, attempt.intent);
        assert!(current.approval_history.is_empty());
        assert_eq!(http.calls.lock().unwrap().len(), 1);
    }
    #[test]
    fn should_refuse_valid_late_status_after_lock_without_committing_approval() {
        let (_temp, store, link, attempt) = setup(true);
        let mut http = Script::new(vec![Reply::Accepted], vec![]);
        http.lock_on_get = Some(&store);
        assert!(matches!(
            store.request_staff_approval_using(link.id, store.portal_link_ticket(), false, &http),
            Err(VaultError::Cancelled)
        ));
        drop(http);
        store.unlock(PASSWORD).unwrap();
        let current = saved(&store);
        assert_eq!(
            current.approval.as_ref().unwrap().request_id,
            attempt.request_id
        );
        assert!(current.approval.as_ref().unwrap().acceptance.is_none());
        assert!(!current.summary().clinic_approved);
    }
    /// A linked FAKE device whose saved request was made at `made_at` (Unix
    /// seconds), so that its end is near this device's clock (#131).
    fn connect_with_request_made_at(
        made_at: u64,
    ) -> (tempfile::TempDir, VaultStore, StoredLink, Attempt) {
        connect_with_request_of(made_at, portal_approval::CONTRACT_V1)
    }

    /// A linked store with a saved request made at `made_at` under contract `version`.
    fn connect_with_request_of(
        made_at: u64,
        version: u8,
    ) -> (tempfile::TempDir, VaultStore, StoredLink, Attempt) {
        let (temp, store) = new_connect_store();
        let session = store.portal_link_ticket();
        let linked = finish_connect_link(&store, session).unwrap();
        let link = saved(&store);
        assert_eq!(link.id, linked.id);
        let attempt = portal_approval::create(&link, made_at, version).unwrap();
        store
            .mutate_recorded(|m, _| {
                m.portal_links[0].approval = Some(attempt.clone());
                Ok(())
            })
            .unwrap();
        let current = saved(&store);
        (temp, store, current, attempt)
    }

    fn manifest(store: &VaultStore) -> Manifest {
        store.session().as_ref().unwrap().manifest.clone()
    }
    fn only_gets(http: &Script<'_>) -> Vec<Uuid> {
        let calls = http.calls.lock().unwrap();
        assert!(
            calls.iter().all(|(method, _, _)| *method == "GET"),
            "a status check must never send a request"
        );
        calls.iter().map(|(_, id, _)| *id).collect()
    }

    struct TimedPoll {
        elapsed: std::cell::Cell<Duration>,
        current: Uuid,
        acceptance: Option<Uuid>,
        current_time: Duration,
        history_time: Duration,
        calls: std::cell::RefCell<Vec<Uuid>>,
        completed: std::cell::RefCell<Vec<Uuid>>,
    }
    impl TimedPoll {
        fn new(current: Uuid, acceptance: Option<Uuid>, current_ms: u64, history_ms: u64) -> Self {
            Self {
                elapsed: std::cell::Cell::new(Duration::ZERO),
                current,
                acceptance,
                current_time: Duration::from_millis(current_ms),
                history_time: Duration::from_millis(history_ms),
                calls: Default::default(),
                completed: Default::default(),
            }
        }
    }
    impl ApprovalExchange for TimedPoll {
        fn get(
            &self,
            link: &StoredLink,
            attempt: &Attempt,
            cancelled: &dyn Fn() -> bool,
        ) -> Result<Option<Attempt>, VaultError> {
            self.calls.borrow_mut().push(attempt.request_id);
            let cost = if attempt.request_id == self.current {
                self.current_time
            } else {
                self.history_time
            };
            let finish = self.elapsed.get() + cost;
            while self.elapsed.get() < finish {
                if cancelled() {
                    return Err(VaultError::Cancelled);
                }
                self.elapsed
                    .set((self.elapsed.get() + Duration::from_millis(50)).min(finish));
            }
            if cancelled() {
                return Err(VaultError::Cancelled);
            }
            let result = Script::response(
                if self.acceptance == Some(attempt.request_id) {
                    Reply::Accepted
                } else {
                    Reply::Pending
                },
                link,
                attempt,
            );
            if result.is_ok() {
                self.completed.borrow_mut().push(attempt.request_id);
            }
            result
        }
        fn post(
            &self,
            _: &StoredLink,
            _: &Attempt,
            _: &str,
            _: &dyn Fn() -> bool,
        ) -> Result<Attempt, VaultError> {
            panic!("automatic status polls must never POST")
        }
        fn submit_code(
            &self,
            _: &StoredLink,
            _: &Attempt,
            _: &str,
            _: &str,
            _: &dyn Fn() -> bool,
        ) -> Result<(), VaultError> {
            panic!("automatic status polls must never submit a clinic code")
        }
    }
    fn history_poll_fixture(count: usize) -> (tempfile::TempDir, VaultStore, StoredLink, Uuid) {
        let (temp, store, link, old) = setup(true);
        let now = crate::now_ms() / 1000;
        let mut history: Vec<_> = (0..count)
            .map(|i| {
                portal_approval::create(&link, now - 900 - i as u64, portal_approval::CONTRACT_V1)
                    .unwrap()
            })
            .collect();
        history[count - 1] = old.clone();
        let mut current = link;
        current.approval = Some(
            portal_approval::create(&current, now - 700, portal_approval::CONTRACT_V1).unwrap(),
        );
        current.approval_history = history;
        store
            .mutate_recorded(|m, _| {
                m.portal_links[0] = current.clone();
                Ok(())
            })
            .unwrap();
        (temp, store, current, old.request_id)
    }
    fn assert_poll_budget_fairness(current_ms: u64, history_ms: u64) {
        let (_temp, store, link, acceptance) = history_poll_fixture(5);
        let current = link.approval.as_ref().unwrap().request_id;
        let http = TimedPoll::new(current, Some(acceptance), current_ms, history_ms);
        let origin = Instant::now();
        let clock = || origin + http.elapsed.get();
        let mut verified = false;
        for turn in 0..40 {
            let before = http.elapsed.get();
            let first = http.calls.borrow().len();
            let result = store
                .poll_staff_approval_using_controls(
                    link.id,
                    store.portal_link_ticket(),
                    &http,
                    &clock,
                    || {},
                )
                .unwrap();
            assert!(
                http.elapsed.get() - before <= Duration::from_secs(30),
                "one poll must not consume a separate timeout for each retained request"
            );
            if turn % 2 == 0 {
                assert_eq!(http.calls.borrow()[first], current);
            } else {
                assert_ne!(
                    http.calls.borrow()[first],
                    current,
                    "a history turn must give the retained request its genuine first slot"
                );
            }
            if result.link.clinic_approved {
                verified = true;
                break;
            }
            assert!(matches!(
                result.issue,
                Some(VaultError::Portal(portal_link::LinkError::Network))
            ));
            // The patient's manual work has admission again on return.
            drop(store.start_portal_work().unwrap());
        }
        assert!(
            verified,
            "continued bounded polls must eventually verify the late retained acceptance"
        );
        assert!(http.completed.borrow().contains(&acceptance));
        assert!(saved(&store).summary().clinic_approved);
        assert!(crate::vault::history_events_for_test(&store)
            .iter()
            .any(|e| e.event == HistoryEvent::DeviceApprovalVerified));
    }
    #[test]
    fn poll_budget_fairness_for_ten_second_successful_reads() {
        assert_poll_budget_fairness(10_000, 10_000);
    }
    #[test]
    fn poll_budget_fairness_gives_slow_history_a_full_turn() {
        assert_poll_budget_fairness(10_000, 25_000);
    }
    #[test]
    fn poll_budget_fairness_keeps_current_priority_near_its_full_timeout() {
        assert_poll_budget_fairness(29_900, 25_000);
    }

    #[test]
    fn poll_budget_fast_scan_still_reads_all_sixteen_requests_without_posting() {
        let (_temp, store, link, _) = history_poll_fixture(15);
        let current = link.approval.as_ref().unwrap().request_id;
        let http = TimedPoll::new(current, None, 100, 100);
        let origin = Instant::now();
        let result = store
            .poll_staff_approval_using_controls(
                link.id,
                store.portal_link_ticket(),
                &http,
                &|| origin + http.elapsed.get(),
                || {},
            )
            .unwrap();
        assert!(result.issue.is_none());
        assert_eq!(http.completed.borrow().len(), 16);
        assert_eq!(http.calls.borrow()[0], current);
        for attempt in &link.approval_history {
            assert!(http.completed.borrow().contains(&attempt.request_id));
        }
        assert!(!result.link.clinic_approved);
    }

    #[test]
    fn poll_budget_runtime_progress_resets_for_session_restart_and_inventory_changes() {
        for reset in ["session", "restart", "inventory"] {
            let (_temp, store, link, _) = history_poll_fixture(5);
            let current = link.approval.as_ref().unwrap().request_id;
            let http = TimedPoll::new(current, None, 10_000, 25_000);
            let origin = Instant::now();
            let clock = || origin + http.elapsed.get();
            store
                .poll_staff_approval_using_controls(
                    link.id,
                    store.portal_link_ticket(),
                    &http,
                    &clock,
                    || {},
                )
                .unwrap();
            match reset {
                "session" => {
                    store.lock();
                    store.unlock(PASSWORD).unwrap();
                }
                "restart" => {
                    let transport = Script::new(
                        (0..6).map(|_| Reply::Pending).collect(),
                        vec![Reply::Pending],
                    );
                    store
                        .request_staff_approval_using(
                            link.id,
                            store.portal_link_ticket(),
                            true,
                            &transport,
                        )
                        .unwrap();
                }
                "inventory" => {
                    store
                        .mutate_recorded(|m, _| {
                            m.portal_links[0].approval_history.swap(0, 1);
                            Ok(())
                        })
                        .unwrap();
                }
                _ => unreachable!(),
            }
            let next = saved(&store).approval.unwrap().request_id;
            let after = TimedPoll::new(next, None, 10_000, 25_000);
            let origin = Instant::now();
            store
                .poll_staff_approval_using_controls(
                    link.id,
                    store.portal_link_ticket(),
                    &after,
                    &|| origin + after.elapsed.get(),
                    || {},
                )
                .unwrap();
            assert_eq!(
                after.calls.borrow()[0],
                next,
                "{reset} starts with current priority"
            );
        }
    }

    #[test]
    fn poll_budget_session_cancellation_wins_over_deadline_and_discards_old_progress() {
        let (_temp, store, link, _) = history_poll_fixture(5);
        let current = link.approval.as_ref().unwrap().request_id;
        let http = TimedPoll::new(current, None, 10_000, 25_000);
        let origin = Instant::now();
        let result = store.poll_staff_approval_using_controls(
            link.id,
            store.portal_link_ticket(),
            &http,
            &|| origin + http.elapsed.get(),
            || {
                store.lock();
                store.unlock(PASSWORD).unwrap();
            },
        );
        assert!(matches!(result, Err(VaultError::Cancelled)));
        let fresh = TimedPoll::new(current, None, 10_000, 25_000);
        let origin = Instant::now();
        store
            .poll_staff_approval_using_controls(
                link.id,
                store.portal_link_ticket(),
                &fresh,
                &|| origin + fresh.elapsed.get(),
                || {},
            )
            .unwrap();
        assert_eq!(fresh.calls.borrow()[0], current);
    }

    #[test]
    fn poll_budget_manual_full_history_recovers_acceptance_beyond_automatic_slice() {
        let (_temp, store, link, acceptance) = history_poll_fixture(15);
        let current = link.approval.as_ref().unwrap().request_id;
        let automatic = TimedPoll::new(current, None, 10_000, 25_000);
        let origin = Instant::now();
        let result = store
            .poll_staff_approval_using_controls(
                link.id,
                store.portal_link_ticket(),
                &automatic,
                &|| origin + automatic.elapsed.get(),
                || {},
            )
            .unwrap();
        assert!(!result.link.clinic_approved);
        assert!(!automatic.completed.borrow().contains(&acceptance));
        // The UI stops its automatic schedule after its unchanged window;
        // its manual action still uses the complete native reconciliation.
        let manual = TimedPoll::new(current, Some(acceptance), 0, 0);
        let (updated, issue) = store
            .refresh_staff_approval_for_check(&saved(&store), store.portal_link_ticket(), &manual)
            .unwrap();
        assert!(issue.is_none());
        assert!(updated.summary().clinic_approved);
        assert!(manual.completed.borrow().contains(&acceptance));
        assert!(saved(&store).summary().clinic_approved);
    }

    #[test]
    fn poll_final_summary_refuses_a_session_reopened_at_the_guard_boundary() {
        let (_temp, store, link, _) = setup(true);
        let session = store.portal_link_ticket();
        let sequence_at_boundary = std::cell::Cell::new(0);
        let result = store.poll_staff_approval_using_boundary(
            link.id,
            session,
            &Script::new(vec![Reply::Pending], vec![]),
            || {
                store.lock();
                store.unlock(PASSWORD).unwrap();
                store.session().as_mut().unwrap().manifest.portal_links[0].device_name =
                    "FAKE reopened-session device".to_string();
                sequence_at_boundary.set(store.snapshot_sequence.load(Ordering::Relaxed));
            },
        );
        assert!(matches!(result, Err(VaultError::Cancelled)));
        assert_eq!(
            store.snapshot_sequence.load(Ordering::Relaxed),
            sequence_at_boundary.get()
        );
        assert_eq!(
            store.session().as_ref().unwrap().manifest.portal_links[0].device_name,
            "FAKE reopened-session device"
        );
    }

    #[test]
    fn poll_final_summary_refuses_a_session_poisoned_at_the_guard_boundary() {
        let (_temp, store, link, _) = setup(true);
        let session = store.portal_link_ticket();
        let before = store.snapshot_sequence.load(Ordering::Relaxed);
        let result = store.poll_staff_approval_using_boundary(
            link.id,
            session,
            &Script::new(vec![Reply::Pending], vec![]),
            || {
                let panic = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                    let _guard = store.unlocked.lock().unwrap();
                    panic!("FAKE final-read boundary poison");
                }));
                assert!(panic.is_err());
            },
        );
        assert!(matches!(result, Err(VaultError::Cancelled)));
        assert_eq!(store.snapshot_sequence.load(Ordering::Relaxed), before);
        assert!(store.session().is_none());
    }

    #[test]
    fn poll_final_summary_capture_orders_partial_and_whole_reads_without_touching_idle() {
        let (_temp, store, link, _) = setup(true);
        let before = store.snapshot().unwrap().capture;
        let armed = Instant::now() - Duration::from_secs(1);
        store.idle.arm(armed);
        let due = armed + Duration::from_secs(15 * 60) + crate::idle::MARGIN;
        assert!(store.idle.is_due(due));
        let session = store.portal_link_ticket();
        let check = store
            .poll_staff_approval_using(link.id, session, &Script::new(vec![Reply::Pending], vec![]))
            .unwrap();
        let after = store.snapshot().unwrap().capture;
        assert_eq!(before.epoch, check.capture.epoch);
        assert_eq!(check.capture.epoch, after.epoch);
        assert_eq!(check.capture.sequence, before.sequence + 1);
        assert_eq!(after.sequence, check.capture.sequence + 1);
        assert_eq!(check.link.id, link.id);
        assert!(store.idle.is_due(due));
    }

    #[test]
    fn poll_only_reads_status_and_gives_time_left_by_the_portals_clock_not_this_devices() {
        // By this device's clock the request ran out 10 s ago; the portal's
        // clock, 110 s behind it, gives it 100 s more.
        let now = crate::now_ms() / 1000;
        let (_temp, store, link, attempt) = connect_with_request_made_at(now - 610);
        let session = store.portal_link_ticket();
        let before = manifest(&store);
        assert!(attempt.expires_at <= now);
        let mut http = Script::new(vec![Reply::Pending], vec![]);
        http.portal_time = Some(attempt.expires_at - 100);
        let check = store
            .poll_staff_approval_using(link.id, session, &http)
            .unwrap();
        assert!(check.issue.is_none());
        assert_eq!(check.expires_in_ms, Some(100_000));
        assert_eq!(check.link.approval_status, Some(State::Pending));
        assert!(!check.link.clinic_approved);
        // No new request is offered while the portal gives this one time.
        assert!(link.summary().approval_can_restart);
        assert!(!check.link.approval_can_restart);
        assert_eq!(only_gets(&http), vec![attempt.request_id]);
        // Nothing changed, so nothing was written or added to the history.
        assert!(before == manifest(&store));
        // A portal that gives no time gives no countdown.
        let http = Script::new(vec![Reply::Pending], vec![]);
        let check = store
            .poll_staff_approval_using(link.id, session, &http)
            .unwrap();
        assert_eq!(check.expires_in_ms, None);
        // Nor does one whose clock is already past the expiry say time is left.
        let mut http = Script::new(vec![Reply::Pending], vec![]);
        http.portal_time = Some(attempt.expires_at + 5);
        let check = store
            .poll_staff_approval_using(link.id, session, &http)
            .unwrap();
        assert_eq!(check.expires_in_ms, Some(0));
        assert!(check.link.approval_can_restart);
    }
    #[test]
    fn poll_shows_approval_only_from_a_verified_acceptance_and_keeps_it_across_restart() {
        let (_temp, store, link, attempt) = setup(true);
        let session = store.portal_link_ticket();
        let mut http = Script::new(vec![Reply::UnverifiedAccepted], vec![]);
        http.portal_time = Some(attempt.expires_at - 60);
        let check = store
            .poll_staff_approval_using(link.id, session, &http)
            .unwrap();
        assert!(matches!(
            check.issue,
            Some(VaultError::Portal(portal_link::LinkError::InvalidResponse))
        ));
        assert!(!check.link.clinic_approved);
        assert_eq!(check.link.approval_status, Some(State::Pending));
        assert!(saved(&store)
            .approval
            .as_ref()
            .unwrap()
            .acceptance
            .is_none());
        // Pending, then a late but real signed acceptance.
        let mut http = Script::new(vec![Reply::Pending], vec![]);
        http.portal_time = Some(attempt.expires_at - 30);
        let check = store
            .poll_staff_approval_using(link.id, session, &http)
            .unwrap();
        assert!(!check.link.clinic_approved);
        let http = Script::new(vec![Reply::Accepted], vec![]);
        let check = store
            .poll_staff_approval_using(link.id, session, &http)
            .unwrap();
        assert!(check.issue.is_none());
        assert!(check.link.clinic_approved);
        assert_eq!(check.link.approval_status, Some(State::Accepted));
        assert_eq!(check.expires_in_ms, None);
        assert_eq!(only_gets(&http), vec![attempt.request_id]);
        assert!(crate::vault::history_events_for_test(&store)
            .iter()
            .any(|e| e.event == HistoryEvent::DeviceApprovalVerified));
        let store = restart(store);
        assert!(saved(&store).summary().clinic_approved);
        // An approved device needs no further reads.
        let http = Script::new(vec![], vec![]);
        let check = store
            .poll_staff_approval_using(link.id, store.portal_link_ticket(), &http)
            .unwrap();
        assert!(check.link.clinic_approved);
        assert!(http.calls.lock().unwrap().is_empty());
    }

    #[test]
    fn poll_never_sends_or_starts_a_request_for_a_missing_or_finished_one() {
        for reply in [
            Reply::Missing,
            Reply::Terminal(State::Expired, Reason::ChallengeExpired),
            Reply::Terminal(State::Cancelled, Reason::ChallengeCancelled),
            Reply::Terminal(State::Refused, Reason::StaffRequired),
        ] {
            let terminal = match reply {
                Reply::Terminal(state, _) => Some(state),
                _ => None,
            };
            let (_temp, store, link, attempt) = setup(true);
            let session = store.portal_link_ticket();
            let mut http = Script::new(vec![reply], vec![]);
            http.portal_time = Some(attempt.expires_at - 60);
            let check = store
                .poll_staff_approval_using(link.id, session, &http)
                .unwrap();
            assert_eq!(only_gets(&http), vec![attempt.request_id]);
            let current = saved(&store);
            assert_eq!(
                current.approval.as_ref().unwrap().request_id,
                attempt.request_id
            );
            assert_eq!(current.approval.as_ref().unwrap().intent, attempt.intent);
            assert!(current.approval_history.is_empty());
            assert_eq!(check.expires_in_ms, None);
            assert!(!check.link.clinic_approved);
            match terminal {
                None => {
                    assert!(matches!(
                        check.issue,
                        Some(VaultError::ApprovalRequestMissing)
                    ));
                    assert_eq!(check.link.approval_status, Some(State::Pending));
                }
                Some(state) => {
                    assert!(check.issue.is_none());
                    assert_eq!(check.link.approval_status, Some(state));
                    assert_eq!(
                        check.link.approval_can_restart,
                        state != State::Refused,
                        "{state:?}"
                    );
                }
            }
        }
    }

    #[test]
    fn poll_reports_an_unreachable_or_waiting_portal_without_calling_the_request_expired() {
        for reply in [
            Reply::Network,
            Reply::RateLimited(Some(30)),
            Reply::RateLimited(None),
        ] {
            let rate_limited = matches!(reply, Reply::RateLimited(_));
            let (_temp, store, link, attempt) = setup(true);
            let session = store.portal_link_ticket();
            let before = manifest(&store);
            let http = Script::new(vec![reply], vec![]);
            let check = store
                .poll_staff_approval_using(link.id, session, &http)
                .unwrap();
            assert_eq!(only_gets(&http), vec![attempt.request_id]);
            assert!(before == manifest(&store));
            assert_eq!(check.link.approval_status, Some(State::Pending));
            assert!(!check.link.clinic_approved);
            assert_eq!(check.expires_in_ms, None);
            let issue = check.issue.expect("the failure is reported");
            assert_eq!(
                matches!(
                    issue,
                    VaultError::Portal(portal_link::LinkError::RateLimited(_))
                ),
                rate_limited
            );
            assert!(matches!(issue, VaultError::Portal(_)));
        }
    }

    #[test]
    fn poll_shares_admission_ticket_and_recovery_rules_with_all_clinic_work() {
        let (_temp, store, link, attempt) = setup(true);
        let session = store.portal_link_ticket();
        let busy = |error| matches!(error, VaultError::Portal(portal_link::LinkError::Busy));
        // Another clinic operation holds the guard: refused at once, no HTTP.
        let running = store.start_portal_work().unwrap();
        let http = Script::new(vec![], vec![]);
        assert!(busy(
            store
                .poll_staff_approval_using(link.id, session, &http)
                .err()
                .unwrap()
        ));
        drop(running);
        // A check under way holds it in turn for every other clinic action.
        let mut http = Script::new(vec![Reply::Pending], vec![]);
        http.busy_on_get = Some((&store, link.id));
        store
            .poll_staff_approval_using(link.id, session, &http)
            .unwrap();
        drop(http);
        // A ticket from before a lock, recovery mode, and a lock during the
        // read: nothing is read, or what was read is not saved.
        let before = manifest(&store);
        let http = Script::new(vec![], vec![]);
        assert!(matches!(
            store.poll_staff_approval_using(link.id, session.wrapping_add(1), &http),
            Err(VaultError::Cancelled)
        ));
        store.session().as_mut().unwrap().recovery = Some(RecoveryReason::WriteFailed);
        assert!(matches!(
            store.poll_staff_approval_using(link.id, session, &http),
            Err(VaultError::RecoveryMode)
        ));
        store.session().as_mut().unwrap().recovery = None;
        assert!(http.calls.lock().unwrap().is_empty());
        assert!(before == manifest(&store));
        let mut http = Script::new(vec![Reply::Accepted], vec![]);
        http.lock_on_get = Some(&store);
        assert!(matches!(
            store.poll_staff_approval_using(link.id, session, &http),
            Err(VaultError::Cancelled)
        ));
        drop(http);
        store.unlock(PASSWORD).unwrap();
        let current = saved(&store);
        assert_eq!(
            current.approval.as_ref().unwrap().request_id,
            attempt.request_id
        );
        assert!(current.approval.as_ref().unwrap().acceptance.is_none());
        assert!(!current.summary().clinic_approved);
        assert!(matches!(
            store.poll_staff_approval_using(
                Uuid::nil(),
                store.portal_link_ticket(),
                &Script::new(vec![], vec![])
            ),
            Err(VaultError::NotFound)
        ));
    }

    #[test]
    fn restart_follows_the_portals_expiry_on_the_same_device_when_this_clock_is_behind() {
        let (_temp, store) = new_connect_store();
        let session = store.portal_link_ticket();
        let linked = finish_connect_link(&store, session).unwrap();
        store
            .request_staff_approval_using(
                linked.id,
                session,
                false,
                &Script::new(vec![], vec![Reply::Pending]),
            )
            .unwrap();
        let first = saved(&store);
        let old = first.approval.clone().unwrap();
        // By this device's clock the request still has minutes left.
        assert!(old.expires_at > crate::now_ms() / 1000 + 60);
        let http = Script::new(
            vec![Reply::Terminal(State::Expired, Reason::ChallengeExpired)],
            vec![],
        );
        let check = store
            .poll_staff_approval_using(linked.id, session, &http)
            .unwrap();
        assert_eq!(check.link.approval_status, Some(State::Expired));
        assert!(check.link.approval_can_restart);
        assert!(
            saved(&store).approval_history.is_empty(),
            "a poll never restarts"
        );
        // The patient starts a new request: the same link, keys and device.
        let http = Script::new(
            vec![Reply::Terminal(State::Expired, Reason::ChallengeExpired)],
            vec![Reply::Pending],
        );
        store
            .request_staff_approval_using(linked.id, session, true, &http)
            .unwrap();
        let current = saved(&store);
        assert_eq!(current.id, first.id);
        assert!(current.keys == first.keys);
        assert_eq!(current.keys.device_key_id(), linked.device_key_id);
        assert_eq!(manifest(&store).portal_links.len(), 1);
        assert_eq!(current.approval_history.len(), 1);
        assert_eq!(current.approval_history[0].request_id, old.request_id);
        assert_eq!(current.approval_history[0].intent, old.intent);
        assert_eq!(current.approval_history[0].state(), State::Expired);
        let new = current.approval.clone().unwrap();
        assert_ne!(new.request_id, old.request_id);
        {
            let calls = http.calls.lock().unwrap();
            assert_eq!(calls.len(), 2);
            assert_eq!(calls[0], ("GET", old.request_id, old.intent.clone()));
            assert_eq!(calls[1], ("POST", new.request_id, new.intent.clone()));
        }
        // Checking the new request reads both, and sends nothing.
        let http = Script::new(
            vec![
                Reply::Pending,
                Reply::Terminal(State::Expired, Reason::ChallengeExpired),
            ],
            vec![],
        );
        let check = store
            .poll_staff_approval_using(linked.id, session, &http)
            .unwrap();
        assert_eq!(check.link.approval_status, Some(State::Pending));
        assert_eq!(only_gets(&http), vec![new.request_id, old.request_id]);
    }

    #[test]
    fn poll_recovers_a_late_acceptance_of_the_old_request_after_a_new_one_started() {
        let (_temp, store, link, attempt) = setup(true);
        let session = store.portal_link_ticket();
        let http = Script::new(
            vec![Reply::Terminal(State::Expired, Reason::ChallengeExpired)],
            vec![Reply::Pending],
        );
        store
            .request_staff_approval_using(link.id, session, true, &http)
            .unwrap();
        let http = Script::new(vec![Reply::Pending, Reply::Accepted], vec![]);
        let check = store
            .poll_staff_approval_using(link.id, session, &http)
            .unwrap();
        assert!(check.link.clinic_approved);
        assert_eq!(check.expires_in_ms, None);
        let calls = only_gets(&http);
        assert_eq!(calls.len(), 2);
        assert_eq!(calls[1], attempt.request_id);
        let store = restart(store);
        assert!(saved(&store).summary().clinic_approved);
    }

    #[test]
    fn checks_and_document_checks_stop_asking_once_the_portal_asks_to_wait() {
        let (_temp, store, link, attempt) = setup(true);
        let session = store.portal_link_ticket();
        // A kept older request, which a status check reads too.
        store
            .request_staff_approval_using(
                link.id,
                session,
                true,
                &Script::new(
                    vec![Reply::Terminal(State::Expired, Reason::ChallengeExpired)],
                    vec![Reply::Pending],
                ),
            )
            .unwrap();
        let current = saved(&store);
        assert_eq!(current.approval_history[0].request_id, attempt.request_id);
        let new_id = current.approval.as_ref().unwrap().request_id;
        // One read, refused with a wait: nothing more is asked.
        let http = Script::new(vec![Reply::RateLimited(Some(300))], vec![]);
        let check = store
            .poll_staff_approval_using(link.id, session, &http)
            .unwrap();
        assert!(matches!(
            check.issue,
            Some(VaultError::Portal(portal_link::LinkError::RateLimited(
                Some(300)
            )))
        ));
        assert_eq!(only_gets(&http), vec![new_id]);
        // The document check's approval step stops that link the same way.
        let http = Script::new(vec![Reply::RateLimited(None)], vec![]);
        assert!(matches!(
            store.refresh_staff_approval_for_check(&current, session, &http),
            Err(VaultError::Portal(portal_link::LinkError::RateLimited(
                None
            )))
        ));
        assert_eq!(only_gets(&http), vec![new_id]);
        // A wait asked on the older request stops there too.
        let http = Script::new(vec![Reply::Pending, Reply::RateLimited(Some(60))], vec![]);
        let check = store
            .poll_staff_approval_using(link.id, session, &http)
            .unwrap();
        assert!(matches!(
            check.issue,
            Some(VaultError::Portal(portal_link::LinkError::RateLimited(
                Some(60)
            )))
        ));
        assert_eq!(only_gets(&http), vec![new_id, attempt.request_id]);
    }

    #[test]
    fn a_v2_staff_request_gives_its_time_left_in_hours_by_the_portals_clock() {
        let now = crate::now_ms() / 1000;
        let (_temp, store, link, attempt) =
            connect_with_request_of(now, portal_approval::CONTRACT_V2);
        let session = store.portal_link_ticket();
        assert_eq!(attempt.expires_at, now + 86_400);
        // The clinic's staff challenge lasts the day, as the portal's v2 contract has it.
        let challenge = portal_approval::signed_challenge(&link, &attempt, now, now + 86_400);
        let mut http = Script::new(vec![Reply::ChallengeReady(challenge.clone())], vec![]);
        http.portal_time = Some(now + 100);
        let check = store
            .poll_staff_approval_using(link.id, session, &http)
            .unwrap();
        assert!(check.issue.is_none());
        assert_eq!(check.link.approval_status, Some(State::ChallengeReady));
        // Hours, not minutes: well over the hour the v1 bound allowed.
        assert_eq!(check.expires_in_ms, Some((86_400 - 100) * 1000));
        assert!(check.expires_in_ms.unwrap() > 3_600_000);
        assert!(!check.link.approval_can_restart);
        // A portal clock 280 s behind this device's (within the allowed 300) still counts.
        let mut http = Script::new(vec![Reply::ChallengeReady(challenge)], vec![]);
        http.portal_time = Some(now - 280);
        let check = store
            .poll_staff_approval_using(link.id, session, &http)
            .unwrap();
        assert_eq!(check.expires_in_ms, Some((86_400 + 280) * 1000));
    }

    #[test]
    fn poll_counts_time_left_to_the_portals_end_of_the_request_by_its_clock() {
        let now = crate::now_ms() / 1000;
        let (_temp, store, link, attempt) = connect_with_request_made_at(now);
        let session = store.portal_link_ticket();
        // The clinic's system published a challenge that ends 400 s
        // before the intent does: the portal moves the request's end to it.
        let challenge = portal_approval::signed_challenge(&link, &attempt, now - 10, now + 200);
        let mut http = Script::new(vec![Reply::ChallengeReady(challenge.clone())], vec![]);
        http.portal_time = Some(now + 100);
        let check = store
            .poll_staff_approval_using(link.id, session, &http)
            .unwrap();
        assert!(check.issue.is_none());
        assert_eq!(check.link.approval_status, Some(State::ChallengeReady));
        assert_eq!(check.expires_in_ms, Some(100_000));
        assert!(!check.link.approval_can_restart);
        // Past the challenge's end by the portal's clock: time is up, and a
        // new request may start, before the intent's own end, and while this
        // device's clock still gives the request time.
        let mut http = Script::new(vec![Reply::ChallengeReady(challenge.clone())], vec![]);
        http.portal_time = Some(now + 205);
        let check = store
            .poll_staff_approval_using(link.id, session, &http)
            .unwrap();
        assert_eq!(check.expires_in_ms, Some(0));
        assert!(check.link.approval_can_restart);
        assert!(!saved(&store).summary().approval_can_restart);
        // A date that cannot be the portal's clock gives no time at all.
        let mut http = Script::new(vec![Reply::ChallengeReady(challenge)], vec![]);
        http.portal_time = Some(now - portal_approval::PORTAL_CLOCK_BOUND_SECONDS - 60);
        let check = store
            .poll_staff_approval_using(link.id, session, &http)
            .unwrap();
        assert_eq!(check.expires_in_ms, None);
        assert!(!check.link.approval_can_restart);
    }
    #[test]
    fn restart_never_opens_a_second_request_while_the_portals_clock_gives_the_first_time() {
        // By this device's clock the request ran out 10 s ago; the portal's,
        // 110 s behind, gives it 100 s more.
        let now = crate::now_ms() / 1000;
        let (_temp, store, link, attempt) = connect_with_request_made_at(now - 610);
        let session = store.portal_link_ticket();
        let before = manifest(&store);
        let mut http = Script::new(vec![Reply::Pending], vec![]);
        http.portal_time = Some(attempt.expires_at - 100);
        assert!(matches!(
            store.request_staff_approval_using(link.id, session, true, &http),
            Err(VaultError::ApprovalStillOpen)
        ));
        assert_eq!(only_gets(&http), vec![attempt.request_id]);
        assert!(before == manifest(&store));
        assert_eq!(
            crate::PublicError::from(VaultError::ApprovalStillOpen).code,
            "approval_still_open"
        );
        // Once its time is up by the portal's clock, even before the portal
        // says "expired", a new request starts for the same device.
        let mut http = Script::new(vec![Reply::Pending], vec![Reply::Pending]);
        http.portal_time = Some(attempt.expires_at + 5);
        store
            .request_staff_approval_using(link.id, session, true, &http)
            .unwrap();
        let current = saved(&store);
        assert_eq!(current.approval_history.len(), 1);
        assert_eq!(current.approval_history[0].request_id, attempt.request_id);
        assert_ne!(current.approval.unwrap().request_id, attempt.request_id);
    }

    #[test]
    fn restart_is_never_held_back_by_a_date_that_cannot_be_the_portals_clock() {
        let now = crate::now_ms() / 1000;
        // Stuck at the epoch, an hour behind, and far ahead: none can be the
        // clock that accepted this device's signed request.
        for stuck in [0, now - 3_600, now + 7_200] {
            // By this device's clock the request ran out 10 s ago.
            let (_temp, store, link, attempt) = connect_with_request_made_at(now - 610);
            let session = store.portal_link_ticket();
            let mut http = Script::new(vec![Reply::Pending], vec![]);
            http.portal_time = Some(stuck);
            let check = store
                .poll_staff_approval_using(link.id, session, &http)
                .unwrap();
            assert_eq!(check.expires_in_ms, None, "{stuck}");
            assert!(check.link.approval_can_restart, "{stuck}");
            let mut http = Script::new(vec![Reply::Pending], vec![Reply::Pending]);
            http.portal_time = Some(stuck);
            store
                .request_staff_approval_using(link.id, session, true, &http)
                .unwrap();
            let current = saved(&store);
            assert_eq!(current.approval_history[0].request_id, attempt.request_id);
        }
        // With no usable date, this device's clock still refuses while the
        // request has time left.
        let (_temp, store, link, _) = connect_with_request_made_at(now);
        let mut http = Script::new(vec![Reply::Pending], vec![]);
        http.portal_time = Some(0);
        assert!(matches!(
            store.request_staff_approval_using(link.id, store.portal_link_ticket(), true, &http),
            Err(VaultError::ApprovalStillOpen)
        ));
    }

    #[test]
    fn a_request_the_portal_does_not_have_is_judged_by_this_devices_clock_in_check_and_restart() {
        // This device's clock gives the request 30 s; the portal's clock is
        // 60 s ahead (past its end), but the portal does not have it.
        let now = crate::now_ms() / 1000;
        let (_temp, store, link, attempt) = connect_with_request_made_at(now - 570);
        let session = store.portal_link_ticket();
        let mut http = Script::new(vec![Reply::Missing], vec![]);
        http.portal_time = Some(now + 60);
        let check = store
            .poll_staff_approval_using(link.id, session, &http)
            .unwrap();
        assert!(matches!(
            check.issue,
            Some(VaultError::ApprovalRequestMissing)
        ));
        assert!(
            !check.link.approval_can_restart,
            "no offer the restart refuses"
        );
        let mut http = Script::new(vec![Reply::Missing], vec![]);
        http.portal_time = Some(now + 60);
        // Never "still open on the portal" for a request the portal lacks.
        assert!(matches!(
            store.request_staff_approval_using(link.id, session, true, &http),
            Err(VaultError::ApprovalRequestMissing)
        ));
        assert_eq!(only_gets(&http), vec![attempt.request_id]);
        assert!(saved(&store).approval_history.is_empty());
    }

    #[test]
    fn poll_stops_at_its_first_failure_and_the_document_check_still_reads_on() {
        let (_temp, store, link, attempt) = setup(true);
        let session = store.portal_link_ticket();
        store
            .request_staff_approval_using(
                link.id,
                session,
                true,
                &Script::new(
                    vec![Reply::Terminal(State::Expired, Reason::ChallengeExpired)],
                    vec![Reply::Pending],
                ),
            )
            .unwrap();
        let current = saved(&store);
        let new_id = current.approval.as_ref().unwrap().request_id;
        for failure in [Reply::Network, Reply::Refused(503), Reply::DeviceRemoved] {
            let http = Script::new(vec![failure], vec![]);
            let check = store
                .poll_staff_approval_using(link.id, session, &http)
                .unwrap();
            assert!(matches!(check.issue, Some(VaultError::Portal(_))));
            assert_eq!(only_gets(&http), vec![new_id], "one read only");
        }
        // The current request read, then a failure on the older one: stop.
        let http = Script::new(vec![Reply::Pending, Reply::Network], vec![]);
        store
            .poll_staff_approval_using(link.id, session, &http)
            .unwrap();
        assert_eq!(only_gets(&http), vec![new_id, attempt.request_id]);
        // The document check's step reads on past a failure (unchanged).
        let http = Script::new(vec![Reply::Network, Reply::Pending], vec![]);
        let (_, warning) = store
            .refresh_staff_approval_for_check(&current, session, &http)
            .unwrap();
        assert!(matches!(
            warning,
            Some(VaultError::Portal(portal_link::LinkError::Network))
        ));
        assert_eq!(only_gets(&http), vec![new_id, attempt.request_id]);
    }
    #[test]
    fn restart_follows_the_portals_clock_when_this_device_is_behind_it() {
        // By this device's clock the request has 200 s left; the portal's
        // clock, 205 s ahead, is past its end. It is still "pending" there
        // (no "expired" until the clinic's system says so), but can no
        // longer be approved.
        let now = crate::now_ms() / 1000;
        let (_temp, store, link, old) = connect_with_request_made_at(now - 400);
        let session = store.portal_link_ticket();
        let mut http = Script::new(vec![Reply::Pending], vec![Reply::Pending]);
        http.portal_time = Some(now + 205);
        store
            .request_staff_approval_using(link.id, session, true, &http)
            .unwrap();
        let current = saved(&store);
        assert_eq!(current.approval_history[0].request_id, old.request_id);
        assert_ne!(current.approval.unwrap().request_id, old.request_id);
    }
    #[test]
    fn poll_reports_read_only_recovery_when_its_save_reaches_one_copy() {
        struct FailSecondCopy;
        impl Drop for FailSecondCopy {
            fn drop(&mut self) {
                FAIL_AT_TEST_BOUNDARY.set(&[]);
            }
        }
        let (_temp, store, link, _) = setup(true);
        let session = store.portal_link_ticket();
        let http = Script::new(vec![Reply::Pending], vec![]);
        assert!(
            !store
                .poll_staff_approval_using(link.id, session, &http)
                .unwrap()
                .recovery
        );
        let failing = FailSecondCopy;
        FAIL_AT_TEST_BOUNDARY.set(&["manifest.after-first-write"]);
        let http = Script::new(
            vec![Reply::Terminal(State::Expired, Reason::ChallengeExpired)],
            vec![],
        );
        let check = store
            .poll_staff_approval_using(link.id, session, &http)
            .unwrap();
        drop(failing);
        assert!(check.recovery, "the vault is read-only now");
        assert_eq!(check.link.approval_status, Some(State::Expired));
        assert!(matches!(
            store.poll_staff_approval_using(link.id, session, &Script::new(vec![], vec![])),
            Err(VaultError::RecoveryMode)
        ));
    }

    /// The checked-in FAKE package and the link it was sealed for.
    fn fixture_package() -> (StoredLink, wire::Outer, Vec<u8>, u64) {
        let packet: serde_json::Value = serde_json::from_str(include_str!(
            "../../tests/fixtures/java-delivery-interop-v1.json"
        ))
        .unwrap();
        assert_eq!(
            wire::sha256(include_bytes!(
                "../../tests/fixtures/java-delivery-interop-v1.json"
            )),
            "1072a30c81c71723b3470445ddf487ce8b362ef9d11ff4e94c1274d134cfa630"
        );
        let mut shared: serde_json::Value =
            serde_json::from_str(include_str!("../../tests/fixtures/delivery-contract.json"))
                .unwrap();
        shared["receiver"] = packet["receiver"].clone();
        let link = wire::tests::fixture_link(&shared);
        let outer: wire::Outer = serde_json::from_value(packet["outer"].clone()).unwrap();
        let sealed = wire::decode(packet["blob"].as_str().unwrap()).unwrap();
        (link, outer, sealed, packet["now"].as_u64().unwrap())
    }
    fn add_link(store: &VaultStore, link: &StoredLink) {
        store
            .mutate_recorded(|m, _| {
                m.portal_links.push(link.clone());
                Ok(())
            })
            .unwrap();
    }
    /// The package opened at its reference clock, and its signed original
    /// checked in process (unit tests have no PDF helper).
    fn opened_fixture(
        link: &StoredLink,
        outer: &wire::Outer,
        sealed: &[u8],
        now: u64,
    ) -> (wire::Opened, crate::signed_pdf::Manifest) {
        // Reference-clock input is a checked-in synthetic Java package. Verify
        // its real HPKE/ES256 and actual CMS signature before exercising the
        // durable-store/HTTP boundary; this is not a live helper/UI test.
        let opened = wire::open(outer, sealed, link, &[], now).unwrap();
        let signed: serde_json::Value = serde_json::from_str(include_str!(
            "../../tests/fixtures/mycarlos-signed-pdf-fixtures.json"
        ))
        .unwrap();
        let signed = &signed["documents"][0];
        let pdf = BASE64.decode(signed["pdf_b64"].as_str().unwrap()).unwrap();
        assert_eq!(opened.pdf.as_slice(), pdf);
        let manifest = BASE64
            .decode(signed["manifest_bytes_b64"].as_str().unwrap())
            .unwrap();
        let layout = crate::signed_pdf::SignatureLayout {
            byte_ranges: serde_json::from_value(signed["byte_ranges"].clone()).unwrap(),
            update_after_signature: false,
            encrypted: false,
        };
        let clinic = link.clinic.as_ref().unwrap();
        let pins = crate::signed_pdf::PinnedLink {
            clinic_id: clinic.clinic_id.clone(),
            recipient_id: clinic.recipient_id.clone(),
            signer_kids: clinic
                .clinic_keys
                .iter()
                .filter(|k| k.status == KeyStatus::Active)
                .map(|k| k.kid.clone())
                .collect(),
        };
        let crate::signed_pdf::Verdict::Verified {
            manifest: checked, ..
        } = crate::signed_pdf::check(&pdf, &layout, Some(&manifest), &[pins]).unwrap()
        else {
            panic!("actual signed original must match this test link");
        };
        (opened, checked)
    }
    /// The checked-in synthetic Java delivery, opened and its signed PDF
    /// verified, ready to commit: its link, envelope, contents and manifest.
    fn signed_delivery() -> (
        StoredLink,
        wire::Outer,
        wire::Opened,
        crate::signed_pdf::Manifest,
    ) {
        let (link, outer, sealed, now) = fixture_package();
        let (opened, checked) = opened_fixture(&link, &outer, &sealed, now);
        (link, outer, opened, checked)
    }
    fn add_signed_pending_delivery(store: &VaultStore) -> (StoredLink, Uuid, String) {
        let (link, outer, sealed, now) = fixture_package();
        add_link(store, &link);
        let (opened, checked) = opened_fixture(&link, &outer, &sealed, now);
        let (id, added) = store
            .commit_delivery(
                &outer,
                opened,
                &link,
                &checked,
                // The fixture's own clock: a carried check must be dated within the delivery's
                // life (`checked_within`).
                now * 1000,
                store.portal_link_ticket(),
            )
            .unwrap();
        assert!(added);
        let receipt = store
            .pending_receipts(&link, store.portal_link_ticket())
            .unwrap()[0]
            .receipt
            .clone();
        (link, id, receipt)
    }
    /// A document a clinic delivers for a person who is hidden is not filed into them: it waits
    /// in Shared with me, in plain view, with the person it was for on its history entry
    /// (#360, section 8.6). Restoring the person offers exactly that document back, and
    /// moving it makes it theirs; one the patient moved elsewhere in the meantime is not offered.
    #[test]
    fn should_file_a_delivery_for_a_hidden_person_in_shared_with_me_and_offer_it_back_on_restore() {
        let (_temp, store, _, _) = setup(false);
        let (link, outer, opened, checked) = signed_delivery();
        let person = store.snapshot().unwrap().profiles[0].id;
        store
            .update_profile_details(
                person,
                ProfileDetails {
                    full_name: Some(opened.manifest.patient.name.clone()),
                    birth_date: Some(opened.manifest.patient.birth_date.clone()),
                    previous_full_names: None,
                },
                &utc_date_text(crate::now_ms()),
                crate::now_ms(),
            )
            .unwrap();
        store.create_profile("FAKE Other Person", 6).unwrap();
        add_link(&store, &link);
        store.hide_profile(person, 100).unwrap();
        let shared = store.shared_profile().unwrap();

        let (id, added) = store
            .commit_delivery(
                &outer,
                opened,
                &link,
                &checked,
                200,
                store.portal_link_ticket(),
            )
            .unwrap();
        assert!(added);
        // In Shared with me, visible at once; the hidden person has nothing new in the library.
        let snapshot = store.snapshot().unwrap();
        let record = snapshot.records.iter().find(|r| r.id == id).unwrap();
        assert_eq!(record.profile_id, shared);
        assert_eq!(snapshot.hidden_profiles.len(), 1);
        assert_eq!(snapshot.hidden_profiles[0].documents, 0);
        // Said once to the check that filed it, naming nobody.
        assert!(store.take_arrived_for_hidden(id));
        assert!(!store.take_arrived_for_hidden(id));
        // The history keeps who it was for, and that the person was hidden.
        let entry = crate::vault::history_events_for_test(&store)
            .into_iter()
            .find(|e| e.event == HistoryEvent::DeliveryFiled)
            .unwrap();
        assert_eq!(entry.profile_id, Some(person));
        assert_eq!(entry.how.as_deref(), Some(HOW_PERSON_HIDDEN));
        // Its receipt is owed and sent as for any delivery.
        assert_eq!(
            store
                .pending_receipts(&link, store.portal_link_ticket())
                .unwrap()
                .len(),
            1
        );

        // Restore: offered back, by title; moving it makes it the person's.
        let arrived = store.restore_profile(person).unwrap();
        assert_eq!(arrived.len(), 1);
        assert_eq!(arrived[0].record_id, id);
        let moved = store.move_to_profile(vec![id], person, vec![]).unwrap();
        assert_eq!(moved.moved, vec![id]);
        // Hidden and restored again: it is no longer in Shared with me, so it is not offered.
        store.create_profile("FAKE Third Person", 7).unwrap();
        store.hide_profile(person, 300).unwrap();
        assert!(store.restore_profile(person).unwrap().is_empty());
    }

    /// Filing under a person (#340 phase 1): the clinic's birth date and the clinic's name must
    /// equal the person's, the name being their full name or a previous full name (#297), and
    /// exactly one person must match; anything else waits in Shared with me, showing the
    /// clinic's own name and birth date (never a hidden person's).
    #[test]
    fn should_file_a_delivery_by_full_name_or_a_previous_one_and_show_the_clinics_words_when_it_waits(
    ) {
        // Each case is a vault with its people, one delivery filed, and where it went.
        type Make<'a> = &'a dyn Fn(&str, &str, &str, Option<Vec<String>>) -> Uuid;
        let run = |people: &dyn Fn(Make<'_>, &str, &str)| {
            let (_temp, store, _, _) = setup(false);
            let (link, outer, opened, checked) = signed_delivery();
            let clinic_name = opened.manifest.patient.name.clone();
            let clinic_birth = opened.manifest.patient.birth_date.clone();
            let today = utc_date_text(crate::now_ms());
            let make = |display: &str, full: &str, birth: &str, previous: Option<Vec<String>>| {
                let id = store.create_profile(display, 5).unwrap();
                store
                    .update_profile_details(
                        id,
                        ProfileDetails {
                            full_name: (!full.is_empty()).then(|| full.to_owned()),
                            birth_date: (!birth.is_empty()).then(|| birth.to_owned()),
                            previous_full_names: previous,
                        },
                        &today,
                        crate::now_ms(),
                    )
                    .unwrap();
                id
            };
            people(&make, &clinic_name, &clinic_birth);
            add_link(&store, &link);
            let (id, _) = store
                .commit_delivery(
                    &outer,
                    opened,
                    &link,
                    &checked,
                    200,
                    store.portal_link_ticket(),
                )
                .unwrap();
            let shared = store.shared_profile().unwrap();
            let snapshot = store.snapshot().unwrap();
            let record = snapshot.records.iter().find(|r| r.id == id).unwrap();
            (
                record.profile_id,
                shared,
                record.clinic_patient.clone(),
                clinic_name,
                clinic_birth,
            )
        };
        // The full name, as before.
        let (to, shared, words, ..) = run(&|make, name, birth| {
            make("FAKE Exact", name, birth, None);
        });
        assert_ne!(to, shared);
        assert_eq!(words, None, "a filed document needs no explanation");
        // A previous full name counts, with the same birth date.
        let (to, shared, ..) = run(&|make, name, birth| {
            make(
                "FAKE Married",
                "FAKE Current Name",
                birth,
                Some(vec![name.to_owned()]),
            );
            make("FAKE Other", "FAKE Somebody", birth, None);
        });
        assert_ne!(to, shared);
        // A previous name with another birth date does not.
        let (to, shared, words, name, birth) = run(&|make, name, _| {
            make(
                "FAKE Married",
                "FAKE Current Name",
                "1990-01-01",
                Some(vec![name.to_owned()]),
            );
        });
        assert_eq!(to, shared);
        // ... and the document says what the clinic wrote, so the patient sees why.
        let words = words.unwrap();
        assert_eq!(
            (words.name.as_str(), words.birth_date.as_str()),
            (name.as_str(), birth.as_str())
        );
        // Nobody matches today, and the link is tied to no one.
        assert_eq!((words.link_person, words.matching_people.len()), (None, 0));
        // Two people who match (a current and a previous name) are ambiguous: nothing is chosen.
        let (to, shared, words, ..) = run(&|make, name, birth| {
            make("FAKE Exact", name, birth, None);
            make(
                "FAKE Married",
                "FAKE Current Name",
                birth,
                Some(vec![name.to_owned()]),
            );
        });
        assert_eq!(to, shared);
        // Both are named (by opaque id), so the screen can say why filing would not be on its own.
        assert_eq!(words.unwrap().matching_people.len(), 2);
        // A name with stray spaces around it is the same name: two such people are two matches,
        // which leave the document in Shared with me instead of being picked between silently.
        let (to, shared, ..) = run(&|make, name, birth| {
            make("FAKE Exact", name, birth, None);
            make("FAKE Padded", &format!("  {name} "), birth, None);
        });
        assert_eq!(to, shared);
        // ... and one such person alone files it.
        let (to, shared, ..) = run(&|make, name, birth| {
            make("FAKE Padded", &format!("{name}  "), birth, None);
        });
        assert_ne!(to, shared);
        // A name that is nearly the clinic's is not a match: never fuzzy.
        let (to, shared, ..) = run(&|make, name, birth| {
            make("FAKE Near", &format!("{name} Jr"), birth, None);
            make("FAKE Cased", &name.to_uppercase(), birth, None);
        });
        assert_eq!(to, shared);
    }

    /// A clinic link tied to a hidden person files only under them, so the document waits in
    /// Shared with me; the screen is told that the link is tied to a hidden person, never which
    /// one (#360), and nobody listed is named as the link's person.
    #[test]
    fn should_say_a_link_is_tied_to_a_hidden_person_without_naming_them() {
        let (_temp, store, _, _) = setup(false);
        let (mut link, outer, opened, checked) = signed_delivery();
        let person = store.create_profile("FAKE Linked Person", 5).unwrap();
        link.profile_id = Some(person);
        add_link(&store, &link);
        store.create_profile("FAKE Visible Person", 6).unwrap();
        store.hide_profile(person, 7).unwrap();
        let (id, _) = store
            .commit_delivery(
                &outer,
                opened,
                &link,
                &checked,
                200,
                store.portal_link_ticket(),
            )
            .unwrap();
        let snapshot = store.snapshot().unwrap();
        let record = snapshot.records.iter().find(|r| r.id == id).unwrap();
        assert_eq!(record.profile_id, store.shared_profile().unwrap());
        let words = record.clinic_patient.clone().unwrap();
        assert!(words.linked_to_hidden);
        assert_eq!(words.link_person, None);
        let json = serde_json::to_string(&words).unwrap();
        assert!(!json.contains(&person.to_string()));
    }

    /// Names are compared trimmed and in Unicode NFC, never folded: an accent typed as one
    /// character or as two is one name; another case or spelling is another name.
    #[test]
    fn should_compare_names_trimmed_and_in_nfc_and_never_fold_them() {
        assert!(same_name("Zo\u{e9} Example", "Zoe\u{0301} Example"));
        assert!(same_name("  Zo\u{e9} Example ", "Zoe\u{0301} Example"));
        assert!(!same_name("Zoe Example", "Zo\u{e9} Example"));
        assert!(!same_name("ZO\u{c9} EXAMPLE", "Zo\u{e9} Example"));
        assert!(!same_name("Zo\u{e9}  Example", "Zo\u{e9} Example"));
    }

    /// A hidden person is never filed into, and the clinic's words for them (their name) are not
    /// shown in Shared with me: that would show who is hidden (#360, #340).
    #[test]
    fn should_not_show_the_clinics_words_for_a_hidden_person_and_never_file_into_them() {
        let (_temp, store, _, _) = setup(false);
        let (link, outer, opened, checked) = signed_delivery();
        let today = utc_date_text(crate::now_ms());
        let person = store.snapshot().unwrap().profiles[0].id;
        store
            .update_profile_details(
                person,
                ProfileDetails {
                    full_name: None,
                    birth_date: Some(opened.manifest.patient.birth_date.clone()),
                    previous_full_names: Some(vec![opened.manifest.patient.name.clone()]),
                },
                &today,
                crate::now_ms(),
            )
            .unwrap();
        store.create_profile("FAKE Other Person", 6).unwrap();
        add_link(&store, &link);
        store.hide_profile(person, 100).unwrap();
        let (id, _) = store
            .commit_delivery(
                &outer,
                opened,
                &link,
                &checked,
                200,
                store.portal_link_ticket(),
            )
            .unwrap();
        let shared = store.shared_profile().unwrap();
        let snapshot = store.snapshot().unwrap();
        let record = snapshot.records.iter().find(|r| r.id == id).unwrap();
        assert_eq!(record.profile_id, shared);
        assert_eq!(record.clinic_patient, None);
        // Once they are restored, the document is a plain one waiting in Shared with me.
        store.restore_profile(person).unwrap();
        let snapshot = store.snapshot().unwrap();
        let record = snapshot.records.iter().find(|r| r.id == id).unwrap();
        assert!(record.clinic_patient.is_some());
    }

    /// Each unlock checks for new documents once (#128). A delivery its
    /// portal lists again at a later unlock, because the pickup confirmation
    /// did not reach the portal, is the one already filed: no second record,
    /// history entry or receipt. The next unlock's check then sends that same
    /// saved receipt, through `check_using`, and files nothing.
    ///
    /// The re-listing itself is committed directly: through `check_using`,
    /// `receive_delivery` verifies the PDF again with the confined helper
    /// and this device's clock before it reaches the record already filed,
    /// and the checked-in synthetic delivery needs its own reference clock
    /// (see the ignored helper tests).
    #[test]
    fn should_file_a_delivery_listed_again_after_lock_and_unlock_only_once() {
        let (_temp, store, _, _) = setup(false);
        let (link, id, receipt) = add_signed_pending_delivery(&store);
        let filed = |store: &VaultStore| {
            crate::vault::history_events_for_test(store)
                .iter()
                .filter(|e| e.event == HistoryEvent::DeliveryFiled)
                .count()
        };
        assert_eq!(filed(&store), 1);
        for _ in 0..2 {
            let ended = store.portal_link_ticket();
            store.lock();
            store.unlock(PASSWORD).unwrap();
            let session = store.portal_link_ticket();
            assert_ne!(session, ended, "a new session after the unlock");
            let history = crate::vault::history_events_for_test(&store).len();
            let (_, outer, opened, checked) = signed_delivery();
            assert_eq!(
                store
                    .commit_delivery(&outer, opened, &link, &checked, crate::now_ms(), session)
                    .unwrap(),
                (id, false)
            );
            assert_eq!(store.snapshot().unwrap().records.len(), 1);
            assert_eq!(filed(&store), 1);
            assert_eq!(crate::vault::history_events_for_test(&store).len(), history);
            let pending = store.pending_receipts(&link, session).unwrap();
            assert_eq!(pending.len(), 1);
            assert_eq!(pending[0].receipt, receipt);
        }
        store.lock();
        store.unlock(PASSWORD).unwrap();
        let session = store.portal_link_ticket();
        let sent = Mutex::new(Vec::new());
        let result = crate::portal_pickup::check_using(
            &store,
            session,
            &Script::new(vec![], vec![]),
            |to, method, path, body, _, _, _| {
                if path.ends_with("/receipt") {
                    assert_eq!((to.id, method), (link.id, "POST"));
                    sent.lock()
                        .unwrap()
                        .push(serde_json::from_slice::<serde_json::Value>(&body).unwrap());
                    Ok(picked_up())
                } else {
                    Ok(empty_page())
                }
            },
        )
        .unwrap();
        assert_eq!(
            (result.added, result.refused, result.receipts_pending),
            (0, 0, 0)
        );
        assert!(result.issues.is_empty());
        let sent = sent.into_inner().unwrap();
        assert_eq!(sent.len(), 1);
        assert_eq!(sent[0]["receipt"], receipt);
        assert_eq!(store.snapshot().unwrap().records.len(), 1);
        assert_eq!(filed(&store), 1);
        assert!(store.pending_receipts(&link, session).unwrap().is_empty());
    }
    /// Ben's D132c with clinic code v1 (#141, root-87's review of #138): a
    /// device the clinic approved by code is asked, and its documents are
    /// listed, like one approved by staff.
    #[test]
    fn should_ask_a_clinic_that_approved_this_device_by_code() {
        let (_, mut link, mut attempt) = portal_approval::first_fixture();
        let challenge =
            portal_approval::fixture_challenge_with(|c| c["approval_kind"] = "code".into());
        attempt.acceptance = Some(portal_approval::fixture_acceptance_with(&challenge, |a| {
            a["approval_kind"] = "code".into()
        }));
        attempt.challenge = Some(challenge);
        attempt.status = Some(State::Accepted);
        link.approval = Some(attempt);
        assert!(portal_approval::currently_approved(&link));
        assert!(portal_approval::approval_by_code(&link));
        assert!(crate::portal_pickup::worth_asking(&link));
        let temp = tempfile::tempdir().unwrap();
        let store = VaultStore::new(temp.path().join("vault"));
        store
            .create(PASSWORD, "FAKE Code Approved Patient", 1)
            .unwrap();
        store
            .mutate_recorded(|m, _| {
                m.portal_links.push(link.clone());
                Ok(())
            })
            .unwrap();
        let listed = Mutex::new(Vec::new());
        let result = crate::portal_pickup::check_asking_using(
            &store,
            store.portal_link_ticket(),
            // Approved already: its status is not read again.
            &Script::new(vec![], vec![]),
            |l, method, path, _, _, _, _| {
                assert_eq!(method, "GET");
                assert!(path.starts_with("/api/mycarlos/deliveries?"));
                listed.lock().unwrap().push(l.id);
                Ok(empty_page())
            },
        )
        .unwrap();
        assert_eq!(listed.into_inner().unwrap(), vec![link.id]);
        assert!(result.issues.is_empty());
    }
    /// Ben's D132c: the check after unlocking, and Check for new documents,
    /// ask only clinics that approved this device or have a request still
    /// open. No saved request, or one refused or ended, is no reason to ask.
    #[test]
    fn should_ask_only_clinics_that_approved_this_device_or_have_an_open_request() {
        for (state, asked) in [
            (None, false),
            (Some(State::Refused), false),
            (Some(State::Expired), false),
            (Some(State::Cancelled), false),
            (Some(State::Pending), true),
        ] {
            // A device the clinic approved, checked first.
            let (x, mut approved, mut accepted) = portal_approval::first_fixture();
            let first = &x["flows"]["first"];
            accepted.challenge = Some(first["challenge"]["compact"].as_str().unwrap().into());
            accepted.acceptance = Some(first["acceptance"]["compact"].as_str().unwrap().into());
            accepted.status = Some(State::Accepted);
            approved.approval = Some(accepted);
            // A second clinic's device, with a request in `state`.
            let (mut other, _, _, _) = signed_delivery();
            if let Some(state) = state {
                let mut attempt = portal_approval::create(
                    &other,
                    crate::now_ms() / 1000,
                    portal_approval::CONTRACT_V1,
                )
                .unwrap();
                attempt.status = Some(state);
                other.approval = Some(attempt);
            }
            let temp = tempfile::tempdir().unwrap();
            let store = VaultStore::new(temp.path().join("vault"));
            store.create(PASSWORD, "FAKE Asking Patient", 1).unwrap();
            store
                .mutate_recorded(|m, _| {
                    m.portal_links.push(approved.clone());
                    m.portal_links.push(other.clone());
                    Ok(())
                })
                .unwrap();
            assert!(crate::portal_pickup::worth_asking(&approved));
            assert_eq!(
                crate::portal_pickup::worth_asking(&other),
                asked,
                "{state:?}"
            );
            let approvals = Script::new(if asked { vec![Reply::Pending] } else { vec![] }, vec![]);
            let listed = Mutex::new(Vec::new());
            let result = crate::portal_pickup::check_asking_using(
                &store,
                store.portal_link_ticket(),
                &approvals,
                |link, method, path, _, _, _, _| {
                    assert_eq!(method, "GET");
                    assert!(path.starts_with("/api/mycarlos/deliveries?"));
                    listed.lock().unwrap().push(link.id);
                    Ok(empty_page())
                },
            )
            .unwrap();
            let expected = if asked {
                vec![approved.id, other.id]
            } else {
                vec![approved.id]
            };
            assert_eq!(listed.into_inner().unwrap(), expected, "{state:?}");
            // Its status is read only when its request is open.
            assert_eq!(
                approvals.calls.lock().unwrap().len(),
                usize::from(asked),
                "{state:?}"
            );
            assert!(result.issues.is_empty(), "{state:?}");
        }
        // A request the clinic has picked up is still open.
        let (mut other, _, _, _) = signed_delivery();
        let mut attempt =
            portal_approval::create(&other, crate::now_ms() / 1000, portal_approval::CONTRACT_V1)
                .unwrap();
        attempt.status = Some(State::ChallengeReady);
        other.approval = Some(attempt);
        assert!(crate::portal_pickup::worth_asking(&other));
        // So is a saved request with no status yet: it reads as pending.
        other.approval.as_mut().unwrap().status = None;
        assert!(crate::portal_pickup::worth_asking(&other));
    }
    fn not_found_page() -> crate::portal_client::ApiResponse {
        crate::portal_client::ApiResponse {
            status: 404,
            body: Zeroizing::new(br#"{"detail":"not found"}"#.to_vec()),
            date: None,
            retry_after: None,
        }
    }
    /// An approved device, and a second device of this vault with a request
    /// still open, on the same portal (all FAKE). The second stands for a
    /// device a reset portal deleted. It comes first: the portal's answer to
    /// the working one, later in the check, still counts.
    fn store_with_a_gone_device(temp: &tempfile::TempDir) -> (VaultStore, StoredLink, StoredLink) {
        let (x, mut working, mut accepted) = portal_approval::first_fixture();
        let first = &x["flows"]["first"];
        accepted.challenge = Some(first["challenge"]["compact"].as_str().unwrap().into());
        accepted.acceptance = Some(first["acceptance"]["compact"].as_str().unwrap().into());
        accepted.status = Some(State::Accepted);
        working.approval = Some(accepted);
        let (mut gone, _, _, _) = signed_delivery();
        // Same portal first: the request it signs names it.
        gone.portal_base = working.portal_base.clone();
        let mut attempt =
            portal_approval::create(&gone, crate::now_ms() / 1000, portal_approval::CONTRACT_V1)
                .unwrap();
        attempt.status = Some(State::Pending);
        gone.approval = Some(attempt);
        let store = VaultStore::new(temp.path().join("vault"));
        store
            .create(PASSWORD, "FAKE Gone Device Patient", 1)
            .unwrap();
        store
            .mutate_recorded(|m, _| {
                m.portal_links.push(gone.clone());
                m.portal_links.push(working.clone());
                Ok(())
            })
            .unwrap();
        assert!(crate::portal_pickup::worth_asking(&gone));
        assert!(crate::portal_pickup::worth_asking(&working));
        (store, working, gone)
    }
    /// Demo fix (29 Oct, Ben): a device a reset portal deleted answers "not
    /// found". The portal answered another device of this vault in the same
    /// check, so it is said removed and not asked again in this run: not its
    /// documents, not its request's status.
    #[test]
    fn should_not_ask_again_about_a_device_its_portal_no_longer_knows() {
        let temp = tempfile::tempdir().unwrap();
        let (store, working, gone) = store_with_a_gone_device(&temp);
        // One status read: the first check's. A second would find no reply.
        let approvals = Script::new(vec![Reply::Pending], vec![]);
        let asked = Mutex::new(Vec::new());
        let check = || {
            crate::portal_pickup::check_asking_using(
                &store,
                store.portal_link_ticket(),
                &approvals,
                |l, _, _, _, _, _, _| {
                    asked.lock().unwrap().push(l.id);
                    Ok(if l.id == working.id {
                        empty_page()
                    } else {
                        not_found_page()
                    })
                },
            )
            .unwrap()
        };
        let removed = |result: &crate::portal_pickup::CheckResult| {
            result
                .issues
                .iter()
                .filter(|i| i.link_id == gone.id)
                .map(|i| i.code.as_str())
                .collect::<Vec<_>>()
                == vec!["portal_device_removed"]
        };
        let first = check();
        assert_eq!(*asked.lock().unwrap(), vec![gone.id, working.id]);
        assert!(
            removed(&first),
            "{:?}",
            first.issues.iter().map(|i| &i.code).collect::<Vec<_>>()
        );
        assert!(!first.issues.iter().any(|i| i.link_id == working.id));
        assert!(store.link_gone(gone.id));
        asked.lock().unwrap().clear();
        let second = check();
        assert_eq!(*asked.lock().unwrap(), vec![working.id]);
        assert!(removed(&second));
        assert_eq!(approvals.calls.lock().unwrap().len(), 1);
        // A status refresh does not ask about it either.
        assert!(matches!(
            store.refresh_device_approval(gone.id, store.portal_link_ticket()),
            Err(VaultError::Portal(portal_link::LinkError::DeviceRemoved))
        ));
    }
    /// root-53's review: a "not found" for one receipt (a delivery the portal
    /// no longer has) says nothing about the device. A device whose receipt
    /// got one, and whose check then failed, is not marked gone, even though
    /// the same portal answered another device of this vault.
    #[test]
    fn should_not_mark_a_device_gone_for_a_receipt_not_found() {
        let temp = tempfile::tempdir().unwrap();
        let store = VaultStore::new(temp.path().join("vault"));
        store
            .create(PASSWORD, "FAKE Receipt Not Found Patient", 1)
            .unwrap();
        let (with_receipt, _, _) = add_signed_pending_delivery(&store);
        // Another device of this vault on the same portal, which answers.
        let (_, mut other, _) = portal_approval::first_fixture();
        other.approval = None;
        other.portal_base = with_receipt.portal_base.clone();
        add_link(&store, &other);
        let posted = Mutex::new(0);
        for _ in 0..2 {
            crate::portal_pickup::check_using(
                &store,
                store.portal_link_ticket(),
                &Script::new(vec![], vec![]),
                |l, method, _, _, _, _, _| {
                    if l.id == other.id {
                        return Ok(empty_page());
                    }
                    assert_eq!(method, "POST");
                    *posted.lock().unwrap() += 1;
                    Ok(not_found_page())
                },
            )
            .unwrap();
            assert!(!store.link_gone(with_receipt.id));
        }
        // Asked again on the second check.
        assert_eq!(*posted.lock().unwrap(), 2);
    }
    /// The control: "not found" from a portal that answered no device of
    /// this vault may be a portal that is not there; it is asked again.
    #[test]
    fn should_ask_again_when_the_portal_answered_no_device() {
        let temp = tempfile::tempdir().unwrap();
        let (store, working, gone) = store_with_a_gone_device(&temp);
        let approvals = Script::new(vec![Reply::Pending, Reply::Pending], vec![]);
        let asked = Mutex::new(0);
        for _ in 0..2 {
            crate::portal_pickup::check_asking_using(
                &store,
                store.portal_link_ticket(),
                &approvals,
                |_, _, _, _, _, _, _| {
                    *asked.lock().unwrap() += 1;
                    Ok(not_found_page())
                },
            )
            .unwrap();
        }
        assert_eq!(*asked.lock().unwrap(), 4);
        assert!(!store.link_gone(gone.id) && !store.link_gone(working.id));
    }

    /// Production eligibility must keep a previously approved clinic eligible
    /// after a newer request ends, and retry its stored receipt byte for byte.
    /// The custody helper below rewrites fixture identifiers; this exercises
    /// saved-custody admission and retry, not a new clinic-signature proof.
    #[test]
    fn production_check_retries_known_custody_with_archived_approval_after_restart() {
        let (_temp, store, link, _) = setup(true);
        let approved = store
            .refresh_staff_approval_using(
                &link,
                store.portal_link_ticket(),
                &Script::new(vec![Reply::Accepted], vec![]),
            )
            .unwrap();
        let mut link = approved.clone();
        link.approval_history.push(link.approval.take().unwrap());
        let mut current =
            portal_approval::create(&link, crate::now_ms() / 1000, portal_approval::CONTRACT_V1)
                .unwrap();
        current.status = Some(State::Refused);
        current.reason = Some(Reason::StaffRequired);
        link.approval = Some(current);
        store
            .mutate_recorded(|m, _| {
                m.portal_links[0] = link.clone();
                Ok(())
            })
            .unwrap();
        assert!(crate::portal_pickup::worth_asking(&link));
        let record = add_unsent_delivery_for(&store, &link);
        let receipt = store
            .pending_receipts_checked(&link, store.portal_link_ticket())
            .unwrap()
            .ready[0]
            .receipt
            .clone();
        let approvals = Script::new(vec![], vec![]);
        let sent = Mutex::new(Vec::new());
        let first = crate::portal_pickup::check_asking_using(
            &store,
            store.portal_link_ticket(),
            &approvals,
            |to, method, path, body, _, _, _| {
                assert_eq!((to.id, method), (link.id, "POST"));
                assert!(path.ends_with("/receipt"));
                sent.lock().unwrap().push(body);
                Err(portal_link::LinkError::Network)
            },
        )
        .unwrap();
        assert_eq!(first.receipts_pending, 1);
        assert_eq!(first.issues.len(), 1);
        let store = restart(store);
        let second = crate::portal_pickup::check_asking_using(
            &store,
            store.portal_link_ticket(),
            &approvals,
            |to, method, path, body, _, _, _| {
                assert_eq!(to.id, link.id);
                if path.ends_with("/receipt") {
                    assert_eq!(method, "POST");
                    sent.lock().unwrap().push(body);
                    Ok(picked_up())
                } else {
                    assert_eq!(method, "GET");
                    assert!(path.starts_with("/api/mycarlos/deliveries?"));
                    Ok(empty_page())
                }
            },
        )
        .unwrap();
        assert_eq!(
            (second.added, second.refused, second.receipts_pending),
            (0, 0, 0)
        );
        assert!(second.issues.is_empty());
        assert!(approvals.calls.lock().unwrap().is_empty());
        let sent = sent.into_inner().unwrap();
        assert_eq!(sent.len(), 2);
        assert_eq!(sent[0], sent[1]);
        assert_eq!(
            serde_json::from_slice::<serde_json::Value>(&sent[1]).unwrap()["receipt"],
            receipt
        );
        assert_eq!(
            store
                .snapshot()
                .unwrap()
                .records
                .iter()
                .map(|r| r.id)
                .collect::<Vec<_>>(),
            vec![record]
        );
    }

    #[test]
    fn production_check_preserves_original_and_aid_receipts_on_device_removal() {
        for aid in [false, true] {
            for (code, expected) in [
                ("device_removed", "portal_device_removed"),
                ("forbidden", "portal_link_incomplete"),
            ] {
                let (_temp, store, mut link, record) = vault_with_readable_pair_original();
                let (outer, sealed) = aid_vector("a reading aid for a filed original");
                let session = store.portal_link_ticket();
                assert!(matches!(
                    store
                        .receive_aid_at(&outer, &sealed, &link, session, NOW_MS)
                        .unwrap(),
                    AidFiling::Filed
                ));
                link.approval = Some(
                    portal_approval::create(
                        &link,
                        crate::now_ms() / 1000,
                        portal_approval::CONTRACT_V1,
                    )
                    .unwrap(),
                );
                store
                    .mutate_recorded(|m, _| {
                        m.portal_links[0] = link.clone();
                        Ok(())
                    })
                    .unwrap();
                assert!(crate::portal_pickup::worth_asking(&link));
                let pending = store.pending_receipts_checked(&link, session).unwrap();
                assert_eq!(
                    (
                        pending.ready.len(),
                        pending.ready_aids.len(),
                        pending.damaged
                    ),
                    (1, 1, 0)
                );
                let (delivery, receipt) = if aid {
                    store
                        .settle_receipt(
                            &link,
                            &pending.ready[0],
                            wire::ReceiptOutcome::PickedUp,
                            session,
                        )
                        .unwrap();
                    (
                        pending.ready_aids[0].outer.delivery_id.clone(),
                        pending.ready_aids[0].receipt.clone(),
                    )
                } else {
                    store
                        .settle_aid_receipt(
                            &link,
                            &pending.ready_aids[0],
                            wire::ReceiptOutcome::PickedUp,
                            session,
                        )
                        .unwrap();
                    (
                        pending.ready[0].outer.delivery_id.clone(),
                        pending.ready[0].receipt.clone(),
                    )
                };
                let sent = Mutex::new(Vec::new());
                let approvals = Script::new(vec![Reply::Pending], vec![]);
                let refused = crate::portal_pickup::check_asking_using(
                    &store,
                    session,
                    &approvals,
                    |to, method, path, body, _, _, _| {
                        assert_eq!((to.id, method), (link.id, "POST"));
                        assert_eq!(path, format!("/api/mycarlos/deliveries/{delivery}/receipt"));
                        sent.lock().unwrap().push(body);
                        Ok(refusal(code))
                    },
                )
                .unwrap();
                assert_eq!(issues(&refused), vec![(link.id, expected)]);
                assert_eq!(refused.receipts_pending, 1);
                assert!(approvals.calls.lock().unwrap().is_empty());
                let store = restart(store);
                let pending = store
                    .pending_receipts_checked(&link, store.portal_link_ticket())
                    .unwrap();
                let kept = if aid {
                    &pending.ready_aids[0].receipt
                } else {
                    &pending.ready[0].receipt
                };
                assert_eq!(kept, &receipt);
                let retried = crate::portal_pickup::check_asking_using(
                    &store,
                    store.portal_link_ticket(),
                    &approvals,
                    |to, method, path, body, _, _, _| {
                        assert_eq!(to.id, link.id);
                        if method == "POST" {
                            assert_eq!(
                                path,
                                format!("/api/mycarlos/deliveries/{delivery}/receipt")
                            );
                            sent.lock().unwrap().push(body);
                            Ok(picked_up())
                        } else {
                            assert!(path.starts_with("/api/mycarlos/deliveries?"));
                            Ok(empty_page())
                        }
                    },
                )
                .unwrap();
                assert_eq!(
                    (retried.added, retried.refused, retried.receipts_pending),
                    (0, 0, 0)
                );
                assert!(retried.issues.is_empty());
                assert_eq!(approvals.calls.lock().unwrap().len(), 1);
                let sent = sent.into_inner().unwrap();
                assert_eq!(sent.len(), 2);
                assert_eq!(sent[0], sent[1]);
                assert_eq!(
                    serde_json::from_slice::<serde_json::Value>(&sent[1]).unwrap()["receipt"],
                    receipt
                );
                assert_eq!(store.snapshot().unwrap().records[0].id, record);
                assert_eq!(
                    stored_aid(&store, record).unwrap().outer.delivery_id,
                    outer.delivery_id
                );
            }
        }
    }

    fn check_reading_aid_download_refusal(status: u16, code: &str, expected: Option<&str>) {
        let (_temp, store, mut link, record) = vault_with_readable_pair_original();
        let session = store.portal_link_ticket();
        let pending = store.pending_receipts_checked(&link, session).unwrap();
        store
            .settle_receipt(
                &link,
                &pending.ready[0],
                wire::ReceiptOutcome::PickedUp,
                session,
            )
            .unwrap();
        link.approval = Some(
            portal_approval::create(&link, crate::now_ms() / 1000, portal_approval::CONTRACT_V1)
                .unwrap(),
        );
        store
            .mutate_recorded(|m, _| {
                m.portal_links[0] = link.clone();
                Ok(())
            })
            .unwrap();
        let (outer, _) = aid_vector("a reading aid for a filed original");
        let fetched = Mutex::new(Vec::new());
        let approvals = Script::new(vec![Reply::Pending], vec![]);
        let result = crate::portal_pickup::check_asking_using(
            &store,
            session,
            &approvals,
            |to, method, path, _, _, _, _| {
                assert_eq!((to.id, method), (link.id, "GET"));
                fetched.lock().unwrap().push(path.to_owned());
                if path.starts_with("/api/mycarlos/deliveries?") {
                    Ok(listing(std::slice::from_ref(&outer)))
                } else {
                    assert_eq!(
                        path,
                        format!("/api/mycarlos/deliveries/{}", outer.delivery_id)
                    );
                    Ok(reply(
                        status,
                        &serde_json::to_vec(&serde_json::json!({"code": code})).unwrap(),
                    ))
                }
            },
        )
        .unwrap();
        assert_eq!(
            fetched.into_inner().unwrap(),
            vec![
                "/api/mycarlos/deliveries?limit=50&accept=reading-aid/1".to_owned(),
                format!("/api/mycarlos/deliveries/{}", outer.delivery_id),
            ]
        );
        assert_eq!(
            issues(&result),
            expected
                .map(|code| vec![(link.id, code)])
                .unwrap_or_default()
        );
        assert_eq!(
            (result.added, result.refused, result.receipts_pending),
            (0, 0, 0)
        );
        assert_eq!(approvals.calls.lock().unwrap().len(), 1);
        assert_eq!(store.snapshot().unwrap().records[0].id, record);
        assert!(stored_aid(&store, record).is_none());
    }
    #[test]
    fn production_check_reports_removed_reading_aid_download() {
        check_reading_aid_download_refusal(403, "device_removed", Some("portal_device_removed"));
    }
    #[test]
    fn production_check_keeps_other_reading_aid_download_refusals_unchanged() {
        for (status, code) in [
            (403, "forbidden"),
            (404, "delivery_not_found"),
            (500, "device_removed"),
        ] {
            check_reading_aid_download_refusal(status, code, None);
        }
    }

    /// Re-sign and re-seal the public FAKE package at today's clock, through
    /// the existing fixture producer. PDF bytes stay unchanged and readable.
    fn current_pair_original() -> (tempfile::TempDir, VaultStore, StoredLink, Uuid, u64) {
        let (temp, store, link, record) = vault_with_readable_pair_original();
        let now = crate::now_ms() / 1000;
        let pair = pair_fixture();
        let mut packet = pair["original_package"].clone();
        packet["receiver"] = pair["receiver"].clone();
        packet["now"] = now.into();
        let (outer, sealed, _, _) = wire::tests::mutated_packet(&packet, |claims| {
            claims["created_at"] = (now - 60).into();
            claims["expires_at"] = (now + 3600).into();
        });
        let opened = wire::open(&outer, &sealed, &link, &[], now).unwrap();
        store
            .mutate_recorded(|m, _| {
                let head = m.history.head.clone();
                let record = m.records.iter_mut().find(|r| r.id == record).unwrap();
                let original = record.original_pdf.as_ref().unwrap();
                assert_eq!(wire::sha256(&opened.pdf), original.sha256);
                assert_eq!(opened.pdf.len() as u64, original.plaintext_size);
                let custody = record.delivery.as_mut().unwrap();
                custody.outer = outer.clone();
                custody.manifest = opened.manifest.clone();
                custody.manifest_compact = opened.manifest_compact.clone();
                custody.checked_at_ms = now * 1000;
                custody.anchor_head = head.clone();
                let anchor = link.keys.anchor(&wire::head_bytes(&head).unwrap()).unwrap();
                custody.receipt = link.keys.sign(
                    &serde_json::to_vec(&Receipt::new(&outer, &opened.manifest, anchor, now))
                        .unwrap(),
                );
                custody.receipt_outcome = None;
                Ok(())
            })
            .unwrap();
        let pending = store
            .pending_receipts_checked(&link, store.portal_link_ticket())
            .unwrap();
        assert_eq!(
            (
                pending.ready.len(),
                pending.ready_aids.len(),
                pending.damaged
            ),
            (1, 0, 0)
        );
        (temp, store, link, record, now)
    }

    fn current_aid_packet(name: &str, now: u64, reviewed_at: u64) -> (wire::Outer, Vec<u8>) {
        let pair = pair_fixture();
        let mut packet = pair["packages"]["accept"]
            .as_array()
            .unwrap()
            .iter()
            .find(|v| v["name"] == name)
            .unwrap()
            .clone();
        packet["receiver"] = pair["receiver"].clone();
        packet["now"] = now.into();
        let (outer, sealed, _, _) = wire::tests::mutated_packet(&packet, |claims| {
            claims["created_at"] = (now - 60).into();
            claims["expires_at"] = (now + 3600).into();
            claims["approval"]["reviewed_at"] = reviewed_at.into();
        });
        (outer, sealed)
    }

    fn check_not_filed_aid_receipt_refusal(rechecked: bool, code: &str, expected: Option<&str>) {
        let (_temp, store, mut link, record, now) = current_pair_original();
        let session = store.portal_link_ticket();
        let pending = store.pending_receipts_checked(&link, session).unwrap();
        store
            .settle_receipt(
                &link,
                &pending.ready[0],
                wire::ReceiptOutcome::PickedUp,
                session,
            )
            .unwrap();
        let (held_outer, held_sealed) =
            current_aid_packet("an aid the device filed but never confirmed", now, now - 10);
        assert!(matches!(
            store
                .receive_aid(&held_outer, &held_sealed, &link, session)
                .unwrap(),
            AidFiling::Filed
        ));
        let held = stored_aid(&store, record).unwrap();
        store
            .settle_aid_receipt(&link, &held, wire::ReceiptOutcome::PickedUp, session)
            .unwrap();
        let held = stored_aid(&store, record).unwrap();
        let (older_outer, older_sealed) =
            current_aid_packet("a reading aid for a filed original", now, now - 20);
        assert_ne!(older_outer.delivery_id, held_outer.delivery_id);
        if rechecked {
            // A verified aid waited before the original/newer review arrived.
            // Keep actual encrypted objects and restore the same readable record.
            let saved_record = store.session().as_ref().unwrap().manifest.records[0].clone();
            store
                .mutate_recorded(|m, _| {
                    m.records.clear();
                    Ok(())
                })
                .unwrap();
            assert!(matches!(
                store
                    .receive_aid(&older_outer, &older_sealed, &link, session)
                    .unwrap(),
                AidFiling::Waiting
            ));
            store
                .mutate_recorded(|m, _| {
                    m.records.push(saved_record);
                    Ok(())
                })
                .unwrap();
            assert_eq!(waiting_aids(&store).len(), 1);
        }
        link.approval =
            Some(portal_approval::create(&link, now, portal_approval::CONTRACT_V1).unwrap());
        store
            .mutate_recorded(|m, _| {
                m.portal_links[0] = link.clone();
                Ok(())
            })
            .unwrap();
        let pending = store.pending_receipts_checked(&link, session).unwrap();
        assert_eq!(
            (
                pending.ready.len(),
                pending.ready_aids.len(),
                pending.damaged
            ),
            (0, 0, 0)
        );
        let sent = Mutex::new(Vec::new());
        let approvals = Script::new(vec![Reply::Pending], vec![]);
        let result = crate::portal_pickup::check_asking_using(
            &store,
            session,
            &approvals,
            |to, method, path, body, _, _, _| {
                assert_eq!(to.id, link.id);
                sent.lock()
                    .unwrap()
                    .push((method.to_owned(), path.to_owned()));
                if path.starts_with("/api/mycarlos/deliveries?") {
                    assert_eq!(method, "GET");
                    Ok(if rechecked {
                        empty_page()
                    } else {
                        listing(std::slice::from_ref(&older_outer))
                    })
                } else if path.ends_with("/receipt") {
                    assert_eq!(
                        (method, path),
                        (
                            "POST",
                            format!(
                                "/api/mycarlos/deliveries/{}/receipt",
                                older_outer.delivery_id
                            )
                            .as_str()
                        )
                    );
                    let posted: serde_json::Value = serde_json::from_slice(&body).unwrap();
                    let receipt = posted["receipt"].as_str().unwrap();
                    let (payload, _) = wire::split_compact(receipt, 4096).unwrap();
                    let claims: wire::Receipt = serde_json::from_slice(&payload).unwrap();
                    assert_eq!(claims.delivery_id, older_outer.delivery_id);
                    Ok(refusal(code))
                } else {
                    assert!(!rechecked);
                    assert_eq!(
                        (method, path),
                        (
                            "GET",
                            format!("/api/mycarlos/deliveries/{}", older_outer.delivery_id)
                                .as_str()
                        )
                    );
                    Ok(reply(200, &older_sealed))
                }
            },
        )
        .unwrap();
        let sent = sent.into_inner().unwrap();
        assert_eq!(sent.len(), if rechecked { 2 } else { 3 });
        assert_eq!(sent.last().unwrap().0, "POST");
        assert_eq!(
            issues(&result),
            expected.map(|c| vec![(link.id, c)]).unwrap_or_default()
        );
        assert_eq!(
            (result.added, result.refused, result.receipts_pending),
            (0, 1, 0)
        );
        assert_eq!(stored_aid(&store, record).unwrap().outer, held.outer);
        assert_eq!(stored_aid(&store, record).unwrap().receipt, held.receipt);
        assert!(waiting_aids(&store).is_empty());
        let pending = store.pending_receipts_checked(&link, session).unwrap();
        assert_eq!(
            (
                pending.ready.len(),
                pending.ready_aids.len(),
                pending.damaged
            ),
            (0, 0, 0)
        );
    }
    #[test]
    fn production_best_effort_reports_removed_device_on_not_filed_aid_receipt() {
        check_not_filed_aid_receipt_refusal(false, "device_removed", Some("portal_device_removed"));
    }
    #[test]
    fn production_best_effort_reports_removed_device_on_rechecked_aid_receipt() {
        check_not_filed_aid_receipt_refusal(true, "device_removed", Some("portal_device_removed"));
    }
    #[test]
    fn production_best_effort_keeps_other_receipt_refusals_unchanged() {
        for rechecked in [false, true] {
            check_not_filed_aid_receipt_refusal(rechecked, "forbidden", None);
        }
    }

    // SOURCE ONLY: insert these two functions INSIDE the existing cfg(test)
    // vault::delivery::approval_recovery_tests module. They use its actual encrypted
    // saved-custody fixture helpers. As documented by add_unsent_delivery_for, the
    // fixture derives local custody/receipt identities AFTER validation; it is not
    // a new proof of clinic signatures, pickup authentication, HTTP or OS display.
    // Requires source04 CycleControl::test_counts() and Arc portal_session.

    #[test]
    fn actual_pending_candidate_cap_retains_the_unadmitted_sixty_fifth_record() {
        use crate::document_collection::{CycleControl, ScanCursor};
        use std::{
            sync::{atomic::AtomicBool, Arc},
            time::Instant,
        };

        let temp = tempfile::tempdir().unwrap();
        let store = VaultStore::new(temp.path().join("vault"));
        store.create(PASSWORD, "FAKE Approval Patient", 1).unwrap();
        let (link, seed, _) = add_signed_pending_delivery(&store);
        let ids = add_scan_prefix(&store, &link, seed, 64, None);
        // A short corrupt physical file keeps this a candidate-boundary test,
        // rather than accidentally exhausting40MiB before reaching candidate64.
        for id in &ids[..64] {
            let (path, _, permissions) = object_file(&store, *id);
            replace_object(&path, b"", permissions);
        }
        let last = ids[64];
        let (last_delivery, ciphertext_bytes) = {
            let guard = store.session();
            let record = guard
                .as_ref()
                .unwrap()
                .manifest
                .records
                .iter()
                .find(|record| record.id == last)
                .unwrap();
            let bytes: usize = record
                .objects()
                .map(|object| {
                    std::fs::metadata(store.root.join("objects").join(object.object_name))
                        .unwrap()
                        .len() as usize
                })
                .sum();
            (
                record.delivery.as_ref().unwrap().outer.delivery_id.clone(),
                bytes,
            )
        };
        assert!(ciphertext_bytes > 0 && ciphertext_bytes < 40 * 1024 * 1024);
        let ticket = store.portal_link_ticket();
        let mut cursor = ScanCursor::default();
        let first = CycleControl::new(Instant::now(), Arc::new(AtomicBool::new(false)))
            .with_session(store.portal_session.clone(), ticket);
        let pending = store
            .pending_receipts_controlled(&link, ticket, &first, &mut cursor)
            .unwrap();
        assert!(pending.ready.is_empty());
        assert_eq!(pending.damaged, 64);
        assert_eq!(first.test_counts(), (65, 64, 0));
        assert_eq!(first.reason(), None, "scan allowance is not corrupt data");

        let next = CycleControl::new(Instant::now(), Arc::new(AtomicBool::new(false)))
            .with_session(store.portal_session.clone(), ticket);
        let pending = store
            .pending_receipts_controlled(&link, ticket, &next, &mut cursor)
            .unwrap();
        assert_eq!(pending.damaged, 0);
        assert_eq!(pending.ready.len(), 1);
        assert_eq!(pending.ready[0].outer.delivery_id, last_delivery);
        assert_eq!(next.test_counts(), (1, 1, ciphertext_bytes));
        assert!(pending.ready[0].receipt_outcome.is_none());
        // Reading pending custody never acknowledges it or invents another record.
        let guard = store.session();
        assert_eq!(guard.as_ref().unwrap().manifest.records.len(), 65);
        assert!(guard
            .as_ref()
            .unwrap()
            .manifest
            .records
            .iter()
            .all(|record| { record.delivery.as_ref().unwrap().receipt_outcome.is_none() }));
    }

    /// Build this scan's settled input in one validated commit, rather than
    /// revalidating every earlier receipt after each individual fixture write.
    /// Each record still has its own encrypted objects and genuine signatures.
    /// This constructs local saved custody, not a claim of receipt HTTP.
    fn add_settled_scan_prefix(store: &VaultStore, link: &StoredLink, pending_id: Uuid) {
        let _ = add_scan_prefix(store, link, pending_id, 257, Some(ReceiptOutcome::PickedUp));
    }

    /// Prepend independently encrypted and signed custody in one normal commit.
    /// Return ids in scan order, including the untouched pending seed last.
    fn add_scan_prefix(
        store: &VaultStore,
        link: &StoredLink,
        pending_id: Uuid,
        prefix_count: usize,
        receipt_outcome: Option<ReceiptOutcome>,
    ) -> Vec<Uuid> {
        use p256::ecdsa::{signature::Signer, Signature, SigningKey};
        use sha2::Digest as _;

        let (template, vault_id, keys, pdf) = {
            let guard = store.session();
            let open = guard.as_ref().unwrap();
            assert_eq!(open.manifest.records.len(), 1);
            let record = open.manifest.records[0].clone();
            assert_eq!(record.id, pending_id);
            let keys = derive_keys(open.manifest.vault_id, &open.master_key).unwrap();
            let mut pdf = Zeroizing::new(Vec::new());
            read_object_ref(
                &store.root.join("objects").join(&record.object_name),
                open.manifest.vault_id,
                &keys,
                record.objects().next().unwrap(),
                &mut *pdf,
            )
            .unwrap();
            (record, open.manifest.vault_id, keys, pdf)
        };
        // Same documented FAKE key derivation as portal_delivery::tests.
        // Every derived manifest is checked against this link's pinned key.
        let fixture: serde_json::Value =
            serde_json::from_str(include_str!("../../tests/fixtures/delivery-contract.json"))
                .unwrap();
        let mut scalar: [u8; 32] = Sha256::digest(
            fixture["keys"]["clinic_a"]["seed_text"]
                .as_str()
                .unwrap()
                .as_bytes(),
        )
        .into();
        for byte in scalar.iter_mut().rev() {
            let (value, carry) = byte.overflowing_add(1);
            *byte = value;
            if !carry {
                break;
            }
        }
        let signer = SigningKey::from_slice(&scalar).unwrap();
        let objects = store.root.join("objects");
        let mut prefix = Vec::with_capacity(prefix_count);
        for _ in 0..prefix_count {
            let mut record = template.clone();
            record.id = Uuid::new_v4();
            record.object_name = format!("{}.mcobj", Uuid::new_v4());
            let mut key = Zeroizing::new([0; 32]);
            OsRng.fill_bytes(key.as_mut());
            let encrypted = encrypt_object(
                Box::new(io::Cursor::new(pdf.to_vec())),
                &objects.join(&record.object_name),
                ObjectContext {
                    vault_id,
                    record_id: record.id,
                    profile_id: record.profile_id,
                },
                &key,
                &keys.fingerprint,
            )
            .unwrap();
            record.plaintext_size = encrypted.plaintext_size;
            record.fingerprint = BASE64.encode(encrypted.fingerprint);
            record.wrapped_object_key =
                wrap_secret(&keys.object_wrap, &key, record.id.as_bytes()).unwrap();
            record.original_pdf = Some(
                store
                    .stage_original_pdf(
                        vault_id,
                        &keys,
                        &record,
                        &objects.join(&record.object_name),
                        &objects,
                    )
                    .unwrap(),
            );
            let custody = record.delivery.as_mut().unwrap();
            custody.outer.delivery_id = Uuid::new_v4().to_string();
            custody.manifest.delivery_id = custody.outer.delivery_id.clone();
            let payload = serde_json::to_vec(&custody.manifest).unwrap();
            let signature: Signature = signer.sign(&payload);
            custody.manifest_compact = format!(
                "{}.{}",
                base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(&payload),
                base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(signature.to_bytes())
            );
            assert_eq!(
                wire::signed_payload(
                    &custody.manifest_compact,
                    &link.clinic.as_ref().unwrap().clinic_keys,
                    16 * 1024,
                )
                .unwrap(),
                payload
            );
            let head = wire::head_bytes(&custody.anchor_head).unwrap();
            let receipt = Receipt::new(
                &custody.outer,
                &custody.manifest,
                link.keys.anchor(&head).unwrap(),
                custody.checked_at_ms / 1000,
            );
            custody.receipt = link.keys.sign(&serde_json::to_vec(&receipt).unwrap());
            custody.receipt_outcome = receipt_outcome;
            prefix.push(record);
        }
        sync_dir(&objects).unwrap();
        let ids = prefix
            .iter()
            .map(|record| record.id)
            .chain(std::iter::once(pending_id))
            .collect();
        store
            .mutate_recorded(|manifest, entries| {
                assert_eq!(manifest.records.len(), 1);
                assert_eq!(manifest.records[0].id, pending_id);
                for record in &prefix {
                    let custody = record.delivery.as_ref().unwrap();
                    let settled_how = custody.receipt_outcome.map(|outcome| match outcome {
                        ReceiptOutcome::PickedUp => "picked_up",
                        ReceiptOutcome::Gone => "delivery_not_found",
                    });
                    for (event, how) in std::iter::once((HistoryEvent::DeliveryFiled, None)).chain(
                        settled_how.map(|how| (HistoryEvent::DeliveryReceiptSettled, Some(how))),
                    ) {
                        let mut entry = record_entry(event, record.imported_at_ms, record);
                        entry.portal_link_id = Some(link.id);
                        entry.delivery_id = Some(custody.outer.delivery_id.clone());
                        entry.ciphertext_sha256 = Some(custody.outer.ciphertext_sha256.clone());
                        entry.how = how.map(str::to_owned);
                        entries.push(entry);
                    }
                }
                prefix.append(&mut manifest.records);
                manifest.records = prefix;
                Ok(())
            })
            .unwrap();
        ids
    }

    #[test]
    fn actual_pending_scan_charges_the_settled_prefix_and_resumes_beyond_raw_256() {
        use crate::document_collection::{CycleControl, ScanCursor};
        use std::{
            sync::{atomic::AtomicBool, Arc},
            time::Instant,
        };

        let temp = tempfile::tempdir().unwrap();
        let store = VaultStore::new(temp.path().join("vault"));
        store.create(PASSWORD, "FAKE Approval Patient", 1).unwrap();
        let (link, last, _) = add_signed_pending_delivery(&store);
        add_settled_scan_prefix(&store, &link, last);
        // Reopen through the real reader after both validated manifest writes.
        let store = restart(store);
        let ticket = store.portal_link_ticket();
        let expected = {
            let guard = store.session();
            guard
                .as_ref()
                .unwrap()
                .manifest
                .records
                .iter()
                .find(|record| record.id == last)
                .unwrap()
                .delivery
                .as_ref()
                .unwrap()
                .outer
                .delivery_id
                .clone()
        };
        let mut cursor = ScanCursor::default();
        let first = CycleControl::new(Instant::now(), Arc::new(AtomicBool::new(false)))
            .with_session(store.portal_session.clone(), ticket);
        let pending = store
            .pending_receipts_controlled(&link, ticket, &first, &mut cursor)
            .unwrap();
        assert!(pending.ready.is_empty());
        assert_eq!(pending.damaged, 0);
        assert_eq!(first.test_counts(), (256, 0, 0));

        let second = CycleControl::new(Instant::now(), Arc::new(AtomicBool::new(false)))
            .with_session(store.portal_session.clone(), ticket);
        let pending = store
            .pending_receipts_controlled(&link, ticket, &second, &mut cursor)
            .unwrap();
        assert_eq!(pending.damaged, 0);
        assert_eq!(pending.ready.len(), 1);
        assert_eq!(pending.ready[0].outer.delivery_id, expected);
        let (raw, candidates, physical) = second.test_counts();
        assert_eq!((raw, candidates), (2, 1));
        assert!(physical > 0 && physical <= 40 * 1024 * 1024);
        assert!(pending.ready[0].receipt_outcome.is_none());
        let guard = store.session();
        let records = &guard.as_ref().unwrap().manifest.records;
        assert_eq!(records.len(), 258);
        assert_eq!(
            records
                .iter()
                .filter(|record| record.delivery.as_ref().unwrap().receipt_outcome.is_none())
                .count(),
            1
        );
    }

    fn empty_page() -> crate::portal_client::ApiResponse {
        crate::portal_client::ApiResponse {
            status: 200,
            body: Zeroizing::new(
                br#"{"deliveries":[],"next_cursor":null,"through":"0","anchor_recorded":true}"#
                    .to_vec(),
            ),
            date: None,
            retry_after: None,
        }
    }
    fn picked_up() -> crate::portal_client::ApiResponse {
        crate::portal_client::ApiResponse {
            status: 200,
            body: Zeroizing::new(br#"{"status":"picked_up"}"#.to_vec()),
            date: None,
            retry_after: None,
        }
    }
    fn refusal(code: &str) -> crate::portal_client::ApiResponse {
        crate::portal_client::ApiResponse {
            status: 403,
            body: Zeroizing::new(serde_json::to_vec(&serde_json::json!({ "code": code })).unwrap()),
            date: None,
            retry_after: None,
        }
    }
    fn reply(status: u16, body: &[u8]) -> crate::portal_client::ApiResponse {
        crate::portal_client::ApiResponse {
            status,
            body: Zeroizing::new(body.to_vec()),
            date: None,
            retry_after: None,
        }
    }
    fn issues(result: &crate::portal_pickup::CheckResult) -> Vec<(Uuid, &str)> {
        result
            .issues
            .iter()
            .map(|issue| (issue.link_id, issue.code.as_str()))
            .collect()
    }
    /// The document check says a device the portal removed as it is (#128),
    /// as the status check does (#131): checking again cannot help it.
    #[test]
    fn should_say_an_approved_device_whose_document_list_says_it_was_removed() {
        let (_temp, store, link, _) = setup(true);
        let result = crate::portal_pickup::check_using(
            &store,
            store.portal_link_ticket(),
            &Script::new(vec![Reply::Accepted], vec![]),
            |_, method, path, _, _, _, _| {
                assert_eq!(method, "GET");
                assert!(path.starts_with("/api/mycarlos/deliveries?"));
                Ok(refusal("device_removed"))
            },
        )
        .unwrap();
        assert!(saved(&store).summary().clinic_approved);
        assert_eq!(issues(&result), vec![(link.id, "portal_device_removed")]);
    }
    #[test]
    fn should_say_a_waiting_device_whose_status_read_says_it_was_removed() {
        let (_temp, store, link, _) = setup(true);
        let result = crate::portal_pickup::check_using(
            &store,
            store.portal_link_ticket(),
            &Script::new(vec![Reply::DeviceRemoved], vec![]),
            |_, _, _, _, _, _, _| Ok(empty_page()),
        )
        .unwrap();
        assert!(!saved(&store).summary().clinic_approved);
        assert_eq!(issues(&result), vec![(link.id, "portal_device_removed")]);
    }
    #[test]
    fn should_say_a_removed_device_whose_saved_receipt_is_refused_and_keep_the_receipt() {
        let (_temp, store, _, _) = setup(false);
        let (healthy, _, _) = add_signed_pending_delivery(&store);
        let result = crate::portal_pickup::check_using(
            &store,
            store.portal_link_ticket(),
            &Script::new(vec![], vec![]),
            |_, _, path, _, _, _, _| {
                Ok(if path.ends_with("/receipt") {
                    refusal("device_removed")
                } else {
                    empty_page()
                })
            },
        )
        .unwrap();
        assert_eq!(issues(&result), vec![(healthy.id, "portal_device_removed")]);
        assert_eq!(result.receipts_pending, 1);
    }
    #[test]
    fn should_keep_other_refusals_of_the_document_list_a_connection_failure() {
        let (_temp, store, link, _) = setup(false);
        let result = crate::portal_pickup::check_using(
            &store,
            store.portal_link_ticket(),
            &Script::new(vec![], vec![]),
            |_, _, _, _, _, _, _| Ok(refusal("forbidden")),
        )
        .unwrap();
        assert_eq!(issues(&result), vec![(link.id, "portal_link_incomplete")]);
    }
    fn listing(outers: &[wire::Outer]) -> crate::portal_client::ApiResponse {
        reply(
            200,
            &serde_json::to_vec(&serde_json::json!({
                "deliveries": outers,
                "next_cursor": null,
                "through": outers.len().to_string(),
                "anchor_recorded": true,
            }))
            .unwrap(),
        )
    }
    /// A filed delivery for `other`, a second clinic in this vault, made from
    /// the checked-in package with that clinic's ids. Its manifest signature
    /// is not the clinic's: tests use only its saved custody and receipt,
    /// never a pickup.
    pub(super) fn add_unsent_delivery_for(store: &VaultStore, other: &StoredLink) -> Uuid {
        let (fixture, mut outer, sealed, now) = fixture_package();
        let (mut opened, checked) = opened_fixture(&fixture, &outer, &sealed, now);
        let clinic = other.clinic.as_ref().unwrap();
        outer.delivery_id = Uuid::new_v4().to_string();
        outer.recipient_id = clinic.recipient_id.clone();
        outer.device_key_id = other.keys.device_key_id();
        let manifest = &mut opened.manifest;
        manifest.delivery_id = outer.delivery_id.clone();
        manifest.recipient_id = outer.recipient_id.clone();
        manifest.device_key_id = outer.device_key_id.clone();
        manifest.clinic_id = clinic.clinic_id.clone();
        let (_, signature) = opened.manifest_compact.split_once('.').unwrap();
        opened.manifest_compact = format!(
            "{}.{signature}",
            base64::engine::general_purpose::URL_SAFE_NO_PAD
                .encode(serde_json::to_vec(&opened.manifest).unwrap())
        );
        let (id, added) = store
            .commit_delivery(
                &outer,
                opened,
                other,
                &checked,
                now * 1000,
                store.portal_link_ticket(),
            )
            .unwrap();
        assert!(added);
        id
    }
    /// The path, bytes and permissions of a record's saved document.
    fn object_file(store: &VaultStore, record: Uuid) -> (PathBuf, Vec<u8>, fs::Permissions) {
        let name = store
            .session()
            .as_ref()
            .unwrap()
            .manifest
            .records
            .iter()
            .find(|r| r.id == record)
            .unwrap()
            .object_name
            .clone();
        let path = store.root.join("objects").join(name);
        let bytes = fs::read(&path).unwrap();
        let permissions = fs::metadata(&path).unwrap().permissions();
        (path, bytes, permissions)
    }
    /// Writes a saved document's file as `bytes`, with `permissions`.
    // Tests remove files on purpose, to simulate damage and loss (#71).
    #[allow(clippy::disallowed_methods)]
    fn replace_object(path: &Path, bytes: &[u8], permissions: fs::Permissions) {
        let _ = fs::remove_file(path);
        fs::write(path, bytes).unwrap();
        fs::set_permissions(path, permissions).unwrap();
    }
    /// Changes one byte of a record's saved document. The vault still shows
    /// the record and takes changes.
    fn alter(store: &VaultStore, record: Uuid) {
        let (path, mut bytes, permissions) = object_file(store, record);
        *bytes.last_mut().unwrap() ^= 1;
        replace_object(&path, &bytes, permissions);
    }
    /// Deletes a record's saved document and removes the record as damaged,
    /// as the patient must before a vault missing a document it shows takes
    /// changes again.
    // Tests remove files on purpose, to simulate damage and loss (#71).
    #[allow(clippy::disallowed_methods)]
    fn remove_as_damaged(store: &VaultStore, record: Uuid) {
        let (path, _, _) = object_file(store, record);
        fs::remove_file(&path).unwrap();
        store
            .mutate_recorded(|m, _| {
                m.records
                    .iter_mut()
                    .find(|r| r.id == record)
                    .unwrap()
                    .hidden = Some(Hidden {
                    at_ms: crate::now_ms(),
                    reason: HiddenReason::Damaged,
                });
                Ok(())
            })
            .unwrap();
    }
    /// One mailbox check where every listing is empty and every receipt is
    /// answered picked_up: the result, the links listed in order, and each
    /// receipt sent with its link.
    fn check_recording(
        store: &VaultStore,
    ) -> (
        crate::portal_pickup::CheckResult,
        Vec<Uuid>,
        Vec<(Uuid, serde_json::Value)>,
    ) {
        let listed = Mutex::new(Vec::new());
        let posted = Mutex::new(Vec::new());
        let result = crate::portal_pickup::check_using(
            store,
            store.portal_link_ticket(),
            &Script::new(vec![], vec![]),
            |link, method, path, body, _, _, _| {
                if path.ends_with("/receipt") {
                    assert_eq!(method, "POST");
                    let sent: serde_json::Value = serde_json::from_slice(&body).unwrap();
                    posted
                        .lock()
                        .unwrap()
                        .push((link.id, sent["receipt"].clone()));
                    Ok(picked_up())
                } else {
                    assert!(path.starts_with("/api/mycarlos/deliveries?"));
                    listed.lock().unwrap().push(link.id);
                    Ok(empty_page())
                }
            },
        )
        .unwrap();
        (
            result,
            listed.into_inner().unwrap(),
            posted.into_inner().unwrap(),
        )
    }
    fn receipt_outcome(store: &VaultStore, record: Uuid) -> Option<wire::ReceiptOutcome> {
        store
            .session()
            .as_ref()
            .unwrap()
            .manifest
            .records
            .iter()
            .find(|r| r.id == record)
            .unwrap()
            .delivery
            .as_ref()
            .unwrap()
            .receipt_outcome
    }
    #[test]
    fn should_hold_a_damaged_records_receipt_and_still_check_and_send_the_other_clinics() {
        // The clinic with the damaged record is checked first.
        let (_temp, store, damaged_link, _) = setup(false);
        let (healthy, healthy_id, receipt) = add_signed_pending_delivery(&store);
        let damaged_id = add_unsent_delivery_for(&store, &damaged_link);
        alter(&store, damaged_id);
        for round in 0..2 {
            let (result, listed, posted) = check_recording(&store);
            assert_eq!(listed, vec![damaged_link.id, healthy.id]);
            // The healthy clinic's receipt is sent once; the damaged record's
            // receipt is never sent.
            let expected = if round == 0 {
                vec![(healthy.id, serde_json::Value::from(receipt.clone()))]
            } else {
                vec![]
            };
            assert_eq!(posted, expected);
            assert_eq!(result.issues.len(), 1);
            assert_eq!(result.issues[0].link_id, damaged_link.id);
            assert_eq!(result.issues[0].code, crate::portal_pickup::DAMAGED_CODE);
            assert_eq!(result.receipts_pending, 0);
        }
        assert!(receipt_outcome(&store, healthy_id) == Some(wire::ReceiptOutcome::PickedUp));
        assert!(receipt_outcome(&store, damaged_id).is_none());
    }
    #[test]
    fn should_stop_reporting_a_record_removed_as_damaged_and_send_its_receipt_if_its_file_returns()
    {
        let (_temp, store, damaged_link, _) = setup(false);
        let (healthy, _, _) = add_signed_pending_delivery(&store);
        let damaged_id = add_unsent_delivery_for(&store, &damaged_link);
        let damaged_receipt = store
            .pending_receipts(&damaged_link, store.portal_link_ticket())
            .unwrap()[0]
            .receipt
            .clone();
        let (path, intact, permissions) = object_file(&store, damaged_id);
        // Damaged while the vault still shows it: reported.
        alter(&store, damaged_id);
        let (result, _, posted) = check_recording(&store);
        assert_eq!(
            posted.iter().map(|(id, _)| *id).collect::<Vec<_>>(),
            vec![healthy.id]
        );
        assert_eq!(result.issues.len(), 1);
        assert_eq!(result.issues[0].link_id, damaged_link.id);
        assert_eq!(result.issues[0].code, crate::portal_pickup::DAMAGED_CODE);
        // Removed by the patient as damaged: still held, no longer reported,
        // and both clinics are still checked.
        remove_as_damaged(&store, damaged_id);
        for _ in 0..2 {
            let (result, listed, posted) = check_recording(&store);
            assert_eq!(listed, vec![damaged_link.id, healthy.id]);
            assert!(posted.is_empty());
            assert!(result.issues.is_empty());
            assert_eq!(result.receipts_pending, 0);
        }
        assert!(receipt_outcome(&store, damaged_id).is_none());
        // Its file comes back intact: the vault holds the document again, so
        // its kept receipt is sent, byte for byte.
        replace_object(&path, &intact, permissions);
        let (result, _, posted) = check_recording(&store);
        assert_eq!(
            posted,
            vec![(damaged_link.id, serde_json::Value::from(damaged_receipt))]
        );
        assert!(result.issues.is_empty());
        assert!(receipt_outcome(&store, damaged_id) == Some(wire::ReceiptOutcome::PickedUp));
    }
    #[test]
    fn should_report_a_failed_download_and_still_fetch_the_clinics_next_delivery() {
        use portal_link::LinkError;
        type Failure = fn() -> Result<crate::portal_client::ApiResponse, LinkError>;
        let failures: [Failure; 4] = [
            || Err(LinkError::Network),
            || Err(LinkError::InvalidResponse),
            || Ok(reply(500, b"{}")),
            || Ok(reply(404, br#"{"code":"not_ready"}"#)),
        ];
        for failure in failures {
            let (_temp, store, _, _) = setup(false);
            let (link, second, sealed, _) = fixture_package();
            add_link(&store, &link);
            let mut first = second.clone();
            first.delivery_id = Uuid::new_v4().to_string();
            let fetched = Mutex::new(Vec::new());
            let result = crate::portal_pickup::check_using(
                &store,
                store.portal_link_ticket(),
                &Script::new(vec![], vec![]),
                |l, method, path, _, _, _, _| {
                    if l.id != link.id {
                        return Ok(empty_page());
                    }
                    assert_eq!(method, "GET", "nothing is filed, so no receipt is sent");
                    fetched.lock().unwrap().push(path.to_owned());
                    if path.starts_with("/api/mycarlos/deliveries?") {
                        Ok(listing(&[first.clone(), second.clone()]))
                    } else if path.ends_with(&first.delivery_id) {
                        failure()
                    } else {
                        Ok(reply(200, &sealed))
                    }
                },
            )
            .unwrap();
            assert_eq!(
                fetched.into_inner().unwrap(),
                vec![
                    "/api/mycarlos/deliveries?limit=50&accept=reading-aid/1".to_owned(),
                    format!("/api/mycarlos/deliveries/{}", first.delivery_id),
                    format!("/api/mycarlos/deliveries/{}", second.delivery_id),
                ]
            );
            // The second delivery was downloaded and checked. Unit tests have
            // no PDF helper and the checked-in package is past its pickup
            // window, so it is refused here instead of filed.
            assert_eq!((result.added, result.refused), (0, 1));
            assert_eq!(result.issues.len(), 1);
            assert_eq!(result.issues[0].link_id, link.id);
            assert_eq!(result.issues[0].code, "portal_link_incomplete");
        }
    }
    /// What a portal from before reading aids (1705edb) answers a query key it does not know.
    fn older_portal_refusal() -> crate::portal_client::ApiResponse {
        reply(400, br#"{"code":"invalid_cursor"}"#)
    }
    fn page(
        outers: &[wire::Outer],
        next: Option<&str>,
        through: &str,
    ) -> crate::portal_client::ApiResponse {
        reply(
            200,
            &serde_json::to_vec(&serde_json::json!({
                "deliveries": outers,
                "next_cursor": next,
                "through": through,
                "anchor_recorded": true,
            }))
            .unwrap(),
        )
    }
    #[test]
    fn a_portal_from_before_reading_aids_is_listed_again_without_the_kinds_for_the_whole_check() {
        let (_temp, store, _, _) = setup(false);
        let (link, second, sealed, _) = fixture_package();
        add_link(&store, &link);
        let mut first = second.clone();
        first.delivery_id = Uuid::new_v4().to_string();
        let fetched = Mutex::new(Vec::new());
        let result = crate::portal_pickup::check_using(
            &store,
            store.portal_link_ticket(),
            &Script::new(vec![], vec![]),
            |l, method, path, _, _, _, _| {
                if l.id != link.id {
                    return Ok(empty_page());
                }
                assert_eq!(method, "GET", "nothing is filed, so no receipt is sent");
                fetched.lock().unwrap().push(path.to_owned());
                if path.contains("accept=") {
                    Ok(older_portal_refusal())
                } else if path == "/api/mycarlos/deliveries?limit=50" {
                    Ok(page(std::slice::from_ref(&first), Some("1"), "2"))
                } else if path.starts_with("/api/mycarlos/deliveries?") {
                    Ok(page(std::slice::from_ref(&second), None, "2"))
                } else {
                    Ok(reply(200, &sealed))
                }
            },
        )
        .unwrap();
        // Asked once with the kinds, then without them, and the next page without them too.
        assert_eq!(
            fetched.into_inner().unwrap(),
            vec![
                "/api/mycarlos/deliveries?limit=50&accept=reading-aid/1".to_owned(),
                "/api/mycarlos/deliveries?limit=50".to_owned(),
                format!("/api/mycarlos/deliveries/{}", first.delivery_id),
                "/api/mycarlos/deliveries?after=1&through=2&limit=50".to_owned(),
                format!("/api/mycarlos/deliveries/{}", second.delivery_id),
            ]
        );
        // Both deliveries were downloaded and checked; the checked-in package is past its
        // pickup window, so both are refused instead of filed. The listing itself is no issue.
        assert_eq!((result.added, result.refused), (0, 2));
        assert!(
            result.issues.is_empty(),
            "{:?}",
            result.issues.iter().map(|i| &i.code).collect::<Vec<_>>()
        );
    }
    #[test]
    fn a_listing_refused_without_the_kinds_too_is_an_incomplete_check_as_before() {
        let (_temp, store, _, _) = setup(false);
        let (link, _, _, _) = fixture_package();
        add_link(&store, &link);
        let fetched = Mutex::new(Vec::new());
        let result = crate::portal_pickup::check_using(
            &store,
            store.portal_link_ticket(),
            &Script::new(vec![], vec![]),
            |l, _, path, _, _, _, _| {
                if l.id != link.id {
                    return Ok(empty_page());
                }
                fetched.lock().unwrap().push(path.to_owned());
                Ok(older_portal_refusal())
            },
        )
        .unwrap();
        assert_eq!(
            fetched.into_inner().unwrap(),
            vec![
                "/api/mycarlos/deliveries?limit=50&accept=reading-aid/1".to_owned(),
                "/api/mycarlos/deliveries?limit=50".to_owned(),
            ]
        );
        assert_eq!((result.added, result.refused), (0, 0));
        assert_eq!(result.issues.len(), 1);
        assert_eq!(result.issues[0].link_id, link.id);
        assert_eq!(result.issues[0].code, "portal_link_incomplete");
    }
    #[test]
    fn any_other_listing_refusal_is_not_asked_again_without_the_kinds() {
        for refusal in [
            reply(400, br#"{"code":"invalid_anchor"}"#),
            reply(400, b"not json"),
            reply(500, br#"{"code":"invalid_cursor"}"#),
            reply(403, br#"{"code":"invalid_cursor"}"#),
        ] {
            let (_temp, store, _, _) = setup(false);
            let (link, _, _, _) = fixture_package();
            add_link(&store, &link);
            let fetched = Mutex::new(Vec::new());
            let result = crate::portal_pickup::check_using(
                &store,
                store.portal_link_ticket(),
                &Script::new(vec![], vec![]),
                |l, _, path, _, _, _, _| {
                    if l.id != link.id {
                        return Ok(empty_page());
                    }
                    fetched.lock().unwrap().push(path.to_owned());
                    Ok(reply(refusal.status, &refusal.body))
                },
            )
            .unwrap();
            assert_eq!(
                fetched.into_inner().unwrap(),
                vec!["/api/mycarlos/deliveries?limit=50&accept=reading-aid/1".to_owned()],
                "status {}",
                refusal.status
            );
            assert_eq!(result.issues.len(), 1, "status {}", refusal.status);
            assert_eq!(result.issues[0].link_id, link.id);
        }
    }
    /// A package download that says the portal removed this device ends that
    /// clinic's check there (#128): nothing more can be fetched with it, so
    /// its later deliveries are not asked for, and it is said as removed, not
    /// as a connection failure.
    #[test]
    fn should_end_a_clinics_check_when_a_package_download_says_the_device_was_removed() {
        let (_temp, store, _, _) = setup(false);
        let (link, second, _sealed, _) = fixture_package();
        add_link(&store, &link);
        let mut first = second.clone();
        first.delivery_id = Uuid::new_v4().to_string();
        let fetched = Mutex::new(Vec::new());
        let result = crate::portal_pickup::check_using(
            &store,
            store.portal_link_ticket(),
            &Script::new(vec![], vec![]),
            |l, method, path, _, _, _, _| {
                if l.id != link.id {
                    return Ok(empty_page());
                }
                assert_eq!(method, "GET", "nothing is filed, so no receipt is sent");
                fetched.lock().unwrap().push(path.to_owned());
                if path.starts_with("/api/mycarlos/deliveries?") {
                    Ok(listing(&[first.clone(), second.clone()]))
                } else {
                    Ok(refusal("device_removed"))
                }
            },
        )
        .unwrap();
        assert_eq!(
            fetched.into_inner().unwrap(),
            vec![
                "/api/mycarlos/deliveries?limit=50&accept=reading-aid/1".to_owned(),
                format!("/api/mycarlos/deliveries/{}", first.delivery_id),
            ]
        );
        assert_eq!((result.added, result.refused), (0, 0));
        assert_eq!(issues(&result), vec![(link.id, "portal_device_removed")]);
    }
    #[test]
    fn a_check_asks_for_reading_aids_and_downloads_them_after_the_originals() {
        let (_temp, store, link, _) = vault_with_pair_original();
        let (aid_outer, aid_sealed) = aid_vector("a reading aid for a filed original");
        let pair = pair_fixture();
        let mut other: wire::Outer =
            serde_json::from_value(pair["original_package"]["outer"].clone()).unwrap();
        other.delivery_id = Uuid::new_v4().to_string();
        let fetched = Mutex::new(Vec::new());
        let result = crate::portal_pickup::check_using(
            &store,
            store.portal_link_ticket(),
            &Script::new(vec![], vec![]),
            |l, method, path, _, _, _, _| {
                if l.id != link.id {
                    return Ok(empty_page());
                }
                if method == "GET" {
                    fetched.lock().unwrap().push(path.to_owned());
                }
                if path.starts_with("/api/mycarlos/deliveries?") {
                    // The aid is listed first, the other delivery second.
                    Ok(listing(&[aid_outer.clone(), other.clone()]))
                } else if path.ends_with(&aid_outer.delivery_id) {
                    Ok(reply(200, &aid_sealed))
                } else {
                    Ok(reply(200, b"not a delivery"))
                }
            },
        )
        .unwrap();
        assert_eq!(
            fetched.into_inner().unwrap(),
            vec![
                "/api/mycarlos/deliveries?limit=50&accept=reading-aid/1".to_owned(),
                format!("/api/mycarlos/deliveries/{}", other.delivery_id),
                format!("/api/mycarlos/deliveries/{}", aid_outer.delivery_id),
            ]
        );
        // The other delivery is not a delivery; the checked-in aid is past its lifetime at the
        // real clock. Both are refused and neither stops the check.
        assert_eq!(result.refused, 2);
    }
    #[test]
    fn should_stop_a_clinic_after_three_downloads_in_a_row_get_no_reply() {
        // None is no reply at all; Some is an HTTP status, which resets the count.
        for (replies, fetched) in [
            (vec![None, None, None, None], 3),
            (vec![None, None, Some(500), None, None, None, None], 6),
        ] {
            let (_temp, store, _, _) = setup(false);
            let (link, outer, _, _) = fixture_package();
            add_link(&store, &link);
            let listed = replies
                .iter()
                .map(|_| {
                    let mut outer = outer.clone();
                    outer.delivery_id = Uuid::new_v4().to_string();
                    outer
                })
                .collect::<Vec<_>>();
            let downloads = Mutex::new(0);
            let result = crate::portal_pickup::check_using(
                &store,
                store.portal_link_ticket(),
                &Script::new(vec![], vec![]),
                |l, _, path, _, _, _, _| {
                    if l.id != link.id {
                        return Ok(empty_page());
                    }
                    if path.starts_with("/api/mycarlos/deliveries?") {
                        return Ok(listing(&listed));
                    }
                    let mut downloads = downloads.lock().unwrap();
                    let index = listed
                        .iter()
                        .position(|o| path.ends_with(&o.delivery_id))
                        .unwrap();
                    assert_eq!(index, *downloads, "listed order");
                    *downloads += 1;
                    match replies[index] {
                        None => Err(portal_link::LinkError::Network),
                        Some(status) => Ok(reply(status, b"{}")),
                    }
                },
            )
            .unwrap();
            assert_eq!(downloads.into_inner().unwrap(), fetched);
            assert_eq!(result.issues.len(), 1);
            assert_eq!(result.issues[0].link_id, link.id);
            assert_eq!(result.issues[0].code, "portal_link_incomplete");
        }
    }
    #[test]
    fn should_continue_a_second_links_real_saved_receipt_when_first_link_is_terminal() {
        let (_temp, store, first, _) = setup(true);
        let (healthy, id, receipt) = add_signed_pending_delivery(&store);
        let approvals = Script::new(
            vec![Reply::Terminal(State::Expired, Reason::ChallengeExpired)],
            vec![],
        );
        let calls = Mutex::new(Vec::new());
        let result = crate::portal_pickup::check_using(
            &store,
            store.portal_link_ticket(),
            &approvals,
            |link, method, path, body, _, _, _| {
                assert_eq!(
                    link.id, healthy.id,
                    "terminal first link must not block or list the healthy one"
                );
                calls.lock().unwrap().push(method.to_owned());
                if path.ends_with("/receipt") {
                    assert_eq!(method, "POST");
                    assert_eq!(
                        serde_json::from_slice::<serde_json::Value>(&body).unwrap()["receipt"],
                        receipt
                    );
                    Ok(picked_up())
                } else {
                    Ok(empty_page())
                }
            },
        )
        .unwrap();
        assert_eq!(result.issues.len(), 1);
        assert_eq!(result.issues[0].link_id, first.id);
        assert_eq!(result.issues[0].code, "approval_expired");
        assert_eq!(result.receipts_pending, 0);
        assert!(calls.lock().unwrap().iter().any(|m| m == "POST"));
        let store = restart(store);
        let links = store.delivery_links(store.portal_link_ticket()).unwrap();
        let healthy = links.iter().find(|l| l.id == healthy.id).unwrap();
        assert!(store
            .pending_receipts(healthy, store.portal_link_ticket())
            .unwrap()
            .is_empty());
        let guard = store.session();
        let open = guard.as_ref().unwrap();
        assert!(
            open.manifest
                .records
                .iter()
                .find(|r| r.id == id)
                .unwrap()
                .delivery
                .as_ref()
                .unwrap()
                .receipt_outcome
                == Some(wire::ReceiptOutcome::PickedUp)
        );
        assert_eq!(
            links
                .iter()
                .find(|l| l.id == first.id)
                .unwrap()
                .summary()
                .approval_status,
            Some(State::Expired)
        );
    }
    #[test]
    fn should_return_real_pending_count_on_lost_reply_and_retry_identical_receipt_after_restart() {
        let (_temp, store, _, _) = setup(false);
        let (healthy, _, receipt) = add_signed_pending_delivery(&store);
        let bodies = Mutex::new(Vec::new());
        let approvals = Script::new(vec![], vec![]);
        let result = crate::portal_pickup::check_using(
            &store,
            store.portal_link_ticket(),
            &approvals,
            |link, _, path, body, _, _, _| {
                if path.ends_with("/receipt") {
                    assert_eq!(link.id, healthy.id);
                    bodies.lock().unwrap().push(body);
                    Err(portal_link::LinkError::Network)
                } else {
                    Ok(empty_page())
                }
            },
        )
        .unwrap();
        assert_eq!(result.receipts_pending, 1);
        assert_eq!(result.issues.len(), 1);
        assert_eq!(result.issues[0].link_id, healthy.id);
        let store = restart(store);
        let result = crate::portal_pickup::check_using(
            &store,
            store.portal_link_ticket(),
            &approvals,
            |_, _, path, body, _, _, _| {
                if path.ends_with("/receipt") {
                    bodies.lock().unwrap().push(body);
                    Ok(picked_up())
                } else {
                    Ok(empty_page())
                }
            },
        )
        .unwrap();
        assert_eq!(result.receipts_pending, 0);
        assert!(result.issues.is_empty());
        let bodies = bodies.lock().unwrap();
        assert_eq!(bodies.len(), 2);
        assert_eq!(bodies[0], bodies[1]);
        assert_eq!(
            serde_json::from_slice::<serde_json::Value>(&bodies[1]).unwrap()["receipt"],
            receipt
        );
    }
    #[test]
    fn should_stop_all_link_processing_on_global_lock_cancellation() {
        let (_temp, store, _, _) = setup(true);
        let (healthy, _, _) = add_signed_pending_delivery(&store);
        let mut http = Script::new(vec![Reply::Accepted], vec![]);
        http.lock_on_get = Some(&store);
        assert!(matches!(
            crate::portal_pickup::check_using(
                &store,
                store.portal_link_ticket(),
                &http,
                |_, _, _, _, _, _, _| panic!("no later-link HTTP after lock")
            ),
            Err(VaultError::Cancelled)
        ));
        drop(http);
        store.unlock(PASSWORD).unwrap();
        assert_eq!(
            store
                .pending_receipts(&healthy, store.portal_link_ticket())
                .unwrap()
                .len(),
            1
        );
    }
    fn with_archives(store: &VaultStore, count: usize) -> StoredLink {
        let mut link = saved(store);
        for _ in 0..count {
            link.approval_history.push(
                portal_approval::create(
                    &link,
                    crate::now_ms() / 1000,
                    portal_approval::CONTRACT_V1,
                )
                .unwrap(),
            );
        }
        store
            .mutate_recorded(|m, _| {
                m.portal_links[0] = link.clone();
                Ok(())
            })
            .unwrap();
        link
    }
    #[test]
    fn should_commit_current_acceptance_before_a_broken_archive_can_be_fetched() {
        let (_temp, store, _, _) = setup(true);
        let link = with_archives(&store, 1);
        let http = Script::new(vec![Reply::Accepted, Reply::Network], vec![]);
        let current = store
            .refresh_staff_approval_using(&link, store.portal_link_ticket(), &http)
            .unwrap();
        assert!(current.summary().clinic_approved);
        assert_eq!(http.calls.lock().unwrap().len(), 1);
        let store = restart(store);
        assert!(saved(&store).summary().clinic_approved);
        assert!(crate::vault::history_events_for_test(&store)
            .iter()
            .any(|e| e.event == HistoryEvent::DeviceApprovalVerified));
    }
    #[test]
    fn should_commit_terminal_current_state_before_an_archive_network_error() {
        let (_temp, store, _, _) = setup(true);
        let link = with_archives(&store, 1);
        let http = Script::new(
            vec![
                Reply::Terminal(State::Cancelled, Reason::ChallengeCancelled),
                Reply::Network,
            ],
            vec![],
        );
        assert!(matches!(
            store.refresh_staff_approval_using(&link, store.portal_link_ticket(), &http),
            Err(VaultError::ApprovalTerminal(
                State::Cancelled,
                Some(Reason::ChallengeCancelled)
            ))
        ));
        let store = restart(store);
        let current = saved(&store);
        assert_eq!(current.approval.as_ref().unwrap().state(), State::Cancelled);
        assert_eq!(
            current.approval_history[0].intent,
            link.approval_history[0].intent
        );
        assert!(crate::vault::history_events_for_test(&store)
            .iter()
            .any(|e| e.event == HistoryEvent::DeviceApprovalStatusChanged));
    }
    #[test]
    fn should_keep_earlier_archive_terminal_update_and_allow_mailbox_when_a_later_archive_fails() {
        let (_temp, store, _, _) = setup(true);
        let link = with_archives(&store, 2);
        let http = Script::new(
            vec![
                Reply::Pending,
                Reply::Terminal(State::Refused, Reason::StaffRequired),
                Reply::Network,
            ],
            vec![],
        );
        let calls = Mutex::new(0);
        let result = crate::portal_pickup::check_using(
            &store,
            store.portal_link_ticket(),
            &http,
            |_, _, _, _, _, _, _| {
                *calls.lock().unwrap() += 1;
                Ok(empty_page())
            },
        )
        .unwrap();
        assert_eq!(*calls.lock().unwrap(), 1);
        assert_eq!(result.issues.len(), 1);
        assert!(!saved(&store).summary().clinic_approved);
        let store = restart(store);
        let current = saved(&store);
        assert_eq!(current.approval_history[0].state(), State::Refused);
        assert_eq!(
            current.approval_history[0].reason,
            Some(Reason::StaffRequired)
        );
        assert_eq!(
            current.approval_history[1].intent,
            link.approval_history[1].intent
        );
    }
    #[test]
    fn should_preserve_exact_pending_and_accepted_format6_approval_evidence_during_upgrade() {
        for accepted in [false, true] {
            let (_temp, store, link, attempt) = setup(true);
            let evidence = if accepted {
                Script::response(Reply::Accepted, &link, &attempt)
                    .unwrap()
                    .unwrap()
            } else {
                attempt
            };
            let (master, mut old) = {
                let guard = store.session();
                let open = guard.as_ref().unwrap();
                (Zeroizing::new(*open.master_key), open.manifest.clone())
            };
            old.format_version = 6;
            let mut legacy = evidence.clone();
            legacy.status = None;
            legacy.reason = None;
            old.portal_links[0].approval = Some(legacy.clone());
            assert!(serde_json::to_value(&legacy)
                .unwrap()
                .get("status")
                .is_none());
            assert!(serde_json::to_value(&legacy)
                .unwrap()
                .get("reason")
                .is_none());
            store.lock();
            for _ in 0..2 {
                old.generation += 1;
                write_manifest_at(&store.root, &master, &old).unwrap();
            }
            let root = store.root.clone();
            drop(store);
            let store = VaultStore::new(root);
            store.unlock(PASSWORD).unwrap();
            let current = saved(&store);
            assert_eq!(current.approval.as_ref().unwrap().intent, legacy.intent);
            assert_eq!(
                current.approval.as_ref().unwrap().challenge,
                legacy.challenge
            );
            assert_eq!(
                current.approval.as_ref().unwrap().acceptance,
                legacy.acceptance
            );
            assert_eq!(current.summary().clinic_approved, accepted);
            assert_eq!(
                store.session().as_ref().unwrap().manifest.format_version,
                VAULT_FORMAT
            );
        }
    }
    #[test]
    fn should_hide_restart_and_keep_clinic_guidance_when_all_request_slots_are_retained() {
        let (_temp, store, _, _) = setup(true);
        let link = with_archives(&store, portal_approval::MAX_APPROVAL_REQUESTS - 1);
        assert!(!link.summary().approval_can_restart);
        assert!(link.summary().approval_request_limit_reached);
        let store = restart(store);
        assert_eq!(
            saved(&store).approval_history.len(),
            portal_approval::MAX_APPROVAL_REQUESTS - 1
        );
    }

    /// A delivery listed for `base`'s link that fails its checks for good:
    /// FAKE bytes of the listed size and hash that do not decrypt (#143).
    fn undecryptable(base: &wire::Outer, fill: u8) -> (wire::Outer, Vec<u8>) {
        let bytes = vec![fill; 200];
        let now = crate::now_ms() / 1000;
        let mut outer = base.clone();
        outer.delivery_id = Uuid::new_v4().to_string();
        outer.size = bytes.len() as u64;
        outer.ciphertext_sha256 = wire::sha256(&bytes);
        outer.created_at = now - 60;
        outer.expires_at = now + 86_400;
        outer.validate().unwrap();
        (outer, bytes)
    }
    /// One check of every link, listing `deliveries` for `link` and serving
    /// each one's bytes; returns the result and the deliveries downloaded.
    fn check_listing(
        store: &VaultStore,
        link: &StoredLink,
        deliveries: &[(wire::Outer, Vec<u8>)],
    ) -> (crate::portal_pickup::CheckResult, Vec<String>) {
        let fetched = Mutex::new(Vec::new());
        let outers = deliveries
            .iter()
            .map(|(o, _)| o.clone())
            .collect::<Vec<_>>();
        let result = crate::portal_pickup::check_using(
            store,
            store.portal_link_ticket(),
            &Script::new(vec![], vec![]),
            |l, method, path, _, _, _, _| {
                if l.id != link.id {
                    return Ok(empty_page());
                }
                assert_eq!(method, "GET", "nothing is filed, so no receipt is sent");
                if path.starts_with("/api/mycarlos/deliveries?") {
                    return Ok(listing(&outers));
                }
                let (outer, bytes) = deliveries
                    .iter()
                    .find(|(o, _)| path.ends_with(&o.delivery_id))
                    .unwrap();
                fetched.lock().unwrap().push(outer.delivery_id.clone());
                Ok(reply(200, bytes))
            },
        )
        .unwrap();
        (result, fetched.into_inner().unwrap())
    }
    fn refused_saved(store: &VaultStore) -> Vec<(Uuid, String, String)> {
        let guard = store.session();
        guard
            .as_ref()
            .unwrap()
            .manifest
            .refused_deliveries
            .iter()
            .map(|r| {
                (
                    r.link_id,
                    r.delivery_id.clone(),
                    r.ciphertext_sha256.clone(),
                )
            })
            .collect()
    }
    fn history_count(store: &VaultStore, event: HistoryEvent) -> usize {
        crate::vault::history_events_for_test(store)
            .iter()
            .filter(|e| e.event == event)
            .count()
    }
    fn shown_refused(store: &VaultStore, link: &StoredLink) -> usize {
        store
            .snapshot()
            .unwrap()
            .portal_links
            .iter()
            .find(|l| l.id == link.id)
            .unwrap()
            .refused_deliveries
    }
    /// #143: a clinic document that fails its checks is refused once. The
    /// next check, and the check after the next unlock (the same pipeline
    /// as Check for new documents), skip it without downloading it, so the
    /// patient is not told again; the clinic's card still counts it.
    #[test]
    fn should_remember_a_refused_delivery_and_not_download_it_again_after_unlock() {
        let (_temp, store, _, _) = setup(false);
        let (link, base, _, _) = fixture_package();
        add_link(&store, &link);
        let refused = undecryptable(&base, 7);
        let (result, fetched) = check_listing(&store, &link, std::slice::from_ref(&refused));
        assert_eq!((result.added, result.refused), (0, 1));
        assert_eq!(fetched, vec![refused.0.delivery_id.clone()]);
        assert_eq!(
            refused_saved(&store),
            vec![(
                link.id,
                refused.0.delivery_id.clone(),
                refused.0.ciphertext_sha256.clone()
            )]
        );
        assert_eq!(history_count(&store, HistoryEvent::DeliveryRefused), 1);
        assert_eq!(shown_refused(&store, &link), 1);
        for unlock in [false, true] {
            if unlock {
                store.lock();
                store.unlock(PASSWORD).unwrap();
            }
            let (result, fetched) = check_listing(&store, &link, std::slice::from_ref(&refused));
            assert_eq!((result.added, result.refused), (0, 0));
            assert!(fetched.is_empty(), "not downloaded again");
            assert!(result.issues.is_empty());
            assert_eq!(shown_refused(&store, &link), 1);
        }
        assert_eq!(history_count(&store, HistoryEvent::DeliveryRefused), 1);
    }
    /// #143: the same delivery re-sent with other contents (another hash) is
    /// downloaded and checked again; a newer refusal replaces the old one.
    #[test]
    fn should_check_again_a_delivery_listed_with_another_hash() {
        let (_temp, store, _, _) = setup(false);
        let (link, base, _, _) = fixture_package();
        add_link(&store, &link);
        let first = undecryptable(&base, 7);
        check_listing(&store, &link, std::slice::from_ref(&first));
        let mut again = undecryptable(&base, 8);
        again.0.delivery_id = first.0.delivery_id.clone();
        let (result, fetched) = check_listing(&store, &link, std::slice::from_ref(&again));
        assert_eq!(result.refused, 1);
        assert_eq!(fetched, vec![first.0.delivery_id.clone()]);
        assert_eq!(
            refused_saved(&store),
            vec![(
                link.id,
                again.0.delivery_id.clone(),
                again.0.ciphertext_sha256.clone()
            )]
        );
    }
    /// #143: bytes that do not match the listing may be a damaged download,
    /// not the clinic's document: refused, not remembered, tried again.
    #[test]
    fn should_not_remember_a_download_that_does_not_match_its_listing() {
        let (_temp, store, _, _) = setup(false);
        let (link, base, _, _) = fixture_package();
        add_link(&store, &link);
        let (outer, mut bytes) = undecryptable(&base, 7);
        bytes[0] ^= 1;
        for _ in 0..2 {
            let (result, fetched) = check_listing(&store, &link, &[(outer.clone(), bytes.clone())]);
            assert_eq!(result.refused, 1);
            assert_eq!(fetched.len(), 1);
        }
        assert!(refused_saved(&store).is_empty());
        assert_eq!(history_count(&store, HistoryEvent::DeliveryRefused), 0);
        assert_eq!(shown_refused(&store, &link), 0);
    }
    /// #143: Try again forgets a clinic's refusals (with a history entry),
    /// so the next check downloads and checks the document again; a refusal
    /// is forgotten too once its delivery has expired.
    #[test]
    fn should_forget_refusals_on_try_again_and_when_their_delivery_expires() {
        let (_temp, store, other, _) = setup(false);
        let (link, base, _, _) = fixture_package();
        add_link(&store, &link);
        let refused = undecryptable(&base, 7);
        check_listing(&store, &link, std::slice::from_ref(&refused));
        assert!(matches!(
            store.forget_refusals(Uuid::new_v4()),
            Err(VaultError::NotFound)
        ));
        // Another clinic's Try again leaves these alone, and writes nothing.
        let history = crate::vault::history_events_for_test(&store).len();
        store.forget_refusals(other.id).unwrap();
        assert_eq!(crate::vault::history_events_for_test(&store).len(), history);
        assert_eq!(refused_saved(&store).len(), 1);
        store.forget_refusals(link.id).unwrap();
        assert!(refused_saved(&store).is_empty());
        assert_eq!(shown_refused(&store, &link), 0);
        assert_eq!(
            history_count(&store, HistoryEvent::DeliveryRefusalsCleared),
            1
        );
        let (result, fetched) = check_listing(&store, &link, std::slice::from_ref(&refused));
        assert_eq!((result.refused, fetched.len()), (1, 1));
        assert_eq!(refused_saved(&store).len(), 1);
        // Expired: no longer counted or skipped, and dropped by the next check.
        store
            .mutate_manifest(|m| {
                m.refused_deliveries[0].expires_at = crate::now_ms() / 1000 - 1;
                Ok(())
            })
            .unwrap();
        assert_eq!(shown_refused(&store, &link), 0);
        check_listing(&store, &link, &[]);
        assert!(refused_saved(&store).is_empty());
    }
    /// #160: removing a link that delivered nothing takes its keys, its remembered refusals and
    /// everything else kept for it in one commit with one history entry, leaves the other links
    /// alone, reopens, and is idempotent.
    #[test]
    fn should_remove_a_link_without_documents_with_what_is_kept_for_it() {
        let (_temp, store, other, _) = setup(false);
        let (link, base, _, _) = fixture_package();
        add_link(&store, &link);
        check_listing(&store, &link, &[undecryptable(&base, 7)]);
        assert_eq!(refused_saved(&store).len(), 1);
        let snapshot_link = |store: &VaultStore, id: Uuid| {
            store
                .snapshot()
                .unwrap()
                .portal_links
                .into_iter()
                .find(|l| l.id == id)
        };
        assert!(!snapshot_link(&store, link.id).unwrap().has_documents);
        store.mark_link_gone(link.id);
        let session = store.portal_link_ticket();
        store.remove_portal_link(link.id, session).unwrap();
        assert!(snapshot_link(&store, link.id).is_none());
        assert!(snapshot_link(&store, other.id).is_some());
        assert!(refused_saved(&store).is_empty());
        assert!(!store.link_gone(link.id));
        assert_eq!(history_count(&store, HistoryEvent::PortalLinkRemoved), 1);
        // Already gone, or never there: not an error, and nothing more is written.
        let history = crate::vault::history_events_for_test(&store).len();
        store.remove_portal_link(link.id, session).unwrap();
        store.remove_portal_link(Uuid::new_v4(), session).unwrap();
        assert_eq!(crate::vault::history_events_for_test(&store).len(), history);
        // The vault reopens with the entry in its history and the other link intact.
        let store = restart(store);
        assert!(snapshot_link(&store, link.id).is_none());
        assert!(snapshot_link(&store, other.id).is_some());
        assert_eq!(history_count(&store, HistoryEvent::PortalLinkRemoved), 1);
    }
    /// #160 stage 3: stopping a clinic that holds documents keeps its link and custody, asks the
    /// portal nothing more, is idempotent, refuses an incomplete attempt, and survives a restart.
    #[test]
    fn should_stop_checking_a_clinic_and_keep_its_documents() {
        let (_temp, store, other, _) = setup(false);
        let (link, _, _) = add_signed_pending_delivery(&store);
        let session = store.portal_link_ticket();
        store.stop_checking_portal_link(link.id, session).unwrap();
        // The link stays, with its keys: a stopped clinic is never asked again.
        assert!(store
            .delivery_links(session)
            .unwrap()
            .iter()
            .any(|l| l.id == link.id && l.stopped_at_ms.is_some()));
        assert!(matches!(
            store.refresh_device_approval(link.id, session),
            Err(VaultError::Invalid)
        ));
        assert!(store
            .delivery_links(session)
            .unwrap()
            .iter()
            .any(|l| l.id == other.id && l.stopped_at_ms.is_none()));
        assert_eq!(history_count(&store, HistoryEvent::PortalLinkStopped), 1);
        let history = crate::vault::history_events_for_test(&store).len();
        store.stop_checking_portal_link(link.id, session).unwrap();
        store
            .stop_checking_portal_link(Uuid::new_v4(), session)
            .unwrap();
        assert_eq!(crate::vault::history_events_for_test(&store).len(), history);
        let store = restart(store);
        let shown = store.snapshot().unwrap();
        let summary = shown.portal_links.iter().find(|l| l.id == link.id).unwrap();
        assert!(summary.stopped_at_ms.is_some() && summary.has_documents);
        assert_eq!(shown.records.len(), 1);
        // The saved stop is a format 20 field: a manifest that declares an older format (one a build
        // without this change would write and read) and carries it is damaged, and at the new
        // format it is accepted. (Format numbers are taken at merge: this uses the constant.)
        let manifest = store.session().as_ref().unwrap().manifest.clone();
        assert_eq!(manifest.format_version, VAULT_FORMAT);
        assert!(validate_manifest_structure(&manifest, manifest.vault_id).is_ok());
        for older in [
            MANIFEST_FORMAT_LINK_STATE - 1,
            MANIFEST_FORMAT_HIDDEN_FOLDERS,
            MANIFEST_FORMAT_LINK_REMOVAL,
        ] {
            let mut changed = manifest.clone();
            changed.format_version = older;
            assert!(
                matches!(
                    validate_manifest_structure(&changed, changed.vault_id),
                    Err(VaultError::Corrupt)
                ),
                "a stopped link at format {older}"
            );
        }
        // The same for a saved clinic removal.
        let mut removed = manifest.clone();
        for link in removed.portal_links.iter_mut() {
            link.stopped_at_ms = None;
            if link.clinic.is_some() {
                link.clinic_removed_at_ms = Some(1);
            }
        }
        assert!(validate_manifest_structure(&removed, removed.vault_id).is_ok());
        removed.format_version = MANIFEST_FORMAT_LINK_STATE - 1;
        assert!(matches!(
            validate_manifest_structure(&removed, removed.vault_id),
            Err(VaultError::Corrupt)
        ));
        // Still not asked, and its documents' custody still verifies at unlock.
        let session = store.portal_link_ticket();
        assert!(matches!(
            store.refresh_device_approval(link.id, session),
            Err(VaultError::Invalid)
        ));
        // An incomplete attempt cannot be stopped: it is removed instead.
        let pending = crate::portal_link::StoredLink::pending(
            "https://portal.example.test",
            "myCarlos on Windows",
            None,
            1,
        )
        .unwrap();
        add_link(&store, &pending);
        assert!(matches!(
            store.stop_checking_portal_link(pending.id, session),
            Err(VaultError::Invalid)
        ));
    }
    /// #160 stage 3: a real 403 is saved once and survives a restart; the session-only memory
    /// (a 404 that a portal does not know the device) saves nothing.
    #[test]
    fn should_save_a_clinic_removal_only_from_a_real_403() {
        let (_temp, store, _, _) = setup(false);
        let (link, _, _, _) = fixture_package();
        add_link(&store, &link);
        let flag = |store: &VaultStore| {
            store
                .snapshot()
                .unwrap()
                .portal_links
                .into_iter()
                .find(|l| l.id == link.id)
                .unwrap()
                .clinic_removed
        };
        store.mark_link_gone(link.id);
        assert!(!flag(&store));
        assert_eq!(
            history_count(&store, HistoryEvent::PortalLinkClinicRemoved),
            0
        );
        store.mark_clinic_removed(link.id);
        store.mark_clinic_removed(link.id);
        assert!(flag(&store));
        assert_eq!(
            history_count(&store, HistoryEvent::PortalLinkClinicRemoved),
            1
        );
        let store = restart(store);
        assert!(flag(&store));
        let session = store.portal_link_ticket();
        // Not asked again after a restart, and said as removed.
        assert!(matches!(
            store.refresh_device_approval(link.id, session),
            Err(VaultError::Portal(portal_link::LinkError::DeviceRemoved))
        ));
    }
    /// #160 stage 3: only a real 403 `device_removed` from a check is saved as a clinic removal;
    /// a 404 (the portal does not know the device) saves nothing, so a restart asks again.
    #[test]
    fn should_save_a_removal_from_a_checks_403_and_not_from_its_404() {
        let flag = |store: &VaultStore| saved(store).clinic_removed_at_ms.is_some();
        let (_temp, store, _, _) = setup(false);
        crate::portal_pickup::check_using(
            &store,
            store.portal_link_ticket(),
            &Script::new(vec![], vec![]),
            |_, _, _, _, _, _, _| Ok(reply(404, b"{}")),
        )
        .unwrap();
        assert!(!flag(&store));
        assert_eq!(
            history_count(&store, HistoryEvent::PortalLinkClinicRemoved),
            0
        );
        crate::portal_pickup::check_using(
            &store,
            store.portal_link_ticket(),
            &Script::new(vec![], vec![]),
            |_, _, _, _, _, _, _| Ok(refusal("device_removed")),
        )
        .unwrap();
        assert!(flag(&store));
        assert_eq!(
            history_count(&store, HistoryEvent::PortalLinkClinicRemoved),
            1
        );
    }
    /// #160 stage 3 review: the notice-key sync enrols a key with a live clinic, and neither
    /// enrols one with, nor contacts, a clinic whose checks were stopped; a key it already held
    /// is given up and wiped.
    #[test]
    fn should_not_contact_a_stopped_clinic_to_sync_its_notice_key() {
        use crate::notice_key::{FakeWrapKeyStore, NoticeKeys};
        let (_temp, store, _, _) = setup(false);
        let (link, _, _, _) = fixture_package();
        add_link(&store, &link);
        let keys_dir = tempfile::tempdir().unwrap();
        let keys = NoticeKeys::new(keys_dir.path(), FakeWrapKeyStore::default());
        let posts = std::cell::Cell::new(0usize);
        let exchange = |sent: &StoredLink,
                        method: &str,
                        _: &str,
                        _: Vec<u8>,
                        _: Option<&str>,
                        _: usize,
                        _: &dyn Fn() -> bool| {
            assert_eq!(method, "POST");
            if sent.id == link.id {
                posts.set(posts.get() + 1);
            }
            Ok(reply(201, b"{}"))
        };
        let held = || {
            keys.entries()
                .unwrap()
                .iter()
                .filter(|entry| entry.link_id == link.id)
                .count()
        };
        let session = store.portal_link_ticket();
        let mut given_up = 0usize;
        store
            .sync_notice_keys_with(&keys, true, session, &exchange, &mut |_| given_up += 1)
            .unwrap();
        assert_eq!(posts.get(), 1);
        assert_eq!(held(), 1);
        store.stop_checking_portal_link(link.id, session).unwrap();
        store
            .sync_notice_keys_with(&keys, true, session, &exchange, &mut |_| given_up += 1)
            .unwrap();
        assert_eq!(posts.get(), 1, "a stopped clinic is sent nothing");
        assert_eq!(given_up, 1);
        assert_eq!(held(), 0);
        // And no new key is made for it on a later sync either.
        store
            .sync_notice_keys_with(&keys, true, session, &exchange, &mut |_| given_up += 1)
            .unwrap();
        assert_eq!(posts.get(), 1);
        assert_eq!(held(), 0);
    }
    /// #160 stage 3: the bulk button removes every incomplete attempt and nothing else.
    #[test]
    fn should_remove_all_incomplete_attempts_and_only_those() {
        let (_temp, store, other, _) = setup(false);
        let (link, _, _, _) = fixture_package();
        add_link(&store, &link);
        for _ in 0..2 {
            let pending = crate::portal_link::StoredLink::pending(
                "https://portal.example.test",
                "myCarlos on Windows",
                None,
                1,
            )
            .unwrap();
            add_link(&store, &pending);
        }
        let session = store.portal_link_ticket();
        assert_eq!(store.remove_incomplete_portal_links(session).unwrap(), 2);
        assert_eq!(history_count(&store, HistoryEvent::PortalLinkRemoved), 2);
        let ids: Vec<_> = store
            .snapshot()
            .unwrap()
            .portal_links
            .iter()
            .map(|l| l.id)
            .collect();
        assert!(ids.contains(&link.id) && ids.contains(&other.id));
        assert!(store
            .snapshot()
            .unwrap()
            .portal_links
            .iter()
            .all(|l| !l.incomplete));
        assert_eq!(store.remove_incomplete_portal_links(session).unwrap(), 0);
    }
    /// #160 review: a link with a push destination enrolled (or a revocation queued) is not
    /// removed: the portal still holds a subscription for the device. Already gone is not a write.
    #[test]
    fn should_refuse_removing_a_link_with_notices_on_and_not_write_when_it_is_already_gone() {
        use crate::document_notifications::{Owner, Permission, Platform, Policy};
        let (_temp, store, _, _) = setup(false);
        let (link, _, _, _) = fixture_package();
        add_link(&store, &link);
        store
            .mutate_recorded(|m, _| {
                let mut policy = Policy::new(m.remote_notices.clone()).unwrap();
                policy.permission_changed(Permission::Granted);
                policy.opt_in();
                let owner = Owner::new(link.id, link.keys.device_key_id()).unwrap();
                policy
                    .reserve_destination(owner, Uuid::new_v4(), Platform::WindowsWns)
                    .unwrap();
                m.remote_notices = policy.saved().clone();
                Ok(())
            })
            .unwrap();
        let shown = store
            .snapshot()
            .unwrap()
            .portal_links
            .into_iter()
            .find(|l| l.id == link.id)
            .unwrap();
        assert!(shown.notices_enrolled && !shown.has_documents);
        let session = store.portal_link_ticket();
        assert!(matches!(
            store.remove_portal_link(link.id, session),
            Err(VaultError::Invalid)
        ));
        assert!(store
            .snapshot()
            .unwrap()
            .portal_links
            .iter()
            .any(|l| l.id == link.id));
        // A link that is not there is not a write: no commit and no history entry.
        let history = crate::vault::history_events_for_test(&store).len();
        store.remove_portal_link(Uuid::new_v4(), session).unwrap();
        assert_eq!(crate::vault::history_events_for_test(&store).len(), history);
    }
    /// #160 review: the notice-key sweep reads the vault id and its links under one guard, so a
    /// locked vault gives no sweep (never one with an empty link set), and an open one is swept
    /// with exactly its links.
    #[test]
    fn should_not_sweep_notice_keys_when_the_vault_is_locked() {
        let (_temp, store, other, _) = setup(false);
        let mut seen = None;
        assert!(store.with_open_links(|vault, links| seen = Some((vault, links.clone()))));
        let (vault, links) = seen.unwrap();
        assert_eq!(Some(vault), store.open_vault_id());
        assert!(links.contains(&other.id));
        store.lock();
        let mut called = false;
        assert!(!store.with_open_links(|_, _| called = true));
        assert!(!called, "a locked vault must give no sweep");
        assert!(!store.sweep_notice_keys());
    }
    /// #160: a link with a filed document keeps its keys (its custody proof is checked with them at
    /// every unlock), so removing it is refused and nothing changes.
    #[test]
    fn should_refuse_removing_a_link_with_a_filed_document() {
        let (_temp, store, _, _) = setup(false);
        let (link, _, _) = add_signed_pending_delivery(&store);
        let session = store.portal_link_ticket();
        let history = crate::vault::history_events_for_test(&store).len();
        assert!(matches!(
            store.remove_portal_link(link.id, session),
            Err(VaultError::Invalid)
        ));
        assert_eq!(crate::vault::history_events_for_test(&store).len(), history);
        let shown = store.snapshot().unwrap();
        assert!(
            shown
                .portal_links
                .iter()
                .find(|l| l.id == link.id)
                .unwrap()
                .has_documents
        );
        assert_eq!(shown.records.len(), 1);
        // And the vault still opens: the custody check ran with the keys.
        let store = restart(store);
        assert_eq!(store.snapshot().unwrap().records.len(), 1);
    }
    /// #160: a removal is refused while portal work runs, after the session changed, and when
    /// the vault is locked.
    #[test]
    fn should_refuse_removing_a_link_while_busy_after_a_lock_and_when_locked() {
        let (_temp, store, link, _) = setup(false);
        let session = store.portal_link_ticket();
        {
            let _work = store.start_portal_work().unwrap();
            assert!(matches!(
                store.remove_portal_link(link.id, session),
                Err(VaultError::Portal(portal_link::LinkError::Busy))
            ));
        }
        store.lock();
        assert!(matches!(
            store.remove_portal_link(link.id, session),
            Err(VaultError::Portal(portal_link::LinkError::Cancelled))
        ));
        assert!(matches!(
            store.remove_portal_link(link.id, store.portal_link_ticket()),
            Err(VaultError::Locked)
        ));
        store.unlock(PASSWORD).unwrap();
        assert!(matches!(
            store.remove_portal_link(link.id, session),
            Err(VaultError::Portal(portal_link::LinkError::Cancelled))
        ));
        assert_eq!(store.snapshot().unwrap().portal_links.len(), 1);
    }
    /// #143, the review's SHOULD 1: a clinic that re-sends a corrected document is
    /// not blocked by the old refusal, with or without Try again. The refusal
    /// is for one delivery id and hash; the corrected document is another, so
    /// a check downloads and files it. After Try again the old refusal is gone
    /// too (no card count, one cleared entry in the history), and the filed
    /// document has its own history entry. The package is committed directly,
    /// as the other filing tests do: through `check_using` the signed PDF
    /// would need the confined helper, which unit tests do not have.
    #[test]
    fn should_take_a_corrected_document_after_try_again_and_never_skip_it_for_the_old_refusal() {
        let (_temp, store, _, _) = setup(false);
        let (link, base, _, _) = fixture_package();
        add_link(&store, &link);
        let refused = undecryptable(&base, 7);
        check_listing(&store, &link, std::slice::from_ref(&refused));
        assert_eq!(refused_saved(&store).len(), 1);
        let (_, corrected, opened, checked) = signed_delivery();
        assert_ne!(corrected.delivery_id, refused.0.delivery_id);
        let session = store.portal_link_ticket();
        // Not skipped for the old refusal, before Try again...
        assert!(!store
            .refusal_remembered(&link, &corrected, session)
            .unwrap());
        // ...and the old one is still skipped (nothing was forgotten by this).
        assert!(store
            .refusal_remembered(&link, &refused.0, session)
            .unwrap());
        // Try again forgets the old refusal.
        store.forget_refusals(link.id).unwrap();
        assert!(refused_saved(&store).is_empty());
        assert_eq!(shown_refused(&store, &link), 0);
        assert!(!store
            .refusal_remembered(&link, &refused.0, session)
            .unwrap());
        assert_eq!(
            history_count(&store, HistoryEvent::DeliveryRefusalsCleared),
            1
        );
        // The corrected document is filed once, with its own history entry,
        // and leaves no refusal behind.
        let (id, added) = store
            .commit_delivery(
                &corrected,
                opened,
                &link,
                &checked,
                crate::now_ms(),
                session,
            )
            .unwrap();
        assert!(added);
        assert_eq!(store.snapshot().unwrap().records.len(), 1);
        assert_eq!(store.snapshot().unwrap().records[0].id, id);
        assert_eq!(history_count(&store, HistoryEvent::DeliveryFiled), 1);
        assert!(refused_saved(&store).is_empty());
        assert_eq!(shown_refused(&store, &link), 0);
    }

    /// #143, the review's SHOULD 1: a new link to the same clinic (the vault
    /// has no unlink: linking again adds another link, with its own id) starts
    /// with no remembered refusals. Refusals belong to a link id, so the old
    /// link keeps its own until they expire or the patient chooses Try again
    /// for it; the vault with both links is still valid (a refusal needs a
    /// saved link, which the old one remains); and Try again on the new link
    /// writes nothing.
    #[test]
    fn should_not_carry_remembered_refusals_to_a_new_link_to_the_same_clinic() {
        let (_temp, store, _, _) = setup(false);
        let (link, base, _, _) = fixture_package();
        add_link(&store, &link);
        let refused = undecryptable(&base, 7);
        check_listing(&store, &link, std::slice::from_ref(&refused));
        assert_eq!(refused_saved(&store).len(), 1);
        let links_before = store.snapshot().unwrap().portal_links.len();
        // A second link to the same clinic is a new device: the vault takes one
        // link per device key, so it gets keys of its own.
        let mut again = link.clone();
        again.id = Uuid::new_v4();
        again.keys = serde_json::from_value(serde_json::json!({
            "x25519": wire::sha256(b"FAKE second link x25519").as_bytes()[..32].to_vec(),
            "ed25519": wire::sha256(b"FAKE second link ed25519").as_bytes()[..32].to_vec(),
        }))
        .unwrap();
        again.clinic.as_mut().unwrap().device_key_id = again.keys.device_key_id();
        add_link(&store, &again);
        let session = store.portal_link_ticket();
        // The new link has no refusal for the same delivery; the old one does.
        assert!(!store
            .refusal_remembered(&again, &refused.0, session)
            .unwrap());
        assert!(store
            .refusal_remembered(&link, &refused.0, session)
            .unwrap());
        assert_eq!(shown_refused(&store, &again), 0);
        assert_eq!(shown_refused(&store, &link), 1);
        // Try again on the new link forgets nothing and writes nothing.
        let history = crate::vault::history_events_for_test(&store).len();
        store.forget_refusals(again.id).unwrap();
        assert_eq!(crate::vault::history_events_for_test(&store).len(), history);
        assert_eq!(refused_saved(&store).len(), 1);
        // The vault with both links opens again: the refusal still has its link.
        store.lock();
        store.unlock(PASSWORD).unwrap();
        assert_eq!(refused_saved(&store).len(), 1);
        assert_eq!(
            store.snapshot().unwrap().portal_links.len(),
            links_before + 1
        );
    }

    /// #143: at most MAX_REFUSED_PER_LINK refusals are kept for a clinic.
    /// Those kept stay, so none is downloaded and refused again at each
    /// check; a further one is not remembered.
    #[test]
    fn should_keep_at_most_the_first_refusals_for_a_clinic() {
        let (_temp, store, _, _) = setup(false);
        let (link, base, _, _) = fixture_package();
        add_link(&store, &link);
        let session = store.portal_link_ticket();
        let outers = (0..=MAX_REFUSED_PER_LINK)
            .map(|i| undecryptable(&base, i as u8).0)
            .collect::<Vec<_>>();
        let generation = |store: &VaultStore| store.session().as_ref().unwrap().manifest.generation;
        for outer in &outers[..MAX_REFUSED_PER_LINK] {
            store.remember_refusal(outer, &link, session).unwrap();
        }
        // The one over the limit writes nothing at all.
        let before = generation(&store);
        store
            .remember_refusal(outers.last().unwrap(), &link, session)
            .unwrap();
        assert_eq!(generation(&store), before);
        let saved = refused_saved(&store);
        assert_eq!(saved.len(), MAX_REFUSED_PER_LINK);
        assert_eq!(saved[0].1, outers[0].delivery_id, "the first stays");
        assert!(!saved
            .iter()
            .any(|r| r.1 == outers.last().unwrap().delivery_id));
        assert_eq!(
            history_count(&store, HistoryEvent::DeliveryRefused),
            MAX_REFUSED_PER_LINK
        );
    }
    /// #143: forgetting expired refusals is only tidying. If it cannot be
    /// written, the check goes on (and receipts still owed are still sent).
    #[test]
    fn should_go_on_with_a_check_when_expired_refusals_cannot_be_forgotten() {
        struct Disarm;
        impl Drop for Disarm {
            fn drop(&mut self) {
                FAIL_AT_TEST_BOUNDARY.set(&[]);
            }
        }
        let (_temp, store, _, _) = setup(false);
        let (link, base, _, _) = fixture_package();
        add_link(&store, &link);
        let (outer, _) = undecryptable(&base, 7);
        store
            .remember_refusal(&outer, &link, store.portal_link_ticket())
            .unwrap();
        store
            .mutate_manifest(|m| {
                m.refused_deliveries[0].expires_at = crate::now_ms() / 1000 - 1;
                Ok(())
            })
            .unwrap();
        let disarm = Disarm;
        FAIL_AT_TEST_BOUNDARY.set(&["manifest.before-first-write"]);
        let (result, fetched) = check_listing(&store, &link, &[]);
        drop(disarm);
        assert!(result.issues.is_empty());
        assert!(fetched.is_empty());
        // Not written, so still there; ignored as expired.
        assert_eq!(refused_saved(&store).len(), 1);
        assert_eq!(shown_refused(&store, &link), 0);
    }
    /// #143: however far off the portal sets a delivery's expiry, its
    /// refusal is remembered for no longer than a delivery can last.
    #[test]
    fn should_remember_a_refusal_no_longer_than_a_delivery_lasts() {
        let (_temp, store, _, _) = setup(false);
        let (link, base, _, _) = fixture_package();
        add_link(&store, &link);
        let (mut outer, _) = undecryptable(&base, 7);
        outer.expires_at = u64::from(u32::MAX) * 4;
        store
            .remember_refusal(&outer, &link, store.portal_link_ticket())
            .unwrap();
        let guard = store.session();
        let saved = &guard.as_ref().unwrap().manifest.refused_deliveries;
        assert!(saved[0].expires_at <= crate::now_ms() / 1000 + MAX_REFUSAL_SECONDS);
    }
    /// #143: a delivery that opens, but whose signed PDF could not be checked
    /// (unit tests have no PDF helper, as when it is missing or fails), is
    /// refused this time and checked again next time, never remembered; and
    /// nothing is remembered for a session that has ended.
    #[test]
    fn should_not_remember_a_delivery_whose_pdf_could_not_be_checked() {
        // With the real helper this delivery verifies and is filed.
        if std::env::var_os("MYCARLOS_TEST_SIGNED_HELPER_EXE").is_some() {
            return;
        }
        let (_temp, store, _, _) = setup(false);
        let packet: serde_json::Value = serde_json::from_str(include_str!(
            "../../tests/fixtures/java-delivery-interop-v1.json"
        ))
        .unwrap();
        let now = crate::now_ms() / 1000;
        let (mut outer, sealed, link, _) = wire::tests::mutated_packet(&packet, |m| {
            m["created_at"] = serde_json::json!(now);
            m["expires_at"] = serde_json::json!(now + 3600);
        });
        outer.created_at = now;
        outer.expires_at = now + 3600;
        assert!(wire::open(&outer, &sealed, &link, &[], now).is_ok());
        add_link(&store, &link);
        store
            .mutate_manifest(|m| {
                m.portal_links.retain(|l| l.id == link.id);
                Ok(())
            })
            .unwrap();
        for _ in 0..2 {
            let (result, fetched) =
                check_listing(&store, &link, &[(outer.clone(), sealed.clone())]);
            assert_eq!(result.refused, 1);
            assert_eq!(fetched, vec![outer.delivery_id.clone()]);
        }
        assert!(refused_saved(&store).is_empty());
        assert_eq!(history_count(&store, HistoryEvent::DeliveryRefused), 0);

        let ended = store.portal_link_ticket();
        store.lock();
        store.unlock(PASSWORD).unwrap();
        let (definite, _) = undecryptable(&outer, 7);
        assert!(matches!(
            store.remember_refusal(&definite, &link, ended),
            Err(VaultError::Cancelled)
        ));
        assert!(matches!(
            store.receive_delivery(&definite, &[7; 200], &link, ended),
            Err(VaultError::Cancelled)
        ));
        assert!(refused_saved(&store).is_empty());
    }
    /// A vault holding a deliverable FAKE package's link, and that package, for the "a check is under
    /// way" marker tests (#655).
    #[cfg(desktop)]
    fn marker_case() -> (
        tempfile::TempDir,
        VaultStore,
        StoredLink,
        wire::Outer,
        Vec<u8>,
    ) {
        let (temp, store, _, _) = setup(false);
        let packet: serde_json::Value = serde_json::from_str(include_str!(
            "../../tests/fixtures/java-delivery-interop-v1.json"
        ))
        .unwrap();
        let now = crate::now_ms() / 1000;
        let (mut outer, sealed, link, _) = wire::tests::mutated_packet(&packet, |m| {
            m["created_at"] = serde_json::json!(now);
            m["expires_at"] = serde_json::json!(now + 3600);
        });
        outer.created_at = now;
        outer.expires_at = now + 3600;
        assert!(wire::open(&outer, &sealed, &link, &[], now).is_ok());
        add_link(&store, &link);
        store
            .mutate_manifest(|m| {
                m.portal_links.retain(|l| l.id == link.id);
                Ok(())
            })
            .unwrap();
        (temp, store, link, outer, sealed)
    }

    /// The marker rules, for two named processes (the phone's check path itself is not built on a computer).
    const DEAD: &str = "process=1:dead-token";
    const LIVE: &str = "process=2:live-token";

    fn marker_root() -> (tempfile::TempDir, std::path::PathBuf) {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path().to_path_buf();
        (temp, root)
    }

    #[test]
    fn should_write_attempt_one_for_a_delivery_never_checked_and_leave_nothing_once_it_ends() {
        let (_temp, root) = marker_root();
        let start = begin_delivery_check_as(&root, "delivery-1", LIVE);
        let DeliveryCheckStart::Go(marker) = start else {
            panic!("expected Go, got {start:?}");
        };
        assert_eq!(marker, delivery_check_marker(&root, "delivery-1"));
        let text = std::fs::read_to_string(&marker).unwrap();
        assert!(text.lines().any(|l| l == LIVE) && text.lines().any(|l| l == "attempts=1"));
        // The check ends: the caller's cleanup removes it, and the next pickup starts clean.
        remove_owned_file(&marker, Removable::DeliveryCheckMarker).unwrap();
        assert!(matches!(
            begin_delivery_check_as(&root, "delivery-1", LIVE),
            DeliveryCheckStart::Go(_)
        ));
    }

    #[test]
    fn should_check_once_more_after_one_dead_check_and_refuse_for_good_after_two() {
        let (_temp, root) = marker_root();
        let marker = delivery_check_marker(&root, "delivery-2");
        std::fs::write(&marker, format!("checking delivery\n{DEAD}\nattempts=1\n")).unwrap();
        // One dead check: the delivery is checked again, and the marker now counts two.
        assert!(matches!(
            begin_delivery_check_as(&root, "delivery-2", LIVE),
            DeliveryCheckStart::Go(_)
        ));
        let text = std::fs::read_to_string(&marker).unwrap();
        assert!(text.lines().any(|l| l == LIVE) && text.lines().any(|l| l == "attempts=2"));
        // That check died too (a new process finds the marker of the old one): refused for good.
        std::fs::write(&marker, format!("checking delivery\n{DEAD}\nattempts=2\n")).unwrap();
        assert_eq!(
            begin_delivery_check_as(&root, "delivery-2", LIVE),
            DeliveryCheckStart::GiveUp
        );
        assert!(!marker.exists());
    }

    #[test]
    fn should_decide_nothing_while_this_process_is_still_checking_the_same_delivery() {
        let (_temp, root) = marker_root();
        assert!(matches!(
            begin_delivery_check_as(&root, "delivery-3", LIVE),
            DeliveryCheckStart::Go(_)
        ));
        let marker = delivery_check_marker(&root, "delivery-3");
        let before = std::fs::read_to_string(&marker).unwrap();
        assert_eq!(
            begin_delivery_check_as(&root, "delivery-3", LIVE),
            DeliveryCheckStart::HereNow
        );
        assert_eq!(std::fs::read_to_string(&marker).unwrap(), before);
    }

    #[test]
    fn should_not_take_a_reused_process_id_for_the_check_still_running_here() {
        let (_temp, root) = marker_root();
        let marker = delivery_check_marker(&root, "delivery-4");
        // The same process id with another token: the system gave a new process the old one's number.
        std::fs::write(
            &marker,
            "checking delivery\nprocess=2:an-older-token\nattempts=2\n",
        )
        .unwrap();
        assert_eq!(
            begin_delivery_check_as(&root, "delivery-4", LIVE),
            DeliveryCheckStart::GiveUp
        );
    }

    #[test]
    fn should_count_an_unreadable_marker_as_one_dead_check() {
        let (_temp, root) = marker_root();
        let marker = delivery_check_marker(&root, "delivery-5");
        std::fs::write(&marker, b"\xff\xfe not a marker").unwrap();
        assert!(matches!(
            begin_delivery_check_as(&root, "delivery-5", LIVE),
            DeliveryCheckStart::Go(_)
        ));
        let text = std::fs::read_to_string(&marker).unwrap();
        assert!(text.lines().any(|l| l == "attempts=2"));
    }

    #[test]
    fn should_decide_nothing_when_the_marker_cannot_be_written() {
        let (_temp, root) = marker_root();
        let missing = root.join("no-such-folder");
        assert_eq!(
            begin_delivery_check_as(&missing, "delivery-6", LIVE),
            DeliveryCheckStart::CannotMark
        );
    }

    #[cfg(desktop)]
    #[test]
    fn should_ignore_a_check_marker_on_a_computer() {
        // A computer's check runs in a confined child process that cannot end the app, so no marker is
        // read or written there: even one that would refuse the delivery on a phone changes nothing.
        let (_temp, store, link, outer, sealed) = marker_case();
        let marker = delivery_check_marker(&store.root, &outer.delivery_id);
        std::fs::write(&marker, format!("checking delivery\n{DEAD}\nattempts=5\n")).unwrap();
        let before = std::fs::read_to_string(&marker).unwrap();
        let _ = check_listing(&store, &link, &[(outer, sealed)]);
        assert!(refused_saved(&store).is_empty());
        assert_eq!(history_count(&store, HistoryEvent::DeliveryRefused), 0);
        assert_eq!(std::fs::read_to_string(&marker).unwrap(), before);
    }

    /// #143: a format 7 vault opens with no remembered refusals and is
    /// upgraded to format 12 at the writable unlock, after which a refusal is
    /// remembered. A manifest is refused as damaged when it holds refusals
    /// below format 12, or for no saved link, twice for one delivery, more
    /// than MAX_REFUSED_PER_LINK for a link, or with a malformed id, hash or
    /// expiry.
    #[test]
    fn should_upgrade_a_format7_vault_and_refuse_refusals_it_could_not_hold() {
        let (_temp, store, _, _) = setup(false);
        let (link, base, _, _) = fixture_package();
        add_link(&store, &link);
        let (master, mut old) = {
            let guard = store.session();
            let open = guard.as_ref().unwrap();
            (Zeroizing::new(*open.master_key), open.manifest.clone())
        };
        old.format_version = 7;
        assert!(serde_json::to_value(&old)
            .unwrap()
            .get("refusedDeliveries")
            .is_none());
        store.lock();
        for _ in 0..2 {
            old.generation += 1;
            write_manifest_at(&store.root, &master, &old).unwrap();
        }
        let root = store.root.clone();
        drop(store);
        let store = VaultStore::new(root);
        store.unlock(PASSWORD).unwrap();
        assert_eq!(
            store.session().as_ref().unwrap().manifest.format_version,
            VAULT_FORMAT
        );
        // Format 12 is no longer the newest (previous full names are 13, link removal 16).
        const { assert!(VAULT_FORMAT >= MANIFEST_FORMAT_REFUSED) };
        assert!(refused_saved(&store).is_empty());
        let refused = undecryptable(&base, 7);
        let (result, _) = check_listing(&store, &link, std::slice::from_ref(&refused));
        assert_eq!(result.refused, 1);
        assert_eq!(refused_saved(&store).len(), 1);

        let manifest = store.session().as_ref().unwrap().manifest.clone();
        assert!(validate_manifest_structure(&manifest, manifest.vault_id).is_ok());
        let damaged = |change: &dyn Fn(&mut Manifest)| {
            let mut changed = manifest.clone();
            change(&mut changed);
            matches!(
                validate_manifest_structure(&changed, changed.vault_id),
                Err(VaultError::Corrupt)
            )
        };
        assert!(damaged(&|m| m.format_version = 7));
        assert!(damaged(
            &|m| m.refused_deliveries[0].link_id = Uuid::new_v4()
        ));
        assert!(damaged(&|m| {
            let twice = m.refused_deliveries[0].clone();
            m.refused_deliveries.push(twice);
        }));
        assert!(damaged(
            &|m| m.refused_deliveries[0].delivery_id = "FAKE".into()
        ));
        assert!(damaged(
            &|m| m.refused_deliveries[0].ciphertext_sha256 = "00".into()
        ));
        assert!(damaged(&|m| m.refused_deliveries[0].expires_at = 0));
        assert!(damaged(&|m| {
            let one = m.refused_deliveries[0].clone();
            for _ in 0..MAX_REFUSED_PER_LINK {
                let mut more = one.clone();
                more.delivery_id = Uuid::new_v4().to_string();
                m.refused_deliveries.push(more);
            }
        }));
    }

    // --- Carried clinic evidence and the profile handover fields (#360 PR 2) ---------

    /// The vault's manifest with the first record's clinic evidence carried instead of
    /// filed, as a handover leaves it: no delivery, no reading aid, and no link at all.
    fn carried_manifest(store: &VaultStore, link: &StoredLink, record_id: Uuid) -> Manifest {
        use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine as _};
        let mut manifest = store.session().as_ref().unwrap().manifest.clone();
        let record = manifest
            .records
            .iter_mut()
            .find(|r| r.id == record_id)
            .unwrap();
        let c = record.delivery.take().unwrap();
        let aid = record.reading_aid.take();
        let (x25519, ed25519) = link.keys.public();
        record.carried = Some(wire::Carried {
            clinic: link.clinic.clone().unwrap(),
            device_x25519: URL_SAFE_NO_PAD.encode(x25519),
            device_ed25519: URL_SAFE_NO_PAD.encode(ed25519),
            delivery: wire::CarriedDelivery {
                outer: c.outer,
                manifest: c.manifest,
                manifest_compact: c.manifest_compact,
                pdf_document_id: c.pdf_document_id,
                pdf_version: c.pdf_version,
                checked_at_ms: c.checked_at_ms,
                anchor_head: c.anchor_head,
                receipt: c.receipt,
                receipt_outcome: c.receipt_outcome,
            },
            reading_aid: aid.map(|a| wire::CarriedAid {
                outer: a.outer,
                manifest_compact: a.manifest_compact,
                json: a.json,
                checked_at_ms: a.checked_at_ms,
                anchor_head: a.anchor_head,
                receipt: a.receipt,
                receipt_outcome: a.receipt_outcome,
            }),
        });
        manifest.portal_links.clear();
        manifest
    }

    fn with_aid() -> (tempfile::TempDir, VaultStore, StoredLink, Uuid) {
        let (temp, store, link, record_id) = vault_with_pair_original();
        let (outer, sealed) = aid_vector("a reading aid for a filed original");
        store
            .receive_aid_at(&outer, &sealed, &link, store.portal_link_ticket(), NOW_MS)
            .unwrap();
        (temp, store, link, record_id)
    }

    fn structure_ok(manifest: &Manifest) -> bool {
        validate_manifest_structure(manifest, manifest.vault_id).is_ok()
    }

    #[test]
    fn a_carried_record_needs_no_link_and_is_checked_on_every_read() {
        let (_temp, store, link, record_id) = with_aid();
        let manifest = carried_manifest(&store, &link, record_id);
        assert!(manifest.portal_links.is_empty());
        let record = manifest.records.iter().find(|r| r.id == record_id).unwrap();
        assert!(record.carried.as_ref().unwrap().reading_aid.is_some());
        assert!(structure_ok(&manifest));
        // It round trips through the manifest's own encoding, camelCase and all.
        let json = serde_json::to_string(&manifest).unwrap();
        assert!(json.contains("\"carried\"") && json.contains("deviceEd25519"));
        let back: Manifest = serde_json::from_str(&json).unwrap();
        assert!(back == manifest);
        // Only the public half of the device is in it: nothing of the private keys.
        assert!(!json.contains("\"keys\""));
        // With no link, no clinic is "verified" and none is claimed.
        assert_eq!(verified_clinic(record, &manifest.portal_links), None);
    }

    #[test]
    fn a_carried_record_is_refused_when_any_part_of_it_is_changed() {
        use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine as _};
        let (_temp, store, link, record_id) = with_aid();
        let manifest = carried_manifest(&store, &link, record_id);
        let refused = |change: &dyn Fn(&mut StoredRecord)| {
            let mut changed = manifest.clone();
            let record = changed
                .records
                .iter_mut()
                .find(|r| r.id == record_id)
                .unwrap();
            change(record);
            !structure_ok(&changed)
        };
        macro_rules! refuse {
            ($name:literal, $body:expr) => {
                assert!(refused(&$body), $name)
            };
        }
        // The original PDF is not the one the clinic signed.
        refuse!("pdf hash", |r: &mut StoredRecord| r
            .original_pdf
            .as_mut()
            .unwrap()
            .sha256 =
            "0".repeat(64));
        refuse!("pdf size", |r: &mut StoredRecord| r
            .original_pdf
            .as_mut()
            .unwrap()
            .plaintext_size += 1);
        refuse!("no original", |r: &mut StoredRecord| r.original_pdf = None);
        // The clinic's signed manifest is changed, in its parsed or its signed form.
        refuse!("manifest field", |r: &mut StoredRecord| r
            .carried
            .as_mut()
            .unwrap()
            .delivery
            .manifest
            .provider_name
            .push('x'));
        refuse!("signed bytes", |r: &mut StoredRecord| {
            let d = &mut r.carried.as_mut().unwrap().delivery;
            let last = d.manifest_compact.pop().unwrap();
            d.manifest_compact.push(if last == 'A' { 'B' } else { 'A' });
        });
        refuse!("signing key id", |r: &mut StoredRecord| r
            .carried
            .as_mut()
            .unwrap()
            .delivery
            .manifest
            .kid =
            "other".into());
        // The clinic is another, or its keys are gone.
        refuse!("clinic id", |r: &mut StoredRecord| r
            .carried
            .as_mut()
            .unwrap()
            .clinic
            .clinic_id =
            "FAKE-other-clinic".into());
        refuse!("no keys", |r: &mut StoredRecord| r
            .carried
            .as_mut()
            .unwrap()
            .clinic
            .clinic_keys
            .clear());
        refuse!("clinic device id", |r: &mut StoredRecord| r
            .carried
            .as_mut()
            .unwrap()
            .clinic
            .device_key_id =
            "x".repeat(43));
        // The device is another: its keys do not give the id the delivery names.
        refuse!("device key", |r: &mut StoredRecord| r
            .carried
            .as_mut()
            .unwrap()
            .device_ed25519 =
            URL_SAFE_NO_PAD.encode([7_u8; 32]));
        refuse!("device key not base64", |r: &mut StoredRecord| r
            .carried
            .as_mut()
            .unwrap()
            .device_x25519 =
            "!".into());
        // The receipt, its time, or the delivery it names.
        refuse!("receipt", |r: &mut StoredRecord| {
            let d = &mut r.carried.as_mut().unwrap().delivery;
            let last = d.receipt.pop().unwrap();
            d.receipt.push(if last == 'A' { 'B' } else { 'A' });
        });
        refuse!("checked at", |r: &mut StoredRecord| r
            .carried
            .as_mut()
            .unwrap()
            .delivery
            .checked_at_ms +=
            5_000);
        refuse!("recipient", |r: &mut StoredRecord| r
            .carried
            .as_mut()
            .unwrap()
            .delivery
            .outer
            .recipient_id =
            "someone-else".into());
        refuse!("pdf version", |r: &mut StoredRecord| r
            .carried
            .as_mut()
            .unwrap()
            .delivery
            .pdf_version = 0);
        // The reading aid: its JSON, its receipt, its pair.
        refuse!("aid json", |r: &mut StoredRecord| r
            .carried
            .as_mut()
            .unwrap()
            .reading_aid
            .as_mut()
            .unwrap()
            .json
            .push(' '));
        refuse!("aid receipt", |r: &mut StoredRecord| {
            let a = r.carried.as_mut().unwrap().reading_aid.as_mut().unwrap();
            let last = a.receipt.pop().unwrap();
            a.receipt.push(if last == 'A' { 'B' } else { 'A' });
        });
        refuse!("aid for another delivery", |r: &mut StoredRecord| r
            .carried
            .as_mut()
            .unwrap()
            .reading_aid
            .as_mut()
            .unwrap()
            .outer
            .delivery_id =
            "FAKE-other-delivery".into());
        // A record is filed or carried, never both.
        let filed = store
            .session()
            .as_ref()
            .unwrap()
            .manifest
            .records
            .iter()
            .find(|r| r.id == record_id)
            .unwrap()
            .delivery
            .clone();
        let mut both = manifest.clone();
        both.records
            .iter_mut()
            .find(|r| r.id == record_id)
            .unwrap()
            .delivery = filed;
        assert!(!structure_ok(&both));
        // And only a format that holds it.
        let mut older = manifest.clone();
        older.format_version = MANIFEST_FORMAT_PROFILE_HANDOVER - 1;
        assert!(!structure_ok(&older));
        assert!(structure_ok(&manifest));
    }

    #[test]
    fn a_carried_record_whose_snapshot_keys_are_all_revoked_stays_valid_and_gains_trust_only_from_an_active_linked_key(
    ) {
        let (_temp, store, link, record_id) = vault_with_pair_original();
        let mut manifest = carried_manifest(&store, &link, record_id);
        {
            let record = manifest
                .records
                .iter_mut()
                .find(|r| r.id == record_id)
                .unwrap();
            for key in &mut record.carried.as_mut().unwrap().clinic.clinic_keys {
                key.status = KeyStatus::Revoked;
            }
        }
        // History, not current trust: still a valid record.
        assert!(structure_ok(&manifest));
        let record = manifest.records.iter().find(|r| r.id == record_id).unwrap();
        // A link of this vault to the same clinic, whose key list holds the signing key as
        // active, takes it to "verified"; one where that key is revoked does not.
        assert!(verified_clinic(record, std::slice::from_ref(&link)).is_some());
        let mut revoked = link.clone();
        for key in &mut revoked.clinic.as_mut().unwrap().clinic_keys {
            key.status = KeyStatus::Revoked;
        }
        assert_eq!(
            verified_clinic(record, std::slice::from_ref(&revoked)),
            None
        );
        // Another clinic, with the same key id, is another clinic.
        let mut other = link.clone();
        other.clinic.as_mut().unwrap().clinic_id = "FAKE-other-clinic".into();
        assert_eq!(verified_clinic(record, std::slice::from_ref(&other)), None);
        // A link whose clinic is not set up yet gives nothing.
        let mut unfinished = link.clone();
        unfinished.clinic = None;
        assert_eq!(verified_clinic(record, &[unfinished]), None);
        // The carried evidence stays after the clinic link comes: the vault still reads it.
        let mut linked = manifest.clone();
        linked.portal_links.push(link.clone());
        assert!(structure_ok(&linked));
    }

    fn snapshot_record(store: &VaultStore, record_id: Uuid) -> VaultRecord {
        let snapshot = store.snapshot().unwrap();
        snapshot
            .records
            .into_iter()
            .find(|r| r.id == record_id)
            .unwrap()
    }

    /// Sets the stored status of one key of the (only) link, as a key refresh would one day.
    fn set_signing_key_status(store: &VaultStore, record_id: Uuid, status: KeyStatus) {
        let mut guard = store.session();
        let manifest = &mut guard.as_mut().unwrap().manifest;
        let kid = manifest
            .records
            .iter()
            .find(|r| r.id == record_id)
            .unwrap()
            .delivery
            .as_ref()
            .unwrap()
            .manifest
            .kid
            .clone();
        for key in &mut manifest.portal_links[0]
            .clinic
            .as_mut()
            .unwrap()
            .clinic_keys
        {
            if key.kid == kid {
                key.status = status;
            }
        }
    }

    #[test]
    fn a_delivered_record_names_its_clinic_and_says_when_its_signing_key_is_revoked() {
        let (_temp, store, link, record_id) = vault_with_pair_original();
        let clinic = link.clinic.clone().unwrap();
        // The name and id are the LINK's, whether or not the document is Verified.
        let record = snapshot_record(&store, record_id);
        assert_eq!(record.clinic_id.as_deref(), Some(clinic.clinic_id.as_str()));
        assert_eq!(
            record.clinic_name.as_deref(),
            Some(clinic.clinic_name.as_str())
        );
        assert_eq!(
            record.verified_clinic_name.as_deref(),
            Some(clinic.clinic_name.as_str())
        );
        assert_eq!(record.signature_key_revoked, None);

        // Nothing in the app marks a key Revoked yet (the key refresh is not built), so the stored
        // status is set directly: the document loses Verified, says why, and is still the clinic's.
        set_signing_key_status(&store, record_id, KeyStatus::Revoked);
        let record = snapshot_record(&store, record_id);
        assert_eq!(record.verified_clinic_name, None);
        assert_eq!(record.signature_key_revoked, Some(true));
        assert_eq!(
            record.clinic_name.as_deref(),
            Some(clinic.clinic_name.as_str())
        );

        // Only the signing key's own entry counts: another key revoked changes nothing.
        set_signing_key_status(&store, record_id, KeyStatus::Active);
        store.session().as_mut().unwrap().manifest.portal_links[0]
            .clinic
            .as_mut()
            .unwrap()
            .clinic_keys
            .push(crate::portal_link::ClinicKey {
                kid: "FAKE-other-key".into(),
                spki: String::new(),
                status: KeyStatus::Revoked,
            });
        let record = snapshot_record(&store, record_id);
        assert_eq!(
            record.verified_clinic_name.as_deref(),
            Some(clinic.clinic_name.as_str())
        );
        assert_eq!(record.signature_key_revoked, None);

        // A signing key the list does not hold is not Verified, and not "revoked" either.
        store.session().as_mut().unwrap().manifest.portal_links[0]
            .clinic
            .as_mut()
            .unwrap()
            .clinic_keys
            .retain(|k| k.kid == "FAKE-other-key");
        let record = snapshot_record(&store, record_id);
        assert_eq!(record.verified_clinic_name, None);
        assert_eq!(record.signature_key_revoked, None);
        assert_eq!(
            record.clinic_name.as_deref(),
            Some(clinic.clinic_name.as_str())
        );
    }

    #[test]
    fn a_delivered_record_shows_the_host_of_the_portal_it_came_through() {
        let (_temp, store, link, record_id) = vault_with_pair_original();
        let record = snapshot_record(&store, record_id);
        assert_eq!(
            record.portal_host,
            crate::portal_link::display_host(&link.portal_base)
        );
        assert!(record.portal_host.is_some());

        // The link's own address, as it is now: host only, with a port that is not 443.
        store.session().as_mut().unwrap().manifest.portal_links[0].portal_base =
            "https://portal.fake-clinic.example:8443/mycarlos".into();
        let record = snapshot_record(&store, record_id);
        assert_eq!(
            record.portal_host.as_deref(),
            Some("portal.fake-clinic.example:8443")
        );

        // A link the patient stopped checking keeps its address for the documents it holds.
        store.session().as_mut().unwrap().manifest.portal_links[0].stopped_at_ms = Some(1);
        let record = snapshot_record(&store, record_id);
        assert_eq!(
            record.portal_host.as_deref(),
            Some("portal.fake-clinic.example:8443")
        );
    }

    #[test]
    fn a_manual_import_and_a_handover_record_show_no_portal_address() {
        let (_temp, store, link, record_id) = vault_with_pair_original();
        // A handover's record: even with a link of this vault to the same clinic, that link's
        // address is not where this document came through.
        let manifest = carried_manifest(&store, &link, record_id);
        let carried = manifest.records.iter().find(|r| r.id == record_id).unwrap();
        assert!(carried.carried.is_some());
        assert_eq!(portal_host(carried, std::slice::from_ref(&link)), None);
        // A record with no clinic evidence at all is a manual import.
        let mut manual = carried.clone();
        manual.carried = None;
        assert_eq!(portal_host(&manual, std::slice::from_ref(&link)), None);
        // And a delivery whose link is not in the list gives nothing.
        let delivered = store
            .session()
            .as_ref()
            .unwrap()
            .manifest
            .records
            .iter()
            .find(|r| r.id == record_id)
            .unwrap()
            .clone();
        assert!(portal_host(&delivered, std::slice::from_ref(&link)).is_some());
        assert_eq!(portal_host(&delivered, &[]), None);
    }

    /// Ben's rule (#88): a document verified on arrival stays "Verified · From <clinic>" after the
    /// clinic is unlinked, unless the clinic revoked its signing key. There is no machinery for
    /// that because the case cannot arise: a link with a filed document cannot be removed, and
    /// Verified is read from that link's key list. This pins both. Any change that allows such a
    /// removal (or a "Stop checking" that drops the key list) must keep Verified for documents
    /// verified at arrival (THREAT_MODEL, DEL-08).
    #[test]
    fn a_link_with_a_filed_document_cannot_be_removed_so_the_document_stays_verified() {
        let (_temp, store, link, record_id) = vault_with_pair_original();
        let clinic_name = link.clinic.as_ref().unwrap().clinic_name.clone();
        let session = store.portal_link_ticket();
        assert!(matches!(
            store.remove_portal_link(link.id, session),
            Err(VaultError::Invalid)
        ));
        let snapshot = store.snapshot().unwrap();
        assert!(snapshot.portal_links.iter().any(|l| l.id == link.id));
        let record = snapshot.records.iter().find(|r| r.id == record_id).unwrap();
        assert_eq!(
            record.verified_clinic_name.as_deref(),
            Some(clinic_name.as_str())
        );
        assert_eq!(record.clinic_name.as_deref(), Some(clinic_name.as_str()));
        assert_eq!(record.signature_key_revoked, None);
    }

    #[test]
    fn a_carried_record_is_revoked_when_any_link_to_its_clinic_lists_the_key_revoked() {
        let (_temp, store, link, record_id) = vault_with_pair_original();
        let manifest = carried_manifest(&store, &link, record_id);
        let record = manifest.records.iter().find(|r| r.id == record_id).unwrap();
        let view = |links: &[StoredLink]| {
            clinic_view(record, links).map(|v| (v.id, v.name, v.key_revoked))
        };
        let clinic = link.clinic.clone().unwrap();
        let mut revoked = link.clone();
        revoked.id = Uuid::new_v4();
        for key in &mut revoked.clinic.as_mut().unwrap().clinic_keys {
            key.status = KeyStatus::Revoked;
        }
        // One link that holds the key Active: Verified and named.
        assert_eq!(
            view(std::slice::from_ref(&link)),
            Some((clinic.clinic_id.clone(), clinic.clinic_name.clone(), false))
        );
        assert!(verified_clinic(record, std::slice::from_ref(&link)).is_some());
        // One that holds it Revoked: named, revoked, not Verified.
        assert_eq!(
            view(std::slice::from_ref(&revoked)),
            Some((clinic.clinic_id.clone(), clinic.clinic_name.clone(), true))
        );
        assert_eq!(
            verified_clinic(record, std::slice::from_ref(&revoked)),
            None
        );
        // Two links to the same clinic that disagree: revoked wins, in either order.
        for links in [
            vec![link.clone(), revoked.clone()],
            vec![revoked.clone(), link.clone()],
        ] {
            assert_eq!(view(&links).map(|v| v.2), Some(true));
            assert_eq!(verified_clinic(record, &links), None);
        }
        // No link to that clinic, another clinic, or a link that holds no such key: no clinic here.
        assert_eq!(view(&[]), None);
        let mut other = link.clone();
        other.clinic.as_mut().unwrap().clinic_id = "FAKE-other-clinic".into();
        assert_eq!(view(std::slice::from_ref(&other)), None);
        let mut without_key = link.clone();
        without_key.clinic.as_mut().unwrap().clinic_keys.clear();
        assert_eq!(view(std::slice::from_ref(&without_key)), None);
    }

    #[test]
    fn a_carried_aid_and_date_show_only_through_a_linked_clinic_that_holds_the_key() {
        let (_temp, store, link, record_id) = with_aid();
        let shown = |store: &VaultStore| {
            let snapshot = store.snapshot().unwrap();
            let record = snapshot.records.iter().find(|r| r.id == record_id).unwrap();
            (
                record.clinic_service_date.clone(),
                record.reading_aid.is_some(),
                record.verified_clinic_name.clone(),
            )
        };
        let filed = shown(&store);
        assert!(filed.0.is_some() && filed.1 && filed.2.is_some());
        let carried = carried_manifest(&store, &link, record_id);
        store
            .mutate_recorded(|m, _| {
                *m = carried.clone();
                m.format_version = VAULT_FORMAT;
                Ok(())
            })
            .unwrap();
        // Carried, with no link here: the evidence is in the manifest and nowhere in the
        // interface. A handover file's author could have made a consistent aid and date.
        assert_eq!(shown(&store), (None, false, None));
        // A link to a clinic that holds the key as active key brings the first back, and with
        // them what the clinic signed; one whose key is revoked does not.
        let mut revoked = link.clone();
        for key in &mut revoked.clinic.as_mut().unwrap().clinic_keys {
            key.status = KeyStatus::Revoked;
        }
        store
            .mutate_recorded(|m, _| {
                m.portal_links.push(revoked.clone());
                Ok(())
            })
            .unwrap();
        assert_eq!(shown(&store), (None, false, None));
        store
            .mutate_recorded(|m, _| {
                m.portal_links.clear();
                m.portal_links.push(link.clone());
                Ok(())
            })
            .unwrap();
        assert_eq!(shown(&store), filed);
        let store = restart(store);
        assert_eq!(shown(&store), filed);
    }

    /// The re-link upgrade (#360 PR 6, design section 7). A record that came in a handover
    /// file stands at level 1 (what the file says, with its time; this vault has not checked it) until a link of
    /// this vault to the same clinic holds the signing key as an active key; then it is level 2
    /// ("verified with the clinic", with its aid and date), and unlinking returns it to level 1.
    /// Nothing about the file itself (its package, its person) ever authorises the step: only
    /// the clinic's id and a key of its that is active.
    #[test]
    fn a_carried_record_moves_from_the_files_claim_to_verified_only_through_a_link_of_this_vault_to_that_clinic(
    ) {
        let (_temp, store, link, record_id) = with_aid();
        let level = |store: &VaultStore| {
            let snapshot = store.snapshot().unwrap();
            let record = snapshot.records.iter().find(|r| r.id == record_id).unwrap();
            (
                record.file_says_checked_at_ms,
                record.verified_clinic_name.clone(),
                record.reading_aid.is_some(),
                record.clinic_service_date.is_some(),
            )
        };
        let clinic_name = link.clinic.as_ref().unwrap().clinic_name.clone();
        let carried = carried_manifest(&store, &link, record_id);
        let checked_at = carried
            .records
            .iter()
            .find(|r| r.id == record_id)
            .and_then(|r| r.carried.as_ref())
            .map(|c| c.delivery.checked_at_ms)
            .unwrap();
        // Filed here: a delivery of this vault's own, so level 2 and no level 1.
        assert_eq!(level(&store), (None, Some(clinic_name.clone()), true, true));
        store
            .mutate_recorded(|m, _| {
                *m = carried.clone();
                m.format_version = VAULT_FORMAT;
                Ok(())
            })
            .unwrap();
        // Carried, with no link: level 1, with the time the source device checked it, and no
        // aid or date: those wait for the clinic's key.
        assert_eq!(level(&store), (Some(checked_at), None, false, false));
        // Linked to another clinic, or to the same clinic with the key revoked, or to a link
        // not yet set up: still level 1.
        let mut other = link.clone();
        other.clinic.as_mut().unwrap().clinic_id = "FAKE-other-clinic".into();
        let mut revoked = link.clone();
        for key in &mut revoked.clinic.as_mut().unwrap().clinic_keys {
            key.status = KeyStatus::Revoked;
        }
        let mut unfinished = link.clone();
        unfinished.clinic = None;
        // The same clinic id with keys of other ids: whoever wrote the file could have named
        // the clinic and invented its keys; a link of this vault that does not hold the
        // signing key proves nothing for it.
        let mut other_keys = link.clone();
        for key in &mut other_keys.clinic.as_mut().unwrap().clinic_keys {
            key.kid = format!("FAKE-other-{}", key.kid);
        }
        {
            // (A link with keys of other ids is not a link this vault can hold, so the rule is
            // asked directly.)
            let record = carried.records.iter().find(|r| r.id == record_id).unwrap();
            assert_eq!(verified_clinic(record, &[other_keys]), None);
        }
        for not_yet in [other, revoked, unfinished] {
            store
                .mutate_recorded(|m, _| {
                    m.portal_links = vec![not_yet.clone()];
                    Ok(())
                })
                .unwrap();
            assert_eq!(level(&store), (Some(checked_at), None, false, false));
        }
        // Linked to the same clinic, holding the signing key as an active key: level 2, with
        // what the clinic signed, and level 1 is gone.
        store
            .mutate_recorded(|m, _| {
                m.portal_links = vec![link.clone()];
                Ok(())
            })
            .unwrap();
        assert_eq!(level(&store), (None, Some(clinic_name.clone()), true, true));
        let store = restart(store);
        assert_eq!(level(&store), (None, Some(clinic_name.clone()), true, true));
        // Disconnecting the link takes the trust with it: the evidence is still there.
        store
            .mutate_recorded(|m, _| {
                m.portal_links.clear();
                Ok(())
            })
            .unwrap();
        assert_eq!(level(&store), (Some(checked_at), None, false, false));
    }

    #[test]
    fn a_carried_record_never_owes_a_receipt_and_never_has_one_sent() {
        let (_temp, store, link, record_id) = vault_with_readable_pair_original();
        // Filed here, its receipt is owed.
        let owed = store
            .pending_receipts(&link, store.portal_link_ticket())
            .unwrap();
        assert_eq!(owed.len(), 1);
        let carried = carried_manifest(&store, &link, record_id);
        assert!(carried.records[0]
            .carried
            .as_ref()
            .unwrap()
            .delivery
            .receipt_outcome
            .is_none());
        store
            .mutate_recorded(|m, _| {
                *m = carried.clone();
                // The clinic's link is in this vault too (linked later, or the same device).
                m.portal_links.push(link.clone());
                m.format_version = VAULT_FORMAT;
                Ok(())
            })
            .unwrap();
        let store = restart(store);
        let after = store
            .pending_receipts(&link, store.portal_link_ticket())
            .unwrap();
        assert!(after.is_empty());
    }

    #[test]
    fn two_records_never_carry_one_delivery() {
        let (_temp, store, link, record_id) = with_aid();
        let mut manifest = carried_manifest(&store, &link, record_id);
        assert!(structure_ok(&manifest));
        // A second record of the vault with the same carried delivery is refused.
        let mut twin = manifest.records[0].clone();
        twin.id = Uuid::new_v4();
        twin.object_name = format!("{}.mcobj", Uuid::new_v4());
        twin.original_pdf.as_mut().unwrap().id = Uuid::new_v4();
        twin.original_pdf.as_mut().unwrap().object_name = format!("{}.mcobj", Uuid::new_v4());
        manifest.records.push(twin);
        assert!(!structure_ok(&manifest));
    }

    #[test]
    fn profile_handover_fields_need_the_new_format_and_the_right_profile() {
        let (_temp, store, _, _) = vault_with_pair_original();
        let base = store.session().as_ref().unwrap().manifest.clone();
        let id = base.vault_id;
        let hidden = Hidden {
            at_ms: 5,
            reason: HiddenReason::Patient,
        };
        let from = ImportedFrom {
            package_id: Uuid::new_v4(),
            at_ms: 6,
        };
        let entry = |event: HistoryEvent| ImportedHistoryEntry {
            at_ms: 7,
            event,
            record_id: Some(Uuid::new_v4()),
            name: Some("FAKE Letter".into()),
            old_name: None,
            how: Some("picked".into()),
            hash: "a".repeat(64),
            prev: "b".repeat(64),
        };
        // Two profiles, so one can be hidden and someone stays visible.
        let mut two = base.clone();
        two.profiles.push(PatientProfile {
            id: Uuid::new_v4(),
            display_name: "FAKE Second".into(),
            created_at_ms: 2,
            full_name: None,
            birth_date: None,
            previous_full_names: None,
            hidden: None,
            imported_from: None,
            imported_history: None,
        });
        assert!(structure_ok(&two));
        // The profile added above; the vault may already hold Shared with me before it.
        let last = two.profiles.len() - 1;
        let ok = |change: &dyn Fn(&mut Manifest)| {
            let mut changed = two.clone();
            change(&mut changed);
            structure_ok(&changed)
        };
        // `hidden` has a format of its own, after the handover's (PR 7): refused below it, the
        // handover's format included, so no build that does not honour it reads a hidden
        // person and lists them; accepted at it.
        for format in [
            MANIFEST_FORMAT_PROFILE_HANDOVER - 1,
            MANIFEST_FORMAT_PROFILE_HANDOVER,
        ] {
            assert!(!ok(&|m| {
                m.format_version = format;
                m.profiles[last].hidden = Some(hidden);
            }));
        }
        assert!(ok(&|m| {
            m.format_version = MANIFEST_FORMAT_HIDDEN_PROFILES;
            m.profiles[last].hidden = Some(hidden);
        }));
        // The rule itself is in place for the format that will hold it: a person hidden by the
        // patient, on an ordinary profile, is fine there; never as damaged, never Shared.
        let ordinary = |hidden: Option<Hidden>| {
            let mut profile = two.profiles[last].clone();
            profile.hidden = hidden;
            profile
        };
        assert!(valid_handover_fields_from(
            &ordinary(Some(hidden)),
            20,
            id,
            Some(20)
        ));
        assert!(!valid_handover_fields_from(
            &ordinary(Some(hidden)),
            19,
            id,
            Some(20)
        ));
        assert!(valid_handover_fields(
            &ordinary(Some(hidden)),
            VAULT_FORMAT,
            id
        ));
        assert!(!valid_handover_fields(
            &ordinary(Some(hidden)),
            MANIFEST_FORMAT_PROFILE_HANDOVER,
            id
        ));
        assert!(!valid_handover_fields_from(
            &ordinary(Some(Hidden {
                at_ms: 5,
                reason: HiddenReason::Damaged
            })),
            20,
            id,
            Some(20)
        ));
        // Each other field, in the new format, on an ordinary profile.
        assert!(ok(&|m| m.profiles[last].imported_from = Some(from.clone())));
        assert!(ok(&|m| {
            m.profiles[last].imported_from = Some(from.clone());
            m.profiles[last].imported_history = Some(vec![entry(HistoryEvent::Imported)]);
        }));
        // Each one refused below the format that holds it.
        for (name, set) in [
            (
                "hidden",
                (&|p: &mut PatientProfile| p.hidden = Some(hidden)) as &dyn Fn(&mut PatientProfile),
            ),
            ("from", &|p: &mut PatientProfile| {
                p.imported_from = Some(from.clone())
            }),
        ] {
            assert!(
                !ok(&|m| {
                    m.format_version = MANIFEST_FORMAT_PROFILE_HANDOVER - 1;
                    set(&mut m.profiles[last]);
                }),
                "{name}"
            );
        }
        // The last visible person cannot be hidden, and Shared with me never is.
        assert!(!ok(&|m| m
            .profiles
            .iter_mut()
            .for_each(|p| p.hidden = Some(hidden))));
        let shared = shared_profile_id(id);
        let shared_at = two.profiles.iter().position(|p| p.id == shared);
        let make_shared = |m: &mut Manifest| -> usize {
            shared_at.unwrap_or_else(|| {
                m.profiles[last].id = shared;
                last
            })
        };
        assert!(ok(&|m| {
            make_shared(m);
        }));
        assert!(!ok(&|m| {
            let at = make_shared(m);
            m.profiles[at].hidden = Some(hidden);
        }));
        assert!(!ok(&|m| {
            let at = make_shared(m);
            m.profiles[at].imported_from = Some(from.clone());
        }));
        // A person is hidden by the patient, never as a damaged file.
        assert!(!ok(&|m| m.profiles[last].hidden = Some(Hidden {
            at_ms: 5,
            reason: HiddenReason::Damaged
        })));
        // One file makes one profile.
        assert!(!ok(&|m| {
            m.profiles[0].imported_from = Some(from.clone());
            m.profiles[last].imported_from = Some(from.clone());
        }));
        // The old history: only with its file, nonempty, bounded, record-level events only.
        let with = |history: Vec<ImportedHistoryEntry>, file: bool| {
            ok(&|m| {
                m.profiles[last].imported_from = file.then(|| from.clone());
                m.profiles[last].imported_history = Some(history.clone());
            })
        };
        assert!(with(vec![entry(HistoryEvent::Moved)], true));
        assert!(!with(vec![entry(HistoryEvent::Imported)], false));
        assert!(!with(vec![], true));
        assert!(!with(vec![entry(HistoryEvent::Unlocked)], true));
        assert!(!with(vec![entry(HistoryEvent::BackupSaved)], true));
        assert!(!with(
            vec![entry(HistoryEvent::Imported); MAX_IMPORTED_HISTORY + 1],
            true
        ));
        assert!(with(
            vec![entry(HistoryEvent::Imported); MAX_IMPORTED_HISTORY],
            true
        ));
        // A document's name may be as long as a record name is (240), longer than a person's.
        let mut long = entry(HistoryEvent::Renamed);
        long.name = Some("x".repeat(240));
        assert!(with(vec![long], true));
        let mut too_long = entry(HistoryEvent::Renamed);
        too_long.name = Some("x".repeat(241));
        assert!(!with(vec![too_long], true));
        // Across every imported profile there is a cap too.
        let many = |profiles: usize, each: usize| {
            ok(&|m| {
                while m.profiles.len() < profiles + 1 {
                    let mut extra = m.profiles[last].clone();
                    extra.id = Uuid::new_v4();
                    extra.display_name = format!("FAKE Extra {}", m.profiles.len());
                    m.profiles.push(extra);
                }
                for (n, profile) in m
                    .profiles
                    .iter_mut()
                    .filter(|p| p.id != shared)
                    .enumerate()
                    .take(profiles)
                {
                    profile.imported_from = Some(ImportedFrom {
                        package_id: Uuid::from_u128(n as u128 + 1),
                        at_ms: 6,
                    });
                    profile.imported_history = Some(vec![entry(HistoryEvent::Imported); each]);
                }
            })
        };
        assert!(many(10, MAX_IMPORTED_HISTORY));
        assert!(!many(11, MAX_IMPORTED_HISTORY));
        let mut bad = entry(HistoryEvent::Renamed);
        bad.hash = "short".into();
        assert!(!with(vec![bad], true));
        let mut bad = entry(HistoryEvent::Renamed);
        bad.name = Some(" padded ".into());
        assert!(!with(vec![bad], true));
        let mut bad = entry(HistoryEvent::Renamed);
        bad.how = Some("a b".into());
        assert!(!with(vec![bad], true));
    }

    #[test]
    fn a_profile_that_uses_none_of_the_new_fields_writes_none_of_them() {
        let (_temp, store, _, _) = vault_with_pair_original();
        let manifest = store.session().as_ref().unwrap().manifest.clone();
        let json = serde_json::to_string(&manifest.profiles).unwrap();
        for field in ["hidden", "importedFrom", "importedHistory"] {
            assert!(!json.contains(field), "{field}");
        }
        assert!(!serde_json::to_string(&manifest.records)
            .unwrap()
            .contains("carried"));
        for event in [
            (HistoryEvent::ProfileExported, "profileExported"),
            (HistoryEvent::ProfileHidden, "profileHidden"),
            (HistoryEvent::ProfileRestored, "profileRestored"),
            (HistoryEvent::ProfileImported, "profileImported"),
        ] {
            assert_eq!(
                serde_json::to_string(&event.0).unwrap(),
                format!("\"{}\"", event.1)
            );
        }
    }

    // ---- filing a delivery, and what keeps it honest (the gaps of check_and_file_delivery,
    //      commit_delivery_controlled and valid_custody) ----
    //
    // The signed-PDF step of `check_and_file_delivery` (`signed_pdf_helper::verify`) needs the real
    // built helper executable: a unit-test binary does not dispatch its requests. The checks AFTER
    // it (the verdict's kid, patient, clinic, recipient and document comparisons, and the commit it
    // ends in) are therefore only reached by the ignored helper tests, and are not claimed here. What
    // is tested directly: every refusal and cancellation BEFORE the helper, the filing itself
    // (`commit_delivery_controlled`, with the same inputs the production path gives it), and the
    // custody the vault re-checks every time it reads its manifest (`valid_custody`).

    use std::sync::atomic::{AtomicUsize, Ordering};

    /// A vault holding the checked-in FAKE delivery's link, and that delivery's pieces.
    fn filing_setup() -> (
        tempfile::TempDir,
        VaultStore,
        StoredLink,
        wire::Outer,
        Vec<u8>,
    ) {
        let (temp, store, _, _) = setup(false);
        let (link, outer, sealed, _) = fixture_package();
        add_link(&store, &link);
        (temp, store, link, outer, sealed)
    }

    fn file_count(dir: &std::path::Path) -> usize {
        fs::read_dir(dir)
            .map(|entries| entries.count())
            .unwrap_or(0)
    }

    fn filed_events(store: &VaultStore) -> usize {
        crate::vault::history_events_for_test(store)
            .iter()
            .filter(|e| e.event == HistoryEvent::DeliveryFiled)
            .count()
    }

    /// What a failed or cancelled filing must leave: no record, no history, no object kept, no stage.
    struct Baseline {
        objects: usize,
        history: usize,
    }

    fn baseline(store: &VaultStore) -> Baseline {
        Baseline {
            objects: file_count(&store.root.join("objects")),
            history: crate::vault::history_events_for_test(store).len(),
        }
    }

    fn assert_nothing_filed(store: &VaultStore, before: &Baseline, what: &str) {
        assert!(store.snapshot().unwrap().records.is_empty(), "{what}");
        assert_eq!(filed_events(store), 0, "{what}");
        assert_eq!(
            file_count(&store.root.join("objects")),
            before.objects,
            "{what}: an object was left behind"
        );
        assert_eq!(
            crate::vault::history_events_for_test(store).len(),
            before.history,
            "{what}: a history entry was left"
        );
        assert_eq!(
            file_count(&store.root.join("staging")),
            0,
            "{what}: a stage was left"
        );
    }

    struct FailAt;
    impl FailAt {
        fn boundary(name: &'static [&'static str]) -> FailAt {
            FAIL_AT_TEST_BOUNDARY.set(name);
            FailAt
        }
    }
    impl Drop for FailAt {
        fn drop(&mut self) {
            FAIL_AT_TEST_BOUNDARY.set(&[]);
        }
    }

    // ---- check_and_file_delivery: what it refuses and when it stops, before the helper ----

    #[test]
    fn should_refuse_a_delivery_that_its_own_checks_reject_and_remember_only_what_is_the_clinics_fault(
    ) {
        let (_temp, store, link, outer, sealed) = filing_setup();
        let session = store.portal_link_ticket();
        let run = |outer: &wire::Outer, sealed: &[u8]| {
            store.check_and_file_delivery(outer, sealed, &link, session, &|| false)
        };
        // Bytes that do not match the listing: maybe a damaged download, never held against the clinic.
        let mut damaged = sealed.clone();
        damaged[0] ^= 1;
        assert!(matches!(
            run(&outer, &damaged),
            Err(Received::Refused { definite: false })
        ));
        // A copy for another account or another device, and one of a kind this build does not open
        // as an original, fail their checks for good.
        let mut other_account = outer.clone();
        other_account.recipient_id = "A".repeat(24);
        assert!(matches!(
            run(&other_account, &sealed),
            Err(Received::Refused { definite: true })
        ));
        let mut other_device = outer.clone();
        other_device.device_key_id = "A".repeat(43);
        assert!(matches!(
            run(&other_device, &sealed),
            Err(Received::Refused { definite: true })
        ));
        let mut aid = outer.clone();
        aid.kind = Some("reading-aid/1".into());
        assert!(matches!(
            run(&aid, &sealed),
            Err(Received::Refused { definite: true })
        ));
        // The checked-in delivery expired on 26 Oct 2026 (its reference clock is earlier): an
        // expired copy is the clinic's, a definite refusal, and nothing is filed.
        assert!(matches!(
            run(&outer, &sealed),
            Err(Received::Refused { definite: true })
        ));
        assert!(store.snapshot().unwrap().records.is_empty());
    }

    #[test]
    fn should_stop_at_each_check_when_cancelled_and_never_when_the_session_ended_meanwhile() {
        let (_temp, store, link, outer, sealed) = filing_setup();
        let session = store.portal_link_ticket();
        // The n-th question "has it been stopped?" is the first to say yes: before anything, after
        // the other links were read, and after the package was opened (here refused as expired).
        for stopped_at in 0..=2 {
            let asked = AtomicUsize::new(0);
            let result = store.check_and_file_delivery(&outer, &sealed, &link, session, &|| {
                asked.fetch_add(1, Ordering::SeqCst) >= stopped_at
            });
            assert!(
                matches!(result, Err(Received::Failed(VaultError::Cancelled))),
                "stopped at question {stopped_at}"
            );
        }
        // A session that ended (a lock and an unlock) cancels, whatever the package says.
        store.lock();
        store.unlock(PASSWORD).unwrap();
        let result = store.check_and_file_delivery(&outer, &sealed, &link, session, &|| false);
        assert!(matches!(
            result,
            Err(Received::Failed(VaultError::Cancelled))
        ));
        assert!(store.snapshot().unwrap().records.is_empty());
    }

    #[test]
    fn should_say_a_filing_refusal_is_the_documents_own_and_any_other_failure_is_not() {
        assert!(matches!(
            Received::from(VaultError::PickupRefused),
            Received::Refused { definite: true }
        ));
        for error in [
            VaultError::Cancelled,
            VaultError::Locked,
            VaultError::RecoveryMode,
            VaultError::Storage,
            VaultError::Invalid,
        ] {
            assert!(matches!(Received::from(error), Received::Failed(_)));
        }
    }

    // ---- commit_delivery_controlled: filing, and what stops it ----

    #[test]
    fn a_restored_vault_recreates_staging_for_clinic_filing() {
        let (_temp, store, link, outer, _) = filing_setup();
        let mut backup = Vec::new();
        store.backup(&mut backup, 6_000).unwrap();
        store.lock();
        store
            .restore(
                std::io::Cursor::new(backup),
                crate::vault::RestoreCredential::Passphrase(PASSWORD),
                true,
            )
            .unwrap();
        store.unlock(PASSWORD).unwrap();
        assert!(!store.root.join("staging").exists());
        let (_, _, opened, checked) = signed_delivery();
        let session = store.portal_link_ticket();
        let (id, added) = store
            .commit_delivery(&outer, opened, &link, &checked, crate::now_ms(), session)
            .unwrap();
        assert!(added);
        assert_eq!(store.snapshot().unwrap().records[0].id, id);
        assert!(store.root.join("staging").is_dir());
    }

    #[test]
    fn should_file_a_verified_delivery_once_with_its_receipt_and_history() {
        let (_temp, store, link, outer, _) = filing_setup();
        let (_, _, opened, checked) = signed_delivery();
        let session = store.portal_link_ticket();
        let (id, added) = store
            .commit_delivery(&outer, opened, &link, &checked, crate::now_ms(), session)
            .unwrap();
        assert!(added);
        let snapshot = store.snapshot().unwrap();
        assert_eq!(snapshot.records.len(), 1);
        assert_eq!(snapshot.records[0].id, id);
        assert_eq!(filed_events(&store), 1);
        // One receipt is owed to the portal, and it is the vault's own, not the portal's.
        let pending = store.pending_receipts(&link, session).unwrap();
        assert_eq!(pending.len(), 1);
        // Listed again (the confirmation did not reach the portal): the same record, nothing new.
        let (_, _, again, _) = signed_delivery();
        assert_eq!(
            store
                .commit_delivery(&outer, again, &link, &checked, crate::now_ms(), session)
                .unwrap(),
            (id, false)
        );
        assert_eq!(filed_events(&store), 1);
        assert_eq!(store.snapshot().unwrap().records.len(), 1);
        // The same delivery id with other bytes is refused: it is not the one already filed.
        let (_, _, other, _) = signed_delivery();
        let mut changed = outer.clone();
        changed.ciphertext_sha256 = "0".repeat(64);
        assert!(matches!(
            store.commit_delivery(&changed, other, &link, &checked, crate::now_ms(), session),
            Err(VaultError::PickupRefused)
        ));
        assert_eq!(store.snapshot().unwrap().records.len(), 1);
    }

    #[test]
    fn should_refuse_to_file_when_stopped_locked_read_only_or_for_a_link_the_vault_lacks() {
        // Stopped before anything, and with a session that has moved on.
        let (_temp, store, link, outer, _) = filing_setup();
        let before = baseline(&store);
        let (_, _, opened, checked) = signed_delivery();
        let session = store.portal_link_ticket();
        assert!(matches!(
            store.commit_delivery_controlled(
                &outer,
                opened,
                &link,
                &checked,
                crate::now_ms(),
                session,
                &|| true
            ),
            Err(VaultError::Cancelled)
        ));
        let (_, _, opened, checked) = signed_delivery();
        assert!(matches!(
            store.commit_delivery(
                &outer,
                opened,
                &link,
                &checked,
                crate::now_ms(),
                session.wrapping_add(1)
            ),
            Err(VaultError::Cancelled)
        ));
        assert_nothing_filed(&store, &before, "stopped or stale");
        // A link the vault does not hold: not this device's to file for.
        let (_, _, opened, checked) = signed_delivery();
        let mut stranger = link.clone();
        stranger.id = Uuid::new_v4();
        assert!(matches!(
            store.commit_delivery(
                &outer,
                opened,
                &stranger,
                &checked,
                crate::now_ms(),
                session
            ),
            Err(VaultError::Invalid)
        ));
        assert_nothing_filed(&store, &before, "unknown link");
        // A vault left read-only by a failed write files nothing.
        store.session().as_mut().unwrap().recovery = Some(RecoveryReason::WriteFailed);
        let (_, _, opened, checked) = signed_delivery();
        assert!(matches!(
            store.commit_delivery(&outer, opened, &link, &checked, crate::now_ms(), session),
            Err(VaultError::RecoveryMode)
        ));
        // A locked vault likewise.
        store.lock();
        let (_, _, opened, checked) = signed_delivery();
        assert!(matches!(
            store.commit_delivery(&outer, opened, &link, &checked, crate::now_ms(), session),
            Err(VaultError::Locked)
        ));
    }

    #[test]
    fn should_leave_nothing_when_filing_is_stopped_at_any_point() {
        // Each run on its own vault, stopped at the n-th question "should it stop?". Whenever the
        // answer cuts the filing short, nothing of it is left; when n is past the last question it
        // files normally. At least four distinct stopping points must exist.
        let mut stopped_points = 0;
        for stopped_at in 0..16 {
            let (_temp, store, link, outer, _) = filing_setup();
            let before = baseline(&store);
            let (_, _, opened, checked) = signed_delivery();
            let session = store.portal_link_ticket();
            let asked = AtomicUsize::new(0);
            let result = store.commit_delivery_controlled(
                &outer,
                opened,
                &link,
                &checked,
                crate::now_ms(),
                session,
                &|| asked.fetch_add(1, Ordering::SeqCst) >= stopped_at,
            );
            match result {
                Err(VaultError::Cancelled) => {
                    stopped_points += 1;
                    assert_nothing_filed(
                        &store,
                        &before,
                        &format!("stopped at question {stopped_at}"),
                    );
                }
                Ok((_, true)) => {
                    assert_eq!(store.snapshot().unwrap().records.len(), 1);
                    assert_eq!(filed_events(&store), 1);
                }
                other => panic!("stopped at {stopped_at}: {other:?}"),
            }
        }
        assert!(stopped_points >= 4, "only {stopped_points} stopping points");
    }

    #[test]
    fn should_refuse_a_delivery_whose_original_does_not_match_its_manifest_and_leave_nothing() {
        for (what, edit) in [
            (
                "hash",
                Box::new(|o: &mut wire::Opened| o.manifest.document.sha256 = "0".repeat(64))
                    as Box<dyn Fn(&mut wire::Opened)>,
            ),
            (
                "size",
                Box::new(|o: &mut wire::Opened| o.manifest.document.size += 1),
            ),
        ] {
            let (_temp, store, link, outer, _) = filing_setup();
            let before = baseline(&store);
            let (_, _, mut opened, checked) = signed_delivery();
            edit(&mut opened);
            let session = store.portal_link_ticket();
            let result =
                store.commit_delivery(&outer, opened, &link, &checked, crate::now_ms(), session);
            assert!(matches!(result, Err(VaultError::PickupRefused)), "{what}");
            // The document's own refusal is a definite one for the caller.
            assert!(matches!(
                Received::from(VaultError::PickupRefused),
                Received::Refused { definite: true }
            ));
            assert_nothing_filed(&store, &before, what);
        }
    }

    #[test]
    fn should_recover_from_a_failure_between_the_steps_of_filing() {
        // Before the custody commit: the objects and history written so far are removed, nothing is
        // filed, and the same delivery files cleanly afterwards.
        let boundaries: [&'static [&'static str]; 2] = [
            &["delivery.after-object-publication"],
            &["delivery.before-custody-commit"],
        ];
        for boundary in boundaries {
            let (_temp, store, link, outer, _) = filing_setup();
            let before = baseline(&store);
            let session = store.portal_link_ticket();
            {
                let _fail = FailAt::boundary(boundary);
                let (_, _, opened, checked) = signed_delivery();
                assert!(store
                    .commit_delivery(&outer, opened, &link, &checked, crate::now_ms(), session)
                    .is_err());
            }
            assert_nothing_filed(&store, &before, boundary[0]);
            let (_, _, opened, checked) = signed_delivery();
            let (_, added) = store
                .commit_delivery(&outer, opened, &link, &checked, crate::now_ms(), session)
                .unwrap();
            assert!(added, "{}", boundary[0]);
            assert_eq!(filed_events(&store), 1);
        }
        // The second copy of the manifest not written: the first is the filing. The vault is
        // read-only until restart, nothing is deleted, and after the restart the record is there and
        // the same delivery is the one already filed.
        let (_temp, store, link, outer, _) = filing_setup();
        let session = store.portal_link_ticket();
        {
            let _fail = FailAt::boundary(&["manifest.after-first-write"]);
            let (_, _, opened, checked) = signed_delivery();
            assert!(matches!(
                store.commit_delivery(&outer, opened, &link, &checked, crate::now_ms(), session),
                Err(VaultError::RecoveryMode)
            ));
        }
        let store = restart(store);
        let session = store.portal_link_ticket();
        assert_eq!(store.snapshot().unwrap().records.len(), 1);
        assert_eq!(filed_events(&store), 1);
        assert_eq!(store.pending_receipts(&link, session).unwrap().len(), 1);
        let (_, _, opened, checked) = signed_delivery();
        let (_, added) = store
            .commit_delivery(&outer, opened, &link, &checked, crate::now_ms(), session)
            .unwrap();
        assert!(!added, "the delivery is already filed");
        assert_eq!(store.snapshot().unwrap().records.len(), 1);
    }

    #[test]
    fn should_file_into_the_one_person_the_manifest_names_and_otherwise_into_shared_with_me() {
        let named = |store: &VaultStore| {
            let (_, _, opened, _) = signed_delivery();
            let patient = opened.manifest.patient.clone();
            let first = store.snapshot().unwrap().profiles[0].id;
            store
                .mutate_recorded(|m, _| {
                    m.profiles[0].full_name = Some(patient.name.clone());
                    m.profiles[0].birth_date = Some(patient.birth_date.clone());
                    Ok(())
                })
                .unwrap();
            first
        };
        let file = |store: &VaultStore, link: &StoredLink, outer: &wire::Outer| {
            let (_, _, opened, checked) = signed_delivery();
            let session = store.portal_link_ticket();
            let (id, _) = store
                .commit_delivery(outer, opened, link, &checked, crate::now_ms(), session)
                .unwrap();
            store
                .snapshot()
                .unwrap()
                .records
                .into_iter()
                .find(|r| r.id == id)
                .unwrap()
                .profile_id
        };
        // One person matches by name and birth date: the document goes to them.
        let (_temp, store, link, outer, _) = filing_setup();
        let person = named(&store);
        // `named` changed the manifest, not the link, so the link is still the stored one.
        assert_eq!(file(&store, &link, &outer), person);
        // Two people with the same name and birth date: not guessed, it goes to Shared with me.
        let (_temp, store, link, outer, _) = filing_setup();
        let first = named(&store);
        let (_, _, opened, _) = signed_delivery();
        let patient = opened.manifest.patient.clone();
        store
            .mutate_recorded(|m, _| {
                let mut twin = m.profiles[0].clone();
                twin.id = Uuid::new_v4();
                twin.display_name = "FAKE Twin".into();
                twin.full_name = Some(patient.name.clone());
                twin.birth_date = Some(patient.birth_date.clone());
                m.profiles.push(twin);
                Ok(())
            })
            .unwrap();
        let shared = shared_profile_id(store.open_vault_id().unwrap());
        let went = file(&store, &link, &outer);
        assert_eq!(went, shared);
        assert_ne!(went, first);
        // A link made for one person files only for them: a match among the others is not used.
        let (temp, store, _, _) = setup(false);
        let (mut link, outer, _, _) = fixture_package();
        let first = store.snapshot().unwrap().profiles[0].id;
        link.profile_id = Some(first);
        add_link(&store, &link);
        let (_, _, opened, _) = signed_delivery();
        let patient = opened.manifest.patient.clone();
        store
            .mutate_recorded(|m, _| {
                let mut other = m.profiles[0].clone();
                other.id = Uuid::new_v4();
                other.display_name = "FAKE Other".into();
                other.full_name = Some(patient.name.clone());
                other.birth_date = Some(patient.birth_date.clone());
                m.profiles.push(other);
                Ok(())
            })
            .unwrap();
        assert_eq!(
            file(&store, &link, &outer),
            shared_profile_id(store.open_vault_id().unwrap())
        );
        drop(temp);
    }

    // ---- valid_custody: what the vault re-checks every time it reads its manifest ----

    #[test]
    fn should_keep_only_custody_whose_every_part_agrees_with_the_link_the_original_and_the_receipt()
    {
        let (_temp, store, _, _) = setup(false);
        let (link, _, _) = add_signed_pending_delivery(&store);
        let (record, links) = {
            let guard = store.session();
            let manifest = &guard.as_ref().unwrap().manifest;
            (manifest.records[0].clone(), manifest.portal_links.clone())
        };
        assert!(valid_custody(&record, &links));
        // A record without delivery custody has nothing to check.
        let mut plain = record.clone();
        plain.delivery = None;
        assert!(valid_custody(&plain, &[]));
        let other = "B".repeat(43);
        // Re-signs the receipt with the device's own key after `edit`, so that only the edited
        // claim is wrong.
        let resign = |record: &mut StoredRecord, edit: &dyn Fn(&mut Receipt)| {
            let custody = record.delivery.as_mut().unwrap();
            let (payload, _) = wire::split_compact(&custody.receipt, 4096).unwrap();
            let mut claims: Receipt = serde_json::from_slice(&payload).unwrap();
            edit(&mut claims);
            custody.receipt = link.keys.sign(&serde_json::to_vec(&claims).unwrap());
        };
        type Edit<'a> = Box<dyn Fn(&mut StoredRecord, &mut Vec<StoredLink>) + 'a>;
        fn case<'a>(
            what: &'a str,
            edit: impl Fn(&mut StoredRecord, &mut Vec<StoredLink>) + 'a,
        ) -> (&'a str, Edit<'a>) {
            (what, Box::new(edit))
        }
        fn custody(r: &mut StoredRecord) -> &mut Custody {
            r.delivery.as_mut().unwrap()
        }
        let cases: Vec<(&str, Edit)> = vec![
            case("no link", |_, l| l.clear()),
            case("link not complete", |_, l| {
                l.iter_mut().for_each(|l| l.clinic = None)
            }),
            case("no original", |r, _| r.original_pdf = None),
            case("another recipient", |r, _| {
                custody(r).outer.recipient_id = "A".repeat(24)
            }),
            case("another device", |r, _| {
                custody(r).outer.device_key_id = other.clone()
            }),
            case("another clinic", |r, _| {
                custody(r).manifest.clinic_id = "FAKE other".into()
            }),
            case("manifest for another delivery", |r, _| {
                custody(r).manifest.delivery_id = Uuid::new_v4().to_string()
            }),
            case("manifest for another recipient", |r, _| {
                custody(r).manifest.recipient_id = "A".repeat(24)
            }),
            case("manifest for another device", |r, _| {
                custody(r).manifest.device_key_id = other.clone()
            }),
            case("another original hash", |r, _| {
                custody(r).manifest.document.sha256 = "0".repeat(64)
            }),
            case("another original size", |r, _| {
                custody(r).manifest.document.size += 1
            }),
            case("service date that is not one", |r, _| {
                custody(r).manifest.document.service_date = "soon".into()
            }),
            case("no pdf document id", |r, _| {
                custody(r).pdf_document_id.clear()
            }),
            case("pdf document id too long", |r, _| {
                custody(r).pdf_document_id = "x".repeat(129)
            }),
            case("pdf version 0", |r, _| custody(r).pdf_version = 0),
            case("manifest not its compact form", |r, _| {
                custody(r).manifest_compact = "garbage".into()
            }),
            case("manifest changed after it was signed", |r, _| {
                custody(r).manifest.clinic_name = "FAKE Other Clinic".into()
            }),
            case("history anchor unreadable", |r, _| {
                custody(r).anchor_head = "garbage".into()
            }),
            case("stale chain: another history head", |r, _| {
                let c = custody(r);
                let mut head = c.anchor_head.clone().into_bytes();
                let last = head.len() - 1;
                head[last] = if head[last] == b'0' { b'1' } else { b'0' };
                c.anchor_head = String::from_utf8(head).unwrap();
            }),
            case("receipt unreadable", |r, _| {
                custody(r).receipt = "garbage".into()
            }),
            case("receipt signed by another device", |r, _| {
                let (_, stranger, _) = portal_approval::first_fixture();
                let c = custody(r);
                let (payload, _) = wire::split_compact(&c.receipt, 4096).unwrap();
                c.receipt = stranger.keys.sign(&payload);
            }),
            case("receipt with a signature that is not one", |r, _| {
                let c = custody(r);
                let cut = c.receipt.rfind('.').unwrap();
                c.receipt = format!("{}.AAAA", &c.receipt[..cut]);
            }),
        ];
        for (what, edit) in &cases {
            let (mut r, mut l) = (record.clone(), links.clone());
            edit(&mut r, &mut l);
            assert!(!valid_custody(&r, &l), "{what} was accepted");
        }
        // Each claim of the receipt, signed correctly by the device but wrong.
        type ClaimEdit<'a> = Box<dyn Fn(&mut Receipt) + 'a>;
        fn claim<'a>(what: &'a str, edit: impl Fn(&mut Receipt) + 'a) -> (&'a str, ClaimEdit<'a>) {
            (what, Box::new(edit))
        }
        let claims = vec![
            claim("audience", |c| c.aud = "someone-else".into()),
            claim("type", |c| c.typ = "mycarlos-other".into()),
            claim("delivery", |c| c.delivery_id = Uuid::new_v4().to_string()),
            claim("device", |c| c.device_key_id = "B".repeat(43)),
            claim("recipient", |c| c.recipient_id = "A".repeat(24)),
            claim("ciphertext hash", |c| c.ciphertext_sha256 = "0".repeat(64)),
            claim("original hash", |c| c.document_sha256 = "0".repeat(64)),
            claim("history anchor", |c| c.vault_head_link = "C".repeat(43)),
            claim("not a random id", |c| c.jti = Uuid::nil()),
            claim("pickup time", |c| c.picked_up_at += 1),
        ];
        for (what, edit) in &claims {
            let mut r = record.clone();
            resign(&mut r, edit.as_ref());
            assert!(
                !valid_custody(&r, &links),
                "a receipt with the wrong {what} was accepted"
            );
        }
        // The edit helper itself changes nothing when the edit does: still accepted.
        let mut unchanged = record.clone();
        resign(&mut unchanged, &|_| {});
        // A fresh signature over the same claims is still the device's own (the jti stays v4).
        assert!(valid_custody(&unchanged, &links));
    }
}

// Narrow existing saved-custody input seam for automatic collection fault tests.
// This is absent from product builds and never grants new clinic signature trust.
#[cfg(test)]
pub(super) fn automatic_pending_fixture_for_test(store: &VaultStore, link: &StoredLink) -> Uuid {
    approval_recovery_tests::add_unsent_delivery_for(store, link)
}

/// A vault holding a delivered original from a linked clinic, for the handover export's tests.
#[cfg(test)]
pub(super) fn pair_original_fixture_for_test() -> (tempfile::TempDir, VaultStore, StoredLink, Uuid)
{
    approval_recovery_tests::vault_with_readable_pair_original()
}
