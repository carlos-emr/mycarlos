//! The two calls the Android periodic worker makes (part of #643, plan piece 2). The worker is a
//! cold process with no Tauri and no vault: Kotlin reads the wrap key from the Keystore
//! (`NoticeWrapKey`), sends HTTPS requests with the phone's own certificate checks, and shows the
//! notice. Everything with meaning is here, in Rust:
//!
//! 1. `prepare`: given the 32 wrap-key bytes, open the notice keys, read the kept state, and return
//!    the SIGNED requests of the Portals that are due (as JSON) at `now`. Nothing is sent.
//! 2. The worker sends each request (https only, no redirect, only the one header, at most
//!    `maxReply` bytes) and collects `{linkId, status, body, retryAfter}` per request (`status` 0 when
//!    it did not complete).
//! 3. `finish`: given those results and the SAME `now`, run `waiting_check::check_now` (the one entry
//!    point: backoff, a gone key wiped, announce once per unlock), keep the state, and say whether to
//!    show the notice, when to run next, and whether the Keystore item is to be removed.
//!
//! The notice keys and the state never leave Rust; the wrap key arrives as bytes and is wiped when
//! the call ends. No Tauri, no vault key, no device key: the only secrets here are the notice keys
//! the file already holds. Nothing here logs a value.
//!
//! Where it runs: the two functions are plain Rust (tested on any computer); the JNI entries
//! (`android_trust.rs`, Android only) and the Kotlin object `NoticeCheck` are thin shells over
//! `prepare_json` and `finish_json`. They live in the app's own library for now: loading it in a cold
//! worker process costs startup time and memory, which is the reason to move these two modules
//! (with `notice_key`, `waiting_check`, `tray_poller` and the signing in `portal_client`) into a
//! small library of their own later. Nothing in them depends on Tauri.
//!
//! PUSH PLUGS IN HERE: a push message is another reason to run the same worker once; see
//! `waiting_check` for what it may and may not carry. These two calls do not change.
#![cfg_attr(not(any(test, target_os = "android")), allow(dead_code))]

use crate::notice_key::{NoticeKeyEntry, NoticeKeys, SLOTS};
use crate::portal_client::waiting_request;
use crate::tray_poller::{reply_from, unlock_by, Conditions, Poller, Reply, WaitingPortal};
use crate::waiting_check::{self, FixedWrapKey};
use rand::{rngs::OsRng, RngCore};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::Path;
use std::time::Duration;
use uuid::Uuid;
use zeroize::Zeroize;

/// The most results `finish` reads (one per kept notice key), and the longest JSON it accepts: a
/// bigger input is not from our worker.
const MAX_RESULT_BYTES: usize = 64 * 1024;
/// A reply is read up to this many bytes (`portal_client`'s own cap); a longer body is a failure.
const MAX_BODY_BYTES: usize = 512;

/// One signed request the worker is to send.
#[cfg_attr(test, derive(Debug))]
#[derive(Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub(crate) struct WireRequest {
    pub(crate) link_id: Uuid,
    pub(crate) url: String,
    pub(crate) method: &'static str,
    /// The one header to send, with `assertion` as its value.
    pub(crate) header: &'static str,
    pub(crate) assertion: String,
    /// The JSON body (UTF-8), sent as it is.
    pub(crate) body: String,
    /// Read at most this many bytes of the reply.
    pub(crate) max_reply: usize,
}
redact_debug!(WireRequest);

/// What `prepare` returns.
#[cfg_attr(test, derive(Debug))]
#[derive(Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Prepared {
    /// The time the worker passes back to `finish` unchanged (seconds since the Unix epoch).
    pub(crate) now: u64,
    pub(crate) requests: Vec<WireRequest>,
}
redact_debug!(Prepared);

/// What the worker saw for one request.
#[cfg_attr(test, derive(Debug))]
#[derive(Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub(crate) struct WireResult {
    pub(crate) link_id: Uuid,
    /// The HTTP status; 0 when the request did not complete.
    pub(crate) status: u16,
    pub(crate) body: String,
    pub(crate) retry_after: Option<u64>,
}
redact_debug!(WireResult);

/// What `finish` returns.
#[derive(Debug, Serialize, PartialEq, Eq, Default)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Finished {
    /// Show the one fixed notice now (once per unlock).
    pub(crate) announce: bool,
    /// Something is waiting, as of the last answers.
    pub(crate) waiting: bool,
    /// The date to unlock by (`YYYY-MM-DD`, the phone's own day), when a Portal named an expiry.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) unlock_by: Option<String>,
    pub(crate) asked: usize,
    /// Notice keys wiped because their Portal no longer knows them.
    pub(crate) gone: usize,
    /// When to run next (seconds since the Unix epoch), or `None` when nothing is kept to ask.
    pub(crate) next_due_secs: Option<u64>,
    /// Every notice key is gone: the worker removes the wrap key's Keystore item and stops.
    pub(crate) wrap_key_gone: bool,
    /// The call could not complete (the key does not open, the results are not ours): nothing was
    /// asked or changed, and the worker simply tries again at its next run.
    pub(crate) failed: bool,
}

/// The Portals due at `now`, as signed requests. Nothing is sent. A worker that must not run
/// (`may_run` false: the app is in front of the patient or the vault is open) gets none, and
/// nothing is kept.
pub(crate) fn prepare(dir: &Path, wrap_key: [u8; 32], now_secs: u64, may_run: bool) -> Prepared {
    let none = Prepared {
        now: now_secs,
        requests: Vec::new(),
    };
    if !may_run {
        return none;
    }
    let store = FixedWrapKey::new(wrap_key);
    let keys = NoticeKeys::new(dir, FixedWrapKey::new(wrap_key));
    let Ok(entries) = keys.entries() else {
        return none;
    };
    let now = Duration::from_secs(now_secs);
    let state = waiting_check::load(dir, &store);
    let poller = Poller::from_state(&state, now);
    let requests = poller
        .due(now, &entries)
        .into_iter()
        .filter_map(|entry| {
            let request = waiting_request(entry, "POST").ok()?;
            Some(WireRequest {
                link_id: entry.link_id,
                url: request.endpoint.to_string(),
                method: request.method,
                header: request.header,
                assertion: request.assertion,
                body: String::from_utf8(request.body).ok()?,
                max_reply: request.max_reply,
            })
        })
        .collect();
    Prepared {
        now: now_secs,
        requests,
    }
}

/// The answers the worker collected, as the poller's Portal: a Portal with no result (the request
/// could not be built or never completed) is a failure, which backs off.
struct Results(HashMap<Uuid, Reply>);

impl WaitingPortal for Results {
    fn ask(&self, entry: &NoticeKeyEntry) -> Reply {
        self.0.get(&entry.link_id).copied().unwrap_or(Reply::Failed)
    }
}

/// How one result reads: status 0, or a body past the cap, is a failure; anything else is read as the
/// desktop reads it (`tray_poller::reply_from`).
fn reply_of(result: &WireResult) -> Reply {
    if result.status == 0 || result.body.len() > MAX_BODY_BYTES {
        return Reply::Failed;
    }
    reply_from(result.status, result.body.as_bytes(), result.retry_after)
}

/// Settles what the worker collected. `now_secs` is the one `prepare` returned.
pub(crate) fn finish(
    dir: &Path,
    wrap_key: [u8; 32],
    now_secs: u64,
    may_run: bool,
    results: &[WireResult],
    jitter: &mut dyn FnMut() -> f64,
) -> Finished {
    let store = FixedWrapKey::new(wrap_key);
    let keys = NoticeKeys::new(dir, FixedWrapKey::new(wrap_key));
    let now = Duration::from_secs(now_secs);
    let mut state = waiting_check::load(dir, &store);
    let portal = Results(
        results
            .iter()
            .take(SLOTS)
            .map(|result| (result.link_id, reply_of(result)))
            .collect(),
    );
    let conditions = Conditions {
        in_tray: true,
        window_hidden: may_run,
        locked: may_run,
        wanted: true,
    };
    let checked = waiting_check::check_now(now, &mut state, conditions, &keys, &portal, jitter);
    if may_run && waiting_check::save(dir, &store, &state).is_err() {
        // The state could not be kept (no key to seal with): the run is not reported as a success,
        // and the next one starts from what was kept before.
        return Finished {
            failed: true,
            ..Finished::default()
        };
    }
    Finished {
        announce: checked.tick.announce,
        waiting: checked.waiting,
        unlock_by: checked
            .until
            .and_then(|until| unlock_by(until, now_secs, &chrono::Local))
            .map(|by| by.format("%Y-%m-%d").to_string()),
        asked: checked.tick.asked,
        gone: checked.tick.gone,
        next_due_secs: checked
            .next_due
            .map(|due| now_secs.saturating_add(due.as_secs())),
        wrap_key_gone: keys.store().wrap_key_gone(),
        failed: false,
    }
}

/// A unit in `[-1.0, 1.0]` from the system's random source, for each schedule's jitter.
fn random_unit() -> f64 {
    f64::from(OsRng.next_u32()) / f64::from(u32::MAX) * 2.0 - 1.0
}

/// The wrap key as 32 bytes, or `None` for anything else. The slice the worker passed is wiped by
/// the caller; this copy is wiped by the callers below when they are done.
fn key_of(bytes: &[u8]) -> Option<[u8; 32]> {
    <[u8; 32]>::try_from(bytes).ok()
}

/// The JNI entry's body for `prepare`: the JSON of `Prepared`, or of nothing to send when the input is
/// not ours. Never fails.
pub(crate) fn prepare_json(dir: &str, wrap_key: &[u8], now_secs: i64, may_run: bool) -> String {
    let prepared = match (key_of(wrap_key), u64::try_from(now_secs)) {
        (Some(mut key), Ok(now)) => {
            let prepared = prepare(Path::new(dir), key, now, may_run);
            key.zeroize();
            prepared
        }
        _ => Prepared {
            now: u64::try_from(now_secs).unwrap_or(0),
            requests: Vec::new(),
        },
    };
    serde_json::to_string(&prepared).unwrap_or_else(|_| r#"{"now":0,"requests":[]}"#.to_owned())
}

/// The JNI entry's body for `finish`: the JSON of `Finished`; `failed` when the input is not ours.
pub(crate) fn finish_json(
    dir: &str,
    wrap_key: &[u8],
    now_secs: i64,
    may_run: bool,
    results_json: &str,
) -> String {
    let failed = || Finished {
        failed: true,
        ..Finished::default()
    };
    let finished = match (key_of(wrap_key), u64::try_from(now_secs)) {
        (Some(mut key), Ok(now)) if results_json.len() <= MAX_RESULT_BYTES => {
            let finished = match serde_json::from_str::<Vec<WireResult>>(results_json) {
                Ok(results) => finish(
                    Path::new(dir),
                    key,
                    now,
                    may_run,
                    &results,
                    &mut random_unit,
                ),
                Err(_) => failed(),
            };
            key.zeroize();
            finished
        }
        _ => failed(),
    };
    serde_json::to_string(&finished).unwrap_or_else(|_| r#"{"failed":true}"#.to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tray_poller::{backoff, INTERVAL};

    const ORIGIN: &str = "https://portal.example.invalid";
    const KEY: [u8; 32] = [5; 32];
    const T0: u64 = 1_800_000_000;

    fn uuid(n: u128) -> Uuid {
        Uuid::from_u128(0xFAC0_0000_0000_4000_8000_0000_0000_0000 + n)
    }

    /// The notice keys of `count` Portals, sealed with `KEY`, in a fresh folder.
    fn keys(count: u128) -> tempfile::TempDir {
        let temp = tempfile::tempdir().unwrap();
        let keys = NoticeKeys::new(temp.path(), FixedWrapKey::new(KEY));
        for n in 0..count {
            keys.make_for(uuid(1), uuid(10 + n), ORIGIN).unwrap();
        }
        temp
    }

    fn unit_zero() -> f64 {
        0.0
    }

    /// What a worker collects for `prepared`, with one `(status, body)` per request.
    fn collected(prepared: &Prepared, answers: &[(u16, &str)]) -> Vec<WireResult> {
        prepared
            .requests
            .iter()
            .zip(answers)
            .map(|(request, (status, body))| WireResult {
                link_id: request.link_id,
                status: *status,
                body: (*body).to_owned(),
                retry_after: None,
            })
            .collect()
    }

    #[test]
    fn prepare_signs_one_request_per_portal_that_is_due_and_sends_nothing() {
        let temp = keys(2);
        let prepared = prepare(temp.path(), KEY, T0, true);
        assert_eq!(prepared.now, T0);
        assert_eq!(prepared.requests.len(), 2);
        for request in &prepared.requests {
            assert_eq!(request.method, "POST");
            assert_eq!(request.header, "X-MyCarlos-Waiting-Assertion");
            assert_eq!(request.max_reply, 512);
            assert!(request.url.starts_with(ORIGIN), "{}", request.url);
            assert!(request.assertion.contains('.'));
            assert!(request.body.contains("key_id"));
        }
        // The JSON a Kotlin worker reads: camelCase names, nothing else.
        let json: serde_json::Value = serde_json::from_str(&prepare_json(
            temp.path().to_str().unwrap(),
            &KEY,
            T0 as i64,
            true,
        ))
        .unwrap();
        assert_eq!(json["requests"].as_array().unwrap().len(), 2);
        let mut names: Vec<&str> = json["requests"][0]
            .as_object()
            .unwrap()
            .keys()
            .map(String::as_str)
            .collect();
        names.sort_unstable();
        assert_eq!(
            names,
            [
                "assertion",
                "body",
                "header",
                "linkId",
                "maxReply",
                "method",
                "url"
            ]
        );
    }

    #[test]
    fn a_worker_that_may_not_run_gets_nothing_and_keeps_nothing() {
        let temp = keys(1);
        assert!(prepare(temp.path(), KEY, T0, false).requests.is_empty());
        let finished = finish(temp.path(), KEY, T0, false, &[], &mut unit_zero);
        assert_eq!(finished.asked, 0);
        assert!(!finished.announce && !finished.failed);
        assert!(!temp.path().join(waiting_check::FILE_NAME).exists());
    }

    #[test]
    fn a_waiting_answer_announces_once_across_two_cold_workers_and_the_next_run_is_an_interval_away(
    ) {
        let temp = keys(1);
        let prepared = prepare(temp.path(), KEY, T0, true);
        let results = collected(&prepared, &[(200, r#"{"waiting":true}"#)]);
        let first = finish(
            temp.path(),
            KEY,
            prepared.now,
            true,
            &results,
            &mut unit_zero,
        );
        assert!(first.announce && first.waiting);
        assert_eq!(first.next_due_secs, Some(T0 + INTERVAL.as_secs()));
        // Not due yet: a worker that wakes early asks nothing.
        assert!(prepare(temp.path(), KEY, T0 + 60, true).requests.is_empty());
        // An interval later: asked again, still waiting, not announced again.
        let later = T0 + INTERVAL.as_secs();
        let prepared = prepare(temp.path(), KEY, later, true);
        assert_eq!(prepared.requests.len(), 1);
        let results = collected(&prepared, &[(200, r#"{"waiting":true}"#)]);
        let second = finish(
            temp.path(),
            KEY,
            prepared.now,
            true,
            &results,
            &mut unit_zero,
        );
        assert!(second.waiting && !second.announce);
        // Neither Portal answer named an expiry (an older Portal): no date, and no field for one.
        assert_eq!(second.unlock_by, None);
        assert!(!serde_json::to_string(&second).unwrap().contains("unlockBy"));
    }

    #[test]
    fn an_expiry_reaches_the_worker_as_the_date_to_unlock_by() {
        let temp = keys(1);
        let prepared = prepare(temp.path(), KEY, T0, true);
        let expires_at = T0 + 10 * 86_400;
        let body = format!(r#"{{"waiting": true,"expires_at":{expires_at}}}"#);
        let results = collected(&prepared, &[(200, &body)]);
        let finished = finish(
            temp.path(),
            KEY,
            prepared.now,
            true,
            &results,
            &mut unit_zero,
        );
        let expected = unlock_by(expires_at, T0, &chrono::Local)
            .unwrap()
            .format("%Y-%m-%d")
            .to_string();
        assert!(finished.announce);
        assert_eq!(finished.unlock_by.as_deref(), Some(expected.as_str()));
        let json = serde_json::to_value(&finished).unwrap();
        assert_eq!(json["unlockBy"], expected);
    }

    #[test]
    fn nothing_waiting_a_refusal_to_wait_and_a_broken_answer_each_read_as_the_desktop_reads_them() {
        let temp = keys(3);
        let prepared = prepare(temp.path(), KEY, T0, true);
        let results = collected(
            &prepared,
            &[
                (200, r#"{"waiting":false}"#),
                (429, ""),
                (200, r#"{"waiting":"yes"}"#),
            ],
        );
        let finished = finish(
            temp.path(),
            KEY,
            prepared.now,
            true,
            &results,
            &mut unit_zero,
        );
        assert!(!finished.announce && !finished.waiting);
        assert_eq!(finished.asked, 3);
        // The failure backs off the most, the nothing answer the least: the earliest is a floor wait.
        assert_eq!(finished.next_due_secs, Some(T0 + 120));
    }

    #[test]
    fn a_portal_that_does_not_know_the_key_wipes_it_and_the_last_one_asks_for_the_keystore_item_to_go(
    ) {
        let temp = keys(1);
        let prepared = prepare(temp.path(), KEY, T0, true);
        let results = collected(&prepared, &[(404, "")]);
        let finished = finish(
            temp.path(),
            KEY,
            prepared.now,
            true,
            &results,
            &mut unit_zero,
        );
        assert_eq!(finished.gone, 1);
        assert!(
            finished.wrap_key_gone,
            "the last notice key went: remove the Keystore item"
        );
        assert_eq!(finished.next_due_secs, None);
        // The key file is sealed empty without the wrap key (the Keystore item the worker now removes):
        // opened with the old key it holds no usable key, as "damaged" or as nothing, never as a key.
        let keys = NoticeKeys::new(temp.path(), FixedWrapKey::new(KEY));
        assert!(keys.entries().map_or(true, |entries| entries.is_empty()));
        // Nothing is asked after that.
        assert!(prepare(temp.path(), KEY, T0 + 10_000, true)
            .requests
            .is_empty());
    }

    #[test]
    fn a_request_that_never_completed_backs_off_and_a_missing_result_is_a_failure_too() {
        let temp = keys(2);
        let prepared = prepare(temp.path(), KEY, T0, true);
        // One result of status 0 (the connection failed), none at all for the other.
        let results = vec![WireResult {
            link_id: prepared.requests[0].link_id,
            status: 0,
            body: String::new(),
            retry_after: None,
        }];
        let finished = finish(
            temp.path(),
            KEY,
            prepared.now,
            true,
            &results,
            &mut unit_zero,
        );
        assert_eq!(finished.asked, 2);
        assert_eq!(finished.next_due_secs, Some(T0 + backoff(1).as_secs()));
        // A body past the reply cap is a failure, not a "waiting".
        let temp = keys(1);
        let prepared = prepare(temp.path(), KEY, T0, true);
        let long = format!(r#"{{"waiting":true,"pad":"{}"}}"#, "x".repeat(600));
        let results = collected(&prepared, &[(200, long.as_str())]);
        let finished = finish(
            temp.path(),
            KEY,
            prepared.now,
            true,
            &results,
            &mut unit_zero,
        );
        assert!(!finished.announce);
        assert_eq!(finished.next_due_secs, Some(T0 + backoff(1).as_secs()));
    }

    #[test]
    fn the_json_entries_never_fail_and_refuse_what_is_not_theirs() {
        let temp = keys(1);
        let dir = temp.path().to_str().unwrap();
        // A wrap key that is not 32 bytes, a negative time: nothing to send.
        for bad in [&KEY[..31], &[][..]] {
            let json: serde_json::Value =
                serde_json::from_str(&prepare_json(dir, bad, T0 as i64, true)).unwrap();
            assert!(json["requests"].as_array().unwrap().is_empty());
        }
        let json: serde_json::Value =
            serde_json::from_str(&prepare_json(dir, &KEY, -1, true)).unwrap();
        assert!(json["requests"].as_array().unwrap().is_empty());
        // A wrong key opens nothing: no keys, nothing to send.
        let json: serde_json::Value =
            serde_json::from_str(&prepare_json(dir, &[9; 32], T0 as i64, true)).unwrap();
        assert!(json["requests"].as_array().unwrap().is_empty());
        // `finish` reports `failed` for input that is not ours, and changes nothing.
        for (key, text) in [
            (&KEY[..], "not json"),
            (&KEY[..], r#"[{"linkId":"x"}]"#),
            (
                &KEY[..],
                r#"[{"linkId":"00000000-0000-4000-8000-000000000000","status":200,"body":"","retryAfter":null,"extra":1}]"#,
            ),
            (&KEY[..31], "[]"),
        ] {
            let json: serde_json::Value =
                serde_json::from_str(&finish_json(dir, key, T0 as i64, true, text)).unwrap();
            assert_eq!(json["failed"], true, "{text}");
        }
        let huge = format!("[{}]", " ".repeat(MAX_RESULT_BYTES + 1));
        let json: serde_json::Value =
            serde_json::from_str(&finish_json(dir, &KEY, T0 as i64, true, &huge)).unwrap();
        assert_eq!(json["failed"], true);
        assert!(!temp.path().join(waiting_check::FILE_NAME).exists());
    }

    #[test]
    fn the_whole_round_trip_through_json_is_what_the_kotlin_worker_does() {
        let temp = keys(1);
        let dir = temp.path().to_str().unwrap();
        let prepared: serde_json::Value =
            serde_json::from_str(&prepare_json(dir, &KEY, T0 as i64, true)).unwrap();
        let link = prepared["requests"][0]["linkId"].as_str().unwrap();
        let results = format!(
            r#"[{{"linkId":"{link}","status":200,"body":"{{\"waiting\":true}}","retryAfter":null}}]"#
        );
        let finished: serde_json::Value = serde_json::from_str(&finish_json(
            dir,
            &KEY,
            prepared["now"].as_i64().unwrap(),
            true,
            &results,
        ))
        .unwrap();
        assert_eq!(finished["announce"], true);
        assert_eq!(finished["waiting"], true);
        assert_eq!(finished["wrapKeyGone"], false);
        assert_eq!(finished["failed"], false);
    }

    #[test]
    fn a_forged_answer_for_a_portal_never_asked_is_ignored_and_an_over_long_one_is_not_a_waiting() {
        let temp = keys(2);
        let prepared = prepare(temp.path(), KEY, T0, true);
        let long = format!(
            r#"{{"waiting":true,"pad":"{}"}}"#,
            "x".repeat(MAX_BODY_BYTES)
        );
        let results = vec![
            // A forged answer for a link this device never asked: ignored.
            WireResult {
                link_id: uuid(999),
                status: 200,
                body: r#"{"waiting":true}"#.to_owned(),
                retry_after: None,
            },
            // A real "waiting" body that is over the reply cap: a failure, never a "waiting".
            WireResult {
                link_id: prepared.requests[0].link_id,
                status: 200,
                body: long,
                retry_after: None,
            },
            // Nothing for the second one.
        ];
        let finished = finish(
            temp.path(),
            KEY,
            prepared.now,
            true,
            &results,
            &mut unit_zero,
        );
        assert!(!finished.announce && !finished.waiting, "{finished:?}");
        assert_eq!(finished.asked, 2);
        assert_eq!(finished.gone, 0);
        // Both back off by one doubling: the first retry is not far away.
        assert_eq!(finished.next_due_secs, Some(T0 + backoff(1).as_secs()));
    }

    #[test]
    fn the_kept_state_is_one_fixed_size_and_shows_no_link_the_worker_reply_carries_none() {
        let temp = keys(1);
        let prepared = prepare(temp.path(), KEY, T0, true);
        let link = prepared.requests[0].link_id;
        let results = collected(&prepared, &[(200, r#"{"waiting":false}"#)]);
        let finished = finish(
            temp.path(),
            KEY,
            prepared.now,
            true,
            &results,
            &mut unit_zero,
        );
        let file = temp.path().join(waiting_check::FILE_NAME);
        assert_eq!(
            std::fs::metadata(&file).unwrap().len(),
            waiting_check::FILE_BYTES as u64
        );
        let bytes = std::fs::read(&file).unwrap();
        assert!(!bytes
            .windows(16)
            .any(|window| window == link.as_bytes().as_slice()));
        assert!(!bytes
            .windows(8)
            .any(|window| window == b"link_id\"".as_slice()));
        // What goes back to Kotlin names no Portal, no key and no link.
        let reply = serde_json::to_string(&finished).unwrap();
        assert!(!reply.contains(&link.to_string()), "{reply}");
        assert!(
            !reply.contains("key_id") && !reply.contains("https://"),
            "{reply}"
        );
        // And what Kotlin gets to send is only what the transport needs.
        let request = serde_json::to_string(&prepared).unwrap();
        assert!(
            !request.contains("signing") && !request.contains("secret"),
            "{request}"
        );
    }
}
