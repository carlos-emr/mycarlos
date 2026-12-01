//! `check_now`: the ONE entry point of the "is anything waiting?" check, for a process that does not
//! stay alive between checks (the Android worker, #643). It asks each linked Portal with its notice
//! key alone, applies the backoff, wipes a key the Portal says is gone, and says whether the patient
//! is to be told: nothing about a clinic, a person or a document is carried, in or out.
//!
//! The desktop tray runs the same logic (`tray_poller::Poller`) in a thread that never ends; here the
//! poller's small memory (`PollerState`: when each Portal is next due, its run of failures, "already
//! told since the last unlock") is kept in a file between runs, so a run that starts cold does what
//! the one before it left off.
//!
//! # The seam: anything that decides "now" calls this, and nothing else
//!
//! * Today's trigger: the periodic WorkManager job (a later piece) calls `check_now` through one JNI
//!   entry. A debug-only "Check now" button calls the same.
//! * **PUSH PLUGS IN HERE (not built; Ben, 1 Dec 2026: "just comment it").** A push message
//!   (Firebase Cloud Messaging on Android, Apple's push service on iPhone) is another trigger for
//!   THIS function: its handler enqueues one immediate run of the same worker, which calls
//!   `check_now` and shows the notice the same way. What it must never carry: no document data, no
//!   name, type or count, no patient identifier, no Portal address, no key: only "check now", and the
//!   device then asks the Portal itself with its own notice key. It must not show a notice itself and
//!   must not decide anything about a document. The default-off FCM transport already on main is in
//!   `src-tauri/android-push/` (`CONTRACT.md`, `OWNER-INTEGRATION.md`, `ReadyMessagingService.kt`
//!   shows the notice today: that is the part to replace by "wake this function"). Nothing in this file
//!   names a trigger, so adding a push changes no line of it. No Firebase dependency is added here.
#![cfg_attr(not(test), allow(dead_code))]

use crate::notice_key::{NoticeKeys, WrapKeyStore};
use crate::tray_poller::{Conditions, Poller, PollerState, Tick, WaitingPortal};
use atomicwrites::{AllowOverwrite, AtomicFile};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::Duration;

/// The state's file, beside `notice-keys.v1`.
pub(crate) const FILE_NAME: &str = "waiting-check.v1.json";
/// A state file larger than this is not ours (16 slots of a link id and two numbers are under 2 KB).
const MAX_FILE_BYTES: u64 = 16 * 1024;

/// What one run came to.
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct Checked {
    /// A first "waiting" since the last unlock: the patient is told once (`tick.announce`), how many
    /// Portals were asked, how many keys were wiped because their Portal no longer knows them.
    pub(crate) tick: Tick,
    /// Something is waiting as of the last answers.
    pub(crate) waiting: bool,
    /// When the earliest Portal is next due, from `now`: what a scheduler may use to choose its next
    /// run (`None`: nothing is kept to ask).
    pub(crate) next_due: Option<Duration>,
}

/// Asks every Portal that is due, from `now` (the clock the state's times are on: the Unix clock),
/// and updates `state` for the next run. `conditions` says whether the check may run at all (the
/// caller knows the vault is locked and the window is not in front of the patient); when it may
/// not, nothing is asked and `state` is left as it was.
///
/// `portal` is the question to a Portal, so a run is tested without a network; on Android it is the
/// worker's own HTTPS (`tray_poller::WaitingPortal`). `jitter` gives a unit in `[-1.0, 1.0]` for
/// each schedule.
pub(crate) fn check_now<S: WrapKeyStore>(
    now: Duration,
    state: &mut PollerState,
    conditions: Conditions,
    keys: &NoticeKeys<S>,
    portal: &dyn WaitingPortal,
    jitter: &mut dyn FnMut() -> f64,
) -> Checked {
    let mut poller = Poller::from_state(state, now);
    let tick = poller.tick(now, conditions, keys, portal, jitter);
    if conditions.may_run() {
        *state = poller.state();
    }
    Checked {
        tick,
        waiting: poller.waiting(),
        next_due: poller.next_due(now),
    }
}

/// The patient unlocked: the next "waiting" is news again, and every Portal is asked afresh.
pub(crate) fn unlocked(state: &mut PollerState) {
    *state = PollerState::default();
}

fn path_in(dir: &Path) -> PathBuf {
    dir.join(FILE_NAME)
}

/// The state kept in `dir`. No file, a file that is not ours, or one that does not read is a state
/// of nothing known: the next run asks every Portal, which is the safe direction.
pub(crate) fn load(dir: &Path) -> PollerState {
    let path = path_in(dir);
    let Ok(meta) = std::fs::metadata(&path) else {
        return PollerState::default();
    };
    if !meta.is_file() || meta.len() > MAX_FILE_BYTES {
        return PollerState::default();
    }
    std::fs::read(&path)
        .ok()
        .and_then(|bytes| serde_json::from_slice(&bytes).ok())
        .unwrap_or_default()
}

/// Keeps `state` in `dir`, whole and atomically: a run cut off never leaves half a file.
pub(crate) fn save(dir: &Path, state: &PollerState) -> std::io::Result<()> {
    let bytes = serde_json::to_vec(state).map_err(|_| std::io::ErrorKind::InvalidData)?;
    AtomicFile::new(path_in(dir), AllowOverwrite)
        .write(|file| file.write_all(&bytes))
        .map_err(|error| match error {
            atomicwrites::Error::Internal(error) | atomicwrites::Error::User(error) => error,
        })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::notice_key::{FakeWrapKeyStore, NoticeKeyEntry};
    use crate::tray_poller::{backoff, Reply, CEILING, FLOOR, INTERVAL};
    use std::cell::RefCell;
    use uuid::Uuid;

    const ORIGIN: &str = "https://portal.example.invalid";
    const IN_TRAY: Conditions = Conditions {
        in_tray: true,
        window_hidden: true,
        locked: true,
        wanted: true,
    };
    /// A start time on the Unix clock (the state's times are on it).
    const T0: Duration = Duration::from_secs(1_800_000_000);

    fn uuid(n: u128) -> Uuid {
        Uuid::from_u128(0xFAC0_0000_0000_4000_8000_0000_0000_0000 + n)
    }

    fn keys(count: u128) -> (tempfile::TempDir, NoticeKeys<FakeWrapKeyStore>) {
        let temp = tempfile::tempdir().unwrap();
        let keys = NoticeKeys::new(temp.path(), FakeWrapKeyStore::default());
        for n in 0..count {
            keys.make_for(uuid(1), uuid(10 + n), ORIGIN).unwrap();
        }
        (temp, keys)
    }

    /// A Portal that answers from a script and counts what it was asked.
    struct Script {
        replies: RefCell<Vec<Reply>>,
        asked: RefCell<Vec<Uuid>>,
    }
    impl Script {
        fn new(replies: &[Reply]) -> Self {
            Self {
                replies: RefCell::new(replies.iter().rev().copied().collect()),
                asked: RefCell::new(Vec::new()),
            }
        }
    }
    impl WaitingPortal for Script {
        fn ask(&self, entry: &NoticeKeyEntry) -> Reply {
            self.asked.borrow_mut().push(entry.link_id);
            self.replies.borrow_mut().pop().unwrap_or(Reply::Nothing)
        }
    }

    fn no_jitter() -> f64 {
        0.0
    }

    /// One whole run as a fresh process would do it: read the state, check, keep the state.
    fn run(
        dir: &Path,
        now: Duration,
        keys: &NoticeKeys<FakeWrapKeyStore>,
        portal: &Script,
    ) -> Checked {
        let mut state = load(dir);
        let checked = check_now(now, &mut state, IN_TRAY, keys, portal, &mut no_jitter);
        save(dir, &state).unwrap();
        checked
    }

    #[test]
    fn a_waiting_answer_announces_and_a_later_cold_run_does_not_announce_it_again() {
        let (temp, keys) = keys(1);
        let portal = Script::new(&[Reply::Waiting, Reply::Waiting]);
        let first = run(temp.path(), T0, &keys, &portal);
        assert!(first.tick.announce && first.waiting);
        // A new process, an interval later, still reads "waiting": the patient was told already.
        let second = run(temp.path(), T0 + INTERVAL, &keys, &portal);
        assert_eq!(second.tick.asked, 1);
        assert!(!second.tick.announce && second.waiting);
    }

    #[test]
    fn an_unlock_makes_a_waiting_document_news_again() {
        let (temp, keys) = keys(1);
        let portal = Script::new(&[Reply::Waiting, Reply::Waiting]);
        run(temp.path(), T0, &keys, &portal);
        let mut state = load(temp.path());
        unlocked(&mut state);
        save(temp.path(), &state).unwrap();
        let again = run(temp.path(), T0 + INTERVAL, &keys, &portal);
        assert!(again.tick.announce);
    }

    #[test]
    fn nothing_waiting_announces_nothing_and_the_next_run_waits_the_interval() {
        let (temp, keys) = keys(1);
        let portal = Script::new(&[Reply::Nothing]);
        let first = run(temp.path(), T0, &keys, &portal);
        assert!(!first.tick.announce && !first.waiting);
        assert_eq!(first.next_due, Some(INTERVAL));
        // A run that starts too early asks nothing, whatever the scheduler thinks.
        let early = run(
            temp.path(),
            T0 + INTERVAL - Duration::from_secs(1),
            &keys,
            &portal,
        );
        assert_eq!(early.tick.asked, 0);
        let due = run(temp.path(), T0 + INTERVAL, &keys, &portal);
        assert_eq!(due.tick.asked, 1);
    }

    #[test]
    fn too_soon_waits_what_the_portal_says_from_the_floor_to_the_ceiling_across_runs() {
        let (temp, keys) = keys(1);
        let portal = Script::new(&[Reply::TooSoon(30), Reply::TooSoon(u64::MAX / 4)]);
        let first = run(temp.path(), T0, &keys, &portal);
        assert_eq!(first.next_due, Some(FLOOR));
        let second = run(temp.path(), T0 + FLOOR, &keys, &portal);
        assert_eq!(second.next_due, Some(CEILING));
    }

    #[test]
    fn a_portal_that_no_longer_knows_the_key_gets_it_wiped_and_is_never_asked_again() {
        let (temp, keys) = keys(2);
        let portal = Script::new(&[Reply::Gone, Reply::Nothing, Reply::Nothing]);
        let first = run(temp.path(), T0, &keys, &portal);
        assert_eq!(first.tick.gone, 1);
        assert_eq!(keys.entries().unwrap().len(), 1);
        let kept = keys.entries().unwrap()[0].link_id;
        let later = run(temp.path(), T0 + INTERVAL, &keys, &portal);
        assert_eq!(later.tick.asked, 1);
        assert_eq!(portal.asked.borrow().last(), Some(&kept));
        // The wiped link is not in the kept state either.
        assert!(!format!("{:?}", load(temp.path())).contains(&uuid(10).to_string()));
    }

    #[test]
    fn failures_back_off_by_doubling_and_the_run_of_failures_survives_a_cold_start() {
        let (temp, keys) = keys(1);
        let portal = Script::new(&[Reply::Failed, Reply::Failed, Reply::Nothing]);
        let first = run(temp.path(), T0, &keys, &portal);
        assert_eq!(first.next_due, Some(backoff(1)));
        // A new process counts the failure it did not see: the second one doubles again.
        let at = T0 + backoff(1);
        let second = run(temp.path(), at, &keys, &portal);
        assert_eq!(second.next_due, Some(backoff(2)));
        // A success starts over.
        let at = at + backoff(2);
        let third = run(temp.path(), at, &keys, &portal);
        assert_eq!(third.next_due, Some(INTERVAL));
    }

    #[test]
    fn nothing_is_asked_unless_the_conditions_allow_it_and_the_state_is_left_as_it_was() {
        let (temp, keys) = keys(1);
        let portal = Script::new(&[Reply::Waiting]);
        run(temp.path(), T0, &keys, &portal);
        let before = load(temp.path());
        for conditions in [
            Conditions {
                in_tray: false,
                ..IN_TRAY
            },
            Conditions {
                window_hidden: false,
                ..IN_TRAY
            },
            Conditions {
                locked: false,
                ..IN_TRAY
            },
            Conditions {
                wanted: false,
                ..IN_TRAY
            },
        ] {
            let mut state = before.clone();
            let checked = check_now(
                T0 + INTERVAL * 2,
                &mut state,
                conditions,
                &keys,
                &portal,
                &mut no_jitter,
            );
            assert_eq!(checked.tick, Tick::default());
            assert_eq!(state, before);
        }
        assert_eq!(portal.asked.borrow().len(), 1);
    }

    #[test]
    fn a_clock_that_moved_back_or_a_changed_file_cannot_silence_the_check_for_long() {
        let (_temp, keys) = keys(1);
        let portal = Script::new(&[Reply::Nothing]);
        let link = keys.entries().unwrap()[0].link_id;
        // The state says the next check is ten years away (a clock that was wrong, or an edit).
        let mut state: PollerState = serde_json::from_value(serde_json::json!({
            "announced": false,
            "waiting": false,
            "slots": { link.to_string(): { "nextAtSecs": T0.as_secs() + 315_360_000, "failures": 0 } },
        }))
        .unwrap();
        let checked = check_now(
            T0 + Duration::from_secs(60),
            &mut state,
            IN_TRAY,
            &keys,
            &portal,
            &mut no_jitter,
        );
        assert_eq!(checked.tick.asked, 0, "not due yet");
        assert_eq!(
            checked.next_due,
            Some(CEILING),
            "pulled in to the ceiling, not ten years"
        );
    }

    #[test]
    fn a_missing_changed_or_oversized_state_file_is_a_state_of_nothing_known() {
        let temp = tempfile::tempdir().unwrap();
        assert_eq!(load(temp.path()), PollerState::default());
        std::fs::write(path_in(temp.path()), b"{not json").unwrap();
        assert_eq!(load(temp.path()), PollerState::default());
        std::fs::write(path_in(temp.path()), br#"{"announced":true,"extra":1}"#).unwrap();
        assert_eq!(
            load(temp.path()),
            PollerState::default(),
            "unknown fields are refused"
        );
        std::fs::write(
            path_in(temp.path()),
            vec![b' '; (MAX_FILE_BYTES + 1) as usize],
        )
        .unwrap();
        assert_eq!(load(temp.path()), PollerState::default());
    }

    #[test]
    fn the_kept_state_holds_link_ids_and_numbers_and_nothing_else() {
        let (temp, keys) = keys(1);
        let portal = Script::new(&[Reply::Waiting]);
        run(temp.path(), T0, &keys, &portal);
        let text = std::fs::read_to_string(path_in(temp.path())).unwrap();
        let entry = &keys.entries().unwrap()[0];
        for secret in [ORIGIN, entry.key_id.as_str(), "portal", "seed"] {
            assert!(!text.contains(secret), "{secret} must not be kept: {text}");
        }
        let value: serde_json::Value = serde_json::from_str(&text).unwrap();
        let mut names: Vec<&str> = value
            .as_object()
            .unwrap()
            .keys()
            .map(String::as_str)
            .collect();
        names.sort_unstable();
        assert_eq!(names, ["announced", "slots", "waiting"]);
    }
}
