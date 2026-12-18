//! The shared vectors of `mycarlos-send/1`, run through this implementation (#282). The fixture is
//! carlos-portal's `tests/fixtures/send-contract-v1.json`, byte for byte: its SHA-256 is pinned
//! here, so a copy that drifts from the other two repositories fails before any case runs.
//!
//! Every list the device side reads or writes is run whole: the canonical and compact cases, the
//! chain, nonce, AAD and signing-input bytes, the end-to-end message, the worst-case envelope, and
//! the outer record, envelope, pair, acknowledgement, recall, inbox key statement, upload request,
//! text and time cases. The portal's admission, decline and withdraw lists are the portal's.

use super::json::{b64u, canonical, check_compact_payload, check_payload_bytes, parse, Value};
use super::*;

const FIXTURE: &[u8] = include_bytes!("../../tests/fixtures/send-contract-v1.json");
/// carlos-portal main 13bd558 (the contract merged in carlos-portal#103, approved 14 Dec 2026).
const FIXTURE_SHA256: &str = "931fea4110574fad981cb4a6b06c53af16f98341055c2e51c3f36b1d3c2ddb16";

fn fixture() -> Value {
    parse(std::str::from_utf8(FIXTURE).unwrap()).expect("the fixture is JSON")
}

fn at<'a>(value: &'a Value, path: &str) -> &'a Value {
    path.split('/').fold(value, |v, key| {
        v.get(key)
            .unwrap_or_else(|| panic!("the fixture has no {path}"))
    })
}

fn text<'a>(value: &'a Value, path: &str) -> &'a str {
    at(value, path).as_str().unwrap()
}

fn number(value: &Value, path: &str) -> u64 {
    at(value, path).as_int().unwrap()
}

fn list<'a>(value: &'a Value, path: &str) -> &'a [Value] {
    match at(value, path) {
        Value::Arr(items) => items,
        _ => panic!("{path} is not a list"),
    }
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

fn unhex(text: &str) -> Vec<u8> {
    (0..text.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&text[i..i + 2], 16).unwrap())
        .collect()
}

/// An `encoded` entry: the bytes, checked against their own size and hash.
fn encoded(value: &Value, path: &str) -> Vec<u8> {
    let bytes = unhex(text(value, &format!("{path}/hex")));
    assert_eq!(
        bytes.len() as u64,
        number(value, &format!("{path}/size")),
        "{path}"
    );
    assert_eq!(
        hex(&sha256(&bytes)),
        text(value, &format!("{path}/sha256")),
        "{path}"
    );
    bytes
}

fn verdict(result: Result<(), String>) -> String {
    result.err().unwrap_or_else(|| "accept".into())
}

/// Runs one case list: the case's expected answer against `check`, every case named on failure.
fn run(fixture: &Value, list_name: &str, check: impl Fn(&Value) -> Result<(), String>) -> usize {
    let cases = list(fixture, list_name);
    assert!(!cases.is_empty(), "{list_name} is empty");
    let wrong: Vec<String> = cases
        .iter()
        .filter_map(|case| {
            let expect = text(case, "expect");
            let got = verdict(check(case));
            (got != expect).then(|| format!("{}: expected {expect}, got {got}", text(case, "name")))
        })
        .collect();
    assert!(wrong.is_empty(), "{list_name}:\n{}", wrong.join("\n"));
    cases.len()
}

#[test]
fn the_fixture_is_the_shared_one_byte_for_byte() {
    assert_eq!(hex(&sha256(FIXTURE)), FIXTURE_SHA256);
    let f = fixture();
    assert_eq!(text(&f, "contract"), "mycarlos-send/1");
}

#[test]
fn the_limits_phases_domains_and_reason_lists_are_the_contract_s() {
    let f = fixture();
    for (name, value) in [
        ("envelope_sealed_max", ENVELOPE_SEALED_MAX),
        ("body_max_bytes", BODY_MAX_BYTES as u64),
        ("attachments_max", ATTACHMENTS_MAX as u64),
        ("name_max_chars", NAME_MAX_CHARS as u64),
        ("chunk_plain_max", CHUNK_PLAIN_MAX),
        ("aead_tag", AEAD_TAG),
        ("lifetime_max_seconds", LIFETIME_MAX_SECONDS),
        ("created_skew_seconds", CREATED_SKEW_SECONDS),
        ("manifest_max_bytes", MANIFEST_MAX_BYTES as u64),
        ("ack_max_bytes", ACK_MAX_BYTES as u64),
        ("recall_max_bytes", RECALL_MAX_BYTES as u64),
        (
            "inbox_key_statement_max_bytes",
            INBOX_KEY_STATEMENT_MAX_BYTES as u64,
        ),
        ("inbox_key_validity_max_days", INBOX_KEY_VALIDITY_MAX_DAYS),
        ("outer_max_bytes", OUTER_MAX_BYTES as u64),
        ("chunks_per_attachment_max", CHUNKS_PER_ATTACHMENT_MAX),
        ("sealed_key_bytes", SEALED_KEY_BYTES as u64),
        ("ref_chars", 22),
        ("id_chars_max", 128),
        ("request_max_bytes", REQUEST_MAX_BYTES as u64),
        ("request_lifetime_max_seconds", REQUEST_LIFETIME_MAX_SECONDS),
        ("request_words_max_bytes", REQUEST_WORDS_MAX_BYTES as u64),
        (
            "request_provider_max_chars",
            REQUEST_PROVIDER_MAX_CHARS as u64,
        ),
        ("json_depth_max", json::DEPTH_MAX as u64),
    ] {
        assert_eq!(number(&f, &format!("limits/{name}")), value, "{name}");
    }
    for (name, phase) in [("phase1", PHASE1), ("phase2_video", PHASE2_VIDEO)] {
        assert_eq!(
            number(&f, &format!("phases/{name}/attachment_max_bytes")),
            phase.attachment_max_bytes
        );
        assert_eq!(
            number(&f, &format!("phases/{name}/message_max_bytes")),
            phase.message_max_bytes
        );
        let types: Vec<&str> = list(&f, &format!("phases/{name}/media_types"))
            .iter()
            .map(|t| t.as_str().unwrap())
            .collect();
        assert_eq!(types, phase.media_types, "{name}");
    }
    for (name, domain) in [
        ("envelope", Domain::Envelope),
        ("ack", Domain::Ack),
        ("recall", Domain::Recall),
        ("inbox_key", Domain::InboxKey),
        ("request", Domain::Request),
    ] {
        assert_eq!(
            encoded(&f, &format!("signing_domains/{name}")),
            domain.prefix(),
            "{name}"
        );
    }
    let names = |path: &str| -> Vec<String> {
        list(&f, path)
            .iter()
            .map(|v| v.as_str().unwrap().to_owned())
            .collect()
    };
    assert_eq!(names("refusal_reasons"), REFUSAL_REASONS);
    assert_eq!(names("recall_refusal_reasons"), RECALL_REFUSAL_REASONS);
    assert_eq!(names("ack_states"), ACK_STATES);
    for state in [
        "queued",
        "sending",
        "received",
        "collected",
        "filed",
        "refused",
        "expired",
        "recalled",
        "cancelled",
    ] {
        assert_eq!(
            names(&format!("transitions/{state}")),
            transitions(state),
            "{state}"
        );
    }
    assert_eq!(number(&f, "envelope/min_sealed_size"), MIN_SEALED_ENVELOPE);
}

#[test]
fn the_compact_payload_cases_give_the_reference_s_answers() {
    let f = fixture();
    let n = run(&f, "compact_cases", |case| {
        check_compact_payload(text(case, "payload_b64url"))
            .map(|_| ())
            .map_err(|problem| problem.as_str().to_owned())
    });
    assert_eq!(n, 23);
}

fn fill(byte: u8, size: u64) -> Vec<u8> {
    vec![byte; size as usize]
}

#[test]
fn the_chain_nonces_and_aads_are_the_fixture_s_bytes() {
    let f = fixture();
    let message = text(&f, "identifiers/message_id");
    let other_message = text(&f, "identifiers/other_message_id");
    let a = text(&f, "identifiers/attachment_a");
    let b = text(&f, "identifiers/attachment_b");
    let tagged = CHUNK_PLAIN_MAX + AEAD_TAG;
    let sealed_a = [
        fill(0x10, tagged),
        fill(0x11, tagged),
        fill(0x12, 17 + AEAD_TAG),
    ];
    let sealed_b = [fill(0x40, 1000 + AEAD_TAG)];
    let sizes =
        |chunks: &[Vec<u8>]| -> Vec<u64> { chunks.iter().map(|c| c.len() as u64).collect() };
    let hashes =
        |chunks: &[Vec<u8>]| -> Vec<[u8; 32]> { chunks.iter().map(|c| sha256(c)).collect() };
    let listed = |path: &str| -> Vec<Value> { list(&f, path).to_vec() };
    assert_eq!(
        listed("chain/attachment_a_chunk_sealed_sizes"),
        sizes(&sealed_a)
            .into_iter()
            .map(Value::from)
            .collect::<Vec<_>>()
    );
    assert_eq!(
        listed("chain/attachment_a_chunk_sha256"),
        hashes(&sealed_a)
            .iter()
            .map(|h| Value::Str(hex(h)))
            .collect::<Vec<_>>()
    );
    assert_eq!(
        listed("chain/attachment_b_chunk_sha256"),
        hashes(&sealed_b)
            .iter()
            .map(|h| Value::Str(hex(h)))
            .collect::<Vec<_>>()
    );
    let head_a = head_from_hashes(message, a, &hashes(&sealed_a));
    let head_b = head_from_hashes(message, b, &hashes(&sealed_b));
    let envelope = fill(0xe0, number(&f, "chain/envelope_ciphertext/size"));
    let head = message_head(message, &sha256(&envelope), &[head_a, head_b]);
    assert_eq!(hex(&head_a), text(&f, "chain/base/attachment_a_head"));
    assert_eq!(hex(&head_b), text(&f, "chain/base/attachment_b_head"));
    assert_eq!(hex(&head), text(&f, "chain/base/message_head"));

    let mut changed = sealed_a[1].clone();
    *changed.last_mut().unwrap() = 0;
    let mut other_envelope = envelope.clone();
    *other_envelope.last_mut().unwrap() = 0;
    let of = |chunks: &[&Vec<u8>]| -> Vec<[u8; 32]> { chunks.iter().map(|c| sha256(c)).collect() };
    let built: Vec<(&str, [u8; 32])> = vec![
        ("the base chain", head_a),
        (
            "chunks 1 and 2 swapped",
            head_from_hashes(message, a, &of(&[&sealed_a[0], &sealed_a[2], &sealed_a[1]])),
        ),
        (
            "last chunk dropped (count 2)",
            head_from_hashes(message, a, &of(&[&sealed_a[0], &sealed_a[1]])),
        ),
        (
            "first chunk repeated",
            head_from_hashes(
                message,
                a,
                &of(&[&sealed_a[0], &sealed_a[0], &sealed_a[1], &sealed_a[2]]),
            ),
        ),
        (
            "one byte of a chunk changed",
            head_from_hashes(message, a, &of(&[&sealed_a[0], &changed, &sealed_a[2]])),
        ),
        (
            "the same chunks under another message_id",
            head_from_hashes(other_message, a, &hashes(&sealed_a)),
        ),
        (
            "the same chunks as another attachment",
            head_from_hashes(message, b, &hashes(&sealed_a)),
        ),
        (
            "message head with the attachments in the other order",
            message_head(message, &sha256(&envelope), &[head_b, head_a]),
        ),
        (
            "message head with another sealed envelope",
            message_head(message, &sha256(&other_envelope), &[head_a, head_b]),
        ),
    ];
    let cases = list(&f, "chain/cases");
    assert_eq!(cases.len(), built.len());
    for (case, (name, value)) in cases.iter().zip(built) {
        assert_eq!(text(case, "name"), name);
        assert_eq!(text(case, "head"), hex(&value), "{name}");
        let base = if text(case, "expect") == "differs from message_head" {
            head
        } else {
            head_a
        };
        assert_eq!(
            value == base,
            text(case, "expect") == "equals base",
            "{name}"
        );
    }

    let recipient = text(&f, "identifiers/recipient_id");
    let clinic = text(&f, "identifiers/clinic_id");
    let device = text(&f, "end_to_end/outer/device_key_id");
    assert_eq!(
        encoded(&f, "aead/envelope_nonce"),
        nonce(ENVELOPE_ATTACHMENT_INDEX, 0)
    );
    assert_eq!(encoded(&f, "aead/chunk_nonce_a0_n0"), nonce(0, 0));
    assert_eq!(encoded(&f, "aead/chunk_nonce_a1_n2"), nonce(1, 2));
    assert_eq!(
        encoded(&f, "aead/envelope_aad"),
        envelope_aad(message, recipient, device, clinic)
    );
    assert_eq!(
        encoded(&f, "aead/chunk_aad_a0_n1"),
        chunk_aad(message, a, 1, 3)
    );
    assert_eq!(
        encoded(&f, "aead/key_aad"),
        key_aad(message, recipient, device, clinic, &sha256(&envelope))
    );
    assert_eq!(
        encoded(&f, "request/seal/aad"),
        request_aad(text(&f, "identifiers/request_ref"), recipient, device)
    );
    assert_eq!(text(&f, "request/seal/info").as_bytes(), REQUEST_SEAL_INFO);
}

#[test]
fn the_end_to_end_message_agrees_with_itself_and_passes_every_check() {
    let f = fixture();
    let envelope = at(&f, "end_to_end/envelope");
    let outer = at(&f, "end_to_end/outer");
    assert_eq!(canonical(envelope), encoded(&f, "envelope/canonical"));
    assert_eq!(canonical(outer), encoded(&f, "outer/canonical"));
    assert_eq!(
        signing_input(Domain::Envelope, &canonical(envelope)),
        encoded(&f, "envelope/signing_input")
    );
    let compact = format!(
        "{}.{}",
        b64u(&canonical(envelope)),
        b64u(&unhex(text(&f, "envelope/fake_signature_hex")))
    );
    assert_eq!(compact, text(&f, "envelope/sealed_plaintext/ascii"));
    assert_eq!(
        number(&f, "envelope/sealed_plaintext/size") + AEAD_TAG,
        number(outer, "envelope_size")
    );
    assert_eq!(
        check_payload_bytes(&canonical(envelope)).as_ref(),
        Ok(envelope)
    );
    check_envelope(envelope, &PHASE1, false).unwrap();
    check_outer(outer, &PHASE1, None, false).unwrap();
    check_pair(outer, envelope).unwrap();
    assert_eq!(text(&f, "end_to_end/pair_check"), "accept");
    let inbox_kid = inbox_key_kid(&(0..32).collect::<Vec<u8>>());
    assert_eq!(text(outer, "sealed_key_kid"), inbox_kid);
    assert_eq!(text(&f, "inbox_key/kid"), inbox_kid);
}

#[test]
fn the_worst_case_envelope_fits_its_budget_and_passes() {
    let f = fixture();
    let manifest = "a".repeat(8191) + "." + &"b".repeat(8192);
    let items = (0..10_u128)
        .map(|i| {
            let id = uuid::Builder::from_u128(0x1000 + i)
                .with_version(uuid::Version::Random)
                .with_variant(uuid::Variant::RFC4122)
                .into_uuid()
                .to_string();
            Value::object([
                ("attachment_id", Value::Str(id)),
                ("chain_head", Value::Str("e".repeat(64))),
                ("chunk_count", 2.into()),
                ("chunk_size", CHUNK_PLAIN_MAX.into()),
                ("media_type", "application/pdf".into()),
                ("name", Value::Str("\u{1f600}".repeat(120))),
                (
                    "provenance",
                    Value::object([
                        ("delivery_id", "9f4dad4e-5071-4c2e-be85-4b5c6d7e8f90".into()),
                        ("kind", "clinic-signed-copy".into()),
                        ("manifest", Value::Str(manifest.clone())),
                    ]),
                ),
                ("sha256", Value::Str("f".repeat(64))),
                ("size", (6 * 1024 * 1024).into()),
            ])
        })
        .collect();
    let mut envelope = at(&f, "end_to_end/envelope").clone();
    envelope.set("attachments".into(), Value::Arr(items));
    envelope.set("body".into(), Value::Str("\n".repeat(8192)));
    let compact = format!("{}.{}", b64u(&canonical(&envelope)), b64u(&[0x5a; 64]));
    let sealed = compact.len() as u64 + AEAD_TAG;
    assert_eq!(
        canonical(&envelope).len() as u64,
        number(&f, "worst_case_envelope/canonical_size")
    );
    assert_eq!(sealed, number(&f, "worst_case_envelope/sealed_size"));
    assert!(sealed <= ENVELOPE_SEALED_MAX);
    assert_eq!(
        hex(&sha256(compact.as_bytes())),
        text(&f, "worst_case_envelope/sha256")
    );
    check_envelope(&envelope, &PHASE1, false).unwrap();
}

fn phase(case: &Value) -> Phase {
    match case.get("phase").and_then(Value::as_str) {
        Some("phase2_video") => PHASE2_VIDEO,
        _ => PHASE1,
    }
}

fn flag(case: &Value, name: &str) -> bool {
    matches!(case.get(name), Some(Value::Bool(true)))
}

#[test]
fn the_outer_envelope_ack_and_recall_cases_give_the_reference_s_answers() {
    let f = fixture();
    let n = run(&f, "outer_cases", |case| {
        let now = case.get("now").filter(|now| !now.is_null());
        check_outer(at(case, "object"), &phase(case), now, flag(case, "anytime"))
    });
    assert_eq!(n, 43);
    let n = run(&f, "envelope_cases", |case| {
        check_envelope(at(case, "object"), &phase(case), flag(case, "anytime"))
    });
    assert_eq!(n, 45);
    assert_eq!(
        run(&f, "ack_cases", |case| check_ack(at(case, "object"))),
        26
    );
    assert_eq!(
        run(&f, "recall_cases", |case| check_recall(at(case, "object"))),
        6
    );
    let outer = at(&f, "end_to_end/outer").clone();
    assert_eq!(
        run(&f, "recall_binding_cases", |case| check_recall_binding(
            at(case, "recall"),
            &outer
        )),
        6
    );
}

#[test]
fn the_signed_objects_canonical_bytes_check_and_frame_as_the_fixture_says() {
    let f = fixture();
    for (path, check) in [
        (
            "acks/collected/canonical",
            check_ack as fn(&Value) -> Result<(), String>,
        ),
        ("acks/filed", check_ack),
        ("acks/refused", check_ack),
        ("acks/recalled", check_ack),
        ("acks/recall_refused", check_ack),
        ("recall/canonical", check_recall),
    ] {
        let value = check_payload_bytes(&encoded(&f, path)).unwrap();
        check(&value).unwrap_or_else(|reason| panic!("{path}: {reason}"));
    }
    let ack = encoded(&f, "acks/collected/canonical");
    assert_eq!(
        signing_input(Domain::Ack, &ack),
        encoded(&f, "acks/collected/signing_input")
    );
    let recall = encoded(&f, "recall/canonical");
    assert_eq!(
        signing_input(Domain::Recall, &recall),
        encoded(&f, "recall/signing_input")
    );
    let statement = encoded(&f, "inbox_key/canonical");
    assert_eq!(
        signing_input(Domain::InboxKey, &statement),
        encoded(&f, "inbox_key/signing_input")
    );
    let value = check_payload_bytes(&statement).unwrap();
    check_inbox_key(
        &value,
        number(&value, "not_before"),
        text(&f, "identifiers/clinic_id"),
        None,
    )
    .unwrap();
    let request = encoded(&f, "request/canonical");
    assert_eq!(
        signing_input(Domain::Request, &request),
        encoded(&f, "request/signing_input")
    );
    let value = check_payload_bytes(&request).unwrap();
    assert_eq!(&value, at(&f, "request/object"));
    check_request(
        &value,
        None,
        text(&f, "identifiers/clinic_id"),
        text(&f, "identifiers/recipient_id"),
        &PHASE1,
    )
    .unwrap();
}

fn mark(case: &Value) -> Option<InboxKeyMark> {
    let known = case.get("known").filter(|k| !k.is_null())?;
    Some(InboxKeyMark {
        serial: number(known, "serial"),
        kid: text(known, "kid").to_owned(),
        revoked_kids: list(known, "revoked_kids")
            .iter()
            .map(|k| k.as_str().unwrap().to_owned())
            .collect(),
    })
}

#[test]
fn the_inbox_key_request_text_and_time_cases_give_the_reference_s_answers() {
    let f = fixture();
    let clinic = text(&f, "identifiers/clinic_id").to_owned();
    let recipient = text(&f, "identifiers/recipient_id").to_owned();
    let n = run(&f, "inbox_key_cases", |case| {
        check_inbox_key(
            at(case, "object"),
            number(case, "now"),
            &clinic,
            mark(case).as_ref(),
        )
    });
    assert_eq!(n, 21);
    let n = run(&f, "request_cases", |case| {
        let now = case.get("now").and_then(Value::as_int);
        check_request(at(case, "object"), now, &clinic, &recipient, &PHASE1)
    });
    assert_eq!(n, 27);
    let n = run(&f, "text_cases", |case| {
        check_text_value(at(case, "text"), flag(case, "as_name"))
    });
    assert_eq!(n, 8);
    let n = run(&f, "time_cases", |case| {
        check_times(
            at(case, "created_at"),
            at(case, "expires_at"),
            at(case, "now"),
        )
    });
    assert_eq!(n, 5);
}

#[test]
fn the_pair_cases_give_the_reference_s_answers() {
    let f = fixture();
    let outer = at(&f, "end_to_end/outer");
    let envelope = at(&f, "end_to_end/envelope");
    let other_message = text(&f, "identifiers/other_message_id");
    let other_ref = text(&f, "identifiers/other_request_ref");
    let attachment = |value: &mut Value, index: usize, key: &str, new: Value| {
        if let Some(Value::Arr(items)) = value_mut(value, "attachments") {
            items[index].set(key.into(), new);
        }
    };
    let n = run(&f, "pair_cases", |case| {
        let (mut o, mut e) = (outer.clone(), envelope.clone());
        match text(case, "name") {
            "as built" => {}
            "another message id" => e.set("message_id".into(), other_message.into()),
            "a request_ref in the signed envelope that the portal's outer record does not carry" => {
                e.set("request_ref".into(), other_ref.into())
            }
            "an attachment head the portal held that the signed envelope does not name" => {
                attachment(&mut o, 0, "chain_head", Value::Str("f".repeat(64)))
            }
            "an attachment count that differs" => {
                if let Some(Value::Arr(items)) = value_mut(&mut e, "attachments") {
                    items.pop();
                }
            }
            "a size that is not the sealed size of the plaintext" => {
                attachment(&mut o, 1, "size", 999.into())
            }
            other => panic!("a pair case this test does not know: {other}"),
        }
        check_pair(&o, &e)
    });
    assert_eq!(n, 6);
}

fn value_mut<'a>(value: &'a mut Value, key: &str) -> Option<&'a mut Value> {
    match value {
        Value::Obj(fields) => fields.iter_mut().find(|(k, _)| k == key).map(|(_, v)| v),
        _ => None,
    }
}
