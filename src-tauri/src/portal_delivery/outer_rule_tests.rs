//! What the outer record of a delivery must look like before anything is opened, field by field,
//! and the small rules its fields are checked with. FAKE data only.

use super::*;

const WEEK: u64 = 604_800;

/// An outer record that passes, to break one field at a time.
fn good() -> Outer {
    Outer {
        v: 1,
        suite: Suite {
            kem_id: 32,
            kdf_id: 1,
            aead_id: 3,
        },
        delivery_id: "7b0e8a52-3c1d-4f6a-9b2e-5d4c3b2a1f00".into(),
        recipient_id: "rcp-FAKE0001".into(),
        device_key_id: B64.encode([7u8; 32]),
        size: 49,
        ciphertext_sha256: "0123456789abcdef".repeat(4),
        created_at: 1_792_364_400,
        expires_at: 1_792_364_400 + WEEK,
        kind: None,
    }
}

/// One way to break a good outer record.
type Change = Box<dyn FnOnce(&mut Outer)>;

fn with(change: impl FnOnce(&mut Outer)) -> Result<(), Refusal> {
    let mut outer = good();
    change(&mut outer);
    outer.validate()
}

#[test]
fn an_outer_record_of_another_version_or_suite_is_unsupported_not_a_bad_package() {
    assert_eq!(good().validate(), Ok(()));
    assert_eq!(with(|o| o.v = 2), Err(Refusal::UnsupportedVersion));
    assert_eq!(with(|o| o.v = 0), Err(Refusal::UnsupportedVersion));
    assert_eq!(
        with(|o| o.suite.kem_id = 16),
        Err(Refusal::UnsupportedVersion)
    );
    assert_eq!(
        with(|o| o.suite.kdf_id = 2),
        Err(Refusal::UnsupportedVersion)
    );
    assert_eq!(
        with(|o| o.suite.aead_id = 1),
        Err(Refusal::UnsupportedVersion)
    );
    // The version is judged first: a record of another version with a bad field is still
    // "unsupported", so a newer portal is told apart from a damaged package.
    assert_eq!(
        with(|o| {
            o.v = 2;
            o.size = 0;
        }),
        Err(Refusal::UnsupportedVersion)
    );
}

#[test]
fn each_field_of_an_outer_record_is_refused_on_its_own() {
    let bad: Vec<(&str, Change)> = vec![
        (
            "delivery id",
            Box::new(|o| o.delivery_id = "not-a-uuid".into()),
        ),
        ("recipient", Box::new(|o| o.recipient_id = String::new())),
        (
            "device key id",
            Box::new(|o| o.device_key_id = "A".repeat(42)),
        ),
        (
            "ciphertext hash",
            Box::new(|o| o.ciphertext_sha256 = "0".repeat(63)),
        ),
        ("size below one sealed byte", Box::new(|o| o.size = 48)),
        (
            "size above the limit",
            Box::new(|o| o.size = MAX_SEALED as u64 + 1),
        ),
        (
            "expiry at creation",
            Box::new(|o| o.expires_at = o.created_at),
        ),
        (
            "expiry before creation",
            Box::new(|o| o.expires_at = o.created_at - 1),
        ),
        (
            "longer than a week",
            Box::new(|o| o.expires_at = o.created_at + WEEK + 1),
        ),
        (
            "expiry past what JSON holds exactly",
            Box::new(|o| {
                o.expires_at = 9_007_199_254_740_992;
                o.created_at = o.expires_at - 1;
            }),
        ),
        (
            "kind with no version",
            Box::new(|o| o.kind = Some("reading-aid".into())),
        ),
    ];
    for (what, change) in bad {
        assert_eq!(with(change), Err(Refusal::BadPackage), "{what}");
    }
    // Controls: the edges that are allowed.
    assert_eq!(with(|o| o.size = MAX_SEALED as u64), Ok(()));
    assert_eq!(with(|o| o.expires_at = o.created_at + 1), Ok(()));
    assert_eq!(
        with(|o| {
            o.expires_at = 9_007_199_254_740_991;
            o.created_at = o.expires_at - WEEK;
        }),
        Ok(())
    );
    assert_eq!(with(|o| o.kind = Some("reading-aid/1".into())), Ok(()));
}

#[test]
fn a_delivery_id_is_a_version_four_uuid_written_the_one_canonical_way() {
    assert!(uuid4("7b0e8a52-3c1d-4f6a-9b2e-5d4c3b2a1f00"));
    // The same id in capitals, in braces or without hyphens parses as a UUID, but two spellings
    // of one id would be two deliveries to anything that compares text.
    assert!(!uuid4("7B0E8A52-3C1D-4F6A-9B2E-5D4C3B2A1F00"));
    assert!(!uuid4("{7b0e8a52-3c1d-4f6a-9b2e-5d4c3b2a1f00}"));
    assert!(!uuid4("7b0e8a523c1d4f6a9b2e5d4c3b2a1f00"));
    assert!(!uuid4("urn:uuid:7b0e8a52-3c1d-4f6a-9b2e-5d4c3b2a1f00"));
    // Another version: time-based (1) and the nil id.
    assert!(!uuid4("7b0e8a52-3c1d-1f6a-9b2e-5d4c3b2a1f00"));
    assert!(!uuid4("00000000-0000-0000-0000-000000000000"));
    assert!(!uuid4(""));
}

#[test]
fn an_opaque_id_is_one_to_sixty_four_letters_digits_hyphens_and_underscores() {
    assert!(opaque("a"));
    assert!(opaque("rcp_FAKE-0001"));
    assert!(opaque(&"a".repeat(64)));
    assert!(!opaque(&"a".repeat(65)));
    assert!(!opaque(""));
    for bad in ["a b", "a/b", "a.b", "a\n", "a=", "caf\u{e9}", "a\u{0}"] {
        assert!(!opaque(bad), "{bad:?}");
    }
}

#[test]
fn a_hash_is_sixty_four_lower_case_hex_digits_and_reads_back_as_its_bytes() {
    let text = "00ff".repeat(16);
    assert!(hash(&text));
    let expected: [u8; 32] = [0u8, 255].repeat(16).try_into().unwrap();
    assert_eq!(head_bytes(&text), Some(expected));
    // The text of a digest is what `sha256` writes, so the two agree on the form.
    let digest = sha256(b"FAKE");
    assert!(hash(&digest));
    assert_eq!(
        head_bytes(&digest).map(|bytes| hex(&bytes)),
        Some(digest.clone())
    );
    for bad in [
        "00FF".repeat(16),
        "0".repeat(63),
        "0".repeat(65),
        format!("{}g", "0".repeat(63)),
        format!(" {}", "0".repeat(63)),
        format!("+{}", "0".repeat(63)),
        String::new(),
    ] {
        assert!(!hash(&bad), "{bad:?}");
        assert_eq!(head_bytes(&bad), None, "{bad:?}");
    }
}

/// Hex of the bytes themselves (not a digest of them), to compare with the text they came from.
fn hex(bytes: &[u8; 32]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

#[test]
fn a_key_id_is_thirty_two_bytes_in_canonical_unpadded_base64url() {
    let id = B64.encode([7u8; 32]);
    assert_eq!(id.len(), 43);
    assert!(key_id(&id));
    assert!(!key_id(&format!("{id}=")));
    assert!(!key_id(&id[..42]));
    // The standard alphabet's characters are not this alphabet's.
    assert!(!key_id(&format!("+{}", &id[1..])));
    assert!(!key_id(&format!("/{}", &id[1..])));
    // 43 characters whose last one carries bits beyond 32 bytes: another spelling of the same
    // bytes, which must not pass as a second id for one key.
    assert!(id.ends_with('c'));
    let loose = format!("{}d", &id[..42]);
    assert!(!key_id(&loose));
}

#[test]
fn a_kind_is_a_lower_case_name_a_slash_and_a_number_within_sixty_four_characters() {
    assert!(kind_ok("reading-aid/1"));
    assert!(kind_ok("a/0"));
    assert!(kind_ok(&format!("{}/1", "a".repeat(62))));
    assert!(!kind_ok(&format!("{}/1", "a".repeat(63))));
    for bad in [
        "reading-aid",
        "/1",
        "reading-aid/",
        "Reading-Aid/1",
        "reading_aid/1",
        "reading aid/1",
        "reading-aid/1.0",
        "reading-aid/v1",
        "reading-aid/1/2",
        "reading-aid/-1",
        "",
    ] {
        assert!(!kind_ok(bad), "{bad:?}");
    }
}

#[test]
fn a_label_is_shown_text_with_no_control_characters_within_its_length() {
    assert!(label("FAKE Clinic", 11));
    assert!(!label("FAKE Clinic", 10));
    // Counted in characters, not bytes: an accented name is not cut short.
    assert!(label("Cl\u{ed}nica FAKE", 12));
    assert!(!label("", 10));
    for bad in ["a\nb", "a\tb", "a\u{0}b", "a\u{7f}b", "a\u{85}b"] {
        assert!(!label(bad, 10), "{bad:?}");
    }
}
