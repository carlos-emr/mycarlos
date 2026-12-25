//! Sending to a clinic end to end (#282, slice 1f), against a FAKE portal and a FAKE clinic: the
//! clinic signs its inbox key, its requests and its acknowledgements with a FAKE P-256 key pinned
//! on the link, and opens what the app sent the way CARLOS would. FAKE data only.

use super::sent_record::{SendStatus, SentMessage};
use super::*;
use crate::portal_client::ApiResponse;
use crate::portal_link::{ClinicKey, KeyStatus, LinkError, StoredLink};
use crate::portal_send::{self, Call, SendProblem};
use crate::send_contract::{
    self as contract,
    crypto::LinkIds,
    json::{self, b64u, Value},
    Domain, KEY_SEAL_INFO, REQUEST_SEAL_INFO,
};
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use chacha20poly1305::{
    aead::{Aead, KeyInit, Payload},
    ChaCha20Poly1305 as Aead20, Key, Nonce,
};
use hpke::{
    aead::ChaCha20Poly1305, kdf::HkdfSha256, kem::X25519HkdfSha256, Deserializable, Kem, OpModeR,
    OpModeS, Serializable,
};
use p256::ecdsa::{signature::Signer, Signature, SigningKey};
use p256::pkcs8::EncodePublicKey;
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;
use std::io::Cursor;
use std::sync::Mutex;

type K = X25519HkdfSha256;

const PASSWORD: &str = "harbor-lantern-violet-meadow-582";
const NOW: u64 = 1_792_450_800;
const NOW_MS: u64 = NOW * 1000;
const REF: &str = "Rq0123456789AbCdEfGhIj";

fn seed(text: &str) -> [u8; 32] {
    Sha256::digest(text.as_bytes()).into()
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

/// The FAKE clinic: its signing key (pinned on the link) and its inbox key pair.
struct Clinic {
    signing: SigningKey,
    /// The signing key's id as a stored link requires it: the SHA-256 of its SPKI DER.
    kid: String,
    inbox_secret: <K as Kem>::PrivateKey,
    inbox_public: [u8; 32],
}

impl Clinic {
    fn new() -> Self {
        let inbox_secret = <K as Kem>::PrivateKey::from_bytes(&seed("FAKE clinic inbox")).unwrap();
        let public = <K as Kem>::sk_to_pk(&inbox_secret);
        let signing = SigningKey::from_slice(&seed("FAKE clinic send key")).unwrap();
        let der = signing.verifying_key().to_public_key_der().unwrap();
        Self {
            kid: URL_SAFE_NO_PAD.encode(Sha256::digest(der.as_bytes())),
            signing,
            inbox_public: public.to_bytes().into(),
            inbox_secret,
        }
    }

    fn pinned(&self) -> ClinicKey {
        let der = self.signing.verifying_key().to_public_key_der().unwrap();
        ClinicKey {
            kid: self.kid.clone(),
            spki: URL_SAFE_NO_PAD.encode(der.as_bytes()),
            status: KeyStatus::Active,
        }
    }

    fn sign(&self, domain: Domain, value: &Value) -> String {
        let payload = json::canonical(value);
        let signature: Signature = self
            .signing
            .sign(&contract::signing_input(domain, &payload));
        format!("{}.{}", b64u(&payload), b64u(&signature.to_bytes()))
    }

    fn statement(&self, serial: u64) -> String {
        self.statement_for(&self.inbox_public, serial)
    }

    fn statement_for(&self, public: &[u8; 32], serial: u64) -> String {
        self.statement_with_status(public, serial, "active")
    }

    fn statement_with_status(&self, public: &[u8; 32], serial: u64, status: &str) -> String {
        self.sign(
            Domain::InboxKey,
            &Value::object([
                ("clinic_id", Value::from(LINK_CLINIC)),
                ("kid", Value::from(contract::inbox_key_kid(public).as_str())),
                ("not_after", Value::from(NOW + 20 * 86_400)),
                ("not_before", Value::from(NOW - 86_400)),
                ("public_key", Value::from(b64u(public).as_str())),
                ("serial", Value::from(serial)),
                ("signer_kid", Value::from(self.kid.as_str())),
                ("status", Value::from(status)),
                ("typ", Value::from("mycarlos-send-inbox-key")),
                ("v", Value::from(1_u64)),
            ]),
        )
    }

    /// The request, signed, then sealed to the device's x25519 key as the clinic would.
    fn sealed_request(&self, link: &StoredLink, request_ref: &str, max_bytes: u64) -> String {
        let clinic = link.clinic.as_ref().unwrap();
        let compact = self.sign(
            Domain::Request,
            &Value::object([
                ("clinic_id", Value::from(clinic.clinic_id.as_str())),
                ("created_at", Value::from(NOW - 86_400)),
                ("expires_at", Value::from(NOW + 6 * 86_400)),
                ("kid", Value::from(self.kid.as_str())),
                ("max_bytes", Value::from(max_bytes)),
                ("max_files", Value::from(1_u64)),
                ("need", Value::from("FAKE: your home blood pressure log.")),
                ("provider", Value::from("Dr. FAKE Provider")),
                ("recipient_id", Value::from(clinic.recipient_id.as_str())),
                ("request_ref", Value::from(request_ref)),
                ("typ", Value::from("mycarlos-send-request")),
                ("v", Value::from(1_u64)),
                ("why", Value::from("FAKE: for your visit next week.")),
            ]),
        );
        let (device_x25519, _) = link.keys.public();
        let public = <K as Kem>::PublicKey::from_bytes(&device_x25519).unwrap();
        let (enc, mut context) = hpke::setup_sender_with_rng::<ChaCha20Poly1305, HkdfSha256, K>(
            &OpModeS::Base,
            &public,
            REQUEST_SEAL_INFO,
            &mut OsRng,
        )
        .unwrap();
        let aad = contract::request_aad(request_ref, &clinic.recipient_id, &clinic.device_key_id);
        let mut sealed = enc.to_bytes().to_vec();
        sealed.extend(context.seal(compact.as_bytes(), &aad).unwrap());
        b64u(&sealed)
    }

    fn ack(&self, link: &StoredLink, message: &SentMessage, state: &str) -> String {
        let clinic = link.clinic.as_ref().unwrap();
        let scan = if state == "filed" {
            Value::from("clean")
        } else {
            Value::Null
        };
        self.sign(
            Domain::Ack,
            &Value::object([
                ("at", Value::from(NOW + 600)),
                ("chain_head", Value::from(message.chain_head.as_str())),
                ("clinic_id", Value::from(clinic.clinic_id.as_str())),
                ("device_key_id", Value::from(clinic.device_key_id.as_str())),
                ("kid", Value::from(self.kid.as_str())),
                (
                    "message_id",
                    Value::from(message.message_id.to_string().as_str()),
                ),
                ("reason", Value::Null),
                ("recipient_id", Value::from(clinic.recipient_id.as_str())),
                ("ref", Value::from("AbCdEfGhIjKlMnOpQrStUv")),
                ("scan", scan),
                ("state", Value::from(state)),
                ("typ", Value::from("mycarlos-send-ack")),
                ("v", Value::from(1_u64)),
            ]),
        )
    }
}

/// The FAKE link's clinic id (the accepted-link fixture's).
const LINK_CLINIC: &str = "FAKE-m3-clinic";

/// What the FAKE portal holds and how it answers.
#[derive(Default)]
struct Portal {
    capabilities: Option<serde_json::Value>,
    requests: Vec<serde_json::Value>,
    /// When set, the request listing in pages: keyed by the `after` it is asked with ("" for the
    /// first), each with its requests and its `next_cursor`. An unlisted `after` is not found.
    request_pages: BTreeMap<String, (Vec<serde_json::Value>, Option<String>)>,
    outer: Option<Vec<u8>>,
    state: String,
    envelope: Option<Vec<u8>>,
    chunks: BTreeMap<u64, Vec<u8>>,
    ack: Option<String>,
    /// Chunk puts that fail once with a dropped connection.
    drop_chunk: Option<u64>,
    /// An answer to `complete` other than 200.
    complete_answer: Option<(u16, serde_json::Value)>,
    /// An answer to the create other than 201, on every attempt.
    create_answer: Option<(u16, serde_json::Value)>,
    /// An answer to a cancel other than the portal's own.
    cancel_answer: Option<(u16, serde_json::Value)>,
    /// An answer to one chunk's put other than 200 (the chunk is not stored).
    chunk_answer: Option<(u64, u16, serde_json::Value)>,
    calls: Vec<(String, String)>,
    /// What the vault held when the create arrived.
    kept_at_create: Option<Vec<SendStatus>>,
}

fn answer(status: u16, body: serde_json::Value) -> Result<ApiResponse, LinkError> {
    Ok(ApiResponse {
        status,
        body: zeroize::Zeroizing::new(serde_json::to_vec(&body).unwrap()),
        date: None,
        retry_after: None,
    })
}

fn first_attachment(envelope: &Value) -> &Value {
    match envelope.get("attachments") {
        Some(Value::Arr(items)) => &items[0],
        _ => panic!("no attachments"),
    }
}

fn hex_sha(bytes: &[u8]) -> String {
    crate::history::hex(&contract::sha256(bytes))
}

impl Portal {
    fn handle(&mut self, store: &VaultStore, call: Call) -> Result<ApiResponse, LinkError> {
        self.calls.push((call.method.to_owned(), call.path.clone()));
        let path = call.path.clone();
        let tail: Vec<&str> = path.split('?').next().unwrap().split('/').skip(3).collect();
        let not_found = || answer(404, serde_json::json!({"code": "not_found"}));
        match (call.method, tail.as_slice()) {
            ("GET", ["send-capabilities"]) => match &self.capabilities {
                Some(caps) => answer(200, caps.clone()),
                None => answer(404, serde_json::json!({"detail": "not found"})),
            },
            ("GET", ["upload-requests"]) if !self.request_pages.is_empty() => {
                let after = path.split_once("?after=").map_or("", |(_, after)| after);
                match self.request_pages.get(after) {
                    Some((requests, next)) => answer(
                        200,
                        serde_json::json!({"requests": requests, "next_cursor": next}),
                    ),
                    None => not_found(),
                }
            }
            ("GET", ["upload-requests"]) => answer(
                200,
                serde_json::json!({"requests": self.requests, "next_cursor": null}),
            ),
            ("POST", ["sends"]) => {
                self.kept_at_create = Some(
                    store
                        .sent_messages()
                        .unwrap()
                        .iter()
                        .map(|m| m.status)
                        .collect(),
                );
                if let Some((status, body)) = self.create_answer.clone() {
                    return answer(status, body);
                }
                match &self.outer {
                    Some(kept) if *kept != call.body => {
                        answer(409, serde_json::json!({"code": "send_conflict"}))
                    }
                    Some(_) => answer(200, serde_json::json!({"state": self.state})),
                    None => {
                        self.outer = Some(call.body);
                        self.state = "queued".into();
                        answer(201, serde_json::json!({"state": "queued"}))
                    }
                }
            }
            ("PUT", ["sends", _, "envelope"]) => {
                assert_eq!(
                    call.chunk_sha256.as_deref(),
                    Some(hex_sha(&call.body).as_str())
                );
                self.envelope = Some(call.body);
                answer(200, serde_json::json!({"stored": true}))
            }
            ("PUT", ["sends", _, "attachments", "0", "chunks", n]) => {
                let n: u64 = n.parse().unwrap();
                assert_eq!(
                    call.chunk_sha256.as_deref(),
                    Some(hex_sha(&call.body).as_str())
                );
                if self.drop_chunk == Some(n) {
                    self.drop_chunk = None;
                    return Err(LinkError::Network);
                }
                if let Some((at, status, body)) = self.chunk_answer.clone() {
                    if at == n {
                        return answer(status, body);
                    }
                }
                self.chunks.insert(n, call.body);
                answer(200, serde_json::json!({"stored": true}))
            }
            ("GET", ["sends", _]) => {
                if self.outer.is_none() || self.state == "cancelled" {
                    return not_found();
                }
                answer(
                    200,
                    serde_json::json!({
                        "state": self.state,
                        "envelope": self.envelope.as_deref().map(hex_sha),
                        "chunks": self.chunks.iter().map(|(n, bytes)| serde_json::json!({
                            "attachment": 0, "chunk": n, "sha256": hex_sha(bytes)
                        })).collect::<Vec<_>>(),
                        "ack": self.ack,
                    }),
                )
            }
            ("POST", ["sends", _, "complete"]) => {
                if let Some((status, body)) = self.complete_answer.clone() {
                    return answer(status, body);
                }
                self.state = "received".into();
                answer(200, serde_json::json!({"state": "received"}))
            }
            ("POST", ["sends", _, "cancel"]) => {
                if let Some((status, body)) = self.cancel_answer.clone() {
                    return answer(status, body);
                }
                if self.outer.is_none() {
                    return not_found();
                }
                self.state = "cancelled".into();
                self.envelope = None;
                self.chunks.clear();
                answer(200, serde_json::json!({"state": "cancelled"}))
            }
            other => panic!("unexpected call {other:?}"),
        }
    }
}

struct Fixture {
    _temp: tempfile::TempDir,
    store: VaultStore,
    link: StoredLink,
    clinic: Clinic,
    portal: Mutex<Portal>,
}

impl Fixture {
    fn new() -> Self {
        let temp = tempfile::tempdir().unwrap();
        let store = VaultStore::new(temp.path().join("vault"));
        store.create(PASSWORD, "FAKE Sender", 1).unwrap();
        let clinic = Clinic::new();
        let mut link = super::automatic_collection_tests::accepted_links()[0].clone();
        link.clinic
            .as_mut()
            .unwrap()
            .clinic_keys
            .push(clinic.pinned());
        assert_eq!(link.clinic.as_ref().unwrap().clinic_id, LINK_CLINIC);
        let held = link.clone();
        store
            .mutate_recorded(|manifest, _| {
                manifest.portal_links.push(held);
                Ok(())
            })
            .unwrap();
        let portal = Portal {
            capabilities: Some(capabilities(Some(clinic.statement(5)), true)),
            requests: vec![request_item(
                REF,
                "open",
                clinic.sealed_request(&link, REF, 20 * 1024 * 1024),
            )],
            ..Portal::default()
        };
        Self {
            _temp: temp,
            store,
            link,
            clinic,
            portal: Mutex::new(portal),
        }
    }

    fn session(&self) -> u64 {
        self.store.portal_link_ticket()
    }

    fn portal(&self) -> std::sync::MutexGuard<'_, Portal> {
        self.portal.lock().unwrap()
    }

    fn gateway(
        &self,
    ) -> impl Fn(&StoredLink, Call, &dyn Fn() -> bool) -> Result<ApiResponse, LinkError> + '_ {
        move |link: &StoredLink, call: Call, cancelled: &dyn Fn() -> bool| {
            assert_eq!(link.id, self.link.id);
            if cancelled() {
                return Err(LinkError::Cancelled);
            }
            self.portal().handle(&self.store, call)
        }
    }

    fn import_pdf(&self, name: &str, bytes: Vec<u8>) -> Uuid {
        let person = self.store.snapshot().unwrap().profiles[0].id;
        self.store
            .import(
                person,
                Vec::new(),
                vec![ImportSource {
                    display_name: name.to_owned(),
                    reader: Box::new(Cursor::new(bytes)),
                }],
                5,
            )
            .unwrap()
            .imported[0]
    }

    fn send(&self, record: Uuid) -> portal_send::SendReply {
        portal_send::send(
            &self.store,
            self.session(),
            &self.gateway(),
            self.link.id,
            REF,
            record,
            NOW,
            NOW_MS,
        )
        .unwrap()
    }

    fn refresh(&self) -> sent_record::SentList {
        portal_send::refresh(&self.store, self.session(), &self.gateway(), NOW, NOW_MS).unwrap()
    }

    fn only_message(&self) -> SentMessage {
        let messages = self.store.sent_messages().unwrap();
        assert_eq!(messages.len(), 1);
        messages[0].clone()
    }
}

fn capabilities(statement: Option<String>, requested: bool) -> serde_json::Value {
    serde_json::json!({
        "versions": ["mycarlos-send/1"],
        "enabled": true,
        "phase": "phase1",
        "max_attachment_bytes": 20 * 1024 * 1024,
        "max_message_bytes": 64 * 1024 * 1024,
        "max_attachments": 10,
        "chunk_size": 4 * 1024 * 1024,
        "media_types": ["application/pdf", "image/jpeg", "image/png", "image/heic"],
        "inbox_key_statement": statement,
        "retention_days": 7,
        "requested_send": requested,
        "anytime_send": false,
        "a_later_field": {"ignored": true},
    })
}

fn request_item(request_ref: &str, state: &str, sealed: String) -> serde_json::Value {
    serde_json::json!({
        "request_ref": request_ref,
        "state": state,
        "created_at": NOW - 86_400,
        "expires_at": NOW + 6 * 86_400,
        "max_files": 1,
        "max_bytes": 20 * 1024 * 1024,
        "sealed": sealed,
    })
}

/// A FAKE PDF of `size` bytes: a real header, filler, an end marker.
fn fake_pdf(size: usize) -> Vec<u8> {
    let mut bytes = b"%PDF-1.7\n% FAKE blood pressure log\n".to_vec();
    bytes.resize(size - 6, b'x');
    bytes.extend(b"%%EOF\n");
    bytes
}

/// Opens what the portal holds the way CARLOS would: the content key with the inbox key, the
/// envelope and every chunk with it. Returns the envelope's payload and the file's bytes.
fn open_as_clinic(f: &Fixture) -> (Value, Vec<u8>) {
    let portal = f.portal();
    let outer = json::parse(std::str::from_utf8(portal.outer.as_ref().unwrap()).unwrap()).unwrap();
    let text = |name: &str| outer.get(name).and_then(Value::as_str).unwrap().to_owned();
    let mid = text("message_id");
    let clinic = f.link.clinic.as_ref().unwrap();
    let link = LinkIds {
        clinic_id: &clinic.clinic_id,
        recipient_id: &clinic.recipient_id,
        device_key_id: &clinic.device_key_id,
    };
    let sealed_envelope = portal.envelope.as_ref().unwrap();
    assert_eq!(hex_sha(sealed_envelope), text("envelope_sha256"));
    let sealed_key = json::b64url_decode(&text("sealed_key")).unwrap();
    assert_eq!(
        text("sealed_key_kid"),
        contract::inbox_key_kid(&f.clinic.inbox_public)
    );
    let enc = <K as Kem>::EncappedKey::from_bytes(&sealed_key[..32]).unwrap();
    let mut context = hpke::setup_receiver::<ChaCha20Poly1305, HkdfSha256, K>(
        &OpModeR::Base,
        &f.clinic.inbox_secret,
        &enc,
        KEY_SEAL_INFO,
    )
    .unwrap();
    let key_aad = contract::key_aad(
        &mid,
        link.recipient_id,
        link.device_key_id,
        link.clinic_id,
        &contract::sha256(sealed_envelope),
    );
    let content_key = context.open(&sealed_key[32..], &key_aad).unwrap();
    let aead = Aead20::new(Key::from_slice(&content_key));
    let compact = aead
        .decrypt(
            Nonce::from_slice(&contract::nonce(contract::ENVELOPE_ATTACHMENT_INDEX, 0)),
            Payload {
                msg: sealed_envelope,
                aad: &contract::envelope_aad(
                    &mid,
                    link.recipient_id,
                    link.device_key_id,
                    link.clinic_id,
                ),
            },
        )
        .unwrap();
    let compact = String::from_utf8(compact).unwrap();
    let envelope = json::check_compact_payload(compact.split('.').next().unwrap()).unwrap();
    let attachment = first_attachment(&envelope);
    let aid = attachment
        .get("attachment_id")
        .and_then(Value::as_str)
        .unwrap()
        .to_owned();
    let count = attachment
        .get("chunk_count")
        .and_then(Value::as_int)
        .unwrap();
    assert_eq!(portal.chunks.len() as u64, count);
    let mut plain = Vec::new();
    let mut hashes = Vec::new();
    for (index, sealed) in &portal.chunks {
        hashes.push(contract::sha256(sealed));
        plain.extend(
            aead.decrypt(
                Nonce::from_slice(&contract::nonce(0, *index)),
                Payload {
                    msg: sealed,
                    aad: &contract::chunk_aad(&mid, &aid, *index, count),
                },
            )
            .unwrap(),
        );
    }
    // The chain the outer record names is the one the chunks make.
    let head = contract::head_from_hashes(&mid, &aid, &hashes);
    let message_head = contract::message_head(&mid, &contract::sha256(sealed_envelope), &[head]);
    assert_eq!(crate::history::hex(&message_head), text("chain_head"));
    (envelope, plain)
}

#[test]
fn a_request_is_answered_with_one_pdf_the_clinic_opens_and_it_is_kept_before_any_upload() {
    let f = Fixture::new();
    // Two chunks: 4 MiB and the rest.
    let pdf = fake_pdf(4 * 1024 * 1024 + 300_000);
    let record = f.import_pdf("FAKE/BP log:\u{202e}march.pdf", pdf.clone());
    let clinics = portal_send::clinics(&f.store, f.session(), &f.gateway(), NOW).unwrap();
    assert_eq!(clinics.len(), 1);
    assert_eq!(clinics[0].problem, None);
    assert_eq!(clinics[0].requests.len(), 1);
    assert_eq!(
        clinics[0].requests[0].need,
        "FAKE: your home blood pressure log."
    );
    assert!(clinics[0].requests[0].open);

    let reply = f.send(record);
    assert_eq!(reply.problem, None);
    assert_eq!(reply.status, Some(SendStatus::Received));
    // The message was in the vault, on its way, before the portal heard of it.
    assert_eq!(f.portal().kept_at_create, Some(vec![SendStatus::Sending]));
    let kept = f.only_message();
    assert_eq!(kept.status, SendStatus::Received);
    assert_eq!(kept.attachments[0].record_id, Some(record));
    assert_eq!(kept.attachments[0].chunk_count, 2);
    // The record's own name, as import cleaned it: no folder, no bidi control, no colon.
    // (`a_file_name_is_cleaned_for_the_envelope` checks the send's own cleaning.)
    assert_eq!(kept.attachments[0].name, "BP log_march.pdf");

    let (envelope, plain) = open_as_clinic(&f);
    assert_eq!(plain, pdf);
    let attachment = first_attachment(&envelope);
    assert_eq!(
        attachment.get("sha256").and_then(Value::as_str),
        Some(hex_sha(&pdf).as_str())
    );
    assert_eq!(
        attachment
            .get("provenance")
            .and_then(|p| p.get("kind"))
            .and_then(Value::as_str),
        Some("patient-original")
    );
    assert_eq!(
        envelope.get("request_ref").and_then(Value::as_str),
        Some(REF)
    );
    // The send slot is empty again: nothing sealed waits in memory.
    assert_eq!(f.store.with_send_slot(|slot| slot.live_message()), None);
}

#[test]
fn nothing_is_offered_or_sent_unless_the_portal_says_so_and_the_inbox_key_verifies() {
    let f = Fixture::new();
    let record = f.import_pdf("FAKE.pdf", fake_pdf(2_000));
    let other = Clinic {
        signing: SigningKey::from_slice(&seed("FAKE portal's own key")).unwrap(),
        ..Clinic::new()
    };
    let cases: Vec<(Option<serde_json::Value>, SendProblem)> = vec![
        (None, SendProblem::NotOffered),
        (
            Some(serde_json::json!({"enabled": false})),
            SendProblem::NotOffered,
        ),
        (
            Some(capabilities(Some(f.clinic.statement(5)), false)),
            SendProblem::NotAccepting,
        ),
        (Some(capabilities(None, true)), SendProblem::KeyUnverified),
        // Signed by a key the link never pinned: the portal cannot swap the clinic's inbox key.
        (
            Some(capabilities(Some(other.statement(9)), true)),
            SendProblem::KeyUnverified,
        ),
    ];
    for (caps, problem) in cases {
        f.portal().capabilities = caps;
        f.portal().calls.clear();
        let clinics = portal_send::clinics(&f.store, f.session(), &f.gateway(), NOW).unwrap();
        assert_eq!(clinics[0].problem, Some(problem));
        assert!(clinics[0].requests.is_empty());
        assert_eq!(f.send(record).problem, Some(problem));
        let calls = f.portal().calls.clone();
        assert!(calls.iter().all(|(m, _)| m == "GET"), "{calls:?}");
        assert!(f.store.sent_messages().unwrap().is_empty());
    }
}

#[test]
fn an_inbox_key_statement_never_goes_back_to_an_older_serial() {
    let f = Fixture::new();
    let record = f.import_pdf("FAKE.pdf", fake_pdf(2_000));
    assert!(
        portal_send::clinics(&f.store, f.session(), &f.gateway(), NOW).unwrap()[0]
            .problem
            .is_none()
    );
    // A replayed older statement, for another key the clinic once signed.
    let (_, older_public) = <K as Kem>::derive_keypair(&seed("FAKE older inbox"));
    let older = f.clinic.statement_for(&older_public.to_bytes().into(), 4);
    f.portal().capabilities = Some(capabilities(Some(older), true));
    assert_eq!(f.send(record).problem, Some(SendProblem::KeyUnverified));
    assert!(f.store.sent_messages().unwrap().is_empty());
    // The mark survives a lock.
    f.store.lock();
    f.store.unlock(PASSWORD).unwrap();
    assert_eq!(
        f.store.inbox_key_mark(f.link.id).unwrap().unwrap().serial,
        5
    );
}

#[test]
fn a_signed_revocation_of_the_inbox_key_is_remembered_so_the_key_is_never_used_again() {
    let f = Fixture::new();
    let record = f.import_pdf("FAKE.pdf", fake_pdf(2_000));
    let problem = |statement: String| {
        f.portal().capabilities = Some(capabilities(Some(statement), true));
        portal_send::clinics(&f.store, f.session(), &f.gateway(), NOW).unwrap()[0].problem
    };
    let inbox = f.clinic.inbox_public;
    let kid = contract::inbox_key_kid(&inbox);
    assert_eq!(problem(f.clinic.statement(5)), None);
    // The clinic signs that its inbox key is revoked: nothing is offered, and the device keeps
    // the revoked kid with the newer serial.
    assert_eq!(
        problem(f.clinic.statement_with_status(&inbox, 6, "revoked")),
        Some(SendProblem::KeyUnverified)
    );
    let mark = f.store.inbox_key_mark(f.link.id).unwrap().unwrap();
    assert_eq!((mark.serial, mark.kid.as_str()), (6, kid.as_str()));
    assert_eq!(mark.revoked_kids, vec![kid.clone()]);
    // A portal replaying the key as active, at the old serial or at a newer one, is refused;
    // the mark survives a lock.
    f.store.lock();
    f.store.unlock(PASSWORD).unwrap();
    for serial in [5, 7] {
        assert_eq!(
            problem(f.clinic.statement(serial)),
            Some(SendProblem::KeyUnverified)
        );
        assert_eq!(f.send(record).problem, Some(SendProblem::KeyUnverified));
    }
    assert!(f.store.sent_messages().unwrap().is_empty());
    // The clinic's next inbox key, signed at a newer serial, is used.
    let (_, next_public) = <K as Kem>::derive_keypair(&seed("FAKE next inbox"));
    let next = f.clinic.statement_for(&next_public.to_bytes().into(), 8);
    assert_eq!(problem(next), None);
    let mark = f.store.inbox_key_mark(f.link.id).unwrap().unwrap();
    assert_eq!(mark.serial, 8);
    assert_eq!(mark.revoked_kids, vec![kid]);
}

#[test]
fn requests_are_read_page_by_page_while_the_cursor_is_a_short_number_and_open_ones_come_first() {
    let f = Fixture::new();
    let [a, b, c, d] = [
        "Rq0123456789AbCdEfGhIk",
        "Rq0123456789AbCdEfGhIl",
        "Rq0123456789AbCdEfGhIm",
        "Rq0123456789AbCdEfGhIn",
    ];
    let item = |request_ref: &str, state: &str| {
        request_item(
            request_ref,
            state,
            f.clinic.sealed_request(&f.link, request_ref, 1024 * 1024),
        )
    };
    let too_long = "1".repeat(21);
    let pages = BTreeMap::from([
        (
            String::new(),
            (
                vec![item(c, "open"), item(a, "closed")],
                Some("7".to_owned()),
            ),
        ),
        (
            "7".to_owned(),
            (vec![item(b, "open")], Some("12".to_owned())),
        ),
        // A cursor longer than 20 digits ends the listing: its page is never asked for.
        (
            "12".to_owned(),
            (vec![item(REF, "open")], Some(too_long.clone())),
        ),
        (too_long, (vec![item(d, "open")], None)),
    ]);
    f.portal().request_pages = pages;
    let clinics = portal_send::clinics(&f.store, f.session(), &f.gateway(), NOW).unwrap();
    assert_eq!(clinics[0].problem, None);
    assert_eq!(clinics[0].unreadable, 0);
    // Open requests first, then by expiry (here all the same) and reference; the closed one last.
    let shown: Vec<(&str, bool)> = clinics[0]
        .requests
        .iter()
        .map(|card| (card.request_ref.as_str(), card.open))
        .collect();
    assert_eq!(shown, vec![(REF, true), (b, true), (c, true), (a, false)]);
    let listed: Vec<String> = f
        .portal()
        .calls
        .iter()
        .filter(|(_, path)| path.starts_with("/api/mycarlos/upload-requests"))
        .map(|(_, path)| path.clone())
        .collect();
    assert_eq!(
        listed,
        vec![
            "/api/mycarlos/upload-requests",
            "/api/mycarlos/upload-requests?after=7",
            "/api/mycarlos/upload-requests?after=12",
        ]
    );
    // A cursor that is not a number, or is empty, ends the listing after its page too.
    for cursor in ["7a", ""] {
        f.portal().calls.clear();
        let mut pages = BTreeMap::from([(
            String::new(),
            (vec![item(c, "open")], Some(cursor.to_owned())),
        )]);
        if !cursor.is_empty() {
            pages.insert(cursor.to_owned(), (vec![item(d, "open")], None));
        }
        f.portal().request_pages = pages;
        let clinics = portal_send::clinics(&f.store, f.session(), &f.gateway(), NOW).unwrap();
        let refs: Vec<&str> = clinics[0]
            .requests
            .iter()
            .map(|card| card.request_ref.as_str())
            .collect();
        assert_eq!(refs, vec![c], "{cursor:?}");
    }
}

#[test]
fn a_request_that_does_not_open_or_verify_is_never_shown_and_a_closed_one_is_not_answered() {
    let f = Fixture::new();
    let record = f.import_pdf("FAKE.pdf", fake_pdf(2_000));
    let other = Clinic {
        signing: SigningKey::from_slice(&seed("FAKE portal's own key")).unwrap(),
        ..Clinic::new()
    };
    let moved = f.clinic.sealed_request(&f.link, REF, 1_000_000);
    f.portal().requests = vec![
        // Sealed for this ref, served under another.
        request_item("Zz0123456789AbCdEfGhIj", "open", moved),
        // Signed by a key the link never pinned.
        request_item(
            "Yy0123456789AbCdEfGhIj",
            "open",
            other.sealed_request(&f.link, "Yy0123456789AbCdEfGhIj", 1_000_000),
        ),
        request_item(
            REF,
            "submitted",
            f.clinic.sealed_request(&f.link, REF, 1_000_000),
        ),
    ];
    let clinics = portal_send::clinics(&f.store, f.session(), &f.gateway(), NOW).unwrap();
    assert_eq!(clinics[0].unreadable, 2);
    assert_eq!(clinics[0].requests.len(), 1);
    assert!(!clinics[0].requests[0].open);
    assert_eq!(f.send(record).problem, Some(SendProblem::RequestClosed));
    assert!(f.store.sent_messages().unwrap().is_empty());
}

#[test]
fn a_file_over_the_requests_limit_is_refused_before_anything_is_sealed() {
    let f = Fixture::new();
    f.portal().requests = vec![request_item(
        REF,
        "open",
        f.clinic.sealed_request(&f.link, REF, 10_000),
    )];
    let record = f.import_pdf("FAKE.pdf", fake_pdf(10_001));
    assert_eq!(f.send(record).problem, Some(SendProblem::FileTooLarge));
    assert!(f.store.sent_messages().unwrap().is_empty());
}

#[test]
fn a_dropped_connection_resumes_in_the_same_run_with_the_same_bytes() {
    let f = Fixture::new();
    let pdf = fake_pdf(4 * 1024 * 1024 + 10_000);
    let record = f.import_pdf("FAKE.pdf", pdf.clone());
    f.portal().drop_chunk = Some(1);
    let reply = f.send(record);
    assert_eq!(reply.problem, Some(SendProblem::Unreachable));
    assert_eq!(reply.status, Some(SendStatus::Sending));
    let id = reply.message_id.unwrap();
    let outer = f.portal().outer.clone();
    let chunk0 = f.portal().chunks[&0].clone();
    f.portal().calls.clear();

    let resumed = portal_send::resume(&f.store, f.session(), &f.gateway(), id, NOW_MS).unwrap();
    assert_eq!(resumed.status, Some(SendStatus::Received));
    let calls = f.portal().calls.clone();
    let puts: Vec<_> = calls.iter().filter(|(m, _)| m == "PUT").collect();
    // Only the missing chunk is sent again; the create is the same bytes (200, not a conflict).
    assert_eq!(puts.len(), 1, "{calls:?}");
    assert!(puts[0].1.ends_with("/chunks/1"));
    assert_eq!(f.portal().outer, outer);
    assert_eq!(f.portal().chunks[&0], chunk0);
    assert_eq!(open_as_clinic(&f).1, pdf);
    assert_eq!(f.only_message().attempts, 2);
}

#[test]
fn a_lock_ends_a_send_and_the_next_look_says_interrupted_and_cancels_it_at_the_portal() {
    let f = Fixture::new();
    let record = f.import_pdf("FAKE.pdf", fake_pdf(4 * 1024 * 1024 + 10));
    f.portal().drop_chunk = Some(1);
    let id = f.send(record).message_id.unwrap();
    assert_eq!(f.store.with_send_slot(|slot| slot.live_message()), Some(id));

    f.store.lock();
    assert_eq!(f.store.with_send_slot(|slot| slot.live_message()), None);
    f.store.unlock(PASSWORD).unwrap();
    // Nothing to resume: the sealed bytes went with the lock, and the content key never stayed.
    let resumed = portal_send::resume(&f.store, f.session(), &f.gateway(), id, NOW_MS).unwrap();
    assert_eq!(resumed.problem, Some(SendProblem::Interrupted));

    let list = f.refresh();
    assert_eq!(list.messages[0].status, SendStatus::Cancelled);
    let kept = f.only_message();
    assert_eq!(kept.reason.as_deref(), Some("interrupted"));
    assert!(!kept.portal_cancel_pending);
    assert_eq!(f.portal().state, "cancelled");
    assert!(f.portal().chunks.is_empty());
    // A second look asks nothing more of the portal about it.
    f.portal().calls.clear();
    f.refresh();
    assert!(f
        .portal()
        .calls
        .iter()
        .all(|(_, p)| !p.contains(&id.to_string())));
}

#[test]
fn the_one_closed_window_answer_ends_the_message_as_cancelled() {
    let f = Fixture::new();
    let record = f.import_pdf("FAKE.pdf", fake_pdf(2_000));
    f.portal().complete_answer = Some((404, serde_json::json!({"code": "not_found"})));
    let reply = f.send(record);
    assert_eq!(reply.status, Some(SendStatus::Cancelled));
    assert_eq!(reply.problem, Some(SendProblem::WindowClosed));
    assert_eq!(f.only_message().reason.as_deref(), Some("window_closed"));
    assert_eq!(f.store.with_send_slot(|slot| slot.live_message()), None);
}

/// The next look cancels a message the portal refused mid-upload, so the clinic's request is not
/// left reserved and its stored parts go; after that it asks nothing more about it.
fn the_next_look_cancels_it_at_the_portal(f: &Fixture) {
    let kept = f.only_message();
    assert_eq!(kept.status, SendStatus::Cancelled);
    assert_eq!(kept.reason.as_deref(), Some("portal_refused"));
    assert!(kept.portal_cancel_pending);
    let cancel = format!("/api/mycarlos/sends/{}/cancel", kept.message_id);
    f.portal().calls.clear();
    f.refresh();
    assert!(f
        .portal()
        .calls
        .contains(&("POST".to_owned(), cancel.clone())));
    assert_eq!(f.portal().state, "cancelled");
    assert!(f.portal().chunks.is_empty());
    assert!(!f.only_message().portal_cancel_pending);
    assert_eq!(f.only_message().status, SendStatus::Cancelled);
    f.portal().calls.clear();
    f.refresh();
    assert!(!f.portal().calls.iter().any(|(_, path)| *path == cancel));
}

#[test]
fn a_part_the_portal_refuses_ends_the_message_and_the_next_look_cancels_it() {
    let f = Fixture::new();
    let record = f.import_pdf("FAKE.pdf", fake_pdf(4 * 1024 * 1024 + 300_000));
    f.portal().chunk_answer = Some((1, 409, serde_json::json!({"code": "chunk_conflict"})));
    let reply = f.send(record);
    assert_eq!(reply.status, Some(SendStatus::Cancelled));
    // Said as the portal's refusal, not as a request that closed.
    assert_eq!(reply.problem, Some(SendProblem::Refused));
    assert_eq!(f.store.with_send_slot(|slot| slot.live_message()), None);
    assert_eq!(f.portal().chunks.len(), 1);
    the_next_look_cancels_it_at_the_portal(&f);
}

#[test]
fn a_complete_the_portal_refuses_ends_the_message_and_the_next_look_cancels_it() {
    let f = Fixture::new();
    let record = f.import_pdf("FAKE.pdf", fake_pdf(2_000));
    f.portal().complete_answer = Some((422, serde_json::json!({"code": "chain_mismatch"})));
    let reply = f.send(record);
    assert_eq!(reply.status, Some(SendStatus::Cancelled));
    assert_eq!(reply.problem, Some(SendProblem::Refused));
    the_next_look_cancels_it_at_the_portal(&f);
}

#[test]
fn a_message_whose_time_ran_out_at_the_portal_ends_as_expired_with_no_cancel_owed() {
    let f = Fixture::new();
    let record = f.import_pdf("FAKE.pdf", fake_pdf(4 * 1024 * 1024 + 300_000));
    f.portal().chunk_answer = Some((1, 422, serde_json::json!({"code": "expired"})));
    let reply = f.send(record);
    assert_eq!(reply.status, Some(SendStatus::Expired));
    assert_eq!(reply.problem, Some(SendProblem::RequestClosed));
    let kept = f.only_message();
    assert_eq!(kept.status, SendStatus::Expired);
    assert!(!kept.portal_cancel_pending);
    f.portal().calls.clear();
    f.refresh();
    assert!(!f
        .portal()
        .calls
        .iter()
        .any(|(_, path)| path.ends_with("/cancel")));
}

#[test]
fn a_create_refused_for_a_stale_link_ends_the_message_rather_than_waiting_to_resume() {
    let f = Fixture::new();
    let record = f.import_pdf("FAKE.pdf", fake_pdf(2_000));
    f.portal().create_answer = Some((403, serde_json::json!({"code": "recipient_mismatch"})));
    let reply = f.send(record);
    assert_eq!(reply.status, Some(SendStatus::Cancelled));
    assert_eq!(reply.problem, Some(SendProblem::Refused));
    // Nothing parked: the slot is free for another send.
    assert_eq!(f.store.with_send_slot(|slot| slot.live_message()), None);
    // The owed cancel gets the same answer, as every route does for a stale link: it is settled
    // once, not asked again on every look.
    assert!(f.only_message().portal_cancel_pending);
    f.portal().cancel_answer = Some((403, serde_json::json!({"code": "recipient_mismatch"})));
    f.refresh();
    assert!(!f.only_message().portal_cancel_pending);
    f.portal().calls.clear();
    f.refresh();
    assert!(!f
        .portal()
        .calls
        .iter()
        .any(|(_, path)| path.ends_with("/cancel")));
    // A removed device is still told apart, and may be tried again.
    let g = Fixture::new();
    let record = g.import_pdf("FAKE.pdf", fake_pdf(2_000));
    g.portal().create_answer = Some((403, serde_json::json!({"code": "device_removed"})));
    let reply = g.send(record);
    assert_eq!(reply.problem, Some(SendProblem::DeviceRemoved));
    assert_eq!(reply.status, Some(SendStatus::Sending));
}

#[test]
fn only_an_acknowledgement_the_clinic_signed_moves_a_message() {
    let f = Fixture::new();
    let record = f.import_pdf("FAKE.pdf", fake_pdf(2_000));
    f.send(record);
    let kept = f.only_message();
    assert_eq!(kept.status, SendStatus::Received);

    // The portal's own "filed", signed by a key the link never pinned: shown as unverified.
    let other = Clinic {
        signing: SigningKey::from_slice(&seed("FAKE portal's own key")).unwrap(),
        ..Clinic::new()
    };
    f.portal().ack = Some(other.ack(&f.link, &kept, "filed"));
    f.refresh();
    let after = f.only_message();
    assert_eq!(after.status, SendStatus::Received);
    assert!(after.unverified_ack_at_ms.is_some());

    // The clinic's own "filed", while still received: collected, then filed.
    f.portal().ack = Some(f.clinic.ack(&f.link, &kept, "filed"));
    f.refresh();
    let filed = f.only_message();
    assert_eq!(filed.status, SendStatus::Filed);
    assert_eq!(filed.acks.len(), 1);
    let changes: Vec<_> = f
        .store
        .history_entries()
        .unwrap()
        .into_iter()
        .filter(|e| {
            e.event == HistoryEvent::SendStateChanged && e.message_id == Some(kept.message_id)
        })
        .filter_map(|e| e.how)
        .collect();
    assert!(
        changes.ends_with(&["collected".to_owned(), "filed".to_owned()]),
        "{changes:?}"
    );
    // The same acknowledgement again changes nothing.
    f.refresh();
    assert_eq!(f.only_message(), filed);
}

#[test]
fn a_filed_acknowledgement_from_a_key_the_clinic_has_since_revoked_is_not_used() {
    // The owner's rule (16 Dec): every acknowledgement signed with a key the clinic has revoked is
    // refused, whenever it says it was signed. The patient sees it as not confirmed, and the clinic
    // acknowledges again with its current key.
    let f = Fixture::new();
    let record = f.import_pdf("FAKE.pdf", fake_pdf(2_000));
    f.send(record);
    let kept = f.only_message();
    assert_eq!(kept.status, SendStatus::Received);
    // Signed while the key was the clinic's active one.
    let signed_before = f.clinic.ack(&f.link, &kept, "filed");

    // The clinic revokes that key and pins a new one.
    let signing = SigningKey::from_slice(&seed("FAKE clinic's new send key")).unwrap();
    let der = signing.verifying_key().to_public_key_der().unwrap();
    let current = Clinic {
        kid: URL_SAFE_NO_PAD.encode(Sha256::digest(der.as_bytes())),
        signing,
        ..Clinic::new()
    };
    let (revoked, pinned) = (f.clinic.kid.clone(), current.pinned());
    f.store
        .mutate_recorded(|manifest, _| {
            let clinic = manifest.portal_links[0].clinic.as_mut().unwrap();
            for key in &mut clinic.clinic_keys {
                if key.kid == revoked {
                    key.status = KeyStatus::Revoked;
                }
            }
            clinic.clinic_keys.push(pinned.clone());
            Ok(())
        })
        .unwrap();

    // The acknowledgement the revoked key signed: not used, the message stays received, and the
    // patient is told an answer arrived that could not be checked.
    f.portal().ack = Some(signed_before);
    f.refresh();
    let after = f.only_message();
    assert_eq!(after.status, SendStatus::Received);
    assert!(after.acks.is_empty());
    assert!(after.unverified_ack_at_ms.is_some());

    // The clinic acknowledges again with its current key: filed, and nothing left saying an
    // answer could not be checked.
    f.portal().ack = Some(current.ack(&f.link, &kept, "filed"));
    let list = f.refresh();
    let filed = f.only_message();
    assert_eq!(filed.status, SendStatus::Filed);
    assert_eq!(filed.acks.len(), 1);
    assert_eq!(filed.unverified_ack_at_ms, None);
    assert!(!list.messages[0].unverified_ack);
}

#[test]
fn after_a_signed_collection_the_portals_word_is_only_noted() {
    let f = Fixture::new();
    let record = f.import_pdf("FAKE.pdf", fake_pdf(2_000));
    f.send(record);
    let kept = f.only_message();
    f.portal().ack = Some(f.clinic.ack(&f.link, &kept, "collected"));
    f.refresh();
    assert_eq!(f.only_message().status, SendStatus::Collected);
    // The portal later claims it expired, with no acknowledgement.
    f.portal().ack = None;
    f.portal().state = "expired".into();
    f.refresh();
    let noted = f.only_message();
    assert_eq!(noted.status, SendStatus::Collected);
    assert_eq!(noted.portal_says, Some(SendStatus::Expired));
}

#[test]
fn before_a_signed_collection_the_portals_refusal_or_expiry_ends_the_message() {
    for (claim, status) in [
        ("refused", SendStatus::Refused),
        ("expired", SendStatus::Expired),
    ] {
        let f = Fixture::new();
        let record = f.import_pdf("FAKE.pdf", fake_pdf(2_000));
        f.send(record);
        assert_eq!(f.only_message().status, SendStatus::Received);
        // A state the app has no rule for changes nothing while the message's time runs.
        f.portal().state = "uploaded".into();
        f.refresh();
        assert_eq!(f.only_message().status, SendStatus::Received, "{claim}");
        // No acknowledgement: before a signed collection the portal's own word ends it.
        f.portal().state = claim.into();
        f.refresh();
        let ended = f.only_message();
        assert_eq!(ended.status, status, "{claim}");
        assert_eq!(ended.portal_says, None, "{claim}");
    }
}

#[test]
fn a_message_the_portal_cannot_answer_for_is_expired_by_the_app_only_once_its_time_is_up() {
    let f = Fixture::new();
    let record = f.import_pdf("FAKE.pdf", fake_pdf(2_000));
    f.send(record);
    let kept = f.only_message();
    assert_eq!(kept.status, SendStatus::Received);
    // The portal no longer knows the message (404): it stays received while its time runs.
    f.portal().state = "cancelled".into();
    let at = |now: u64| {
        portal_send::refresh(&f.store, f.session(), &f.gateway(), now, NOW_MS).unwrap();
        f.only_message().status
    };
    assert_eq!(at(NOW), SendStatus::Received);
    assert_eq!(at(kept.expires_at - 1), SendStatus::Received);
    // Once it is up, the app's own expiry ends it, as it would with the portal unreachable.
    assert_eq!(at(kept.expires_at), SendStatus::Expired);
}

#[test]
fn a_collected_message_is_never_expired_by_the_app() {
    let f = Fixture::new();
    let record = f.import_pdf("FAKE.pdf", fake_pdf(2_000));
    f.send(record);
    let kept = f.only_message();
    f.portal().ack = Some(f.clinic.ack(&f.link, &kept, "collected"));
    f.refresh();
    assert_eq!(f.only_message().status, SendStatus::Collected);
    // Past its time, with a state the app has no rule for: the clinic has it, so it stays.
    f.portal().ack = None;
    f.portal().state = "uploaded".into();
    portal_send::refresh(
        &f.store,
        f.session(),
        &f.gateway(),
        kept.expires_at + 1,
        NOW_MS,
    )
    .unwrap();
    let after = f.only_message();
    assert_eq!(after.status, SendStatus::Collected);
    assert_eq!(after.portal_says, None);
}

#[test]
fn a_file_name_is_cleaned_for_the_envelope() {
    let name = portal_send::envelope_name;
    assert_eq!(name("FAKE results.pdf"), "FAKE results.pdf");
    assert_eq!(name("../../etc/passwd"), "..-..-etc-passwd");
    assert_eq!(name("  FAKE\u{200b}\u{0007}.pdf  "), "FAKE.pdf");
    assert_eq!(name(""), "document.pdf");
    assert_eq!(name(".."), "document.pdf");
    assert_eq!(name("\u{202e}"), "document.pdf");
    // Composed to NFC.
    assert_eq!(name("Cafe\u{301}.pdf"), "Caf\u{e9}.pdf");
    assert_eq!(name(&"a".repeat(300)).chars().count(), 120);
    // A path separator and a bidi control are not carried into the clinic's file name.
    assert_eq!(
        name("FAKE/BP log:\u{202e}march.pdf"),
        "FAKE-BP log-march.pdf"
    );
    assert_eq!(name("..\\FAKE.pdf"), "..-FAKE.pdf");
    assert_eq!(name("  FAKE.pdf \n"), "FAKE.pdf");
    // Nothing usable left.
    assert_eq!(name(" \u{202e} "), "document.pdf");
    assert_eq!(name(".."), "document.pdf");
}
