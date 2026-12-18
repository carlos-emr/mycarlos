//! The sent record (#282, `mycarlos-send/1`, format 22): what the patient sent to a clinic, kept in
//! the encrypted manifest so that it survives a lock, a restart and a backup.
//!
//! - **Written before the network is used.** A send is sealed in memory first; its record, with its
//!   `message_id` and chain head, is committed as `queued` before the first request leaves the
//!   device. So every message that may have reached the portal has a record.
//! - **States are the contract's** (`send_contract::transitions`), and the words the patient sees
//!   come from them alone. A clinic state (`collected`, `filed`, `refused` after collection,
//!   `recalled`) is only ever set from an acknowledgement whose signature verified against the
//!   link's pinned keys; that acknowledgement is kept here, as received, as proof. One that did not
//!   verify changes nothing and is only marked as seen (`unverified_ack_at_ms`), until a verified
//!   `filed` clears that mark.
//! - **Interrupted, never resumed.** The content key is never stored. A lock, a restart or a crash
//!   ends a send that was under way: the next look at the sent record marks it `cancelled` with the
//!   reason `interrupted` ("not sent: interrupted") and asks the portal to cancel what it holds.
//! - **History events carry ids and states only**: never the patient's text, a file name or the
//!   clinic's words.
//! - **Bounded.** At most `MAX_SENT_MESSAGES` messages and `SENT_RECORD_MAX_BYTES` of them; past
//!   either, the oldest settled messages are pruned first and counted in `pruned`, which the screen
//!   says. A message still under way is never pruned; if nothing can be pruned, a new send is
//!   refused.
//! - **The inbox key high-water mark** of each link (the highest statement serial accepted, its
//!   kid, and every kid seen revoked) is kept here too, so that a portal cannot roll a link back to
//!   an older or revoked clinic inbox key across a restart.

use super::*;
use crate::send_contract::InboxKeyMark;

/// At most this many messages are kept (the contract's "about 200").
pub(crate) const MAX_SENT_MESSAGES: usize = 200;
/// And at most this many bytes of them as stored, so that the record cannot crowd the manifest
/// (`MAX_MANIFEST_BYTES`): 200 messages of the largest size the contract allows would not fit.
pub(crate) const SENT_RECORD_MAX_BYTES: usize = 4 * 1024 * 1024;
/// A message moves through at most five clinic states; room for a repeated one.
pub(crate) const MAX_ACKS: usize = 8;
/// A compact clinic-signed object as kept: a request (2 KiB payload) or an acknowledgement (4 KiB)
/// in base64url, with its signature.
const MAX_COMPACT_CHARS: usize = 8 * 1024;
/// The kids a link has seen revoked; a clinic rotating its inbox key monthly needs a few a year.
pub(crate) const MAX_REVOKED_KIDS: usize = 64;
/// Why a message was cancelled by the app, besides the clinic's own reasons.
pub(crate) const CANCEL_REASONS: &[&str] = &[
    // A lock, a restart or a crash ended it ("not sent: interrupted").
    "interrupted",
    // Its clinic link was removed or stopped before it was sent ("not sent: link removed").
    "link_removed",
    // The portal answered that the request's window was lost (the one 404), so it was cancelled
    // there and the patient may send again as a new message.
    "window_closed",
    // The portal refused a part of the upload outright (not the clinic: nothing reached it), such
    // as an outer record it would not take ("not sent: the clinic's portal refused it").
    "portal_refused",
];

/// Where a message is. The contract's states, by the same names on the wire.
#[cfg_attr(test, derive(Debug))]
#[derive(Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum SendStatus {
    Queued,
    Sending,
    Received,
    Collected,
    Filed,
    Refused,
    Expired,
    Recalled,
    Cancelled,
}

impl SendStatus {
    pub(crate) fn as_contract(self) -> &'static str {
        match self {
            SendStatus::Queued => "queued",
            SendStatus::Sending => "sending",
            SendStatus::Received => "received",
            SendStatus::Collected => "collected",
            SendStatus::Filed => "filed",
            SendStatus::Refused => "refused",
            SendStatus::Expired => "expired",
            SendStatus::Recalled => "recalled",
            SendStatus::Cancelled => "cancelled",
        }
    }

    pub(crate) fn from_contract(state: &str) -> Option<Self> {
        Some(match state {
            "queued" => SendStatus::Queued,
            "sending" => SendStatus::Sending,
            "received" => SendStatus::Received,
            "collected" => SendStatus::Collected,
            "filed" => SendStatus::Filed,
            "refused" => SendStatus::Refused,
            "expired" => SendStatus::Expired,
            "recalled" => SendStatus::Recalled,
            "cancelled" => SendStatus::Cancelled,
            _ => return None,
        })
    }

    /// Whether the contract's state table lets a message go from this state to `next`.
    pub(crate) fn may_become(self, next: SendStatus) -> bool {
        crate::send_contract::transitions(self.as_contract()).contains(&next.as_contract())
    }

    /// No state follows this one.
    pub(crate) fn is_final(self) -> bool {
        crate::send_contract::transitions(self.as_contract()).is_empty()
    }

    /// The upload may still be running in this run of the app.
    pub(crate) fn is_under_way(self) -> bool {
        matches!(self, SendStatus::Queued | SendStatus::Sending)
    }
}

/// One file of a message, as described in its signed envelope. A file from the vault keeps its
/// record id (Q3); its bytes are not copied.
#[cfg_attr(test, derive(Debug))]
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct SentAttachment {
    pub attachment_id: Uuid,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub record_id: Option<Uuid>,
    pub name: String,
    pub media_type: String,
    pub size: u64,
    pub sha256: String,
    pub chunk_count: u64,
    pub chain_head: String,
}
redact_debug!(SentAttachment);

/// One message the patient sent, or began to send.
#[cfg_attr(test, derive(Debug))]
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct SentMessage {
    /// Also its `conversation_id`: v1 has no replies.
    pub message_id: Uuid,
    pub link_id: Uuid,
    pub profile_id: Uuid,
    /// The upload request it answers; none for an any-time message.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub request_ref: Option<String>,
    /// That request as the clinic signed it (compact), kept so the sent record can say what was
    /// asked, and as proof.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub request: Option<String>,
    /// The envelope's own times, Unix seconds.
    pub created_at: u64,
    pub expires_at: u64,
    pub queued_at_ms: u64,
    pub status: SendStatus,
    pub status_at_ms: u64,
    /// For `refused`, the clinic's reason (the contract's fixed list); for `cancelled`, the app's
    /// (`CANCEL_REASONS`); otherwise none.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
    /// The patient's own text (none in slice 1: one file and no words).
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub body: String,
    pub attachments: Vec<SentAttachment>,
    /// The message's chain head, hex: what every acknowledgement must name.
    pub chain_head: String,
    /// The clinic's signed acknowledgements, compact, as received, each verified before it was kept.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub acks: Vec<String>,
    /// When an acknowledgement that did not verify was last seen. It changed nothing.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub unverified_ack_at_ms: Option<u64>,
    /// After a signed `collected`, what the portal alone claims (`refused` or `expired`), shown as
    /// "the portal says ..." and never as a state.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub portal_says: Option<SendStatus>,
    /// A cancel is still owed to the portal (a lock or restart interrupted the upload).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub portal_cancel_pending: bool,
    /// How many times this run of the app started or resumed the upload.
    pub attempts: u32,
}
redact_debug!(SentMessage);

/// The inbox key high-water mark of one link, as stored.
#[cfg_attr(test, derive(Debug))]
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct StoredInboxKeyMark {
    pub link_id: Uuid,
    pub serial: u64,
    pub kid: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub revoked_kids: Vec<String>,
}

impl StoredInboxKeyMark {
    pub(crate) fn mark(&self) -> InboxKeyMark {
        InboxKeyMark {
            serial: self.serial,
            kid: self.kid.clone(),
            revoked_kids: self.revoked_kids.clone(),
        }
    }
}

/// The sent record: format 22's one manifest field.
#[cfg_attr(test, derive(Debug))]
#[derive(Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct SentRecord {
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub messages: Vec<SentMessage>,
    /// How many settled messages were pruned to keep the record bounded.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub pruned: u64,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub inbox_key_marks: Vec<StoredInboxKeyMark>,
}

fn is_zero(n: &u64) -> bool {
    *n == 0
}

impl SentRecord {
    pub fn is_empty(&self) -> bool {
        self.messages.is_empty() && self.pruned == 0 && self.inbox_key_marks.is_empty()
    }

    fn stored_bytes(&self) -> usize {
        serde_json::to_vec(&self.messages).map_or(usize::MAX, |bytes| bytes.len())
    }

    /// Prunes settled messages, oldest first (final states before `filed`, which a recall could
    /// still change), until one more message fits. Returns how many went, or `None` when nothing
    /// that may be pruned is left and the record is still full.
    fn make_room_for(&mut self, incoming: &SentMessage) -> Option<u64> {
        let incoming_bytes = serde_json::to_vec(incoming).map_or(usize::MAX, |b| b.len() + 1);
        let mut pruned = 0;
        while self.messages.len() >= MAX_SENT_MESSAGES
            || self.stored_bytes().saturating_add(incoming_bytes) > SENT_RECORD_MAX_BYTES
        {
            let oldest = |filed: bool| {
                self.messages
                    .iter()
                    .enumerate()
                    .filter(|(_, m)| {
                        if filed {
                            m.status == SendStatus::Filed
                        } else {
                            m.status.is_final()
                        }
                    })
                    .min_by_key(|(_, m)| (m.queued_at_ms, m.message_id))
                    .map(|(index, _)| index)
            };
            let index = oldest(false).or_else(|| oldest(true))?;
            self.messages.remove(index);
            pruned += 1;
        }
        Some(pruned)
    }
}

/// The next mark after a statement whose signature verified against the link's pinned keys:
/// the highest serial and its kid, and the kid added to the revoked list when the statement
/// revokes it (deduplicated, bounded: the oldest revoked kids go first past the bound, which only
/// weakens the rule for kids that old).
pub(crate) fn next_inbox_key_mark(
    known: Option<&InboxKeyMark>,
    serial: u64,
    kid: &str,
    revoked: bool,
) -> InboxKeyMark {
    let mut next = known.cloned().unwrap_or_default();
    if known.is_none() || serial > next.serial {
        next.serial = serial;
        next.kid = kid.to_owned();
    }
    if revoked && !next.revoked_kids.iter().any(|k| k == kid) {
        next.revoked_kids.push(kid.to_owned());
        if next.revoked_kids.len() > MAX_REVOKED_KIDS {
            let excess = next.revoked_kids.len() - MAX_REVOKED_KIDS;
            next.revoked_kids.drain(..excess);
        }
    }
    next
}

fn hex64(text: &str) -> bool {
    text.len() == 64
        && text
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

fn compact(text: &str) -> bool {
    let mut parts = text.split('.');
    let base64url = |part: &str| {
        !part.is_empty()
            && part
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
    };
    text.len() <= MAX_COMPACT_CHARS
        && parts.next().is_some_and(base64url)
        && parts.next().is_some_and(base64url)
        && parts.next().is_none()
}

fn request_ref(text: &str) -> bool {
    text.len() == 22
        && text
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
}

fn valid_kid(text: &str) -> bool {
    (1..=128).contains(&text.len())
        && text
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"_.:-".contains(&b))
}

fn valid_message(message: &SentMessage, profiles: &HashSet<Uuid>) -> bool {
    use crate::send_contract::{ATTACHMENTS_MAX, BODY_MAX_BYTES, NAME_MAX_CHARS, REFUSAL_REASONS};
    let reason_ok = match (message.status, message.reason.as_deref()) {
        (SendStatus::Refused, Some(reason)) => REFUSAL_REASONS.contains(&reason),
        (SendStatus::Cancelled, Some(reason)) => CANCEL_REASONS.contains(&reason),
        (SendStatus::Cancelled, None) => true,
        (_, None) => true,
        _ => false,
    };
    reason_ok
        && profiles.contains(&message.profile_id)
        && message.request_ref.as_deref().is_none_or(request_ref)
        && message.request.as_deref().is_none_or(compact)
        && message.expires_at > message.created_at
        && message.body.len() <= BODY_MAX_BYTES
        && (1..=ATTACHMENTS_MAX).contains(&message.attachments.len())
        && message.attachments.iter().all(|a| {
            (1..=NAME_MAX_CHARS).contains(&a.name.chars().count())
                && (1..=128).contains(&a.media_type.len())
                && hex64(&a.sha256)
                && hex64(&a.chain_head)
                && a.chunk_count >= 1
                && a.chunk_count <= crate::send_contract::CHUNKS_PER_ATTACHMENT_MAX
        })
        && hex64(&message.chain_head)
        && message.acks.len() <= MAX_ACKS
        && message.acks.iter().all(|ack| compact(ack))
        && message
            .portal_says
            .is_none_or(|s| matches!(s, SendStatus::Refused | SendStatus::Expired))
        && (!message.portal_cancel_pending || message.status == SendStatus::Cancelled)
}

/// The sent record's own checks, run with every other manifest check. A record at an older
/// format must be empty: only format 22 can hold it.
pub(super) fn validate_sent_record(manifest: &Manifest) -> Result<(), VaultError> {
    let record = &manifest.sent_record;
    if record.is_empty() {
        return Ok(());
    }
    if manifest.format_version < MANIFEST_FORMAT_SENT_RECORD
        || record.messages.len() > MAX_SENT_MESSAGES
        || record.stored_bytes() > SENT_RECORD_MAX_BYTES
    {
        return Err(VaultError::Corrupt);
    }
    let profiles: HashSet<Uuid> = manifest.profiles.iter().map(|p| p.id).collect();
    let mut ids = HashSet::new();
    for message in &record.messages {
        if !ids.insert(message.message_id) || !valid_message(message, &profiles) {
            return Err(VaultError::Corrupt);
        }
        let mut attachment_ids = HashSet::new();
        if !message
            .attachments
            .iter()
            .all(|a| attachment_ids.insert(a.attachment_id))
        {
            return Err(VaultError::Corrupt);
        }
    }
    let mut links = HashSet::new();
    for mark in &record.inbox_key_marks {
        if !links.insert(mark.link_id)
            || mark.serial == 0
            || !valid_kid(&mark.kid)
            || mark.revoked_kids.len() > MAX_REVOKED_KIDS
            || !mark.revoked_kids.iter().all(|k| valid_kid(k))
        {
            return Err(VaultError::Corrupt);
        }
    }
    Ok(())
}

/// One message as the page may see it: states, times, file names and sizes, and the clinic's
/// name. Never a key, a chain head or a compact object.
#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SentSummary {
    pub message_id: Uuid,
    pub link_id: Uuid,
    pub profile_id: Uuid,
    pub clinic_name: Option<String>,
    pub status: SendStatus,
    pub status_at_ms: u64,
    pub queued_at_ms: u64,
    pub expires_at_ms: u64,
    pub reason: Option<String>,
    pub files: Vec<SentFileSummary>,
    /// An acknowledgement was seen that did not verify: say so, never as success.
    pub unverified_ack: bool,
    pub portal_says: Option<SendStatus>,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SentFileSummary {
    pub name: String,
    pub media_type: String,
    pub size: u64,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SentList {
    pub messages: Vec<SentSummary>,
    /// How many settled messages were pruned to keep the record bounded (the screen says so).
    pub pruned: u64,
}

/// What a send changes in a kept message. Applied in one commit.
#[derive(Default)]
pub(crate) struct SentChange {
    pub status: Option<(SendStatus, Option<String>)>,
    /// A verified acknowledgement to keep.
    pub ack: Option<String>,
    pub unverified_ack: bool,
    pub portal_says: Option<SendStatus>,
    pub attempt: bool,
    pub portal_cancel_done: bool,
    /// The message ends cancelled with a cancel owed to the portal (one it refused mid-upload).
    pub owe_portal_cancel: bool,
}

/// A patient-added PDF read for sending: its bytes and what the envelope says of it.
pub(crate) struct PickedPdf {
    pub bytes: Zeroizing<Vec<u8>>,
    pub name: String,
    pub profile_id: Uuid,
}

impl VaultStore {
    /// The sent record for the page, newest first, people out of reach left out.
    pub fn sent_list(&self) -> Result<SentList, VaultError> {
        let guard = self.session();
        let unlocked = guard.as_ref().ok_or(VaultError::Locked)?;
        let manifest = &unlocked.manifest;
        let mut messages: Vec<SentSummary> = manifest
            .sent_record
            .messages
            .iter()
            .filter(|m| manifest.person_in_reach(m.profile_id))
            .map(|m| SentSummary {
                message_id: m.message_id,
                link_id: m.link_id,
                profile_id: m.profile_id,
                clinic_name: manifest
                    .portal_links
                    .iter()
                    .find(|link| link.id == m.link_id)
                    .and_then(|link| link.clinic.as_ref())
                    .map(|clinic| clinic.clinic_name.clone()),
                status: m.status,
                status_at_ms: m.status_at_ms,
                queued_at_ms: m.queued_at_ms,
                expires_at_ms: m.expires_at.saturating_mul(1000),
                reason: m.reason.clone(),
                files: m
                    .attachments
                    .iter()
                    .map(|a| SentFileSummary {
                        name: a.name.clone(),
                        media_type: a.media_type.clone(),
                        size: a.size,
                    })
                    .collect(),
                unverified_ack: m.unverified_ack_at_ms.is_some(),
                portal_says: m.portal_says,
            })
            .collect();
        messages.sort_by(|a, b| {
            b.queued_at_ms
                .cmp(&a.queued_at_ms)
                .then(b.message_id.cmp(&a.message_id))
        });
        Ok(SentList {
            messages,
            pruned: manifest.sent_record.pruned,
        })
    }

    /// A kept message, for the tests (the send code and the page read the whole list).
    #[cfg(test)]
    pub(crate) fn sent_message(&self, message_id: Uuid) -> Result<SentMessage, VaultError> {
        let guard = self.session();
        let unlocked = guard.as_ref().ok_or(VaultError::Locked)?;
        unlocked
            .manifest
            .sent_record
            .messages
            .iter()
            .find(|m| m.message_id == message_id)
            .cloned()
            .ok_or(VaultError::NotFound)
    }

    /// Every kept message, for the send code's refresh.
    pub(crate) fn sent_messages(&self) -> Result<Vec<SentMessage>, VaultError> {
        let guard = self.session();
        let unlocked = guard.as_ref().ok_or(VaultError::Locked)?;
        Ok(unlocked.manifest.sent_record.messages.clone())
    }

    /// Keeps a new message as `queued`, before anything is sent: in the session it was sealed in,
    /// for a working link of a person in reach. Prunes settled messages if the record is full and
    /// refuses (`Invalid`) when nothing can be pruned.
    pub(crate) fn queue_sent_message(
        &self,
        message: SentMessage,
        session: u64,
    ) -> Result<(), VaultError> {
        self.mutate_recorded(|manifest, entries| {
            if self.portal_link_ticket() != session {
                return Err(VaultError::Cancelled);
            }
            if message.status != SendStatus::Queued
                || message.reason.is_some()
                || !message.acks.is_empty()
                || manifest
                    .sent_record
                    .messages
                    .iter()
                    .any(|m| m.message_id == message.message_id)
                || !manifest.person_in_reach(message.profile_id)
            {
                return Err(VaultError::Invalid);
            }
            let link_works = manifest.portal_links.iter().any(|link| {
                link.id == message.link_id
                    && link.clinic.is_some()
                    && !link.checks_stopped()
                    && link.clinic_removed_at_ms.is_none()
            });
            if !link_works {
                return Err(VaultError::Invalid);
            }
            let pruned = manifest
                .sent_record
                .make_room_for(&message)
                .ok_or(VaultError::Invalid)?;
            manifest.sent_record.pruned = manifest.sent_record.pruned.saturating_add(pruned);
            let mut entry = HistoryEntry::new(HistoryEvent::SendQueued, message.queued_at_ms);
            entry.message_id = Some(message.message_id);
            entry.portal_link_id = Some(message.link_id);
            entry.profile_id = Some(message.profile_id);
            entry.record_id = message.attachments.iter().find_map(|a| a.record_id);
            entries.push(entry);
            manifest.sent_record.messages.push(message);
            Ok(())
        })
    }

    /// Applies one change to a kept message, in the session the caller started in. A state
    /// change must be one the contract's table allows (a `cancelled` from `queued` or `sending`
    /// included) and writes a history entry with the message id, the state and the reason code.
    /// Returns the message as kept.
    pub(crate) fn change_sent_message(
        &self,
        message_id: Uuid,
        change: SentChange,
        session: u64,
        now_ms: u64,
    ) -> Result<SentMessage, VaultError> {
        self.mutate_recorded(|manifest, entries| {
            if self.portal_link_ticket() != session {
                return Err(VaultError::Cancelled);
            }
            let message = manifest
                .sent_record
                .messages
                .iter_mut()
                .find(|m| m.message_id == message_id)
                .ok_or(VaultError::NotFound)?;
            if let Some((next, reason)) = change.status {
                if next != message.status {
                    if !message.status.may_become(next) {
                        return Err(VaultError::Invalid);
                    }
                    message.status = next;
                    message.status_at_ms = now_ms;
                    message.reason = reason;
                    message.portal_says = None;
                    let mut entry = HistoryEntry::new(HistoryEvent::SendStateChanged, now_ms);
                    entry.message_id = Some(message.message_id);
                    entry.portal_link_id = Some(message.link_id);
                    entry.how = Some(next.as_contract().to_owned());
                    entry.detail = message.reason.clone();
                    entries.push(entry);
                }
            }
            if let Some(ack) = change.ack {
                if !compact(&ack) {
                    return Err(VaultError::Invalid);
                }
                // A verified "filed" settles the message: an earlier answer that could not be
                // checked no longer matters, so the patient sees plain "Filed" (owner, 16 Dec).
                if message.status == SendStatus::Filed {
                    message.unverified_ack_at_ms = None;
                }
                if !message.acks.contains(&ack) && message.acks.len() < MAX_ACKS {
                    message.acks.push(ack);
                }
            }
            if change.unverified_ack {
                message.unverified_ack_at_ms = Some(now_ms);
            }
            if let Some(says) = change.portal_says {
                message.portal_says = Some(says);
            }
            if change.attempt {
                message.attempts = message.attempts.saturating_add(1);
            }
            if change.portal_cancel_done {
                message.portal_cancel_pending = false;
            }
            if change.owe_portal_cancel {
                // Only a cancelled message owes the portal a cancel (the record's own rule).
                if message.status != SendStatus::Cancelled {
                    return Err(VaultError::Invalid);
                }
                message.portal_cancel_pending = true;
            }
            Ok(message.clone())
        })
    }

    /// Marks every message still `queued` or `sending`, other than `running` (the one this run of
    /// the app is uploading, if any), as `cancelled`, reason `interrupted`, with a cancel owed to
    /// the portal. A lock, a restart or a crash ended them, and their content key is gone. Returns
    /// the messages now owing a portal cancel (those marked earlier included).
    pub(crate) fn interrupt_stale_sends(
        &self,
        running: Option<Uuid>,
        session: u64,
        now_ms: u64,
    ) -> Result<Vec<SentMessage>, VaultError> {
        {
            // Nothing to write (the usual case): no commit, no history entry.
            let guard = self.session();
            let unlocked = guard.as_ref().ok_or(VaultError::Locked)?;
            let record = &unlocked.manifest.sent_record;
            if !record
                .messages
                .iter()
                .any(|m| m.status.is_under_way() && Some(m.message_id) != running)
            {
                return Ok(record
                    .messages
                    .iter()
                    .filter(|m| m.portal_cancel_pending)
                    .cloned()
                    .collect());
            }
        }
        self.mutate_recorded(|manifest, entries| {
            if self.portal_link_ticket() != session {
                return Err(VaultError::Cancelled);
            }
            for message in manifest
                .sent_record
                .messages
                .iter_mut()
                .filter(|m| m.status.is_under_way() && Some(m.message_id) != running)
            {
                message.status = SendStatus::Cancelled;
                message.status_at_ms = now_ms;
                message.reason = Some("interrupted".to_owned());
                message.portal_cancel_pending = true;
                let mut entry = HistoryEntry::new(HistoryEvent::SendStateChanged, now_ms);
                entry.message_id = Some(message.message_id);
                entry.portal_link_id = Some(message.link_id);
                entry.how = Some("cancelled".to_owned());
                entry.detail = Some("interrupted".to_owned());
                entries.push(entry);
            }
            Ok(manifest
                .sent_record
                .messages
                .iter()
                .filter(|m| m.portal_cancel_pending)
                .cloned()
                .collect())
        })
    }

    /// The inbox key high-water mark kept for a link, if any statement was ever accepted.
    pub(crate) fn inbox_key_mark(&self, link_id: Uuid) -> Result<Option<InboxKeyMark>, VaultError> {
        let guard = self.session();
        let unlocked = guard.as_ref().ok_or(VaultError::Locked)?;
        Ok(unlocked
            .manifest
            .sent_record
            .inbox_key_marks
            .iter()
            .find(|m| m.link_id == link_id)
            .map(StoredInboxKeyMark::mark))
    }

    /// Keeps a link's next inbox key mark (`next_inbox_key_mark`). Written only when it changes; a
    /// mark never goes back (a lower serial than the one kept is refused).
    pub(crate) fn keep_inbox_key_mark(
        &self,
        link_id: Uuid,
        mark: InboxKeyMark,
        session: u64,
    ) -> Result<(), VaultError> {
        {
            let guard = self.session();
            let unlocked = guard.as_ref().ok_or(VaultError::Locked)?;
            let kept = unlocked
                .manifest
                .sent_record
                .inbox_key_marks
                .iter()
                .find(|m| m.link_id == link_id)
                .map(StoredInboxKeyMark::mark);
            if kept.as_ref() == Some(&mark) {
                return Ok(());
            }
        }
        self.mutate_recorded(|manifest, _| {
            if self.portal_link_ticket() != session {
                return Err(VaultError::Cancelled);
            }
            if !manifest.portal_links.iter().any(|link| link.id == link_id)
                || !valid_kid(&mark.kid)
                || mark.serial == 0
            {
                return Err(VaultError::Invalid);
            }
            let stored = StoredInboxKeyMark {
                link_id,
                serial: mark.serial,
                kid: mark.kid,
                revoked_kids: mark.revoked_kids,
            };
            let marks = &mut manifest.sent_record.inbox_key_marks;
            match marks.iter_mut().find(|m| m.link_id == link_id) {
                Some(kept) if kept.serial > stored.serial => return Err(VaultError::Invalid),
                Some(kept) => *kept = stored,
                None => marks.push(stored),
            }
            Ok(())
        })
    }

    /// Reads a PDF the patient added themselves, to send it: a document in reach, not hidden, not
    /// a clinic's (no delivery, nothing carried), named as a PDF (or stored as one), and at most
    /// `max_bytes`. Its bytes must start with `%PDF-` at offset 0: stricter than PDF readers,
    /// which allow other bytes before it within the first 1 KiB, so the clinic gets a file that
    /// is plainly a PDF. The bytes are kept in zeroizing memory.
    pub(crate) fn read_patient_pdf(
        &self,
        record_id: Uuid,
        max_bytes: u64,
    ) -> Result<PickedPdf, VaultError> {
        let guard = self.session();
        let unlocked = guard.as_ref().ok_or(VaultError::Locked)?;
        // Looked up as every per-document answer is (#763): a hidden document is not found, as an
        // unknown one is.
        let record = unlocked
            .manifest
            .readable_record(record_id)
            .ok_or(VaultError::NotFound)?;
        if !patient_added(record) {
            return Err(VaultError::Invalid);
        }
        if !named_as_pdf(record) {
            return Err(VaultError::NotPdf);
        }
        // The caller checks the size against the clinic's limit first and says why; this is the
        // backstop.
        if record.plaintext_size == 0 || record.plaintext_size > max_bytes {
            return Err(VaultError::Invalid);
        }
        let (name, profile_id) = (record.display_name.clone(), record.profile_id);
        let mut bytes = Zeroizing::new(Vec::with_capacity(record.plaintext_size as usize));
        self.read_record_in_session(unlocked, record_id, &mut *bytes, false, false)?;
        if bytes.len() as u64 != record.plaintext_size {
            return Err(VaultError::Corrupt);
        }
        if !bytes.starts_with(b"%PDF-") {
            return Err(VaultError::NotPdf);
        }
        Ok(PickedPdf {
            bytes,
            name,
            profile_id,
        })
    }

    /// The patient-added PDFs that may be sent, for the picker: id, name and size, newest first.
    pub fn sendable_pdfs(&self, profile_id: Option<Uuid>) -> Result<Vec<SendablePdf>, VaultError> {
        let guard = self.session();
        let unlocked = guard.as_ref().ok_or(VaultError::Locked)?;
        let manifest = &unlocked.manifest;
        let folders = manifest.folders_in_reach();
        let mut list: Vec<SendablePdf> = manifest
            .records
            .iter()
            .filter(|r| {
                manifest.record_in_reach_given(&folders, r)
                    && r.hidden.is_none()
                    && patient_added(r)
                    && named_as_pdf(r)
                    && profile_id.is_none_or(|p| r.profile_id == p)
                    && !unlocked.unavailable.contains(&r.id)
            })
            .map(|r| SendablePdf {
                record_id: r.id,
                profile_id: r.profile_id,
                name: r.display_name.clone(),
                size: r.plaintext_size,
                imported_at_ms: r.imported_at_ms,
            })
            .collect();
        list.sort_by(|a, b| {
            b.imported_at_ms
                .cmp(&a.imported_at_ms)
                .then(a.record_id.cmp(&b.record_id))
        });
        Ok(list)
    }
}

/// A document the patient added themselves: no clinic delivery and no clinic evidence carried in a
/// handover. Slice 1 sends only these (`patient-original`); a clinic's document goes back only as
/// a clinic-signed copy, a later slice.
fn patient_added(record: &StoredRecord) -> bool {
    record.delivery.is_none() && record.carried.is_none()
}

/// A patient's own file is offered as a PDF by its name, as the library shows it: a manual import
/// keeps every file as `application/octet-stream`. Its bytes are checked for `%PDF-` when it is
/// read for sending (`read_patient_pdf`).
fn named_as_pdf(record: &StoredRecord) -> bool {
    record.media_type == "application/pdf"
        || record
            .display_name
            .trim()
            .to_ascii_lowercase()
            .ends_with(".pdf")
}

/// A document the picker may offer.
#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SendablePdf {
    pub record_id: Uuid,
    pub profile_id: Uuid,
    pub name: String,
    pub size: u64,
    pub imported_at_ms: u64,
}

#[cfg(test)]
mod tests {
    //! The sent record in a real vault, FAKE data only.
    use super::*;
    use std::io::Cursor;

    const PASSWORD: &str = "harbor-lantern-violet-meadow-582";
    const HEAD: &str = "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";

    struct Fixture {
        _temp: tempfile::TempDir,
        store: VaultStore,
        person: Uuid,
        link: Uuid,
    }

    fn fixture() -> Fixture {
        let temp = tempfile::tempdir().unwrap();
        let store = VaultStore::new(temp.path().join("vault"));
        store.create(PASSWORD, "FAKE Sender", 1).unwrap();
        let person = store.snapshot().unwrap().profiles[0].id;
        let link = super::super::automatic_collection_tests::accepted_links()[0].clone();
        let link_id = link.id;
        store
            .mutate_recorded(|manifest, _| {
                manifest.portal_links.push(link);
                Ok(())
            })
            .unwrap();
        Fixture {
            _temp: temp,
            store,
            person,
            link: link_id,
        }
    }

    fn message(f: &Fixture, queued_at_ms: u64) -> SentMessage {
        SentMessage {
            message_id: Uuid::new_v4(),
            link_id: f.link,
            profile_id: f.person,
            request_ref: Some("AbCdEfGhIjKlMnOpQr-_01".to_owned()),
            request: Some("eyJ2IjoxfQ.c2lnbmF0dXJl".to_owned()),
            created_at: 1_800_000_000,
            expires_at: 1_800_000_000 + 7 * 86_400,
            queued_at_ms,
            status: SendStatus::Queued,
            status_at_ms: queued_at_ms,
            reason: None,
            body: String::new(),
            attachments: vec![SentAttachment {
                attachment_id: Uuid::new_v4(),
                record_id: Some(Uuid::new_v4()),
                name: "FAKE lab form.pdf".to_owned(),
                media_type: "application/pdf".to_owned(),
                size: 5_000_000,
                sha256: HEAD.to_owned(),
                chunk_count: 2,
                chain_head: HEAD.to_owned(),
            }],
            chain_head: HEAD.to_owned(),
            acks: Vec::new(),
            unverified_ack_at_ms: None,
            portal_says: None,
            portal_cancel_pending: false,
            attempts: 0,
        }
    }

    fn session(f: &Fixture) -> u64 {
        f.store.portal_link_ticket()
    }

    fn events(store: &VaultStore, event: HistoryEvent) -> Vec<HistoryEntry> {
        store
            .history_entries()
            .unwrap()
            .into_iter()
            .filter(|entry| entry.event == event)
            .collect()
    }

    fn status(next: SendStatus, reason: Option<&str>) -> SentChange {
        SentChange {
            status: Some((next, reason.map(str::to_owned))),
            ..SentChange::default()
        }
    }

    #[test]
    fn a_queued_message_is_kept_across_a_lock_with_a_history_entry_of_ids_only() {
        let f = fixture();
        let m = message(&f, 10);
        f.store.queue_sent_message(m.clone(), session(&f)).unwrap();
        f.store.lock();
        f.store.unlock(PASSWORD).unwrap();
        assert_eq!(f.store.sent_message(m.message_id).unwrap(), m);
        let queued = events(&f.store, HistoryEvent::SendQueued);
        assert_eq!(queued.len(), 1);
        let entry = &queued[0];
        assert_eq!(entry.message_id, Some(m.message_id));
        assert_eq!(entry.portal_link_id, Some(f.link));
        assert_eq!(entry.profile_id, Some(f.person));
        assert_eq!(entry.record_id, m.attachments[0].record_id);
        // No text, file name or clinic words.
        assert!(entry.name.is_none() && entry.detail.is_none() && entry.how.is_none());
        let canonical = String::from_utf8(entry.canonical()).unwrap();
        assert!(!canonical.contains("FAKE lab form"));
        assert!(!canonical.contains("AbCdEfGhIjKlMnOpQr"));
        let list = f.store.sent_list().unwrap();
        assert_eq!(list.messages.len(), 1);
        assert_eq!(list.messages[0].status, SendStatus::Queued);
        assert_eq!(list.messages[0].files[0].name, "FAKE lab form.pdf");
    }

    #[test]
    fn a_message_moves_only_as_the_contracts_table_allows() {
        let f = fixture();
        let m = message(&f, 10);
        let id = m.message_id;
        f.store.queue_sent_message(m, session(&f)).unwrap();
        let s = session(&f);
        for next in [
            SendStatus::Sending,
            SendStatus::Received,
            SendStatus::Collected,
            SendStatus::Filed,
        ] {
            f.store
                .change_sent_message(id, status(next, None), s, 20)
                .unwrap();
        }
        // Back, sideways and out of a final-like state: refused, nothing written.
        for next in [
            SendStatus::Queued,
            SendStatus::Sending,
            SendStatus::Received,
            SendStatus::Refused,
            SendStatus::Expired,
            SendStatus::Cancelled,
        ] {
            assert_eq!(
                f.store
                    .change_sent_message(id, status(next, None), s, 30)
                    .err(),
                Some(VaultError::Invalid),
                "filed -> {next:?}"
            );
        }
        let changed = events(&f.store, HistoryEvent::SendStateChanged);
        let states: Vec<_> = changed.iter().map(|e| e.how.clone().unwrap()).collect();
        assert_eq!(states, ["sending", "received", "collected", "filed"]);
        assert!(changed.iter().all(|e| e.message_id == Some(id)));
        f.store
            .change_sent_message(id, status(SendStatus::Recalled, None), s, 40)
            .unwrap();
        assert_eq!(
            f.store.sent_message(id).unwrap().status,
            SendStatus::Recalled
        );
    }

    #[test]
    fn a_refusal_keeps_its_reason_and_an_unknown_reason_is_damage() {
        let f = fixture();
        let m = message(&f, 10);
        let id = m.message_id;
        f.store.queue_sent_message(m, session(&f)).unwrap();
        let s = session(&f);
        f.store
            .change_sent_message(id, status(SendStatus::Sending, None), s, 11)
            .unwrap();
        // The manifest's own check refuses a reason off the contract's list.
        assert_eq!(
            f.store
                .change_sent_message(id, status(SendStatus::Refused, Some("because")), s, 12)
                .err(),
            Some(VaultError::Invalid)
        );
        f.store
            .change_sent_message(
                id,
                status(SendStatus::Refused, Some("scan_rejected")),
                s,
                13,
            )
            .unwrap();
        let entry = events(&f.store, HistoryEvent::SendStateChanged)
            .pop()
            .unwrap();
        assert_eq!(entry.how.as_deref(), Some("refused"));
        assert_eq!(entry.detail.as_deref(), Some("scan_rejected"));
    }

    #[test]
    fn a_change_from_an_earlier_session_writes_nothing() {
        let f = fixture();
        let m = message(&f, 10);
        let id = m.message_id;
        let before = session(&f);
        f.store.queue_sent_message(m.clone(), before).unwrap();
        f.store.lock();
        f.store.unlock(PASSWORD).unwrap();
        assert_eq!(
            f.store
                .change_sent_message(id, status(SendStatus::Sending, None), before, 20)
                .err(),
            Some(VaultError::Cancelled)
        );
        let mut other = message(&f, 11);
        other.link_id = f.link;
        assert_eq!(
            f.store.queue_sent_message(other, before).err(),
            Some(VaultError::Cancelled)
        );
        assert_eq!(f.store.sent_message(id).unwrap(), m);
        assert_eq!(f.store.sent_messages().unwrap().len(), 1);
    }

    #[test]
    fn a_lock_or_restart_ends_a_send_as_interrupted_and_owes_the_portal_a_cancel() {
        let f = fixture();
        let (a, b, c) = (message(&f, 10), message(&f, 11), message(&f, 12));
        let s = session(&f);
        for m in [&a, &b, &c] {
            f.store.queue_sent_message(m.clone(), s).unwrap();
        }
        f.store
            .change_sent_message(b.message_id, status(SendStatus::Sending, None), s, 13)
            .unwrap();
        // `c` is the one this run is still uploading.
        let owed = f
            .store
            .interrupt_stale_sends(Some(c.message_id), s, 20)
            .unwrap();
        let mut owed_ids: Vec<_> = owed.iter().map(|m| m.message_id).collect();
        owed_ids.sort();
        let mut expected = vec![a.message_id, b.message_id];
        expected.sort();
        assert_eq!(owed_ids, expected);
        for id in [a.message_id, b.message_id] {
            let kept = f.store.sent_message(id).unwrap();
            assert_eq!(kept.status, SendStatus::Cancelled);
            assert_eq!(kept.reason.as_deref(), Some("interrupted"));
            assert!(kept.portal_cancel_pending);
        }
        assert_eq!(
            f.store.sent_message(c.message_id).unwrap().status,
            SendStatus::Queued
        );
        // Asked again: the same debt, and nothing more is written.
        let history = f.store.history_entries().unwrap().len();
        assert_eq!(
            f.store
                .interrupt_stale_sends(Some(c.message_id), s, 21)
                .unwrap()
                .len(),
            2
        );
        assert_eq!(f.store.history_entries().unwrap().len(), history);
        // Once the portal has been told, the debt is gone.
        f.store
            .change_sent_message(
                a.message_id,
                SentChange {
                    portal_cancel_done: true,
                    ..SentChange::default()
                },
                s,
                22,
            )
            .unwrap();
        let owed = f
            .store
            .interrupt_stale_sends(Some(c.message_id), s, 23)
            .unwrap();
        assert_eq!(
            owed.iter().map(|m| m.message_id).collect::<Vec<_>>(),
            [b.message_id]
        );
        // With nothing running, `c` is interrupted too.
        assert_eq!(f.store.interrupt_stale_sends(None, s, 24).unwrap().len(), 2);
        assert_eq!(
            f.store
                .sent_message(c.message_id)
                .unwrap()
                .reason
                .as_deref(),
            Some("interrupted")
        );
    }

    #[test]
    fn a_message_for_a_link_that_does_not_work_is_not_queued() {
        let f = fixture();
        let s = session(&f);
        let mut unknown = message(&f, 10);
        unknown.link_id = Uuid::new_v4();
        assert_eq!(
            f.store.queue_sent_message(unknown, s).err(),
            Some(VaultError::Invalid)
        );
        f.store
            .mutate_recorded(|manifest, _| {
                manifest.portal_links[0].stopped_at_ms = Some(5);
                Ok(())
            })
            .unwrap();
        assert_eq!(
            f.store.queue_sent_message(message(&f, 11), s).err(),
            Some(VaultError::Invalid)
        );
        assert!(f.store.sent_messages().unwrap().is_empty());
    }

    #[test]
    fn a_full_record_prunes_the_oldest_settled_message_first_and_never_one_under_way() {
        let f = fixture();
        let s = session(&f);
        // Fill the record directly: 200 messages, the first one under way, the rest cancelled
        // except two filed ones near the start.
        f.store
            .mutate_recorded(|manifest, _| {
                for n in 0..MAX_SENT_MESSAGES as u64 {
                    let mut m = message(&f, 1_000 + n);
                    m.status = match n {
                        0 => SendStatus::Sending,
                        1 | 2 => SendStatus::Filed,
                        _ => SendStatus::Cancelled,
                    };
                    manifest.sent_record.messages.push(m);
                }
                Ok(())
            })
            .unwrap();
        let before = f.store.sent_messages().unwrap();
        let oldest_cancelled = before[3].message_id;
        f.store.queue_sent_message(message(&f, 5_000), s).unwrap();
        let after = f.store.sent_messages().unwrap();
        assert_eq!(after.len(), MAX_SENT_MESSAGES);
        assert!(!after.iter().any(|m| m.message_id == oldest_cancelled));
        assert!(after.iter().any(|m| m.message_id == before[0].message_id));
        assert!(after.iter().any(|m| m.message_id == before[1].message_id));
        assert_eq!(f.store.sent_list().unwrap().pruned, 1);

        // With only messages under way and filed ones, the filed go, oldest first.
        f.store
            .mutate_recorded(|manifest, _| {
                for m in &mut manifest.sent_record.messages {
                    if m.status == SendStatus::Cancelled {
                        m.status = SendStatus::Queued;
                    }
                }
                Ok(())
            })
            .unwrap();
        f.store.queue_sent_message(message(&f, 5_001), s).unwrap();
        let after = f.store.sent_messages().unwrap();
        assert!(!after.iter().any(|m| m.message_id == before[1].message_id));
        assert!(after.iter().any(|m| m.message_id == before[2].message_id));
        f.store.queue_sent_message(message(&f, 5_002), s).unwrap();
        // Nothing left that may be pruned: refused, nothing changed.
        let full = f.store.sent_messages().unwrap();
        assert!(full.iter().all(|m| m.status.is_under_way()));
        assert_eq!(
            f.store.queue_sent_message(message(&f, 5_003), s).err(),
            Some(VaultError::Invalid)
        );
        assert_eq!(f.store.sent_messages().unwrap(), full);
        assert_eq!(f.store.sent_list().unwrap().pruned, 3);
    }

    #[test]
    fn the_record_is_damage_below_format_22_or_when_it_breaks_its_rules() {
        let f = fixture();
        f.store
            .queue_sent_message(message(&f, 10), session(&f))
            .unwrap();
        let manifest = {
            let guard = f.store.session();
            guard.as_ref().unwrap().manifest.clone()
        };
        let vault_id = manifest.vault_id;
        assert!(validate_readable_manifest(&manifest, vault_id).is_ok());
        let broken = |change: &dyn Fn(&mut Manifest)| {
            let mut copy = manifest.clone();
            change(&mut copy);
            validate_readable_manifest(&copy, vault_id).err()
        };
        let corrupt = Some(VaultError::Corrupt);
        assert_eq!(
            broken(&|m| m.format_version = MANIFEST_FORMAT_SENT_RECORD - 1),
            corrupt
        );
        assert_eq!(
            broken(&|m| {
                let again = m.sent_record.messages[0].clone();
                m.sent_record.messages.push(again);
            }),
            corrupt
        );
        assert_eq!(
            broken(&|m| m.sent_record.messages[0].reason = Some("interrupted".into())),
            corrupt
        );
        assert_eq!(
            broken(&|m| m.sent_record.messages[0].profile_id = Uuid::new_v4()),
            corrupt
        );
        assert_eq!(
            broken(&|m| m.sent_record.messages[0].chain_head = "zz".into()),
            corrupt
        );
        assert_eq!(
            broken(&|m| m.sent_record.messages[0].attachments.clear()),
            corrupt
        );
        assert_eq!(
            broken(&|m| m.sent_record.messages[0].acks = vec!["no dots".into()]),
            corrupt
        );
        assert_eq!(
            broken(&|m| m.sent_record.messages[0].portal_cancel_pending = true),
            corrupt
        );
        assert_eq!(
            broken(&|m| m.sent_record.messages[0].portal_says = Some(SendStatus::Filed)),
            corrupt
        );
        // An empty record is nothing, at any format.
        assert_eq!(
            broken(&|m| {
                m.sent_record = SentRecord::default();
                m.format_version = MANIFEST_FORMAT_SENT_RECORD - 1;
            }),
            None
        );
    }

    #[test]
    fn a_format_21_vault_is_upgraded_to_22_before_a_message_is_kept() {
        let f = fixture();
        let root = f.store.root.clone();
        let (master_key, mut manifest) = {
            let guard = f.store.unlocked.lock().unwrap();
            let unlocked = guard.as_ref().unwrap();
            (*unlocked.master_key, unlocked.manifest.clone())
        };
        f.store.lock();
        manifest.format_version = MANIFEST_FORMAT_SENT_RECORD - 1;
        for _ in 0..2 {
            manifest.generation += 1;
            write_manifest_at(&root, &master_key, &manifest).unwrap();
        }
        f.store.unlock(PASSWORD).unwrap();
        let format = |store: &VaultStore| store.session().as_ref().unwrap().manifest.format_version;
        assert_eq!(format(&f.store), MANIFEST_FORMAT_SENT_RECORD);
        f.store
            .queue_sent_message(message(&f, 10), session(&f))
            .unwrap();
        f.store.lock();
        f.store.unlock(PASSWORD).unwrap();
        assert_eq!(f.store.sent_messages().unwrap().len(), 1);
    }

    #[test]
    fn the_inbox_key_mark_takes_the_highest_serial_and_remembers_revoked_kids() {
        let first = next_inbox_key_mark(None, 3, "kid-3", false);
        assert_eq!((first.serial, first.kid.as_str()), (3, "kid-3"));
        assert!(first.revoked_kids.is_empty());
        // A lower serial never takes the place of the higher one.
        let lower = next_inbox_key_mark(Some(&first), 2, "kid-2", false);
        assert_eq!((lower.serial, lower.kid.as_str()), (3, "kid-3"));
        // A revoked statement adds its kid once, whatever its serial.
        let revoked = next_inbox_key_mark(Some(&lower), 4, "kid-3", true);
        assert_eq!((revoked.serial, revoked.kid.as_str()), (4, "kid-3"));
        assert_eq!(revoked.revoked_kids, ["kid-3"]);
        let again = next_inbox_key_mark(Some(&revoked), 1, "kid-3", true);
        assert_eq!(again.revoked_kids, ["kid-3"]);
        // Bounded: the oldest revoked kids go first.
        let mut many = again;
        for n in 0..MAX_REVOKED_KIDS + 5 {
            many = next_inbox_key_mark(Some(&many), 1, &format!("old-{n}"), true);
        }
        assert_eq!(many.revoked_kids.len(), MAX_REVOKED_KIDS);
        assert_eq!(
            many.revoked_kids.last().map(String::as_str),
            Some(format!("old-{}", MAX_REVOKED_KIDS + 4).as_str())
        );
        assert!(!many.revoked_kids.iter().any(|k| k == "kid-3"));
    }

    #[test]
    fn a_kept_inbox_key_mark_survives_a_lock_and_never_goes_back() {
        let f = fixture();
        let s = session(&f);
        assert_eq!(f.store.inbox_key_mark(f.link).unwrap(), None);
        let mark = next_inbox_key_mark(None, 5, "kid-5", false);
        f.store
            .keep_inbox_key_mark(f.link, mark.clone(), s)
            .unwrap();
        f.store.lock();
        f.store.unlock(PASSWORD).unwrap();
        let s = session(&f);
        assert_eq!(f.store.inbox_key_mark(f.link).unwrap(), Some(mark));
        assert_eq!(
            f.store
                .keep_inbox_key_mark(f.link, next_inbox_key_mark(None, 4, "kid-4", false), s)
                .err(),
            Some(VaultError::Invalid)
        );
        assert_eq!(
            f.store
                .keep_inbox_key_mark(Uuid::new_v4(), next_inbox_key_mark(None, 6, "k", false), s)
                .err(),
            Some(VaultError::Invalid)
        );
    }

    fn import(f: &Fixture, name: &str, bytes: &[u8]) -> Uuid {
        f.store
            .import(
                f.person,
                Vec::new(),
                vec![ImportSource {
                    display_name: name.to_owned(),
                    reader: Box::new(Cursor::new(bytes.to_vec())),
                }],
                5,
            )
            .unwrap()
            .imported[0]
    }

    #[test]
    fn only_a_patient_added_pdf_that_starts_as_one_is_read_for_sending() {
        let f = fixture();
        let pdf = import(&f, "FAKE referral.pdf", b"%PDF-1.7\nFAKE body\n%%EOF\n");
        let picked = f.store.read_patient_pdf(pdf, 1 << 20).unwrap();
        assert_eq!(&picked.bytes[..5], b"%PDF-");
        assert_eq!(picked.name, "FAKE referral.pdf");
        assert_eq!(picked.profile_id, f.person);
        let listed: Vec<_> = f
            .store
            .sendable_pdfs(Some(f.person))
            .unwrap()
            .into_iter()
            .map(|p| p.record_id)
            .collect();
        assert!(listed.contains(&pdf));
        // Over the limit given.
        assert_eq!(
            f.store.read_patient_pdf(pdf, 4).err(),
            Some(VaultError::Invalid)
        );
        // Hidden: not offered, not read.
        f.store.hide_record(pdf, 6).unwrap();
        assert_eq!(
            f.store.read_patient_pdf(pdf, 1 << 20).err(),
            Some(VaultError::NotFound)
        );
        assert!(!f
            .store
            .sendable_pdfs(None)
            .unwrap()
            .iter()
            .any(|p| p.record_id == pdf));
        f.store.unhide_record(pdf).unwrap();
        assert!(f.store.read_patient_pdf(pdf, 1 << 20).is_ok());
        // A file not named as a PDF is neither offered nor read, whatever its bytes.
        // (Other bytes than the PDF's: an import skips a duplicate.)
        let note = import(&f, "FAKE note.txt", b"%PDF-1.7\nFAKE note body\n%%EOF\n");
        assert!(!f
            .store
            .sendable_pdfs(None)
            .unwrap()
            .iter()
            .any(|p| p.record_id == note));
        assert_eq!(
            f.store.read_patient_pdf(note, 1 << 20).err(),
            Some(VaultError::NotPdf)
        );
    }

    #[test]
    fn a_file_named_pdf_that_does_not_start_as_one_is_refused() {
        let f = fixture();
        let fake = import(&f, "FAKE scan.pdf", b"FAKE not a pdf at all");
        assert_eq!(
            f.store.read_patient_pdf(fake, 1 << 20).err(),
            Some(VaultError::NotPdf)
        );
    }
}
