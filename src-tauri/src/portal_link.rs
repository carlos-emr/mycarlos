//! Native-only v1 link state. Private seeds are serialized only inside the
//! encrypted vault manifest; the public snapshot uses `summary`, never this type.

use base64::{engine::general_purpose::URL_SAFE_NO_PAD as B64, Engine as _};
use ed25519_dalek::{Signer, SigningKey};
use p256::pkcs8::{DecodePublicKey, EncodePublicKey};
use rand::{rngs::OsRng, RngCore};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use tauri::Url;
use uuid::Uuid;
use zeroize::{Zeroize, ZeroizeOnDrop, Zeroizing};

pub mod qr;

pub const MAX_LINKS: usize = 16;
pub const MAX_PORTAL_UTF8_BYTES: usize = 1024;
// Android fails closed before any link request (portal_client), so it never reads a reply.
#[cfg_attr(target_os = "android", allow(dead_code))]
pub const MAX_RESPONSE_BYTES: usize = 32 * 1024;
const CODE_ALPHABET: &str = "0123456789ABCDEFGHJKMNPQRSTVWXYZ";

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum LinkError {
    Unavailable,
    InvalidPortal,
    InvalidCode,
    /// A scanned QR code is not the portal's link QR (#639): one plain refusal, whatever rule it broke.
    InvalidQr,
    InvalidDeviceName,
    InvalidResponse,
    Network,
    // Portal replies to a link request.
    #[cfg_attr(target_os = "android", allow(dead_code))]
    CodeRejected,
    #[cfg_attr(target_os = "android", allow(dead_code))]
    ClinicKeysMissing,
    #[cfg_attr(target_os = "android", allow(dead_code))]
    DeviceExists,
    Busy,
    /// The portal refused for too many requests (HTTP 429), with the seconds
    /// it asked to wait, if it said (#131).
    RateLimited(Option<u64>),
    /// The portal refused because this device was removed from the patient's
    /// portal account (403 `device_removed`, #131).
    DeviceRemoved,
    /// The portal answered with this other HTTP status instead of what was
    /// asked (a refused device assertion, maintenance…), with the seconds it
    /// asked to wait, if it said (#131).
    HttpRefused(u16, Option<u64>),
    Cancelled,
}

#[derive(Clone, PartialEq, Eq, Serialize, Deserialize, Zeroize, ZeroizeOnDrop)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct PrivateKeys {
    x25519: [u8; 32],
    ed25519: [u8; 32],
}

impl PrivateKeys {
    fn generate() -> Self {
        let mut result = Self {
            x25519: [0; 32],
            ed25519: [0; 32],
        };
        OsRng.fill_bytes(&mut result.x25519);
        OsRng.fill_bytes(&mut result.ed25519);
        result
    }

    pub(crate) fn public(&self) -> ([u8; 32], [u8; 32]) {
        let x = x25519_dalek::StaticSecret::from(self.x25519);
        let ed = SigningKey::from_bytes(&self.ed25519);
        (
            x25519_dalek::PublicKey::from(&x).to_bytes(),
            ed.verifying_key().to_bytes(),
        )
    }

    pub fn device_key_id(&self) -> String {
        let (x, ed) = self.public();
        device_key_id_of(&x, &ed)
    }

    pub(crate) fn sign(&self, payload: &[u8]) -> String {
        let signature = SigningKey::from_bytes(&self.ed25519).sign(payload);
        format!(
            "{}.{}",
            B64.encode(payload),
            B64.encode(signature.to_bytes())
        )
    }

    /// The device's compact signature over a `mycarlos-send/1` object (#282): Ed25519 over
    /// `frame(domain, payload)`, never the payload alone, so it cannot pass for a request
    /// assertion or the reverse.
    pub(crate) fn sign_send(&self, domain: crate::send_contract::Domain, payload: &[u8]) -> String {
        crate::send_contract::crypto::sign_device(domain, payload, &self.ed25519)
    }

    /// Opens this device's copy of a clinic's upload request (#282), with the request's own seal
    /// and binding. Returns the compact signed request, still to be verified.
    pub(crate) fn open_send_request(
        &self,
        sealed: &[u8],
        request_ref: &str,
        link: crate::send_contract::crypto::LinkIds<'_>,
    ) -> Result<String, String> {
        crate::send_contract::crypto::open_request_copy(sealed, &self.x25519, request_ref, link)
    }

    pub(crate) fn open_seal(&self, sealed: &[u8], aad: &[u8]) -> Result<Zeroizing<Vec<u8>>, ()> {
        use hpke::{
            aead::ChaCha20Poly1305, kdf::HkdfSha256, kem::X25519HkdfSha256, Deserializable, Kem,
            OpModeR,
        };
        type K = X25519HkdfSha256;
        if sealed.len() < 49 {
            return Err(());
        }
        let private = <K as Kem>::PrivateKey::from_bytes(&self.x25519).map_err(|_| ())?;
        let enc = <K as Kem>::EncappedKey::from_bytes(&sealed[..32]).map_err(|_| ())?;
        let mut context = hpke::setup_receiver::<ChaCha20Poly1305, HkdfSha256, K>(
            &OpModeR::Base,
            &private,
            &enc,
            b"carlos-emr/mycarlos-delivery/v1",
        )
        .map_err(|_| ())?;
        context
            .open(&sealed[32..], aad)
            .map(Zeroizing::new)
            .map_err(|_| ())
    }

    pub(crate) fn anchor(&self, head: &[u8; 32]) -> Result<String, LinkError> {
        use hmac::{Hmac, Mac};
        let mut key = Zeroizing::new([0; 32]);
        hkdf::Hkdf::<Sha256>::new(None, &self.ed25519)
            .expand(b"mycarlos/vault-head/v1", key.as_mut())
            .map_err(|_| LinkError::InvalidResponse)?;
        let mut mac =
            Hmac::<Sha256>::new_from_slice(key.as_ref()).map_err(|_| LinkError::InvalidResponse)?;
        mac.update(head);
        Ok(hex(&mac.finalize().into_bytes()))
    }
}

/// The device key id the clinic knows a device by, from its two public keys. A device's own
/// keys give it through `PrivateKeys::device_key_id`; carried clinic evidence (#360) holds only
/// the public keys and checks the id with this.
pub(crate) fn device_key_id_of(x25519: &[u8; 32], ed25519: &[u8; 32]) -> String {
    let mut digest = Sha256::new();
    digest.update(b"mycarlos-device-key-v1");
    digest.update(frame(&[x25519, ed25519]));
    B64.encode(digest.finalize())
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum KeyStatus {
    Active,
    Revoked,
}

#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ClinicKey {
    pub kid: String,
    pub spki: String,
    pub status: KeyStatus,
}

impl ClinicKey {
    fn validate(&self) -> Result<(), LinkError> {
        let der = B64
            .decode(&self.spki)
            .map_err(|_| LinkError::InvalidResponse)?;
        if B64.encode(&der) != self.spki || B64.encode(Sha256::digest(&der)) != self.kid {
            return Err(LinkError::InvalidResponse);
        }
        let key =
            p256::PublicKey::from_public_key_der(&der).map_err(|_| LinkError::InvalidResponse)?;
        let canonical = key
            .to_public_key_der()
            .map_err(|_| LinkError::InvalidResponse)?;
        if canonical.as_bytes() != der {
            return Err(LinkError::InvalidResponse);
        }
        Ok(())
    }
}

#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LinkedClinic {
    pub recipient_id: String,
    pub device_key_id: String,
    pub clinic_id: String,
    pub clinic_name: String,
    pub clinic_keys: Vec<ClinicKey>,
}

impl LinkedClinic {
    pub fn validate(&self, expected_device: &str) -> Result<(), LinkError> {
        if self.device_key_id != expected_device
            || !opaque_id(&self.recipient_id)
            || !bounded_label(&self.clinic_id, 128)
            || !bounded_label(&self.clinic_name, 240)
            || self.clinic_keys.is_empty()
            || self.clinic_keys.len() > 16
        {
            return Err(LinkError::InvalidResponse);
        }
        let mut seen = std::collections::HashSet::new();
        for key in &self.clinic_keys {
            if !seen.insert(&key.kid) {
                return Err(LinkError::InvalidResponse);
            }
            key.validate()?;
        }
        Ok(())
    }

    /// The portal refuses a new link without an active clinic key. Stored
    /// inventories must also represent a later complete revocation faithfully.
    pub fn validate_initial(&self, expected_device: &str) -> Result<(), LinkError> {
        self.validate(expected_device)?;
        if !self
            .clinic_keys
            .iter()
            .any(|key| key.status == KeyStatus::Active)
        {
            return Err(LinkError::InvalidResponse);
        }
        Ok(())
    }
}

#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct StoredLink {
    pub id: Uuid,
    pub portal_base: String,
    pub device_name: String,
    pub profile_id: Option<Uuid>,
    pub created_at_ms: u64,
    pub keys: PrivateKeys,
    /// None means an incomplete attempt, never a trusted clinic link.
    pub clinic: Option<LinkedClinic>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub approval: Option<crate::portal_approval::Attempt>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub approval_history: Vec<crate::portal_approval::Attempt>,
    /// When the patient stopped checking this clinic (#160, format 20). The link and its keys
    /// stay for the custody of saved documents; nothing is asked of the portal for it again.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stopped_at_ms: Option<u64>,
    /// When a check first got a real 403 `portal_device_removed` for this device (#160,
    /// format 20). A 404 never sets it: that stays in memory for the run.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub clinic_removed_at_ms: Option<u64>,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LinkSummary {
    pub id: Uuid,
    pub portal_base: String,
    pub device_name: String,
    /// When this link was started (the vault's own clock, milliseconds), so that two cards for
    /// the same address can be told apart by the day they were made (#160). Already stored with
    /// the link; only now shown.
    pub linked_at_ms: u64,
    pub profile_id: Option<Uuid>,
    pub clinic_name: Option<String>,
    pub fingerprints: Vec<String>,
    pub incomplete: bool,
    pub device_key_id: String,
    pub device_fingerprint: String,
    pub approval_requested: bool,
    pub clinic_approved: bool,
    pub approval_status: Option<crate::portal_approval::ApprovalState>,
    pub approval_reason: Option<crate::portal_approval::ApprovalReason>,
    pub approval_can_restart: bool,
    pub approval_request_limit_reached: bool,
    /// The clinic asked for the code it emailed (clinic code v1): the request
    /// that approved this device, when one did, else the current one.
    pub approval_by_code: bool,
    /// This run of the app sent a code for the current request and the
    /// portal took it; the clinic has yet to answer.
    pub approval_code_submitted: bool,
    /// No more codes are taken for the current request: too many did not
    /// match this clinic, or the portal has had five.
    pub approval_code_locked: bool,
    /// How many of this clinic's documents failed their checks and are
    /// remembered, so not downloaded again (#143). The store adds it.
    pub refused_deliveries: usize,
    /// A document or reading aid from this clinic is filed in the vault. Its custody proof needs
    /// this link's private keys, so such a link cannot be removed (#160). The snapshot adds it.
    pub has_documents: bool,
    /// When the patient stopped checking this clinic (#160). Left out, not sent as null, for a
    /// link that was never stopped: the renderer's type is `stoppedAtMs?: number`, and a null
    /// there showed a working link as "Stopped on 1969-12-31" (#675).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub stopped_at_ms: Option<u64>,
    /// A check found this device removed by its clinic, and saved it (#160).
    pub clinic_removed: bool,
    /// Document notices are on for this clinic (a push destination is enrolled, or its revocation
    /// is queued): the link cannot be removed until they are turned off (#160). The snapshot adds it.
    pub notices_enrolled: bool,
}

impl StoredLink {
    /// Whether this link, as a caller read it, is still among `links`. The two saved flags (checks
    /// stopped, clinic removed) are changed by the app itself while a check is under way, so a
    /// copy read before that change still counts; any other difference (a replaced link, other
    /// keys) does not.
    pub fn is_held_in(&self, links: &[StoredLink]) -> bool {
        links.iter().any(|held| {
            held.id == self.id && {
                let mut held = held.clone();
                held.stopped_at_ms = self.stopped_at_ms;
                held.clinic_removed_at_ms = self.clinic_removed_at_ms;
                held == *self
            }
        })
    }

    pub fn pending(
        portal: &str,
        device_name: &str,
        profile_id: Option<Uuid>,
        now_ms: u64,
    ) -> Result<Self, LinkError> {
        let portal_base = normalize_portal(portal)?;
        if !bounded_label(device_name, 64) {
            return Err(LinkError::InvalidDeviceName);
        }
        Ok(Self {
            id: Uuid::new_v4(),
            portal_base,
            device_name: device_name.to_owned(),
            profile_id,
            created_at_ms: now_ms,
            keys: PrivateKeys::generate(),
            clinic: None,
            approval: None,
            approval_history: Vec::new(),
            stopped_at_ms: None,
            clinic_removed_at_ms: None,
        })
    }

    /// Whether no check, notice or poll may ask a portal about this link any more.
    pub fn checks_stopped(&self) -> bool {
        self.stopped_at_ms.is_some() || self.clinic_removed_at_ms.is_some()
    }

    pub fn validate(&self) -> Result<(), LinkError> {
        if self.id.is_nil()
            || normalize_portal(&self.portal_base)? != self.portal_base
            || !bounded_label(&self.device_name, 64)
        {
            return Err(LinkError::InvalidResponse);
        }
        let mut request_ids = std::collections::HashSet::new();
        if self.approval_history.len() + usize::from(self.approval.is_some())
            > crate::portal_approval::MAX_APPROVAL_REQUESTS
            || (!self.approval_history.is_empty() && self.approval.is_none())
            || self
                .approval
                .iter()
                .chain(self.approval_history.iter())
                .any(|a| {
                    !request_ids.insert(a.request_id)
                        || !crate::portal_approval::valid_saved(self, a)
                })
        {
            return Err(LinkError::InvalidResponse);
        }
        if let Some(clinic) = &self.clinic {
            clinic.validate(&self.keys.device_key_id())?;
        }
        Ok(())
    }

    pub fn summary(&self) -> LinkSummary {
        let approved = crate::portal_approval::currently_approved(self);
        let accepted = self
            .approval
            .iter()
            .chain(self.approval_history.iter())
            .any(|a| a.acceptance.is_some());
        LinkSummary {
            id: self.id,
            portal_base: self.portal_base.clone(),
            device_name: self.device_name.clone(),
            linked_at_ms: self.created_at_ms,
            profile_id: self.profile_id,
            clinic_name: self.clinic.as_ref().map(|c| c.clinic_name.clone()),
            fingerprints: self
                .clinic
                .as_ref()
                .map(|c| c.clinic_keys.iter().map(|k| k.kid.clone()).collect())
                .unwrap_or_default(),
            incomplete: self.clinic.is_none(),
            approval_requested: self.approval.is_some(),
            clinic_approved: approved,
            approval_status: if accepted {
                Some(crate::portal_approval::ApprovalState::Accepted)
            } else {
                self.approval.as_ref().map(|a| a.state())
            },
            approval_reason: if accepted {
                None
            } else {
                self.approval.as_ref().and_then(|a| a.reason)
            },
            approval_request_limit_reached: !accepted
                && self.approval_history.len() + usize::from(self.approval.is_some())
                    >= crate::portal_approval::MAX_APPROVAL_REQUESTS,
            // By this device's clock here; a status check uses the portal's
            // when it can (#131). One rule for both.
            approval_can_restart: crate::portal_approval::can_restart(self, crate::now_ms() / 1000),
            approval_by_code: crate::portal_approval::approval_by_code(self),
            // In memory only: the store adds them (`VaultStore::link_summary`).
            approval_code_submitted: false,
            approval_code_locked: false,
            refused_deliveries: 0,
            has_documents: false,
            stopped_at_ms: self.stopped_at_ms,
            clinic_removed: self.clinic_removed_at_ms.is_some(),
            notices_enrolled: false,
            device_key_id: self.keys.device_key_id(),
            device_fingerprint: hex(&B64
                .decode(self.keys.device_key_id())
                .expect("generated device id")),
        }
    }

    /// Fixed route, including any deployment prefix. Never accepts a URL from
    /// the response, a PDF or a manifest.
    pub fn endpoint(&self) -> Result<Url, LinkError> {
        Url::parse(&format!("{}/api/mycarlos/link", self.portal_base))
            .map_err(|_| LinkError::InvalidPortal)
    }

    pub fn request(&self, code: &str, now: u64) -> Result<LinkRequest, LinkError> {
        let code = normalize_code(code)?;
        let (x, ed) = self.keys.public();
        // Fields are in JCS order. These objects contain only strings and
        // bounded integer seconds; serde emits their canonical UTF-8 encoding.
        #[derive(Serialize)]
        struct Body<'a> {
            code: &'a str,
            device_name: &'a str,
            ed25519_public_key: String,
            link_id: &'a str,
            x25519_public_key: String,
        }
        let body = Zeroizing::new(
            serde_json::to_vec(&Body {
                code: &code[8..],
                device_name: &self.device_name,
                ed25519_public_key: B64.encode(ed),
                link_id: &code[..8],
                x25519_public_key: B64.encode(x),
            })
            .map_err(|_| LinkError::InvalidCode)?,
        );
        let endpoint = self.endpoint()?;
        let request_hash = hex(&Sha256::digest(frame(&[
            b"POST",
            endpoint.path().as_bytes(),
            b"",
            &body,
        ])));
        #[derive(Serialize)]
        struct Claims<'a> {
            aud: &'a str,
            exp: u64,
            iat: u64,
            iss: &'a str,
            jti: Uuid,
            kid: String,
            request_hash: String,
        }
        if now > 9_007_199_254_740_000 {
            return Err(LinkError::InvalidResponse);
        }
        let payload = serde_json::to_vec(&Claims {
            aud: "carlos-patient-portal-device-link",
            exp: now + 60,
            iat: now,
            iss: "mycarlos",
            jti: Uuid::new_v4(),
            kid: self.keys.device_key_id(),
            request_hash,
        })
        .map_err(|_| LinkError::InvalidResponse)?;
        let signature = SigningKey::from_bytes(&self.keys.ed25519).sign(&payload);
        Ok(LinkRequest {
            endpoint,
            body,
            assertion: Zeroizing::new(format!(
                "{}.{}",
                B64.encode(payload),
                B64.encode(signature.to_bytes())
            )),
        })
    }
}

/// Not serializable or Debug: a one-use code must never enter IPC output or logs.
/// Its fields are read only by the transport, which Android does not have yet.
#[cfg_attr(target_os = "android", allow(dead_code))]
pub struct LinkRequest {
    pub endpoint: Url,
    pub body: Zeroizing<Vec<u8>>,
    /// The signed assertion (it lives at most a minute): wiped when the request is dropped.
    pub assertion: Zeroizing<String>,
}

pub fn normalize_portal(input: &str) -> Result<String, LinkError> {
    if input.len() > MAX_PORTAL_UTF8_BYTES || input.trim() != input || input.contains('\\') {
        return Err(LinkError::InvalidPortal);
    }
    let url = Url::parse(input).map_err(|_| LinkError::InvalidPortal)?;
    if url.scheme() != "https"
        || url.host_str().is_none()
        || !url.username().is_empty()
        || url.password().is_some()
        || url.query().is_some()
        || url.fragment().is_some()
    {
        return Err(LinkError::InvalidPortal);
    }
    let canonical = url.as_str().trim_end_matches('/').to_owned();
    if canonical.len() > MAX_PORTAL_UTF8_BYTES {
        return Err(LinkError::InvalidPortal);
    }
    Ok(canonical)
}

/// The portal's address as a document's details show it (#707): the host in its ASCII form, so an
/// internationalised look-alike shows as `xn--…` and never as letters that imitate another
/// address, then `:port` when the port is not 443. `None` for a base that does not parse (stored
/// bases were all normalized at linking, so it does not happen).
pub fn display_host(portal_base: &str) -> Option<String> {
    let url = Url::parse(portal_base).ok()?;
    let host = url.host_str()?;
    Some(match url.port() {
        Some(port) => format!("{host}:{port}"),
        None => host.to_owned(),
    })
}

pub fn normalize_code(input: &str) -> Result<Zeroizing<String>, LinkError> {
    if input.len() > 80 || !input.is_ascii() {
        return Err(LinkError::InvalidCode);
    }
    let result = Zeroizing::new(
        input
            .chars()
            .filter(|c| !matches!(c, ' ' | '-'))
            .map(|c| match c.to_ascii_uppercase() {
                'O' => '0',
                'I' | 'L' => '1',
                other => other,
            })
            .collect::<String>(),
    );
    if result.len() != 18 || !result.chars().all(|c| CODE_ALPHABET.contains(c)) {
        return Err(LinkError::InvalidCode);
    }
    Ok(result)
}

fn bounded_label(input: &str, max: usize) -> bool {
    !input.is_empty()
        && input.trim() == input
        && input.chars().count() <= max
        && !input.chars().any(char::is_control)
}

fn opaque_id(input: &str) -> bool {
    !input.is_empty()
        && input.len() <= 64
        && input
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-'))
}

pub fn frame(parts: &[&[u8]]) -> Vec<u8> {
    let mut result = Vec::new();
    for part in parts {
        result.extend_from_slice(&(part.len() as u64).to_be_bytes());
        result.extend_from_slice(part);
    }
    result
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// Typed structs reject repeated recognized members and unknown fields, including
/// key entries. No untyped JSON value can silently discard duplicate members.
#[cfg_attr(target_os = "android", allow(dead_code))]
pub fn parse_response(bytes: &[u8], expected_device: &str) -> Result<LinkedClinic, LinkError> {
    if bytes.len() > MAX_RESPONSE_BYTES {
        return Err(LinkError::InvalidResponse);
    }
    let answer: WireLinkedClinic =
        serde_json::from_slice(bytes).map_err(|_| LinkError::InvalidResponse)?;
    let clinic = answer.into_stored()?;
    clinic.validate_initial(expected_device)?;
    Ok(clinic)
}

/// The portal's link answer as it is spelled on the wire. It is the stored `LinkedClinic` plus,
/// for a key that replaces another, the two fields the portal's lifecycle contract adds to it
/// (`replaces_kid`, `replacement_signature`, always together: carlos-portal
/// `docs/architecture/mycarlos-link-lifecycle-v1.md`). A separate type, so that the STORED
/// `ClinicKey` keeps refusing every unknown field and the vault format does not change: the two
/// fields are read here and dropped. Every other unknown member, and any repeated member, is
/// still refused.
///
/// The two fields are checked for shape and the graph they make for structure (each replaced key
/// is listed, one successor each, no cycle, at most 15 edges), because initial linking validates
/// the whole graph. No signature is verified and nothing is kept: a key listed with a proof is
/// trusted at linking exactly as a key without one has been (the accepted residual risk for
/// linking, DEL-06). Verifying the proofs, and keeping them, is the refresh client's job; the
/// refresh and recovery answers have these same five members, and their clients must read them
/// through this type, not through a second copy of it.
#[cfg_attr(target_os = "android", allow(dead_code))]
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct WireLinkedClinic {
    recipient_id: String,
    device_key_id: String,
    clinic_id: String,
    clinic_name: String,
    clinic_keys: Vec<WireClinicKey>,
}

#[cfg_attr(target_os = "android", allow(dead_code))]
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct WireClinicKey {
    kid: String,
    spki: String,
    status: KeyStatus,
    // Absent is "not a replacement"; a member that is present must be text. The portal omits
    // the members of a key that replaces nothing, and the stored type refuses any other
    // spelling of them, so an explicit `null` is refused too.
    #[serde(default, deserialize_with = "present_text")]
    replaces_kid: Option<String>,
    #[serde(default, deserialize_with = "present_text")]
    replacement_signature: Option<String>,
}

/// `Some(text)` for a member that is present; a present `null` (or any non-text value) fails.
/// Absence never reaches this function: `#[serde(default)]` gives `None`.
#[cfg_attr(target_os = "android", allow(dead_code))]
fn present_text<'de, D>(deserializer: D) -> Result<Option<String>, D::Error>
where
    D: serde::Deserializer<'de>,
{
    String::deserialize(deserializer).map(Some)
}

/// A replacement graph holds at most this many edges: sixteen keys in one chain.
#[cfg_attr(target_os = "android", allow(dead_code))]
const MAX_REPLACEMENT_EDGES: usize = 15;

impl WireClinicKey {
    /// Whether the two replacement fields are well formed: both present or both absent, a key id
    /// (43 characters of canonical unpadded base64url, the shape of a SHA-256 digest) that is not
    /// this key's own, and a canonical unpadded base64url signature of exactly 64 bytes. This is
    /// shape only; no signature is checked.
    fn replacement_is_well_formed(&self) -> bool {
        match (&self.replaces_kid, &self.replacement_signature) {
            (None, None) => true,
            (Some(replaces), Some(signature)) => {
                // The base64 engine already refuses padding and non-zero trailing bits, so the
                // re-encoding comparison cannot fail where the decode succeeded. It stays as the
                // explicit statement of "canonical", so that nobody trims it as dead.
                let canonical = |text: &str, bytes: usize| {
                    B64.decode(text)
                        .is_ok_and(|raw| raw.len() == bytes && B64.encode(&raw) == text)
                };
                canonical(replaces, 32) && replaces != &self.kid && canonical(signature, 64)
            }
            _ => false,
        }
    }
}

/// The structure of the replacement graph, which needs no cryptography: every key a key replaces
/// is listed in the same answer, a key has at most one successor, there are at most 15 edges,
/// and following predecessors never loops. Initial linking validates the whole graph (the
/// lifecycle spec); the proofs themselves are not verified yet.
#[cfg_attr(target_os = "android", allow(dead_code))]
fn replacement_graph_is_sound(keys: &[WireClinicKey]) -> bool {
    let listed: std::collections::HashMap<&str, &WireClinicKey> =
        keys.iter().map(|key| (key.kid.as_str(), key)).collect();
    let mut successors = std::collections::HashSet::new();
    let mut edges = 0;
    for key in keys {
        let Some(replaces) = key.replaces_kid.as_deref() else {
            continue;
        };
        if !listed.contains_key(replaces) || !successors.insert(replaces) {
            return false;
        }
        edges += 1;
    }
    if edges > MAX_REPLACEMENT_EDGES {
        return false;
    }
    // Following predecessors from any key must end: each key has at most one predecessor, so a
    // walk of at most `keys.len()` steps that meets a key twice has found a cycle.
    keys.iter().all(|key| {
        let mut seen = std::collections::HashSet::new();
        let mut current = Some(key);
        while let Some(next) = current {
            if !seen.insert(next.kid.as_str()) {
                return false;
            }
            current = next
                .replaces_kid
                .as_deref()
                .and_then(|replaces| listed.get(replaces).copied());
        }
        true
    })
}

#[cfg_attr(target_os = "android", allow(dead_code))]
impl WireLinkedClinic {
    fn into_stored(self) -> Result<LinkedClinic, LinkError> {
        if !self
            .clinic_keys
            .iter()
            .all(WireClinicKey::replacement_is_well_formed)
            || !replacement_graph_is_sound(&self.clinic_keys)
        {
            return Err(LinkError::InvalidResponse);
        }
        Ok(LinkedClinic {
            recipient_id: self.recipient_id,
            device_key_id: self.device_key_id,
            clinic_id: self.clinic_id,
            clinic_name: self.clinic_name,
            clinic_keys: self
                .clinic_keys
                .into_iter()
                .map(|key| ClinicKey {
                    kid: key.kid,
                    spki: key.spki,
                    status: key.status,
                })
                .collect(),
        })
    }
}

/// The link answers excerpted from the portal's link-lifecycle-v1 fixture, for the tests here and
/// in `portal_client`: the answer's exact bytes and the device key id it names.
#[cfg(test)]
pub(crate) mod lifecycle_answers {
    pub(crate) fn answer(name: &str) -> (Vec<u8>, String, bool) {
        let fixture: serde_json::Value = serde_json::from_str(include_str!(
            "../tests/fixtures/link-lifecycle-v1-link-answers.json"
        ))
        .unwrap();
        let vector = fixture["vectors"]
            .as_array()
            .unwrap()
            .iter()
            .find(|vector| vector["name"] == name)
            .unwrap_or_else(|| panic!("no vector {name}"));
        let hex = vector["response_utf8_hex"].as_str().unwrap();
        let bytes = (0..hex.len() / 2)
            .map(|at| u8::from_str_radix(&hex[at * 2..at * 2 + 2], 16).unwrap())
            .collect();
        (
            bytes,
            fixture["device_key_id"].as_str().unwrap().to_owned(),
            vector["expect_accept"].as_bool().unwrap(),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ed25519_dalek::{Signature, VerifyingKey};

    fn vectors() -> serde_json::Value {
        serde_json::from_str(include_str!("../tests/fixtures/delivery-contract.json")).unwrap()
    }

    #[test]
    fn display_host_shows_an_ascii_host_and_only_a_port_that_is_not_443() {
        assert_eq!(
            display_host("https://portal.fake-clinic.example").as_deref(),
            Some("portal.fake-clinic.example")
        );
        assert_eq!(
            display_host("https://portal.fake-clinic.example:443/mycarlos").as_deref(),
            Some("portal.fake-clinic.example")
        );
        assert_eq!(
            display_host("https://portal.fake-clinic.example:8443/mycarlos").as_deref(),
            Some("portal.fake-clinic.example:8443")
        );
        // A look-alike written with other letters shows as the ASCII it really is.
        assert_eq!(
            display_host("https://cl\u{ed}nic.fake.example").as_deref(),
            Some("xn--clnic-0sa.fake.example")
        );
        // Every stored base was normalized at linking, and it shows the same.
        let stored = normalize_portal("https://cl\u{ed}nic.fake.example/").unwrap();
        assert_eq!(
            display_host(&stored).as_deref(),
            Some("xn--clnic-0sa.fake.example")
        );
        assert_eq!(display_host("not an address"), None);
    }

    #[test]
    fn portal_link_shared_code_vectors_and_strict_addresses() {
        let v = vectors();
        for case in v["portal"]["link_code_display_examples"]
            .as_array()
            .unwrap()
        {
            let result = normalize_code(case["typed"].as_str().unwrap());
            if case.get("expect").is_some() {
                assert!(result.is_err());
            } else {
                assert_eq!(
                    result.unwrap().as_str(),
                    format!(
                        "{}{}",
                        case["link_id"].as_str().unwrap(),
                        case["code"].as_str().unwrap()
                    )
                );
            }
        }
        for bad in [
            "http://fake.example",
            "https://user@fake.example",
            "https://fake.example?code=FAKE",
            "https://fake.example#FAKE",
            " https://fake.example",
            "https://fake.example\\evil",
        ] {
            assert_eq!(normalize_portal(bad), Err(LinkError::InvalidPortal));
        }
        assert_eq!(
            normalize_portal("https://fake.example/patient/"),
            Ok("https://fake.example/patient".to_owned())
        );
    }

    #[test]
    fn portal_link_unicode_expansion_respects_the_stored_canonical_bound() {
        let base = "https://fake.example/";
        let allowed = (1024 - base.len()) / 6;
        let padding = "x".repeat(1024 - base.len() - allowed * 6);
        let near = format!("{base}{}{padding}", "é".repeat(allowed));
        let canonical = normalize_portal(&near).unwrap();
        assert_eq!(
            canonical,
            format!("{base}{}{padding}", "%C3%A9".repeat(allowed))
        );
        assert_eq!(canonical.len(), 1024);
        assert_eq!(normalize_portal(&canonical).unwrap(), canonical);
        let one_over = format!("{near}x");
        assert!(one_over.len() <= 1024);
        assert_eq!(normalize_portal(&one_over), Err(LinkError::InvalidPortal));
        let expanded = format!("{base}{}", "é".repeat(allowed + 1));
        assert!(
            expanded.len() <= 1024,
            "the raw input passes its separate byte bound"
        );
        assert_eq!(normalize_portal(&expanded), Err(LinkError::InvalidPortal));
        assert!(StoredLink::pending(&expanded, "myCarlos", None, 1).is_err());
    }

    #[test]
    fn portal_link_stored_inventory_retains_revoked_status_through_roundtrip() {
        use p256::ecdsa::SigningKey as ClinicSigningKey;
        let mut link = StoredLink::pending("https://fake.example", "myCarlos", None, 1).unwrap();
        let spki = ClinicSigningKey::from_slice(&[7; 32])
            .unwrap()
            .verifying_key()
            .to_public_key_der()
            .unwrap();
        link.clinic = Some(LinkedClinic {
            recipient_id: "FAKE_recipient".to_owned(),
            device_key_id: link.keys.device_key_id(),
            clinic_id: "FAKE_clinic".to_owned(),
            clinic_name: "FAKE Clinic".to_owned(),
            clinic_keys: vec![ClinicKey {
                kid: B64.encode(Sha256::digest(spki.as_bytes())),
                spki: B64.encode(spki.as_bytes()),
                status: KeyStatus::Revoked,
            }],
        });
        assert!(
            link.validate().is_ok(),
            "revocation must remain persistable"
        );
        let bytes = Zeroizing::new(serde_json::to_vec(&link).unwrap());
        let reopened: StoredLink = serde_json::from_slice(&bytes).unwrap();
        assert!(reopened.validate().is_ok());
        assert_eq!(
            reopened.clinic.as_ref().unwrap().clinic_keys[0].status,
            KeyStatus::Revoked
        );
        assert!(
            parse_response(
                &serde_json::to_vec(reopened.clinic.as_ref().unwrap()).unwrap(),
                &link.keys.device_key_id()
            )
            .is_err(),
            "a new link still needs an active key"
        );
    }

    #[test]
    fn portal_link_device_ids_match_shared_vectors_and_keys_are_per_link() {
        let v = vectors();
        for name in ["device", "device_link_b", "other_device", "new_device"] {
            let key = &v["keys"][name];
            let keys = PrivateKeys {
                x25519: Sha256::digest(key["x25519_seed_text"].as_str().unwrap().as_bytes()).into(),
                ed25519: Sha256::digest(key["ed25519_seed_text"].as_str().unwrap().as_bytes())
                    .into(),
            };
            assert_eq!(keys.device_key_id(), key["device_key_id"].as_str().unwrap());
            let (x, ed) = keys.public();
            assert_eq!(B64.encode(x), key["x25519_public_key"].as_str().unwrap());
            assert_eq!(B64.encode(ed), key["ed25519_public_key"].as_str().unwrap());
        }
        let first = PrivateKeys::generate();
        let second = PrivateKeys::generate();
        assert_ne!(first.device_key_id(), second.device_key_id());
    }

    #[test]
    fn portal_link_request_proves_possession_and_binds_the_prefixed_route() {
        let link = StoredLink::pending(
            "https://fake.example/patient",
            "myCarlos on Windows",
            None,
            1,
        )
        .unwrap();
        let request = link.request("FAKE0001-FAKE7-Q2M4K", 1_700_000_000).unwrap();
        assert_eq!(request.endpoint.path(), "/patient/api/mycarlos/link");
        let (payload, signature) = request.assertion.split_once('.').unwrap();
        let bytes = B64.decode(payload).unwrap();
        let signature = Signature::from_slice(&B64.decode(signature).unwrap()).unwrap();
        let (_, public) = link.keys.public();
        VerifyingKey::from_bytes(&public)
            .unwrap()
            .verify_strict(&bytes, &signature)
            .unwrap();
        let claims: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
        assert_eq!(claims["aud"], "carlos-patient-portal-device-link");
        assert_eq!(
            claims["exp"].as_u64().unwrap() - claims["iat"].as_u64().unwrap(),
            60
        );
        assert_eq!(
            claims["request_hash"],
            hex(&Sha256::digest(frame(&[
                b"POST",
                b"/patient/api/mycarlos/link",
                b"",
                &request.body
            ])))
        );
        assert_ne!(
            claims["request_hash"],
            hex(&Sha256::digest(frame(&[
                b"POST",
                b"/api/mycarlos/link",
                b"",
                &request.body
            ])))
        );
        let body: serde_json::Value = serde_json::from_slice(&request.body).unwrap();
        assert_eq!(body["code"], "FAKE7Q2M4K");
        assert_eq!(body["link_id"], "FAKE0001");
        assert_eq!(body.as_object().unwrap().len(), 5);
    }

    #[test]
    fn portal_link_response_requires_a_canonical_active_p256_inventory() {
        use p256::ecdsa::SigningKey as ClinicSigningKey;
        let device = PrivateKeys::generate().device_key_id();
        let signing = ClinicSigningKey::from_slice(&[7; 32]).unwrap();
        let spki = signing.verifying_key().to_public_key_der().unwrap();
        let kid = B64.encode(Sha256::digest(spki.as_bytes()));
        let clinic = LinkedClinic {
            recipient_id: "FAKE_recipient".to_owned(),
            device_key_id: device.clone(),
            clinic_id: "FAKE_clinic".to_owned(),
            clinic_name: "FAKE Clinic".to_owned(),
            clinic_keys: vec![ClinicKey {
                kid: kid.clone(),
                spki: B64.encode(spki.as_bytes()),
                status: KeyStatus::Active,
            }],
        };
        let bytes = serde_json::to_vec(&clinic).unwrap();
        assert!(parse_response(&bytes, &device).is_ok());
        assert!(parse_response(&bytes, "FAKE_other_device").is_err());
        let mut wrong = clinic.clone();
        wrong.clinic_keys[0].kid = "FAKE_wrong_kid".to_owned();
        assert!(parse_response(&serde_json::to_vec(&wrong).unwrap(), &device).is_err());
        let mut revoked = clinic.clone();
        revoked.clinic_keys[0].status = KeyStatus::Revoked;
        assert!(parse_response(&serde_json::to_vec(&revoked).unwrap(), &device).is_err());
        let mut repeated = clinic.clone();
        repeated.clinic_keys.push(repeated.clinic_keys[0].clone());
        assert!(parse_response(&serde_json::to_vec(&repeated).unwrap(), &device).is_err());
        let duplicate = String::from_utf8(bytes.clone()).unwrap().replacen(
            "{",
            "{\"recipient_id\":\"FAKE_attack\",",
            1,
        );
        assert!(parse_response(duplicate.as_bytes(), &device).is_err());
        assert!(parse_response(&vec![b' '; MAX_RESPONSE_BYTES + 1], &device).is_err());
    }

    #[test]
    fn portal_link_summary_does_not_expose_private_keys_or_recipient() {
        let pending = StoredLink::pending("https://fake.example", "myCarlos", None, 1).unwrap();
        let summary = serde_json::to_value(pending.summary()).unwrap();
        assert!(summary.get("keys").is_none());
        assert!(summary.get("recipientId").is_none());
        assert!(summary.get("clinic").is_none());
        assert_eq!(summary["incomplete"], true);
    }

    // #675: the renderer reads `stoppedAtMs?: number`. A null for a link that was never stopped
    // showed it as "Stopped on 1969-12-31" and hid it from the working links.
    #[test]
    fn a_link_never_stopped_sends_no_stopped_time_and_a_stopped_one_sends_its_time() {
        let mut link = StoredLink::pending("https://fake.example", "myCarlos", None, 1).unwrap();
        let summary = serde_json::to_value(link.summary()).unwrap();
        let fields = summary.as_object().unwrap();
        assert!(!fields.contains_key("stoppedAtMs"), "{summary}");
        // The flag beside it is still always sent.
        assert_eq!(summary["clinicRemoved"], false);

        link.stopped_at_ms = Some(1_764_806_400_000);
        let summary = serde_json::to_value(link.summary()).unwrap();
        assert_eq!(summary["stoppedAtMs"], 1_764_806_400_000_u64);
    }

    // The portal adds `replaces_kid` and `replacement_signature` to a key that replaces another
    // (link-lifecycle-v1). A link answer that carries them must still link; the vault keeps the
    // shape it always had.
    use super::lifecycle_answers::answer;

    fn with_keys(bytes: &[u8], change: impl FnOnce(&mut Vec<serde_json::Value>)) -> Vec<u8> {
        let mut value: serde_json::Value = serde_json::from_slice(bytes).unwrap();
        change(value["clinic_keys"].as_array_mut().unwrap());
        serde_json::to_vec(&value).unwrap()
    }

    #[test]
    fn a_link_answer_with_a_replacement_chain_parses_and_keeps_the_stored_shape() {
        let (bytes, device, expected) = answer("bootstrap-historical-chain");
        assert!(expected, "the shared vector is an accepted answer");
        let clinic = parse_response(&bytes, &device).unwrap();
        assert_eq!(clinic.clinic_keys.len(), 3);
        assert_eq!(
            clinic
                .clinic_keys
                .iter()
                .map(|key| key.status)
                .collect::<Vec<_>>(),
            [KeyStatus::Revoked, KeyStatus::Revoked, KeyStatus::Active]
        );
        // Stored exactly as before: the two fields are dropped, so what the vault keeps is the
        // answer with them removed, byte for byte what an answer without them gives.
        let mut value: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
        for key in value["clinic_keys"].as_array_mut().unwrap() {
            let key = key.as_object_mut().unwrap();
            key.remove("replaces_kid");
            key.remove("replacement_signature");
        }
        let without = serde_json::to_vec(&value).unwrap();
        let plain = parse_response(&without, &device).unwrap();
        assert!(clinic == plain);
        let stored = serde_json::to_string(&clinic).unwrap();
        assert_eq!(stored, serde_json::to_string(&plain).unwrap());
        assert!(!stored.contains("replace"));
        // The stored type still refuses what it never stored: a manifest holding the two fields
        // is not one this build wrote.
        assert!(serde_json::from_slice::<LinkedClinic>(&bytes).is_err());
        assert!(serde_json::from_str::<LinkedClinic>(&stored).is_ok());
    }

    #[test]
    fn a_link_answer_still_refuses_any_other_unknown_or_repeated_member() {
        let (bytes, device, _) = answer("bootstrap-historical-chain");
        // An unrelated member on the answer, on a key, and on a replacement key.
        let mut value: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
        value["note"] = "FAKE".into();
        assert!(parse_response(&serde_json::to_vec(&value).unwrap(), &device).is_err());
        for index in [0, 1, 2] {
            let changed = with_keys(&bytes, |keys| {
                keys[index]["note"] = "FAKE".into();
            });
            assert!(parse_response(&changed, &device).is_err(), "key {index}");
        }
        // A repeated replacement field is a repeated member, never "the last one wins".
        let text = String::from_utf8(bytes.clone()).unwrap();
        let repeated = text.replacen(
            "\"replaces_kid\":",
            "\"replaces_kid\":\"FAKE\",\"replaces_kid\":",
            1,
        );
        assert_ne!(repeated, text);
        assert!(parse_response(repeated.as_bytes(), &device).is_err());
    }

    #[test]
    fn a_link_answer_refuses_a_replacement_that_is_not_well_formed() {
        // The shared vector: a replacement key with its signature missing is not an answer.
        let (bytes, device, expected) = answer("one-paired-field-missing");
        assert!(!expected);
        assert!(parse_response(&bytes, &device).is_err());
        let (good, device, _) = answer("bootstrap-historical-chain");
        // Each of the two alone, a key that replaces itself, and malformed values.
        let signature = |keys: &Vec<serde_json::Value>| keys[2]["replacement_signature"].clone();
        let alone_signature = with_keys(&good, |keys| {
            keys[2].as_object_mut().unwrap().remove("replaces_kid");
        });
        let alone_kid = with_keys(&good, |keys| {
            keys[2]
                .as_object_mut()
                .unwrap()
                .remove("replacement_signature");
        });
        let itself = with_keys(&good, |keys| {
            let kid = keys[2]["kid"].clone();
            keys[2]["replaces_kid"] = kid;
        });
        let short_signature = with_keys(&good, |keys| {
            let long = signature(&*keys);
            let short = &long.as_str().unwrap()[..64];
            keys[2]["replacement_signature"] = short.into();
        });
        let padded_signature = with_keys(&good, |keys| {
            let padded = format!("{}==", signature(&*keys).as_str().unwrap());
            keys[2]["replacement_signature"] = padded.into();
        });
        let short_kid = with_keys(&good, |keys| {
            keys[2]["replaces_kid"] = "FAKE".into();
        });
        let not_text = with_keys(&good, |keys| {
            keys[2]["replacement_signature"] = 7.into();
        });
        for (name, bad) in [
            ("signature alone", alone_signature),
            ("key id alone", alone_kid),
            ("replaces itself", itself),
            ("short signature", short_signature),
            ("padded signature", padded_signature),
            ("short key id", short_kid),
            ("not text", not_text),
        ] {
            assert!(parse_response(&bad, &device).is_err(), "{name}");
        }
    }

    #[test]
    fn a_link_answer_refuses_a_replacement_value_with_unused_bits_set() {
        // A 32-byte key id is 43 characters with two unused bits in the last one, and a 64-byte
        // signature 86 characters with four. A canonical spelling leaves those bits zero (so its
        // last character is one of a few), and another spelling of the same bytes is refused.
        // This is what the explicit re-encoding comparison in `replacement_is_well_formed`
        // would also catch if the base64 decoder ever stopped being strict: today the decoder
        // alone refuses it, and this test pins the result either way.
        let (bytes, device, _) = answer("bootstrap-historical-chain");
        let value: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
        let replaces = value["clinic_keys"][2]["replaces_kid"].as_str().unwrap();
        let signature = value["clinic_keys"][2]["replacement_signature"]
            .as_str()
            .unwrap();
        assert!(replaces.ends_with(canonical_last_chars(2)), "{replaces}");
        assert!(signature.ends_with(canonical_last_chars(4)), "{signature}");
        for member in ["replaces_kid", "replacement_signature"] {
            let changed = with_keys(&bytes, |keys| {
                let text = keys[2][member].as_str().unwrap().to_owned();
                let mut loose = text[..text.len() - 1].to_owned();
                loose.push('B'); // low bits set: not a canonical last character
                assert_ne!(loose, text);
                keys[2][member] = loose.into();
            });
            assert!(parse_response(&changed, &device).is_err(), "{member}");
        }
    }

    /// The last characters a canonical unpadded base64url string may end with when `unused` low
    /// bits of it are padding: those whose index is a multiple of `1 << unused`.
    fn canonical_last_chars(unused: u32) -> &'static [char] {
        match unused {
            2 => &[
                'A', 'E', 'I', 'M', 'Q', 'U', 'Y', 'c', 'g', 'k', 'o', 's', 'w', '0', '4', '8',
            ],
            4 => &['A', 'Q', 'g', 'w'],
            _ => unreachable!(),
        }
    }

    #[test]
    fn a_link_answer_refuses_a_null_replacement_member() {
        // The portal omits the members of a key that replaces nothing, and the stored type
        // refused any spelling of them, so a present `null` is refused, alone or together.
        let (bytes, device, _) = answer("bootstrap-historical-chain");
        let null = serde_json::Value::Null;
        let cases = [
            ("both null on a plain key", 0, true, true),
            ("replaces_kid null on a plain key", 0, true, false),
            ("signature null on a plain key", 0, false, true),
            ("replaces_kid null beside a signature", 2, true, false),
            ("signature null beside a key id", 2, false, true),
            ("both null on a replacement key", 2, true, true),
        ];
        for (name, at, kid, signature) in cases {
            let changed = with_keys(&bytes, |keys| {
                if kid {
                    keys[at]["replaces_kid"] = null.clone();
                }
                if signature {
                    keys[at]["replacement_signature"] = null.clone();
                }
            });
            assert!(parse_response(&changed, &device).is_err(), "{name}");
        }
    }

    #[test]
    fn a_link_answer_refuses_a_replacement_graph_that_is_not_sound() {
        // Signatures are not verified here, but the structure follows the lifecycle spec: the
        // shared vectors an initial link must refuse (and the fork a refresh must).
        for name in [
            "cycle-valid-individual-signatures",
            "missing-predecessor",
            "fork-two-valid-successors",
        ] {
            let (bytes, device, expected) = answer(name);
            assert!(!expected, "{name}");
            assert!(parse_response(&bytes, &device).is_err(), "{name}");
        }
        // Sixteen keys in one chain of fifteen edges is the largest sound graph.
        let (bytes, device, expected) = answer("sixteen-keys-fifteen-edges");
        assert!(expected);
        assert_eq!(
            parse_response(&bytes, &device).unwrap().clinic_keys.len(),
            16
        );
        // A longer loop than the shared two-key one: the chain A, B<-A, C<-B with A made to
        // replace C is well formed key by key and still a cycle.
        let (bytes, device, _) = answer("bootstrap-historical-chain");
        let looped = with_keys(&bytes, |keys| {
            keys[0]["replaces_kid"] = keys[2]["kid"].clone();
            keys[0]["replacement_signature"] = keys[2]["replacement_signature"].clone();
        });
        assert!(parse_response(&looped, &device).is_err());
        // Two keys replacing the same one, built from the chain: C replaces A as B does.
        let forked = with_keys(&bytes, |keys| {
            keys[2]["replaces_kid"] = keys[0]["kid"].clone();
        });
        assert!(parse_response(&forked, &device).is_err());
    }

    #[test]
    fn the_other_link_answer_limits_still_hold_with_replacement_fields() {
        // No active key (a link needs one) and over sixteen keys, as the shared vectors say.
        for name in ["bootstrap-all-revoked", "seventeen-keys-over-limit"] {
            let (bytes, device, expected) = answer(name);
            assert!(!expected, "{name}");
            assert!(parse_response(&bytes, &device).is_err(), "{name}");
        }
        // A different device id, and a key whose id is not its key's hash.
        let (bytes, _, _) = answer("bootstrap-historical-chain");
        assert!(parse_response(&bytes, "FAKE_other_device").is_err());
        let (bytes, device, _) = answer("bootstrap-historical-chain");
        let changed = with_keys(&bytes, |keys| {
            let other = keys[0]["kid"].clone();
            keys[2]["kid"] = other;
        });
        assert!(parse_response(&changed, &device).is_err());
    }
}

#[cfg(test)]
mod refusal_tests;
