//! The manual document check (portal_pickup::check_using) against a list of deliveries it cannot
//! trust. The automatic collection cycle has its own copy of these checks, tested in
//! vault/collection_cycle_tests.rs; this is the same contract on the path a person starts.
//!
//! A page that is malformed, inconsistent or replays a delivery ends that clinic's check as an
//! invalid answer: nothing more is downloaded from it, nothing is filed, and the device is not
//! taken for removed. Also pinned: the byte limits each request is made with. FAKE data only.

use super::*;
use serde_json::{json, Value};

/// What the check says for a portal answer it cannot use.
const INVALID: &str = "portal_link_incomplete";

/// The checked-in delivery under a fresh delivery ID.
fn another(outer: &wire::Outer) -> wire::Outer {
    let mut copy = outer.clone();
    copy.delivery_id = Uuid::new_v4().to_string();
    copy
}

/// A first page listing `outers` with no next page, after `change`.
fn changed_page(
    outers: &[wire::Outer],
    change: impl FnOnce(&mut Value),
) -> crate::portal_client::ApiResponse {
    let mut value = json!({
        "deliveries": outers,
        "next_cursor": null,
        "through": "2",
        "anchor_recorded": true,
    });
    change(&mut value);
    reply(200, &serde_json::to_vec(&value).unwrap())
}

/// Runs one manual check of the fixture link against `answer` (other links get an empty page);
/// returns the result and every path asked, in order.
fn check_with(
    store: &VaultStore,
    link: &StoredLink,
    answer: impl Fn(&str, &str) -> crate::portal_client::ApiResponse,
) -> (crate::portal_pickup::CheckResult, Vec<String>) {
    let asked = Mutex::new(Vec::new());
    let result = crate::portal_pickup::check_using(
        store,
        store.portal_link_ticket(),
        &Script::new(vec![], vec![]),
        |l, method, path, _, _, _, _| {
            if l.id != link.id {
                return Ok(empty_page());
            }
            asked.lock().unwrap().push(path.to_owned());
            Ok(answer(method, path))
        },
    )
    .unwrap();
    (result, asked.into_inner().unwrap())
}

fn is_listing(path: &str) -> bool {
    path.starts_with("/api/mycarlos/deliveries?")
}

/// The clinic's check ended as an invalid answer, and nothing else happened to the vault.
fn assert_refused_as_invalid(
    store: &VaultStore,
    link: &StoredLink,
    result: &crate::portal_pickup::CheckResult,
    name: &str,
) {
    assert_eq!(issues(result), vec![(link.id, INVALID)], "{name}");
    assert!(!store.link_gone(link.id), "{name}: not taken for removed");
    assert!(
        store.snapshot().unwrap().records.is_empty(),
        "{name}: nothing filed"
    );
}

#[test]
fn should_refuse_a_first_page_that_cannot_be_trusted_and_download_nothing_from_it() {
    let (_, outer, _, _) = fixture_package();
    let one = another(&outer);
    type Change = Box<dyn Fn(&mut Value)>;
    let mut cases: Vec<(&str, Vec<wire::Outer>, Change)> = vec![
        (
            "a field the contract does not have",
            vec![one.clone()],
            Box::new(|v| v["more"] = true.into()),
        ),
        (
            "a snapshot number that is not a number",
            vec![one.clone()],
            Box::new(|v| v["through"] = "abc".into()),
        ),
        (
            "a snapshot number with a leading zero",
            vec![one.clone()],
            Box::new(|v| v["through"] = "02".into()),
        ),
        (
            "a snapshot number with a plus sign",
            vec![one.clone()],
            Box::new(|v| v["through"] = "+2".into()),
        ),
        (
            "a snapshot number past what a database counts",
            vec![one.clone()],
            Box::new(|v| v["through"] = "9223372036854775808".into()),
        ),
        // The next cursor is read once the page's deliveries are fetched: these pages list none.
        (
            "a next cursor that is not a number",
            vec![],
            Box::new(|v| v["next_cursor"] = "x".into()),
        ),
        (
            "a next cursor that does not move forward",
            vec![],
            Box::new(|v| v["next_cursor"] = "0".into()),
        ),
        (
            "a next cursor past the snapshot",
            vec![],
            Box::new(|v| v["next_cursor"] = "3".into()),
        ),
        (
            "an anchor the portal did not record",
            vec![one.clone()],
            Box::new(|v| v["anchor_recorded"] = false.into()),
        ),
        (
            "a delivery of an unsupported version",
            vec![one.clone()],
            Box::new(|v| v["deliveries"][0]["v"] = 2.into()),
        ),
        (
            "a delivery larger than any package may be",
            vec![one.clone()],
            Box::new(|v| v["deliveries"][0]["size"] = (wire::MAX_SEALED as u64 + 1).into()),
        ),
        (
            "a delivery of a kind with capitals",
            vec![one.clone()],
            Box::new(|v| v["deliveries"][0]["kind"] = "Reading-Aid/1".into()),
        ),
    ];
    let many: Vec<wire::Outer> = (0..101).map(|_| another(&outer)).collect();
    cases.push(("more than 100 deliveries", many, Box::new(|_| {})));
    for (name, outers, change) in cases {
        let (_temp, store, _, _) = setup(false);
        let (link, _, _, _) = fixture_package();
        add_link(&store, &link);
        let body = changed_page(&outers, change);
        let (result, asked) = check_with(&store, &link, |method, path| {
            assert_eq!(method, "GET", "{name}: no receipt is sent");
            assert!(is_listing(path), "{name}: {path} was downloaded");
            reply(body.status, &body.body)
        });
        assert_eq!(
            asked,
            vec!["/api/mycarlos/deliveries?limit=50&accept=reading-aid/1".to_owned()],
            "{name}: asked once"
        );
        assert_eq!((result.added, result.refused), (0, 0), "{name}");
        assert_refused_as_invalid(&store, &link, &result, name);
    }
}

#[test]
fn should_refuse_a_later_page_with_another_snapshot_after_fetching_the_first_pages_delivery() {
    let (_temp, store, _, _) = setup(false);
    let (link, outer, sealed, _) = fixture_package();
    add_link(&store, &link);
    let first = another(&outer);
    let second = another(&outer);
    let (result, asked) = check_with(&store, &link, |_, path| {
        if path == "/api/mycarlos/deliveries?limit=50&accept=reading-aid/1" {
            page(std::slice::from_ref(&first), Some("1"), "2")
        } else if is_listing(path) {
            // The snapshot moved between pages: the portal's list cannot be followed.
            page(std::slice::from_ref(&second), None, "3")
        } else {
            reply(200, &sealed)
        }
    });
    assert_eq!(
        asked,
        vec![
            "/api/mycarlos/deliveries?limit=50&accept=reading-aid/1".to_owned(),
            format!("/api/mycarlos/deliveries/{}", first.delivery_id),
            "/api/mycarlos/deliveries?after=1&through=2&limit=50&accept=reading-aid/1".to_owned(),
        ]
    );
    // The first page's delivery was downloaded and checked: the checked-in package is past its
    // pickup window, so it is refused. The second page's is never downloaded.
    assert_eq!((result.added, result.refused), (0, 1));
    assert_refused_as_invalid(&store, &link, &result, "another snapshot");
}

#[test]
fn should_refuse_a_delivery_listed_again_in_one_check_and_download_it_only_once() {
    let (_, outer, _, _) = fixture_package();
    let once = another(&outer);
    // Twice on one page, or again on the next page.
    let first_pages = [
        page(&[once.clone(), once.clone()], None, "2"),
        page(std::slice::from_ref(&once), Some("1"), "2"),
    ];
    for (case, first_page) in first_pages.into_iter().enumerate() {
        let (_temp, store, _, _) = setup(false);
        let (link, _, sealed, _) = fixture_package();
        add_link(&store, &link);
        let (result, asked) = check_with(&store, &link, |_, path| {
            if path == "/api/mycarlos/deliveries?limit=50&accept=reading-aid/1" {
                reply(first_page.status, &first_page.body)
            } else if is_listing(path) {
                page(std::slice::from_ref(&once), None, "2")
            } else {
                reply(200, &sealed)
            }
        });
        let downloads: Vec<_> = asked.iter().filter(|path| !is_listing(path)).collect();
        assert_eq!(
            downloads,
            vec![&format!("/api/mycarlos/deliveries/{}", once.delivery_id)],
            "case {case}"
        );
        assert_eq!(asked.len(), 2 + case, "case {case}: {asked:?}");
        // The one download is checked (the checked-in package is past its pickup window, so it is
        // refused); the repeat ends the clinic's check.
        assert_eq!((result.added, result.refused), (0, 1), "case {case}");
        assert_refused_as_invalid(&store, &link, &result, "listed again");
    }
}

#[test]
fn should_stop_following_next_cursors_after_one_hundred_pages() {
    let (_temp, store, _, _) = setup(false);
    let (link, _, _, _) = fixture_package();
    add_link(&store, &link);
    let pages = std::cell::Cell::new(0u64);
    let (result, asked) = check_with(&store, &link, |_, path| {
        assert!(is_listing(path), "{path}");
        pages.set(pages.get() + 1);
        // Every page is empty and points to the next, inside one large snapshot.
        let next = pages.get().to_string();
        page(&[], Some(&next), "1000")
    });
    assert_eq!(asked.len(), 100, "the hundredth page is the last asked");
    assert_eq!(
        asked[99],
        "/api/mycarlos/deliveries?after=99&through=1000&limit=50&accept=reading-aid/1"
    );
    assert_eq!((result.added, result.refused), (0, 0));
    assert_refused_as_invalid(&store, &link, &result, "a hundred pages");
}

#[test]
fn should_follow_ninety_nine_next_cursors_and_finish_on_the_hundredth_page() {
    let (_temp, store, _, _) = setup(false);
    let (link, _, _, _) = fixture_package();
    add_link(&store, &link);
    let pages = std::cell::Cell::new(0u64);
    let (result, asked) = check_with(&store, &link, |_, path| {
        assert!(is_listing(path), "{path}");
        pages.set(pages.get() + 1);
        let next = pages.get().to_string();
        page(&[], (pages.get() < 100).then_some(next.as_str()), "1000")
    });
    assert_eq!(asked.len(), 100);
    assert!(result.issues.is_empty(), "{:?}", issues(&result));
}

#[test]
fn should_ask_each_request_with_its_own_byte_limit() {
    let (_temp, store, _, _) = setup(false);
    let (link, outer, sealed, _) = fixture_package();
    add_link(&store, &link);
    // A saved receipt the check sends first, then one delivery to download.
    add_unsent_delivery_for(&store, &link);
    let listed = another(&outer);
    let limits = Mutex::new(Vec::new());
    let result = crate::portal_pickup::check_using(
        &store,
        store.portal_link_ticket(),
        &Script::new(vec![], vec![]),
        |l, method, path, _, _, limit, _| {
            if l.id != link.id {
                return Ok(empty_page());
            }
            let kind = if method == "POST" {
                "receipt"
            } else if is_listing(path) {
                "listing"
            } else {
                "download"
            };
            limits.lock().unwrap().push((kind, limit));
            Ok(match kind {
                "receipt" => picked_up(),
                "listing" => page(std::slice::from_ref(&listed), None, "1"),
                _ => reply(200, &sealed),
            })
        },
    )
    .unwrap();
    assert!(result.issues.is_empty(), "{:?}", issues(&result));
    // A receipt answer is small, a page of the list is at most half a mebibyte, and a package is
    // read no further than the size its listing gave.
    assert_eq!(
        limits.into_inner().unwrap(),
        vec![
            ("receipt", 8192),
            ("listing", 524288),
            ("download", listed.size as usize),
        ]
    );
    assert_eq!(listed.size as usize, sealed.len());
    // The receipt was taken; the downloaded package (past its pickup window) was refused.
    assert_eq!((result.added, result.refused), (0, 1));
    assert_eq!(result.receipts_pending, 0);
}

#[test]
fn should_refuse_a_reading_aid_listed_past_its_size_limit_without_downloading_it() {
    let (_, outer, _, _) = fixture_package();
    for (size, over) in [
        (crate::reading_aid::MAX_SEALED_AID, false),
        (crate::reading_aid::MAX_SEALED_AID + 1, true),
    ] {
        let (_temp, store, _, _) = setup(false);
        let (link, _, _, _) = fixture_package();
        add_link(&store, &link);
        let mut aid = another(&outer);
        aid.kind = Some(crate::reading_aid::KIND.to_owned());
        aid.size = size;
        let (result, asked) = check_with(&store, &link, |_, path| {
            if is_listing(path) {
                page(std::slice::from_ref(&aid), None, "1")
            } else {
                // At the limit it is asked for; gone by then, so nothing is opened.
                reply(404, br#"{"code":"delivery_not_found"}"#)
            }
        });
        let downloaded = asked.contains(&format!("/api/mycarlos/deliveries/{}", aid.delivery_id));
        assert_eq!(downloaded, !over, "size {size}: {asked:?}");
        assert_eq!(result.refused, usize::from(over), "size {size}");
        // A copy the device will not take is its own refusal, not a fault of the clinic's link.
        assert!(
            result.issues.is_empty(),
            "size {size}: {:?}",
            issues(&result)
        );
    }
}

#[test]
fn should_skip_a_delivery_gone_before_its_download_and_fetch_the_next_one() {
    let (_temp, store, _, _) = setup(false);
    let (link, outer, sealed, _) = fixture_package();
    add_link(&store, &link);
    let gone = another(&outer);
    let next = another(&outer);
    let (result, asked) = check_with(&store, &link, |_, path| {
        if is_listing(path) {
            page(&[gone.clone(), next.clone()], None, "2")
        } else if path.ends_with(&gone.delivery_id) {
            reply(404, br#"{"code":"delivery_not_found"}"#)
        } else {
            reply(200, &sealed)
        }
    });
    assert_eq!(asked.len(), 3, "{asked:?}");
    assert!(asked[2].ends_with(&next.delivery_id), "{asked:?}");
    // The gone one is neither an issue nor a refusal; the next was checked (and, past its pickup
    // window, refused).
    assert!(result.issues.is_empty(), "{:?}", issues(&result));
    assert_eq!((result.added, result.refused), (0, 1));
}

#[test]
fn should_drop_a_saved_receipt_only_when_the_portal_says_its_delivery_is_not_found() {
    for (answer, dropped) in [
        (reply(404, br#"{"code":"delivery_not_found"}"#), true),
        (reply(404, br#"{"code":"not_ready"}"#), false),
        (
            reply(404, br#"{"code":"delivery_not_found","more":1}"#),
            false,
        ),
        (reply(410, br#"{"code":"delivery_not_found"}"#), false),
        (reply(200, br#"{"status":"waiting"}"#), false),
    ] {
        let (_temp, store, _, _) = setup(false);
        let (link, _, _, _) = fixture_package();
        add_link(&store, &link);
        add_unsent_delivery_for(&store, &link);
        let body = String::from_utf8_lossy(&answer.body).into_owned();
        let (result, asked) = check_with(&store, &link, |method, path| {
            if method == "POST" {
                reply(answer.status, &answer.body)
            } else {
                assert!(is_listing(path), "{path}");
                page(&[], None, "0")
            }
        });
        let name = format!("{} {body}", answer.status);
        if dropped {
            // Gone from the portal: settled, and the check goes on to the list.
            assert_eq!(result.receipts_pending, 0, "{name}");
            assert!(result.issues.is_empty(), "{name}: {:?}", issues(&result));
            assert_eq!(asked.len(), 2, "{name}: {asked:?}");
        } else {
            // Any other answer keeps the receipt for the next check and ends this clinic's check.
            assert_eq!(result.receipts_pending, 1, "{name}");
            assert_eq!(issues(&result).len(), 1, "{name}");
            assert_eq!(asked.len(), 1, "{name}: {asked:?}");
        }
    }
}

/// A download the portal refuses is that delivery's alone (#124): it is said once for the clinic
/// and the clinic's next delivery is still fetched.
#[test]
fn should_say_a_refused_download_once_and_still_fetch_the_next_delivery() {
    let (_temp, store, _, _) = setup(false);
    let (link, outer, sealed, _) = fixture_package();
    add_link(&store, &link);
    let first = another(&outer);
    let second = another(&outer);
    let next = another(&outer);
    let (result, asked) = check_with(&store, &link, |_, path| {
        if is_listing(path) {
            page(&[first.clone(), second.clone(), next.clone()], None, "3")
        } else if path.ends_with(&next.delivery_id) {
            reply(200, &sealed)
        } else {
            reply(403, br#"{"code":"delivery_refused"}"#)
        }
    });
    assert_eq!(asked.len(), 4, "{asked:?}");
    assert!(asked[3].ends_with(&next.delivery_id), "{asked:?}");
    // Two refused downloads, one line for the clinic, and not as a removed device.
    let said = issues(&result);
    assert_eq!(said.len(), 1, "{said:?}");
    assert_eq!(said[0].0, link.id);
    assert_ne!(said[0].1, "portal_device_removed");
    // The next one was downloaded and checked (and, past its pickup window, refused).
    assert_eq!((result.added, result.refused), (0, 1));
}

/// A device the portal removed can fetch nothing more (#128): the clinic's check ends at that
/// download, the later deliveries are not asked for, and it is said as a removed device.
#[test]
fn should_end_a_clinics_check_at_a_download_that_says_the_device_was_removed() {
    let (_temp, store, _, _) = setup(false);
    let (link, outer, sealed, _) = fixture_package();
    add_link(&store, &link);
    let first = another(&outer);
    let later = another(&outer);
    let (result, asked) = check_with(&store, &link, |_, path| {
        if is_listing(path) {
            page(&[first.clone(), later.clone()], None, "2")
        } else if path.ends_with(&first.delivery_id) {
            reply(403, br#"{"code":"device_removed"}"#)
        } else {
            reply(200, &sealed)
        }
    });
    assert_eq!(asked.len(), 2, "{asked:?}");
    assert!(asked[1].ends_with(&first.delivery_id), "{asked:?}");
    assert_eq!(issues(&result), vec![(link.id, "portal_device_removed")]);
    assert_eq!((result.added, result.refused), (0, 0));
    assert!(store.snapshot().unwrap().records.is_empty());
}

/// A portal that cannot be reached for three downloads in a row ends that clinic's check: the
/// fourth delivery is not asked for, and it is said once.
#[test]
fn should_stop_a_clinics_downloads_after_three_that_could_not_reach_the_portal() {
    let (_temp, store, _, _) = setup(false);
    let (link, outer, _, _) = fixture_package();
    add_link(&store, &link);
    let listed: Vec<wire::Outer> = (0..4).map(|_| another(&outer)).collect();
    let downloads = Mutex::new(Vec::new());
    let result = crate::portal_pickup::check_using(
        &store,
        store.portal_link_ticket(),
        &Script::new(vec![], vec![]),
        |l, _, path, _, _, _, _| {
            if l.id != link.id {
                return Ok(empty_page());
            }
            if is_listing(path) {
                return Ok(page(&listed, None, "4"));
            }
            downloads.lock().unwrap().push(path.to_owned());
            Err(portal_link::LinkError::Network)
        },
    )
    .unwrap();
    let downloads = downloads.into_inner().unwrap();
    assert_eq!(downloads.len(), 3, "{downloads:?}");
    for (asked, outer) in downloads.iter().zip(&listed) {
        assert!(asked.ends_with(&outer.delivery_id), "{downloads:?}");
    }
    let said = issues(&result);
    assert_eq!(said.len(), 1, "{said:?}");
    assert_eq!(said[0].0, link.id);
    assert_eq!((result.added, result.refused), (0, 0));
}

/// Reading aids are downloaded after the originals. An aid's download that says the device was
/// removed ends the clinic's check there; one that cannot reach the portal is said once, and the
/// next aid is still asked for.
#[test]
fn should_end_at_an_aid_download_saying_the_device_was_removed_and_go_past_an_unreachable_one() {
    let (_, outer, _, _) = fixture_package();
    let aid = || {
        let mut aid = another(&outer);
        aid.kind = Some(crate::reading_aid::KIND.to_owned());
        aid
    };
    for removed in [true, false] {
        let (_temp, store, _, _) = setup(false);
        let (link, _, _, _) = fixture_package();
        add_link(&store, &link);
        let (first, later) = (aid(), aid());
        let asked = Mutex::new(Vec::new());
        let result = crate::portal_pickup::check_using(
            &store,
            store.portal_link_ticket(),
            &Script::new(vec![], vec![]),
            |l, _, path, _, _, _, _| {
                if l.id != link.id {
                    return Ok(empty_page());
                }
                asked.lock().unwrap().push(path.to_owned());
                if is_listing(path) {
                    return Ok(page(&[first.clone(), later.clone()], None, "2"));
                }
                if path.ends_with(&first.delivery_id) {
                    return if removed {
                        Ok(reply(403, br#"{"code":"device_removed"}"#))
                    } else {
                        Err(portal_link::LinkError::Network)
                    };
                }
                Ok(reply(404, br#"{"code":"delivery_not_found"}"#))
            },
        )
        .unwrap();
        let asked = asked.into_inner().unwrap();
        let downloads: Vec<&String> = asked.iter().filter(|path| !is_listing(path)).collect();
        let said = issues(&result);
        if removed {
            assert_eq!(downloads.len(), 1, "{asked:?}");
            assert_eq!(said, vec![(link.id, "portal_device_removed")]);
        } else {
            assert_eq!(downloads.len(), 2, "{asked:?}");
            assert!(downloads[1].ends_with(&later.delivery_id), "{asked:?}");
            assert_eq!(said.len(), 1, "{said:?}");
            assert_eq!(said[0].0, link.id);
            assert_ne!(said[0].1, "portal_device_removed");
        }
        assert!(downloads[0].ends_with(&first.delivery_id), "{asked:?}");
        assert_eq!((result.added, result.refused), (0, 0));
        assert!(store.snapshot().unwrap().records.is_empty());
    }
}
