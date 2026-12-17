//! The signatures and seals of `mycarlos-send/1` (#282), on the app's side.
//!
//! - Clinic-signed objects (an upload request, an inbox key statement, an acknowledgement) are
//!   checked in the contract's order: the compact form's two halves are canonical base64url, then
//!   the ES256 signature over `frame(domain, payload)` by one of the link's pinned clinic keys, and
//!   only then is the payload read (I-JSON, canonical) and its fields checked. The key that
//!   verified must also be the one the object names (`kid` or `signer_kid`).
//! - The device signs the envelope and a recall with its Ed25519 key, over the same framing.
//! - The envelope and every chunk are sealed with ChaCha20-Poly1305 under the message's content
//!   key (fixed nonces and AADs from the contract), and the content key is sealed to the clinic
//!   inbox key with HPKE (base mode, X25519-HKDF-SHA256, HKDF-SHA256, ChaCha20-Poly1305).
//! - An upload request copy arrives sealed to the device's own X25519 key, under its own `info`.
//!
//! The content key exists only in memory (`Zeroizing`): a restart or a lock ends a send, and the
//! next attempt is a new message with a new key, so a nonce never meets two plaintexts.

use super::json::{b64u, b64url_decode, check_payload_bytes, Value};
use super::{
    check_ack, check_inbox_key, check_request, envelope_aad, key_aad, nonce, request_aad,
    signing_input, Domain, InboxKeyMark, Phase, ENVELOPE_ATTACHMENT_INDEX, KEY_SEAL_INFO,
    REQUEST_SEAL_INFO, SEALED_KEY_BYTES,
};
use crate::portal_link::{ClinicKey, KeyStatus};
use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine as _};
use chacha20poly1305::{
    aead::{Aead, KeyInit, Payload},
    ChaCha20Poly1305 as Aead20, Key, Nonce,
};
use hpke::{
    aead::ChaCha20Poly1305, kdf::HkdfSha256, kem::X25519HkdfSha256, Deserializable, Kem, OpModeR,
    OpModeS, Serializable,
};
use p256::{
    ecdsa::{signature::Verifier, Signature, VerifyingKey},
    pkcs8::DecodePublicKey,
};
use zeroize::Zeroizing;

type K = X25519HkdfSha256;

/// The compact form's two halves: canonical base64url each, a 64-byte signature (check order,
/// step 1). Nothing is parsed.
fn split(compact: &str, payload_max: usize) -> Result<(Vec<u8>, Vec<u8>), String> {
    let (payload, signature) = compact
        .split_once('.')
        .ok_or_else(|| "not_base64url".to_owned())?;
    let payload = b64url_decode(payload).ok_or_else(|| "not_base64url".to_owned())?;
    let signature = b64url_decode(signature).ok_or_else(|| "not_base64url".to_owned())?;
    if payload.len() > payload_max {
        return Err("object_too_large".into());
    }
    if signature.len() != 64 {
        return Err("bad_signature".into());
    }
    Ok((payload, signature))
}

/// Steps 1 to 4 for a clinic-signed object: the halves, the ES256 signature over
/// `frame(domain, payload)` by a pinned key (active ones only when `active_only`), then I-JSON and
/// canonical. Returns the object and the kid of the key that verified it.
fn verify_clinic_signed(
    compact: &str,
    domain: Domain,
    keys: &[ClinicKey],
    active_only: bool,
    payload_max: usize,
) -> Result<(Value, String), String> {
    let (payload, signature) = split(compact, payload_max)?;
    let signature = Signature::from_slice(&signature).map_err(|_| "bad_signature".to_owned())?;
    let input = signing_input(domain, &payload);
    let signer = keys
        .iter()
        .filter(|key| !active_only || key.status == KeyStatus::Active)
        .find(|key| {
            URL_SAFE_NO_PAD
                .decode(&key.spki)
                .ok()
                .and_then(|der| VerifyingKey::from_public_key_der(&der).ok())
                .is_some_and(|public| public.verify(&input, &signature).is_ok())
        })
        .ok_or_else(|| "bad_signature".to_owned())?;
    let value = check_payload_bytes(&payload).map_err(|problem| problem.as_str().to_owned())?;
    Ok((value, signer.kid.clone()))
}

/// The object must name the key that signed it; a valid signature by another pinned key under a
/// wrong name is refused.
fn names_signer(value: &Value, field: &str, signer: &str) -> Result<(), String> {
    if value.get(field).and_then(Value::as_str) == Some(signer) {
        Ok(())
    } else {
        Err("kid_mismatch".into())
    }
}

/// The ids a device's link gives it (from the link's binding, never from a message).
#[derive(Clone, Copy, Debug)]
pub(crate) struct LinkIds<'a> {
    pub clinic_id: &'a str,
    pub recipient_id: &'a str,
    pub device_key_id: &'a str,
}

/// Opens one upload request copy sealed to this device (`enc` 32 bytes, then the ciphertext),
/// with the request's own `info` and the AAD that binds it to its `request_ref`, recipient and
/// device. Returns the compact signed request, still to be verified.
pub(crate) fn open_request_copy(
    sealed: &[u8],
    device_secret: &[u8; 32],
    request_ref: &str,
    link: LinkIds<'_>,
) -> Result<String, String> {
    let refused = || "decrypt_failed".to_owned();
    if sealed.len() < 32 + 16 {
        return Err(refused());
    }
    let (enc, ciphertext) = sealed.split_at(32);
    let enc = <K as Kem>::EncappedKey::from_bytes(enc).map_err(|_| refused())?;
    let secret = <K as Kem>::PrivateKey::from_bytes(device_secret).map_err(|_| refused())?;
    let mut context = hpke::setup_receiver::<ChaCha20Poly1305, HkdfSha256, K>(
        &OpModeR::Base,
        &secret,
        &enc,
        REQUEST_SEAL_INFO,
    )
    .map_err(|_| refused())?;
    let aad = request_aad(request_ref, link.recipient_id, link.device_key_id);
    let plain = context.open(ciphertext, &aad).map_err(|_| refused())?;
    // The plaintext is the ASCII compact form: anything else is not a request.
    String::from_utf8(plain).map_err(|_| "not_base64url".to_owned())
}

/// An upload request the app may show: opened, signed by an active pinned clinic key that it
/// names, and inside the rules (`check_request`). The `request_ref` it was served under must be
/// the one it carries.
pub(crate) fn verify_request(
    compact: &str,
    served_ref: &str,
    keys: &[ClinicKey],
    now: u64,
    link: LinkIds<'_>,
    working: &Phase,
) -> Result<Value, String> {
    let (value, signer) = verify_clinic_signed(
        compact,
        Domain::Request,
        keys,
        true,
        super::REQUEST_MAX_BYTES,
    )?;
    check_request(
        &value,
        Some(now),
        link.clinic_id,
        link.recipient_id,
        working,
    )?;
    names_signer(&value, "kid", &signer)?;
    if value.get("request_ref").and_then(Value::as_str) != Some(served_ref) {
        return Err("request_ref_mismatch".into());
    }
    Ok(value)
}

/// A clinic inbox key statement the app may seal to: signed by an active pinned clinic key that
/// it names as `signer_kid`, and inside the rules (`check_inbox_key`, with this link's high-water
/// mark). Returns the inbox public key.
pub(crate) fn verify_inbox_key(
    compact: &str,
    keys: &[ClinicKey],
    now: u64,
    link_clinic_id: &str,
    known: Option<&InboxKeyMark>,
) -> Result<([u8; 32], Value), String> {
    let (value, signer) = verify_clinic_signed(
        compact,
        Domain::InboxKey,
        keys,
        true,
        super::INBOX_KEY_STATEMENT_MAX_BYTES,
    )?;
    check_inbox_key(&value, now, link_clinic_id, known)?;
    names_signer(&value, "signer_kid", &signer)?;
    let public = value
        .get("public_key")
        .and_then(Value::as_str)
        .and_then(b64url_decode)
        .and_then(|raw| <[u8; 32]>::try_from(raw).ok())
        .ok_or_else(|| "bad_public_key".to_owned())?;
    // A key that HPKE cannot seal to (all zero, a low-order point) is no inbox key. HPKE's X25519
    // takes any 32 bytes as a key and refuses only when it seals, on an all-zero shared secret.
    // Every X25519 secret is a multiple of the cofactor once clamped, so a low-order point gives
    // that all-zero secret whoever the sender is: one trial agreement tells us now.
    let trial = x25519_dalek::StaticSecret::from([1_u8; 32]);
    if !trial
        .diffie_hellman(&x25519_dalek::PublicKey::from(public))
        .was_contributory()
    {
        return Err("bad_public_key".to_owned());
    }
    Ok((public, value))
}

/// An acknowledgement the app may believe: signed by an ACTIVE pinned clinic key that it names,
/// inside the rules, and about this message. A revoked key's ack is refused (`bad_signature`),
/// whatever its `at` says: the device does not know when the key was revoked, and a revoked key
/// may be in a thief's hands, who could otherwise mark any message "filed". An honest ack that
/// arrives after its key was revoked is then shown as unverified, never as success; the same rule
/// as a delivered document's "Verified" (THREAT_MODEL DEL-08).
pub(crate) fn verify_ack(
    compact: &str,
    keys: &[ClinicKey],
    message_id: &str,
    chain_head_hex: &str,
    link: LinkIds<'_>,
) -> Result<Value, String> {
    let (value, signer) =
        verify_clinic_signed(compact, Domain::Ack, keys, true, super::ACK_MAX_BYTES)?;
    check_ack(&value)?;
    names_signer(&value, "kid", &signer)?;
    let is = |name: &str, expected: &str| value.get(name).and_then(Value::as_str) == Some(expected);
    if !is("message_id", message_id)
        || !is("chain_head", chain_head_hex)
        || !is("clinic_id", link.clinic_id)
        || !is("recipient_id", link.recipient_id)
        || !is("device_key_id", link.device_key_id)
    {
        return Err("not_this_message".into());
    }
    Ok(value)
}

/// The device's compact signed form of a canonical payload: Ed25519 over `frame(domain, payload)`.
pub(crate) fn sign_device(domain: Domain, payload: &[u8], device_signing: &[u8; 32]) -> String {
    use ed25519_dalek::{Signer, SigningKey};
    let key = SigningKey::from_bytes(device_signing);
    let signature = key.sign(&signing_input(domain, payload));
    format!("{}.{}", b64u(payload), b64u(&signature.to_bytes()))
}

/// A message's content key: 32 random bytes, in memory only.
pub(crate) fn new_content_key() -> Zeroizing<[u8; 32]> {
    let mut key = Zeroizing::new([0_u8; 32]);
    rand::RngCore::fill_bytes(&mut rand::rngs::OsRng, key.as_mut());
    key
}

fn seal_with(content_key: &[u8; 32], nonce_bytes: [u8; 12], aad: &[u8], plain: &[u8]) -> Vec<u8> {
    Aead20::new(Key::from_slice(content_key))
        .encrypt(Nonce::from_slice(&nonce_bytes), Payload { msg: plain, aad })
        .expect("ChaCha20-Poly1305 seals any length the contract allows")
}

/// The sealed envelope: the ASCII compact signed envelope under the content key, nonce
/// (all ones, 0), the envelope AAD.
pub(crate) fn seal_envelope(
    content_key: &[u8; 32],
    message_id: &str,
    link: LinkIds<'_>,
    compact: &str,
) -> Vec<u8> {
    let aad = envelope_aad(
        message_id,
        link.recipient_id,
        link.device_key_id,
        link.clinic_id,
    );
    seal_with(
        content_key,
        nonce(ENVELOPE_ATTACHMENT_INDEX, 0),
        &aad,
        compact.as_bytes(),
    )
}

/// One sealed chunk: plaintext of at most 4 MiB at (attachment position, chunk index).
pub(crate) fn seal_chunk(
    content_key: &[u8; 32],
    message_id: &str,
    attachment_id: &str,
    attachment_index: u32,
    chunk_index: u64,
    chunk_count: u64,
    plain: &[u8],
) -> Vec<u8> {
    let aad = super::chunk_aad(message_id, attachment_id, chunk_index, chunk_count);
    seal_with(
        content_key,
        nonce(attachment_index, chunk_index),
        &aad,
        plain,
    )
}

struct OsRng;

impl hpke::rand_core::TryRng for OsRng {
    type Error = hpke::rand_core::Infallible;
    fn try_next_u32(&mut self) -> Result<u32, Self::Error> {
        Ok(rand::RngCore::next_u32(&mut rand::rngs::OsRng))
    }
    fn try_next_u64(&mut self) -> Result<u64, Self::Error> {
        Ok(rand::RngCore::next_u64(&mut rand::rngs::OsRng))
    }
    fn try_fill_bytes(&mut self, bytes: &mut [u8]) -> Result<(), Self::Error> {
        rand::RngCore::fill_bytes(&mut rand::rngs::OsRng, bytes);
        Ok(())
    }
}
impl hpke::rand_core::TryCryptoRng for OsRng {}

/// The content key sealed to the clinic inbox key: `enc` (32) then the sealed key with its tag
/// (48), exactly 80 bytes, bound to the message and the sealed envelope by `key_aad`.
pub(crate) fn seal_content_key(
    inbox_public: &[u8; 32],
    content_key: &[u8; 32],
    message_id: &str,
    link: LinkIds<'_>,
    sealed_envelope_sha256: &[u8; 32],
) -> Result<[u8; SEALED_KEY_BYTES], String> {
    let public =
        <K as Kem>::PublicKey::from_bytes(inbox_public).map_err(|_| "bad_public_key".to_owned())?;
    let (enc, mut context) = hpke::setup_sender_with_rng::<ChaCha20Poly1305, HkdfSha256, K>(
        &OpModeS::Base,
        &public,
        KEY_SEAL_INFO,
        &mut OsRng,
    )
    .map_err(|_| "bad_public_key".to_owned())?;
    let aad = key_aad(
        message_id,
        link.recipient_id,
        link.device_key_id,
        link.clinic_id,
        sealed_envelope_sha256,
    );
    let sealed = context
        .seal(content_key, &aad)
        .map_err(|_| "seal_failed".to_owned())?;
    let mut out = [0_u8; SEALED_KEY_BYTES];
    out[..32].copy_from_slice(&enc.to_bytes());
    out[32..].copy_from_slice(&sealed);
    Ok(out)
}

#[cfg(test)]
mod tests {
    //! FAKE keys only, made from seed text as in the delivery fixture. Each test opens what this
    //! module seals the way the clinic would, and shows each check refusing its own break.
    use super::super::json::canonical;
    use super::super::{check_envelope, inbox_key_kid, PHASE1};
    use super::*;
    use p256::ecdsa::{signature::Signer, SigningKey};
    use p256::pkcs8::EncodePublicKey;
    use sha2::{Digest, Sha256};

    const NOW: u64 = 1_792_450_800;
    const LINK: LinkIds<'static> = LinkIds {
        clinic_id: "clinic-FAKE0001",
        recipient_id: "rcp-FAKE0001aaaaaaaaaaaa",
        device_key_id: "FAKEdevicekeyidFAKEdevicekeyidFAKEdevicekeyid0",
    };
    const REF: &str = "Rq0123456789AbCdEfGhIj";

    fn seed(text: &str) -> [u8; 32] {
        Sha256::digest(text.as_bytes()).into()
    }

    struct Clinic {
        key: SigningKey,
        pinned: ClinicKey,
    }

    fn clinic(seed_text: &str, kid: &str, status: KeyStatus) -> Clinic {
        let key = SigningKey::from_slice(&seed(seed_text)).unwrap();
        let der = key.verifying_key().to_public_key_der().unwrap();
        Clinic {
            pinned: ClinicKey {
                kid: kid.into(),
                spki: URL_SAFE_NO_PAD.encode(der.as_bytes()),
                status,
            },
            key,
        }
    }

    fn sign_clinic(clinic: &Clinic, domain: Domain, value: &Value) -> String {
        let payload = canonical(value);
        let signature: Signature = clinic.key.sign(&signing_input(domain, &payload));
        format!("{}.{}", b64u(&payload), b64u(&signature.to_bytes()))
    }

    fn request(kid: &str) -> Value {
        Value::object([
            ("clinic_id", LINK.clinic_id.into()),
            ("created_at", (NOW - 86_400).into()),
            ("expires_at", (NOW + 6 * 86_400).into()),
            ("kid", kid.into()),
            ("max_bytes", (40 * 1024 * 1024).into()),
            ("max_files", 3.into()),
            ("need", "FAKE: a recent blood test result.".into()),
            ("provider", "Dr. FAKE Provider".into()),
            ("recipient_id", LINK.recipient_id.into()),
            ("request_ref", REF.into()),
            ("typ", "mycarlos-send-request".into()),
            ("v", 1.into()),
            ("why", "FAKE: for your next visit.".into()),
        ])
    }

    fn device_x25519() -> (<K as Kem>::PrivateKey, <K as Kem>::PublicKey, [u8; 32]) {
        let secret = seed("FAKE device x25519 for send tests");
        let private = <K as Kem>::PrivateKey::from_bytes(&secret).unwrap();
        let public = <K as Kem>::sk_to_pk(&private);
        (private, public, secret)
    }

    fn seal_request_copy(
        public: &<K as Kem>::PublicKey,
        info: &[u8],
        aad: &[u8],
        plain: &[u8],
    ) -> Vec<u8> {
        let (enc, mut context) = hpke::setup_sender_with_rng::<ChaCha20Poly1305, HkdfSha256, K>(
            &OpModeS::Base,
            public,
            info,
            &mut OsRng,
        )
        .unwrap();
        let mut sealed = enc.to_bytes().to_vec();
        sealed.extend(context.seal(plain, aad).unwrap());
        sealed
    }

    #[test]
    fn a_request_copy_opens_verifies_and_is_refused_when_moved_forged_or_renamed() {
        let a = clinic("FAKE clinic key A", "kidA", KeyStatus::Active);
        let b = clinic("FAKE clinic key B", "kidB", KeyStatus::Active);
        let pinned = [a.pinned.clone()];
        let (_, public, secret) = device_x25519();
        let compact = sign_clinic(&a, Domain::Request, &request("kidA"));
        let aad = request_aad(REF, LINK.recipient_id, LINK.device_key_id);
        let sealed = seal_request_copy(&public, REQUEST_SEAL_INFO, &aad, compact.as_bytes());

        let opened = open_request_copy(&sealed, &secret, REF, LINK).unwrap();
        assert_eq!(opened, compact);
        let value = verify_request(&opened, REF, &pinned, NOW, LINK, &PHASE1).unwrap();
        assert_eq!(value.get("max_files").and_then(Value::as_int), Some(3));

        // Served under another request_ref, or to another device: the AAD does not match.
        assert_eq!(
            open_request_copy(&sealed, &secret, "Rq9876543210ZyXwVuTsRq", LINK).unwrap_err(),
            "decrypt_failed"
        );
        let other = LinkIds {
            device_key_id: "FAKEotherdevice",
            ..LINK
        };
        assert_eq!(
            open_request_copy(&sealed, &secret, REF, other).unwrap_err(),
            "decrypt_failed"
        );
        // Sealed as a delivery copy (another info): never opens as a request.
        let delivery = seal_request_copy(
            &public,
            b"carlos-emr/mycarlos-delivery/v1",
            &aad,
            compact.as_bytes(),
        );
        assert_eq!(
            open_request_copy(&delivery, &secret, REF, LINK).unwrap_err(),
            "decrypt_failed"
        );

        // Signed by a key the link does not pin (a portal's own): bad_signature.
        let forged = sign_clinic(&b, Domain::Request, &request("kidA"));
        assert_eq!(
            verify_request(&forged, REF, &pinned, NOW, LINK, &PHASE1).unwrap_err(),
            "bad_signature"
        );
        // Signed for another purpose by the right key: bad_signature.
        let other_domain = sign_clinic(&a, Domain::Ack, &request("kidA"));
        assert_eq!(
            verify_request(&other_domain, REF, &pinned, NOW, LINK, &PHASE1).unwrap_err(),
            "bad_signature"
        );
        // Signed by a pinned key that is revoked: bad_signature.
        let revoked = [clinic("FAKE clinic key A", "kidA", KeyStatus::Revoked).pinned];
        assert_eq!(
            verify_request(&compact, REF, &revoked, NOW, LINK, &PHASE1).unwrap_err(),
            "bad_signature"
        );
        // Naming another key than the one that signed: kid_mismatch.
        let renamed = sign_clinic(&a, Domain::Request, &request("kidB"));
        let both = [a.pinned.clone(), b.pinned.clone()];
        assert_eq!(
            verify_request(&renamed, REF, &both, NOW, LINK, &PHASE1).unwrap_err(),
            "kid_mismatch"
        );
        // Served under a ref it does not carry.
        assert_eq!(
            verify_request(
                &compact,
                "Rq9876543210ZyXwVuTsRq",
                &pinned,
                NOW,
                LINK,
                &PHASE1
            )
            .unwrap_err(),
            "request_ref_mismatch"
        );
        // A rule after the signature: expired.
        assert_eq!(
            verify_request(&compact, REF, &pinned, NOW + 7 * 86_400, LINK, &PHASE1).unwrap_err(),
            "expired"
        );
        // Not canonical (verified, then refused before any field is read).
        let mut spaced = canonical(&request("kidA"));
        spaced.push(b'\n');
        let signature: Signature = a.key.sign(&signing_input(Domain::Request, &spaced));
        let loose = format!("{}.{}", b64u(&spaced), b64u(&signature.to_bytes()));
        assert_eq!(
            verify_request(&loose, REF, &pinned, NOW, LINK, &PHASE1).unwrap_err(),
            "not_canonical"
        );
    }

    fn statement(public: &[u8; 32], serial: u64, status: &str) -> Value {
        statement_signed_by(public, serial, status, "kidA")
    }

    fn statement_signed_by(public: &[u8; 32], serial: u64, status: &str, signer: &str) -> Value {
        Value::object([
            ("clinic_id", LINK.clinic_id.into()),
            ("kid", inbox_key_kid(public).as_str().into()),
            ("not_after", (NOW + 20 * 86_400).into()),
            ("not_before", (NOW - 86_400).into()),
            ("public_key", b64u(public).as_str().into()),
            ("serial", serial.into()),
            ("signer_kid", signer.into()),
            ("status", status.into()),
            ("typ", "mycarlos-send-inbox-key".into()),
            ("v", 1.into()),
        ])
    }

    #[test]
    fn the_content_key_is_sealed_only_to_a_verified_inbox_key_and_opens_with_its_aad() {
        let a = clinic("FAKE clinic key A", "kidA", KeyStatus::Active);
        let pinned = [a.pinned.clone()];
        let inbox_secret = seed("FAKE clinic inbox key");
        let inbox_private = <K as Kem>::PrivateKey::from_bytes(&inbox_secret).unwrap();
        let inbox_public: [u8; 32] = <K as Kem>::sk_to_pk(&inbox_private)
            .to_bytes()
            .as_slice()
            .try_into()
            .unwrap();

        let good = sign_clinic(&a, Domain::InboxKey, &statement(&inbox_public, 2, "active"));
        let (public, _) = verify_inbox_key(&good, &pinned, NOW, LINK.clinic_id, None).unwrap();
        assert_eq!(public, inbox_public);
        // A portal's own key, unsigned by the clinic: refused, so nothing is sealed to it.
        let portal = clinic("FAKE portal key", "kidA", KeyStatus::Active);
        let forged = sign_clinic(
            &portal,
            Domain::InboxKey,
            &statement(&inbox_public, 2, "active"),
        );
        assert_eq!(
            verify_inbox_key(&forged, &pinned, NOW, LINK.clinic_id, None).unwrap_err(),
            "bad_signature"
        );
        // An older statement replayed after a newer one was seen: serial_rollback.
        let mark = InboxKeyMark {
            serial: 3,
            kid: inbox_key_kid(&inbox_public),
            revoked_kids: vec![],
        };
        assert_eq!(
            verify_inbox_key(&good, &pinned, NOW, LINK.clinic_id, Some(&mark)).unwrap_err(),
            "serial_rollback"
        );
        // An all-zero key with a correct kid and signature: HPKE cannot seal to it.
        let zero = sign_clinic(&a, Domain::InboxKey, &statement(&[0; 32], 2, "active"));
        assert_eq!(
            verify_inbox_key(&zero, &pinned, NOW, LINK.clinic_id, None).unwrap_err(),
            "bad_public_key"
        );

        let message_id = "5b0f6f0a-1c3d-4e8a-9a41-0d1e2f3a4b5c";
        let envelope_hash = [7_u8; 32];
        let content_key = new_content_key();
        let sealed =
            seal_content_key(&public, &content_key, message_id, LINK, &envelope_hash).unwrap();
        let open = |aad: &[u8]| {
            let enc = <K as Kem>::EncappedKey::from_bytes(&sealed[..32]).unwrap();
            let mut context = hpke::setup_receiver::<ChaCha20Poly1305, HkdfSha256, K>(
                &OpModeR::Base,
                &inbox_private,
                &enc,
                KEY_SEAL_INFO,
            )
            .unwrap();
            context.open(&sealed[32..], aad)
        };
        let aad = key_aad(
            message_id,
            LINK.recipient_id,
            LINK.device_key_id,
            LINK.clinic_id,
            &envelope_hash,
        );
        assert_eq!(open(&aad).unwrap(), content_key.to_vec());
        // Moved to another sealed envelope: the clinic cannot open it.
        let moved = key_aad(
            message_id,
            LINK.recipient_id,
            LINK.device_key_id,
            LINK.clinic_id,
            &[8; 32],
        );
        assert!(open(&moved).is_err());
    }

    #[test]
    fn the_envelope_is_device_signed_and_sealed_under_its_own_nonce_and_aad() {
        let device = seed("FAKE device ed25519 for send tests");
        let envelope = Value::object([
            ("attachments", Value::Arr(vec![])),
            ("body", "FAKE hello".into()),
            ("clinic_id", LINK.clinic_id.into()),
            (
                "conversation_id",
                "5b0f6f0a-1c3d-4e8a-9a41-0d1e2f3a4b5c".into(),
            ),
            ("created_at", NOW.into()),
            ("device_key_id", LINK.device_key_id.into()),
            ("expires_at", (NOW + 86_400).into()),
            ("in_reply_to", Value::Null),
            ("message_id", "5b0f6f0a-1c3d-4e8a-9a41-0d1e2f3a4b5c".into()),
            ("recipient_id", LINK.recipient_id.into()),
            ("request_ref", REF.into()),
            ("typ", "mycarlos-send-envelope".into()),
            ("v", 1.into()),
        ]);
        check_envelope(&envelope, &PHASE1, false).unwrap();
        let payload = canonical(&envelope);
        let compact = sign_device(Domain::Envelope, &payload, &device);

        // The clinic verifies it against the device's public key over the same framing.
        use ed25519_dalek::{Signature as EdSignature, SigningKey, Verifier as _};
        let public = SigningKey::from_bytes(&device).verifying_key();
        let (body, signature) = compact.split_once('.').unwrap();
        let signature = EdSignature::from_slice(&b64url_decode(signature).unwrap()).unwrap();
        let signed = b64url_decode(body).unwrap();
        assert_eq!(signed, payload);
        assert!(public
            .verify(&signing_input(Domain::Envelope, &signed), &signature)
            .is_ok());
        assert!(public
            .verify(&signing_input(Domain::Recall, &signed), &signature)
            .is_err());
        assert!(public.verify(&signed, &signature).is_err());

        let key = new_content_key();
        let message_id = "5b0f6f0a-1c3d-4e8a-9a41-0d1e2f3a4b5c";
        let sealed = seal_envelope(&key, message_id, LINK, &compact);
        assert_eq!(sealed.len(), compact.len() + 16);
        let cipher = Aead20::new(Key::from_slice(key.as_ref()));
        let aad = envelope_aad(
            message_id,
            LINK.recipient_id,
            LINK.device_key_id,
            LINK.clinic_id,
        );
        let open = |nonce_bytes: [u8; 12], aad: &[u8], bytes: &[u8]| {
            cipher.decrypt(Nonce::from_slice(&nonce_bytes), Payload { msg: bytes, aad })
        };
        assert_eq!(
            open(nonce(ENVELOPE_ATTACHMENT_INDEX, 0), &aad, &sealed).unwrap(),
            compact.as_bytes()
        );
        // Under a chunk's nonce, or another message's AAD, it does not open.
        assert!(open(nonce(0, 0), &aad, &sealed).is_err());
        let other = envelope_aad(
            "6c1a7a1b-2d4e-4f9b-8b52-1e2f3a4b5c6d",
            LINK.recipient_id,
            LINK.device_key_id,
            LINK.clinic_id,
        );
        assert!(open(nonce(ENVELOPE_ATTACHMENT_INDEX, 0), &other, &sealed).is_err());

        // A chunk moved to another place does not open.
        let attachment = "7d2b8b2c-3e5f-4a0c-9c63-2f3a4b5c6d7e";
        let chunk = seal_chunk(&key, message_id, attachment, 0, 1, 3, b"FAKE chunk");
        let here = super::super::chunk_aad(message_id, attachment, 1, 3);
        assert_eq!(open(nonce(0, 1), &here, &chunk).unwrap(), b"FAKE chunk");
        let elsewhere = super::super::chunk_aad(message_id, attachment, 2, 3);
        assert!(open(nonce(0, 2), &elsewhere, &chunk).is_err());
        assert!(open(nonce(1, 1), &here, &chunk).is_err());
    }

    fn ack(state: &str, reason: Value, scan: Value, kid: &str) -> Value {
        Value::object([
            ("at", (NOW + 600).into()),
            (
                "chain_head",
                "904f3376ecede72a9c11ee45d9c61cbab1e8a136af3f2473b3caa3367db4d5a4".into(),
            ),
            ("clinic_id", LINK.clinic_id.into()),
            ("device_key_id", LINK.device_key_id.into()),
            ("kid", kid.into()),
            ("message_id", "5b0f6f0a-1c3d-4e8a-9a41-0d1e2f3a4b5c".into()),
            ("reason", reason),
            ("recipient_id", LINK.recipient_id.into()),
            ("ref", "AbCdEfGhIjKlMnOpQrStUv".into()),
            ("scan", scan),
            ("state", state.into()),
            ("typ", "mycarlos-send-ack".into()),
            ("v", 1.into()),
        ])
    }

    #[test]
    fn an_acknowledgement_counts_only_when_signed_by_the_clinic_about_this_message() {
        let a = clinic("FAKE clinic key A", "kidA", KeyStatus::Active);
        let pinned = [a.pinned.clone()];
        let head = "904f3376ecede72a9c11ee45d9c61cbab1e8a136af3f2473b3caa3367db4d5a4";
        let id = "5b0f6f0a-1c3d-4e8a-9a41-0d1e2f3a4b5c";
        let filed = sign_clinic(
            &a,
            Domain::Ack,
            &ack("filed", Value::Null, "clean".into(), "kidA"),
        );
        assert!(verify_ack(&filed, &pinned, id, head, LINK).is_ok());
        // The same ack once the clinic has revoked that key: refused. When it was signed is not
        // known, and a revoked key may be a stolen one.
        let mut revoked = a.pinned.clone();
        revoked.status = KeyStatus::Revoked;
        assert_eq!(
            verify_ack(&filed, &[revoked], id, head, LINK).unwrap_err(),
            "bad_signature"
        );
        // The portal's own "filed": not signed by a pinned key.
        let portal = clinic("FAKE portal key", "kidA", KeyStatus::Active);
        let forged = sign_clinic(
            &portal,
            Domain::Ack,
            &ack("filed", Value::Null, "clean".into(), "kidA"),
        );
        assert_eq!(
            verify_ack(&forged, &pinned, id, head, LINK).unwrap_err(),
            "bad_signature"
        );
        // A real ack about another message: not this message's.
        assert_eq!(
            verify_ack(
                &filed,
                &pinned,
                "6c1a7a1b-2d4e-4f9b-8b52-1e2f3a4b5c6d",
                head,
                LINK
            )
            .unwrap_err(),
            "not_this_message"
        );
        // A filed that does not say the scan passed: refused by the rules.
        let unscanned = sign_clinic(
            &a,
            Domain::Ack,
            &ack("filed", Value::Null, Value::Null, "kidA"),
        );
        assert_eq!(
            verify_ack(&unscanned, &pinned, id, head, LINK).unwrap_err(),
            "scan_mismatch"
        );
    }

    /// Each of the five bindings on its own: a real ack, by the right key, that differs from this
    /// message in one of them only, is another message's (or another device's) ack.
    #[test]
    fn an_acknowledgement_for_another_chain_clinic_recipient_or_device_is_not_this_messages() {
        let a = clinic("FAKE clinic key A", "kidA", KeyStatus::Active);
        let pinned = [a.pinned.clone()];
        let head = "904f3376ecede72a9c11ee45d9c61cbab1e8a136af3f2473b3caa3367db4d5a4";
        let id = "5b0f6f0a-1c3d-4e8a-9a41-0d1e2f3a4b5c";
        let filed = sign_clinic(
            &a,
            Domain::Ack,
            &ack("filed", Value::Null, "clean".into(), "kidA"),
        );
        assert!(verify_ack(&filed, &pinned, id, head, LINK).is_ok());
        let other_head = "0000000000000000000000000000000000000000000000000000000000000001";
        let cases: [(&str, &str, LinkIds<'_>); 4] = [
            ("chain_head", other_head, LINK),
            (
                "clinic_id",
                head,
                LinkIds {
                    clinic_id: "clinic-FAKE0002",
                    ..LINK
                },
            ),
            (
                "recipient_id",
                head,
                LinkIds {
                    recipient_id: "rcp-FAKE0002bbbbbbbbbbbb",
                    ..LINK
                },
            ),
            (
                "device_key_id",
                head,
                LinkIds {
                    device_key_id: "FAKEotherdevicekeyidFAKEotherdevicekeyid00000",
                    ..LINK
                },
            ),
        ];
        for (binding, expected_head, link) in cases {
            assert_eq!(
                verify_ack(&filed, &pinned, id, expected_head, link).unwrap_err(),
                "not_this_message",
                "{binding}"
            );
        }
    }

    /// The signer must name itself, in an ack (`kid`) as in an inbox key statement
    /// (`signer_kid`): a valid signature by one pinned key under another pinned key's name is
    /// refused.
    #[test]
    fn an_ack_or_inbox_key_signed_by_one_pinned_key_under_anothers_name_is_refused() {
        let a = clinic("FAKE clinic key A", "kidA", KeyStatus::Active);
        let b = clinic("FAKE clinic key B", "kidB", KeyStatus::Active);
        let pinned = [a.pinned.clone(), b.pinned.clone()];
        let head = "904f3376ecede72a9c11ee45d9c61cbab1e8a136af3f2473b3caa3367db4d5a4";
        let id = "5b0f6f0a-1c3d-4e8a-9a41-0d1e2f3a4b5c";
        let named_b = sign_clinic(
            &a,
            Domain::Ack,
            &ack("filed", Value::Null, "clean".into(), "kidB"),
        );
        assert_eq!(
            verify_ack(&named_b, &pinned, id, head, LINK).unwrap_err(),
            "kid_mismatch"
        );

        let inbox_public = [9_u8; 32];
        let honest = sign_clinic(&a, Domain::InboxKey, &statement(&inbox_public, 2, "active"));
        assert!(verify_inbox_key(&honest, &pinned, NOW, LINK.clinic_id, None).is_ok());
        let statement_b = statement_signed_by(&inbox_public, 2, "active", "kidB");
        let misnamed = sign_clinic(&a, Domain::InboxKey, &statement_b);
        assert_eq!(
            verify_inbox_key(&misnamed, &pinned, NOW, LINK.clinic_id, None).unwrap_err(),
            "kid_mismatch"
        );
    }

    /// An inbox key statement counts only when an ACTIVE pinned key signed it: once the clinic
    /// revokes that key, nothing more is sealed to the inbox key it vouched for.
    #[test]
    fn an_inbox_key_signed_by_a_revoked_clinic_key_is_refused() {
        let a = clinic("FAKE clinic key A", "kidA", KeyStatus::Active);
        let inbox_public = [9_u8; 32];
        let good = sign_clinic(&a, Domain::InboxKey, &statement(&inbox_public, 2, "active"));
        let pinned = [a.pinned.clone()];
        assert!(verify_inbox_key(&good, &pinned, NOW, LINK.clinic_id, None).is_ok());
        let mut revoked = a.pinned.clone();
        revoked.status = KeyStatus::Revoked;
        assert_eq!(
            verify_inbox_key(&good, &[revoked], NOW, LINK.clinic_id, None).unwrap_err(),
            "bad_signature"
        );
    }

    /// The signature is checked before a byte of the payload is parsed (check order, step 2 before
    /// 3): bytes that are not JSON under a signature no pinned key made are `bad_signature`, and
    /// only under a pinned key's signature do they reach the parser (`not_json`).
    #[test]
    fn a_wrong_signature_over_bytes_that_are_not_json_is_a_bad_signature_not_bad_json() {
        let a = clinic("FAKE clinic key A", "kidA", KeyStatus::Active);
        let pinned = [a.pinned.clone()];
        let garbage = b"FAKE: not JSON at all {";
        let sign_raw = |by: &Clinic| {
            let signature: Signature = by.key.sign(&signing_input(Domain::Ack, garbage));
            format!("{}.{}", b64u(garbage), b64u(&signature.to_bytes()))
        };
        let portal = clinic("FAKE portal key", "kidA", KeyStatus::Active);
        assert_eq!(
            verify_ack(&sign_raw(&portal), &pinned, "x", "y", LINK).unwrap_err(),
            "bad_signature"
        );
        assert_eq!(
            verify_ack(&sign_raw(&a), &pinned, "x", "y", LINK).unwrap_err(),
            "not_json"
        );
    }

    /// Each object's size ceiling comes before its signature (check order, step 1): an oversized
    /// payload is refused as `object_too_large` without any key being tried, and one byte under
    /// the ceiling it goes on to the signature.
    #[test]
    fn an_oversized_request_ack_or_inbox_key_is_too_large_before_its_signature_is_checked() {
        let a = clinic("FAKE clinic key A", "kidA", KeyStatus::Active);
        let pinned = [a.pinned.clone()];
        let unsigned = |size: usize| format!("{}.{}", b64u(&vec![b'x'; size]), b64u(&[1_u8; 64]));
        type Check<'a> = &'a dyn Fn(&str) -> String;
        let request: Check<'_> =
            &|compact| verify_request(compact, REF, &pinned, NOW, LINK, &PHASE1).unwrap_err();
        let ack: Check<'_> = &|compact| verify_ack(compact, &pinned, "x", "y", LINK).unwrap_err();
        let inbox: Check<'_> =
            &|compact| verify_inbox_key(compact, &pinned, NOW, LINK.clinic_id, None).unwrap_err();
        for (name, max, check) in [
            ("request", super::super::REQUEST_MAX_BYTES, request),
            ("ack", super::super::ACK_MAX_BYTES, ack),
            (
                "inbox key",
                super::super::INBOX_KEY_STATEMENT_MAX_BYTES,
                inbox,
            ),
        ] {
            assert_eq!(check(&unsigned(max + 1)), "object_too_large", "{name}");
            assert_eq!(check(&unsigned(max)), "bad_signature", "{name}");
        }
    }

    #[test]
    fn a_compact_form_with_bad_halves_is_refused_before_any_key_runs() {
        let a = clinic("FAKE clinic key A", "kidA", KeyStatus::Active);
        let pinned = [a.pinned];
        for compact in ["", "abc", "a.b.c", "AQ==.AQ", "AQ.AR"] {
            assert_eq!(
                verify_ack(compact, &pinned, "x", "y", LINK).unwrap_err(),
                "not_base64url",
                "{compact:?}"
            );
        }
        assert_eq!(
            verify_ack("AQ.AQ", &pinned, "x", "y", LINK).unwrap_err(),
            "bad_signature"
        );
    }
}
