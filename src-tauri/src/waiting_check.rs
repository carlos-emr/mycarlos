//! `check_now`: the ONE entry point of the "is anything waiting?" check, for a process that does not
//! stay alive between checks (the Android worker, #643). It asks each linked Portal with its notice
//! key alone, applies the backoff, wipes a key the Portal says is gone, and says whether the patient
//! is to be told: nothing about a clinic, a person or a document is carried, in or out.
//!
//! The desktop tray runs the same logic (`tray_poller::Poller`) in a thread that never ends; here the
//! poller's small memory (`PollerState`: when each Portal is next due, its run of failures, "already
//! told since the last unlock") is kept in a file between runs, so a run that starts cold does what
//! the one before it left off. The file is **sealed with the notice keys' own wrap key and padded to
//! one fixed size**, like `notice-keys.v1`: it holds link ids, which the key file deliberately hides,
//! so on disk it shows neither how many Portals are linked nor which.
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

use crate::notice_key::{NoticeKeyError, NoticeKeys, WrapKeyStore};
use crate::tray_poller::{Conditions, Poller, PollerState, Tick, WaitingPortal};
use atomicwrites::{AllowOverwrite, AtomicFile};
use chacha20poly1305::{
    aead::{Aead, KeyInit, Payload},
    XChaCha20Poly1305, XNonce,
};
use rand::{rngs::OsRng, RngCore};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::Duration;
use zeroize::Zeroizing;

/// The state's file, beside `notice-keys.v1`.
pub(crate) const FILE_NAME: &str = "waiting-check.v1";

/// What one run came to.
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct Checked {
    /// A first "waiting" since the last unlock: the patient is told once (`tick.announce`), how many
    /// Portals were asked, how many keys were wiped because their Portal no longer knows them.
    pub(crate) tick: Tick,
    /// Something is waiting as of the last answers.
    pub(crate) waiting: bool,
    /// When the earliest copy a Portal named expires (Unix seconds).
    pub(crate) until: Option<u64>,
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
        until: poller.until(),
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

/// A wrap key held in memory: the store a cold worker has, which has read the 32 bytes from the
/// Android Keystore itself and hands them in (the worker never goes through the plugin bridge).
/// It makes and keeps nothing: `put` is refused, and `delete` only notes that the last notice key
/// was wiped, so the caller can remove the Keystore item (`wrap_key_gone`).
pub(crate) struct FixedWrapKey {
    key: Zeroizing<[u8; 32]>,
    gone: std::sync::atomic::AtomicBool,
}

impl FixedWrapKey {
    pub(crate) fn new(key: [u8; 32]) -> Self {
        Self {
            key: Zeroizing::new(key),
            gone: std::sync::atomic::AtomicBool::new(false),
        }
    }

    /// Whether the notice keys were all wiped while this store was in use: the Keystore item the
    /// 32 bytes came from is then to be removed by the caller.
    pub(crate) fn wrap_key_gone(&self) -> bool {
        self.gone.load(std::sync::atomic::Ordering::SeqCst)
    }
}

impl WrapKeyStore for FixedWrapKey {
    fn get(&self) -> Result<Option<Zeroizing<[u8; 32]>>, NoticeKeyError> {
        Ok(Some(Zeroizing::new(*self.key)))
    }
    fn put(&self, _: &[u8; 32]) -> Result<(), NoticeKeyError> {
        Err(NoticeKeyError::NoKeyring)
    }
    fn delete(&self) -> Result<(), NoticeKeyError> {
        self.gone.store(true, std::sync::atomic::Ordering::SeqCst);
        Ok(())
    }
}

/// The state's file is sealed with the notice keys' own wrap key (XChaCha20-Poly1305, its own magic
/// and authenticated label) and padded to ONE fixed size, as `notice-keys.v1` is, so what is on disk
/// tells neither how many Portals are linked nor which: the link ids and due times are only inside.
/// It is read only while the wrap key exists; when the last notice key is wiped (the wrap key goes
/// with it) it simply no longer opens, which is "nothing known".
const MAGIC: &[u8; 8] = b"MCWCHK01";
const AAD: &[u8] = b"mycarlos-waiting-check-v1";
/// The padded plaintext: a length, the JSON, then zeros. 16 slots of a link id, a time and a count
/// are about 1.7 KB of JSON; this leaves room to spare and the same size for any number of links.
const PLAIN_BYTES: usize = 4 + 4096;
/// The file's whole size: magic, nonce, the padded plaintext and the tag.
pub(crate) const FILE_BYTES: usize = 8 + 24 + PLAIN_BYTES + 16;

/// The state kept in `dir`, opened with the wrap key from `store`. No file, no wrap key, a file that
/// is not ours or does not open is a state of nothing known: the next run asks every Portal, the safe
/// direction.
pub(crate) fn load<S: WrapKeyStore>(dir: &Path, store: &S) -> PollerState {
    read_sealed(dir, store).unwrap_or_default()
}

fn read_sealed<S: WrapKeyStore>(dir: &Path, store: &S) -> Option<PollerState> {
    let key = store.get().ok()??;
    let path = path_in(dir);
    let meta = std::fs::symlink_metadata(&path).ok()?;
    if !meta.is_file() || meta.len() != FILE_BYTES as u64 {
        return None;
    }
    let bytes = std::fs::read(&path).ok()?;
    if bytes.len() != FILE_BYTES || &bytes[..8] != MAGIC {
        return None;
    }
    let plain = Zeroizing::new(
        XChaCha20Poly1305::new(key.as_ref().into())
            .decrypt(
                XNonce::from_slice(&bytes[8..32]),
                Payload {
                    msg: &bytes[32..],
                    aad: AAD,
                },
            )
            .ok()?,
    );
    let length = u32::from_be_bytes(plain.get(..4)?.try_into().ok()?) as usize;
    serde_json::from_slice(plain.get(4..4 + length)?).ok()
}

/// Keeps `state` in `dir`, sealed and padded, whole and atomically: a run cut off never leaves half a
/// file. Without a wrap key nothing is kept (and nothing in the clear instead).
pub(crate) fn save<S: WrapKeyStore>(
    dir: &Path,
    store: &S,
    state: &PollerState,
) -> std::io::Result<()> {
    let other = |_| std::io::Error::from(std::io::ErrorKind::Other);
    let key = store
        .get()
        .map_err(other)?
        .ok_or_else(|| std::io::Error::from(std::io::ErrorKind::NotFound))?;
    let json =
        Zeroizing::new(serde_json::to_vec(state).map_err(|_| std::io::ErrorKind::InvalidData)?);
    if json.len() > PLAIN_BYTES - 4 {
        return Err(std::io::ErrorKind::InvalidData.into());
    }
    let mut padded = Zeroizing::new(Vec::with_capacity(PLAIN_BYTES));
    padded.extend_from_slice(&(json.len() as u32).to_be_bytes());
    padded.extend_from_slice(&json);
    padded.resize(PLAIN_BYTES, 0);
    let mut nonce = [0_u8; 24];
    OsRng.fill_bytes(&mut nonce);
    let sealed = XChaCha20Poly1305::new(key.as_ref().into())
        .encrypt(
            XNonce::from_slice(&nonce),
            Payload {
                msg: &padded,
                aad: AAD,
            },
        )
        .map_err(|_| std::io::Error::from(std::io::ErrorKind::InvalidData))?;
    let mut out = Vec::with_capacity(FILE_BYTES);
    out.extend_from_slice(MAGIC);
    out.extend_from_slice(&nonce);
    out.extend_from_slice(&sealed);
    AtomicFile::new(path_in(dir), AllowOverwrite)
        .write(|file| file.write_all(&out))
        .map_err(|error| match error {
            atomicwrites::Error::Internal(error) | atomicwrites::Error::User(error) => error,
        })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::notice_key::NoticeKeyEntry;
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

    /// The wrap key of these tests (the worker's is read from the Keystore and handed in).
    const WRAP: [u8; 32] = [5; 32];

    fn store() -> FixedWrapKey {
        FixedWrapKey::new(WRAP)
    }

    fn keys(count: u128) -> (tempfile::TempDir, NoticeKeys<FixedWrapKey>) {
        let temp = tempfile::tempdir().unwrap();
        let keys = NoticeKeys::new(temp.path(), store());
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
    fn run(dir: &Path, now: Duration, keys: &NoticeKeys<FixedWrapKey>, portal: &Script) -> Checked {
        let mut state = load(dir, &store());
        let checked = check_now(now, &mut state, IN_TRAY, keys, portal, &mut no_jitter);
        save(dir, &store(), &state).unwrap();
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
        let mut state = load(temp.path(), &store());
        unlocked(&mut state);
        save(temp.path(), &store(), &state).unwrap();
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
        assert!(!format!("{:?}", load(temp.path(), &store())).contains(&uuid(10).to_string()));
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
        let before = load(temp.path(), &store());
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

    /// A state with `links` Portals known, as a run would have left it.
    fn state_of(links: u128) -> PollerState {
        let slots: serde_json::Map<String, serde_json::Value> = (0..links)
            .map(|n| {
                (
                    uuid(10 + n).to_string(),
                    serde_json::json!({
                        "nextAtSecs": T0.as_secs() + 300,
                        "failures": 2,
                        "until": T0.as_secs() + 7_776_000,
                    }),
                )
            })
            .collect();
        serde_json::from_value(serde_json::json!({
            "announced": true, "waiting": true, "slots": slots,
        }))
        .unwrap()
    }

    #[test]
    fn the_file_is_one_fixed_size_whatever_the_number_of_linked_portals() {
        let mut sizes = Vec::new();
        for links in [0, 1, 2, 7, 16] {
            let temp = tempfile::tempdir().unwrap();
            save(temp.path(), &store(), &state_of(links)).unwrap();
            sizes.push(std::fs::metadata(path_in(temp.path())).unwrap().len());
            // And it reads back as it was left.
            assert_eq!(
                load(temp.path(), &store()),
                state_of(links),
                "{links} links"
            );
        }
        assert!(
            sizes.iter().all(|size| *size == FILE_BYTES as u64),
            "{sizes:?}"
        );
    }

    #[test]
    fn the_file_shows_no_link_id_no_time_and_no_field_name() {
        let temp = tempfile::tempdir().unwrap();
        save(temp.path(), &store(), &state_of(3)).unwrap();
        let bytes = std::fs::read(path_in(temp.path())).unwrap();
        assert_eq!(&bytes[..8], MAGIC);
        let text = String::from_utf8_lossy(&bytes);
        for plain in [
            uuid(10).to_string(),
            "nextAtSecs".to_owned(),
            "announced".to_owned(),
            "slots".to_owned(),
            "failures".to_owned(),
            T0.as_secs().to_string(),
        ] {
            assert!(!text.contains(&plain), "{plain} is in the clear");
        }
    }

    #[test]
    fn a_state_only_opens_with_the_wrap_key_it_was_sealed_with() {
        let temp = tempfile::tempdir().unwrap();
        save(temp.path(), &store(), &state_of(2)).unwrap();
        // Another key, or the wrap key gone (the last notice key was wiped): nothing known.
        assert_eq!(
            load(temp.path(), &FixedWrapKey::new([6; 32])),
            PollerState::default()
        );
        struct NoKey;
        impl WrapKeyStore for NoKey {
            fn get(&self) -> Result<Option<Zeroizing<[u8; 32]>>, NoticeKeyError> {
                Ok(None)
            }
            fn put(&self, _: &[u8; 32]) -> Result<(), NoticeKeyError> {
                Err(NoticeKeyError::NoKeyring)
            }
            fn delete(&self) -> Result<(), NoticeKeyError> {
                Ok(())
            }
        }
        assert_eq!(load(temp.path(), &NoKey), PollerState::default());
        // And with no wrap key nothing is written, in the clear or otherwise.
        let other = tempfile::tempdir().unwrap();
        assert!(save(other.path(), &NoKey, &state_of(1)).is_err());
        assert!(!path_in(other.path()).exists());
    }

    #[test]
    fn a_missing_changed_cut_or_foreign_state_file_is_a_state_of_nothing_known() {
        let temp = tempfile::tempdir().unwrap();
        assert_eq!(load(temp.path(), &store()), PollerState::default());
        save(temp.path(), &store(), &state_of(2)).unwrap();
        let path = path_in(temp.path());
        let good = std::fs::read(&path).unwrap();
        // One changed byte in the sealed part: the tag does not verify.
        let mut changed = good.clone();
        changed[100] ^= 1;
        std::fs::write(&path, &changed).unwrap();
        assert_eq!(load(temp.path(), &store()), PollerState::default());
        // A wrong magic, a cut file, a longer file, JSON in the clear.
        let mut foreign = good.clone();
        foreign[0] ^= 1;
        std::fs::write(&path, &foreign).unwrap();
        assert_eq!(load(temp.path(), &store()), PollerState::default());
        std::fs::write(&path, &good[..good.len() - 1]).unwrap();
        assert_eq!(load(temp.path(), &store()), PollerState::default());
        std::fs::write(&path, [good.clone(), vec![0]].concat()).unwrap();
        assert_eq!(load(temp.path(), &store()), PollerState::default());
        std::fs::write(&path, br#"{"announced":true,"slots":{},"waiting":false}"#).unwrap();
        assert_eq!(load(temp.path(), &store()), PollerState::default());
        // The good file still reads (the checks above changed copies).
        std::fs::write(&path, &good).unwrap();
        assert_eq!(load(temp.path(), &store()), state_of(2));
    }

    #[test]
    fn a_fixed_wrap_key_makes_nothing_and_notes_when_the_last_notice_key_went() {
        let (_temp, keys) = keys(1);
        // The worker's store: it has the 32 bytes, makes no new key, and wiping the last entry
        // asks for the Keystore item to be removed.
        assert!(!keys.store().wrap_key_gone());
        let link = keys.entries().unwrap()[0].link_id;
        keys.wipe(|entry| entry.link_id == link).unwrap();
        assert!(keys.store().wrap_key_gone());
        assert_eq!(store().put(&[1; 32]), Err(NoticeKeyError::NoKeyring));
    }
}
