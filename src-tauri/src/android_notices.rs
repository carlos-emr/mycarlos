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
//! and one immediate run. On Android [`PluginHost`] is that phone, through the Kotlin plugin
//! (`PortalTrustPlugin`: `NoticeSetting`, `NoticeNotifier`, `NoticeScheduler`), connected at startup by
//! [`connect`]; everywhere else, and on Android before it is connected, [`NotConnected`] reports the
//! setting as unsupported, so the screen shows nothing and nothing here can ask a permission or
//! schedule a job.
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

impl Host for Box<dyn Host> {
    fn connected(&self) -> bool {
        (**self).connected()
    }
    fn enabled(&self) -> bool {
        (**self).enabled()
    }
    fn permission_granted(&self) -> bool {
        (**self).permission_granted()
    }
    fn request_permission(&self) -> Permission {
        (**self).request_permission()
    }
    fn schedule(&self, on: bool) -> Result<(), HostError> {
        (**self).schedule(on)
    }
    fn run_check_now(&self) -> Result<(), HostError> {
        (**self).run_check_now()
    }
}

/// The commands of the Kotlin plugin (`PortalTrustPlugin`) this setting uses; native-only, the page
/// cannot call them. Each answers a JSON object, read strictly below: anything else is "not connected",
/// "refused" or "failed", never a guess.
const STATE: &str = "noticeState";
const REQUEST_PERMISSION: &str = "noticeRequestPermission";
const SCHEDULE: &str = "noticeSchedule";
const RUN_NOW: &str = "noticeRunNow";

/// The phone, through the Kotlin plugin: the Android half of [`Host`]. `dir` is the app's data folder
/// (where `notice-keys.v1` lives), which the worker needs and only the running app knows; it is saved
/// with the choice when the switch is turned on.
pub(crate) struct PluginHost<B: crate::notice_store_android::KeystoreBridge> {
    bridge: B,
    dir: String,
}

impl<B: crate::notice_store_android::KeystoreBridge> PluginHost<B> {
    /// `None` when `dir` is not text (a folder name the worker could not be given): not connected.
    pub(crate) fn new(bridge: B, dir: &std::path::Path) -> Option<Self> {
        Some(Self {
            bridge,
            dir: dir.to_str()?.to_owned(),
        })
    }

    /// `(enabled, allowed)` as the plugin says, or `None` when the call did not complete or the reply
    /// is not exactly two booleans.
    fn state(&self) -> Option<(bool, bool)> {
        let reply = self.bridge.call(STATE, serde_json::json!({})).ok()?;
        Some((
            reply.get("enabled")?.as_bool()?,
            reply.get("allowed")?.as_bool()?,
        ))
    }

    fn done(&self, command: &str, payload: serde_json::Value) -> Result<(), HostError> {
        let reply = self.bridge.call(command, payload).map_err(|()| HostError)?;
        match reply.get("state").and_then(serde_json::Value::as_str) {
            Some("ok") => Ok(()),
            _ => Err(HostError),
        }
    }
}

impl<B: crate::notice_store_android::KeystoreBridge> Host for PluginHost<B> {
    fn connected(&self) -> bool {
        self.state().is_some()
    }
    fn enabled(&self) -> bool {
        self.state().is_some_and(|(enabled, _)| enabled)
    }
    fn permission_granted(&self) -> bool {
        self.state().is_some_and(|(_, allowed)| allowed)
    }
    fn request_permission(&self) -> Permission {
        // Only an explicit "granted" is a yes; a failed call, an unknown word or a cancelled question
        // is a refusal, and a refusal schedules nothing.
        match self
            .bridge
            .call(REQUEST_PERMISSION, serde_json::json!({}))
            .ok()
            .as_ref()
            .and_then(|reply| reply.get("state"))
            .and_then(serde_json::Value::as_str)
        {
            Some("granted") => Permission::Granted,
            _ => Permission::Refused,
        }
    }
    fn schedule(&self, on: bool) -> Result<(), HostError> {
        self.done(SCHEDULE, serde_json::json!({ "on": on, "dir": self.dir }))
    }
    fn run_check_now(&self) -> Result<(), HostError> {
        self.done(RUN_NOW, serde_json::json!({}))
    }
}

static NOTICES: std::sync::OnceLock<Notices<Box<dyn Host>>> = std::sync::OnceLock::new();

/// The setting the commands use: `NotConnected` (every platform answers "not supported") until
/// [`connect`] has run, which only an Android build does, at startup.
pub(crate) fn notices() -> &'static Notices<Box<dyn Host>> {
    NOTICES.get_or_init(|| Notices::new(Box::new(NotConnected)))
}

/// Android, at startup, right after the notice keys are given their folder: connects the plugin host.
/// Must run before any command asks for [`notices`]; a later call does nothing.
#[cfg(target_os = "android")]
pub(crate) fn connect(dir: &std::path::Path) {
    if let Some(host) = PluginHost::new(crate::notice_store_android::PluginBridge, dir) {
        let _ = NOTICES.set(Notices::new(Box::new(host)));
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

    // --- the phone through the Kotlin plugin (PluginHost), against a scripted plugin ---------------

    use crate::notice_store_android::KeystoreBridge;
    use serde_json::{json, Value};

    /// The Kotlin plugin as a script: what it answers to each command, and every call it received.
    struct Plugin {
        replies: Mutex<std::collections::HashMap<&'static str, Result<Value, ()>>>,
        calls: Mutex<Vec<(String, Value)>>,
    }

    impl Plugin {
        fn new(replies: Vec<(&'static str, Result<Value, ()>)>) -> Self {
            Self {
                replies: Mutex::new(replies.into_iter().collect()),
                calls: Mutex::new(Vec::new()),
            }
        }
        fn names(&self) -> Vec<String> {
            self.calls
                .lock()
                .unwrap()
                .iter()
                .map(|(name, _)| name.clone())
                .collect()
        }
    }

    impl KeystoreBridge for &Plugin {
        fn call(&self, command: &str, payload: Value) -> Result<Value, ()> {
            self.calls
                .lock()
                .unwrap()
                .push((command.to_owned(), payload));
            self.replies
                .lock()
                .unwrap()
                .get(command)
                .cloned()
                .unwrap_or(Err(()))
        }
    }

    fn host(plugin: &Plugin) -> PluginHost<&Plugin> {
        PluginHost::new(plugin, std::path::Path::new("/data/user/0/app/files")).unwrap()
    }

    fn state(enabled: Value, allowed: Value) -> (&'static str, Result<Value, ()>) {
        (
            "noticeState",
            Ok(json!({ "enabled": enabled, "allowed": allowed })),
        )
    }

    #[test]
    fn the_plugin_host_reads_its_state_strictly() {
        let on = Plugin::new(vec![state(json!(true), json!(true))]);
        assert!(host(&on).connected() && host(&on).enabled() && host(&on).permission_granted());
        let off = Plugin::new(vec![state(json!(false), json!(false))]);
        assert!(
            host(&off).connected() && !host(&off).enabled() && !host(&off).permission_granted()
        );
        // A call that did not complete, or a reply that is not exactly two booleans, is not connected,
        // not enabled and not allowed: never a guess.
        for reply in [
            Err(()),
            Ok(json!({})),
            Ok(json!({ "enabled": true })),
            Ok(json!({ "enabled": "true", "allowed": true })),
            Ok(json!({ "enabled": 1, "allowed": 1 })),
            Ok(json!([true, true])),
            Ok(Value::Null),
        ] {
            let plugin = Plugin::new(vec![("noticeState", reply)]);
            let phone = host(&plugin);
            assert!(!phone.connected() && !phone.enabled() && !phone.permission_granted());
        }
        // No such command at all (an older shell): not connected.
        assert!(!host(&Plugin::new(vec![])).connected());
    }

    #[test]
    fn only_an_explicit_granted_is_a_yes_to_the_permission_question() {
        for (reply, expected) in [
            (Ok(json!({ "state": "granted" })), Permission::Granted),
            (Ok(json!({ "state": "refused" })), Permission::Refused),
            (Ok(json!({ "state": "GRANTED" })), Permission::Refused),
            (Ok(json!({ "state": true })), Permission::Refused),
            (Ok(json!({})), Permission::Refused),
            (Err(()), Permission::Refused),
        ] {
            let plugin = Plugin::new(vec![("noticeRequestPermission", reply)]);
            assert_eq!(host(&plugin).request_permission(), expected);
        }
    }

    #[test]
    fn scheduling_sends_the_choice_and_the_data_folder_together_and_wants_an_explicit_ok() {
        let plugin = Plugin::new(vec![("noticeSchedule", Ok(json!({ "state": "ok" })))]);
        assert_eq!(host(&plugin).schedule(true), Ok(()));
        assert_eq!(host(&plugin).schedule(false), Ok(()));
        let calls = plugin.calls.lock().unwrap().clone();
        assert_eq!(
            calls,
            vec![
                (
                    "noticeSchedule".to_owned(),
                    json!({ "on": true, "dir": "/data/user/0/app/files" })
                ),
                (
                    "noticeSchedule".to_owned(),
                    json!({ "on": false, "dir": "/data/user/0/app/files" })
                ),
            ]
        );
        for reply in [
            Ok(json!({ "state": "failed" })),
            Ok(json!({})),
            Ok(json!({ "state": 1 })),
            Err(()),
        ] {
            let plugin = Plugin::new(vec![("noticeSchedule", reply), ("noticeRunNow", Err(()))]);
            assert_eq!(host(&plugin).schedule(true), Err(HostError));
            assert_eq!(host(&plugin).run_check_now(), Err(HostError));
        }
    }

    #[test]
    fn a_folder_that_is_not_text_cannot_be_given_to_the_worker() {
        #[cfg(unix)]
        {
            use std::os::unix::ffi::OsStrExt;
            let bad = std::path::Path::new(std::ffi::OsStr::from_bytes(b"/data/\xff/files"));
            assert!(PluginHost::new(&Plugin::new(vec![]), bad).is_none());
        }
    }

    #[test]
    fn turning_it_on_through_the_plugin_asks_the_permission_once_then_schedules() {
        let plugin = Plugin::new(vec![
            state(json!(false), json!(false)),
            ("noticeRequestPermission", Ok(json!({ "state": "granted" }))),
            ("noticeSchedule", Ok(json!({ "state": "ok" }))),
        ]);
        let notices = Notices::new(host(&plugin));
        notices.set(true).unwrap();
        let names = plugin.names();
        // The permission is asked after the state was read as not allowed, and before anything is scheduled.
        let asked = names
            .iter()
            .position(|n| n == "noticeRequestPermission")
            .unwrap();
        let scheduled = names.iter().position(|n| n == "noticeSchedule").unwrap();
        assert!(asked < scheduled);
        assert_eq!(
            names
                .iter()
                .filter(|n| *n == "noticeRequestPermission")
                .count(),
            1
        );
        // A refusal schedules nothing but the switch-off that leaves no job behind.
        let refused = Plugin::new(vec![
            state(json!(false), json!(false)),
            ("noticeRequestPermission", Ok(json!({ "state": "refused" }))),
            ("noticeSchedule", Ok(json!({ "state": "ok" }))),
        ]);
        let status = Notices::new(host(&refused)).set(true).unwrap();
        assert_eq!(status.state, State::Refused);
        let schedules: Vec<Value> = refused
            .calls
            .lock()
            .unwrap()
            .iter()
            .filter(|(name, _)| name == "noticeSchedule")
            .map(|(_, payload)| payload["on"].clone())
            .collect();
        assert_eq!(schedules, vec![json!(false)]);
    }

    #[test]
    fn the_notices_before_connect_are_not_supported_everywhere() {
        // Nothing connects the plugin on a computer: the setting the commands use reports "not supported".
        let status = notices().status();
        assert!(!status.supported && !status.enabled);
        assert!(notices().set(true).is_err());
    }

    #[test]
    fn a_boxed_host_is_the_host_inside() {
        let boxed: Box<dyn Host> = Box::new(Phone::new());
        assert!(boxed.connected() && !boxed.enabled());
        assert_eq!(boxed.request_permission(), Permission::Granted);
        assert_eq!(boxed.schedule(true), Ok(()));
        assert!(boxed.enabled());
    }
}
