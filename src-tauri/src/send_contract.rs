//! `mycarlos-send/1`: the patient sends to the clinic (#282). The format is carlos-portal's
//! `docs/architecture/mycarlos-send.md` (approved and frozen 14 Dec 2026); the shared vectors are
//! `tests/fixtures/send-contract-v1.json`, byte-identical in carlos-portal, CARLOS and here (the
//! fixture tests pin its SHA-256).
//!
//! This module is the contract core only: the canonical bytes, the framing, the hash chain, the
//! nonces and AADs, the checks of every object the device reads or writes, and the signatures and
//! seals (`crypto`). It makes no network call and keeps nothing: the outbox, the sent record and the
//! screens come later (#282 slices 1f, 2, 3).
//!
//! Each check returns the reference's first reason, a stable name, in the reference's order
//! (`tests/send_contract_reference.py`), so the three implementations refuse the same input the same
//! way. One deliberate difference: the reference matches ids with Python's `re.match(...$)`, which
//! also accepts a trailing line feed; these checks take the whole text, as the contract says.
// Nothing outside the tests calls this yet: the outbox and the screens that do are #282 slice 1f.
#![cfg_attr(not(test), allow(dead_code))]

pub(crate) mod crypto;
#[cfg(test)]
mod fixture_tests;
pub(crate) mod json;
pub(crate) mod text;

use json::{b64u, b64url_decode, canonical, Value};
use sha2::{Digest, Sha256};
use text::{check_text, is_blank};

pub(crate) const VERSION: u64 = 1;
const KIB: u64 = 1024;
const MIB: u64 = 1024 * 1024;

pub(crate) const ENVELOPE_SEALED_MAX: u64 = 256 * KIB;
pub(crate) const BODY_MAX_BYTES: usize = 8192;
pub(crate) const ATTACHMENTS_MAX: usize = 10;
pub(crate) const NAME_MAX_CHARS: usize = 120;
pub(crate) const CHUNK_PLAIN_MAX: u64 = 4 * MIB;
pub(crate) const AEAD_TAG: u64 = 16;
pub(crate) const LIFETIME_MAX_SECONDS: u64 = 7 * 24 * 3600;
pub(crate) const CREATED_SKEW_SECONDS: u64 = 300;
pub(crate) const MANIFEST_MAX_BYTES: usize = 16 * KIB as usize;
pub(crate) const ACK_MAX_BYTES: usize = 4096;
pub(crate) const RECALL_MAX_BYTES: usize = 1024;
pub(crate) const INBOX_KEY_STATEMENT_MAX_BYTES: usize = 2048;
pub(crate) const INBOX_KEY_VALIDITY_MAX_DAYS: u64 = 30;
pub(crate) const OUTER_MAX_BYTES: usize = 16 * KIB as usize;
pub(crate) const CHUNKS_PER_ATTACHMENT_MAX: u64 = 128;
pub(crate) const SEALED_KEY_BYTES: usize = 80;
pub(crate) const REQUEST_MAX_BYTES: usize = 2048;
pub(crate) const REQUEST_LIFETIME_MAX_SECONDS: u64 = 30 * 24 * 3600;
pub(crate) const REQUEST_WORDS_MAX_BYTES: usize = 512;
pub(crate) const REQUEST_PROVIDER_MAX_CHARS: usize = 120;
/// The smallest sealed envelope: the compact signed form of the smallest valid envelope (no
/// attachment, a one-character body, the fixture's FAKE ids) and the tag. The reference derives it
/// (`min_sealed_envelope_size`); the fixture test checks this value against `envelope.min_sealed_size`.
pub(crate) const MIN_SEALED_ENVELOPE: u64 = 661;

/// What a deployment may turn on; it advertises its own working limits, never larger.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Phase {
    pub attachment_max_bytes: u64,
    pub message_max_bytes: u64,
    pub media_types: &'static [&'static str],
}

pub(crate) const PHASE1: Phase = Phase {
    attachment_max_bytes: 20 * MIB,
    message_max_bytes: 64 * MIB,
    media_types: &["application/pdf", "image/jpeg", "image/png", "image/heic"],
};

pub(crate) const PHASE2_VIDEO: Phase = Phase {
    attachment_max_bytes: 512 * MIB,
    message_max_bytes: 1024 * MIB,
    media_types: &[
        "application/pdf",
        "image/jpeg",
        "image/png",
        "image/heic",
        "video/mp4",
        "video/quicktime",
        "video/webm",
    ],
};

/// Each signed object's purpose, framed before its payload, so a signature made for one purpose
/// (or for a device assertion or a delivery manifest, signed by the same keys) never verifies as
/// another.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Domain {
    Envelope,
    Ack,
    Recall,
    InboxKey,
    Request,
}

impl Domain {
    pub(crate) fn prefix(self) -> &'static [u8] {
        match self {
            Domain::Envelope => b"mycarlos-send/1 envelope-signature",
            Domain::Ack => b"mycarlos-send/1 ack-signature",
            Domain::Recall => b"mycarlos-send/1 recall-signature",
            Domain::InboxKey => b"mycarlos-send/1 inbox-key-signature",
            Domain::Request => b"mycarlos-send/1 request-signature",
        }
    }
}

pub(crate) const REFUSAL_REASONS: &[&str] = &[
    "unsupported_version",
    "bad_signature",
    "device_not_accepted",
    "clinic_mismatch",
    "expired",
    "too_large",
    "type_not_allowed",
    "active_content",
    "scan_rejected",
    "scan_unavailable",
    "chain_mismatch",
    "hash_mismatch",
    "duplicate_message",
    "owner_group_missing",
    "not_enabled",
    "key_revoked",
    "no_such_request",
    "request_closed",
    "request_required",
    "request_limit_exceeded",
];
pub(crate) const RECALL_REFUSAL_REASONS: &[&str] = &["recall_too_late", "recall_unknown_message"];
pub(crate) const ACK_STATES: &[&str] = &[
    "collected",
    "filed",
    "refused",
    "recalled",
    "recall_refused",
];

/// The states the patient sees, and the only moves between them (the contract's "What each state
/// means"). "Recall requested" is a mark, not a state.
pub(crate) fn transitions(state: &str) -> &'static [&'static str] {
    match state {
        "queued" => &["sending", "cancelled"],
        "sending" => &["received", "cancelled", "expired", "refused"],
        "received" => &["collected", "refused", "expired", "recalled"],
        "collected" => &["filed", "refused", "recalled"],
        "filed" => &["recalled"],
        _ => &[],
    }
}

// --- bytes: framing, signing input, chain, nonces, AADs ---------------------------------------

/// Each part, preceded by its length as eight bytes, big endian (the delivery contract's frame).
pub(crate) use crate::portal_link::frame;

pub(crate) fn sha256(bytes: &[u8]) -> [u8; 32] {
    Sha256::digest(bytes).into()
}

/// The exact bytes a signature covers: the domain and the canonical payload, framed. Never the
/// base64 text, never the payload alone.
pub(crate) fn signing_input(domain: Domain, payload: &[u8]) -> Vec<u8> {
    frame(&[domain.prefix(), payload])
}

/// A UUID's 16 bytes (the ids are checked as UUID v4 text before they get here).
pub(crate) fn uuid_bytes(text: &str) -> [u8; 16] {
    *uuid::Uuid::parse_str(text)
        .expect("a checked UUID")
        .as_bytes()
}

pub(crate) fn chain_start(message_id: &str, attachment_id: &str, chunk_count: u64) -> [u8; 32] {
    sha256(&frame(&[
        b"mycarlos-send/1 chain-start",
        &uuid_bytes(message_id),
        &uuid_bytes(attachment_id),
        &chunk_count.to_be_bytes(),
    ]))
}

pub(crate) fn chain_link(previous: &[u8; 32], index: u64, chunk_sha256: &[u8; 32]) -> [u8; 32] {
    sha256(&frame(&[
        b"mycarlos-send/1 chain-link",
        previous,
        &index.to_be_bytes(),
        chunk_sha256,
    ]))
}

/// An attachment's head from the SHA-256 of each sealed chunk, in order: a dropped, repeated,
/// reordered or borrowed chunk changes it.
pub(crate) fn head_from_hashes(
    message_id: &str,
    attachment_id: &str,
    chunk_hashes: &[[u8; 32]],
) -> [u8; 32] {
    let mut head = chain_start(message_id, attachment_id, chunk_hashes.len() as u64);
    for (index, hash) in chunk_hashes.iter().enumerate() {
        head = chain_link(&head, index as u64, hash);
    }
    head
}

pub(crate) fn message_head(
    message_id: &str,
    sealed_envelope_sha256: &[u8; 32],
    attachment_heads: &[[u8; 32]],
) -> [u8; 32] {
    let id = uuid_bytes(message_id);
    let mut parts: Vec<&[u8]> = vec![b"mycarlos-send/1 message", &id, sealed_envelope_sha256];
    parts.extend(attachment_heads.iter().map(|head| head.as_slice()));
    sha256(&frame(&parts))
}

/// The attachment position for the envelope's nonce.
pub(crate) const ENVELOPE_ATTACHMENT_INDEX: u32 = u32::MAX;

/// 4 bytes of the attachment's position (all ones for the envelope), then 8 of the chunk's.
pub(crate) fn nonce(attachment_index: u32, chunk_index: u64) -> [u8; 12] {
    let mut out = [0; 12];
    out[..4].copy_from_slice(&attachment_index.to_be_bytes());
    out[4..].copy_from_slice(&chunk_index.to_be_bytes());
    out
}

pub(crate) fn chunk_aad(
    message_id: &str,
    attachment_id: &str,
    chunk_index: u64,
    chunk_count: u64,
) -> Vec<u8> {
    frame(&[
        b"mycarlos-send/1 chunk",
        &uuid_bytes(message_id),
        &uuid_bytes(attachment_id),
        &chunk_index.to_be_bytes(),
        &chunk_count.to_be_bytes(),
    ])
}

pub(crate) fn envelope_aad(
    message_id: &str,
    recipient_id: &str,
    device_key_id: &str,
    clinic_id: &str,
) -> Vec<u8> {
    frame(&[
        b"mycarlos-send/1 envelope",
        &uuid_bytes(message_id),
        recipient_id.as_bytes(),
        device_key_id.as_bytes(),
        clinic_id.as_bytes(),
    ])
}

/// The HPKE `info` of an upload request copy (clinic to device): its own, so a request copy never
/// opens as a delivery copy or the reverse.
pub(crate) const REQUEST_SEAL_INFO: &[u8] = b"carlos-emr/mycarlos-send/v1 request";
/// The HPKE `info` of the content key's seal to the clinic inbox key.
pub(crate) const KEY_SEAL_INFO: &[u8] = b"carlos-emr/mycarlos-send/v1";

pub(crate) fn request_aad(request_ref: &str, recipient_id: &str, device_key_id: &str) -> Vec<u8> {
    frame(&[
        b"mycarlos-send/1 request",
        request_ref.as_bytes(),
        recipient_id.as_bytes(),
        device_key_id.as_bytes(),
    ])
}

pub(crate) fn key_aad(
    message_id: &str,
    recipient_id: &str,
    device_key_id: &str,
    clinic_id: &str,
    sealed_envelope_sha256: &[u8; 32],
) -> Vec<u8> {
    frame(&[
        b"mycarlos-send/1 key",
        &uuid_bytes(message_id),
        recipient_id.as_bytes(),
        device_key_id.as_bytes(),
        clinic_id.as_bytes(),
        sealed_envelope_sha256,
    ])
}

/// The sealed bytes of `size` plaintext bytes: each 4 MiB chunk and its tag.
pub(crate) fn sealed_size(size: u64) -> u64 {
    size + size.div_ceil(CHUNK_PLAIN_MAX) * AEAD_TAG
}

pub(crate) fn inbox_key_kid(public_key: &[u8]) -> String {
    b64u(&sha256(public_key))
}

// --- field rules -------------------------------------------------------------------------------

fn uuid4(value: &Value) -> bool {
    let Some(text) = value.as_str() else {
        return false;
    };
    let b = text.as_bytes();
    let hex = |range: std::ops::Range<usize>| {
        b[range]
            .iter()
            .all(|c| c.is_ascii_digit() || (b'a'..=b'f').contains(c))
    };
    b.len() == 36
        && b[8] == b'-'
        && b[13] == b'-'
        && b[18] == b'-'
        && b[23] == b'-'
        && hex(0..8)
        && hex(9..13)
        && b[14] == b'4'
        && hex(15..18)
        && matches!(b[19], b'8' | b'9' | b'a' | b'b')
        && hex(20..23)
        && hex(24..36)
}

fn hex64(value: &Value) -> bool {
    value.as_str().is_some_and(|text| {
        text.len() == 64
            && text
                .bytes()
                .all(|c| c.is_ascii_digit() || (b'a'..=b'f').contains(&c))
    })
}

fn id_text(value: &Value) -> bool {
    value.as_str().is_some_and(|text| {
        (1..=128).contains(&text.len())
            && text
                .bytes()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'_' | b'.' | b':' | b'-'))
    })
}

fn base64url_chars(text: &str) -> bool {
    !text.is_empty()
        && text
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'_' | b'-'))
}

/// A clinic's random 128-bit handle: 22 characters of base64url.
fn opaque_ref(value: &Value) -> bool {
    value
        .as_str()
        .is_some_and(|text| text.len() == 22 && base64url_chars(text))
}

/// A compact signed form, `payload.signature`, so it cannot escape anything around it.
fn manifest_form(text: &str) -> bool {
    text.split_once('.')
        .is_some_and(|(payload, signature)| base64url_chars(payload) && base64url_chars(signature))
}

fn int(value: &Value) -> Option<u64> {
    value.as_int()
}

fn field<'a>(obj: &'a Value, name: &str) -> &'a Value {
    obj.get(name)
        .expect("checked: every listed field is present")
}

/// `v` is exactly the integer 1: not true, not 1.0, not "1", not null.
fn version_ok(obj: &Value) -> bool {
    obj.get("v").and_then(Value::as_int) == Some(VERSION)
}

/// The first three steps every object shares: an object, its version (when present), exactly its
/// fields.
fn shape(obj: &Value, fields: &[&str]) -> Result<(), String> {
    let Some(keys) = obj.keys() else {
        return Err("not_object".into());
    };
    if obj.get("v").is_some() && !version_ok(obj) {
        return Err("unsupported_version".into());
    }
    let mut keys = keys;
    keys.sort_unstable();
    let mut wanted = fields.to_vec();
    wanted.sort_unstable();
    if keys != wanted {
        return Err("unknown_or_missing_field".into());
    }
    Ok(())
}

/// Each object's ceiling counts its canonical payload bytes, checked before the field rules.
fn over_ceiling(obj: &Value, limit: usize) -> bool {
    canonical(obj).len() > limit
}

fn fail<T>(reason: &str) -> Result<T, String> {
    Err(reason.to_owned())
}

/// The lifetime rules with a clock (the reference's `check_times`).
pub(crate) fn check_times(
    created_at: &Value,
    expires_at: &Value,
    now: &Value,
) -> Result<(), String> {
    let (Some(created), Some(expires), Some(now)) = (int(created_at), int(expires_at), int(now))
    else {
        return fail("bad_number");
    };
    lifetime(created, expires)?;
    if created > now + CREATED_SKEW_SECONDS {
        return fail("bad_time");
    }
    if expires <= now {
        return fail("expired");
    }
    Ok(())
}

fn lifetime(created: u64, expires: u64) -> Result<(), String> {
    if expires <= created {
        return fail("bad_lifetime");
    }
    if expires - created > LIFETIME_MAX_SECONDS {
        return fail("lifetime_too_long");
    }
    Ok(())
}

/// A send names the upload request it answers; null (no request) only while the clinic's any-time
/// switch is on.
fn check_request_ref(value: &Value, anytime: bool) -> Result<(), String> {
    if value.is_null() {
        return if anytime {
            Ok(())
        } else {
            fail("request_required")
        };
    }
    if !opaque_ref(value) {
        return fail("bad_ref");
    }
    Ok(())
}

/// Text the app may show: the reference's `check_text`, for the fixture's `text_cases`.
pub(crate) fn check_text_value(value: &Value, name: bool) -> Result<(), String> {
    let Some(text) = value.as_str() else {
        return fail("bad_text");
    };
    check_text(text, name).map_or(Ok(()), fail)
}

// --- the objects -------------------------------------------------------------------------------

const OUTER_FIELDS: &[&str] = &[
    "attachment_count",
    "attachments",
    "chain_head",
    "chunk_total",
    "clinic_id",
    "created_at",
    "device_key_id",
    "envelope_sha256",
    "envelope_size",
    "expires_at",
    "kind",
    "message_id",
    "recipient_id",
    "request_ref",
    "sealed_key",
    "sealed_key_kid",
    "total_size",
    "typ",
    "v",
];
const VISIBLE_ATTACHMENT_FIELDS: &[&str] = &[
    "attachment_id",
    "chain_head",
    "chunk_count",
    "index",
    "size",
];
const ENVELOPE_FIELDS: &[&str] = &[
    "attachments",
    "body",
    "clinic_id",
    "conversation_id",
    "created_at",
    "device_key_id",
    "expires_at",
    "in_reply_to",
    "message_id",
    "recipient_id",
    "request_ref",
    "typ",
    "v",
];
const ATTACHMENT_FIELDS: &[&str] = &[
    "attachment_id",
    "chain_head",
    "chunk_count",
    "chunk_size",
    "media_type",
    "name",
    "provenance",
    "sha256",
    "size",
];
const ACK_FIELDS: &[&str] = &[
    "at",
    "chain_head",
    "clinic_id",
    "device_key_id",
    "kid",
    "message_id",
    "reason",
    "recipient_id",
    "ref",
    "scan",
    "state",
    "typ",
    "v",
];
const RECALL_FIELDS: &[&str] = &[
    "at",
    "chain_head",
    "clinic_id",
    "device_key_id",
    "message_id",
    "recipient_id",
    "typ",
    "v",
];
const INBOX_KEY_FIELDS: &[&str] = &[
    "clinic_id",
    "kid",
    "not_after",
    "not_before",
    "public_key",
    "serial",
    "signer_kid",
    "status",
    "typ",
    "v",
];
const REQUEST_FIELDS: &[&str] = &[
    "clinic_id",
    "created_at",
    "expires_at",
    "kid",
    "max_bytes",
    "max_files",
    "need",
    "provider",
    "recipient_id",
    "request_ref",
    "typ",
    "v",
    "why",
];

/// The outer record (the body of `POST /sends`, visible to the portal). The app checks what it
/// builds before it sends it; the portal runs the same rules.
pub(crate) fn check_outer(
    obj: &Value,
    working: &Phase,
    now: Option<&Value>,
    anytime: bool,
) -> Result<(), String> {
    shape(obj, OUTER_FIELDS)?;
    if over_ceiling(obj, OUTER_MAX_BYTES) {
        return fail("object_too_large");
    }
    let kind = field(obj, "kind").as_str();
    if field(obj, "typ").as_str() != Some("mycarlos-send-outer")
        || !matches!(kind, Some("message" | "documents"))
    {
        return fail("bad_type");
    }
    if !uuid4(field(obj, "message_id")) {
        return fail("bad_id");
    }
    for name in [
        "clinic_id",
        "recipient_id",
        "device_key_id",
        "sealed_key_kid",
    ] {
        if !id_text(field(obj, name)) {
            return fail("bad_id");
        }
    }
    check_request_ref(field(obj, "request_ref"), anytime)?;
    for name in ["chain_head", "envelope_sha256"] {
        if !hex64(field(obj, name)) {
            return fail("bad_hash");
        }
    }
    let sealed_key = field(obj, "sealed_key").as_str().and_then(b64url_decode);
    if sealed_key.map(|raw| raw.len()) != Some(SEALED_KEY_BYTES) {
        return fail("bad_sealed_key");
    }
    let mut numbers = [0u64; 5];
    for (slot, name) in numbers.iter_mut().zip([
        "created_at",
        "expires_at",
        "envelope_size",
        "total_size",
        "chunk_total",
    ]) {
        *slot = int(field(obj, name)).ok_or_else(|| "bad_number".to_owned())?;
    }
    let [created, expires, envelope_size, total_size, chunk_total] = numbers;
    match now {
        Some(now) => check_times(field(obj, "created_at"), field(obj, "expires_at"), now)?,
        None => lifetime(created, expires)?,
    }
    if !(MIN_SEALED_ENVELOPE..=ENVELOPE_SEALED_MAX).contains(&envelope_size) {
        return fail("envelope_size");
    }
    let Some(count) = int(field(obj, "attachment_count")) else {
        return fail("bad_number");
    };
    let items = match field(obj, "attachments") {
        Value::Arr(items) if items.len() as u64 == count => items,
        _ => return fail("attachment_count"),
    };
    if items.len() > ATTACHMENTS_MAX {
        return fail("too_many_attachments");
    }
    if (kind == Some("message")) != items.is_empty() {
        return fail("kind_mismatch");
    }
    let chunk = CHUNK_PLAIN_MAX + AEAD_TAG;
    let (mut chunks, mut size) = (0u64, envelope_size);
    let mut seen = Vec::new();
    for (position, item) in items.iter().enumerate() {
        let mut keys = item
            .keys()
            .ok_or_else(|| "unknown_or_missing_field".to_owned())?;
        keys.sort_unstable();
        if keys != VISIBLE_ATTACHMENT_FIELDS {
            return fail("unknown_or_missing_field");
        }
        let Some(index) = int(field(item, "index")) else {
            return fail("bad_number");
        };
        if index != position as u64 {
            return fail("attachment_order");
        }
        let id = field(item, "attachment_id");
        if !uuid4(id) {
            return fail("bad_id");
        }
        if seen.contains(&id) {
            return fail("duplicate_attachment_id");
        }
        seen.push(id);
        if !hex64(field(item, "chain_head")) {
            return fail("bad_hash");
        }
        let count = match int(field(item, "chunk_count")) {
            Some(count) if (1..=CHUNKS_PER_ATTACHMENT_MAX).contains(&count) => count,
            _ => return fail("bad_chunk_count"),
        };
        let Some(item_size) = int(field(item, "size")) else {
            return fail("bad_size");
        };
        // Every chunk but the last is full: the sealed size is bounded on both sides by the count.
        if !((count - 1) * chunk + AEAD_TAG + 1..=count * chunk).contains(&item_size) {
            return fail("bad_size");
        }
        if item_size > working.attachment_max_bytes + count * AEAD_TAG {
            return fail("too_large");
        }
        chunks += count;
        size += item_size;
    }
    if chunks != chunk_total || size != total_size {
        return fail("totals_mismatch");
    }
    if total_size > working.message_max_bytes + ENVELOPE_SEALED_MAX {
        return fail("too_large");
    }
    Ok(())
}

/// The envelope (sealed; the portal never sees it). The app checks the one it builds; CARLOS
/// checks it again after opening and verifying it.
pub(crate) fn check_envelope(obj: &Value, working: &Phase, anytime: bool) -> Result<(), String> {
    shape(obj, ENVELOPE_FIELDS)?;
    if field(obj, "typ").as_str() != Some("mycarlos-send-envelope") {
        return fail("bad_type");
    }
    for name in ["message_id", "conversation_id"] {
        if !uuid4(field(obj, name)) {
            return fail("bad_id");
        }
    }
    // v1 has no replies (in_reply_to is null), so every message starts its own conversation.
    if field(obj, "conversation_id") != field(obj, "message_id") {
        return fail("bad_conversation");
    }
    for name in ["clinic_id", "recipient_id", "device_key_id"] {
        if !id_text(field(obj, name)) {
            return fail("bad_id");
        }
    }
    check_request_ref(field(obj, "request_ref"), anytime)?;
    if !field(obj, "in_reply_to").is_null() {
        return fail("reply_not_supported");
    }
    let (Some(created), Some(expires)) =
        (int(field(obj, "created_at")), int(field(obj, "expires_at")))
    else {
        return fail("bad_number");
    };
    lifetime(created, expires)?;
    let body = match field(obj, "body").as_str() {
        Some(body) if body.len() <= BODY_MAX_BYTES => body,
        _ => return fail("body_too_long"),
    };
    if let Some(reason) = check_text(body, false) {
        return Err(format!("body_{reason}"));
    }
    let items = match field(obj, "attachments") {
        Value::Arr(items) if items.len() <= ATTACHMENTS_MAX => items,
        _ => return fail("too_many_attachments"),
    };
    if is_blank(body) && items.is_empty() {
        return fail("empty_message");
    }
    let mut seen = Vec::new();
    let mut total = 0u64;
    for item in items {
        let mut keys = item
            .keys()
            .ok_or_else(|| "unknown_or_missing_field".to_owned())?;
        keys.sort_unstable();
        if keys != ATTACHMENT_FIELDS {
            return fail("unknown_or_missing_field");
        }
        let id = field(item, "attachment_id");
        if !uuid4(id) {
            return fail("bad_id");
        }
        if seen.contains(&id) {
            return fail("duplicate_attachment_id");
        }
        seen.push(id);
        let name = match field(item, "name").as_str() {
            Some(name)
                if (1..=NAME_MAX_CHARS).contains(&name.chars().count())
                    && !name.contains(['/', '\\', ':', '\0'])
                    && name != "."
                    && name != ".." =>
            {
                name
            }
            _ => return fail("bad_name"),
        };
        if let Some(reason) = check_text(name, true) {
            return Err(format!("name_{reason}"));
        }
        let media_type = field(item, "media_type").as_str();
        if !media_type.is_some_and(|t| working.media_types.contains(&t)) {
            return fail("type_not_allowed");
        }
        let size = match int(field(item, "size")) {
            Some(size) if (1..=working.attachment_max_bytes).contains(&size) => size,
            _ => return fail("too_large"),
        };
        total += size;
        if !hex64(field(item, "sha256")) || !hex64(field(item, "chain_head")) {
            return fail("bad_hash");
        }
        if int(field(item, "chunk_size")) != Some(CHUNK_PLAIN_MAX) {
            return fail("bad_chunk_size");
        }
        if int(field(item, "chunk_count")) != Some(size.div_ceil(CHUNK_PLAIN_MAX)) {
            return fail("bad_chunk_count");
        }
        let provenance = field(item, "provenance");
        let kind = provenance.get("kind").and_then(Value::as_str);
        let mut keys = provenance.keys().unwrap_or_default();
        keys.sort_unstable();
        match kind {
            Some("patient-original") if keys == ["kind"] => {}
            Some("clinic-signed-copy") if keys == ["delivery_id", "kind", "manifest"] => {
                if !uuid4(field(provenance, "delivery_id")) {
                    return fail("bad_id");
                }
                let manifest = field(provenance, "manifest").as_str();
                if !manifest.is_some_and(|m| m.len() <= MANIFEST_MAX_BYTES && manifest_form(m)) {
                    return fail("bad_manifest");
                }
                if media_type != Some("application/pdf") {
                    return fail("type_not_allowed");
                }
            }
            _ => return fail("bad_provenance"),
        }
    }
    if total > working.message_max_bytes {
        return fail("too_large");
    }
    Ok(())
}

/// The envelope (signed) and the outer record (what the portal held) describe the same message.
/// Both have passed their own checks.
pub(crate) fn check_pair(outer: &Value, envelope: &Value) -> Result<(), String> {
    if field(outer, "message_id") != field(envelope, "message_id") {
        return fail("pair_message");
    }
    for name in [
        "clinic_id",
        "recipient_id",
        "device_key_id",
        "created_at",
        "expires_at",
        "request_ref",
    ] {
        if field(outer, name) != field(envelope, name) {
            return Err(format!("pair_{name}"));
        }
    }
    let (Value::Arr(visible), Value::Arr(described)) =
        (field(outer, "attachments"), field(envelope, "attachments"))
    else {
        return fail("pair_attachment_count");
    };
    if int(field(outer, "attachment_count")) != Some(described.len() as u64)
        || visible.len() != described.len()
    {
        return fail("pair_attachment_count");
    }
    for (seen, said) in visible.iter().zip(described) {
        let sealed = int(field(said, "size")).map(sealed_size);
        if field(seen, "attachment_id") != field(said, "attachment_id")
            || field(seen, "chain_head") != field(said, "chain_head")
            || field(seen, "chunk_count") != field(said, "chunk_count")
            || int(field(seen, "size")) != sealed
        {
            return fail("pair_attachment");
        }
    }
    Ok(())
}

/// The `scan` an acknowledgement must carry: clean on every filed, rejected on a scan refusal,
/// null otherwise.
fn ack_scan(state: Option<&str>, reason: &Value) -> Value {
    match (state, reason.as_str()) {
        (Some("filed"), _) => "clean".into(),
        (Some("refused"), Some("scan_rejected")) => "rejected".into(),
        _ => Value::Null,
    }
}

/// An acknowledgement, after its signature by a pinned clinic key has verified.
pub(crate) fn check_ack(obj: &Value) -> Result<(), String> {
    shape(obj, ACK_FIELDS)?;
    if over_ceiling(obj, ACK_MAX_BYTES) {
        return fail("object_too_large");
    }
    let state = field(obj, "state").as_str();
    if field(obj, "typ").as_str() != Some("mycarlos-send-ack")
        || !state.is_some_and(|s| ACK_STATES.contains(&s))
    {
        return fail("bad_type");
    }
    let reason = field(obj, "reason");
    let needs_reason = matches!(state, Some("refused" | "recall_refused"));
    if needs_reason == reason.is_null() {
        return fail("reason_mismatch");
    }
    let allowed = if state == Some("refused") {
        REFUSAL_REASONS
    } else {
        RECALL_REFUSAL_REASONS
    };
    if needs_reason && !reason.as_str().is_some_and(|r| allowed.contains(&r)) {
        return fail("bad_reason");
    }
    if *field(obj, "scan") != ack_scan(state, reason) {
        return fail("scan_mismatch");
    }
    if !uuid4(field(obj, "message_id")) {
        return fail("bad_id");
    }
    for name in ["clinic_id", "recipient_id", "device_key_id", "kid"] {
        if !id_text(field(obj, name)) {
            return fail("bad_id");
        }
    }
    if !opaque_ref(field(obj, "ref")) {
        return fail("bad_ref");
    }
    if !hex64(field(obj, "chain_head")) {
        return fail("bad_hash");
    }
    if int(field(obj, "at")).is_none() {
        return fail("bad_number");
    }
    Ok(())
}

/// A recall request (the device builds it; CARLOS checks it after the device signature).
pub(crate) fn check_recall(obj: &Value) -> Result<(), String> {
    shape(obj, RECALL_FIELDS)?;
    if over_ceiling(obj, RECALL_MAX_BYTES) {
        return fail("object_too_large");
    }
    if field(obj, "typ").as_str() != Some("mycarlos-send-recall") {
        return fail("bad_type");
    }
    if !uuid4(field(obj, "message_id")) {
        return fail("bad_id");
    }
    for name in ["clinic_id", "recipient_id", "device_key_id"] {
        if !id_text(field(obj, name)) {
            return fail("bad_id");
        }
    }
    if !hex64(field(obj, "chain_head")) {
        return fail("bad_hash");
    }
    if int(field(obj, "at")).is_none() {
        return fail("bad_number");
    }
    Ok(())
}

/// A verified recall is about THIS message: every identifying field equal to the outer record's.
pub(crate) fn check_recall_binding(recall: &Value, outer: &Value) -> Result<(), String> {
    for name in [
        "message_id",
        "chain_head",
        "clinic_id",
        "recipient_id",
        "device_key_id",
    ] {
        if field(recall, name) != field(outer, name) {
            return Err(format!("recall_{name}"));
        }
    }
    Ok(())
}

/// What the device has kept for one link's inbox key statements: the highest serial it ever
/// accepted, the kid that serial named, and every kid it ever saw revoked.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct InboxKeyMark {
    pub serial: u64,
    pub kid: String,
    pub revoked_kids: Vec<String>,
}

/// A clinic inbox key statement, after its signature by a pinned clinic key has verified: the app
/// seals only to an active key, inside its validity, for the link's clinic, never rolled back.
pub(crate) fn check_inbox_key(
    obj: &Value,
    now: u64,
    link_clinic_id: &str,
    known: Option<&InboxKeyMark>,
) -> Result<(), String> {
    shape(obj, INBOX_KEY_FIELDS)?;
    if over_ceiling(obj, INBOX_KEY_STATEMENT_MAX_BYTES) {
        return fail("object_too_large");
    }
    let status = field(obj, "status").as_str();
    if field(obj, "typ").as_str() != Some("mycarlos-send-inbox-key")
        || !matches!(status, Some("active" | "revoked"))
    {
        return fail("bad_type");
    }
    for name in ["clinic_id", "kid", "signer_kid"] {
        if !id_text(field(obj, name)) {
            return fail("bad_id");
        }
    }
    let Some(public_key) = field(obj, "public_key")
        .as_str()
        .and_then(b64url_decode)
        .filter(|raw| raw.len() == 32)
    else {
        return fail("bad_public_key");
    };
    let kid = field(obj, "kid").as_str().unwrap_or_default();
    if kid != inbox_key_kid(&public_key) {
        return fail("kid_mismatch");
    }
    if field(obj, "clinic_id").as_str() != Some(link_clinic_id) {
        return fail("clinic_mismatch");
    }
    let serial = match int(field(obj, "serial")) {
        Some(serial) if serial >= 1 => serial,
        _ => return fail("bad_serial"),
    };
    if let Some(known) = known {
        if serial < known.serial {
            return fail("serial_rollback");
        }
        if status == Some("active") && known.revoked_kids.iter().any(|k| k == kid) {
            return fail("revoked_wins");
        }
        if serial == known.serial && kid != known.kid {
            return fail("serial_reused");
        }
    }
    let (Some(not_before), Some(not_after)) =
        (int(field(obj, "not_before")), int(field(obj, "not_after")))
    else {
        return fail("bad_number");
    };
    if not_after <= not_before {
        return fail("bad_validity");
    }
    if not_after - not_before > INBOX_KEY_VALIDITY_MAX_DAYS * 86_400 {
        return fail("validity_too_long");
    }
    if status == Some("revoked") {
        return fail("revoked");
    }
    if now < not_before {
        return fail("not_yet_valid");
    }
    if now >= not_after {
        return fail("expired");
    }
    Ok(())
}

/// An upload request, after it has been opened with the device's own key and its signature by a
/// pinned clinic key has verified. A request that fails here is not shown.
pub(crate) fn check_request(
    obj: &Value,
    now: Option<u64>,
    link_clinic_id: &str,
    link_recipient_id: &str,
    working: &Phase,
) -> Result<(), String> {
    shape(obj, REQUEST_FIELDS)?;
    if over_ceiling(obj, REQUEST_MAX_BYTES) {
        return fail("object_too_large");
    }
    if field(obj, "typ").as_str() != Some("mycarlos-send-request") {
        return fail("bad_type");
    }
    if !opaque_ref(field(obj, "request_ref")) {
        return fail("bad_ref");
    }
    for name in ["clinic_id", "recipient_id", "kid"] {
        if !id_text(field(obj, name)) {
            return fail("bad_id");
        }
    }
    if field(obj, "clinic_id").as_str() != Some(link_clinic_id) {
        return fail("clinic_mismatch");
    }
    if field(obj, "recipient_id").as_str() != Some(link_recipient_id) {
        return fail("recipient_mismatch");
    }
    let provider = match field(obj, "provider").as_str() {
        Some(p) if (1..=REQUEST_PROVIDER_MAX_CHARS).contains(&p.chars().count()) => p,
        _ => return fail("bad_provider"),
    };
    if let Some(reason) = check_text(provider, true) {
        return Err(format!("provider_{reason}"));
    }
    for name in ["need", "why"] {
        let words = match field(obj, name).as_str() {
            Some(words) if !is_blank(words) => words,
            _ => return Err(format!("{name}_empty")),
        };
        if words.len() > REQUEST_WORDS_MAX_BYTES {
            return Err(format!("{name}_too_long"));
        }
        if let Some(reason) = check_text(words, false) {
            return Err(format!("{name}_{reason}"));
        }
    }
    let (Some(created), Some(expires)) =
        (int(field(obj, "created_at")), int(field(obj, "expires_at")))
    else {
        return fail("bad_number");
    };
    if expires <= created {
        return fail("bad_lifetime");
    }
    if expires - created > REQUEST_LIFETIME_MAX_SECONDS {
        return fail("lifetime_too_long");
    }
    if !int(field(obj, "max_files")).is_some_and(|n| (1..=ATTACHMENTS_MAX as u64).contains(&n)) {
        return fail("bad_limit");
    }
    if !int(field(obj, "max_bytes")).is_some_and(|n| (1..=working.message_max_bytes).contains(&n)) {
        return fail("bad_limit");
    }
    if let Some(now) = now {
        if created > now + CREATED_SKEW_SECONDS {
            return fail("bad_time");
        }
        if expires <= now {
            return fail("expired");
        }
    }
    Ok(())
}
