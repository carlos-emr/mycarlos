//! The Android notices setting (#643, plan piece 5): an opt-in switch, off by default, for "tell me
//! when a document is waiting" while myCarlos is closed and the vault is locked. The phone runs the
//! check about every hour (the WorkManager worker, piece 4, which calls `worker_check::prepare` and
//! `finish`); this module is what the Preferences screen talks to.
//!
//! What is decided here, in plain Rust tested on any computer, so the screen has nothing to decide:
//!
//! * Turning it ON asks the phone for the notification permission **at that moment** (Android 13 and
//!   later), never before: nothing asks at install, at start or when the screen is only shown. A
//!   phone that already allows notices is not asked again.
//! * A refusal turns the switch **off again** and says why (`State::Refused`), until the patient turns
//!   it on again. Nothing is scheduled for a refused or failed turn-on.
//! * A switch that is on while the phone's Settings now block notices says so (`State::SystemOff`).
//! * "Check now" is a **test build** feature: `Status::check_now` is `cfg!(debug_assertions)` (and the
//!   command that does it is compiled out of a release build, pinned in `lib.rs`).
//!
//! The phone itself is behind [`Host`]: the permission question, the saved choice, the job's schedule,
//! and one immediate run. Piece 4 supplies the Android implementation (Kotlin through JNI); until then
//! [`NotConnected`] reports the setting as unsupported, so the screen shows nothing on any build today
//! and nothing here can ask a permission or schedule a job.
#![cfg_attr(not(any(test, target_os = "android")), allow(dead_code))]

use serde::Serialize;
use std::sync::Mutex;

/// What the Preferences screen is told.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Status {
    /// An Android phone whose build can run the hourly check; false everywhere else (the screen then
    /// renders nothing).
    pub(crate) supported: bool,
    /// The patient's choice. Off until they turn it on.
    pub(crate) enabled: bool,
    pub(crate) state: State,
    /// A test build: the "Check now" button is shown. Never true in a release build.
    pub(crate) check_now: bool,
}

/// Why notices are not coming when the patient asked for them, or why the switch turned itself off.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) enum State {
    Ok,
    /// The patient said no when the phone asked: the switch is off again.
    Refused,
    /// Allowed once and off for myCarlos in the phone's Settings now.
    SystemOff,
    /// The phone could not schedule the check for this install: the switch stays off.
    Unavailable,
}

impl Status {
    const UNSUPPORTED: Status = Status {
        supported: false,
        enabled: false,
        state: State::Ok,
        check_now: false,
    };
}

/// The answer to the phone's permission question.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Permission {
    Granted,
    Refused,
}

/// The phone, as this setting needs it. Every method may block (the permission question waits for the
/// patient), so a command calls them off the async runtime.
pub(crate) trait Host: Send + Sync {
    /// This build has the check connected (piece 4) on an Android phone.
    fn connected(&self) -> bool;
    /// The saved choice.
    fn enabled(&self) -> bool;
    /// Whether the phone allows notices for myCarlos now, without asking.
    fn permission_granted(&self) -> bool;
    /// Asks the phone now. Android before 13 needs no permission and answers `Granted`.
    fn request_permission(&self) -> Permission;
    /// Saves the choice and (un)schedules the periodic job together: one call, so the two cannot
    /// disagree. An error leaves both as they were.
    fn schedule(&self, on: bool) -> Result<(), HostError>;
    /// Runs one check at once (test builds only; the same call the hourly job makes).
    fn run_check_now(&self) -> Result<(), HostError>;
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct HostError;

/// The host of every build until piece 4: nothing is supported.
pub(crate) struct NotConnected;

impl Host for NotConnected {
    fn connected(&self) -> bool {
        false
    }
    fn enabled(&self) -> bool {
        false
    }
    fn permission_granted(&self) -> bool {
        false
    }
    fn request_permission(&self) -> Permission {
        Permission::Refused
    }
    fn schedule(&self, _: bool) -> Result<(), HostError> {
        Err(HostError)
    }
    fn run_check_now(&self) -> Result<(), HostError> {
        Err(HostError)
    }
}

/// The setting: the host, and why the last turn-on failed (kept until the next change, so the
/// patient who comes back from the phone's permission question still reads why the switch is off).
pub(crate) struct Notices<H: Host> {
    host: H,
    last_failure: Mutex<Option<State>>,
}

impl<H: Host> Notices<H> {
    pub(crate) fn new(host: H) -> Self {
        Self {
            host,
            last_failure: Mutex::new(None),
        }
    }

    /// The setting as it stands. Asks the phone nothing (the permission is read, never requested).
    pub(crate) fn status(&self) -> Status {
        if !self.host.connected() {
            return Status::UNSUPPORTED;
        }
        let enabled = self.host.enabled();
        let failure = *self.last_failure.lock().unwrap_or_else(|e| e.into_inner());
        let state = match failure {
            Some(why) if !enabled => why,
            _ if enabled && !self.host.permission_granted() => State::SystemOff,
            _ => State::Ok,
        };
        Status {
            supported: true,
            enabled,
            state,
            check_now: cfg!(debug_assertions),
        }
    }

    /// Turns the check on or off. ON asks the phone for the permission only if it is not already
    /// allowed, and only here; a refusal, or a phone that cannot schedule, leaves the switch off and
    /// says why in the returned status. OFF unschedules. `Err` when this build is not connected, or
    /// when switching off failed (the switch stays as it was).
    pub(crate) fn set(&self, enabled: bool) -> Result<Status, HostError> {
        if !self.host.connected() {
            return Err(HostError);
        }
        let remember = |why: Option<State>| {
            *self.last_failure.lock().unwrap_or_else(|e| e.into_inner()) = why;
        };
        if !enabled {
            self.host.schedule(false)?;
            remember(None);
            return Ok(self.status());
        }
        if !self.host.permission_granted() && self.host.request_permission() == Permission::Refused
        {
            // Off again, and nothing scheduled: a refused switch never leaves a job behind.
            let _ = self.host.schedule(false);
            remember(Some(State::Refused));
            return Ok(self.status());
        }
        match self.host.schedule(true) {
            Ok(()) => remember(None),
            Err(_) => {
                let _ = self.host.schedule(false);
                remember(Some(State::Unavailable));
            }
        }
        Ok(self.status())
    }

    /// Test builds: one check at once. Refused unless the switch is on (a patient who has not opted in
    /// is never checked for) and the phone allows notices.
    pub(crate) fn check_now(&self) -> Result<(), HostError> {
        if !self.host.connected() || !self.host.enabled() || !self.host.permission_granted() {
            return Err(HostError);
        }
        self.host.run_check_now()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

    /// A phone on a test bench: what it allows, what the patient answers, what was asked and scheduled.
    struct Phone {
        connected: bool,
        allowed: AtomicBool,
        will_allow: bool,
        saved: AtomicBool,
        schedule_works: bool,
        asked: AtomicUsize,
        checks: AtomicUsize,
        schedules: Mutex<Vec<bool>>,
    }

    impl Phone {
        fn new() -> Self {
            Self {
                connected: true,
                allowed: AtomicBool::new(false),
                will_allow: true,
                saved: AtomicBool::new(false),
                schedule_works: true,
                asked: AtomicUsize::new(0),
                checks: AtomicUsize::new(0),
                schedules: Mutex::new(Vec::new()),
            }
        }
    }

    impl Host for Phone {
        fn connected(&self) -> bool {
            self.connected
        }
        fn enabled(&self) -> bool {
            self.saved.load(Ordering::SeqCst)
        }
        fn permission_granted(&self) -> bool {
            self.allowed.load(Ordering::SeqCst)
        }
        fn request_permission(&self) -> Permission {
            self.asked.fetch_add(1, Ordering::SeqCst);
            if self.will_allow {
                self.allowed.store(true, Ordering::SeqCst);
                Permission::Granted
            } else {
                Permission::Refused
            }
        }
        fn schedule(&self, on: bool) -> Result<(), HostError> {
            self.schedules.lock().unwrap().push(on);
            if on && !self.schedule_works {
                return Err(HostError);
            }
            self.saved.store(on, Ordering::SeqCst);
            Ok(())
        }
        fn run_check_now(&self) -> Result<(), HostError> {
            self.checks.fetch_add(1, Ordering::SeqCst);
            Ok(())
        }
    }

    #[test]
    fn it_is_off_by_default_and_asks_nothing_until_it_is_turned_on() {
        let notices = Notices::new(Phone::new());
        let status = notices.status();
        assert!(status.supported && !status.enabled);
        assert_eq!(status.state, State::Ok);
        // Reading the status again, and again, never asks the phone or schedules anything.
        for _ in 0..3 {
            notices.status();
        }
        assert_eq!(notices.host.asked.load(Ordering::SeqCst), 0);
        assert!(notices.host.schedules.lock().unwrap().is_empty());
    }

    #[test]
    fn turning_it_on_asks_the_permission_at_that_moment_and_schedules_the_check() {
        let notices = Notices::new(Phone::new());
        let status = notices.set(true).unwrap();
        assert!(status.enabled);
        assert_eq!(status.state, State::Ok);
        assert_eq!(notices.host.asked.load(Ordering::SeqCst), 1);
        assert_eq!(*notices.host.schedules.lock().unwrap(), [true]);
    }

    #[test]
    fn a_phone_that_already_allows_notices_is_not_asked_again() {
        let phone = Phone::new();
        phone.allowed.store(true, Ordering::SeqCst);
        let notices = Notices::new(phone);
        assert!(notices.set(true).unwrap().enabled);
        assert_eq!(notices.host.asked.load(Ordering::SeqCst), 0);
    }

    #[test]
    fn a_refusal_turns_the_switch_off_says_why_and_schedules_nothing() {
        let mut phone = Phone::new();
        phone.will_allow = false;
        let notices = Notices::new(phone);
        let status = notices.set(true).unwrap();
        assert!(!status.enabled);
        assert_eq!(status.state, State::Refused);
        // No job was left behind: the only schedule call is the one that makes sure it is off.
        assert!(!notices.host.schedules.lock().unwrap().contains(&true));
        // The patient comes back from the permission question: the reason is still there.
        let again = notices.status();
        assert!(!again.enabled);
        assert_eq!(again.state, State::Refused);
    }

    #[test]
    fn a_refusal_is_forgotten_once_the_patient_turns_it_on_and_it_works_or_turns_it_off() {
        let mut phone = Phone::new();
        phone.will_allow = false;
        let notices = Notices::new(phone);
        notices.set(true).unwrap();
        assert_eq!(notices.status().state, State::Refused);
        // Turning off clears the line.
        notices.set(false).unwrap();
        assert_eq!(notices.status().state, State::Ok);
        // Allowed in the phone's Settings meanwhile, then turned on again.
        notices.host.allowed.store(true, Ordering::SeqCst);
        let status = notices.set(true).unwrap();
        assert!(status.enabled);
        assert_eq!(status.state, State::Ok);
    }

    #[test]
    fn a_phone_that_cannot_schedule_the_check_leaves_it_off_and_nothing_scheduled() {
        let mut phone = Phone::new();
        phone.schedule_works = false;
        let notices = Notices::new(phone);
        let status = notices.set(true).unwrap();
        assert!(!status.enabled);
        assert_eq!(status.state, State::Unavailable);
        assert!(!notices.host.enabled());
    }

    #[test]
    fn turning_it_off_unschedules_and_a_switch_on_with_notices_blocked_later_says_so() {
        let notices = Notices::new(Phone::new());
        notices.set(true).unwrap();
        // The patient blocks notices for myCarlos in the phone's Settings.
        notices.host.allowed.store(false, Ordering::SeqCst);
        let status = notices.status();
        assert!(status.enabled);
        assert_eq!(status.state, State::SystemOff);
        let off = notices.set(false).unwrap();
        assert!(!off.enabled);
        assert_eq!(off.state, State::Ok);
        assert_eq!(*notices.host.schedules.lock().unwrap(), [true, false]);
    }

    #[test]
    fn a_build_without_the_check_connected_is_unsupported_and_cannot_ask_or_schedule() {
        let mut phone = Phone::new();
        phone.connected = false;
        let notices = Notices::new(phone);
        assert!(!notices.status().supported);
        assert!(notices.set(true).is_err());
        assert!(notices.set(false).is_err());
        assert!(notices.check_now().is_err());
        assert_eq!(notices.host.asked.load(Ordering::SeqCst), 0);
        assert!(notices.host.schedules.lock().unwrap().is_empty());
        // The build every platform has today.
        let today = Notices::new(NotConnected);
        assert_eq!(today.status(), Status::UNSUPPORTED);
        assert!(today.set(true).is_err());
    }

    #[test]
    fn check_now_runs_only_for_a_patient_who_opted_in_and_allows_notices() {
        let notices = Notices::new(Phone::new());
        assert!(notices.check_now().is_err(), "off: never checked");
        notices.set(true).unwrap();
        notices.check_now().unwrap();
        assert_eq!(notices.host.checks.load(Ordering::SeqCst), 1);
        notices.host.allowed.store(false, Ordering::SeqCst);
        assert!(
            notices.check_now().is_err(),
            "blocked in the phone's Settings"
        );
        assert_eq!(notices.host.checks.load(Ordering::SeqCst), 1);
    }

    #[test]
    fn the_check_now_button_is_a_test_build_feature() {
        assert_eq!(
            Notices::new(Phone::new()).status().check_now,
            cfg!(debug_assertions)
        );
    }

    #[test]
    fn the_status_is_the_exact_shape_the_screen_reads() {
        let notices = Notices::new(Phone::new());
        notices.set(true).unwrap();
        let json = serde_json::to_value(notices.status()).unwrap();
        let mut keys: Vec<&str> = json
            .as_object()
            .unwrap()
            .keys()
            .map(String::as_str)
            .collect();
        keys.sort_unstable();
        assert_eq!(keys, ["checkNow", "enabled", "state", "supported"]);
        assert_eq!(json["state"], "ok");
        for (state, name) in [
            (State::Refused, "refused"),
            (State::SystemOff, "systemOff"),
            (State::Unavailable, "unavailable"),
        ] {
            assert_eq!(serde_json::to_value(state).unwrap(), name);
        }
    }
}
