//! The in-process signed-PDF check that phones use (#654): the verdicts and refusal reasons must be the helper's, and
//! the bounds (size, time, panic, cancel) must hold. FAKE documents only (the pinned fixture's).

use super::*;
use base64::{engine::general_purpose::STANDARD, Engine};
use std::time::Duration;

const FIXTURE: &[u8] = include_bytes!("../../tests/fixtures/mycarlos-signed-pdf-fixtures.json");

fn fixture() -> serde_json::Value {
    serde_json::from_slice(FIXTURE).unwrap()
}

fn pins(kid: &str) -> Vec<PinnedLink> {
    let fixture = fixture();
    let link = &fixture["link"];
    vec![PinnedLink {
        clinic_id: link["clinic_id"].as_str().unwrap().to_owned(),
        recipient_id: link["recipient_id"].as_str().unwrap().to_owned(),
        signer_kids: vec![kid.to_owned()],
    }]
}

fn right_pins() -> Vec<PinnedLink> {
    pins(fixture()["link"]["signer_kid"].as_str().unwrap())
}

fn document(name: &str) -> (Vec<u8>, String, String) {
    let fixture = fixture();
    let found = fixture["documents"]
        .as_array()
        .unwrap()
        .iter()
        .find(|d| d["name"] == name)
        .unwrap_or_else(|| panic!("no fixture document {name}"));
    (
        STANDARD.decode(found["pdf_b64"].as_str().unwrap()).unwrap(),
        found["password"].as_str().unwrap_or("").to_owned(),
        found["expect"].as_str().unwrap().to_owned(),
    )
}

fn run(pdf: &[u8], password: &str, links: &[PinnedLink]) -> Result<Verdict, Failure> {
    // Every call gets a flag of its own: these tests run in parallel and must not see each other's check.
    let own: &'static std::sync::atomic::AtomicBool =
        Box::leak(Box::new(std::sync::atomic::AtomicBool::new(false)));
    verify_in_process(
        pdf,
        password,
        links,
        &|| false,
        Duration::from_secs(30),
        own,
        None,
    )
}

#[test]
fn should_give_the_helpers_verdict_for_every_fixture_when_checked_in_process() {
    // The same documents, the same pins and the same password as the helper's own complete-check test; the in-process runner
    // adds the thread and the bounds around `verify_with`, so every fixture must end as the fixture says.
    let fixture = fixture();
    let links = right_pins();
    for item in fixture["documents"].as_array().unwrap() {
        let (pdf, password, expect) = document(item["name"].as_str().unwrap());
        let code = match run(&pdf, &password, &links) {
            Ok(Verdict::Verified { .. }) => "verified".to_owned(),
            Ok(Verdict::SignedNotMatched { .. }) => "signed_not_matched".to_owned(),
            Err(Failure::Refused(refusal)) => serde_json::to_value(refusal)
                .unwrap()
                .as_str()
                .unwrap()
                .to_owned(),
            Err(other) => panic!("{}: unexpected failure {other:?}", item["name"]),
        };
        assert_eq!(code, expect, "{}", item["name"]);
    }
}

#[test]
fn should_verify_the_carlos_signed_pdf_for_the_linked_recipient() {
    let (pdf, password, _) = document("signed-send-to-mycarlos.pdf");
    let Ok(Verdict::Verified { kid, manifest }) = run(&pdf, &password, &right_pins()) else {
        panic!("the good document must verify in process");
    };
    assert_eq!(kid, fixture()["link"]["signer_kid"].as_str().unwrap());
    assert_eq!(
        manifest.recipient_id.as_deref(),
        fixture()["link"]["recipient_id"].as_str()
    );
}

#[test]
fn should_refuse_a_tampered_pdf_as_a_bad_signature() {
    let (pdf, password, _) = document("refuse-byte-flipped.pdf");
    assert!(matches!(
        run(&pdf, &password, &right_pins()),
        Err(Failure::Refused(Refusal::BadSignature))
    ));
    // Any other single changed byte inside the signed range is refused too, and never read as signed.
    let (good, password, _) = document("signed-send-to-mycarlos.pdf");
    let mut changed = good.clone();
    changed[40] ^= 1;
    assert!(matches!(
        run(&changed, &password, &right_pins()),
        Err(Failure::Refused(_))
    ));
}

#[test]
fn should_refuse_a_wrong_key_as_an_unknown_signer_before_the_manifest_is_read() {
    let (pdf, password, _) = document("signed-send-to-mycarlos.pdf");
    let other = pins("AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA");
    assert!(matches!(
        run(&pdf, &password, &other),
        Err(Failure::Refused(Refusal::UnknownSigner))
    ));
    // The stage that parses PDF objects is never reached for a key that is not pinned.
    let reached = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
    let flag = reached.clone();
    static BUSY: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
    let result = run_bounded(
        &pdf,
        &password,
        &other,
        &|| false,
        Duration::from_secs(30),
        &BUSY,
        None,
        move |pdf, stage, password| {
            if stage == 1 {
                flag.store(true, std::sync::atomic::Ordering::SeqCst);
            }
            match stage {
                0 => preflight(pdf)
                    .map(|layout| Report {
                        layout,
                        manifest: None,
                    })
                    .map_err(Failure::Refused),
                _ => extract(pdf, password).map_err(Failure::Refused),
            }
        },
    );
    assert!(matches!(
        result,
        Err(Failure::Refused(Refusal::UnknownSigner))
    ));
    assert!(
        !reached.load(std::sync::atomic::Ordering::SeqCst),
        "extract must not run for an unpinned signer"
    );
}

#[test]
fn should_not_match_a_person_when_the_signed_pdf_has_no_manifest() {
    let (pdf, password, _) = document("signed-no-manifest.pdf");
    assert!(matches!(
        run(&pdf, &password, &right_pins()),
        Ok(Verdict::SignedNotMatched { manifest: None, .. })
    ));
}

#[test]
fn should_refuse_an_encrypted_pdf_when_no_password_is_given() {
    let (pdf, _password, _) = document("signed-email-encrypted.pdf");
    assert!(matches!(
        run(&pdf, "", &right_pins()),
        Err(Failure::Refused(_))
    ));
}

#[test]
fn should_refuse_a_file_that_is_too_large_before_anything_is_parsed() {
    let big = vec![0_u8; IN_PROCESS_MAX_PDF_BYTES + 1];
    assert!(matches!(
        run(&big, "", &right_pins()),
        Err(Failure::TooLarge)
    ));
}

#[test]
fn should_give_up_when_a_stage_runs_past_the_time_limit() {
    let (pdf, password, _) = document("signed-send-to-mycarlos.pdf");
    let started = std::time::Instant::now();
    static BUSY: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
    let result = run_bounded(
        &pdf,
        &password,
        &right_pins(),
        &|| false,
        Duration::from_millis(150),
        &BUSY,
        None,
        |_pdf, _stage, _password| {
            std::thread::sleep(Duration::from_secs(5));
            Err(Failure::HelperFailed)
        },
    );
    assert!(matches!(result, Err(Failure::HelperFailed)));
    assert!(
        started.elapsed() < Duration::from_secs(3),
        "must return at the limit, not when the stage ends"
    );
}

#[test]
fn should_turn_a_panic_into_a_failed_check_not_a_verdict() {
    let (pdf, password, _) = document("signed-send-to-mycarlos.pdf");
    static BUSY: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
    let result = run_bounded(
        &pdf,
        &password,
        &right_pins(),
        &|| false,
        Duration::from_secs(30),
        &BUSY,
        None,
        |_pdf, _stage, _password| panic!("a reader bug on a hostile file"),
    );
    assert!(matches!(result, Err(Failure::HelperFailed)));
}

#[test]
fn should_stop_when_the_caller_cancels() {
    let (pdf, password, _) = document("signed-send-to-mycarlos.pdf");
    static BUSY: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
    let result = run_bounded(
        &pdf,
        &password,
        &right_pins(),
        &|| true,
        Duration::from_secs(30),
        &BUSY,
        None,
        |_pdf, _stage, _password| Err(Failure::HelperFailed),
    );
    assert!(matches!(result, Err(Failure::Cancelled)));
    let slow = run_bounded(
        &pdf,
        &password,
        &right_pins(),
        &{
            let started = std::time::Instant::now();
            move || started.elapsed() > Duration::from_millis(100)
        },
        Duration::from_secs(30),
        &BUSY,
        None,
        |_pdf, _stage, _password| {
            std::thread::sleep(Duration::from_secs(3));
            Err(Failure::HelperFailed)
        },
    );
    assert!(matches!(slow, Err(Failure::Cancelled)));
}

#[test]
fn should_start_no_second_check_while_one_that_ran_out_of_time_is_still_running() {
    use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
    use std::sync::Arc;
    static BUSY: AtomicBool = AtomicBool::new(false);
    let (pdf, password, _) = document("signed-send-to-mycarlos.pdf");
    let started = Arc::new(AtomicUsize::new(0));
    let count = |started: &Arc<AtomicUsize>| {
        let started = Arc::clone(started);
        move |_pdf: &[u8], _stage: u8, _password: &str| -> Result<Report, Failure> {
            started.fetch_add(1, Ordering::SeqCst);
            std::thread::sleep(Duration::from_millis(600));
            Err(Failure::HelperFailed)
        }
    };
    // The first check runs out of time while its thread is still inside the stage.
    let first = run_bounded(
        &pdf,
        &password,
        &right_pins(),
        &|| false,
        Duration::from_millis(100),
        &BUSY,
        None,
        count(&started),
    );
    assert!(matches!(first, Err(Failure::HelperFailed)));
    // A pickup that comes while that thread lives starts nothing and decides nothing.
    let second = run_bounded(
        &pdf,
        &password,
        &right_pins(),
        &|| false,
        Duration::from_secs(30),
        &BUSY,
        None,
        count(&started),
    );
    assert!(matches!(second, Err(Failure::HelperFailed)));
    assert_eq!(started.load(Ordering::SeqCst), 1);
    // Once the thread has ended, the next check runs.
    let waited = std::time::Instant::now();
    while BUSY.load(Ordering::SeqCst) {
        assert!(
            waited.elapsed() < Duration::from_secs(10),
            "the slot was never freed"
        );
        std::thread::sleep(Duration::from_millis(20));
    }
    let third = run_bounded(
        &pdf,
        &password,
        &right_pins(),
        &|| false,
        Duration::from_secs(30),
        &BUSY,
        None,
        count(&started),
    );
    assert!(matches!(third, Err(Failure::HelperFailed)));
    assert_eq!(started.load(Ordering::SeqCst), 2);
}

#[test]
fn should_free_the_slot_after_a_check_that_panicked() {
    use std::sync::atomic::{AtomicBool, Ordering};
    static BUSY: AtomicBool = AtomicBool::new(false);
    let (pdf, password, _) = document("signed-send-to-mycarlos.pdf");
    let result = run_bounded(
        &pdf,
        &password,
        &right_pins(),
        &|| false,
        Duration::from_secs(30),
        &BUSY,
        None,
        |_pdf, _stage, _password| panic!("a reader bug on a hostile file"),
    );
    assert!(matches!(result, Err(Failure::HelperFailed)));
    assert!(!BUSY.load(Ordering::SeqCst));
}

/// A finish step that counts how often it ran.
fn counting_finish(
    done: &std::sync::Arc<std::sync::atomic::AtomicUsize>,
) -> Option<super::Finished> {
    let done = std::sync::Arc::clone(done);
    Some(Box::new(move || {
        done.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
    }))
}

#[test]
fn should_run_the_finish_step_once_for_a_check_that_answers_and_for_every_early_return() {
    use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
    use std::sync::Arc;
    static BUSY: AtomicBool = AtomicBool::new(false);
    let (pdf, password, _) = document("signed-send-to-mycarlos.pdf");
    let done = Arc::new(AtomicUsize::new(0));
    // A check that answers.
    let answered = run_bounded(
        &pdf,
        &password,
        &right_pins(),
        &|| false,
        Duration::from_secs(30),
        &BUSY,
        counting_finish(&done),
        |_pdf, _stage, _password| Err(Failure::HelperFailed),
    );
    assert!(matches!(answered, Err(Failure::HelperFailed)));
    assert_eq!(done.load(Ordering::SeqCst), 1);
    // Cancelled before it starts.
    let cancelled = run_bounded(
        &pdf,
        &password,
        &right_pins(),
        &|| true,
        Duration::from_secs(30),
        &BUSY,
        counting_finish(&done),
        |_pdf, _stage, _password| Err(Failure::HelperFailed),
    );
    assert!(matches!(cancelled, Err(Failure::Cancelled)));
    assert_eq!(done.load(Ordering::SeqCst), 2);
    // Too large to be read.
    let huge = vec![0u8; IN_PROCESS_MAX_PDF_BYTES + 1];
    let too_large = run_bounded(
        &huge,
        &password,
        &right_pins(),
        &|| false,
        Duration::from_secs(30),
        &BUSY,
        counting_finish(&done),
        |_pdf, _stage, _password| Err(Failure::HelperFailed),
    );
    assert!(matches!(too_large, Err(Failure::TooLarge)));
    assert_eq!(done.load(Ordering::SeqCst), 3);
    // Another check holds the slot: this call decides nothing, and it must not free a slot it never took.
    BUSY.store(true, Ordering::SeqCst);
    let busy = run_bounded(
        &pdf,
        &password,
        &right_pins(),
        &|| false,
        Duration::from_secs(30),
        &BUSY,
        counting_finish(&done),
        |_pdf, _stage, _password| Err(Failure::HelperFailed),
    );
    assert!(matches!(busy, Err(Failure::HelperFailed)));
    assert_eq!(done.load(Ordering::SeqCst), 4);
    assert!(BUSY.load(Ordering::SeqCst));
    BUSY.store(false, Ordering::SeqCst);
}

#[test]
fn should_run_the_finish_step_of_a_check_that_ran_out_of_time_only_when_its_thread_ends() {
    use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
    use std::sync::Arc;
    static BUSY: AtomicBool = AtomicBool::new(false);
    let (pdf, password, _) = document("signed-send-to-mycarlos.pdf");
    let done = Arc::new(AtomicUsize::new(0));
    let result = run_bounded(
        &pdf,
        &password,
        &right_pins(),
        &|| false,
        Duration::from_millis(100),
        &BUSY,
        counting_finish(&done),
        |_pdf, _stage, _password| {
            std::thread::sleep(Duration::from_millis(600));
            Err(Failure::HelperFailed)
        },
    );
    assert!(matches!(result, Err(Failure::HelperFailed)));
    // The caller gave up waiting, but the check is still inside the reader: the marker must stay.
    assert_eq!(done.load(Ordering::SeqCst), 0);
    let waited = std::time::Instant::now();
    // The finish step runs first and the slot is freed right after it.
    while done.load(Ordering::SeqCst) == 0 || BUSY.load(Ordering::SeqCst) {
        assert!(
            waited.elapsed() < Duration::from_secs(10),
            "the finish step never ran"
        );
        std::thread::sleep(Duration::from_millis(20));
    }
    assert_eq!(done.load(Ordering::SeqCst), 1);
    assert!(!BUSY.load(Ordering::SeqCst));
}
