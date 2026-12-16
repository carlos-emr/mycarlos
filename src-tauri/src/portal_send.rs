//! Sending to a clinic (#282, `mycarlos-send/1`, slice 1): the clinic's upload requests, the
//! patient's answer with one PDF they added themselves, and what became of it.
//!
//! The contract is the portal's `docs/architecture/mycarlos-send.md`; `send_contract.rs` holds its
//! checks and its sealing. This file is the client and the outbox:
//!
//! - **Offered only when the clinic says so**: the capabilities answer (`404` or `enabled: false`
//!   means not offered, `requested_send: false` means not accepting), a clinic inbox key statement
//!   that verifies against the link's pinned clinic keys and never goes back (the high-water mark
//!   is kept in the vault), and a clinic-signed request that opens with this device's key and
//!   verifies. Desktop only in v1 (Q1). Until a deployment turns sending on, the portal answers
//!   `404` and nothing here is shown.
//! - **Sealed, kept, then sent.** Pressing Send seals the whole message in memory (a fresh
//!   content key, one per message, dropped as soon as the parts are sealed), checks the envelope
//!   and the outer record with the contract's own checks, keeps the message in the sent record
//!   as `queued`, and only then uses the network.
//! - **Resumed only within the run.** The sealed parts wait in the store's send slot; a dropped
//!   connection resumes from the portal's list of the parts it holds, with the same bytes. A lock
//!   empties the slot, so a lock, a restart or a crash ends the send: the next look marks it
//!   "not sent: interrupted" and asks the portal to cancel it. A new attempt is a new message
//!   with a new content key.
//! - **States only from the contract's table**, and a clinic state only from an acknowledgement
//!   whose signature verifies against the link's pinned keys; one that does not is shown as
//!   unverified and changes nothing.
//!
//! Nothing here logs. The page sees only the summaries below: never a key, a sealed byte, a
//! compact object or a portal answer.

use crate::portal_client::ApiResponse;
use crate::portal_link::{ClinicKey, LinkError, StoredLink};
use crate::send_contract::{
    self as contract,
    crypto::{self, LinkIds},
    json::{self, Value},
    Domain, PHASE1,
};
use crate::vault::sent_record::{
    next_inbox_key_mark, SendStatus, SentAttachment, SentChange, SentList, SentMessage,
};
use crate::vault::{VaultError, VaultStore};
use serde::{Deserialize, Serialize};
use uuid::Uuid;
use zeroize::Zeroizing;

/// The contract's chunk: 4 MiB of plaintext.
const CHUNK_SIZE: u64 = contract::CHUNK_PLAIN_MAX;
/// Slice 1 sends one PDF of at most this many bytes.
pub(crate) const MAX_FILE_BYTES: u64 = 20 * 1024 * 1024;
/// A message may be collected for this long after it is made (the contract's longest).
const MESSAGE_LIFETIME_SECONDS: u64 = contract::LIFETIME_MAX_SECONDS;
/// At most this many pages of 50 requests are read per link.
const MAX_REQUEST_PAGES: usize = 10;
/// The longest answers read: a page of 50 sealed requests, and everything else.
const MAX_LIST_REPLY: usize = 256 * 1024;
const MAX_REPLY: usize = 32 * 1024;
/// Sending is for desktop only in v1 (Q1).
const DESKTOP: bool = !cfg!(any(target_os = "android", target_os = "ios"));

/// One request to the portal's send routes.
pub(crate) struct Call {
    pub method: &'static str,
    pub path: String,
    pub body: Vec<u8>,
    pub chunk_sha256: Option<String>,
    pub max: usize,
}

/// Who answers a call: the portal, or a FAKE portal in tests.
pub(crate) trait Gateway {
    fn call(
        &self,
        link: &StoredLink,
        call: Call,
        cancelled: &dyn Fn() -> bool,
    ) -> Result<ApiResponse, LinkError>;
}

impl<F> Gateway for F
where
    F: Fn(&StoredLink, Call, &dyn Fn() -> bool) -> Result<ApiResponse, LinkError>,
{
    fn call(
        &self,
        link: &StoredLink,
        call: Call,
        cancelled: &dyn Fn() -> bool,
    ) -> Result<ApiResponse, LinkError> {
        self(link, call, cancelled)
    }
}

/// The portal itself.
pub(crate) fn portal_gateway(
    link: &StoredLink,
    call: Call,
    cancelled: &dyn Fn() -> bool,
) -> Result<ApiResponse, LinkError> {
    crate::portal_client::send_api(
        link,
        call.method,
        &call.path,
        call.body,
        call.chunk_sha256.as_deref(),
        call.max,
        cancelled,
    )
}

/// The send this run of the app is uploading, and the sealed parts of the one it may resume.
#[derive(Default)]
pub(crate) struct SendSlot {
    running: Option<Uuid>,
    parked: Option<Parked>,
}

impl SendSlot {
    /// The message that is not interrupted: the one uploading or waiting to resume.
    pub(crate) fn live_message(&self) -> Option<Uuid> {
        self.running
            .or_else(|| self.parked.as_ref().map(|p| p.message_id))
    }
}

/// A sealed message waiting in memory: everything the portal needs, nothing that opens it.
struct Parked {
    session: u64,
    message_id: Uuid,
    link_id: Uuid,
    outer: Vec<u8>,
    envelope: Vec<u8>,
    chunks: Vec<Vec<u8>>,
}

/// Why sending is not offered, or did not happen: plain codes the page has words for.
#[cfg_attr(test, derive(Debug))]
#[derive(Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum SendProblem {
    /// The clinic's portal does not offer sending (not deployed, or turned off), or this is not a
    /// desktop.
    NotOffered,
    /// It is offered, but the clinic is not accepting messages now.
    NotAccepting,
    /// The clinic's inbox key could not be checked: nothing is sent.
    KeyUnverified,
    /// The portal could not be reached; try again.
    Unreachable,
    /// The clinic removed this device.
    DeviceRemoved,
    /// The request is closed (used, withdrawn, expired or declined) or unknown.
    RequestClosed,
    /// The file is larger than the request or the clinic allows.
    FileTooLarge,
    /// The file is not a PDF.
    NotPdf,
    /// Another send is under way.
    Busy,
    /// The portal refused the message; the sent record says how.
    Refused,
    /// The window was lost while sending: the message was cancelled and nothing was kept.
    WindowClosed,
    /// The vault was locked or the session changed while sending.
    Interrupted,
}

/// Whether a clinic offers sending, and its open requests.
#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ClinicSend {
    pub link_id: Uuid,
    pub clinic_name: String,
    /// None when sending is offered.
    pub problem: Option<SendProblem>,
    pub requests: Vec<RequestCard>,
    /// Requests that did not open or verify: never shown, only counted.
    pub unreadable: u32,
}

/// One clinic-signed upload request, verified, as the card shows it.
#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RequestCard {
    pub request_ref: String,
    pub provider: String,
    pub need: String,
    pub why: String,
    pub created_at_ms: u64,
    pub expires_at_ms: u64,
    pub max_files: u64,
    pub max_bytes: u64,
    /// The portal's claim that the request can still be answered. A closed one says only "this
    /// request is closed".
    pub open: bool,
}

/// What a press of Send did.
#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SendReply {
    pub message_id: Option<Uuid>,
    pub status: Option<SendStatus>,
    pub problem: Option<SendProblem>,
}

impl SendReply {
    fn problem(problem: SendProblem) -> Self {
        Self {
            message_id: None,
            status: None,
            problem: Some(problem),
        }
    }
}

// --- the portal's answers ----------------------------------------------------------------------

/// `GET /api/mycarlos/send-capabilities`. Capabilities are additive: unknown fields are ignored.
#[derive(Deserialize)]
struct WireCapabilities {
    versions: Vec<String>,
    enabled: bool,
    max_attachment_bytes: u64,
    max_message_bytes: u64,
    max_attachments: u64,
    chunk_size: u64,
    media_types: Vec<String>,
    inbox_key_statement: Option<String>,
    requested_send: bool,
}

#[derive(Deserialize)]
struct WireRequests {
    requests: Vec<WireRequest>,
    next_cursor: Option<String>,
}

#[derive(Deserialize)]
struct WireRequest {
    request_ref: String,
    state: String,
    sealed: String,
}

#[derive(Deserialize)]
struct WireState {
    state: String,
    #[serde(default)]
    envelope: Option<String>,
    #[serde(default)]
    chunks: Vec<WireChunk>,
    #[serde(default)]
    ack: Option<String>,
}

#[derive(Deserialize)]
struct WireChunk {
    attachment: u32,
    chunk: u64,
    sha256: String,
}

fn code(response: &ApiResponse) -> Option<String> {
    serde_json::from_slice::<serde_json::Value>(&response.body)
        .ok()?
        .get("code")?
        .as_str()
        .map(str::to_owned)
}

fn link_problem(error: &LinkError) -> SendProblem {
    match error {
        LinkError::DeviceRemoved => SendProblem::DeviceRemoved,
        LinkError::Cancelled => SendProblem::Interrupted,
        _ => SendProblem::Unreachable,
    }
}

/// A refused device (403 `device_removed`) is told apart from any other answer.
fn refused(response: &ApiResponse) -> SendProblem {
    if response.status == 403 && code(response).as_deref() == Some("device_removed") {
        SendProblem::DeviceRemoved
    } else {
        SendProblem::Unreachable
    }
}

/// The portal's answer to an upload step that is neither a success nor the closed window. A busy
/// portal, a server error or a removed device is tried again; the message's own time running out
/// settles it as expired (the portal set it so and freed the request); any other answer is the
/// portal refusing the message, which a retry would only repeat (a `recipient_mismatch` from a
/// stale link included). The app then owes the portal a cancel, so the request is not left
/// reserved and the stored parts go.
fn refusal_step(response: &ApiResponse) -> Step {
    match (response.status, code(response).as_deref()) {
        (422, Some("expired")) => Step::Settled(SendStatus::Expired, None),
        (403, Some("recipient_mismatch")) => portal_refused(),
        (403 | 429 | 500..=599, _) => Step::Retry(refused(response)),
        _ => portal_refused(),
    }
}

fn portal_refused() -> Step {
    Step::Settled(SendStatus::Cancelled, Some(PORTAL_REFUSED.to_owned()))
}

/// The reason kept for a message the portal refused mid-upload.
const PORTAL_REFUSED: &str = "portal_refused";

fn ids(link: &StoredLink) -> Option<LinkIds<'_>> {
    link.clinic.as_ref().map(|clinic| LinkIds {
        clinic_id: &clinic.clinic_id,
        recipient_id: &clinic.recipient_id,
        device_key_id: &clinic.device_key_id,
    })
}

fn keys(link: &StoredLink) -> &[ClinicKey] {
    link.clinic
        .as_ref()
        .map_or(&[][..], |clinic| clinic.clinic_keys.as_slice())
}

/// The working links: linked to a clinic, not stopped, not removed by it, not found gone.
fn working_links(store: &VaultStore, session: u64) -> Result<Vec<StoredLink>, VaultError> {
    Ok(store
        .delivery_links(session)?
        .into_iter()
        .filter(|link| {
            link.stopped_at_ms.is_none()
                && link.clinic_removed_at_ms.is_none()
                && !store.link_gone(link.id)
        })
        .collect())
}

fn link_by_id(store: &VaultStore, session: u64, link_id: Uuid) -> Result<StoredLink, VaultError> {
    working_links(store, session)?
        .into_iter()
        .find(|link| link.id == link_id)
        .ok_or(VaultError::NotFound)
}

/// What the clinic can receive, once its inbox key verified.
struct Offer {
    inbox_public: [u8; 32],
    inbox_kid: String,
    max_attachment_bytes: u64,
    max_message_bytes: u64,
}

/// Asks the portal what the clinic can receive and checks the clinic's inbox key statement
/// against the link's pinned keys and the kept high-water mark (which it moves on).
fn offer(
    store: &VaultStore,
    session: u64,
    gateway: &impl Gateway,
    link: &StoredLink,
    now: u64,
) -> Result<Result<Offer, SendProblem>, VaultError> {
    if !DESKTOP {
        return Ok(Err(SendProblem::NotOffered));
    }
    let cancelled = || store.portal_link_ticket() != session;
    let call = Call {
        method: "GET",
        path: "/api/mycarlos/send-capabilities".into(),
        body: Vec::new(),
        chunk_sha256: None,
        max: MAX_REPLY,
    };
    let response = match gateway.call(link, call, &cancelled) {
        Ok(response) => response,
        Err(error) => return Ok(Err(link_problem(&error))),
    };
    if response.status == 404 {
        return Ok(Err(SendProblem::NotOffered));
    }
    if response.status != 200 {
        return Ok(Err(refused(&response)));
    }
    let Ok(caps) = serde_json::from_slice::<WireCapabilities>(&response.body) else {
        return Ok(Err(SendProblem::NotOffered));
    };
    if !caps.enabled
        || !caps.versions.iter().any(|v| v == "mycarlos-send/1")
        || caps.chunk_size != CHUNK_SIZE
        || !caps.media_types.iter().any(|t| t == "application/pdf")
        || caps.max_attachments == 0
    {
        return Ok(Err(SendProblem::NotOffered));
    }
    if !caps.requested_send {
        return Ok(Err(SendProblem::NotAccepting));
    }
    let Some(statement) = caps.inbox_key_statement.as_deref() else {
        return Ok(Err(SendProblem::KeyUnverified));
    };
    let Some(clinic) = link.clinic.as_ref() else {
        return Ok(Err(SendProblem::NotOffered));
    };
    let known = store.inbox_key_mark(link.id)?;
    match crypto::verify_inbox_key(
        statement,
        &clinic.clinic_keys,
        now,
        &clinic.clinic_id,
        known.as_ref(),
    ) {
        Ok((public, value)) => {
            let (Some(serial), Some(kid)) = (
                value.get("serial").and_then(Value::as_int),
                value.get("kid").and_then(Value::as_str),
            ) else {
                return Ok(Err(SendProblem::KeyUnverified));
            };
            let mark = next_inbox_key_mark(known.as_ref(), serial, kid, false);
            store.keep_inbox_key_mark(link.id, mark, session)?;
            Ok(Ok(Offer {
                inbox_public: public,
                inbox_kid: kid.to_owned(),
                max_attachment_bytes: caps.max_attachment_bytes,
                max_message_bytes: caps.max_message_bytes,
            }))
        }
        Err(reason) => {
            // `revoked` comes only after the signature verified (crypto::verify_inbox_key checks
            // it first): remember the kid, so a later statement naming it as active is refused.
            if reason == "revoked" {
                if let Some(value) = statement
                    .split('.')
                    .next()
                    .and_then(|payload| json::check_compact_payload(payload).ok())
                {
                    if let (Some(serial), Some(kid)) = (
                        value.get("serial").and_then(Value::as_int),
                        value.get("kid").and_then(Value::as_str),
                    ) {
                        let mark = next_inbox_key_mark(known.as_ref(), serial, kid, true);
                        store.keep_inbox_key_mark(link.id, mark, session)?;
                    }
                }
            }
            Ok(Err(SendProblem::KeyUnverified))
        }
    }
}

/// One verified request: its card and its compact form.
struct VerifiedRequest {
    card: RequestCard,
    compact: String,
}

/// Every request the portal lists for this device on one link, opened and verified; the ones
/// that do not open or verify are counted, never shown.
fn requests(
    store: &VaultStore,
    session: u64,
    gateway: &impl Gateway,
    link: &StoredLink,
    now: u64,
) -> Result<(Vec<VerifiedRequest>, u32), SendProblem> {
    let cancelled = || store.portal_link_ticket() != session;
    let (Some(link_ids), keys) = (ids(link), keys(link)) else {
        return Err(SendProblem::NotOffered);
    };
    let mut verified = Vec::new();
    let mut unreadable = 0;
    let mut after: Option<String> = None;
    for _ in 0..MAX_REQUEST_PAGES {
        let path = match &after {
            Some(cursor) => format!("/api/mycarlos/upload-requests?after={cursor}"),
            None => "/api/mycarlos/upload-requests".to_owned(),
        };
        let call = Call {
            method: "GET",
            path,
            body: Vec::new(),
            chunk_sha256: None,
            max: MAX_LIST_REPLY,
        };
        let response = gateway
            .call(link, call, &cancelled)
            .map_err(|e| link_problem(&e))?;
        match response.status {
            200 => {}
            404 => return Err(SendProblem::NotAccepting),
            _ => return Err(refused(&response)),
        }
        let page: WireRequests =
            serde_json::from_slice(&response.body).map_err(|_| SendProblem::Unreachable)?;
        for item in page.requests {
            let opened = json::b64url_decode(&item.sealed)
                .ok_or_else(String::new)
                .and_then(|sealed| {
                    link.keys
                        .open_send_request(&sealed, &item.request_ref, link_ids)
                })
                .and_then(|compact| {
                    crypto::verify_request(
                        &compact,
                        &item.request_ref,
                        keys,
                        now,
                        link_ids,
                        &PHASE1,
                    )
                    .map(|value| (compact, value))
                });
            match opened.ok().and_then(|(compact, value)| {
                card(&value, item.state == "open").map(|card| VerifiedRequest { card, compact })
            }) {
                Some(request) => verified.push(request),
                None => unreadable += 1,
            }
        }
        match page.next_cursor {
            Some(cursor)
                if !cursor.is_empty()
                    && cursor.len() <= 20
                    && cursor.bytes().all(|b| b.is_ascii_digit()) =>
            {
                after = Some(cursor)
            }
            _ => break,
        }
    }
    verified.sort_by(|a, b| {
        b.card
            .open
            .cmp(&a.card.open)
            .then(a.card.expires_at_ms.cmp(&b.card.expires_at_ms))
            .then(a.card.request_ref.cmp(&b.card.request_ref))
    });
    Ok((verified, unreadable))
}

fn card(value: &Value, open: bool) -> Option<RequestCard> {
    let text = |name: &str| value.get(name).and_then(Value::as_str).map(str::to_owned);
    let int = |name: &str| value.get(name).and_then(Value::as_int);
    Some(RequestCard {
        request_ref: text("request_ref")?,
        provider: text("provider")?,
        need: text("need")?,
        why: text("why")?,
        created_at_ms: int("created_at")?.saturating_mul(1000),
        expires_at_ms: int("expires_at")?.saturating_mul(1000),
        max_files: int("max_files")?,
        max_bytes: int("max_bytes")?,
        open,
    })
}

/// Every working clinic link: whether it offers sending, and its requests.
pub(crate) fn clinics(
    store: &VaultStore,
    session: u64,
    gateway: &impl Gateway,
    now: u64,
) -> Result<Vec<ClinicSend>, VaultError> {
    let mut result = Vec::new();
    for link in working_links(store, session)? {
        let clinic_name = link
            .clinic
            .as_ref()
            .map(|clinic| clinic.clinic_name.clone())
            .unwrap_or_default();
        let mut entry = ClinicSend {
            link_id: link.id,
            clinic_name,
            problem: None,
            requests: Vec::new(),
            unreadable: 0,
        };
        match offer(store, session, gateway, &link, now)? {
            Err(problem) => entry.problem = Some(problem),
            Ok(_) => match requests(store, session, gateway, &link, now) {
                Ok((verified, unreadable)) => {
                    entry.requests = verified.into_iter().map(|r| r.card).collect();
                    entry.unreadable = unreadable;
                }
                Err(problem) => entry.problem = Some(problem),
            },
        }
        if store.portal_link_ticket() != session {
            return Err(VaultError::Cancelled);
        }
        result.push(entry);
    }
    Ok(result)
}

// --- sealing -----------------------------------------------------------------------------------

/// A file name as the envelope carries it: NFC, no path characters, no character the text rules
/// refuse, no white space at either end, at most 120 characters; "document.pdf" when nothing
/// usable is left.
pub(crate) fn envelope_name(name: &str) -> String {
    use unicode_normalization::UnicodeNormalization;
    let cleaned: String = name
        .nfc()
        .map(|c| {
            if matches!(c, '/' | '\\' | ':') {
                '-'
            } else {
                c
            }
        })
        .filter(|c| contract::text::check_text(&c.to_string(), false).is_none() && *c != '\n')
        .take(contract::NAME_MAX_CHARS)
        .collect();
    let cleaned = cleaned.trim().to_owned();
    if cleaned.is_empty()
        || cleaned == "."
        || cleaned == ".."
        || contract::text::check_text(&cleaned, true).is_some()
    {
        "document.pdf".to_owned()
    } else {
        cleaned
    }
}

/// A message sealed in memory and the record to keep of it.
struct Sealed {
    record: SentMessage,
    outer: Vec<u8>,
    envelope: Vec<u8>,
    chunks: Vec<Vec<u8>>,
}

/// What a message is made of.
struct Draft<'a> {
    link: &'a StoredLink,
    profile_id: Uuid,
    record_id: Uuid,
    request_ref: &'a str,
    request_compact: &'a str,
    name: &'a str,
    bytes: &'a [u8],
    inbox_public: &'a [u8; 32],
    inbox_kid: &'a str,
    now: u64,
    now_ms: u64,
}

/// Seals a one-file message: a fresh content key (dropped when this returns), the chunks and the
/// chain, the device-signed envelope, the content key sealed to the clinic's inbox key, and the
/// outer record. What it built must pass the contract's own checks, or nothing is returned.
fn seal(draft: &Draft<'_>) -> Result<Sealed, VaultError> {
    use crate::history::hex;
    let link_ids = ids(draft.link).ok_or(VaultError::Invalid)?;
    let size = draft.bytes.len() as u64;
    if size == 0 || size > MAX_FILE_BYTES {
        return Err(VaultError::Invalid);
    }
    let message_id = Uuid::new_v4();
    let attachment_id = Uuid::new_v4();
    let (mid, aid) = (message_id.to_string(), attachment_id.to_string());
    let content_key: Zeroizing<[u8; 32]> = crypto::new_content_key();
    let chunk_count = size.div_ceil(CHUNK_SIZE);
    let mut chunks = Vec::with_capacity(chunk_count as usize);
    let mut hashes = Vec::with_capacity(chunk_count as usize);
    for (index, plain) in draft.bytes.chunks(CHUNK_SIZE as usize).enumerate() {
        let sealed = crypto::seal_chunk(
            &content_key,
            &mid,
            &aid,
            0,
            index as u64,
            chunk_count,
            plain,
        );
        hashes.push(contract::sha256(&sealed));
        chunks.push(sealed);
    }
    let attachment_head = contract::head_from_hashes(&mid, &aid, &hashes);
    let name = envelope_name(draft.name);
    let plain_sha256 = hex(&contract::sha256(draft.bytes));
    let created_at = draft.now;
    let expires_at = draft.now + MESSAGE_LIFETIME_SECONDS;
    let envelope = Value::object([
        ("v", Value::from(1_u64)),
        ("typ", Value::from("mycarlos-send-envelope")),
        ("message_id", Value::from(mid.as_str())),
        ("conversation_id", Value::from(mid.as_str())),
        ("in_reply_to", Value::Null),
        ("request_ref", Value::from(draft.request_ref)),
        ("clinic_id", Value::from(link_ids.clinic_id)),
        ("recipient_id", Value::from(link_ids.recipient_id)),
        ("device_key_id", Value::from(link_ids.device_key_id)),
        ("created_at", Value::from(created_at)),
        ("expires_at", Value::from(expires_at)),
        ("body", Value::from("")),
        (
            "attachments",
            Value::Arr(vec![Value::object([
                ("attachment_id", Value::from(aid.as_str())),
                ("name", Value::from(name.as_str())),
                ("media_type", Value::from("application/pdf")),
                ("size", Value::from(size)),
                ("sha256", Value::from(plain_sha256.as_str())),
                ("chunk_size", Value::from(CHUNK_SIZE)),
                ("chunk_count", Value::from(chunk_count)),
                ("chain_head", Value::from(hex(&attachment_head).as_str())),
                (
                    "provenance",
                    Value::object([("kind", Value::from("patient-original"))]),
                ),
            ])]),
        ),
    ]);
    let compact = draft
        .link
        .keys
        .sign_send(Domain::Envelope, &json::canonical(&envelope));
    let sealed_envelope = crypto::seal_envelope(&content_key, &mid, link_ids, &compact);
    let envelope_sha256 = contract::sha256(&sealed_envelope);
    let sealed_key = crypto::seal_content_key(
        draft.inbox_public,
        &content_key,
        &mid,
        link_ids,
        &envelope_sha256,
    )
    .map_err(|_| VaultError::Invalid)?;
    drop(content_key);
    let message_head = contract::message_head(&mid, &envelope_sha256, &[attachment_head]);
    let sealed_size: u64 = chunks.iter().map(|c| c.len() as u64).sum();
    let outer = Value::object([
        ("v", Value::from(1_u64)),
        ("typ", Value::from("mycarlos-send-outer")),
        ("message_id", Value::from(mid.as_str())),
        ("recipient_id", Value::from(link_ids.recipient_id)),
        ("device_key_id", Value::from(link_ids.device_key_id)),
        ("clinic_id", Value::from(link_ids.clinic_id)),
        ("created_at", Value::from(created_at)),
        ("expires_at", Value::from(expires_at)),
        ("request_ref", Value::from(draft.request_ref)),
        ("kind", Value::from("documents")),
        ("attachment_count", Value::from(1_u64)),
        (
            "attachments",
            Value::Arr(vec![Value::object([
                ("index", Value::from(0_u64)),
                ("attachment_id", Value::from(aid.as_str())),
                ("chunk_count", Value::from(chunk_count)),
                ("size", Value::from(sealed_size)),
                ("chain_head", Value::from(hex(&attachment_head).as_str())),
            ])]),
        ),
        ("envelope_size", Value::from(sealed_envelope.len() as u64)),
        (
            "envelope_sha256",
            Value::from(hex(&envelope_sha256).as_str()),
        ),
        ("chunk_total", Value::from(chunk_count)),
        (
            "total_size",
            Value::from(sealed_envelope.len() as u64 + sealed_size),
        ),
        ("chain_head", Value::from(hex(&message_head).as_str())),
        ("sealed_key", Value::from(json::b64u(&sealed_key).as_str())),
        ("sealed_key_kid", Value::from(draft.inbox_kid)),
    ]);
    // Never send what our own checks refuse.
    contract::check_envelope(&envelope, &PHASE1, false).map_err(|_| VaultError::Invalid)?;
    contract::check_outer(&outer, &PHASE1, Some(&Value::from(draft.now)), false)
        .map_err(|_| VaultError::Invalid)?;
    contract::check_pair(&outer, &envelope).map_err(|_| VaultError::Invalid)?;
    let record = SentMessage {
        message_id,
        link_id: draft.link.id,
        profile_id: draft.profile_id,
        request_ref: Some(draft.request_ref.to_owned()),
        request: Some(draft.request_compact.to_owned()),
        created_at,
        expires_at,
        queued_at_ms: draft.now_ms,
        status: SendStatus::Queued,
        status_at_ms: draft.now_ms,
        reason: None,
        body: String::new(),
        attachments: vec![SentAttachment {
            attachment_id,
            record_id: Some(draft.record_id),
            name,
            media_type: "application/pdf".to_owned(),
            size,
            sha256: plain_sha256,
            chunk_count,
            chain_head: hex(&attachment_head),
        }],
        chain_head: hex(&message_head),
        acks: Vec::new(),
        unverified_ack_at_ms: None,
        portal_says: None,
        portal_cancel_pending: false,
        attempts: 0,
    };
    Ok(Sealed {
        record,
        outer: json::canonical(&outer),
        envelope: sealed_envelope,
        chunks,
    })
}

// --- sending -----------------------------------------------------------------------------------

/// Answers a clinic's request with one PDF the patient added: checks that sending is offered and
/// the request is open, seals the message, keeps it as `queued`, then uploads it.
#[allow(clippy::too_many_arguments)]
pub(crate) fn send(
    store: &VaultStore,
    session: u64,
    gateway: &impl Gateway,
    link_id: Uuid,
    request_ref: &str,
    record_id: Uuid,
    now: u64,
    now_ms: u64,
) -> Result<SendReply, VaultError> {
    if store.with_send_slot(|slot| slot.running.is_some() || slot.parked.is_some()) {
        return Ok(SendReply::problem(SendProblem::Busy));
    }
    let link = link_by_id(store, session, link_id)?;
    let offer = match offer(store, session, gateway, &link, now)? {
        Ok(offer) => offer,
        Err(problem) => return Ok(SendReply::problem(problem)),
    };
    let request = match requests(store, session, gateway, &link, now) {
        Ok((verified, _)) => verified
            .into_iter()
            .find(|r| r.card.request_ref == request_ref && r.card.open),
        Err(problem) => return Ok(SendReply::problem(problem)),
    };
    let Some(request) = request else {
        return Ok(SendReply::problem(SendProblem::RequestClosed));
    };
    let limit = [
        MAX_FILE_BYTES,
        offer.max_attachment_bytes,
        offer.max_message_bytes,
        request.card.max_bytes,
    ]
    .into_iter()
    .min()
    .unwrap_or(0);
    let Some(file) = store
        .sendable_pdfs(None)?
        .into_iter()
        .find(|pdf| pdf.record_id == record_id)
    else {
        return Ok(SendReply::problem(SendProblem::NotPdf));
    };
    if file.size > limit {
        return Ok(SendReply::problem(SendProblem::FileTooLarge));
    }
    let picked = match store.read_patient_pdf(record_id, limit) {
        Ok(picked) => picked,
        Err(VaultError::NotPdf) => return Ok(SendReply::problem(SendProblem::NotPdf)),
        Err(error) => return Err(error),
    };
    let sealed = seal(&Draft {
        link: &link,
        profile_id: picked.profile_id,
        record_id,
        request_ref,
        request_compact: &request.compact,
        name: &picked.name,
        bytes: &picked.bytes,
        inbox_public: &offer.inbox_public,
        inbox_kid: &offer.inbox_kid,
        now,
        now_ms,
    })?;
    drop(picked);
    let message_id = sealed.record.message_id;
    // Claimed before the record is kept, so a refresh in between never takes it for interrupted.
    let claimed = store.with_send_slot(|slot| {
        if slot.running.is_some() || slot.parked.is_some() {
            return false;
        }
        slot.running = Some(message_id);
        true
    });
    if !claimed {
        return Ok(SendReply::problem(SendProblem::Busy));
    }
    if let Err(error) = store.queue_sent_message(sealed.record, session) {
        store.with_send_slot(|slot| slot.running = None);
        return Err(error);
    }
    let parked = Parked {
        session,
        message_id,
        link_id,
        outer: sealed.outer,
        envelope: sealed.envelope,
        chunks: sealed.chunks,
    };
    upload(store, session, gateway, &link, parked, now_ms)
}

/// Resumes the send waiting in this run after a dropped connection, with the same bytes.
pub(crate) fn resume(
    store: &VaultStore,
    session: u64,
    gateway: &impl Gateway,
    message_id: Uuid,
    now_ms: u64,
) -> Result<SendReply, VaultError> {
    let parked = store.with_send_slot(|slot| {
        if slot.running.is_some() {
            return None;
        }
        match slot.parked.take() {
            Some(parked) if parked.message_id == message_id && parked.session == session => {
                slot.running = Some(message_id);
                Some(parked)
            }
            other => {
                slot.parked = other;
                None
            }
        }
    });
    let Some(parked) = parked else {
        return Ok(SendReply::problem(SendProblem::Interrupted));
    };
    let link = match link_by_id(store, session, parked.link_id) {
        Ok(link) => link,
        Err(error) => {
            store.with_send_slot(|slot| slot.running = None);
            return Err(error);
        }
    };
    upload(store, session, gateway, &link, parked, now_ms)
}

/// How an upload step ended.
enum Step {
    Done,
    /// The portal refused: the message went to this state, with this reason.
    Settled(SendStatus, Option<String>),
    /// Try again within the run (the network, a busy portal).
    Retry(SendProblem),
}

/// Uploads a kept message: create, the envelope and every chunk the portal does not already
/// hold, then complete right after the last part. Ends with the slot free, or with the parts
/// parked for a resume when the network failed in the same session.
fn upload(
    store: &VaultStore,
    session: u64,
    gateway: &impl Gateway,
    link: &StoredLink,
    parked: Parked,
    now_ms: u64,
) -> Result<SendReply, VaultError> {
    let message_id = parked.message_id;
    let change = |status: SendStatus, reason: Option<&str>, attempt: bool| {
        store.change_sent_message(
            message_id,
            SentChange {
                status: Some((status, reason.map(str::to_owned))),
                attempt,
                ..SentChange::default()
            },
            session,
            now_ms,
        )
    };
    let finish = |parked: Option<Parked>| {
        store.with_send_slot(|slot| {
            slot.running = None;
            // Parked again only in the session the bytes were made in; a lock in between has
            // moved the ticket, and the lock empties the slot after moving it.
            if let Some(parked) = parked {
                if store.portal_link_ticket() == parked.session {
                    slot.parked = Some(parked);
                }
            }
        })
    };
    if let Err(error) = change(SendStatus::Sending, None, true) {
        finish(None);
        return Err(error);
    }
    let step = upload_steps(store, session, gateway, link, &parked);
    let reply = |status: SendStatus, problem: Option<SendProblem>| SendReply {
        message_id: Some(message_id),
        status: Some(status),
        problem,
    };
    match step {
        Ok(Step::Done) => {
            finish(None);
            change(SendStatus::Received, None, false)?;
            Ok(reply(SendStatus::Received, None))
        }
        Ok(Step::Settled(status, reason)) => {
            finish(None);
            let refused_by_portal = reason.as_deref() == Some(PORTAL_REFUSED);
            store.change_sent_message(
                message_id,
                SentChange {
                    status: Some((status, reason.clone())),
                    // The portal does not cancel a message it refused mid-upload: it stays
                    // queued there and keeps the request reserved. The next refresh cancels it.
                    owe_portal_cancel: refused_by_portal,
                    ..SentChange::default()
                },
                session,
                now_ms,
            )?;
            let problem = match status {
                SendStatus::Expired => SendProblem::RequestClosed,
                SendStatus::Cancelled if !refused_by_portal => SendProblem::WindowClosed,
                _ => SendProblem::Refused,
            };
            Ok(reply(status, Some(problem)))
        }
        Ok(Step::Retry(problem)) => {
            let interrupted = problem == SendProblem::Interrupted;
            finish((!interrupted).then_some(parked));
            Ok(reply(SendStatus::Sending, Some(problem)))
        }
        Err(error) => {
            finish(None);
            Err(error)
        }
    }
}

fn upload_steps(
    store: &VaultStore,
    session: u64,
    gateway: &impl Gateway,
    link: &StoredLink,
    parked: &Parked,
) -> Result<Step, VaultError> {
    use crate::history::hex;
    let cancelled = || store.portal_link_ticket() != session;
    let mid = parked.message_id.to_string();
    let call = |method: &'static str, path: String, body: Vec<u8>, sha: Option<String>| {
        gateway.call(
            link,
            Call {
                method,
                path,
                body,
                chunk_sha256: sha,
                max: MAX_REPLY,
            },
            &cancelled,
        )
    };
    // The one closed-window answer, anywhere in the upload: the portal cancelled the message.
    let window_closed = || Step::Settled(SendStatus::Cancelled, Some("window_closed".to_owned()));
    let failed = |error: LinkError| Step::Retry(link_problem(&error));

    // Create: the outer record, the same bytes on every attempt.
    let created = match call(
        "POST",
        "/api/mycarlos/sends".into(),
        parked.outer.clone(),
        None,
    ) {
        Ok(response) => response,
        Err(error) => return Ok(failed(error)),
    };
    match created.status {
        200 | 201 => {}
        404 | 410 => return Ok(window_closed()),
        // Any other refusal of the create is the portal's, never the clinic's: the message was
        // not sent (a 422 names a check of the outer record, not a clinic refusal reason).
        _ => return Ok(refusal_step(&created)),
    }

    // What the portal already holds (a resume): skip the parts whose hash matches.
    let held = match call(
        "GET",
        format!("/api/mycarlos/sends/{mid}"),
        Vec::new(),
        None,
    ) {
        Ok(response) if response.status == 200 => {
            serde_json::from_slice::<WireState>(&response.body).ok()
        }
        Ok(response) if response.status == 404 => return Ok(window_closed()),
        Ok(_) => None,
        Err(error) => return Ok(failed(error)),
    };
    let envelope_sha = hex(&contract::sha256(&parked.envelope));
    let holds = |attachment: Option<u32>, chunk: u64, sha: &str| {
        held.as_ref().is_some_and(|state| match attachment {
            None => state.envelope.as_deref() == Some(sha),
            Some(a) => state
                .chunks
                .iter()
                .any(|c| c.attachment == a && c.chunk == chunk && c.sha256 == sha),
        })
    };
    let part = |path: String, bytes: &[u8], sha: String| -> Result<Option<Step>, VaultError> {
        match call("PUT", path, bytes.to_vec(), Some(sha)) {
            Ok(response) if response.status == 200 => Ok(None),
            Ok(response) if response.status == 404 => Ok(Some(window_closed())),
            Ok(response) => Ok(Some(refusal_step(&response))),
            Err(error) => Ok(Some(failed(error))),
        }
    };
    if !holds(None, 0, &envelope_sha) {
        if let Some(step) = part(
            format!("/api/mycarlos/sends/{mid}/envelope"),
            &parked.envelope,
            envelope_sha,
        )? {
            return Ok(step);
        }
    }
    for (index, chunk) in parked.chunks.iter().enumerate() {
        let sha = hex(&contract::sha256(chunk));
        if holds(Some(0), index as u64, &sha) {
            continue;
        }
        if let Some(step) = part(
            format!("/api/mycarlos/sends/{mid}/attachments/0/chunks/{index}"),
            chunk,
            sha,
        )? {
            return Ok(step);
        }
    }

    // Complete right after the last part: the reservation lapses from the last stored part.
    let completed = match call(
        "POST",
        format!("/api/mycarlos/sends/{mid}/complete"),
        Vec::new(),
        None,
    ) {
        Ok(response) => response,
        Err(error) => return Ok(failed(error)),
    };
    Ok(match (completed.status, code(&completed).as_deref()) {
        (200, _) => Step::Done,
        (404, _) => window_closed(),
        (409, Some("cancelled")) => window_closed(),
        _ => refusal_step(&completed),
    })
}

// --- what became of it ---------------------------------------------------------------------------

/// The sent record, brought up to date: sends a lock or restart interrupted are marked so and
/// cancelled at the portal, and each message on its way is asked about once. A clinic state comes
/// only from an acknowledgement that verifies; the portal's own word is applied only before the
/// clinic collected the message, and after it only noted.
pub(crate) fn refresh(
    store: &VaultStore,
    session: u64,
    gateway: &impl Gateway,
    now: u64,
    now_ms: u64,
) -> Result<SentList, VaultError> {
    let live = store.with_send_slot(|slot| slot.live_message());
    let owed = store.interrupt_stale_sends(live, session, now_ms)?;
    let links = working_links(store, session).unwrap_or_default();
    let cancelled = || store.portal_link_ticket() != session;
    for message in owed {
        let Some(link) = links.iter().find(|l| l.id == message.link_id) else {
            continue;
        };
        let call = Call {
            method: "POST",
            path: format!("/api/mycarlos/sends/{}/cancel", message.message_id),
            body: Vec::new(),
            chunk_sha256: None,
            max: MAX_REPLY,
        };
        let settled = gateway
            .call(link, call, &cancelled)
            .ok()
            .is_some_and(|response| {
                // A stale link (403 `recipient_mismatch`) can never cancel: the portal checks the
                // recipient on every device route, cancel included. Asking again on every look
                // would change nothing; the portal frees the reservation when it lapses.
                matches!(
                    (response.status, code(&response).as_deref()),
                    (200, _)
                        | (404, _)
                        | (409, Some("use_recall" | "cancelled" | "gone"))
                        | (403, Some("recipient_mismatch"))
                )
            });
        if settled {
            store.change_sent_message(
                message.message_id,
                SentChange {
                    portal_cancel_done: true,
                    ..SentChange::default()
                },
                session,
                now_ms,
            )?;
        }
    }
    for message in store.sent_messages()? {
        if !matches!(
            message.status,
            SendStatus::Received | SendStatus::Collected | SendStatus::Filed
        ) {
            continue;
        }
        let Some(link) = links.iter().find(|l| l.id == message.link_id) else {
            continue;
        };
        let call = Call {
            method: "GET",
            path: format!("/api/mycarlos/sends/{}", message.message_id),
            body: Vec::new(),
            chunk_sha256: None,
            max: MAX_REPLY,
        };
        let state = match gateway.call(link, call, &cancelled) {
            Ok(response) if response.status == 200 => {
                serde_json::from_slice::<WireState>(&response.body).ok()
            }
            Ok(_) => None,
            Err(LinkError::Cancelled) => return Err(VaultError::Cancelled),
            Err(_) => None,
        };
        let change = match state {
            Some(state) => apply(&message, link, &state, now),
            None => expire_by_app(&message, now),
        };
        for change in change {
            store.change_sent_message(message.message_id, change, session, now_ms)?;
        }
    }
    store.sent_list()
}

/// The app's own expiry: a message the clinic never collected is `expired` once its time is up.
fn expire_by_app(message: &SentMessage, now: u64) -> Vec<SentChange> {
    if message.status == SendStatus::Received && now >= message.expires_at {
        vec![SentChange {
            status: Some((SendStatus::Expired, None)),
            ..SentChange::default()
        }]
    } else {
        Vec::new()
    }
}

/// What the portal's answer about one message changes, in order.
fn apply(message: &SentMessage, link: &StoredLink, state: &WireState, now: u64) -> Vec<SentChange> {
    if let Some(compact) = state.ack.as_deref() {
        if message.acks.iter().any(|kept| kept == compact) {
            return Vec::new();
        }
        let verified = ids(link).and_then(|link_ids| {
            crypto::verify_ack(
                compact,
                keys(link),
                &message.message_id.to_string(),
                &message.chain_head,
                link_ids,
            )
            .ok()
        });
        let Some(ack) = verified else {
            return vec![SentChange {
                unverified_ack: true,
                ..SentChange::default()
            }];
        };
        let ack_state = ack.get("state").and_then(Value::as_str).unwrap_or_default();
        let reason = ack.get("reason").and_then(Value::as_str).map(str::to_owned);
        let target = match ack_state {
            // A recall the clinic refused clears the mark; no state changes.
            "recall_refused" => None,
            other => SendStatus::from_contract(other),
        };
        let keep = SentChange {
            ack: Some(compact.to_owned()),
            ..SentChange::default()
        };
        let Some(target) = target else {
            return vec![keep];
        };
        let mut changes = Vec::new();
        let mut at = message.status;
        // A verified `filed` seen while still `received` implies the clinic collected it.
        if !at.may_become(target)
            && at.may_become(SendStatus::Collected)
            && SendStatus::Collected.may_become(target)
        {
            changes.push(SentChange {
                status: Some((SendStatus::Collected, None)),
                ..SentChange::default()
            });
            at = SendStatus::Collected;
        }
        if at == target || !at.may_become(target) {
            return vec![keep];
        }
        let reason = (target == SendStatus::Refused).then_some(reason).flatten();
        changes.push(SentChange {
            status: Some((target, reason)),
            ack: Some(compact.to_owned()),
            ..SentChange::default()
        });
        return changes;
    }
    // No acknowledgement: the portal's own word.
    let claim = match state.state.as_str() {
        "refused" => Some(SendStatus::Refused),
        "expired" => Some(SendStatus::Expired),
        _ => None,
    };
    match (claim, message.status) {
        // Before a signed `collected` the portal may say it ended (its refusal has no reason the
        // app could check, so none is kept).
        (Some(claim), SendStatus::Received) => vec![SentChange {
            status: Some((claim, None)),
            ..SentChange::default()
        }],
        // After it, the portal's word is only noted.
        (Some(claim), SendStatus::Collected | SendStatus::Filed) => vec![SentChange {
            portal_says: Some(claim),
            ..SentChange::default()
        }],
        _ => expire_by_app(message, now),
    }
}
