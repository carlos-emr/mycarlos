//! The signed-PDF check's refusals that `signed_pdf`'s own tests do not reach.
//!
//! A document CARLOS signed is only "Verified" if one CMS SignedData in the signature gap has
//! exactly the agreed shape. These tests take the pinned CARLOS fixture's good document and change
//! **one** field of its CMS at a time, in a place the signature does not cover (the signature
//! covers the signed attributes, not the algorithm identifiers, versions or the certificate's own
//! fields), so that the only thing that can refuse the file is the check each test names. The CMS
//! bytes are replaced with a same-length value, so no length changes and the zero padding after the
//! DER stays as it was. FAKE keys and documents only (the fixture's).

use super::*;
use base64::engine::general_purpose::STANDARD;
use p256::ecdsa::{signature::Signer as _, Signature as EcSignature, SigningKey};
use p256::pkcs8::EncodePublicKey as _;

const FIXTURE: &[u8] = include_bytes!("../../tests/fixtures/mycarlos-signed-pdf-fixtures.json");

#[derive(Deserialize)]
struct Fixture {
    link: FixtureLink,
    documents: Vec<FixtureDocument>,
}

#[derive(Deserialize)]
struct FixtureLink {
    recipient_id: String,
    signer_kid: String,
    clinic_id: String,
}

#[derive(Deserialize)]
struct FixtureDocument {
    name: String,
    byte_ranges: Vec<[usize; 4]>,
    manifest_bytes_b64: Option<String>,
    pdf_b64: String,
}

struct Good {
    link: PinnedLink,
    pdf: Vec<u8>,
    layout: SignatureLayout,
    manifest: Option<Vec<u8>>,
    /// Where the hex of the CMS sits in the file: after the `<` and before the `>`.
    hex: std::ops::Range<usize>,
}

fn good() -> Good {
    let fixture: Fixture = serde_json::from_slice(FIXTURE).unwrap();
    let document = fixture
        .documents
        .into_iter()
        .find(|document| document.name == "signed-send-to-mycarlos.pdf")
        .unwrap();
    let pdf = STANDARD.decode(&document.pdf_b64).unwrap();
    let [_, b, c, _] = document.byte_ranges[0];
    Good {
        link: PinnedLink {
            clinic_id: fixture.link.clinic_id,
            recipient_id: fixture.link.recipient_id,
            signer_kids: vec![fixture.link.signer_kid],
        },
        layout: SignatureLayout {
            byte_ranges: document.byte_ranges,
            update_after_signature: false,
            encrypted: false,
        },
        manifest: document
            .manifest_bytes_b64
            .map(|manifest| STANDARD.decode(manifest).unwrap()),
        hex: b + 1..c - 1,
        pdf,
    }
}

impl Good {
    fn verdict(&self, pdf: &[u8]) -> Result<Verdict, Refusal> {
        self.verdict_with(pdf, &self.layout)
    }

    fn verdict_with(&self, pdf: &[u8], layout: &SignatureLayout) -> Result<Verdict, Refusal> {
        check(
            pdf,
            layout,
            self.manifest.as_deref(),
            std::slice::from_ref(&self.link),
        )
    }

    /// The same document with `hex` in the signature gap: the signed bytes (everything outside
    /// the gap) are unchanged, and the layout says where the gap now ends.
    fn with_gap(&self, hex: &str) -> (Vec<u8>, SignatureLayout) {
        let [a, b, c, d] = self.layout.byte_ranges[0];
        let mut pdf = self.pdf[..=b].to_vec();
        pdf.extend_from_slice(hex.as_bytes());
        pdf.extend_from_slice(&self.pdf[c - 1..]);
        let layout = SignatureLayout {
            byte_ranges: vec![[a, b, b + 1 + hex.len() + 1, d]],
            ..self.layout.clone()
        };
        (pdf, layout)
    }

    /// The length of the DER at the start of the CMS bytes (what is left is the zero padding).
    fn der_len(cms: &[u8]) -> usize {
        let length_bytes = usize::from(cms[1] & 0x7f);
        2 + length_bytes
            + cms[2..2 + length_bytes]
                .iter()
                .fold(0_usize, |length, byte| (length << 8) | usize::from(*byte))
    }

    /// The good CMS padded with zeros to `bytes` bytes, as upper-case hex.
    fn padded_hex(&self, bytes: usize) -> String {
        let mut cms = self.cms();
        cms.truncate(Self::der_len(&cms));
        cms.resize(bytes, 0);
        cms.iter().map(|byte| format!("{byte:02X}")).collect()
    }

    /// The CMS bytes in the gap (DER, then the zero padding).
    fn cms(&self) -> Vec<u8> {
        let text = std::str::from_utf8(&self.pdf[self.hex.clone()]).unwrap();
        decode_hex(text.as_bytes()).unwrap()
    }

    /// The file with the CMS replaced (the same length, so every byte range still holds).
    fn with_cms(&self, cms: &[u8]) -> Vec<u8> {
        assert_eq!(cms.len() * 2, self.hex.len());
        let mut pdf = self.pdf.clone();
        let hex: String = cms.iter().map(|byte| format!("{byte:02X}")).collect();
        pdf[self.hex.clone()].copy_from_slice(hex.as_bytes());
        pdf
    }

    /// The file with the `nth` (counting from 0) occurrence of `find` in the CMS replaced by
    /// `with`, of the same length.
    fn with_replaced(&self, find: &[u8], nth: usize, with: &[u8]) -> Vec<u8> {
        assert_eq!(find.len(), with.len());
        let mut cms = self.cms();
        let mut seen = 0;
        let mut at = 0;
        loop {
            let found = cms[at..]
                .windows(find.len())
                .position(|window| window == find)
                .map(|offset| at + offset)
                .unwrap_or_else(|| panic!("occurrence {nth} of {find:02x?} not found"));
            if seen == nth {
                cms[found..found + find.len()].copy_from_slice(with);
                return self.with_cms(&cms);
            }
            seen += 1;
            at = found + 1;
        }
    }
}

// DER: the object identifiers (tag 06, length, value) the tests change.
const SIGNED_DATA: &[u8] = &[
    0x06, 0x09, 0x2a, 0x86, 0x48, 0x86, 0xf7, 0x0d, 0x01, 0x07, 0x02,
];
const DATA: &[u8] = &[
    0x06, 0x09, 0x2a, 0x86, 0x48, 0x86, 0xf7, 0x0d, 0x01, 0x07, 0x01,
];
const SHA256: &[u8] = &[
    0x06, 0x09, 0x60, 0x86, 0x48, 0x01, 0x65, 0x03, 0x04, 0x02, 0x01,
];
const SHA384: &[u8] = &[
    0x06, 0x09, 0x60, 0x86, 0x48, 0x01, 0x65, 0x03, 0x04, 0x02, 0x02,
];
const ECDSA_SHA256: &[u8] = &[0x06, 0x08, 0x2a, 0x86, 0x48, 0xce, 0x3d, 0x04, 0x03, 0x02];
const ECDSA_SHA384: &[u8] = &[0x06, 0x08, 0x2a, 0x86, 0x48, 0xce, 0x3d, 0x04, 0x03, 0x03];
const P256: &[u8] = &[0x06, 0x08, 0x2a, 0x86, 0x48, 0xce, 0x3d, 0x03, 0x01, 0x07];
const P192: &[u8] = &[0x06, 0x08, 0x2a, 0x86, 0x48, 0xce, 0x3d, 0x03, 0x01, 0x01];
const EC_PUBLIC_KEY: &[u8] = &[0x06, 0x07, 0x2a, 0x86, 0x48, 0xce, 0x3d, 0x02, 0x01];
const NOT_EC_KEY: &[u8] = &[0x06, 0x07, 0x2a, 0x86, 0x48, 0xce, 0x3d, 0x02, 0x02];
const VERSION_1: &[u8] = &[0x02, 0x01, 0x01];
const VERSION_3: &[u8] = &[0x02, 0x01, 0x03];

#[test]
fn the_baseline_document_is_verified_and_the_replacement_helper_changes_nothing_else() {
    let good = good();
    assert!(matches!(
        good.verdict(&good.pdf),
        Ok(Verdict::Verified { .. })
    ));
    // Writing the same CMS back is the identity (the hex is upper case, the padding zeros).
    assert_eq!(good.with_cms(&good.cms()), good.pdf);
}

#[test]
fn a_cms_that_is_not_signed_data_is_a_bad_signature() {
    let good = good();
    let data = good.with_replaced(SIGNED_DATA, 0, DATA);
    assert_eq!(good.verdict(&data), Err(Refusal::BadSignature));
}

#[test]
fn only_sha_256_is_a_digest_algorithm_of_the_set_or_of_the_signer() {
    let good = good();
    // The algorithms the SignedData lists, then the one the signer names.
    for nth in [0, 1] {
        let other = good.with_replaced(SHA256, nth, SHA384);
        assert_eq!(good.verdict(&other), Err(Refusal::BadSignature), "{nth}");
    }
}

#[test]
fn only_ecdsa_with_sha_256_is_the_signature_algorithm() {
    let good = good();
    // The occurrence in the signer info is the fourth (index 3): the first two are the certificate's
    // own and the third is inside the signed attributes (the algorithm-protection attribute), where a
    // change is refused by the attribute check instead.
    let other = good.with_replaced(ECDSA_SHA256, 3, ECDSA_SHA384);
    assert_eq!(good.verdict(&other), Err(Refusal::BadSignature));
}

#[test]
fn the_signer_info_must_be_version_1_and_the_signed_content_plain_data() {
    let good = good();
    // The signer's version is the version integer that follows the certificates (the 3rd).
    let version = good.with_replaced(VERSION_1, 2, VERSION_3);
    assert_eq!(good.verdict(&version), Err(Refusal::BadSignature));
    // The encapsulated content type is `data` (the first of the two), not signed data.
    let encapsulated = good.with_replaced(DATA, 0, SIGNED_DATA);
    assert_eq!(good.verdict(&encapsulated), Err(Refusal::BadSignature));
}

#[test]
fn a_signer_key_that_is_not_an_ec_p256_key_is_not_p256() {
    let good = good();
    // A curve that is not P-256, and a key algorithm that is not EC public key.
    let curve = good.with_replaced(P256, 0, P192);
    assert_eq!(good.verdict(&curve), Err(Refusal::NotP256));
    let algorithm = good.with_replaced(EC_PUBLIC_KEY, 0, NOT_EC_KEY);
    assert_eq!(good.verdict(&algorithm), Err(Refusal::NotP256));
}

#[test]
fn a_signature_value_or_a_message_digest_that_is_changed_is_a_bad_signature() {
    let good = good();
    let mut cms = good.cms();
    let used = Good::der_len(&cms);
    // The last byte of the DER is inside the signature value: it no longer verifies.
    let mut signature = cms.clone();
    signature[used - 1] ^= 0x01;
    assert_eq!(
        good.verdict(&good.with_cms(&signature)),
        Err(Refusal::BadSignature)
    );
    // The message digest attribute (OID 1.2.840.113549.1.9.4) names a digest of other bytes: the
    // signature is over the attributes, so it is the attribute check that refuses, first.
    let marker = [
        0x06, 0x09, 0x2a, 0x86, 0x48, 0x86, 0xf7, 0x0d, 0x01, 0x09, 0x04,
    ];
    let at = cms
        .windows(marker.len())
        .position(|window| window == marker)
        .unwrap();
    // OID, SET header (2), OCTET STRING header (2), then the digest's first byte.
    cms[at + marker.len() + 2 + 2] ^= 0x01;
    assert_eq!(
        good.verdict(&good.with_cms(&cms)),
        Err(Refusal::BadSignature)
    );
}

#[test]
fn a_signer_that_names_no_certificate_in_the_set_is_a_bad_signature() {
    let good = good();
    let cms = good.cms();
    // The signer's identifier (issuer and serial number) follows the signer's version; change one
    // character of its issuer name so that no certificate in the set matches.
    let signer_version = cms
        .windows(VERSION_1.len())
        .enumerate()
        .filter(|(_, window)| *window == VERSION_1)
        .map(|(at, _)| at)
        .nth(2)
        .unwrap();
    let run_start = (signer_version + 3..signer_version + 80)
        .find(|&at| cms[at..at + 6].iter().all(|b| b.is_ascii_alphanumeric()))
        .expect("an issuer name with letters in it");
    let mut other = cms.clone();
    other[run_start + 2] = if other[run_start + 2] == b'Z' {
        b'Y'
    } else {
        b'Z'
    };
    assert_eq!(
        good.verdict(&good.with_cms(&other)),
        Err(Refusal::BadSignature)
    );
}

#[test]
fn the_gap_must_be_hex_between_the_right_delimiters_and_within_the_size_limit() {
    // Every case is the good document with ONE change, so that the check named is the only thing
    // that can refuse it: without it each of these would still verify.
    let good = good();
    let [_, b, c, _] = good.layout.byte_ranges[0];
    assert!(matches!(
        good.verdict(&good.pdf),
        Ok(Verdict::Verified { .. })
    ));
    // The delimiters are outside the signed bytes, so only the delimiter check refuses them.
    for (at, wrong) in [(b, b'['), (c - 1, b')')] {
        let mut pdf = good.pdf.clone();
        pdf[at] = wrong;
        assert_eq!(good.verdict(&pdf), Err(Refusal::BadContents), "byte {at}");
    }
    // Zero padding up to the limit is the same signature, and one more byte of it is too much.
    for (bytes, allowed) in [
        (MAX_CONTENTS_BYTES - 1, true),
        (MAX_CONTENTS_BYTES, true),
        (MAX_CONTENTS_BYTES + 1, false),
    ] {
        let (pdf, layout) = good.with_gap(&good.padded_hex(bytes));
        let verdict = good.verdict_with(&pdf, &layout);
        if allowed {
            assert!(
                matches!(verdict, Ok(Verdict::Verified { .. })),
                "{bytes}: {verdict:?}"
            );
        } else {
            assert_eq!(verdict, Err(Refusal::BadContents), "{bytes}");
        }
    }
    // An odd number of digits, and digits that are not hex.
    let hex = good.padded_hex(good.cms().len());
    let (pdf, layout) = good.with_gap(&hex[..hex.len() - 1]);
    assert_eq!(good.verdict_with(&pdf, &layout), Err(Refusal::BadContents));
    for bad in ["ZZ", "0G", "  "] {
        let mut garbled = hex.clone();
        garbled.replace_range(..2, bad);
        let (pdf, layout) = good.with_gap(&garbled);
        assert_eq!(
            good.verdict_with(&pdf, &layout),
            Err(Refusal::BadContents),
            "{bad:?}"
        );
    }
    // The unchanged gap, rebuilt the same way, still verifies: the helper changes nothing else.
    let (pdf, layout) = good.with_gap(&hex);
    assert!(matches!(
        good.verdict_with(&pdf, &layout),
        Ok(Verdict::Verified { .. })
    ));
}

#[test]
fn a_manifest_over_the_size_limit_is_refused_after_the_signature_not_before() {
    let good = good();
    let links = std::slice::from_ref(&good.link);
    let big = vec![b' '; MAX_MANIFEST_BYTES + 1];
    assert_eq!(
        check(&good.pdf, &good.layout, Some(&big), links),
        Err(Refusal::BadManifest)
    );
    // A signature that fails is the first refusal, whatever the manifest is.
    let mut broken = good.pdf.clone();
    broken[10] ^= 0x20;
    assert_eq!(
        check(&broken, &good.layout, Some(&big), links),
        Err(Refusal::BadSignature)
    );
}

/// The offset of the first `needle` in `haystack`.
fn position(haystack: &[u8], needle: &[u8]) -> usize {
    haystack
        .windows(needle.len())
        .position(|window| window == needle)
        .unwrap_or_else(|| panic!("{needle:02x?} not found"))
}

const MESSAGE_DIGEST_OID: &[u8] = &[
    0x06, 0x09, 0x2a, 0x86, 0x48, 0x86, 0xf7, 0x0d, 0x01, 0x09, 0x04,
];
const ALGORITHM_PROTECTION_OID: &[u8] = &[
    0x06, 0x09, 0x2a, 0x86, 0x48, 0x86, 0xf7, 0x0d, 0x01, 0x09, 0x34,
];

#[test]
fn a_signer_named_by_anything_but_issuer_and_serial_number_is_a_bad_signature() {
    let good = good();
    let mut cms = good.cms();
    // The signer identifier is the SEQUENCE (0x30) after the signer's version (the third `02 01 01`).
    let version = cms
        .windows(VERSION_1.len())
        .enumerate()
        .filter(|(_, window)| *window == VERSION_1)
        .map(|(at, _)| at)
        .nth(2)
        .unwrap();
    assert_eq!(cms[version + 3], 0x30);
    // Retagged as a key identifier ([0] IMPLICIT OCTET STRING): still valid DER of the same length.
    cms[version + 3] = 0x80;
    assert_eq!(
        good.verdict(&good.with_cms(&cms)),
        Err(Refusal::BadSignature)
    );
}

/// One DER element in a buffer: where it starts, how long its header is and how long its content.
#[derive(Clone, Copy)]
struct Node {
    at: usize,
    header: usize,
    len: usize,
}

impl Node {
    fn content(&self) -> usize {
        self.at + self.header
    }

    fn end(&self) -> usize {
        self.content() + self.len
    }
}

fn node(buf: &[u8], at: usize) -> Node {
    let first = usize::from(buf[at + 1]);
    if first & 0x80 == 0 {
        return Node {
            at,
            header: 2,
            len: first,
        };
    }
    let count = first & 0x7f;
    let len = buf[at + 2..at + 2 + count]
        .iter()
        .fold(0_usize, |len, byte| (len << 8) | usize::from(*byte));
    Node {
        at,
        header: 2 + count,
        len,
    }
}

fn children(buf: &[u8], parent: &Node) -> Vec<Node> {
    let mut out = Vec::new();
    let mut at = parent.content();
    while at < parent.end() {
        let child = node(buf, at);
        at = child.end();
        out.push(child);
    }
    out
}

/// The fixture's FAKE signing key, from its seed text as the fixture says (SHA-256 of the seed,
/// as a scalar mod n - 1, plus one), checked against the signer's kid in the fixture's link.
fn signer_key() -> SigningKey {
    #[derive(Deserialize)]
    struct Signer {
        seed_text: String,
    }
    #[derive(Deserialize)]
    struct Keys {
        signer: Signer,
    }
    #[derive(Deserialize)]
    struct Doc {
        keys: Keys,
        link: FixtureLink,
    }
    let doc: Doc = serde_json::from_slice(FIXTURE).unwrap();
    // For a hash below n - 1 (all but about one in 2^32), mod n - 1 changes nothing: hash plus one.
    let mut scalar: [u8; 32] = Sha256::digest(doc.keys.signer.seed_text.as_bytes()).into();
    for byte in scalar.iter_mut().rev() {
        let (value, carry) = byte.overflowing_add(1);
        *byte = value;
        if !carry {
            break;
        }
    }
    let key = SigningKey::from_slice(&scalar).unwrap();
    let spki = key.verifying_key().to_public_key_der().unwrap();
    assert_eq!(
        URL_SAFE_NO_PAD.encode(Sha256::digest(spki.as_bytes())),
        doc.link.signer_kid,
        "the derived key is the fixture's signer"
    );
    key
}

impl Good {
    /// The file with its CMS changed by `edit` (same length: tags and bytes, not lengths), then
    /// signed again with the fixture's own key. The signature is valid for the changed attributes,
    /// so a refusal can only come from a check on what the changes made.
    fn resigned(&self, edit: impl FnOnce(&mut Vec<u8>)) -> Vec<u8> {
        let mut cms = self.cms();
        let total = cms.len();
        cms.truncate(Self::der_len(&cms));
        edit(&mut cms);
        let content_info = node(&cms, 0);
        let tagged = children(&cms, &content_info)[1];
        let signed = children(&cms, &tagged)[0];
        let signer_infos = children(&cms, &signed)[4];
        let signer = children(&cms, &signer_infos)[0];
        let parts = children(&cms, &signer);
        let (attributes, signature) = (parts[3], parts[5]);
        // What is signed is the attributes under the SET OF tag, not their [0] tag.
        let mut signed_attributes = cms[attributes.at..attributes.end()].to_vec();
        signed_attributes[0] = 0x31;
        let fresh: EcSignature = signer_key().sign(&signed_attributes);
        let der = fresh.to_der();
        let der = der.as_bytes();
        assert!(der.len() < 128);
        let delta = der.len() as i32 - signature.len as i32;
        cms.splice(signature.content()..signature.end(), der.iter().copied());
        cms[signature.at + 1] = der.len() as u8;
        // Every length that holds the signature changes by the same amount; all are two-byte
        // lengths (0x82 xx xx), and the zero padding takes the difference.
        for holder in [content_info, tagged, signed, signer_infos, signer] {
            assert_eq!((holder.header, cms[holder.at + 1]), (4, 0x82));
            let len =
                i32::from(u16::from_be_bytes([cms[holder.at + 2], cms[holder.at + 3]])) + delta;
            let len = u16::try_from(len).expect("a re-signed length stays a two-byte length");
            cms[holder.at + 2..holder.at + 4].copy_from_slice(&len.to_be_bytes());
        }
        // A longer signature is absorbed by cutting the zero padding; resize must never cut real bytes.
        assert!(
            cms[total.min(cms.len())..].iter().all(|byte| *byte == 0),
            "the new signature outgrew the zero padding"
        );
        cms.resize(total, 0);
        self.with_cms(&cms)
    }
}

#[test]
fn a_document_signed_again_with_the_fixtures_key_still_verifies() {
    // The premise of the next tests: re-signing unchanged attributes is a good document.
    let good = good();
    let again = good.resigned(|_| {});
    assert!(matches!(good.verdict(&again), Ok(Verdict::Verified { .. })));
}

#[test]
fn a_signed_attribute_named_by_anything_but_a_canonical_object_identifier_is_refused() {
    let good = good();
    // Each change is signed again, so the signature is good: without the check named, each
    // document would verify, because the attribute still carries its meaning (the digest) or is
    // one nobody reads.
    let not_an_oid = good.resigned(|cms| {
        let at = position(cms, MESSAGE_DIGEST_OID);
        cms[at] = 0x04;
    });
    assert_eq!(good.verdict(&not_an_oid), Err(Refusal::BadSignature));
    let padded = good.resigned(|cms| {
        let at = position(cms, ALGORITHM_PROTECTION_OID);
        // A first byte of 0x80 is a padded, noncanonical arc.
        cms[at + 2] = 0x80;
    });
    assert_eq!(good.verdict(&padded), Err(Refusal::BadSignature));
}

#[test]
fn a_signed_attribute_that_appears_twice_is_a_bad_signature() {
    let good = good();
    // The algorithm-protection attribute made into a second message-digest attribute. It sorts
    // before the real one, whose value is the last to be read: without the check for a repeat,
    // the document would verify.
    let twice = good.resigned(|cms| {
        let at = position(cms, ALGORITHM_PROTECTION_OID);
        cms[at + ALGORITHM_PROTECTION_OID.len() - 1] = 0x04;
    });
    assert_eq!(good.verdict(&twice), Err(Refusal::BadSignature));
}

#[test]
fn an_object_identifier_must_be_whole_and_not_padded() {
    assert!(canonical_oid(&[0x2a, 0x86, 0x48]));
    assert!(canonical_oid(&[0x2a]));
    assert!(!canonical_oid(&[]));
    // The last byte says another follows.
    assert!(!canonical_oid(&[0x2a, 0x86]));
    // An arc that starts with 0x80 is padded.
    assert!(!canonical_oid(&[0x2a, 0x80, 0x01]));
    assert!(!canonical_oid(&[0x80, 0x01]));
}

fn tlv(tag: u8, content: &[u8]) -> Vec<u8> {
    assert!(content.len() < 128);
    let mut out = vec![tag, content.len() as u8];
    out.extend_from_slice(content);
    out
}

#[test]
fn the_signing_certificate_hash_is_read_with_or_without_its_default_algorithm() {
    let hash = [0xab_u8; 32];
    let octets = tlv(0x04, &hash);
    let sha256 = tlv(0x30, SHA256);
    let sha384 = tlv(0x30, SHA384);
    let certificate_id = |fields: &[&[u8]]| {
        let signing_certificate = tlv(0x30, &tlv(0x30, &tlv(0x30, &fields.concat())));
        first_cert_hash(&Any::from_der(&signing_certificate).unwrap())
    };
    // SHA-256 is the default, which DER leaves out; written out it is the same hash.
    assert_eq!(certificate_id(&[&octets]), Some(hash.to_vec()));
    assert_eq!(certificate_id(&[&sha256, &octets]), Some(hash.to_vec()));
    // Any other algorithm, or an algorithm with no hash after it, is no hash at all.
    assert_eq!(certificate_id(&[&sha384, &octets]), None);
    assert_eq!(certificate_id(&[&sha256]), None);
}

#[test]
fn the_canonical_form_writes_arrays_and_refuses_numbers_that_are_not_integers() {
    let write = |value: serde_json::Value| {
        let mut out = Vec::new();
        write_canonical(&value, &mut out).map(|()| String::from_utf8(out).unwrap())
    };
    assert_eq!(
        write(serde_json::json!({"b": [1, "x", null, true, []], "a": -5})).as_deref(),
        Some(r#"{"a":-5,"b":[1,"x",null,true,[]]}"#)
    );
    assert_eq!(
        write(serde_json::json!([u64::MAX, i64::MIN])).as_deref(),
        Some("[18446744073709551615,-9223372036854775808]")
    );
    assert_eq!(write(serde_json::json!(1.5)), None);
    assert_eq!(write(serde_json::json!([1, [2.5]])), None);
    assert_eq!(write(serde_json::json!({"n": 1e3})), None);
}
