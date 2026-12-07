//! The link QR reader against the portal's own raw-byte vectors (`carlos_patient_portal`'s
//! `tests/fixtures/qr-link-v1.json`, copied unchanged), and a few rules of its own. FAKE data only.

use super::*;
use serde_json::Value;

const VECTORS: &str = include_str!("../../../tests/fixtures/qr-link-v1.json");

fn vectors() -> Value {
    serde_json::from_str(VECTORS).unwrap()
}

fn unhex(text: &str) -> Vec<u8> {
    assert_eq!(text.len() % 2, 0);
    (0..text.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&text[i..i + 2], 16).unwrap())
        .collect()
}

#[test]
fn every_vector_of_the_portal_is_read_the_way_it_says() {
    let v = vectors();
    let list = v["vectors"].as_array().unwrap();
    // The file is the whole set: a vector dropped from it would otherwise go unnoticed.
    assert!(list.len() >= 36, "{} vectors", list.len());
    let (mut accepted, mut refused) = (0, 0);
    for case in list {
        let name = case["name"].as_str().unwrap();
        let bytes = unhex(case["payload_hex"].as_str().unwrap());
        let read = parse_link_qr(&bytes);
        if case["expect_accept"].as_bool().unwrap() {
            let link = read.unwrap_or_else(|_| panic!("{name} should be accepted"));
            assert_eq!(
                link.portal_url,
                case["normalized_portal_url"].as_str().unwrap(),
                "{name}"
            );
            assert_eq!(link.code, "FAKE0001-FAKE7-Q2M4K", "{name}");
            accepted += 1;
        } else {
            assert_eq!(read, Err(NotALinkCode), "{name} should be refused");
            refused += 1;
        }
    }
    assert!(
        accepted >= 6 && refused >= 30,
        "{accepted} accepted, {refused} refused"
    );
    // The names the portal says its producer must round-trip are all in the accepted set.
    for name in v["roundtrip_names"].as_array().unwrap() {
        let case = list.iter().find(|c| c["name"] == *name).unwrap();
        assert_eq!(case["expect_accept"], true, "{name}");
    }
}

fn payload(members: &str) -> Vec<u8> {
    format!(r#"{{"code":"FAKE7Q2M4K","link_id":"FAKE0001",{members}"typ":"mycarlos-link","v":1}}"#)
        .into_bytes()
}

#[test]
fn a_producer_made_payload_gives_the_address_and_the_code_as_the_portal_shows_it() {
    let link = parse_link_qr(&payload(
        r#""portal_url":"https://portal.example.test/patients","#,
    ))
    .unwrap();
    assert_eq!(link.portal_url, "https://portal.example.test/patients");
    assert_eq!(link.code, "FAKE0001-FAKE7-Q2M4K");
    // The page gets exactly these two fields, in camelCase, and nothing else.
    let wire = serde_json::to_value(&link).unwrap();
    assert_eq!(wire.as_object().unwrap().len(), 2);
    assert_eq!(wire["portalUrl"], "https://portal.example.test/patients");
    assert_eq!(wire["code"], "FAKE0001-FAKE7-Q2M4K");
}

#[test]
fn the_address_is_the_one_a_typed_address_gives_and_a_trailing_slash_goes() {
    let link = parse_link_qr(&payload(
        r#""portal_url":"https://portal.example.test/p/","#,
    ))
    .unwrap();
    assert_eq!(
        link.portal_url,
        normalize_portal("https://portal.example.test/p/").unwrap()
    );
    assert_eq!(link.portal_url, "https://portal.example.test/p");
}

#[test]
fn a_refused_scan_says_one_thing_and_maps_to_one_public_error() {
    for bad in [
        &b""[..],
        b"{}",
        b"https://portal.example.test",
        b"not json",
        b"\xff\xfe",
        b"null",
        b"[]",
    ] {
        assert_eq!(parse_link_qr(bad), Err(NotALinkCode));
    }
    assert_eq!(LinkError::from(NotALinkCode), LinkError::InvalidQr);
}

#[test]
fn the_code_is_not_in_a_debug_print() {
    let link = parse_link_qr(&payload(r#""portal_url":"https://portal.example.test","#)).unwrap();
    let printed = format!("{link:?}");
    assert!(!printed.contains("FAKE7") && !printed.contains("Q2M4K"));
    assert!(printed.contains("<redacted>"));
}

#[test]
fn a_payload_is_never_read_as_a_url_to_open() {
    // The result has two plain fields; the reader has no function that opens, fetches or resolves
    // anything, and a payload that is only an address (what a phone camera shows as text) is refused.
    assert_eq!(
        parse_link_qr(b"https://portal.example.test/link?code=FAKE0001FAKE7Q2M4K"),
        Err(NotALinkCode)
    );
}

#[test]
fn the_size_limits_are_on_the_raw_bytes_and_on_the_canonical_address() {
    // 4096 bytes is the most a payload may hold: a payload padded to 4097 is refused whatever follows.
    let mut big = payload(r#""portal_url":"https://portal.example.test","#);
    big.extend(std::iter::repeat_n(b' ', MAX_LINK_QR_BYTES));
    assert!(big.len() > MAX_LINK_QR_BYTES);
    assert_eq!(parse_link_qr(&big), Err(NotALinkCode));
    // A raw address of 1025 bytes is refused before the address rule even looks at it.
    let url = format!("https://portal.example.test/{}", "a".repeat(1025 - 28));
    assert_eq!(url.len(), 1025);
    let long = payload(&format!(r#""portal_url":"{url}","#));
    assert_eq!(parse_link_qr(&long), Err(NotALinkCode));
}

#[test]
fn aliases_and_lower_case_are_refused_where_a_typed_code_would_be_mapped() {
    for code in [
        "FAKE7Q2M4I",
        "FAKE7Q2M4L",
        "FAKE7Q2M4O",
        "fake7q2m4k",
        "FAKE7Q2M4U",
    ] {
        let raw = format!(
            r#"{{"code":"{code}","link_id":"FAKE0001","portal_url":"https://portal.example.test","typ":"mycarlos-link","v":1}}"#
        );
        assert_eq!(parse_link_qr(raw.as_bytes()), Err(NotALinkCode), "{code}");
    }
}
