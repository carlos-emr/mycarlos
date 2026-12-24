//! The tray poller (#230): while myCarlos sits in the tray with the vault locked, ask each linked
//! Portal, with its notice key alone, whether anything is waiting, and tell the patient with one
//! fixed sentence. It holds no vault key, no device key and no link key: all it has is what
//! `notice-keys.v1` gives (a Portal's address, a link id, a vault id, a key id and the notice
//! key), and what it learns is "waiting" or "not". Nothing about a clinic, a person or a
//! document reaches it, so none can reach the notice.
//!
//! Maintainer default until the owner decides otherwise (#230): every 5 minutes with up to 20 % jitter either
//! way, never sooner than 2 minutes (the Portal itself answers at most once in 120 s), doubling
//! after a failure up to an hour, and only in the tray: the poller is told whether it may run
//! (`Conditions`) and never starts a check on its own authority.
#![cfg_attr(not(test), allow(dead_code))]

use crate::notice_key::{NoticeKeyEntry, NoticeKeys, WrapKeyStore};
use crate::ui_text::UiLocale;
use crate::ui_text_ids::MessageId;
use chrono::{DateTime, Datelike, NaiveDate, TimeZone};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::Duration;
use uuid::Uuid;

static WAITING: AtomicBool = AtomicBool::new(false);

/// Whether the last tray check found something waiting and the patient has not unlocked since:
/// the tooltip and the unlock screen say so.
pub(crate) fn waiting_now() -> bool {
    WAITING.load(Ordering::SeqCst)
}

/// When the earliest waiting copy expires (Unix seconds); 0 when no Portal said.
static UNTIL: AtomicU64 = AtomicU64::new(0);

/// The date the tray's sentences name now, from what the last checks said and the computer's clock.
pub(crate) fn unlock_by_now() -> Option<NaiveDate> {
    match UNTIL.load(Ordering::SeqCst) {
        0 => None,
        until => unlock_by(until, crate::now_ms() / 1000, &chrono::Local),
    }
}

/// What the unlock screen is told: whether something waits, and the date to unlock by
/// (`YYYY-MM-DD`, the patient's own day; the screen words it in their language).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct TrayWaiting {
    pub(crate) waiting: bool,
    pub(crate) unlock_by: Option<String>,
}

pub(crate) fn status_now() -> TrayWaiting {
    let waiting = waiting_now();
    let by = if waiting { unlock_by_now() } else { None };
    TrayWaiting {
        waiting,
        unlock_by: by.map(|by| by.format("%Y-%m-%d").to_string()),
    }
}

/// A Portal holds a copy 90 days at most; a day more forgives a clock that is slow.
const MAX_HOLD_SECS: u64 = 91 * 86_400;

/// The date a patient is told to unlock by: the last whole day before the copy expires, where the
/// patient is (`zone`), so "by" is never too late; today once that day has passed. `None` for a
/// time no waiting copy can have (already over, or further off than any Portal holds one).
pub(crate) fn unlock_by<Z: TimeZone>(expires_at: u64, now: u64, zone: &Z) -> Option<NaiveDate> {
    if expires_at <= now || expires_at - now > MAX_HOLD_SECS {
        return None;
    }
    let date_of = |secs: u64| {
        let utc = DateTime::from_timestamp(i64::try_from(secs).ok()?, 0)?;
        Some(utc.with_timezone(zone).date_naive())
    };
    let last_whole_day = date_of(expires_at)?.pred_opt()?;
    Some(last_whole_day.max(date_of(now)?))
}

/// The usual spacing between checks of one Portal.
pub(crate) const INTERVAL: Duration = Duration::from_secs(300);
/// The least spacing ever: the Portal answers each key at most once in 120 seconds.
pub(crate) const FLOOR: Duration = Duration::from_secs(120);
/// The longest wait after failures.
pub(crate) const CEILING: Duration = Duration::from_secs(3600);

/// What a check of one Portal came to.
#[derive(Debug, PartialEq, Eq, Clone, Copy)]
pub(crate) enum Reply {
    /// A document is waiting.
    Waiting,
    /// A document is waiting, and the earliest waiting copy expires at this Unix time.
    WaitingUntil(u64),
    /// Nothing is waiting.
    Nothing,
    /// Asked too soon; the Portal says to wait this many seconds.
    TooSoon(u64),
    /// The Portal does not know this key any more (a revoked key, a removed device, an unknown
    /// key all look alike): it is finished, and wiped.
    Gone,
    /// The Portal could not be reached or answered something else.
    Failed,
}

/// The Portal question, so the poller is tested without a network.
pub(crate) trait WaitingPortal {
    fn ask(&self, entry: &NoticeKeyEntry) -> Reply;
}

/// Whether the poller may run now. All four must hold; the tray is where it lives.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Conditions {
    /// Tray mode on, and the icon is there.
    pub(crate) in_tray: bool,
    /// The window is hidden in the tray, not just locked on screen: a patient looking at the
    /// unlock screen is not served by a toast about something they can see by unlocking.
    pub(crate) window_hidden: bool,
    /// The vault is locked (an open vault checks documents itself).
    pub(crate) locked: bool,
    /// Tray notices are wanted. In the thread this is "a notice key is kept": a key exists only
    /// while tray mode and notices are both on, and it survives a restart, which the switches'
    /// last values (kept in memory) do not.
    pub(crate) wanted: bool,
}

impl Conditions {
    pub(crate) fn may_run(self) -> bool {
        self.in_tray && self.window_hidden && self.locked && self.wanted
    }

    /// Whether what was announced no longer stands: unlocked, or no key kept, or the tray gone.
    /// (A merely visible window keeps the news; it only stops the asking.)
    pub(crate) fn news_is_stale(self) -> bool {
        !self.locked || !self.wanted || !self.in_tray
    }
}

/// One tick's result.
#[derive(Debug, Default, PartialEq, Eq)]
pub(crate) struct Tick {
    /// A first "waiting" since the last unlock: the patient is told once.
    pub(crate) announce: bool,
    /// Keys wiped because the Portal no longer knows them.
    pub(crate) gone: usize,
    /// How many Portals were asked.
    pub(crate) asked: usize,
}

struct Slot {
    next_at: Duration,
    failures: u32,
    /// The earliest expiry this Portal last named (Unix seconds).
    until: Option<u64>,
    /// This Portal last said something waits and named no expiry (it does not know the header),
    /// so no date can be given: its copy may expire before any date another Portal names.
    undated: bool,
}

/// What was last seen and when each key is next due. Time is a plain `Duration` since the poller
/// started, so tests control it.
pub(crate) struct Poller {
    slots: HashMap<Uuid, Slot>,
    announced: bool,
    waiting: bool,
}

/// The wait after `failures` failures in a row, before jitter: the usual interval, doubled for
/// each, to the ceiling.
pub(crate) fn backoff(failures: u32) -> Duration {
    let doubled = INTERVAL.saturating_mul(1_u32.checked_shl(failures.min(10)).unwrap_or(u32::MAX));
    doubled.min(CEILING)
}

/// `base` with up to 20 % added or taken away, by `unit` in `[-1.0, 1.0]`, never under the floor.
pub(crate) fn jittered(base: Duration, unit: f64) -> Duration {
    let unit = unit.clamp(-1.0, 1.0);
    let moved = base.as_secs_f64() * (1.0 + 0.2 * unit);
    Duration::from_secs_f64(moved.max(0.0)).max(FLOOR)
}

/// What a poller remembers, in a form that can be kept between two runs of a process that does not
/// stay alive (the Android worker, `waiting_check`): the time each Portal is next due (seconds on
/// the clock the caller uses, the Unix clock there), its run of failures, and whether the patient
/// has been told since they last unlocked. Link ids only: no key, no address, no answer.
#[derive(Debug, Default, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub(crate) struct PollerState {
    announced: bool,
    waiting: bool,
    slots: BTreeMap<Uuid, SlotState>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
struct SlotState {
    next_at_secs: u64,
    failures: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    until: Option<u64>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    undated: bool,
}

impl Poller {
    pub(crate) fn new() -> Self {
        Self {
            slots: HashMap::new(),
            announced: false,
            waiting: false,
        }
    }

    /// A poller as it was left (`state`), at `now` on the same clock. A due time further away than
    /// the longest wait can come from nothing but a clock that moved back or a file that was changed:
    /// it is pulled in to the ceiling, so a bad value never silences the check for long.
    pub(crate) fn from_state(state: &PollerState, now: Duration) -> Self {
        let latest = now + CEILING;
        Self {
            slots: state
                .slots
                .iter()
                .map(|(link, slot)| {
                    (
                        *link,
                        Slot {
                            next_at: Duration::from_secs(slot.next_at_secs).min(latest),
                            failures: slot.failures,
                            until: slot.until,
                            undated: slot.undated,
                        },
                    )
                })
                .collect(),
            announced: state.announced,
            waiting: state.waiting,
        }
    }

    /// What to keep until the next run.
    pub(crate) fn state(&self) -> PollerState {
        PollerState {
            announced: self.announced,
            waiting: self.waiting,
            slots: self
                .slots
                .iter()
                .map(|(link, slot)| {
                    (
                        *link,
                        SlotState {
                            next_at_secs: slot.next_at.as_secs(),
                            failures: slot.failures,
                            until: slot.until,
                            undated: slot.undated,
                        },
                    )
                })
                .collect(),
        }
    }

    /// The patient unlocked (or the tray went away): the next "waiting" is news again.
    pub(crate) fn reset(&mut self) {
        self.announced = false;
        self.waiting = false;
        self.slots.clear();
    }

    /// Whether the last answers said something is waiting (the tooltip and the unlock screen).
    pub(crate) fn waiting(&self) -> bool {
        self.waiting
    }

    /// When the earliest copy any Portal last named expires, while something is waiting; `None`
    /// while any Portal has something waiting and gave no expiry for it.
    pub(crate) fn until(&self) -> Option<u64> {
        if !self.waiting || self.slots.values().any(|slot| slot.undated) {
            return None;
        }
        self.slots.values().filter_map(|slot| slot.until).min()
    }

    /// The keys whose Portal is due at `now` (one with no schedule yet is due), in the order given:
    /// what `tick` would ask, without asking.
    pub(crate) fn due<'a>(
        &self,
        now: Duration,
        entries: &'a [NoticeKeyEntry],
    ) -> Vec<&'a NoticeKeyEntry> {
        entries
            .iter()
            .filter(|entry| {
                self.slots
                    .get(&entry.link_id)
                    .is_none_or(|slot| slot.next_at <= now)
            })
            .collect()
    }

    /// When the next check is due, from `now`, or `None` with nothing to ask.
    pub(crate) fn next_due(&self, now: Duration) -> Option<Duration> {
        self.slots
            .values()
            .map(|slot| slot.next_at.saturating_sub(now))
            .min()
    }

    /// Asks every Portal that is due. `jitter` gives a unit in `[-1.0, 1.0]` for each schedule.
    pub(crate) fn tick<S: WrapKeyStore>(
        &mut self,
        now: Duration,
        conditions: Conditions,
        keys: &NoticeKeys<S>,
        portal: &dyn WaitingPortal,
        jitter: &mut dyn FnMut() -> f64,
    ) -> Tick {
        let mut tick = Tick::default();
        if !conditions.may_run() {
            return tick;
        }
        let Ok(entries) = keys.entries() else {
            return tick;
        };
        // Keys that were wiped since are forgotten.
        self.slots
            .retain(|link, _| entries.iter().any(|entry| entry.link_id == *link));
        let mut any_waiting = false;
        for entry in &entries {
            let slot = self.slots.entry(entry.link_id).or_insert(Slot {
                next_at: now,
                failures: 0,
                until: None,
                undated: false,
            });
            if slot.next_at > now {
                // Not due: keep what it last said.
                any_waiting |= self.waiting;
                continue;
            }
            tick.asked += 1;
            let reply = portal.ask(entry);
            let slot = self.slots.get_mut(&entry.link_id).expect("slot made above");
            match reply {
                Reply::Waiting | Reply::WaitingUntil(_) | Reply::Nothing => {
                    slot.failures = 0;
                    slot.next_at = now + jittered(INTERVAL, jitter());
                    slot.until = match reply {
                        Reply::WaitingUntil(until) => Some(until),
                        _ => None,
                    };
                    slot.undated = reply == Reply::Waiting;
                    any_waiting |= reply != Reply::Nothing;
                }
                Reply::TooSoon(seconds) => {
                    // What the Portal says, from the floor to the ceiling: a hostile or broken
                    // Retry-After cannot silence the poller for good.
                    slot.next_at = now + Duration::from_secs(seconds).clamp(FLOOR, CEILING);
                }
                Reply::Gone => {
                    let id = entry.link_id;
                    let _ = keys.wipe(|e| e.link_id == id);
                    self.slots.remove(&id);
                    tick.gone += 1;
                }
                Reply::Failed => {
                    slot.failures = slot.failures.saturating_add(1);
                    slot.next_at = now + jittered(backoff(slot.failures), jitter());
                }
            }
        }
        self.waiting = any_waiting;
        if any_waiting && !self.announced {
            self.announced = true;
            tick.announce = true;
        }
        tick
    }
}

/// The one sentence the OS notice, the tray tooltip and the unlock screen carry: "A new document
/// is waiting. Unlock myCarlos to see it.", or with a date, "... by 25 Dec to receive it." It
/// takes **only the language and a date**. Nothing else the poller holds (a Portal's address, a
/// link or key id) is a parameter, so none of it, and nothing from the vault, can appear in the
/// words: the only placeholders in the catalogue are the date's.
pub(crate) fn waiting_notice_text(locale: Option<UiLocale>, by: Option<NaiveDate>) -> String {
    by.and_then(|by| dated_notice_text(locale.unwrap_or_default(), by))
        .unwrap_or_else(|| {
            crate::desktop_background::tray_text(locale, MessageId::NativeTrayWaiting)
        })
}

fn dated_notice_text(locale: UiLocale, by: NaiveDate) -> Option<String> {
    let (day, month) = (by.day().to_string(), format!("m{}", by.month()));
    let date = locale
        .render_raw(
            MessageId::NativeTrayDate,
            &[("day", &day), ("month", &month)],
        )
        .ok()?;
    locale
        .render_raw(MessageId::NativeTrayWaitingBy, &[("date", &date)])
        .ok()
}

/// Where the notice goes (an OS toast, the tooltip, the unlock screen). It is only ever given
/// `waiting_notice_text`.
pub(crate) trait Notify {
    fn show(&self, text: &str);
}

/// What a tick asks of the patient's screen: the one sentence, once, when there is news.
pub(crate) fn act_on(
    tick: &Tick,
    by: Option<NaiveDate>,
    locale: Option<UiLocale>,
    notify: &dyn Notify,
) {
    if tick.announce {
        notify.show(&waiting_notice_text(locale, by));
    }
}

/// The real Portal question: a POST signed by the notice key. Where the build has no Portal
/// client, every check fails.
pub(crate) struct HttpWaiting;

impl WaitingPortal for HttpWaiting {
    fn ask(&self, entry: &NoticeKeyEntry) -> Reply {
        #[cfg(not(target_os = "android"))]
        {
            match crate::portal_client::waiting_api(entry, "POST", &|| false) {
                Ok(reply) => reply_from(reply.status, &reply.body, reply.retry_after),
                Err(_) => Reply::Failed,
            }
        }
        #[cfg(target_os = "android")]
        {
            let _ = entry;
            Reply::Failed
        }
    }
}

/// How an answer reads: 200 with `{"waiting": true|false}`, 429 with a wait, 404 for a key the
/// Portal does not know. Anything else is a failure, never a "waiting".
pub(crate) fn reply_from(status: u16, body: &[u8], retry_after: Option<u64>) -> Reply {
    match status {
        200 => serde_json::from_slice::<serde_json::Value>(body)
            .ok()
            .as_ref()
            .and_then(|value| value.as_object())
            .and_then(answer_of)
            .unwrap_or(Reply::Failed),
        429 => Reply::TooSoon(retry_after.unwrap_or(120)),
        404 => Reply::Gone,
        _ => Reply::Failed,
    }
}

/// `waiting`, and with a true one optionally `expires_at` (a Portal that knows the opt-in header);
/// nothing else, so an answer of another shape is never read as "waiting".
fn answer_of(object: &serde_json::Map<String, serde_json::Value>) -> Option<Reply> {
    let waiting = object.get("waiting")?.as_bool()?;
    match (waiting, object.get("expires_at"), object.len()) {
        (true, None, 1) => Some(Reply::Waiting),
        (false, None, 1) => Some(Reply::Nothing),
        (true, Some(until), 2) => until.as_u64().map(Reply::WaitingUntil),
        _ => None,
    }
}

/// The thread that runs the poller in the tray, and the screens that show its news (#230).
#[cfg(not(any(target_os = "android", target_os = "ios")))]
pub(crate) mod driver {
    use super::*;
    use crate::desktop_background::desktop::Background;
    use crate::notice_key;
    use std::sync::Arc;
    use tauri::{AppHandle, Emitter, Manager};

    /// The page listens for this to show the line on the unlock screen.
    pub(crate) const EVENT: &str = "tray-waiting";
    /// How often the thread looks at its conditions; each Portal still keeps its own schedule.
    const LOOK: Duration = Duration::from_secs(15);

    /// Shows the one sentence: the icon's tooltip, the unlock screen (by an event), and on
    /// Windows a toast. It is only ever given the catalogue sentence.
    struct Screens {
        app: AppHandle,
        background: Arc<Background>,
    }

    impl Notify for Screens {
        fn show(&self, text: &str) {
            WAITING.store(true, Ordering::SeqCst);
            self.refresh();
            toast(&self.app, text);
        }
    }

    impl Screens {
        /// The tooltip and the unlock screen say what `status_now` says now; no toast.
        fn refresh(&self) {
            self.background.set_waiting(true);
            let _ = self.app.emit(EVENT, status_now());
        }
    }

    #[cfg(windows)]
    fn toast(app: &AppHandle, text: &str) {
        use crate::document_notification_runtime::active::Backend as _;
        let toaster = crate::document_notification_windows::WindowsBackend::new(
            app.config().identifier.clone(),
        );
        // A toast the OS does not take (notifications blocked) is not an error: the tooltip and
        // the unlock screen still say it.
        let _ = toaster.accept(text, &|| true);
    }

    #[cfg(target_os = "linux")]
    fn toast(_app: &AppHandle, text: &str) {
        use crate::document_notification_runtime::active::Backend as _;
        // The freedesktop service, when there is one: it never blocks (three seconds at most) and
        // a refusal or a missing service is not an error; the tooltip and the unlock screen still
        // say it.
        let _ = crate::document_notification_linux::LinuxBackend::new().accept(text, &|| true);
    }

    /// On a Mac only when macOS already allows it: a tray toast never raises the "Allow
    /// notifications?" prompt, which belongs to the moment the patient turns notices on.
    #[cfg(target_os = "macos")]
    fn toast(_app: &AppHandle, text: &str) {
        use crate::document_notification_runtime::{active::Backend as _, Permission};
        let toaster = crate::document_notification_macos::MacBackend::new();
        if toaster.permission() == Permission::Allowed {
            let _ = toaster.accept(text, &|| true);
        }
    }

    #[cfg(not(any(windows, target_os = "linux", target_os = "macos")))]
    fn toast(_app: &AppHandle, _text: &str) {}

    /// A number in `[-1.0, 1.0]` for the jitter.
    fn unit() -> f64 {
        use rand::RngCore;
        f64::from(rand::rngs::OsRng.next_u32()) / f64::from(u32::MAX) * 2.0 - 1.0
    }

    /// Starts the thread. It does nothing until the conditions hold: in the tray, every vault
    /// locked (`is_locked`: the only thing it asks of the vault side, so that no store is held
    /// here), and a notice key kept (a key exists only while tray notices are wanted). It reads
    /// every key `notice_key::kept()` has, whichever vault made it.
    pub(crate) fn start(
        app: AppHandle,
        is_locked: Arc<dyn Fn() -> bool + Send + Sync>,
        background: Arc<Background>,
    ) {
        let screens = Screens {
            app,
            background: Arc::clone(&background),
        };
        let _ = std::thread::Builder::new()
            .name("tray-notice-poller".to_owned())
            .spawn(move || {
                let started = std::time::Instant::now();
                let mut poller = Poller::new();
                // The date the screens were last told, so a new one (another copy, a new day)
                // reaches them without a second toast.
                let mut told = None;
                loop {
                    std::thread::sleep(LOOK);
                    let locked = is_locked();
                    // Unlocked, nothing is asked and the Credential Manager is not read: "wanted" is
                    // only looked up for a locked vault.
                    let keys = if locked { notice_key::kept() } else { None };
                    let wanted = keys
                        .and_then(|keys| keys.entries().ok())
                        .is_some_and(|entries| !entries.is_empty());
                    let conditions = Conditions {
                        in_tray: background.status().tray_ready,
                        window_hidden: screens
                            .app
                            .get_webview_window("main")
                            .is_some_and(|window| !window.is_visible().unwrap_or(true)),
                        locked,
                        wanted,
                    };
                    if conditions.news_is_stale() {
                        // Unlocked, the last key wiped, or the tray gone: what was announced no
                        // longer stands, and the icon, the unlock screen and the schedule start
                        // over.
                        if waiting_now() {
                            WAITING.store(false, Ordering::SeqCst);
                            UNTIL.store(0, Ordering::SeqCst);
                            background.set_waiting(false);
                            let _ = screens.app.emit(EVENT, status_now());
                        }
                        told = None;
                        poller.reset();
                        continue;
                    }
                    let Some(keys) = keys else {
                        continue;
                    };
                    let tick =
                        poller.tick(started.elapsed(), conditions, keys, &HttpWaiting, &mut unit);
                    UNTIL.store(poller.until().unwrap_or(0), Ordering::SeqCst);
                    let by = unlock_by_now();
                    act_on(&tick, by, background.locale(), &screens);
                    if waiting_now() && !tick.announce && by != told {
                        screens.refresh();
                    }
                    told = by;
                }
            });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::notice_key::FakeWrapKeyStore;
    use std::cell::RefCell;

    /// The only test that sets the two flags (nothing else in the tests reads them).
    #[test]
    fn the_unlock_screen_is_told_a_date_only_while_something_waits() {
        let now = crate::now_ms() / 1000;
        let until = now + 10 * 86_400;
        let date = unlock_by(until, now, &chrono::Local)
            .unwrap()
            .format("%Y-%m-%d")
            .to_string();
        let status = |waiting: bool, until: u64| {
            WAITING.store(waiting, Ordering::SeqCst);
            UNTIL.store(until, Ordering::SeqCst);
            status_now()
        };
        let told = |waiting: bool, unlock_by: Option<&str>| TrayWaiting {
            waiting,
            unlock_by: unlock_by.map(str::to_owned),
        };
        // A date kept from an earlier check is not said once nothing waits.
        assert_eq!(status(false, until), told(false, None));
        assert_eq!(status(true, until), told(true, Some(&date)));
        // Waiting with no date from the Portal, or with one no waiting copy can have.
        assert_eq!(status(true, 0), told(true, None));
        assert_eq!(status(true, now + 200 * 86_400), told(true, None));
        assert_eq!(status(true, now.saturating_sub(60)), told(true, None));
        assert_eq!(status(false, 0), told(false, None));
    }

    const ORIGIN: &str = "https://portal.example.invalid";
    const SECOND: Duration = Duration::from_secs(1);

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

    const IN_TRAY: Conditions = Conditions {
        in_tray: true,
        window_hidden: true,
        locked: true,
        wanted: true,
    };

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

    #[test]
    fn it_asks_nothing_unless_in_the_tray_hidden_locked_and_wanted() {
        let (_temp, keys) = keys(1);
        let portal = Script::new(&[]);
        for conditions in [
            Conditions {
                in_tray: false,
                ..IN_TRAY
            },
            // A locked but visible window is not the tray's business (decision b).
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
            let mut poller = Poller::new();
            let tick = poller.tick(Duration::ZERO, conditions, &keys, &portal, &mut no_jitter);
            assert_eq!(tick, Tick::default());
        }
        assert!(portal.asked.borrow().is_empty());
    }

    #[test]
    fn it_asks_each_portal_once_then_waits_the_interval_and_never_under_the_floor() {
        let (_temp, keys) = keys(2);
        let portal = Script::new(&[]);
        let mut poller = Poller::new();
        let first = poller.tick(Duration::ZERO, IN_TRAY, &keys, &portal, &mut no_jitter);
        assert_eq!(first.asked, 2);
        // Not due again until the interval has passed.
        let soon = poller.tick(INTERVAL - SECOND, IN_TRAY, &keys, &portal, &mut no_jitter);
        assert_eq!(soon.asked, 0);
        let due = poller.tick(INTERVAL, IN_TRAY, &keys, &portal, &mut no_jitter);
        assert_eq!(due.asked, 2);
        // The most jitter pulls an interval no lower than the floor, and never past 20 %.
        assert!(jittered(INTERVAL, -1.0) >= FLOOR);
        let near = |a: Duration, seconds: f64| (a.as_secs_f64() - seconds).abs() < 1e-6;
        assert!(near(jittered(INTERVAL, -1.0), 240.0));
        assert!(near(jittered(INTERVAL, 1.0), 360.0));
        assert_eq!(jittered(Duration::from_secs(60), -1.0), FLOOR);
        assert_eq!(poller.next_due(INTERVAL), Some(INTERVAL));
    }

    /// A random source that misbehaves cannot move a wait past 20 % either way, make it shorter
    /// than the floor, or stop the check; and no run of failures waits past the ceiling.
    #[test]
    fn a_jitter_out_of_range_or_not_a_number_still_gives_a_wait_within_the_limits() {
        assert_eq!(jittered(INTERVAL, 99.0), jittered(INTERVAL, 1.0));
        assert_eq!(jittered(INTERVAL, -99.0), jittered(INTERVAL, -1.0));
        assert_eq!(jittered(INTERVAL, f64::INFINITY), jittered(INTERVAL, 1.0));
        assert_eq!(
            jittered(INTERVAL, f64::NEG_INFINITY),
            jittered(INTERVAL, -1.0)
        );
        // Not a number: no panic, and never under the floor.
        assert!(jittered(INTERVAL, f64::NAN) >= FLOOR);
        assert!(jittered(INTERVAL, f64::NAN) <= jittered(INTERVAL, 1.0));
        assert_eq!(jittered(Duration::ZERO, 1.0), FLOOR);
        // The ceiling with the most jitter is the longest a Portal ever waits.
        let longest = jittered(CEILING, 99.0).as_secs_f64();
        assert!(
            (longest - CEILING.as_secs_f64() * 1.2).abs() < 1e-6,
            "{longest}"
        );
        for failures in [11, 31, 32, 64, u32::MAX] {
            assert_eq!(backoff(failures), CEILING, "{failures}");
        }
    }

    #[test]
    fn a_waiting_answer_announces_once_until_the_patient_unlocks() {
        let (_temp, keys) = keys(1);
        let portal = Script::new(&[Reply::Waiting, Reply::Waiting, Reply::Waiting]);
        let mut poller = Poller::new();
        let first = poller.tick(Duration::ZERO, IN_TRAY, &keys, &portal, &mut no_jitter);
        assert!(first.announce && poller.waiting());
        let second = poller.tick(INTERVAL, IN_TRAY, &keys, &portal, &mut no_jitter);
        assert!(!second.announce, "the same news is not announced again");
        assert!(poller.waiting());
        // Unlocking resets it: a new waiting document is news again.
        poller.reset();
        assert!(!poller.waiting());
        let again = poller.tick(INTERVAL * 2, IN_TRAY, &keys, &portal, &mut no_jitter);
        assert!(again.announce);
    }

    #[test]
    fn keys_that_cannot_be_read_ask_no_portal_and_announce_nothing() {
        let (temp, keys) = keys(1);
        let path = temp.path().join(crate::notice_key::FILE_NAME);
        let sealed = std::fs::read(&path).unwrap();
        let portal = Script::new(&[Reply::Waiting, Reply::Waiting]);
        let mut poller = Poller::new();
        // The keys' file damaged (here, cut short): it cannot be opened, so no Portal is asked.
        std::fs::write(&path, &sealed[..sealed.len() / 2]).unwrap();
        assert!(keys.entries().is_err());
        let tick = poller.tick(Duration::ZERO, IN_TRAY, &keys, &portal, &mut no_jitter);
        assert_eq!(tick, Tick::default());
        assert!(portal.asked.borrow().is_empty() && !poller.waiting());
        // Whole again, the same poller asks and announces.
        std::fs::write(path, sealed).unwrap();
        let tick = poller.tick(SECOND, IN_TRAY, &keys, &portal, &mut no_jitter);
        assert!(tick.announce && tick.asked == 1);
        assert_eq!(*portal.asked.borrow(), [uuid(10)]);
    }

    #[test]
    fn nothing_waiting_announces_nothing() {
        let (_temp, keys) = keys(1);
        let portal = Script::new(&[Reply::Nothing]);
        let mut poller = Poller::new();
        let tick = poller.tick(Duration::ZERO, IN_TRAY, &keys, &portal, &mut no_jitter);
        assert!(!tick.announce && !poller.waiting());
    }

    #[test]
    fn failures_back_off_by_doubling_to_the_ceiling_and_a_success_resets_them() {
        assert_eq!(backoff(0), INTERVAL);
        assert_eq!(backoff(1), INTERVAL * 2);
        assert_eq!(backoff(2), INTERVAL * 4);
        assert_eq!(backoff(30), CEILING);
        let (_temp, keys) = keys(1);
        let portal = Script::new(&[Reply::Failed, Reply::Failed, Reply::Nothing]);
        let mut poller = Poller::new();
        poller.tick(Duration::ZERO, IN_TRAY, &keys, &portal, &mut no_jitter);
        // After one failure the next check is two intervals away.
        assert_eq!(poller.next_due(Duration::ZERO), Some(INTERVAL * 2));
        let at = INTERVAL * 2;
        poller.tick(at, IN_TRAY, &keys, &portal, &mut no_jitter);
        assert_eq!(poller.next_due(at), Some(INTERVAL * 4));
        let at = at + INTERVAL * 4;
        poller.tick(at, IN_TRAY, &keys, &portal, &mut no_jitter);
        assert_eq!(poller.next_due(at), Some(INTERVAL), "a success starts over");
    }

    #[test]
    fn too_soon_waits_what_the_portal_says_but_never_under_the_floor() {
        let (_temp, keys) = keys(1);
        let portal = Script::new(&[Reply::TooSoon(30), Reply::TooSoon(600)]);
        let mut poller = Poller::new();
        poller.tick(Duration::ZERO, IN_TRAY, &keys, &portal, &mut no_jitter);
        assert_eq!(poller.next_due(Duration::ZERO), Some(FLOOR));
        poller.tick(FLOOR, IN_TRAY, &keys, &portal, &mut no_jitter);
        assert_eq!(poller.next_due(FLOOR), Some(Duration::from_secs(600)));
    }

    #[test]
    fn too_soon_never_waits_past_the_ceiling() {
        let (_temp, keys) = keys(1);
        let portal = Script::new(&[Reply::TooSoon(u64::MAX / 4)]);
        let mut poller = Poller::new();
        poller.tick(Duration::ZERO, IN_TRAY, &keys, &portal, &mut no_jitter);
        assert_eq!(poller.next_due(Duration::ZERO), Some(CEILING));
    }

    #[test]
    fn what_was_announced_stands_only_while_locked_wanted_and_in_the_tray() {
        assert!(!IN_TRAY.news_is_stale());
        // A visible but locked window keeps the news (the patient is looking at it).
        assert!(!Conditions {
            window_hidden: false,
            ..IN_TRAY
        }
        .news_is_stale());
        for stale in [
            Conditions {
                locked: false,
                ..IN_TRAY
            },
            Conditions {
                wanted: false,
                ..IN_TRAY
            },
            Conditions {
                in_tray: false,
                ..IN_TRAY
            },
        ] {
            assert!(stale.news_is_stale());
        }
    }

    #[test]
    fn a_portal_that_no_longer_knows_the_key_gets_it_wiped_and_is_never_asked_again() {
        let (_temp, keys) = keys(2);
        let portal = Script::new(&[Reply::Gone, Reply::Nothing]);
        let mut poller = Poller::new();
        let tick = poller.tick(Duration::ZERO, IN_TRAY, &keys, &portal, &mut no_jitter);
        assert_eq!(tick.gone, 1);
        assert_eq!(keys.entries().unwrap().len(), 1);
        let kept = keys.entries().unwrap()[0].link_id;
        let later = poller.tick(INTERVAL, IN_TRAY, &keys, &portal, &mut no_jitter);
        assert_eq!(later.asked, 1);
        assert_eq!(portal.asked.borrow().last(), Some(&kept));
    }

    #[test]
    fn answers_are_read_strictly() {
        assert_eq!(
            reply_from(200, br#"{"waiting": true}"#, None),
            Reply::Waiting
        );
        assert_eq!(
            reply_from(200, br#"{"waiting":false}"#, None),
            Reply::Nothing
        );
        // A Portal that was asked for the expiry (#726): the time with a yes, and a padded no.
        assert_eq!(
            reply_from(200, br#"{"waiting": true,"expires_at":1800000000}"#, None),
            Reply::WaitingUntil(1_800_000_000)
        );
        assert_eq!(
            reply_from(200, br#"{"waiting":false}                        "#, None),
            Reply::Nothing
        );
        // Anything that is not exactly one of those shapes is a failure, never "waiting".
        for body in [
            &br#"{"waiting": "yes"}"#[..],
            br#"{"waiting": true, "count": 3}"#,
            br#"{"waiting": false,"expires_at":1800000000}"#,
            br#"{"waiting": true,"expires_at":"1800000000"}"#,
            br#"{"waiting": true,"expires_at":-1}"#,
            br#"{"waiting": true,"expires_at":null}"#,
            br#"{"waiting": true,"expires_at":1800000000,"count":3}"#,
            br#"{"expires_at":1800000000}"#,
            br#"{}"#,
            b"waiting",
            b"",
        ] {
            assert_eq!(reply_from(200, body, None), Reply::Failed, "{body:?}");
        }
        assert_eq!(reply_from(429, b"", Some(45)), Reply::TooSoon(45));
        assert_eq!(reply_from(429, b"", None), Reply::TooSoon(120));
        assert_eq!(reply_from(404, b"", None), Reply::Gone);
        for status in [400, 401, 403, 500, 503] {
            assert_eq!(reply_from(status, b"", None), Reply::Failed);
        }
    }

    /// Remembers every text it was asked to show.
    struct Shown(RefCell<Vec<String>>);
    impl Notify for Shown {
        fn show(&self, text: &str) {
            self.0.borrow_mut().push(text.to_owned());
        }
    }

    #[test]
    fn the_notice_is_exactly_the_catalogue_sentence_in_every_language() {
        let expected = [
            (
                UiLocale::En,
                "A new document is waiting. Unlock myCarlos to see it.",
            ),
            (
                UiLocale::Fr,
                "Un nouveau document est en attente. Déverrouillez myCarlos pour le voir.",
            ),
            (
                UiLocale::Es,
                "Hay un documento nuevo esperando. Desbloquee myCarlos para verlo.",
            ),
            (
                UiLocale::Pl,
                "Czeka nowy dokument. Odblokuj myCarlos, aby go zobaczyć.",
            ),
            (
                UiLocale::PtBr,
                "Há um novo documento esperando. Desbloqueie o myCarlos para vê-lo.",
            ),
            (UiLocale::ZhCn, "有一份新文档在等待。请解锁 myCarlos 查看。"),
            (
                UiLocale::ZhTw,
                "有一份新文件正在等待。請解鎖 myCarlos 查看。",
            ),
        ];
        assert_eq!(expected.len(), UiLocale::ALL.len());
        for (locale, sentence) in expected {
            assert_eq!(
                waiting_notice_text(Some(locale), None),
                sentence,
                "{locale:?}"
            );
        }
        // No language, or one that cannot be read: the English sentence, never an empty one.
        assert_eq!(
            waiting_notice_text(None, None),
            "A new document is waiting. Unlock myCarlos to see it."
        );
    }

    #[test]
    fn with_an_expiry_the_sentence_names_the_date_in_every_language() {
        let by = NaiveDate::from_ymd_opt(2026, 12, 25);
        let expected = [
            (
                UiLocale::En,
                "A new document is waiting. Unlock myCarlos by Dec 25 to receive it.",
            ),
            (
                UiLocale::Fr,
                "Un nouveau document est en attente. Déverrouillez myCarlos au plus tard le 25 déc. pour le recevoir.",
            ),
            (
                UiLocale::Es,
                "Hay un documento nuevo esperando. Desbloquee myCarlos a más tardar el 25 dic para recibirlo.",
            ),
            (
                UiLocale::Pl,
                "Czeka nowy dokument. Odblokuj myCarlos do 25 gru, aby go otrzymać.",
            ),
            (
                UiLocale::PtBr,
                "Há um novo documento esperando. Desbloqueie o myCarlos até 25 de dez. para recebê-lo.",
            ),
            (
                UiLocale::ZhCn,
                "有一份新文档在等待。请最迟于12月25日解锁 myCarlos 接收。",
            ),
            (
                UiLocale::ZhTw,
                "有一份新文件正在等待。請最遲於12月25日解鎖 myCarlos 接收。",
            ),
        ];
        assert_eq!(expected.len(), UiLocale::ALL.len());
        for (locale, sentence) in expected {
            assert_eq!(
                waiting_notice_text(Some(locale), by),
                sentence,
                "{locale:?}"
            );
        }
        // Every month of every language is worded, and the whole sentence still fits the Windows
        // tray tooltip (127 UTF-16 units).
        for locale in UiLocale::ALL {
            let undated = waiting_notice_text(Some(locale), None);
            for month in 1..=12 {
                let by = NaiveDate::from_ymd_opt(2026, month, 28);
                let text = waiting_notice_text(Some(locale), by);
                assert_ne!(text, undated, "{locale:?} month {month}");
                assert!(text.contains("28"), "{text}");
                assert!(text.encode_utf16().count() <= 127, "{locale:?}: {text}");
            }
        }
    }

    #[test]
    fn the_date_is_the_last_whole_day_before_the_copy_expires_where_the_patient_is() {
        let day = |month, day| NaiveDate::from_ymd_opt(2026, month, day).unwrap();
        let utc = chrono::FixedOffset::east_opt(0).unwrap();
        let at = |month, dom, hour| {
            day(month, dom)
                .and_hms_opt(hour, 0, 0)
                .unwrap()
                .and_utc()
                .timestamp() as u64
        };
        let now = at(12, 1, 12);
        // Whatever the time of day it expires, the 26th is not a whole day: "by" the 25th.
        for hour in [0, 9, 23] {
            assert_eq!(unlock_by(at(12, 26, hour), now, &utc), Some(day(12, 25)));
        }
        // The patient's own day: at 03:00 UTC it is still the 25th five hours west.
        let west = chrono::FixedOffset::west_opt(5 * 3600).unwrap();
        assert_eq!(unlock_by(at(12, 26, 3), now, &west), Some(day(12, 24)));
        // Expiring later today or tomorrow morning: today, never a day already gone.
        assert_eq!(unlock_by(at(12, 1, 20), now, &utc), Some(day(12, 1)));
        assert_eq!(unlock_by(at(12, 2, 1), now, &utc), Some(day(12, 1)));
        // Over already, or further off than any Portal holds a copy: no date.
        assert_eq!(unlock_by(now, now, &utc), None);
        assert_eq!(unlock_by(now - 1, now, &utc), None);
        assert_eq!(unlock_by(now + MAX_HOLD_SECS + 1, now, &utc), None);
        assert_eq!(unlock_by(u64::MAX, now, &utc), None);
        assert!(unlock_by(now + 90 * 86_400, now, &utc).is_some());
    }

    #[test]
    fn the_earliest_expiry_among_portals_is_kept_and_survives_a_cold_start() {
        let (_temp, keys) = keys(2);
        let mut poller = Poller::new();
        let portal = Script::new(&[Reply::WaitingUntil(2_000), Reply::WaitingUntil(1_000)]);
        poller.tick(Duration::ZERO, IN_TRAY, &keys, &portal, &mut no_jitter);
        assert_eq!(poller.until(), Some(1_000));
        let mut cold = Poller::from_state(&poller.state(), Duration::ZERO);
        assert_eq!(cold.until(), Some(1_000));
        // A Portal that could not be reached keeps what it last said; a new answer replaces it.
        let portal = Script::new(&[Reply::Failed, Reply::WaitingUntil(3_000)]);
        cold.tick(INTERVAL, IN_TRAY, &keys, &portal, &mut no_jitter);
        assert_eq!(cold.until(), Some(2_000));
        // Nothing waiting anywhere: no date.
        let portal = Script::new(&[Reply::Nothing, Reply::Nothing]);
        cold.tick(INTERVAL * 4, IN_TRAY, &keys, &portal, &mut no_jitter);
        assert_eq!((cold.waiting(), cold.until()), (false, None));
    }

    #[test]
    fn a_waiting_portal_that_names_no_expiry_leaves_no_date_to_give() {
        // An older Portal's copy may expire in days: another Portal's later date would be too late.
        let (_temp, keys) = keys(2);
        let mut poller = Poller::new();
        let portal = Script::new(&[Reply::Waiting, Reply::WaitingUntil(2_000)]);
        poller.tick(Duration::ZERO, IN_TRAY, &keys, &portal, &mut no_jitter);
        assert_eq!((poller.waiting(), poller.until()), (true, None));
        // Kept over a cold start, and while that Portal cannot be reached.
        let mut cold = Poller::from_state(&poller.state(), Duration::ZERO);
        assert_eq!(cold.until(), None);
        let portal = Script::new(&[Reply::Failed, Reply::WaitingUntil(2_000)]);
        cold.tick(INTERVAL, IN_TRAY, &keys, &portal, &mut no_jitter);
        assert_eq!(cold.until(), None);
        // Once it says nothing waits, the other's date stands.
        let portal = Script::new(&[Reply::Nothing, Reply::WaitingUntil(2_000)]);
        cold.tick(INTERVAL * 4, IN_TRAY, &keys, &portal, &mut no_jitter);
        assert_eq!(cold.until(), Some(2_000));
    }

    #[test]
    fn no_field_derived_from_vault_data_can_reach_the_notice() {
        // By type: the only way to word the notice takes the language and a date, so nothing
        // else a key, a link, a Portal or an answer holds can be put into it.
        let _: fn(Option<UiLocale>, Option<NaiveDate>) -> String = waiting_notice_text;
        // By behaviour: keys that carry a recognisable clinic address, link and vault ids, and a
        // Portal that answers "waiting", produce exactly the catalogue sentence and nothing else.
        let temp = tempfile::tempdir().unwrap();
        let keys = NoticeKeys::new(temp.path(), FakeWrapKeyStore::default());
        let vault = Uuid::from_u128(0xFAC0_DEAD_0000_4000_8000_0000_0000_0001);
        let link = Uuid::from_u128(0xFAC0_BEEF_0000_4000_8000_0000_0000_0002);
        let origin = "https://FAKE-Riverside-Clinic.example.invalid/patient";
        let made = keys.make_for(vault, link, origin).unwrap();
        let portal = Script::new(&[Reply::Waiting]);
        let mut poller = Poller::new();
        let tick = poller.tick(Duration::ZERO, IN_TRAY, &keys, &portal, &mut no_jitter);
        assert!(tick.announce);
        for locale in UiLocale::ALL {
            let shown = Shown(RefCell::new(Vec::new()));
            act_on(&tick, None, Some(locale), &shown);
            let texts = shown.0.borrow();
            assert_eq!(texts.len(), 1);
            assert_eq!(texts[0], waiting_notice_text(Some(locale), None));
            for secret in [
                origin,
                "FAKE-Riverside",
                &link.to_string(),
                &vault.to_string(),
                &made.key_id,
            ] {
                assert!(!texts[0].contains(secret), "{locale:?} leaked {secret}");
            }
        }
        // No news, nothing shown.
        let quiet = Shown(RefCell::new(Vec::new()));
        act_on(&Tick::default(), None, None, &quiet);
        assert!(quiet.0.borrow().is_empty());
    }

    #[test]
    fn a_key_that_was_wiped_is_forgotten_by_the_schedule() {
        let (_temp, keys) = keys(1);
        let portal = Script::new(&[]);
        let mut poller = Poller::new();
        poller.tick(Duration::ZERO, IN_TRAY, &keys, &portal, &mut no_jitter);
        keys.wipe(|_| true).unwrap();
        let tick = poller.tick(INTERVAL, IN_TRAY, &keys, &portal, &mut no_jitter);
        assert_eq!(tick, Tick::default());
        assert_eq!(poller.next_due(INTERVAL), None);
    }
}
